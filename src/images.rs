//! Decodes and resizes pictures on worker threads, straight to the size they are drawn at.
use image::{RgbaImage, imageops};
use std::sync::{Arc, Mutex, mpsc};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    pub path: String,
    pub w: u32,
    pub h: u32,
}

pub type Done = (Key, Option<RgbaImage>);

const MISSING: &str = r#"<rect x="4" y="4" width="16" height="16"/>"#;

#[cfg(test)]
pub fn has_icon(name: &str) -> bool {
    icon_paths(name) != MISSING
}

/// Original line icons on a 24x24 grid.
fn icon_paths(name: &str) -> &'static str {
    match name {
        "pad" => r#"<path d="M7 8h10a4 4 0 0 1 4 4.5l-.5 4a2.2 2.2 0 0 1-4 .8L15 15H9l-1.500 2.300a2.200 2.200 0 0 1-4-.8l-.5-4A4 4 0 0 1 7 8z"/><path d="M8.500 10v3M7 11.500h3M15.500 10.800v.1M17 12.400v.1"/>"#,
        // The X of RX360, cut like the letter in its icon
        "mark" => r##"<path fill="#fff" stroke-width=".4" d="M2.500 3.200h4.700L12 9.300l4.800-6.100h4.700L14.400 12l7.100 8.800h-4.700L12 14.700l-4.800 6.100H2.500L9.600 12z"/>"##,
        "cross" => r#"<path d="M5 5l14 14M19 5L5 19"/>"#,
        "circle" => r#"<circle cx="12" cy="12" r="8"/>"#,
        "square" => r#"<path d="M5 5h14v14H5z"/>"#,
        "triangle" => r#"<path d="M12 4l9 15H3z"/>"#,
        // The button that was called Start
        "lines" => r#"<path d="M4 6.500h16M4 12h16M4 17.500h16"/>"#,
        "exit" => r#"<path d="M14 4H5v16h9M10 12h11M17 8l4 4-4 4"/>"#,
        "moon" => r#"<path d="M20 14.500A8.500 8.500 0 1 1 9.500 4a7 7 0 0 0 10.500 10.500z"/>"#,
        "close" => r#"<circle cx="12" cy="12" r="9"/><path d="M8.500 8.500l7 7M15.500 8.500l-7 7"/>"#,
        "clock" => r#"<circle cx="12" cy="12" r="9"/><path d="M12 7v5h4"/>"#,
        "disc" => r#"<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="2.500"/><path d="M7 12a5 5 0 0 1 5-5"/>"#,
        "people" => r#"<circle cx="9" cy="8" r="3.500"/><path d="M2.500 20c0-4 2.500-6.500 6.500-6.500s6.500 2.500 6.500 6.500M15 4.800a3.500 3.500 0 0 1 0 6.400M17.500 13.800c2.500.8 4 3 4 6.200"/>"#,
        "person" => r#"<circle cx="12" cy="8" r="4"/><path d="M4 21c0-4.500 3-7 8-7s8 2.500 8 7"/>"#,
        "globe" => r#"<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c5 5 5 13 0 18M12 3c-5 5-5 13 0 18"/>"#,
        "access" => r#"<circle cx="12" cy="12" r="9.500"/><circle cx="12" cy="7.300" r=".9"/><path d="M7 10l5 1 5-1M12 11v3.500M12 14.500l-2.500 4M12 14.500l2.500 4"/>"#,
        "play" => r#"<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M10 9l5 3-5 3z"/>"#,
        "film" => r#"<rect x="3" y="5" width="18" height="14"/><path d="M7.500 5v14M16.500 5v14M3 9.700h4.500M3 14.300h4.500M16.500 9.700H21M16.500 14.300H21"/>"#,
        "bag" => r#"<path d="M5 8h14l1 12H4zM8.500 10.500V7a3.500 3.500 0 0 1 7 0v3.500"/>"#,
        "note" => r#"<circle cx="7" cy="18" r="2.800"/><circle cx="17" cy="16" r="2.800"/><path d="M9.800 18V6l10-2v12"/>"#,
        "gear" => r#"<circle cx="12" cy="12" r="3.500"/><circle cx="12" cy="12" r="7"/><path d="M12 2.500V5M12 19v2.500M2.500 12H5M19 12h2.500M5.300 5.300L7 7M17 17l1.700 1.700M18.700 5.300L17 7M7 17l-1.700 1.700"/>"#,
        "screen" => r#"<rect x="3" y="4" width="18" height="12"/><path d="M8 20h8M12 16v4"/>"#,
        "brush" => r#"<path d="M20 3L10 13l2 2L22 5zM9 14c-3 0-3 3-6 5 4 2 9 1 9-2.500z"/>"#,
        "refresh" => r#"<path d="M20 12a8 8 0 1 1-2.500-5.800M20 3v5h-5"/>"#,
        "folder" => r#"<path d="M3 6h6l2 2.500h10V19H3z"/>"#,
        "down" => r#"<path d="M4 20h16M12 4v11M7 10.500l5 5 5-5"/>"#,
        "info" => r#"<circle cx="12" cy="12" r="9"/><path d="M12 11v6M12 7.500v.1"/>"#,
        "power" => r#"<path d="M12 3v9M7 6a8 8 0 1 0 10 0"/>"#,
        "sound" => r#"<path d="M4 9.500h4l5-4.500v14l-5-4.500H4zM16.500 9a4.500 4.500 0 0 1 0 6M19 6.500a8 8 0 0 1 0 11"/>"#,
        "pin" => r#"<path d="M9 4v6l-2 4v2h10v-2l-2-4V4M12 16v5M8 4h8"/>"#,
        "grid" => r#"<rect x="4" y="4" width="6.500" height="6.500"/><rect x="13.500" y="4" width="6.500" height="6.500"/><rect x="4" y="13.500" width="6.500" height="6.500"/><rect x="13.500" y="13.500" width="6.500" height="6.500"/>"#,
        "plus" => r#"<path d="M12 5v14M5 12h14"/>"#,
        "minus" => r#"<path d="M5 12h14"/>"#,
        "chevron" => r#"<path d="M6 9l6 6 6-6"/>"#,
        "tick" => r#"<path d="M5 13l4.500 4.500L19 7"/>"#,
        "hide" => r#"<path d="M3 12c4-7 14-7 18 0-4 7-14 7-18 0zM4 20L20 4"/><circle cx="12" cy="12" r="2.500"/>"#,
        "pencil" => r#"<path d="M4 20l1-5L16 4l4 4L9 19zM13.500 6.500l4 4"/>"#,
        "lock" => r#"<rect x="5" y="11" width="14" height="9.500" rx="1.500"/><path d="M8 11V7.500a4 4 0 0 1 8 0V11M12 14.700v2.300"/>"#,
        "trophy" => r#"<path d="M7 4h10v6a5 5 0 0 1-10 0zM7 6H3.500c0 3 1.500 5 3.800 5M17 6h3.500c0 3-1.500 5-3.800 5M12 15v4M8 20h8"/>"#,
        "cup" => r##"<path fill="#fff" stroke="none" d="M7.300 2.600h9.400v7.400a4.700 4.700 0 0 1-9.400 0z"/><path d="M7.300 5H4c0 3.200 1.400 5 3.700 5.300M16.700 5H20c0 3.200-1.400 5-3.700 5.300"/><path fill="#fff" stroke="none" d="M11 14h2v3.400h-2zM7.300 21.400c0-2.600 2-4.200 4.700-4.200s4.700 1.600 4.700 4.200z"/>"##,
        "bin" => r#"<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v5M14 11v5"/>"#,
        "swap" => r#"<path d="M4 8h15M15 4l4 4-4 4M20 16H5M9 12l-4 4 4 4"/>"#,
        "chat" => r#"<path d="M4 5h16v11H10l-5 4v-4H4z"/>"#,
        "previous" => r##"<path fill="#fff" d="M18 5v14L8 12zM6 5v14"/>"##,
        "next" => r##"<path fill="#fff" d="M6 5v14l10-7zM18 5v14"/>"##,
        "resume" => r##"<path fill="#fff" d="M8 5l11 7-11 7z"/>"##,
        "pause" => r##"<path fill="#fff" d="M7 5h3v14H7zM14 5h3v14h-3z"/>"##,
        "mute" => r#"<path d="M4 9.500h4l5-4.500v14l-5-4.500H4zM16.500 9.500l5 5M21.500 9.500l-5 5"/>"#,
        // Over a battery, with a dark edge around it
        "bolt" => r##"<path fill="#fff" stroke="none" d="M14 1.500L7.800 12.800h3.600L10 22.500l6.200-11.300h-3.600z"/>"##,
        "bolt-edge" => r##"<path fill="#fff" stroke-width="2.600" d="M14 1.500L7.800 12.800h3.600L10 22.500l6.200-11.300h-3.600z"/>"##,
        "search" => r#"<circle cx="10" cy="10" r="6.500"/><path d="M15 15l6 6"/>"#,
        _ => MISSING,
    }
}

