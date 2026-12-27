#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod anim;
mod art;
mod audio;
mod guide;
mod images;
mod input;
mod library;
mod osk;
mod pace;
mod pad;
mod picker;
mod platform;
mod render;
mod scene;
mod shot;
mod state;

use render::{Fit, Renderer};
use scene::Hit;
use state::{Action, Effect, Layout, Settings, State, Wake};
use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{Key, NamedKey},
    window::{Fullscreen, Window, WindowId, WindowLevel},
};

pub enum Msg {
    /// From a controller.
    Pad(input::Event),
    /// The keyboard shortcut that works everywhere.
    Hotkey,
    Art(art::Found),
    Grid(u64, picker::Reply),
    Picture,
    Games(Vec<library::Game>),
}

/// The user's own pictures: `tiles/<tile id>.png` and `background.png` (or .jpg).
pub fn find_pictures(dir: &std::path::Path) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for d in [dir.to_path_buf(), dir.join("tiles")] {
        for p in fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()) {
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            if let (Some(stem), "png" | "jpg" | "jpeg") = (p.file_stem().and_then(|s| s.to_str()), ext.as_str()) {
                out.insert(stem.to_string(), p.to_string_lossy().into_owned());
            }
        }
    }
    out
}

/// A windowed program has no console, so say what went wrong where it will be seen.
fn report(dir: &std::path::Path, msg: &str) {
    let _ = fs::write(dir.join("error.log"), msg);
    platform::alert(msg);
}

/// A window and what is drawn into it.
struct View {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
}

impl View {
    fn new(gpu: &Gpu, window: Arc<Window>, surface: wgpu::Surface<'static>, see_through: bool) -> Result<Self, String> {
        let caps = surface.get_capabilities(&gpu.adapter);
        let size = window.inner_size();
        let mut config =
            surface.get_default_config(&gpu.adapter, size.width.max(1), size.height.max(1)).ok_or("this GPU cannot draw to the window")?;
        config.format = caps.formats.iter().copied().find(|f| !f.is_srgb()).ok_or("no usable window format")?;
        // V-sync, strictly: every refresh gets one whole frame, at whatever rate the screen runs.
        config.present_mode = wgpu::PresentMode::Fifo;
        config.desired_maximum_frame_latency = pace::frames_in_flight(refresh_rate(&window));
        // Without this the Guide still works, on black instead of over a dimmed game.
        if see_through && caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::PreMultiplied) {
            config.alpha_mode = wgpu::CompositeAlphaMode::PreMultiplied;
        }
        surface.configure(&gpu.device, &config);
        Ok(Self { window, surface, config })
    }

    fn resize(&mut self, device: &wgpu::Device, w: u32, h: u32) {
        (self.config.width, self.config.height) = (w, h);
        self.surface.configure(device, &self.config);
    }
}

fn refresh_rate(w: &Window) -> f64 {
    w.current_monitor().and_then(|m| m.refresh_rate_millihertz()).map_or(60.0, |m| m as f64 / 1000.0)
}

struct Gpu {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    name: String,
    device: wgpu::Device,
}

struct Gfx {
    gpu: Gpu,
    main: View,
    /// The Guide's own window. It exists only while the Guide is open over a game.
    overlay: Option<View>,
    renderer: Renderer,
}

impl Gfx {
    fn view(&mut self, id: WindowId) -> Option<&mut View> {
        std::iter::once(&mut self.main).chain(&mut self.overlay).find(|v| v.window.id() == id)
    }
}

struct App {
    dir: PathBuf,
    t0: Instant,
    state: State,
    pictures: HashMap<String, String>,
    proxy: EventLoopProxy<Msg>,
    sounds: mpsc::Sender<audio::Sound>,
    /// Whether controllers should steer the launcher.
    live: Arc<AtomicBool>,
    pacer: pace::Pacer,
    meter: pace::Meter,
    meter_shown: f64,
    hz: f64,
    /// Letters and artwork still to prepare for screens not seen yet.
    warm: bool,
    main_focus: bool,
    overlay_focus: bool,
    /// What was in front when the Guide opened.
    front: Option<platform::Front>,
    hidden: bool,
    pointer: Option<(f64, f64)>,
    /// The window the pointer was last in.
    pointer_in: Option<WindowId>,
    shift: bool,
    ctrl: bool,
    gfx: Option<Gfx>,
}

