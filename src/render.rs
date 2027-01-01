//! Draws scene layers with one instanced pipeline plus a glyph atlas.
use crate::{
    images::{Key, Loader},
    platform,
    scene::{Align, ImageRef, Kind, LAYERS, Layers, Quad},
};
use glyphon::{
    Attrs, Buffer, Cache, Color, ColorMode, Family, FontSystem, Metrics, Resolution, Shaping, SwashCache, TextArea, TextAtlas,
    TextBounds, TextRenderer, Viewport, Weight, Wrap,
    cosmic_text::{Ellipsize, EllipsizeHeightLimit},
};
use std::{
    collections::HashMap,
    sync::{Arc, OnceLock},
};

/// Pictures not on screen are dropped once textures pass this size.
const BUDGET: usize = 96 << 20;

#[repr(C)]
#[derive(Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct Instance {
    rect: [f32; 4],
    clip: [f32; 4],
    c0: [f32; 4],
    c1: [f32; 4],
    params: [f32; 4],
}

enum Picture {
    Loading,
    Failed,
    Ready { bind: wgpu::BindGroup, bytes: usize, used: u64 },
}

#[derive(PartialEq, Eq, Hash)]
struct TextKey(String, u32, u16, u32, usize);

/// What a run of quads is drawn with.
#[derive(PartialEq)]
enum Paint {
    Plain(Option<Key>),
    Pattern,
    Glass,
}

/// Copies of what lies behind the glass. They are only drawn again when that changes, so glass
/// costs little more than any other tile.
struct Behind {
    size: (u32, u32),
    /// Half size, a quarter while being blurred, and a quarter blurred both ways.
    sharp: (wgpu::TextureView, wgpu::BindGroup),
    half_way: (wgpu::TextureView, wgpu::BindGroup),
    soft: (wgpu::TextureView, wgpu::BindGroup),
    shows: Vec<Instance>,
    pictures: Vec<Option<Key>>,
}

/// Where the 1280x720 design space sits inside the window.
#[derive(Clone, Copy)]
pub struct Fit {
    pub scale: f64,
    pub x: f64,
    pub y: f64,
}

impl Fit {
    pub fn new(w: u32, h: u32) -> Self {
        let scale = (w as f64 / 1280.0).min(h as f64 / 720.0);
        Self { scale, x: (w as f64 - 1280.0 * scale) / 2.0, y: (h as f64 - 720.0 * scale) / 2.0 }
    }
    /// For a window as wide as this part of the design space, with nothing of the rest.
    pub fn part(area: [f64; 4], w: u32) -> Self {
        let scale = w as f64 / area[2];
        Self { scale, x: -area[0] * scale, y: -area[1] * scale }
    }
    /// Where a part of the design space is in the window: left, top, width and height.
    pub fn place(&self, area: [f64; 4]) -> [i32; 4] {
        self.rect(area).map(|v| v.round() as i32)
    }
    /// The whole window in design coordinates.
    pub fn window(&self) -> [f64; 4] {
        let (x, y) = (self.x / self.scale, self.y / self.scale);
        [-x, -y, 1280.0 + 2.0 * x, 720.0 + 2.0 * y]
    }
    fn rect(&self, r: [f64; 4]) -> [f32; 4] {
        [self.x + r[0] * self.scale, self.y + r[1] * self.scale, r[2] * self.scale, r[3] * self.scale].map(|v| v as f32)
    }
}

/// The fonts, while they are being read.
pub type Fonts = std::thread::JoinHandle<FontSystem>;

pub fn read_fonts() -> Fonts {
    std::thread::spawn(|| {
        let files = platform::fonts();
        if files.is_empty() { FontSystem::new() } else { FontSystem::new_with_fonts(files.into_iter().map(glyphon::fontdb::Source::File)) }
    })
}

/// What glass is drawn with. It takes a while to make, and most themes do without.
struct Glass {
    over: wgpu::RenderPipeline,
    across: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
}