fn icon(name: &str, w: u32, h: u32) -> Option<RgbaImage> {
    draw(icon_paths(name), w, h)
}

fn draw(shapes: &str, w: u32, h: u32) -> Option<RgbaImage> {
    use resvg::{tiny_skia, usvg};
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">{shapes}</svg>"##
    );
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).ok()?;
    let mut pix = tiny_skia::Pixmap::new(w, h)?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(w as f32 / 24.0, h as f32 / 24.0), &mut pix.as_mut());
    // White strokes only, so colour stays white and the shader applies alpha.
    RgbaImage::from_raw(w, h, pix.data().chunks_exact(4).flat_map(|p| [255, 255, 255, p[3]]).collect())
}

/// Fill for logos, stroke for the few drawn as lines.
fn logo(name: &str) -> Option<String> {
    let b = crate::brands::brand(name)?;
    let how = if b.lines { r##"stroke="#fff""## } else { r##"fill="#fff" stroke="none""## };
    Some(format!(r#"<path {how} d="{}"/>"#, b.path))
}

fn load(k: &Key) -> Option<RgbaImage> {
    if let Some(name) = k.path.strip_prefix("logo:") {
        return draw(&logo(name)?, k.w, k.h);
    }
    if let Some(name) = k.path.strip_prefix("icon:") {
        return icon(name, k.w, k.h);
    }
    if let Some(path) = k.path.strip_prefix("grey:") {
        return load(&Key { path: path.into(), ..*k }).map(|p| image::DynamicImage::ImageRgba8(p).grayscale().into_rgba8());
    }
    // Trust the contents over the extension: Steam names some PNG files .jpg.
    let img = image::ImageReader::open(&k.path).ok()?.with_guessed_format().ok()?.decode().ok()?;
    Some(fill(img, k.w, k.h))
}

/// The middle of a picture, in the shape of the place it goes. It is made smaller if it is larger than
/// that, but never larger: the graphics card does that while drawing, and a small picture stays small.
fn fill(img: image::DynamicImage, w: u32, h: u32) -> RgbaImage {
    let (iw, ih, tw, th) = (img.width() as u64, img.height() as u64, w as u64, h as u64);
    // What will not be seen goes first, so that no time is spent on it.
    let (cw, ch) = if iw * th > ih * tw { ((ih * tw).div_ceil(th), ih) } else { (iw, (iw * th).div_ceil(tw)) };
    let seen = img.crop_imm(((iw - cw) / 2) as u32, ((ih - ch) / 2) as u32, cw as u32, ch as u32);
    if cw <= tw { seen.into_rgba8() } else { seen.resize_exact(w, h, imageops::FilterType::Triangle).into_rgba8() }
}

pub struct Loader {
    tx: mpsc::Sender<Key>,
    pub rx: mpsc::Receiver<Done>,
}

impl Loader {
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
        let (tx, jobs) = mpsc::channel::<Key>();
        let (done, rx) = mpsc::channel();
        let (jobs, wake) = (Arc::new(Mutex::new(jobs)), Arc::new(wake));
        for _ in 0..std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(1, 4)) {
            let (jobs, done, wake) = (jobs.clone(), done.clone(), wake.clone());
            std::thread::spawn(move || {
                loop {
                    let Ok(k) = jobs.lock().unwrap().recv() else { return };
                    let img = load(&k);
                    if done.send((k, img)).is_err() {
                        return;
                    }
                    wake();
                }
            });
        }
        Self { tx, rx }
    }
    pub fn request(&self, k: Key) {
        let _ = self.tx.send(k);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_in_the_layout_draws_something() {
        for t in crate::state::Layout::built_in().tabs.iter().flat_map(|t| &t.tiles) {
            if let Some(l) = &t.logo {
                let img = draw(&logo(l).unwrap_or_else(|| panic!("{l} is missing")), 48, 48).unwrap();
                assert!(img.pixels().any(|p| p[3] > 200), "{l} is empty");
                assert!(img.pixels().any(|p| p[3] == 0), "{l} is a solid block");
            }
            let Some(name) = &t.icon else { continue };
            assert!(has_icon(name), "{name} is missing");
            assert!(icon(name, 48, 48).unwrap().pixels().any(|p| p[3] > 200), "{name} is empty");
        }
    }

    #[test]
    fn a_picture_can_be_shown_without_its_colours() {
        let f = std::env::temp_dir().join(format!("rx360-grey-{}.png", std::process::id()));
        RgbaImage::from_pixel(8, 8, image::Rgba([200, 20, 20, 255])).save(&f).unwrap();
        let k = |p: &str| Key { path: format!("{p}{}", f.display()), w: 8, h: 8 };
        assert_eq!(load(&k("")).unwrap()[(3, 3)].0, [200, 20, 20, 255]);
        let [r, g, b, a] = load(&k("grey:")).unwrap()[(3, 3)].0;
        assert!(r == g && g == b && a == 255 && r > 20, "{r} {g} {b}");
        std::fs::remove_file(f).unwrap();
    }

    #[test]
    fn a_picture_fills_its_place_and_is_never_made_larger() {
        // Red on the left, green in the middle, blue on the right.
        let wide = |w: u32, h: u32| image::DynamicImage::ImageRgba8(RgbaImage::from_fn(w, h, |x, _| image::Rgba(if x < w / 4 { [255, 0, 0, 255] } else if x < w * 3 / 4 { [0, 255, 0, 255] } else { [0, 0, 255, 255] })));
        let green = |i: &RgbaImage| i.pixels().all(|p| p.0 == [0, 255, 0, 255]);
        let small = fill(wide(80, 20), 40, 20);
        assert_eq!((small.dimensions(), green(&small)), ((40, 20), true), "only the middle");
        let shrunk = fill(wide(800, 200), 40, 20);
        assert_eq!((shrunk.dimensions(), green(&shrunk)), ((40, 20), true));
        let huge = fill(wide(80, 20), 4000, 2000);
        assert_eq!((huge.dimensions(), green(&huge)), ((40, 20), true), "the graphics card enlarges it");
        assert_eq!(fill(wide(20, 90), 10, 10).dimensions(), (10, 10), "a tall one");
        assert_eq!(fill(wide(1, 900), 300, 1).dimensions(), (1, 1), "something is always left");
    }

    #[test]
    fn bad_files_are_reported_not_fatal() {
        assert!(load(&Key { path: "Cargo.toml".into(), w: 8, h: 8 }).is_none());
        assert!(load(&Key { path: "nope.png".into(), w: 8, h: 8 }).is_none());
    }
}