/// List the games at once, then fill in missing artwork as it arrives.
fn scan(dir: PathBuf, proxy: EventLoopProxy<Msg>, download: bool, key: String) {
    std::thread::spawn(move || {
        let art = dir.join("art");
        let mut games = library::load(&dir);
        let missing = art::use_saved(&art, &mut games);
        if proxy.send_event(Msg::Games(games)).is_ok() && download {
            art::download(art::Sites::default(), &key, &art, missing, |f| proxy.send_event(Msg::Art(f)).is_ok());
        }
    });
}

impl App {
    fn now(&self) -> f64 {
        self.t0.elapsed().as_secs_f64()
    }

    fn scan(&self, download: bool) {
        scan(self.dir.clone(), self.proxy.clone(), download, self.state.settings.steamgriddb_key.clone());
    }

    fn redraw(&self) {
        let Some(g) = &self.gfx else { return };
        // One window at a time: each waits for the screen, so drawing both would halve the frame rate.
        // While the Guide covers a game, the launcher behind it can wait.
        match &g.overlay {
            Some(o) => o.window.request_redraw(),
            None if !self.hidden => g.main.window.request_redraw(),
            None => {}
        }
    }

    fn show_pointer(&self, on: bool) {
        for v in self.gfx.iter().flat_map(|g| std::iter::once(&g.main).chain(&g.overlay)) {
            v.window.set_cursor_visible(on);
        }
    }

    fn set_focus(&mut self, main: bool, overlay: bool) {
        (self.main_focus, self.overlay_focus) = (main, overlay);
        self.live.store(main || overlay, Ordering::Relaxed);
    }

    fn act(&mut self, a: Action, el: &ActiveEventLoop) {
        let now = self.now();
        if a == Action::Guide {
            // Nothing is drawn while minimised, so an earlier close may still be waiting.
            self.state.tick(now);
            self.effects(el);
            self.state.guide_press(!self.main_focus, now);
        } else {
            self.state.input(a, now);
        }
        self.after(el);
    }

    fn after(&mut self, el: &ActiveEventLoop) {
        self.effects(el);
        self.redraw();
    }

    fn effects(&mut self, el: &ActiveEventLoop) {
        for e in self.state.take_effects() {
            let now = self.now();
            match e {
                Effect::Play(s) => drop(self.sounds.send(s)),
                Effect::Open { target, args, game } => match platform::open(&target, &args) {
                    Ok(()) if game && self.state.settings.minimise_on_launch => {
                        if let Some(g) = &self.gfx {
                            g.main.window.set_minimized(true);
                        }
                    }
                    Ok(()) => {}
                    Err(e) => self.state.say(format!("Could not open that: {e}"), now),
                },
                Effect::SaveSettings => {
                    let json = serde_json::to_string_pretty(&self.state.settings).unwrap();
                    // Written beside the old file and swapped in, so a crash cannot leave half a file.
                    let tmp = self.dir.join("settings.json.tmp");
                    if let Err(e) = fs::write(&tmp, json).and_then(|_| fs::rename(&tmp, self.dir.join("settings.json"))) {
                        self.state.say(format!("Settings were not saved: {e}"), now);
                    }
                }
                Effect::Fullscreen(on) => {
                    if let Some(g) = &self.gfx {
                        g.main.window.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
                    }
                }
                Effect::Rescan => {
                    self.pictures = find_pictures(&self.dir);
                    if let Some(g) = &mut self.gfx {
                        g.renderer.forget_pictures();
                    }
                    art::retry_all(&self.dir.join("art"));
                    self.scan(self.state.settings.download_artwork);
                }
                Effect::GetArtwork => self.scan(true),
                Effect::Grid(ticket, ask) => {
                    let (dir, key, proxy) = (self.dir.join("art"), self.state.settings.steamgriddb_key.clone(), self.proxy.clone());
                    std::thread::spawn(move || art::ask(art::Sites::default(), &key, &dir, ask, |r| proxy.send_event(Msg::Grid(ticket, r)).is_ok()));
                }
                Effect::PasteKey => {
                    self.state.use_key(platform::clipboard(), now);
                    // SteamGridDB may have what Steam did not.
                    if !self.state.settings.steamgriddb_key.is_empty() && self.state.settings.download_artwork {
                        art::retry_all(&self.dir.join("art"));
                        self.scan(true);
                    }
                    // Saving the key and asking the first question.
                    return self.effects(el);
                }
                Effect::DataFolder => {
                    let _ = fs::write(self.dir.join("layout.example.json"), include_str!("../assets/layout.json"));
                    if let Err(e) = platform::open(&self.dir.to_string_lossy(), "") {
                        self.state.say(format!("Could not open the folder: {e}"), now);
                    }
                }
                Effect::GuideShown { over_game: false } => self.state.clock = platform::clock(),
                Effect::GuideShown { over_game: true } => {
                    // Even if Windows keeps the game in front, the controller belongs to the Guide now.
                    self.live.store(true, Ordering::Relaxed);
                    self.state.clock = platform::clock();
                    self.front = platform::front();
                    if let Err(e) = self.open_overlay(el) {
                        eprintln!("guide window: {e}");
                        self.state.guide = None;
                    }
                }
                Effect::GuideGone { back_to_game } => {
                    let front = self.front.take();
                    if back_to_game && let Some(f) = front {
                        platform::give_back(f);
                    }
                    if let Some(g) = &mut self.gfx {
                        g.overlay = None;
                    }
                    self.set_focus(self.main_focus, false);
                }
                Effect::ShowLauncher => {
                    if let Some(g) = &self.gfx {
                        g.main.window.set_minimized(false);
                        g.main.window.focus_window();
                        platform::take_front(&g.main.window);
                    }
                }
                Effect::Media(k) => platform::media(k),
                Effect::Exit => el.exit(),
            }
        }
    }