/// What is not needed for every theme, and takes a while to make. Asking for one that is still being
/// made waits for it.
#[derive(Clone, Default)]
struct Extras {
    glass: Arc<OnceLock<Glass>>,
    pattern: Arc<OnceLock<wgpu::RenderPipeline>>,
}

/// Which of them the first picture needs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Needs {
    pub glass: bool,
    pub pattern: bool,
}

impl Needs {
    pub fn of(s: &crate::state::Settings) -> Self {
        Self { glass: s.tile_style == crate::state::TileStyle::Glass, pattern: s.pattern != crate::looks::Pattern::None && !s.high_contrast }
    }
}

/// A shader, with what they all start with.
macro_rules! shader {
    ($device:expr, $file:literal) => {
        $device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some($file),
            source: wgpu::ShaderSource::Wgsl(concat!(include_str!("common.wgsl"), include_str!($file)).into()),
        })
    };
}

/// Everything it takes to make a pipeline, on any thread.
#[derive(Clone)]
struct Recipe {
    device: wgpu::Device,
    shader: wgpu::ShaderModule,
    view: wgpu::BindGroupLayout,
    tex: wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
}

impl Recipe {
    /// Quads one by one, or a single triangle over the whole target.
    fn pipeline(&self, vs: &str, fs: &str, pictures: usize) -> wgpu::RenderPipeline {
        self.pipeline_of(&self.shader, vs, fs, pictures)
    }

    fn pipeline_of(&self, shader: &wgpu::ShaderModule, vs: &str, fs: &str, pictures: usize) -> wgpu::RenderPipeline {
        let groups: Vec<_> = std::iter::once(Some(&self.view)).chain(std::iter::repeat_n(Some(&self.tex), pictures)).collect();
        let layout = self.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &groups, immediate_size: 0 });
        let attrs = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4];
        let quads = [Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<Instance>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &attrs,
        })];
        self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(fs),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some(vs),
                compilation_options: Default::default(),
                buffers: if vs == "vs" { &quads } else { &[] },
            },
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some(fs),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: self.format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    }

    fn glass(&self) -> Glass {
        std::thread::scope(|s| {
            let across = s.spawn(|| self.pipeline("vs_all", "fs_across", 1));
            let down = s.spawn(|| self.pipeline("vs_all", "fs_down", 1));
            Glass { over: self.pipeline("vs", "fs_glass", 2), across: across.join().unwrap(), down: down.join().unwrap() }
        })
    }

    fn pattern(&self) -> wgpu::RenderPipeline {
        self.pipeline_of(&shader!(self.device, "pattern.wgsl"), "vs", "fs_pattern", 0)
    }

    /// Make those that are missing, out of sight.
    fn start(&self, extras: &Extras, which: Needs) {
        if which.glass && extras.glass.get().is_none() {
            let (me, to) = (self.clone(), extras.glass.clone());
            std::thread::spawn(move || _ = to.get_or_init(|| me.glass()));
        }
        if which.pattern && extras.pattern.get().is_none() {
            let (me, to) = (self.clone(), extras.pattern.clone());
            std::thread::spawn(move || _ = to.get_or_init(|| me.pattern()));
        }
    }
}

pub struct Renderer {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    recipe: Recipe,
    extras: Extras,
    behind: Option<Behind>,
    view_buf: wgpu::Buffer,
    view_bind: wgpu::BindGroup,
    tex_layout: wgpu::BindGroupLayout,
    white: wgpu::BindGroup,
    instances: wgpu::Buffer,
    pictures: HashMap<Key, Picture>,
    loader: Loader,
    fonts: FontSystem,
    swash: SwashCache,
    viewport: Viewport,
    atlas: TextAtlas,
    text: Vec<TextRenderer>,
    shaped: HashMap<TextKey, (Buffer, f32, u64)>,
    frame: u64,
    /// Skip nearly all graphics work, to time the processor's share alone.
    pub cpu_only: bool,
}