    /// A borderless, see-through window above everything on the game's screen.
    fn open_overlay(&mut self, el: &ActiveEventLoop) -> Result<(), String> {
        let now = self.now();
        let Some(g) = &mut self.gfx else { return Ok(()) };
        let screen = self
            .front
            .and_then(|f| {
                el.available_monitors().find(|m| {
                    let (p, s) = (m.position(), m.size());
                    (p.x..p.x + s.width as i32).contains(&f.centre.0) && (p.y..p.y + s.height as i32).contains(&f.centre.1)
                })
            })
            .or_else(|| g.main.window.current_monitor())
            .or_else(|| el.available_monitors().next())
            .ok_or("no screen found")?;
        let attrs = Window::default_attributes()
            .with_title("Metro360 Guide")
            .with_visible(false)
            .with_transparent(true)
            .with_decorations(false)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_inner_size(screen.size())
            .with_position(screen.position());
        #[cfg(windows)]
        let attrs = {
            use winit::platform::windows::WindowAttributesExtWindows;
            attrs.with_skip_taskbar(true).with_drag_and_drop(false)
        };
        let window = Arc::new(el.create_window(attrs).map_err(|e| e.to_string())?);
        let surface = g.gpu.instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
        let view = View::new(&g.gpu, window.clone(), surface, true)?;
        if view.config.format != g.main.config.format {
            return Err("the two windows need different colour formats".into());
        }
        g.overlay = Some(view);
        // Making the window took a moment: play the opening from its first frame.
        if let Some(gd) = &mut self.state.guide {
            gd.opened = now;
        }
        self.pointer = None;
        self.paint(window.id());
        window.set_visible(true);
        window.focus_window();
        platform::take_front(&window);
        Ok(())
    }

    fn key(&mut self, ev: KeyEvent, el: &ActiveEventLoop) {
        if ev.state != ElementState::Pressed {
            return;
        }
        let typing = self.state.typing();
        // With a real keyboard, Enter means search even if the on-screen one is up.
        if ev.logical_key == Key::Named(NamedKey::Enter) && self.state.osk.is_some() {
            let now = self.now();
            self.state.submit_search(now);
            return self.after(el);
        }
        let a = match &ev.logical_key {
            Key::Named(n) => match n {
                NamedKey::ArrowLeft => Action::Left,
                NamedKey::ArrowRight => Action::Right,
                NamedKey::ArrowUp => Action::Up,
                NamedKey::ArrowDown => Action::Down,
                NamedKey::Enter if !ev.repeat => Action::Activate,
                NamedKey::Escape if !ev.repeat => Action::Back,
                NamedKey::Home if !ev.repeat => Action::Guide,
                NamedKey::F3 if !ev.repeat => {
                    self.state.meter = if self.state.meter.is_some() { None } else { Some("Measuring".into()) };
                    self.meter = pace::Meter::default();
                    return self.redraw();
                }
                NamedKey::PageUp => Action::PrevTab,
                NamedKey::PageDown => Action::NextTab,
                NamedKey::Tab => if self.shift { Action::PrevTab } else { Action::NextTab },
                NamedKey::Backspace if typing => {
                    self.state.delete_char();
                    return self.redraw();
                }
                NamedKey::Backspace if !ev.repeat => Action::Back,
                NamedKey::Space if typing => {
                    self.state.type_char(' ');
                    return self.redraw();
                }
                NamedKey::Space if !ev.repeat => Action::Activate,
                _ => return,
            },
            Key::Character(c) if self.ctrl && c.eq_ignore_ascii_case("v") => {
                let now = self.now();
                if matches!(&self.state.picker, Some(picker::Picker { stage: picker::Stage::NeedKey { .. }, .. })) {
                    self.state.input(Action::Details, now);
                } else if typing {
                    platform::clipboard().iter().flat_map(|t| t.chars()).for_each(|c| self.state.type_char(c));
                }
                return self.after(el);
            }
            Key::Character(_) if self.ctrl => return,
            Key::Character(_) if typing => {
                ev.text.iter().flat_map(|t| t.chars()).for_each(|c| self.state.type_char(c));
                return self.redraw();
            }
            Key::Character(c) => match c.to_lowercase().as_str() {
                "a" => Action::Left,
                "d" => Action::Right,
                "w" => Action::Up,
                "s" => Action::Down,
                "q" => Action::PrevTab,
                "e" => Action::NextTab,
                "b" if !ev.repeat => Action::Back,
                "x" if !ev.repeat => Action::Details,
                "y" | "f" if !ev.repeat => Action::Search,
                _ => return,
            },
            _ => return,
        };
        self.show_pointer(false);
        self.act(a, el);
    }

    fn hit(&self) -> Option<Hit> {
        let g = self.gfx.as_ref()?;
        let (x, y) = self.pointer?;
        let over = g.overlay.as_ref().filter(|o| Some(o.window.id()) == self.pointer_in);
        // While the Guide covers a game, a launcher window left visible behind it is out of reach.
        if over.is_none() && g.overlay.is_some() {
            return None;
        }
        let c = &over.unwrap_or(&g.main).config;
        let f = Fit::new(c.width, c.height);
        scene::hit(&self.state, (x - f.x) / f.scale, (y - f.y) / f.scale, self.now())
    }

    fn hover(&mut self) {
        let now = self.now();
        match self.hit() {
            Some(Hit::Tile(i)) => self.state.set_focus(i, now),
            Some(Hit::Game(i)) => self.state.select_game(i, false, now),
            Some(Hit::GuideRow(i)) => self.state.guide_row(i, now),
            Some(Hit::Key(r, c)) => self.state.osk_point(r, c),
            Some(Hit::Pick(i)) => self.state.picker_select(i, false, now),
            _ => {}
        }
    }

    fn draw(&mut self, id: WindowId, el: &ActiveEventLoop) {
        let now = self.now();
        self.state.tick(now);
        self.effects(el);
        self.paint(id);
    }