fn texture(device: &wgpu::Device, queue: &wgpu::Queue, layout: &wgpu::BindGroupLayout, w: u32, h: u32, data: &[u8]) -> wgpu::BindGroup {
    let size = wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 };
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    queue.write_texture(
        tex.as_image_copy(),
        data,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * w), rows_per_image: None },
        size,
    );
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&tex.create_view(&Default::default())) }],
    })
}

fn instance_buffer(device: &wgpu::Device, count: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("quads"),
        size: (count * size_of::<Instance>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

impl Renderer {
    /// `format` must not be sRGB: colours are blended the way WPF blends them. `needs` says
    /// what the first picture has in it.
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat, loader: Loader, fonts: Fonts, needs: Needs) -> Self {
        let shader = shader!(device, "shader.wgsl");
        let view_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let tex_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let recipe = Recipe { device: device.clone(), shader, view: view_layout.clone(), tex: tex_layout.clone(), format };
        let extras = Extras::default();
        recipe.start(&extras, needs);
        // What takes longest, side by side.
        let (quads, (viewport, atlas, text)) = std::thread::scope(|s| {
            let quads = s.spawn(|| recipe.pipeline("vs", "fs", 1));
            let cache = Cache::new(&device);
            let viewport = Viewport::new(&device, &cache);
            let mut atlas = TextAtlas::with_color_mode(&device, &queue, &cache, format, ColorMode::Web);
            let text = (0..LAYERS).map(|_| TextRenderer::new(&mut atlas, &device, Default::default(), None)).collect();
            (quads.join().unwrap(), (viewport, atlas, text))
        });
        let view_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let view_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &view_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: view_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) },
            ],
        });
        let white = texture(&device, &queue, &tex_layout, 1, 1, &[255; 4]);
        Self {
            instances: instance_buffer(&device, 256),
            pipeline: quads,
            recipe,
            extras,
            behind: None,
            view_buf,
            view_bind,
            tex_layout,
            white,
            pictures: HashMap::new(),
            loader,
            fonts: fonts.join().unwrap(),
            swash: SwashCache::new(),
            viewport,
            atlas,
            text,
            shaped: HashMap::new(),
            frame: 0,
            cpu_only: false,
            device,
            queue,
        }
    }

    pub fn format(&self) -> wgpu::TextureFormat {
        self.recipe.format
    }

    /// Make what was not needed for the first picture, out of sight.
    pub fn finish(&self) {
        self.recipe.start(&self.extras, Needs { glass: true, pattern: true });
    }

    fn glass(&self) -> &Glass {
        self.extras.glass.get_or_init(|| self.recipe.glass())
    }

    fn pattern(&self) -> &wgpu::RenderPipeline {
        self.extras.pattern.get_or_init(|| self.recipe.pattern())
    }

    pub fn loading(&self) -> bool {
        self.pictures.values().any(|p| matches!(p, Picture::Loading))
    }

    /// Upload finished pictures. A few at a time, so a burst of artwork does not cost a frame.
    /// Returns true if more may be waiting.
    pub fn receive(&mut self) -> bool {
        const PER_FRAME: usize = 2 << 20;
        let mut sent = 0;
        while let Ok((k, img)) = self.loader.rx.try_recv() {
            sent += img.as_ref().map_or(0, |i| i.len());
            let p = match img {
                Some(i) => Picture::Ready {
                    bind: texture(&self.device, &self.queue, &self.tex_layout, i.width(), i.height(), &i),
                    bytes: i.len(),
                    used: self.frame,
                },
                None => Picture::Failed,
            };
            self.pictures.insert(k, p);
            if sent >= PER_FRAME {
                return true;
            }
        }
        false
    }

    /// Drop every picture, so changed files are read again.
    pub fn forget_pictures(&mut self) {
        self.pictures.retain(|_, p| matches!(p, Picture::Loading));
    }

    fn key(q: &Quad, scale: f64) -> Option<Key> {
        q.image.as_ref().map(|i| Self::image_key(i, scale))
    }

    fn image_key(i: &ImageRef, scale: f64) -> Key {
        if i.path.starts_with("side:") {
            return Key { path: i.path.clone(), w: (i.w as f64 * scale).round() as u32, h: (i.h as f64 * scale).round() as u32 };
        }
        // A focused tile is 7% larger; decoding for that keeps it sharp.
        let px = |v: u32| ((v as f64 * scale * 1.07).ceil() as u32).clamp(1, 4096);
        Key { path: i.path.clone(), w: px(i.w), h: px(i.h) }
    }

    /// One line of text turned a quarter clockwise, centred in the picture.
    fn side_text(&mut self, k: &Key, scale: f32) -> Option<Picture> {
        let (size, s) = k.path.strip_prefix("side:")?.split_once(':')?;
        let size = size.parse::<f32>().ok()? * scale;
        let (w, h) = (k.h, k.w); // before turning
        let mut b = Buffer::new(&mut self.fonts, Metrics::new(size, size * 1.33));
        b.set_wrap(Wrap::None);
        b.set_ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)));
        b.set_size(Some(w as f32 * 0.94), None);
        b.set_text(s, &Attrs::new().family(Family::Name(platform::FONT)).weight(Weight(600)), Shaping::Advanced, None);
        b.shape_until_scroll(&mut self.fonts, false);
        let width = b.layout_runs().map(|r| r.line_w).fold(0.0, f32::max);
        let (dx, dy) = (((w as f32 - width) / 2.0) as i32, ((h as f32 - size * 1.33) / 2.0) as i32);
        let mut img = image::RgbaImage::from_pixel(w, h, image::Rgba([255, 255, 255, 0]));
        b.draw(&mut self.fonts, &mut self.swash, Color::rgb(255, 255, 255), |x, y, _, _, c| {
            if let (Ok(x), Ok(y)) = (u32::try_from(x + dx), u32::try_from(y + dy))
                && let Some(p) = img.get_pixel_mut_checked(x, y)
            {
                p[3] = p[3].max(c.a());
            }
        });
        let img = image::imageops::rotate90(&img);
        Some(Picture::Ready {
            bind: texture(&self.device, &self.queue, &self.tex_layout, img.width(), img.height(), &img),
            bytes: img.len(),
            used: self.frame,
        })
    }

    /// Prepare the letters of these layers without showing them, so their first appearance does not
    /// cost a frame. Letters are kept at quarter-pixel steps, and a slide passes through all four.
    pub fn warm(&mut self, layers: &Layers, w: u32, h: u32) {
        self.viewport.update(&self.queue, Resolution { width: w, height: h });
        let fit = Fit::new(w, h);
        for i in layers.iter().flat_map(|l| &l.soon) {
            let k = Self::image_key(i, fit.scale);
            if !self.pictures.contains_key(&k) {
                let p = if k.path.starts_with("side:") {
                    self.side_text(&k, fit.scale as f32).unwrap_or(Picture::Failed)
                } else {
                    self.loader.request(k.clone());
                    Picture::Loading
                };
                self.pictures.insert(k, p);
            }
        }
        for i in 0..4 {
            self.place_text(layers, fit, i as f32 / 4.0);
        }
    }

    fn place_text(&mut self, layers: &Layers, fit: Fit, nudge: f32) {
        for (layer, text) in layers.iter().zip(&mut self.text) {
            let mut placed = vec![];
            for t in &layer.texts {
                let k = TextKey(t.s.clone(), (t.size * 100.0) as u32, t.weight, t.width as u32, t.lines);
                let e = self.shaped.entry(k).or_insert_with(|| {
                    let mut b = Buffer::new(&mut self.fonts, Metrics::new(t.size as f32, t.size as f32 * 1.33));
                    b.set_wrap(if t.lines > 1 { Wrap::WordOrGlyph } else { Wrap::None });
                    b.set_size(Some(t.width as f32), None);
                    let attrs = Attrs::new().family(Family::Name(platform::FONT)).weight(Weight(t.weight));
                    b.set_text(&t.s, &attrs, Shaping::Advanced, None);
                    b.shape_until_scroll(&mut self.fonts, false);
                    // Only when it does not fit: shortening leaves a stray space at the start of the last line.
                    let wide = b.layout_runs().any(|r| r.line_w > t.width as f32);
                    if wide || b.layout_runs().count() > t.lines as usize {
                        b.set_ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(t.lines)));
                        b.shape_until_scroll(&mut self.fonts, false);
                    }
                    let width = b.layout_runs().map(|r| r.line_w).fold(0.0, f32::max);
                    (b, width, 0)
                });
                e.2 = self.frame;
            }
            for t in &layer.texts {
                let k = TextKey(t.s.clone(), (t.size * 100.0) as u32, t.weight, t.width as u32, t.lines);
                let (buffer, width, _) = &self.shaped[&k];
                // Letters are drawn anew for every size, so zoom in steps of 1% that can be reused.
                // A step moves the end of a label by about half a pixel.
                let zoom = (t.scale * 100.0).round() / 100.0;
                let gap = (t.width - *width as f64).max(0.0) * zoom;
                let x = t.x
                    + match t.align {
                        Align::Left => 0.0,
                        Align::Centre => gap / 2.0,
                        Align::Right => gap,
                    };
                let [left, top, ..] = fit.rect([x, t.y, 0.0, 0.0]);
                let left = left + nudge;
                let c = fit.rect(t.clip);
                let [r, g, b, a] = t.colour.map(|v| (v * 255.0).round() as u8);
                placed.push(TextArea {
                    buffer,
                    left,
                    top,
                    scale: (zoom * fit.scale) as f32,
                    bounds: TextBounds { left: c[0] as i32, top: c[1] as i32, right: (c[0] + c[2]) as i32, bottom: (c[1] + c[3]) as i32 },
                    default_color: Color::rgba(r, g, b, a),
                    custom_glyphs: &[],
                });
            }
            if let Err(e) = text.prepare(&self.device, &self.queue, &mut self.fonts, &mut self.atlas, &self.viewport, placed, &mut self.swash) {
                crate::note!(Warn, "render", "text was not prepared"; error = e);
            }
        }

    }

    /// `clear` shows wherever nothing is drawn.
    pub fn draw(&mut self, layers: &Layers, w: u32, h: u32, target: &wgpu::TextureView, clear: wgpu::Color) {
        self.draw_part(layers, Fit::new(w, h), w, h, target, clear);
    }

    /// The same for a window that shows only a part of the screen.
    pub fn draw_part(&mut self, layers: &Layers, fit: Fit, w: u32, h: u32, target: &wgpu::TextureView, clear: wgpu::Color) {
        self.frame += 1;
        self.queue.write_buffer(&self.view_buf, 0, bytemuck::cast_slice(&[w as f32, h as f32, 0.0, 0.0]));
        self.viewport.update(&self.queue, Resolution { width: w, height: h });

        // Quads, grouped into runs that share a picture.
        let mut inst: Vec<Instance> = vec![];
        let mut runs: [Vec<(Paint, std::ops::Range<u32>)>; LAYERS] = Default::default();
        let (mut glass, mut backdrop) = (false, 0);
        for (li, (layer, runs)) in layers.iter().zip(&mut runs).enumerate() {
            for (qi, q) in layer.quads.iter().enumerate() {
                let key = Self::key(q, fit.scale);
                if let Some(k) = &key {
                    if k.path.starts_with("side:") && !self.pictures.contains_key(k) {
                        let p = self.side_text(k, fit.scale as f32).unwrap_or(Picture::Failed);
                        self.pictures.insert(k.clone(), p);
                    }
                    match self.pictures.get_mut(k) {
                        Some(Picture::Ready { used, .. }) => *used = self.frame,
                        Some(_) => continue, // the tile's colour shows until it is ready
                        None => {
                            self.loader.request(k.clone());
                            self.pictures.insert(k.clone(), Picture::Loading);
                            continue;
                        }
                    }
                }
                let n = inst.len() as u32;
                inst.push(Instance {
                    rect: fit.rect(q.rect),
                    clip: fit.rect(q.clip),
                    c0: q.from,
                    c1: q.to,
                    params: [if matches!(q.kind, Kind::Light | Kind::Ring | Kind::Gloss) { q.dir[0] * fit.scale as f32 } else { q.dir[0] }, if q.kind == Kind::Pattern { fit.scale as f32 } else { q.dir[1] }, (q.radius * fit.scale) as f32, match q.kind {
                        Kind::Fill => 0.0,
                        Kind::Image => 1.0,
                        Kind::Shadow => 2.0,
                        Kind::Glass => 3.0,
                        Kind::Rim => 4.0,
                        Kind::Light => 5.0,
                        Kind::Ring => 6.0,
                        Kind::Pattern => 7.0,
                        Kind::Gloss => 8.0,
                        Kind::Arcs => 9.0,
                        Kind::Quarters => 10.0,
                        Kind::Orb => 11.0,
                    }],
                });
                let paint = match q.kind {
                    Kind::Glass | Kind::Rim => Paint::Glass,
                    Kind::Pattern => Paint::Pattern,
                    _ => Paint::Plain(key),
                };
                if paint == Paint::Glass {
                    glass = true;
                    // The size of a design unit there, which a zoomed group changes as well.
                    inst[n as usize].params[0] *= fit.scale as f32;
                }
                if li == 0 && qi < layer.backdrop {
                    backdrop = n + 1;
                }
                match runs.last_mut() {
                    Some((p, r)) if *p == paint => r.end = n + 1,
                    _ => runs.push((paint, n..n + 1)),
                }
            }
        }
        for i in layers.iter().flat_map(|l| &l.soon) {
            let k = Self::image_key(i, fit.scale);
            match self.pictures.get_mut(&k) {
                Some(Picture::Ready { used, .. }) => *used = self.frame,
                Some(_) => {}
                None => {
                    self.loader.request(k.clone());
                    self.pictures.insert(k, Picture::Loading);
                }
            }
        }
        if inst.len() * size_of::<Instance>() > self.instances.size() as usize {
            self.instances = instance_buffer(&self.device, inst.len().next_power_of_two());
        }
        self.queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(&inst));

        self.place_text(layers, fit, 0.0);

        let mut enc = self.device.create_command_encoder(&Default::default());
        if glass {
            self.copy_behind(&mut enc, &inst[..backdrop as usize], &runs[0], w, h);
        }
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(clear), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if self.cpu_only {
                pass.set_scissor_rect(0, 0, 4, 4);
            }
            for (runs, text) in runs.iter().zip(&self.text) {
                pass.set_bind_group(0, &self.view_bind, &[]);
                pass.set_vertex_buffer(0, self.instances.slice(..));
                for (p, r) in runs {
                    match (p, &self.behind) {
                        (Paint::Glass, Some(b)) => {
                            pass.set_pipeline(&self.glass().over);
                            pass.set_bind_group(1, &b.sharp.1, &[]);
                            pass.set_bind_group(2, &b.soft.1, &[]);
                        }
                        (Paint::Glass, None) => continue,
                        (Paint::Pattern, _) => pass.set_pipeline(self.pattern()),
                        (Paint::Plain(k), _) => {
                            pass.set_pipeline(&self.pipeline);
                            pass.set_bind_group(1, self.bind(k), &[]);
                        }
                    }
                    pass.draw(0..4, r.clone());
                }
                if let Err(e) = text.render(&self.atlas, &self.viewport, &mut pass) {
                    crate::note!(Warn, "render", "text was not drawn"; error = e);
                }
            }
        }
        self.queue.submit([enc.finish()]);
        self.trim();
    }

    fn bind(&self, k: &Option<Key>) -> &wgpu::BindGroup {
        match k.as_ref().map(|k| &self.pictures[k]) {
            Some(Picture::Ready { bind, .. }) => bind,
            _ => &self.white,
        }
    }

    /// Draw the first few quads once more, smaller and blurred, for the glass to look through.
    fn copy_behind(&mut self, enc: &mut wgpu::CommandEncoder, shows: &[Instance], runs: &[(Paint, std::ops::Range<u32>)], w: u32, h: u32) {
        let runs = || runs.iter().take_while(|(_, r)| r.start < shows.len() as u32);
        let pictures = || runs().filter_map(|(p, _)| if let Paint::Plain(k) = p { Some(k) } else { None });
        if self.behind.as_ref().is_some_and(|b| b.size == (w, h) && b.shows == shows && b.pictures.iter().eq(pictures())) {
            return;
        }
        let mut b = match self.behind.take().filter(|b| b.size == (w, h)) {
            Some(b) => b,
            None => {
                let make = |by: u32| {
                    let t = self.device.create_texture(&wgpu::TextureDescriptor {
                        label: Some("behind"),
                        size: wgpu::Extent3d { width: (w / by).max(1), height: (h / by).max(1), depth_or_array_layers: 1 },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: self.recipe.format,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                        texture_binding_view_dimension: None,
                    });
                    let v = t.create_view(&Default::default());
                    let entries = [wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&v) }];
                    let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.tex_layout, entries: &entries });
                    (v, bind)
                };
                Behind { size: (w, h), sharp: make(2), half_way: make(4), soft: make(4), shows: vec![], pictures: vec![] }
            }
        };
        (b.shows, b.pictures) = (shows.to_vec(), pictures().cloned().collect());
        let begin = |enc: &mut wgpu::CommandEncoder, view: &wgpu::TextureView| {
            enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("behind"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            })
            .forget_lifetime()
        };
        let mut pass = begin(enc, &b.sharp.0);
        pass.set_bind_group(0, &self.view_bind, &[]);
        pass.set_vertex_buffer(0, self.instances.slice(..));
        for (p, r) in runs() {
            match p {
                Paint::Glass => continue,
                Paint::Pattern => pass.set_pipeline(self.pattern()),
                Paint::Plain(k) => {
                    pass.set_pipeline(&self.pipeline);
                    pass.set_bind_group(1, self.bind(k), &[]);
                }
            }
            pass.draw(0..4, r.start..r.end.min(shows.len() as u32));
        }
        drop(pass);
        for (from, to, how) in [(&b.sharp, &b.half_way, &self.glass().across), (&b.half_way, &b.soft, &self.glass().down)] {
            let mut pass = begin(enc, &to.0);
            pass.set_pipeline(how);
            pass.set_bind_group(0, &self.view_bind, &[]);
            pass.set_bind_group(1, &from.1, &[]);
            pass.draw(0..3, 0..1);
        }
        self.behind = Some(b);
    }

    fn trim(&mut self) {
        self.atlas.trim();
        if self.shaped.len() > 600 {
            let now = self.frame;
            self.shaped.retain(|_, v| v.2 == now);
        }
        let mut total: usize = self.pictures.values().map(|p| if let Picture::Ready { bytes, .. } = p { *bytes } else { 0 }).sum();
        while total > BUDGET {
            let oldest = self
                .pictures
                .iter()
                .filter_map(|(k, p)| match p {
                    Picture::Ready { bytes, used, .. } if *used < self.frame => Some((*used, k.clone(), *bytes)),
                    _ => None,
                })
                .min_by_key(|x| x.0);
            let Some((_, k, bytes)) = oldest else { break };
            self.pictures.remove(&k);
            total -= bytes;
        }
    }
}