    fn paint(&mut self, id: WindowId) {
        use wgpu::CurrentSurfaceTexture as T;
        let hidden = self.hidden;
        let Some(g) = &mut self.gfx else { return };
        let overlay = g.main.window.id() != id;
        // The Guide's window may have closed since this redraw was asked for.
        let Some(v) = std::iter::once(&mut g.main).chain(&mut g.overlay).find(|v| v.window.id() == id) else { return };
        if (hidden && !overlay) || v.config.width == 0 || v.config.height == 0 {
            return;
        }
        let frame = match v.surface.get_current_texture() {
            T::Success(f) | T::Suboptimal(f) => f,
            T::Lost => {
                match g.gpu.instance.create_surface(v.window.clone()) {
                    Ok(s) => v.surface = s,
                    Err(e) => return eprintln!("surface: {e}"),
                }
                v.surface.configure(&g.gpu.device, &v.config);
                return v.window.request_redraw();
            }
            T::Outdated => {
                v.surface.configure(&g.gpu.device, &v.config);
                return v.window.request_redraw();
            }
            T::Timeout | T::Occluded | T::Validation => return,
        };
        let more = g.renderer.receive();
        // The wait for the screen is over, so this is the closest thing to when the frame will show.
        let now = self.pacer.next(self.t0.elapsed().as_secs_f64(), 1.0 / self.hz);
        if self.state.meter.is_some() {
            let real = self.t0.elapsed().as_secs_f64();
            self.meter.frame(real);
            if real - self.meter_shown > 0.25
                && let Some((fps, worst)) = self.meter.read()
            {
                self.meter_shown = real;
                self.state.meter = Some(format!("{fps:.0} fps on a {:.0} Hz screen, longest gap {worst:.1} ms, {}", self.hz, g.gpu.name));
            }
        }
        let (layers, clear) = if overlay {
            (scene::build_overlay(&self.state, now), wgpu::Color::TRANSPARENT)
        } else {
            (scene::build(&self.state, &|id| self.pictures.get(id).cloned(), now), wgpu::Color::BLACK)
        };
        g.renderer.draw(&layers, v.config.width, v.config.height, &frame.texture.create_view(&Default::default()), clear);
        v.window.pre_present_notify();
        g.renderer.queue.present(frame);
        if more {
            v.window.request_redraw();
        }
    }

    /// Get ready for the screens that could come next, while nothing is moving.
    fn prepare(&mut self) {
        let Some(g) = &mut self.gfx else { return };
        for l in scene::upcoming(&self.state, &|id| self.pictures.get(id).cloned()) {
            g.renderer.warm(&l, g.main.config.width, g.main.config.height);
        }
        self.warm = false;
    }

    /// DirectX 12 first on Windows, then the others, so one bad driver does not stop the launcher.
    fn open_window(&self, el: &ActiveEventLoop) -> Result<Gfx, String> {
        use wgpu::Backends as B;
        let mut problems = String::new();
        for (name, b) in [("DirectX 12", B::DX12), ("Vulkan", B::VULKAN), ("OpenGL", B::GL)] {
            if !wgpu::Instance::enabled_backend_features().contains(b) {
                continue;
            }
            match self.open_with(el, b) {
                Ok(g) => return Ok(g),
                Err(e) => problems += &format!("{name}: {e}\n"),
            }
        }
        Err(problems)
    }

    fn open_with(&self, el: &ActiveEventLoop, backends: wgpu::Backends) -> Result<Gfx, Box<dyn std::error::Error>> {
        let attrs = Window::default_attributes()
            .with_title("Metro360")
            .with_visible(false) // until there is something to show
            .with_inner_size(LogicalSize::new(1280.0, 720.0))
            .with_min_inner_size(LogicalSize::new(480.0, 270.0))
            .with_fullscreen(self.state.settings.fullscreen.then_some(Fullscreen::Borderless(None)));
        let window = Arc::new(el.create_window(attrs)?);
        let mut desc = wgpu::InstanceDescriptor { backends, ..wgpu::InstanceDescriptor::new_without_display_handle() };
        // The only DirectX 12 mode in which a window can be see-through, which the Guide needs.
        desc.backend_options.dx12.presentation_system = wgpu::Dx12SwapchainKind::DxgiFromVisual;
        let instance = wgpu::Instance::new(desc);
        let surface = instance.create_surface(window.clone())?;
        let (info, device, queue, adapter) = shot::gpu(&instance, Some(&surface), backends, platform::screen_gpu(&window))?;
        let gpu = Gpu { instance, adapter, name: info.name, device };
        let main = View::new(&gpu, window, surface, false)?;
        let proxy = self.proxy.clone();
        let loader = images::Loader::new(move || drop(proxy.send_event(Msg::Picture)));
        let renderer = Renderer::new(gpu.device.clone(), queue, main.config.format, loader);
        main.window.set_visible(true);
        Ok(Gfx { gpu, main, overlay: None, renderer })
    }
}

impl ApplicationHandler<Msg> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.gfx.is_some() {
            return;
        }
        match self.open_window(el) {
            Ok(g) => {
                self.hz = refresh_rate(&g.main.window);
                self.gfx = Some(g);
            }
            Err(e) => {
                report(&self.dir, &format!("Metro360 could not start the graphics.\n\n{e}"));
                return el.exit();
            }
        }
        self.prepare();
        self.warm = true; // again once the games are known
        // Start-up work is over: play the entrance from its first frame.
        self.state.entrance.start = self.now();
        self.after(el);
    }

    fn user_event(&mut self, el: &ActiveEventLoop, m: Msg) {
        match m {
            Msg::Hotkey => self.act(Action::Guide, el),
            Msg::Pad(input::Event::Action(a)) => {
                self.show_pointer(false);
                if a == Action::Activate && self.state.typing() && self.state.osk.is_none() {
                    let now = self.now();
                    self.state.open_osk(now);
                    return self.after(el);
                }
                self.act(a, el);
            }
            Msg::Pad(input::Event::Pads(p)) => {
                let now = self.now();
                self.state.set_pads(p, now);
                self.redraw();
            }
            Msg::Art(f) => {
                self.state.set_art(&f.target, f.cover, f.wide);
                self.redraw();
            }
            Msg::Grid(ticket, r) => {
                let now = self.now();
                self.state.grid_reply(ticket, r, now);
                self.after(el);
            }
            Msg::Picture => self.redraw(),
            Msg::Games(g) => {
                self.state.set_games(g);
                self.warm = true;
                self.redraw();
            }
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, ev: WindowEvent) {
        // Events also arrive from windows that are already gone.
        let Some(g) = self.gfx.as_mut() else { return };
        let overlay = g.main.window.id() != id;
        if g.view(id).is_none() {
            return;
        }
        match ev {
            WindowEvent::CloseRequested if overlay => self.act(Action::Back, el),
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Focused(f) => {
                let had = if overlay { self.overlay_focus } else { self.main_focus };
                if overlay { self.set_focus(self.main_focus, f) } else { self.set_focus(f, self.overlay_focus) }
                // Switching to something else puts the Guide away.
                if had && !f && self.state.guide.as_ref().is_some_and(|g| g.over_game == overlay) {
                    let now = self.now();
                    self.state.close_guide(false, now);
                }
                self.after(el);
            }
            WindowEvent::Occluded(o) if !overlay => {
                self.hidden = o;
                if !o {
                    g.main.window.request_redraw();
                }
            }
            WindowEvent::Resized(s) => {
                // Windows reports a minimised window as 0x0.
                let empty = s.width == 0 || s.height == 0;
                if !overlay {
                    self.hidden = empty;
                }
                if !empty {
                    let device = g.gpu.device.clone();
                    if let Some(v) = g.view(id) {
                        v.resize(&device, s.width, s.height);
                        v.window.request_redraw();
                    }
                }
                self.warm |= !overlay;
            }
            // Perhaps onto another screen, with another refresh rate.
            WindowEvent::Moved(_) if !overlay => {
                let hz = refresh_rate(&g.main.window);
                if hz != self.hz {
                    self.hz = hz;
                    g.main.config.desired_maximum_frame_latency = pace::frames_in_flight(hz);
                    g.main.surface.configure(&g.gpu.device, &g.main.config);
                    self.redraw();
                }
            }
            WindowEvent::ModifiersChanged(m) => {
                self.shift = m.state().shift_key();
                // Many keyboards send Ctrl + Alt for AltGr, which types ordinary letters.
                self.ctrl = m.state().control_key() && !m.state().alt_key();
            }
            WindowEvent::KeyboardInput { event, .. } => self.key(event, el),
            WindowEvent::CursorMoved { position, .. } => {
                // The system also reports a pointer that is merely sitting there, such as when
                // the window opens. Only real movement may take the focus.
                let at = (position.x, position.y);
                if self.pointer_in.replace(id) != Some(id) {
                    self.pointer = None;
                }
                if self.pointer.replace(at).is_some_and(|old| old != at) {
                    self.show_pointer(true);
                    self.hover();
                    self.after(el);
                }
            }
            WindowEvent::MouseWheel { delta, .. } if self.state.games_open && self.state.guide.is_none() => {
                let y = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y as f64,
                    MouseScrollDelta::PixelDelta(p) => p.y,
                };
                if y != 0.0 {
                    self.act(if y > 0.0 { Action::Left } else { Action::Right }, el);
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button, .. } => match (button, self.hit()) {
                (MouseButton::Left, Some(Hit::Tab(i))) => {
                    let now = self.now();
                    self.state.go_tab(i, now);
                    self.after(el);
                }
                (MouseButton::Left, Some(Hit::GuidePage(p))) => {
                    let now = self.now();
                    self.state.guide_page(p, now);
                    self.after(el);
                }
                (MouseButton::Left, Some(_)) => {
                    self.hover();
                    self.act(Action::Activate, el);
                }
                (MouseButton::Right | MouseButton::Back, _) => self.act(Action::Back, el),
                _ => {}
            },
            WindowEvent::RedrawRequested => self.draw(id, el),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let now = self.now();
        let guide = self.state.guide.is_some();
        if guide {
            let clock = platform::clock();
            if clock != self.state.clock {
                self.state.clock = clock;
                self.redraw();
            }
        }
        let overlay = self.gfx.as_ref().is_some_and(|g| g.overlay.is_some());
        let rest = match self.state.wake(now) {
            _ if self.hidden && !overlay => None,
            Wake::Never => None,
            Wake::At(t) if t > now => Some(t - now),
            Wake::Now | Wake::At(_) => {
                self.redraw();
                None
            }
        };
        if self.warm && self.state.wake(now) == Wake::Never && !self.hidden {
            self.prepare();
        }
        // The Guide shows the time, so look at it now and then while it is open.
        let rest = if guide && !(self.hidden && !overlay) { Some(rest.unwrap_or(5.0).min(5.0)) } else { rest };
        el.set_control_flow(rest.map_or(ControlFlow::Wait, |s| ControlFlow::WaitUntil(Instant::now() + Duration::from_secs_f64(s))));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--shot" || a == "--bench") {
        if let Err(e) = shot::run(&args) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    let dir = platform::data_dir();
    let _ = fs::create_dir_all(dir.join("tiles"));
    let log = dir.clone();
    std::panic::set_hook(Box::new(move |p| report(&log, &format!("Metro360 stopped working.\n\n{p}"))));
    let settings_file = dir.join("settings.json");
    let settings: Settings = fs::read_to_string(&settings_file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let mut problem = None;
    let layout = match fs::read_to_string(dir.join("layout.json")) {
        Ok(t) => Layout::parse(&t).unwrap_or_else(|e| {
            problem = Some(format!("layout.json ignored: {e}"));
            Layout::built_in()
        }),
        Err(_) => Layout::built_in(),
    };

    let el = EventLoop::<Msg>::with_user_event().build().expect("event loop");
    let proxy = el.create_proxy();
    let shared = input::Shared::default();
    let live = shared.live.clone();
    live.store(true, Ordering::Relaxed);
    let pad = proxy.clone();
    input::start(shared, move |e| pad.send_event(Msg::Pad(e)).is_ok());
    let press = proxy.clone();
    platform::watch_hotkey(move || press.send_event(Msg::Hotkey).is_ok());
    scan(dir.clone(), proxy.clone(), settings.download_artwork, settings.steamgriddb_key.clone());
    art::clear_previews(&dir.join("art"));
    let mut state = State::new(layout, settings, 0.0);
    if let Some(p) = problem {
        state.say(p, 0.0);
    }
    if args.iter().any(|a| a == "--windowed") {
        state.settings.fullscreen = false;
    }
    let mut app = App {
        pictures: find_pictures(&dir),
        dir,
        t0: Instant::now(),
        state,
        proxy,
        sounds: audio::start(),
        live,
        pacer: Default::default(),
        meter: Default::default(),
        meter_shown: 0.0,
        hz: 60.0,
        warm: false,
        main_focus: true,
        overlay_focus: false,
        front: None,
        hidden: false,
        pointer: None,
        pointer_in: None,
        shift: false,
        ctrl: false,
        gfx: None,
    };
    el.run_app(&mut app).expect("event loop");
}
