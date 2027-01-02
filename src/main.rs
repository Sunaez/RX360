#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod accounts;
mod achievements;
mod anim;
mod apps;
mod art;
mod audio;
mod battery;
mod brands;
mod friends;
mod gamer;
mod emu;
mod guide;
mod images;
mod input;
mod interlude;
mod joining;
mod keys;
mod lang;
mod library;
mod liner;
mod log;
mod lists;
mod looks;
mod media;
mod notice;
mod osk;
mod pace;
mod pack;
mod pad;
mod people;
mod picker;
mod platform;
mod play;
mod ps2;
mod ps3;
mod recall;
mod render;
mod report;
mod saver;
mod scene;
mod screens;
mod seats;
mod setup;
mod settings;
mod shelf;
mod shot;
mod state;
#[cfg_attr(not(windows), allow(dead_code))]
mod stores;
mod times;
mod tube;
mod update;
mod xbox;

use emu::own::Console;
use library::Game;
use lists::{File, Keys};
use render::{Fit, Renderer};
use state::{Action, Effect, Hit, Layout, Own, Place, Settings, State, Wake, What};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, StartCause, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{Key, NamedKey},
    monitor::MonitorHandle,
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
    Games(Vec<Game>),
    Apps(Vec<Game>),
    Icon(String, PathBuf),
    Info(Vec<(String, Arc<library::Info>)>),
    Hero(String, PathBuf),
    /// With the `turn` it was asked in.
    Friends(u64, friends::Reply),
    Achievements(u64, achievements::Reply),
    /// A file with a profile was looked through.
    Pack(Result<Box<pack::Pack>, String>),
    Exported(Result<PathBuf, String>),
    Imported { pack: Box<pack::Pack>, new: bool, result: Result<usize, String> },
    Steam(Vec<accounts::Account>, Option<u64>),
    Gamer(gamer::Reply),
    Tube(tube::Event),
    Liner(setup::Event),
    Update(update::Event),
    Xbox(xbox::work::Event),
    Ps2(ps2::work::Event),
    Ps3(ps3::work::Event),
    /// The window to choose a file for a PS2 game was closed without one.
    ChoseNothing,
    Media(media::Now),
    /// Which windows there are has changed.
    Open(recall::Now),
    /// The user picked a file; for a program, with what is known of it.
    Chosen(File, PathBuf, Option<Game>),
    /// Something went wrong out of sight.
    Say(String),
    /// Something could not be written: what to say, and why.
    NotSaved(&'static str, String),
    /// The user's own list of games, or of apps, has changed.
    OwnChanged { app: bool },
    /// A theme of the user's own is in its folder.
    LookSaved(String),
    /// A file the user can put right has something wrong with it.
    Mistake(library::Problem),
    /// The program was started again while this copy was running.
    Show,
    /// Windows wants the program to stop.
    End,
}

/// For this long after signing in, other programs starting up may not take the dashboard's place.
const BOOT: f64 = 12.0;

/// The user's own pictures: `tiles/<tile id>.png` and `background.png` (or .jpg).
pub fn find_pictures(dir: &std::path::Path) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for d in [dir.to_path_buf(), dir.join("tiles")] {
        for p in fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()) {
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            if let (Some(stem), "png" | "jpg" | "jpeg" | "bmp" | "webp") = (p.file_stem().and_then(|s| s.to_str()), ext.as_str()) {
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
        config.format = caps.formats.iter().copied().find(|f| !f.has_srgb_suffix()).ok_or("no usable window format")?;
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
    pace::screen_rate(w.current_monitor().and_then(|m| m.refresh_rate_millihertz()))
}

struct Gpu {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    name: String,
    /// It is a part of the processor.
    small: bool,
    device: wgpu::Device,
}

/// The graphics, got ready while the rest of the program starts. That goes by the screen the
/// dashboard will most likely be on, before there is a window to ask.
struct Early {
    instance: wgpu::Instance,
    card: shot::Card,
    /// The card that was looked for.
    ids: Option<(u32, u32)>,
    renderer: Renderer,
}

/// What windows nearly always want. If one does not, its renderer is made again.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;

/// DirectX 12 first on Windows, then the others, so one bad driver does not stop the launcher.
fn backends() -> impl Iterator<Item = (&'static str, wgpu::Backends)> {
    use wgpu::Backends as B;
    [("DirectX 12", B::DX12), ("Vulkan", B::VULKAN), ("OpenGL", B::GL)].into_iter().filter(|b| wgpu::Instance::enabled_backend_features().contains(b.1))
}

fn new_instance(backends: wgpu::Backends) -> wgpu::Instance {
    let mut desc = wgpu::InstanceDescriptor { backends, ..wgpu::InstanceDescriptor::new_without_display_handle() };
    // The only DirectX 12 mode in which a window can be see-through, which the Guide needs.
    desc.backend_options.dx12.presentation_system = wgpu::Dx12SwapchainKind::DxgiFromVisual;
    wgpu::Instance::new(desc)
}

fn new_loader(proxy: &Proxy) -> images::Loader {
    let proxy = proxy.clone();
    images::Loader::new(move || drop(proxy.send_event(Msg::Picture)))
}

fn get_ready(screen: &str, needs: render::Needs, proxy: &Proxy) -> Option<Early> {
    let fonts = render::read_fonts();
    platform::load_system_libraries();
    let ids = platform::gpu_of_screen(screen);
    let (instance, card) = backends().find_map(|(_, b)| {
        let i = new_instance(b);
        let card = shot::gpu(&i, None, b, ids).ok()?;
        Some((i, card))
    })?;
    times::step("the graphics card is ready");
    let renderer = Renderer::new(card.1.clone(), card.2.clone(), FORMAT, new_loader(proxy), fonts, needs);
    times::step("shaders and fonts are ready");
    Some(Early { instance, card, ids, renderer })
}

struct Gfx {
    gpu: Gpu,
    main: View,
    /// The Guide's own window. It exists only while the Guide is open over a game.
    overlay: Option<View>,
    /// The window for news over a game. It exists only while there is some.
    notice: Option<View>,
    renderer: Renderer,
}

#[derive(Clone, Copy, PartialEq)]
enum Pane {
    Main,
    Guide,
    Notice,
}

impl Gfx {
    /// Which of the windows this is. One that has closed may still be spoken of for a moment.
    fn pane(&self, id: WindowId) -> Option<Pane> {
        let is = |v: &View| v.window.id() == id;
        if is(&self.main) {
            Some(Pane::Main)
        } else if self.overlay.as_ref().is_some_and(is) {
            Some(Pane::Guide)
        } else {
            self.notice.as_ref().is_some_and(is).then_some(Pane::Notice)
        }
    }

    fn view(&mut self, id: WindowId) -> Option<&mut View> {
        std::iter::once(&mut self.main).chain(&mut self.overlay).chain(&mut self.notice).find(|v| v.window.id() == id)
    }

    /// A window for the Guide over a whole screen. It is not shown yet.
    fn new_overlay(&self, el: &ActiveEventLoop, at: winit::dpi::PhysicalPosition<i32>, size: winit::dpi::PhysicalSize<u32>) -> Result<View, String> {
        let attrs = Window::default_attributes()
            .with_title("RX360 Guide")
            .with_visible(false)
            .with_transparent(true)
            .with_decorations(false)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_inner_size(size)
            .with_position(at);
        #[cfg(windows)]
        let attrs = {
            use winit::platform::windows::WindowAttributesExtWindows;
            attrs.with_skip_taskbar(true).with_drag_and_drop(false)
        };
        let window = Arc::new(el.create_window(attrs).map_err(|e| e.to_string())?);
        let surface = self.gpu.instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
        View::new(&self.gpu, window, surface, true)
    }
}

struct App {
    dir: PathBuf,
    /// The folder with what belongs to whoever is using the dashboard.
    home: PathBuf,
    t0: Instant,
    state: State,
    pictures: HashMap<String, String>,
    proxy: EventLoopProxy<Msg>,
    sounds: mpsc::Sender<audio::Order>,
    pads: input::Shared,
    pacer: pace::Pacer,
    meter: pace::Meter,
    meter_shown: f64,
    hz: f64,
    /// Letters and artwork still to prepare for screens not seen yet.
    warm: bool,
    /// A window for the Guide was made once already.
    practised: bool,
    main_focus: bool,
    /// The dashboard has been in front, or waits in the background. What was in front before that was not left for it.
    settled: bool,
    /// The dashboard is above everything, as RPCS3 is opening a window that is not for the user yet.
    covering: bool,
    overlay_focus: bool,
    /// When games are to stand still, or to go on.
    hold: Option<(f64, bool)>,
    /// What is to happen once no button is down any more.
    later: Vec<Effect>,
    release: input::Release,
    /// The keys and buttons of the mouse that are down in one of the windows.
    keys: HashSet<input::Key>,
    /// What was in front when the Guide opened.
    front: Option<platform::Front>,
    /// Nothing of the launcher can be seen, so nothing needs drawing.
    hidden: bool,
    /// Started by Windows, and still making sure of being in front.
    booting: bool,
    /// Windows started this, and not the user.
    by_windows: bool,
    /// The dashboard has been seen, or waits to be called.
    started: bool,
    /// What was started from here.
    launches: Vec<recall::Launch>,
    /// Look at the open windows more often for now.
    busy: Arc<AtomicBool>,
    /// The user may be adding sounds, themes or languages.
    adding: bool,
    /// Since when the window's new place is waiting to be saved.
    placed: Option<f64>,
    media: mpsc::Sender<media::Ask>,
    /// Whether it is asked what is playing.
    watching: media::Pace,
    startup: mpsc::Sender<platform::AtStart>,
    saver: saver::Saver,
    clock_due: f64,
    pointer: Option<(f64, f64)>,
    /// The window the pointer was last in.
    pointer_in: Option<WindowId>,
    shift: bool,
    ctrl: bool,
    gfx: Option<Gfx>,
    /// The graphics, until the window is there.
    early: Option<std::thread::JoinHandle<Option<Early>>>,
}

type Proxy = EventLoopProxy<Msg>;

/// Which look for games is the newest one. Those before it have nothing more to say.
static SCAN: AtomicU64 = AtomicU64::new(0);

/// Everything that one look for games has found so far.
struct Found {
    scan: u64,
    dir: PathBuf,
    proxy: Proxy,
    download: bool,
    key: String,
    /// From the stores and the user's own list, then those for Xenia, PCSX2 and RPCS3.
    parts: [Mutex<Vec<Game>>; 4],
}

impl Found {
    fn is_newest(&self) -> bool {
        SCAN.load(Ordering::Relaxed) == self.scan
    }

    /// List everything there is. Says which games have no artwork yet, or nothing if this is not wanted any more.
    fn show(&self) -> Option<Vec<Game>> {
        let art = self.dir.join("art");
        let mut all: Vec<Game> = self.parts.iter().flat_map(|p| p.lock().unwrap().clone()).collect();
        let missing = art::use_saved(&art, &mut all);
        art::use_info(&art, &mut all);
        (self.is_newest() && self.proxy.send_event(Msg::Games(all)).is_ok()).then_some(missing)
    }

    /// Get the pictures and details of these games, for as long as it takes.
    fn fill_in(&self, games: Vec<Game>, missing: Vec<Game>) {
        let (art, icons, proxy, key, download) = (self.dir.join("art"), self.dir.join("icons"), self.proxy.clone(), self.key.clone(), self.download);
        std::thread::spawn(move || {
            if download && !games.is_empty() {
                let (art, proxy, games) = (art.clone(), proxy.clone(), games.clone());
                std::thread::spawn(move || art::learn(art::Sites::default(), &art, &games, |i| proxy.send_event(Msg::Info(i)).is_ok()));
            }
            apps::icons(&icons, &games, |t, p| proxy.send_event(Msg::Icon(t.into(), p)).is_ok());
            if download {
                art::download(art::Sites::default(), &key, &art, missing, |f| proxy.send_event(Msg::Art(f)).is_ok());
            }
        });
    }
}

/// List the games at once, then fill in missing artwork and details as they arrive. `xbox` are the folders with Xbox
/// 360 games.
fn scan_games(dir: PathBuf, proxy: Proxy, xbox: Vec<PathBuf>, ps2: ps2::pcsx2::Kept, ps3: Vec<PathBuf>, download: bool, key: String) {
    let scan = SCAN.fetch_add(1, Ordering::Relaxed) + 1;
    std::thread::spawn(move || {
        let since = Instant::now();
        let (mut games, problem) = library::load(&dir);
        if let Some(p) = problem {
            let _ = proxy.send_event(Msg::Mistake(p));
        }
        apps::saved_icons(&dir.join("icons"), &mut games);
        let found = Arc::new(Found { scan, dir: dir.clone(), proxy: proxy.clone(), download, key, parts: [Mutex::new(games), Mutex::default(), Mutex::default(), Mutex::default()] });
        // All kinds of discs are looked for side by side. What was there last time is known at once, so that all of
        // it is in the first list.
        let (ready, known) = mpsc::channel();
        let (f, folders) = (found.clone(), ps2::pcsx2::folders(&ps2.folders, &xbox));
        // Some have games for every console in one folder.
        let (f3, ready3) = (found.clone(), ready.clone());
        let others: Vec<PathBuf> = ps2.folders.iter().chain(&xbox).cloned().collect();
        let ps3 = ps2::pcsx2::folders(&ps3, &others);
        std::thread::spawn(move || scan_ps3(&f3, &ps3, || _ = ready3.send(())));
        std::thread::spawn(move || scan_ps2(&f, &ps2, &folders, || _ = ready.send(())));
        let _ = (known.recv(), known.recv());
        let (first, last) = (std::cell::Cell::new(true), std::cell::RefCell::new(vec![]));
        let of = |v: &[Game], s: library::Source| v.iter().filter(|g| g.source == s).cloned().collect::<Vec<_>>();
        let n = xbox::work::games(xbox::work::SITES, &dir, &xbox, |list, pages| {
            let n = list.len();
            *found.parts[1].lock().unwrap() = list;
            let Some(missing) = found.show() else { return false };
            if first.replace(false) {
                let own = found.parts[0].lock().unwrap().clone();
                note!(Info, "games", "listed the games"; games = own.len(), xbox_360 = n, ps2 = found.parts[2].lock().unwrap().len(), ps3 = found.parts[3].lock().unwrap().len(), ms = since.elapsed().as_millis());
                found.fill_in(own, missing.iter().filter(|g| !g.source.emulated()).cloned().collect());
            }
            last.replace(of(&missing, library::Source::Xbox));
            pages.is_none_or(|p| proxy.send_event(Msg::Xbox(xbox::work::Event::Pages(p))).is_ok())
        });
        if !found.is_newest() {
            return;
        }
        if !xbox.is_empty() {
            note!(Info, "xbox.games", "looked for Xbox 360 games"; folders = xbox.len(), games = n, ms = since.elapsed().as_millis());
        }
        let _ = proxy.send_event(Msg::Xbox(xbox::work::Event::Found(n)));
        // Now that their names are known.
        found.fill_in(vec![], last.take());
    });
}

/// Look for PS2 games. `ready` is called once what is known already is in its place.
fn scan_ps2(found: &Found, kept: &ps2::pcsx2::Kept, folders: &[PathBuf], ready: impl Fn()) {
    let (since, first) = (Instant::now(), std::cell::Cell::new(true));
    let n = ps2::work::games(&found.dir, kept, folders, |list, more| {
        *found.parts[2].lock().unwrap() = list;
        let told = found.proxy.send_event(Msg::Ps2(ps2::work::Event::More(more))).is_ok();
        if first.replace(false) {
            ready();
            return told && found.is_newest();
        }
        told && found.show().is_some()
    });
    if !found.is_newest() {
        return;
    }
    if !folders.is_empty() {
        note!(Info, "ps2.games", "looked for PS2 games"; folders = folders.len(), games = n, ms = since.elapsed().as_millis());
    }
    let _ = found.proxy.send_event(Msg::Ps2(ps2::work::Event::Found(n)));
    let mut games = found.parts[2].lock().unwrap().clone();
    let missing = art::use_saved(&found.dir.join("art"), &mut games);
    found.fill_in(games, missing);
}

/// Look for PS3 games, in the same way.
fn scan_ps3(found: &Found, folders: &[PathBuf], ready: impl Fn()) {
    let (since, first) = (Instant::now(), std::cell::Cell::new(true));
    let n = ps3::work::games(&found.dir, folders, |list, more| {
        *found.parts[3].lock().unwrap() = list;
        let told = found.proxy.send_event(Msg::Ps3(ps3::work::Event::More(more))).is_ok();
        if first.replace(false) {
            ready();
            return told && found.is_newest();
        }
        told && found.show().is_some()
    });
    if !found.is_newest() {
        return;
    }
    if !folders.is_empty() {
        note!(Info, "ps3.games", "looked for PS3 games"; folders = folders.len(), games = n, ms = since.elapsed().as_millis());
    }
    let _ = found.proxy.send_event(Msg::Ps3(ps3::work::Event::Found(n)));
    let mut games = found.parts[3].lock().unwrap().clone();
    let missing = art::use_saved(&found.dir.join("art"), &mut games);
    found.fill_in(games, missing);
}

/// Do something for Xbox 360 games that takes a while.
fn xbox_work(dir: PathBuf, kept: xbox::xenia::Kept, ask: xbox::work::Ask, proxy: Proxy) {
    xbox::work::heed(&ask);
    std::thread::spawn(move || xbox::work::run(&dir, &kept, ask, |e| proxy.send_event(Msg::Xbox(e)).is_ok()));
}

/// List the apps at once, then make the icons that are not saved yet.
fn scan_apps(dir: PathBuf, proxy: Proxy) {
    std::thread::spawn(move || {
        let icons = dir.join("icons");
        let own = library::own(&dir.join("apps.json")).unwrap_or_else(|p| {
            let _ = proxy.send_event(Msg::Mistake(p));
            vec![]
        });
        let mut found = apps::scan(&icons);
        // What the user added comes first, under the name they gave it.
        found.retain(|f| !own.iter().any(|o| o.target.eq_ignore_ascii_case(&f.target)));
        found.extend(own);
        apps::saved_icons(&icons, &mut found);
        if proxy.send_event(Msg::Apps(found.clone())).is_ok() {
            apps::icons(&icons, &found, |t, p| proxy.send_event(Msg::Icon(t.into(), p)).is_ok());
        }
    });
}

/// Who has used Steam here, with their names and pictures as far as they are on this PC, and who does now.
fn local_accounts() -> (Vec<accounts::Account>, Option<u64>) {
    (platform::steam_dir().map(|d| library::steam_accounts(&d)).unwrap_or_default(), platform::steam_user())
}

/// Look again at who uses Steam here, and ask Steam for what is not on this PC about those in `linked`.
fn find_steam(dir: PathBuf, proxy: Proxy, download: bool, linked: Vec<u64>) {
    std::thread::spawn(move || {
        let (all, now) = local_accounts();
        let here = |id: u64| all.iter().find(|a| a.id == id).map(|a| a.profile.clone()).unwrap_or_default();
        let wanted: std::collections::BTreeSet<u64> = linked.into_iter().chain(now).collect();
        let missing: Vec<_> = wanted.into_iter().map(|id| (id, here(id))).filter(|(_, p)| download && (p.picture.is_none() || p.name.is_empty())).collect();
        let _ = proxy.send_event(Msg::Steam(all, now));
        for (id, p) in missing {
            let profile = art::profile(art::Sites::default(), id, p, &dir.join("art/avatars"));
            let _ = proxy.send_event(Msg::Steam(vec![accounts::Account { id, profile }], now));
        }
    });
}

fn check_tube(proxy: Proxy) {
    std::thread::spawn(move || tube::check(|e| proxy.send_event(Msg::Tube(e)).is_ok()));
}

/// The screen by its name, or else the main one.
fn find_screen(all: impl Iterator<Item = MonitorHandle>, main: Option<MonitorHandle>, name: &str) -> Option<MonitorHandle> {
    let all: Vec<MonitorHandle> = all.collect();
    all.iter().find(|m| !name.is_empty() && m.name().as_deref() == Some(name)).cloned().or(main).or_else(|| all.first().cloned())
}

/// Whether enough of a window would be on some screen for it to be found there.
fn is_visible(p: &Place, screens: &[(i32, i32, u32, u32)]) -> bool {
    let shared = |a: i32, n: u32, b: i32, m: u32| (a + n as i32).min(b + m as i32) - a.max(b);
    p.w >= 200 && p.h >= 100 && screens.iter().any(|&(x, y, w, h)| shared(p.x, p.w, x, w) >= 200 && shared(p.y, p.h, y, h) >= 100 && p.y >= y - 8)
}

/// Whether a picture is one of those that can be chosen again at any time.
fn is_fetched(p: &std::path::Path, dir: &std::path::Path) -> bool {
    let size = |p: &std::path::Path| p.metadata().map(|m| m.len()).ok();
    let mut same = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|q| size(q) == size(p));
    same.any(|q| fs::read(q).ok() == fs::read(p).ok())
}

/// Keep a picture the user chose earlier under another name.
fn put_aside(dir: &std::path::Path, name: &str) -> Result<(), String> {
    for e in ["png", "jpg", "jpeg", "bmp", "webp"] {
        let old = dir.join(format!("{name}.{e}"));
        if old.is_file() && is_fetched(&old, &dir.join("art/gamer")) {
            // It must not take the place of one that was the user's own.
            fs::remove_file(&old).map_err(|e| e.to_string())?;
        } else if old.is_file() {
            fs::rename(&old, dir.join(format!("{name}-before.{e}"))).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Put a picture the user chose where their own pictures are. One that was there already is kept
/// under another name.
fn keep_picture(from: &std::path::Path, dir: &std::path::Path, name: &str) -> Result<(), String> {
    let format = image::ImageReader::open(from).and_then(|r| r.with_guessed_format()).ok().and_then(|r| r.format()).ok_or("that is not a picture")?;
    let ext = format.extensions_str()[0];
    let tmp = dir.join(format!("{name}.new"));
    fs::copy(from, &tmp).map_err(|e| e.to_string())?;
    put_aside(dir, name)?;
    fs::rename(tmp, dir.join(format!("{name}.{ext}"))).map_err(|e| e.to_string())
}

impl App {
    fn now(&self) -> f64 {
        self.t0.elapsed().as_secs_f64()
    }

    fn scan(&self) {
        let s = &self.state.settings;
        scan_games(self.dir.clone(), self.proxy.clone(), self.state.xbox.kept.folders.clone(), self.state.ps2.kept.clone(), self.state.ps3.kept.folders.clone(), s.download_artwork, s.steamgriddb_key.clone());
    }

    /// Starting is over: do what could wait until then. Later calls do nothing.
    fn start_the_rest(&mut self, what: &'static str) {
        if std::mem::replace(&mut self.started, true) {
            return;
        }
        times::done(what, self.dir.join("start-up.txt"), self.by_windows);
        if let Some(g) = &self.gfx {
            g.renderer.finish();
            platform::animate(&g.main.window, true);
        }
        platform::hurry(false);
        scan_apps(self.dir.clone(), self.proxy.clone());
        check_tube(self.proxy.clone());
        update::clear(&self.dir.join("updates"));
        self.state.update.installed = update::is_installed();
        let now = self.now();
        self.state.check_for_update(false, now);
        self.xbox(xbox::work::Ask::Look);
        self.ps2(ps2::work::Ask::Look);
        self.ps3(ps3::work::Ask::Look);
        self.state.check_rpcs3();
        self.find_steam();
        self.state.make_pending();
        self.state.first_friends(self.now());
    }

    fn find_steam(&self) {
        let linked = self.state.people.list.iter().filter_map(|p| p.linked()).collect();
        find_steam(self.dir.clone(), self.proxy.clone(), self.state.settings.download_artwork, linked);
    }

    /// Do something slow on a thread of its own.
    fn away(&self, f: impl FnOnce(PathBuf, Proxy) + Send + 'static) {
        let (dir, proxy) = (self.dir.clone(), self.proxy.clone());
        std::thread::spawn(move || f(dir, proxy));
    }

    fn xbox(&mut self, ask: xbox::work::Ask) {
        use xbox::work::Ask;
        if ask == Ask::Save {
            let (file, kept) = (self.dir.join(xbox::xenia::KEPT), self.state.xbox.kept.clone());
            return self.saver.replace("That was not saved", "xbox", move || library::save(&file, &kept));
        }
        if let Ask::Start(s) = &ask {
            let browser = self.state.xbox.seen.xenia.as_ref().map_or(String::new(), |x| x.exe.to_string_lossy().into_owned());
            let before = recall::open().iter().map(|w| w.window).collect();
            self.launches.push(recall::Launch { title: s.title.clone(), target: s.target.clone(), app: false, at: library::unix_now(), before, browser, window: None });
        }
        xbox_work(self.dir.clone(), self.state.xbox.kept.clone(), ask, self.proxy.clone());
    }

    fn ps2(&mut self, ask: ps2::work::Ask) {
        use ps2::work::{Ask, Pc};
        let mut kept = self.state.ps2.kept.clone();
        if ask == Ask::Save {
            let file = self.dir.join(ps2::pcsx2::KEPT);
            return self.saver.replace("That was not saved", "ps2", move || library::save(&file, &kept));
        }
        if let Ask::Start(s) = &ask {
            let browser = self.state.ps2.seen.pcsx2.as_ref().map_or(String::new(), |x| x.exe.to_string_lossy().into_owned());
            let before = recall::open().iter().map(|w| w.window).collect();
            self.launches.push(recall::Launch { title: s.title.clone(), target: s.target.clone(), app: false, at: library::unix_now(), before, browser, window: None });
        }
        if matches!(ask, Ask::Find { .. }) {
            kept.folders = ps2::pcsx2::folders(&kept.folders, &self.state.xbox.kept.folders);
        }
        let pc = Pc { screen: self.screen_for_games(), pads: self.pads.here() };
        ps2::work::heed(&ask);
        self.away(move |dir, proxy| ps2::work::run(&dir, &kept, ask, pc, |e| proxy.send_event(Msg::Ps2(e)).is_ok()));
    }

    fn ps3(&mut self, ask: ps3::work::Ask) {
        use ps3::work::{Ask, Pc};
        let mut kept = self.state.ps3.kept.clone();
        if ask == Ask::Save {
            let file = self.dir.join(ps3::rpcs3::KEPT);
            return self.saver.replace("That was not saved", "ps3", move || library::save(&file, &kept));
        }
        if let Ask::Start(s) = &ask {
            let browser = self.state.ps3.seen.rpcs3.as_ref().map_or(String::new(), |x| x.exe.to_string_lossy().into_owned());
            let before = recall::open().iter().map(|w| w.window).collect();
            self.launches.push(recall::Launch { title: s.title.clone(), target: s.target.clone(), app: false, at: library::unix_now(), before, browser, window: None });
        }
        if ask == Ask::Find {
            kept.folders = [&kept.folders, &self.state.ps2.kept.folders, &self.state.xbox.kept.folders].into_iter().flatten().cloned().collect();
        }
        let pc = Pc { screen: self.screen_for_games(), pads: self.pads.for_ps3(), language: lang::code(&self.state.settings.language) };
        ps3::work::heed(&ask);
        self.away(move |dir, proxy| ps3::work::run(&Default::default(), &dir, &kept, ask, pc, |e| proxy.send_event(Msg::Ps3(e)).is_ok()));
    }

    /// What an emulator has to know of the screen the dashboard is on.
    fn screen_for_games(&self) -> ps2::config::Screen {
        self.gfx.as_ref().map_or_else(Default::default, |g| {
            let rows = g.main.window.current_monitor().map_or(g.main.config.height, |m| m.size().height);
            ps2::config::Screen { rows, small: g.gpu.small, mute: false }
        })
    }

    /// Put what helps to find a mistake into one file, and show it.
    fn report(&mut self) {
        let (s, x) = (&self.state, &self.state.xbox);
        let screen = self.gfx.as_ref().map_or(String::new(), |g| format!("{} x {}, {:.0} Hz", g.main.config.width, g.main.config.height, refresh_rate(&g.main.window)));
        self.saver.finish();
        let count = |what: Option<library::Source>| s.games.iter().filter(|g| if let Some(w) = what { g.source == w } else { !g.source.emulated() }).count();
        let version = |b: &Option<String>| b.as_deref().and_then(emu::own::version).unwrap_or("one the user got").to_string();
        let facts = [
            ("windows", platform::system()),
            ("graphics", self.gfx.as_ref().map_or(String::new(), |g| g.gpu.name.clone())),
            ("screen", screen),
            ("language", lang::code(&s.settings.language)),
            ("games", format!("{}, {} for Xbox 360, {} for PS2, {} for PS3", count(None), count(Some(library::Source::Xbox)), count(Some(library::Source::Ps2)), count(Some(library::Source::Ps3)))),
            ("xenia", x.seen.xenia.as_ref().map_or("none".into(), |h| if h.ours { version(&x.kept.build) } else { "the user's own".into() })),
            ("pcsx2", s.ps2.seen.pcsx2.as_ref().map_or("none".into(), |h| format!("{}, {} BIOS", if h.ours { version(&s.ps2.kept.build) } else { "the user's own".into() }, s.ps2.seen.bios.len()))),
            ("rpcs3", s.ps3.seen.rpcs3.as_ref().map_or("none".into(), |h| format!("{}, Sony's file {}", if h.ours { version(&s.ps3.kept.build) } else { "the user's own".into() }, s.ps3.seen.sony.as_deref().unwrap_or("none")))),
        ];
        let people = s.people.list.iter().flat_map(|p| [p.name.clone(), p.xbox.as_ref().map_or(String::new(), |i| i.gamertag.clone())]);
        let names: Vec<String> = people.chain([s.gamertag(), platform::user_name()]).chain(s.accounts.iter().map(|a| a.profile.name.clone())).collect();
        let r = report::write(&self.dir, &facts, &names);
        let file = r.as_ref().ok().cloned();
        self.check("The report was not made", r.map(drop));
        if let Some(p) = file {
            let now = self.now();
            self.state.say("The report is report.txt in the log folder", now);
            let r = platform::show_file(&p);
            self.check("Could not open the folder", r);
        }
    }

    /// Say so if something did not work.
    fn check(&mut self, what: &str, r: Result<(), impl std::fmt::Display>) -> bool {
        if let Err(e) = &r {
            note!(Error, "dashboard", what; error = e);
            let now = self.now();
            self.state.say(format!("{}: {e}", lang::tr(what)), now);
        }
        r.is_ok()
    }

    /// The full screen of the screen that is chosen.
    fn full(&self, w: &Window) -> Fullscreen {
        Fullscreen::Borderless(find_screen(w.available_monitors(), w.primary_monitor(), &self.state.settings.screen))
    }

    /// The words, the clock and the pace, as they are set.
    fn restyle(&mut self) {
        let s = &self.state.settings;
        lang::choose(&s.language, &self.dir.join("languages"));
        anim::set_pace(match s.motion {
            looks::Motion::Full => 1.0,
            looks::Motion::Fast => 2.0,
            looks::Motion::Off => f64::INFINITY,
        });
        self.set_clock();
        self.warm = true;
    }

    /// Whether the clock or the date has changed.
    fn set_clock(&mut self) -> bool {
        let (s, t) = (&self.state.settings, platform::local_time());
        let new = (lang::clock(t, s.clock_24), lang::date(t, s.date, platform::date_order()));
        let changed = (&new.0, &new.1) != (&self.state.clock, &self.state.date);
        (self.state.clock, self.state.date) = new;
        changed
    }

    /// Sounds, themes and languages that are on this PC.
    fn find_own(&mut self) {
        self.state.sound_packs = audio::packs(&self.dir.join("sounds"));
        self.state.looks = looks::own(&self.dir.join("themes"));
        self.state.languages = lang::own(&self.dir.join("languages"));
        self.state.found_sounds = audio::SoundSet::ELSEWHERE.into_iter().filter(|&s| audio::is_there(s, &sound_dir(&self.dir, s, ""))).collect();
    }

    fn use_sounds(&self) {
        let s = &self.state.settings;
        let dir = sound_dir(&self.dir, s.sound_set, &s.sound_pack);
        let _ = self.sounds.send(audio::Order::Use(s.sound_set, s.sound_volume as f32 / 100.0, dir));
    }

    /// Let the state know what is open.
    fn look(&mut self, now: recall::Now) {
        let t = self.now();
        let open = recall::running(&now.windows, &self.state.games, &self.state.apps, &mut self.launches, now.steam);
        let asking = self.launches.last().and_then(|l| recall::asking(&now.windows, l));
        let open = still_there(open, &self.state.live.open, &platform::held());
        self.state.live.titles = recall::titles(&now.windows);
        self.state.set_open(open, asking, now.front.is_some(), t);
        if let Some(w) = now.front.filter(|_| self.settled) {
            self.state.used(w);
        }
    }

    /// Someone else is going to use the dashboard.
    fn become_person(&mut self, id: String) {
        self.state.note_name();
        // Someone's own files are read again now.
        self.saver.finish();
        let mut problems = vec![];
        let settings = people::settings(&self.dir, &id, &mut problems).unwrap_or_else(|| keys::with(&self.dir, Settings::default()));
        let book = people::book(&self.dir, &id).unwrap_or_else(|e| {
            problems.push(e);
            Default::default()
        });
        self.home = people::home(&self.dir, &id);
        let now = self.now();
        self.state.become_person(id, settings, book, now);
        for p in problems {
            self.state.warn(p);
        }
        self.save_people();
        self.use_sounds();
        self.restyle();
        self.load_pictures();
    }

    /// Someone else has the Guide now, or a guest, without any ceremony.
    fn come(&mut self, who: Option<String>) {
        let (now, before) = (self.now(), self.state.interlude);
        match who {
            Some(id) => self.become_person(id),
            None => {
                // Someone's own files may be read again soon.
                self.saver.finish();
                self.state.become_guest(now);
            }
        }
        self.state.interlude = before;
    }

    fn save_people(&mut self) {
        let (file, people) = (self.dir.join("profiles.json"), self.state.people.clone());
        self.saver.replace("That was not saved", "profiles", move || library::save(&file, &people));
    }

    /// Remember where the window is, unless it fills a screen or cannot be seen.
    fn note_place(&mut self) {
        let Some(w) = self.gfx.as_ref().map(|g| g.main.window.clone()) else { return };
        if self.state.settings.fullscreen || w.fullscreen().is_some() || self.hidden || self.state.away || w.is_minimized() == Some(true) {
            return;
        }
        let (Ok(at), size) = (w.outer_position(), w.inner_size()) else { return };
        let old = self.state.settings.place;
        let new = match old {
            // What it goes back to is more use than the size of the screen.
            _ if w.is_maximized() => Place { maximised: true, ..old.unwrap_or(Place { x: at.x, y: at.y, w: 1280, h: 720, maximised: true }) },
            _ if size.width == 0 || size.height == 0 => return,
            _ => Place { x: at.x, y: at.y, w: size.width, h: size.height, maximised: false },
        };
        if old != Some(new) {
            self.state.settings.place = Some(new);
            self.placed = Some(self.now());
        }
    }

    /// Bring the dashboard to the front from wherever it is.
    fn show(&mut self) {
        let now = self.now();
        let Some(g) = &self.gfx else { return };
        let w = &g.main.window;
        // Called back while it was on its way out.
        if self.state.interlude.is_some_and(|i| i.kind == interlude::Kind::Leaving) {
            self.state.interlude = None;
        }
        if std::mem::take(&mut self.state.away) {
            self.hidden = false;
            if self.state.settings.fullscreen {
                w.set_fullscreen(Some(self.full(w)));
            }
            w.set_visible(true);
            self.state.entrance.start = now;
            // The controller that brings it back says who it is, if they have signed in on it.
            let known = self.state.pad_of(&self.state.people.current).is_some_and(|p| self.state.seats.acting == Some(p)) && !self.state.signed_out;
            if self.state.people.should_ask() && !known && self.state.screens.is_empty() {
                self.state.open_people(now);
            }
            // Steam may have started, or someone else signed in, since this program did.
            self.find_steam();
            self.state.back_ps3(now);
            self.state.back_from_page();
        }
        w.set_minimized(false);
        platform::take_front(w);
        w.request_redraw();
        // Opened again, perhaps after days in the background.
        if self.started {
            self.state.check_for_update(false, now);
            self.state.check_rpcs3();
            self.state.offer_update(now);
        }
    }

    /// Off the screen and the taskbar, but ready for the Guide button.
    fn hide(&mut self) {
        (self.state.away, self.hidden) = (true, true);
        // The user wants it gone, even just after signing in.
        self.booting = false;
        if let Some(g) = &self.gfx {
            g.main.window.set_visible(false);
            platform::leave_front(&g.main.window);
        }
        self.set_focus(false, self.overlay_focus);
    }

    fn redraw(&self) {
        let Some(g) = &self.gfx else { return };
        // One window at a time: each waits for the screen, so drawing both would halve the frame rate.
        // While the Guide covers a game, the launcher behind it can wait, but not once it is about to be seen.
        if let Some(o) = &g.overlay {
            o.window.request_redraw();
        } else if let Some(n) = &g.notice {
            return n.window.request_redraw();
        }
        if !self.hidden && (g.overlay.is_none() || self.state.uncovers_dashboard()) {
            g.main.window.request_redraw();
        }
    }

    fn show_pointer(&self, on: bool) {
        for v in self.gfx.iter().flat_map(|g| std::iter::once(&g.main).chain(&g.overlay)) {
            v.window.set_cursor_visible(on);
        }
    }

    fn set_focus(&mut self, main: bool, overlay: bool) {
        let (had, has) = (self.main_focus || self.overlay_focus, main || overlay);
        (self.main_focus, self.overlay_focus) = (main, overlay);
        self.settled |= main;
        self.pads.tell_focus(has);
        if !has {
            // Nobody tells when they go up in another program.
            self.keys.clear();
        }
        if had != has {
            self.hold_games(has);
        }
    }

    /// The dashboard, or the Guide's own window, got the focus or lost it.
    fn focused(&mut self, overlay: bool, f: bool) {
        let had = if overlay { self.overlay_focus } else { self.main_focus };
        if overlay { self.set_focus(self.main_focus, f) } else { self.set_focus(f, self.overlay_focus) }
        // Switching to something else puts the Guide away.
        if had && !f && self.state.guide.as_ref().is_some_and(|g| g.over_game == overlay) {
            let now = self.now();
            self.state.put_guide_away(false, now);
        }
        if f && !overlay && !had {
            self.state.arrange();
        }
        // The app the user went to get may be there now.
        if f && !overlay && !had && self.state.looking.is_some() {
            scan_apps(self.dir.clone(), self.proxy.clone());
        }
        if f && !overlay && std::mem::take(&mut self.adding) {
            self.find_own();
            self.use_sounds();
            self.restyle();
        }
    }

    /// Windows says with a message when the focus comes and goes. One may be missing, or wrong by now, so this looks
    /// for itself before anything depends on it. Returns whether that made a difference.
    fn check_focus(&mut self) -> bool {
        let Some(front) = platform::in_front_now().filter(|w| *w != 0) else { return false };
        let Some(g) = &self.gfx else { return false };
        let main = front == platform::handle(&g.main.window) && self.covering_window().is_none();
        // Windows may leave the program in front that the Guide is over.
        let guide = g.overlay.as_ref().is_some_and(|o| front == platform::handle(&o.window)) || self.overlay_focus && self.front.is_some_and(|f| f.window == front);
        let wrong = [(true, self.overlay_focus, guide), (false, self.main_focus, main)].into_iter().filter(|(_, was, is)| was != is);
        let mut any = false;
        for (overlay, _, is) in wrong {
            any = true;
            note!(Info, "focus", "it was not as it was said to be"; window = if overlay { "the Guide" } else { "the dashboard" }, in_front = is);
            self.focused(overlay, is);
        }
        any
    }

    /// Whether a press is for RX360. The Guide button always is.
    fn has_pads(&self) -> bool {
        self.pads.live() && (self.state.guide.as_ref().is_some_and(|g| g.over_game) || self.covering_window().is_none())
    }

    /// A game or app that lies over the dashboard, whoever has the keyboard. It is what the user sees.
    fn covering_window(&self) -> Option<isize> {
        let windows: Vec<isize> = self.state.live.open.iter().flat_map(|o| o.windows.iter().copied()).collect();
        platform::covered_by(self.gfx.as_ref().map_or(0, |g| platform::handle(&g.main.window)), &windows)
    }

    /// Whether anyone can see the dashboard, also if they are busy with something next to it.
    fn in_view(&self) -> bool {
        let there = !self.hidden && !self.state.away && self.gfx.as_ref().is_some_and(|g| g.main.window.is_minimized() != Some(true));
        there && (self.main_focus || !self.state.playing_in_front(platform::in_front) && self.covering_window().is_none())
    }

    /// Ask what is playing only while it can be seen: often in the Guide and around the music on the dashboard, and now and
    /// then in the rest of it, so that it is right when someone gets there.
    fn watch_song(&mut self) {
        let pace = if self.state.guide.is_some() || self.main_focus && self.state.wants_song() {
            media::Pace::Often
        } else if self.in_view() {
            media::Pace::Now
        } else {
            media::Pace::Off
        };
        if pace != self.watching {
            self.watching = pace;
            let _ = self.media.send(media::Ask::Watch(pace));
        }
    }

    /// Tell the controllers which windows they are for.
    fn share_windows(&self) {
        let Some(g) = &self.gfx else { return };
        self.pads.set_dashboard(platform::handle(&g.main.window));
        let open = self.state.guide.as_ref().is_some_and(|g| g.over_game && g.closing.is_none());
        let guide = g.overlay.as_ref().filter(|_| open).map(|o| (platform::handle(&o.window), self.front.map_or(0, |f| f.window)));
        self.pads.set_guide(guide);
    }

    /// Whoever uses the Guide or the dashboard does not play at the same time. A game gets a moment to notice
    /// that it is not in front any more, and the Guide one to get from its own window to the dashboard.
    fn hold_games(&mut self, on: bool) {
        self.hold = Some((self.now() + if on { 0.15 } else { 0.1 }, on));
    }

    /// Games go on at once, to be shown or to close.
    fn let_go(&mut self) {
        self.hold = None;
        platform::let_go();
    }

    fn act(&mut self, a: Action, el: &ActiveEventLoop) {
        let now = self.now();
        if matches!(a, Action::Guide | Action::Power) {
            // Nothing is drawn while minimised, so an earlier close may still be waiting.
            self.state.tick(now);
            self.carry_out(el, true);
            self.state.dark = platform::dark_apps();
            if a == Action::Guide && self.state.join_insists() {
                self.state.put_off_joining();
            }
            // Everyone has a Guide of their own. The dashboard behind it stays until they go to theirs.
            if let Some(who) = self.state.wanted_by(a, now) {
                self.state.step_aside();
                self.come(who);
            }
            if a == Action::Guide { self.state.guide_press(!self.main_focus, now) } else { self.state.power_press(!self.main_focus, now) }
        } else if self.later.is_empty() {
            self.state.input(a, now);
        }
        self.after(el);
    }

    /// A game asks who is playing. Pass it on once the game is in front.
    fn ask_for_game(&mut self, el: &ActiveEventLoop) {
        let now = self.now();
        if self.state.asked.is_some() && (self.state.join_goes() || !self.main_focus && !self.overlay_focus) {
            self.state.ask_for_game(platform::front().map(|f| f.window), now);
            if self.state.joining.is_some() {
                self.hold_games(true);
            }
        }
        self.after(el);
    }

    /// RPCS3 shows its own pages while it makes a game ready. Its window can only be hidden once RPCS3 has time for that, so
    /// until then the dashboard stays above it, unless the user went on with another program.
    fn cover(&mut self) {
        let want = self.state.covers_ps3() && (self.main_focus || emu::cover::rpcs3_in_front());
        if let Some(g) = self.gfx.as_ref().filter(|_| want != self.covering) {
            g.main.window.set_window_level(if want { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal });
            self.covering = want;
        }
    }

    fn after(&mut self, el: &ActiveEventLoop) {
        self.cover();
        self.effects(el);
        self.share_windows();
        self.watch_song();
        self.busy.store(self.state.busy(), Ordering::Relaxed);
        self.redraw();
    }

    fn effects(&mut self, el: &ActiveEventLoop) {
        self.carry_out(el, false);
    }

    /// Do what was decided. What gives way to another program waits until no button is down, and everything after it waits
    /// with it, unless it has to be done `at_once`.
    fn carry_out(&mut self, el: &ActiveEventLoop, mut at_once: bool) {
        if at_once {
            self.release = Default::default();
        }
        let mut all = std::mem::take(&mut self.later);
        all.extend(self.state.take_effects());
        let mut all = all.into_iter();
        while let Some(e) = all.next() {
            let now = self.now();
            if !at_once && e.gives_way() {
                if self.release.waits(input::down() || !self.keys.is_empty(), now) {
                    for e in std::iter::once(e).chain(all) {
                        if let Effect::Play(s) = e { drop(self.sounds.send(audio::Order::Play(s))) } else { self.later.push(e) }
                    }
                    return;
                }
                // The rest belongs to it.
                at_once = true;
            }
            match e {
                Effect::Play(s) => drop(self.sounds.send(audio::Order::Play(s))),
                Effect::Listen => drop(self.sounds.send(audio::Order::Listen)),
                Effect::Sounds => self.use_sounds(),
                Effect::Folder(what) => {
                    let (name, explain): (_, fn(&Path) -> std::io::Result<()>) = match what {
                        Own::Sounds => ("sounds", audio::explain),
                        Own::Themes => ("themes", looks::explain),
                        Own::Languages => ("languages", lang::explain),
                    };
                    let dir = self.dir.join(name);
                    let r = explain(&dir).and_then(|()| platform::open(&dir.to_string_lossy(), ""));
                    self.adding = self.check("Could not open the folder", r);
                }
                Effect::Style => self.restyle(),
                Effect::Pictures => self.load_pictures(),
                Effect::FindSteam => self.find_steam(),
                Effect::SteamPicture if self.state.signed_out => {}
                Effect::SteamPicture => {
                    let r = put_aside(&self.home, "gamer");
                    self.check("Could not change the picture", r);
                    self.load_pictures();
                }
                Effect::GamerFolders(games) => self.away(move |dir, proxy| {
                    let own = dir.join("gamerpics");
                    let _ = fs::create_dir_all(&own);
                    let _ = proxy.send_event(Msg::Gamer(gamer::Reply::Folders(gamer::own_folders(&own))));
                    let _ = proxy.send_event(Msg::Gamer(gamer::Reply::Folders(art::gamer_folders(art::Sites::default(), &games))));
                }),
                Effect::GamerPictures(want) => {
                    self.away(|dir, proxy| art::gamer_pictures(&dir.join("art/gamer"), want, |a, p| proxy.send_event(Msg::Gamer(gamer::Reply::Picture(a, p))).is_ok()));
                }
                Effect::UseGamer(p) => self.chosen(File::GamerPicture, p, None),
                Effect::Open { target, args, what } => {
                    if what == What::Link {
                        let r = platform::open(&target, &args);
                        self.check("Could not open that", r);
                        continue;
                    }
                    // Which websites someone goes to is not written down.
                    note!(Info, "play", "opening something"; what = format!("{what:?}"), target = if what == What::Site { "a website" } else { &target });
                    let before = recall::open().iter().map(|w| w.window).collect();
                    let own_window = what == What::Site && self.state.settings.sites == looks::Sites::Window;
                    let r = if own_window { platform::open_site(&target) } else { platform::open(&target, &args).map(|()| String::new()) };
                    let browser = r.as_ref().map(Clone::clone).unwrap_or_default();
                    if what != What::Site
                        && let Err(e) = &r
                        && e.kind() == std::io::ErrorKind::NotFound
                    {
                        // Uninstalled since RX360 looked, so it looks again.
                        note!(Warn, "play", "it is not there any more"; error = e);
                        let now = self.now();
                        self.state.launch_gone(now);
                        scan_apps(self.dir.clone(), self.proxy.clone());
                    } else if !self.check("Could not open that", r.map(drop)) {
                        self.state.launch_failed();
                    } else if let Some((title, target, app)) = self.state.launched() {
                        self.launches.push(recall::Launch { title, target, app, at: library::unix_now(), before, browser, window: None });
                        let old = self.launches.len().saturating_sub(40);
                        self.launches.drain(..old);
                    }
                }
                Effect::Enter { window, hide } => {
                    self.let_go();
                    platform::resume(window);
                    if hide {
                        self.minimise();
                    }
                }
                Effect::Hide => self.minimise(),
                Effect::Close(windows) => {
                    self.let_go();
                    if !platform::close(&windows) {
                        self.state.close_refused(now);
                    }
                }
                Effect::End(windows) => {
                    self.let_go();
                    if !platform::end(&windows) {
                        self.state.close_refused(now);
                    }
                }
                Effect::SaveLook(l) => {
                    let (dir, proxy) = (self.dir.join("themes"), self.proxy.clone());
                    self.saver.change("That was not saved", move || {
                        looks::save(&dir, &l)?;
                        let _ = proxy.send_event(Msg::LookSaved(l.name));
                        Ok(())
                    });
                }
                Effect::Switch(id) => {
                    self.become_person(id);
                    return self.effects(el);
                }
                Effect::SteppedBack => {
                    self.home = people::home(&self.dir, &self.state.people.current);
                    self.save_people();
                    self.use_sounds();
                    self.restyle();
                    self.load_pictures();
                }
                Effect::AddPerson(new) => {
                    self.state.note_name();
                    let r = people::add(&self.dir, &mut self.state.people, &new.name, &self.state.settings);
                    match r {
                        Ok(id) => {
                            if let Some(p) = self.state.people.list.iter_mut().find(|p| p.id == id) {
                                (p.steam, p.xbox) = (Some(new.steam.unwrap_or(0)), Some(new.xbox));
                            }
                            self.become_person(id);
                        }
                        Err(e) => drop(self.check("That was not saved", Err(e))),
                    }
                    return self.effects(el);
                }
                Effect::AddPlayer(name) => {
                    let r = people::add(&self.dir, &mut self.state.people, &name, &self.state.settings);
                    match r {
                        Ok(id) => {
                            let xbox = self.state.default_xbox(&name);
                            if let Some(p) = self.state.people.list.iter_mut().find(|p| p.id == id) {
                                (p.steam, p.xbox) = (Some(0), Some(xbox));
                            }
                            self.save_people();
                            self.state.player_added(&id, now);
                        }
                        Err(e) => drop(self.check("That was not saved", Err(e))),
                    }
                    return self.effects(el);
                }
                Effect::Come(id) => {
                    self.come(Some(id));
                    return self.effects(el);
                }
                Effect::RemovePerson(id) => {
                    let was = self.state.people.current == id;
                    self.saver.finish();
                    let r = people::remove(&self.dir, &mut self.state.people, &id);
                    if self.check("Could not remove that", r) {
                        let was = was && !self.state.signed_out;
                        self.state.person_removed(&id, was);
                        if was {
                            // The first profile is for whoever is left, unless it is in use.
                            if self.state.pad_of("").is_some() { self.come(None) } else { self.become_person(String::new()) }
                            self.save_people();
                        } else {
                            self.save_people();
                            self.state.people_changed();
                        }
                        return self.effects(el);
                    }
                }
                Effect::SavePeople => self.save_people(),
                Effect::Screens => {
                    if let Some(g) = &self.gfx {
                        let (w, main) = (&g.main.window, g.main.window.primary_monitor());
                        let mut all: Vec<MonitorHandle> = w.available_monitors().collect();
                        all.sort_by_key(|m| (Some(m) != main.as_ref(), m.position().x, m.position().y));
                        let name = |(i, m): (usize, &MonitorHandle)| (m.name().unwrap_or_default(), t!("Screen {} ({} x {})", i + 1, m.size().width, m.size().height));
                        self.state.monitors = all.iter().enumerate().map(name).collect();
                    }
                }
                Effect::Screen => {
                    if let Some(g) = &self.gfx {
                        let w = &g.main.window;
                        if self.state.settings.fullscreen {
                            w.set_fullscreen(Some(self.full(w)));
                        } else if let Some(m) = find_screen(w.available_monitors(), w.primary_monitor(), &self.state.settings.screen) {
                            let (at, size, own) = (m.position(), m.size(), w.outer_size());
                            let middle = |at: i32, all: u32, own: u32| at + (all.saturating_sub(own) / 2) as i32;
                            w.set_outer_position(PhysicalPosition::new(middle(at.x, size.width, own.width), middle(at.y, size.height, own.height)));
                        }
                    }
                }
                Effect::SaveSettings => self.check_save(),
                // What nobody does is not written down as somebody's.
                Effect::SaveBook if self.state.signed_out => {}
                Effect::SaveBook => {
                    let (file, book) = (self.home.join("library.json"), self.state.book.clone());
                    self.saver.replace("That was not saved", file.to_string_lossy().into_owned(), move || library::save(&file, &book));
                }
                Effect::Fullscreen(on) => {
                    if let Some(w) = self.gfx.as_ref().map(|g| g.main.window.clone()) {
                        if on {
                            // It fills the screen it is on, and stays with that one.
                            let (here, main) = (w.current_monitor(), w.primary_monitor());
                            self.state.settings.screen = here.filter(|m| Some(m) != main.as_ref()).and_then(|m| m.name()).unwrap_or_default();
                            w.set_fullscreen(Some(self.full(&w)));
                            self.check_save();
                        } else {
                            w.set_fullscreen(None);
                        }
                    }
                }
                Effect::Rescan => {
                    self.find_own();
                    self.load_pictures();
                    art::retry_all(&self.dir.join("art"));
                    xbox::pages::Pages::forget(&xbox::xenia::cache(&self.dir));
                    self.scan();
                    self.xbox(xbox::work::Ask::Look);
                    self.ps2(ps2::work::Ask::Look);
                    self.ps3(ps3::work::Ask::Look);
                    self.find_steam();
                    scan_apps(self.dir.clone(), self.proxy.clone());
                    check_tube(self.proxy.clone());
                }
                Effect::GetArtwork => self.scan(),
                Effect::Grid(ticket, ask) => {
                    let (dir, key, proxy) = (self.dir.join("art"), self.state.settings.steamgriddb_key.clone(), self.proxy.clone());
                    std::thread::spawn(move || art::ask(art::Sites::default(), &key, &dir, ask, |r| proxy.send_event(Msg::Grid(ticket, r)).is_ok()));
                }
                Effect::Hero(g) => {
                    let key = self.state.settings.steamgriddb_key.clone();
                    self.away(move |dir, proxy| {
                        if let Some(p) = art::hero(art::Sites::default(), &key, &dir.join("art"), &g) {
                            let _ = proxy.send_event(Msg::Hero(g.target, p));
                        }
                    });
                }
                Effect::PasteKey(whose) => {
                    self.state.use_key(whose, platform::clipboard(), now);
                    for key in [&self.state.settings.steam_key, &self.state.settings.steamgriddb_key] {
                        log::hide_key(key);
                    }
                    // SteamGridDB may have what Steam did not.
                    if whose == Keys::SteamGridDb && !self.state.settings.steamgriddb_key.is_empty() && self.state.settings.download_artwork {
                        art::retry_all(&self.dir.join("art"));
                        self.scan();
                    }
                    // Saving the key and asking the first question.
                    return self.effects(el);
                }
                Effect::Friends => {
                    let (key, user, turn) = (self.state.settings.steam_key.clone(), self.state.steam_id(), self.state.turn);
                    self.away(move |dir, proxy| {
                        let send = |r| proxy.send_event(Msg::Friends(turn, r)).is_ok();
                        art::friends_online(art::Sites::default(), &key, user, &dir.join("art/avatars"), send);
                    });
                }
                Effect::Achievements(app) => {
                    let (key, user, turn) = (self.state.settings.steam_key.clone(), self.state.steam_id(), self.state.turn);
                    let language = lang::code(&self.state.settings.language);
                    self.away(move |dir, proxy| {
                        let send = |r| proxy.send_event(Msg::Achievements(turn, r)).is_ok();
                        art::achievements(art::Sites::default(), &key, user, app, &language, &dir.join("art/achievements"), send);
                    });
                }
                Effect::AllAchievements(apps) => {
                    let (key, user, turn) = (self.state.settings.steam_key.clone(), self.state.steam_id(), self.state.turn);
                    self.away(move |dir, proxy| {
                        let send = |r| proxy.send_event(Msg::Achievements(turn, r)).is_ok();
                        art::all_achievements(art::Sites::default(), &key, user, apps, &dir.join("art/achievements"), send);
                    });
                }
                Effect::XboxAchievements(folder, id) => {
                    let turn = self.state.turn;
                    self.away(move |dir, proxy| {
                        let _ = proxy.send_event(Msg::Achievements(turn, xbox::gpd::achievements(&folder, id, &dir.join("art/achievements"))));
                    });
                }
                Effect::Ps3Trophies(w) => {
                    let (turn, kept) = (self.state.turn, self.state.ps3.kept.clone());
                    self.away(move |dir, proxy| {
                        let _ = proxy.send_event(Msg::Achievements(turn, ps3::trophies::achievements(&dir, &kept, &w, &dir.join("art/achievements"))));
                    });
                }
                Effect::LocalProgress(of) => {
                    let (turn, kept) = (self.state.turn, self.state.ps3.kept.clone());
                    self.away(move |dir, proxy| {
                        let xbox = of.xbox.iter().flat_map(|(folder, ids)| xbox::gpd::progress(folder, ids)).map(|(id, p)| (achievements::Of::Xbox(id), p));
                        let ps3 = of.ps3.iter().flat_map(|(who, games)| ps3::trophies::progress(&dir, &kept, who, games));
                        let _ = proxy.send_event(Msg::Achievements(turn, achievements::Reply::Local(xbox.chain(ps3).collect())));
                    });
                }
                Effect::ShowFile(p) => {
                    let r = platform::show_file(&p);
                    self.check("Could not open the folder", r);
                }
                Effect::Browser => {
                    let r = platform::browser();
                    self.check("Could not open the browser", r);
                }
                Effect::Choose(what) => {
                    let owner = self.gfx.as_ref().map_or(0, |g| platform::handle(&g.main.window));
                    self.away(move |dir, proxy| {
                        if matches!(what, File::XboxFolder | File::Ps2Folder | File::Ps3Folder | File::Ps3Saves) {
                            let title = if what == File::Ps3Saves { "Choose the folder of the other RPCS3" } else { "Choose a folder with games" };
                            if let Some(p) = platform::choose_folder(owner, title) {
                                let _ = proxy.send_event(Msg::Chosen(what, p, None));
                            }
                            return;
                        }
                        let program = matches!(what, File::Program(_) | File::Xenia | File::Pcsx2 | File::Rpcs3);
                        let kind = match what {
                            _ if program => platform::Pick::Program,
                            File::Profile => platform::Pick::Profile,
                            File::Bios => platform::Pick::Bios,
                            File::Ps2Card => platform::Pick::Card,
                            File::Ps2Codes => platform::Pick::Codes,
                            File::Sony => platform::Pick::Sony,
                            File::Ps3Update => platform::Pick::Update,
                            File::Ps3Codes => platform::Pick::Ps3Codes,
                            _ => platform::Pick::Picture,
                        };
                        let Some(p) = platform::choose_file(owner, kind) else {
                            if matches!(what, File::Xenia | File::Pcsx2 | File::Bios | File::Rpcs3 | File::Sony) {
                                let _ = proxy.send_event(Msg::ChoseNothing);
                            }
                            return;
                        };
                        if what == File::Profile {
                            let _ = proxy.send_event(Msg::Pack(pack::Pack::open(&p).map(Box::new)));
                            return;
                        }
                        let mut game = if program { apps::from_file(&p) } else { None };
                        if let Some(g) = &mut game {
                            let icons = dir.join("icons");
                            apps::saved_icons(&icons, std::slice::from_mut(g));
                            let made = std::cell::Cell::new(None);
                            apps::icons(&icons, std::slice::from_ref(g), |_, p| {
                                made.set(Some(p));
                                true
                            });
                            g.icon = g.icon.take().or(made.take());
                        }
                        let _ = proxy.send_event(Msg::Chosen(what, p, game));
                    });
                }
                Effect::AddOwn { app, game } => {
                    let (file, proxy) = (self.own(app), self.proxy.clone());
                    self.saver.change("That was not saved", move || {
                        library::add_own(&file, &game)?;
                        if !app {
                            let _ = proxy.send_event(Msg::OwnChanged { app });
                        }
                        Ok(())
                    });
                }
                Effect::RenameOwn { app, target, old, title } => {
                    let (file, art, proxy) = (self.own(app), self.dir.join("art"), self.proxy.clone());
                    self.saver.change("That was not saved", move || {
                        library::rename_own(&file, &target, &title)?;
                        art::rename(&art, &target, &old, &title);
                        // The new name may be one that artwork can be found by.
                        let _ = proxy.send_event(Msg::OwnChanged { app });
                        Ok(())
                    });
                }
                Effect::RemoveOwn { app, target } => {
                    let file = self.own(app);
                    self.saver.change("That was not saved", move || library::remove_own(&file, &target));
                }
                Effect::Startup => {
                    let exe = std::env::current_exe().unwrap_or_default().to_string_lossy().into_owned();
                    let s = &mut self.state.settings;
                    // Versions before 0.6.2 used a scheduled task for this.
                    let old_task = !std::mem::replace(&mut s.startup_listed, true);
                    if s.startup_exe != exe || old_task {
                        s.startup_exe = exe;
                        self.check_save();
                    }
                    let s = &self.state.settings;
                    let _ = self.startup.send(platform::AtStart { background: s.startup, boot: s.boot, old_task });
                }
                Effect::TubeLook => check_tube(self.proxy.clone()),
                Effect::GetLiner => self.away(|dir, proxy| setup::get(&liner::LINER, &dir, false, |e| proxy.send_event(Msg::Liner(e)).is_ok())),
                Effect::GetTube { update } => self.away(move |dir, proxy| setup::get(&tube::TUBE, &dir, update, |e| proxy.send_event(Msg::Tube(tube::Event::Setup(e))).is_ok())),
                Effect::FindApps => scan_apps(self.dir.clone(), self.proxy.clone()),
                Effect::UpdateCheck => self.away(|_, proxy| drop(proxy.send_event(Msg::Update(update::check())))),
                Effect::UpdateDownload(v) => self.away(move |dir, proxy| drop(proxy.send_event(Msg::Update(update::download(&dir.join("updates"), &v))))),
                Effect::UpdateInstall(p) => {
                    self.saver.finish();
                    let r = update::install(&p);
                    if !self.check("Could not install the update", r) {
                        self.state.update_failed();
                    }
                }
                Effect::Xbox(ask) => {
                    match &ask {
                        xbox::work::Ask::Stop(_) => self.let_go(),
                        // It goes on once nobody presses anything any more.
                        xbox::work::Ask::Answer(_) => self.hold = None,
                        _ => {}
                    }
                    self.xbox(ask);
                }
                Effect::Ps2(ask) => self.ps2(ask),
                Effect::Ps3(ask) => self.ps3(ask),
                Effect::Cover(game) => {
                    if let Some(g) = &self.gfx {
                        // If the dashboard is not on the screen, the game simply runs on where it is.
                        if !self.hidden && g.main.window.is_minimized() != Some(true) {
                            platform::above(&g.main.window, game);
                        } else if let Some(w) = game {
                            platform::resume(w);
                        }
                    }
                }
                Effect::Export => {
                    let name = self.state.gamertag();
                    let Some(who) = self.state.people.list.iter().find(|p| p.id == self.state.people.current).cloned() else { continue };
                    let content = pack::content(&self.dir, &self.state.xbox.kept);
                    let saver = self.saver.clone();
                    self.away(move |dir, proxy| {
                        saver.finish();
                        let _ = proxy.send_event(Msg::Exported(pack::export(&dir, &who, &name, &content)));
                    });
                }
                Effect::Import { pack, new } => {
                    let content = pack::content(&self.dir, &self.state.xbox.kept);
                    self.away(move |dir, proxy| {
                        let r = pack.put_saves(&dir, &content);
                        let _ = proxy.send_event(Msg::Imported { pack, new, result: r });
                    });
                }
                Effect::LogFolder => {
                    let folder = log::folder(&self.dir);
                    let r = fs::create_dir_all(&folder).and_then(|()| platform::open(&folder.to_string_lossy(), ""));
                    self.check("Could not open the folder", r);
                }
                Effect::Report => self.report(),
                Effect::DataFolder => {
                    let _ = fs::write(self.dir.join("layout.example.json"), include_str!("../assets/layout.json"));
                    if let Err(e) = platform::open(&self.dir.to_string_lossy(), "") {
                        self.state.say(format!("{}: {e}", t!("Could not open the folder")), now);
                    }
                }
                Effect::GuideShown { over_game } => {
                    // In place of what was over the game already, it is still over that game.
                    if !(over_game && self.overlay_focus) {
                        // What has the keyboard, and only if that is the dashboard itself, what lies over it.
                        let ours = self.gfx.as_ref().map_or(0, |g| platform::handle(&g.main.window));
                        let front = platform::front();
                        let covering = self.covering_window();
                        // installer/focus.ps1 reads this.
                        note!(Debug, "guide", "it opens"; dashboard_covered = covering.is_some());
                        let other = front.filter(|f| f.window != ours).or_else(|| covering.and_then(platform::place_of));
                        self.front = other.or(front).filter(|_| over_game);
                    }
                    self.state.live.front = self.front.map(|f| f.window);
                    self.look(recall::now());
                    if let Some(f) = self.front {
                        self.state.used(f.window);
                    }
                    self.set_clock();
                    self.watch_song();
                    if over_game {
                        platform::stop_resuming();
                        if let Err(e) = self.open_overlay(el) {
                            note!(Error, "guide", "the Guide has no window over the game"; error = e);
                            self.state.guide = None;
                            self.state.step_back();
                        }
                        self.hold_games(true);
                    }
                }
                Effect::GuideBack => {
                    if let Some(o) = self.gfx.as_ref().and_then(|g| g.overlay.as_ref()).filter(|_| !self.overlay_focus) {
                        platform::take_front(&o.window);
                    }
                }
                Effect::GuideGone { back_to_game } => {
                    self.watch_song();
                    let front = self.front.take();
                    if back_to_game && let Some(f) = front {
                        self.let_go();
                        platform::resume(f.window);
                    }
                    if let Some(g) = &mut self.gfx {
                        g.overlay = None;
                    }
                    self.set_focus(self.main_focus, false);
                    // Its animations may have ended behind the Guide, and then nothing else would draw it.
                    self.redraw();
                }
                Effect::ShowLauncher => self.show(),
                Effect::Leave => self.hide(),
                Effect::Power(p) => {
                    let window = self.gfx.as_ref().map_or(0, |g| platform::handle(&g.main.window));
                    let saver = self.saver.clone();
                    self.away(move |_, proxy| {
                        saver.finish();
                        if let Err(e) = platform::power(p, window) {
                            let _ = proxy.send_event(Msg::Say(e));
                        }
                    });
                }
                Effect::PadOff => {
                    let pad = self.state.guide.as_ref().and_then(|g| g.by).or(self.state.pad_used);
                    if !self.pads.turn_off(pad) {
                        self.state.pad_off(false, now);
                    }
                }
                Effect::Media(k) => drop(self.media.send(media::Ask::Press(k))),
                Effect::Exit => el.exit(),
            }
        }
    }

    fn minimise(&self) {
        if let Some(g) = self.gfx.as_ref().filter(|_| !self.state.away) {
            g.main.window.set_minimized(true);
        }
    }

    fn own(&self, app: bool) -> PathBuf {
        self.dir.join(if app { "apps.json" } else { "games.json" })
    }

    fn check_save(&mut self) {
        self.placed = None;
        let (dir, s) = (self.dir.clone(), self.state.settings.clone());
        let who = (!self.state.signed_out).then(|| self.state.people.current.clone());
        self.saver.replace("Settings were not saved", format!("settings of {who:?}"), move || match who {
            Some(id) => people::save_settings(&dir, &id, &s),
            None => people::save_shared(&dir, &s),
        });
    }

    fn chosen(&mut self, what: File, path: PathBuf, game: Option<Game>) {
        let now = self.now();
        let name = match what {
            File::Program(p) => {
                return match game {
                    Some(g) => self.state.chosen(p, g, now),
                    None => self.state.say("That cannot be opened from here", now),
                };
            }
            File::XboxFolder => return self.state.xbox_folder(path, now),
            File::Xenia => {
                let good = self.state.xbox.hunt.as_it_is && xbox::xenia::is_xenia(&path);
                return self.state.chose_emulator(Console::Xbox, path, good, now);
            }
            File::Ps2Folder => return self.state.ps2_folder(path, now),
            File::Pcsx2 => {
                let good = self.state.ps2.hunt.as_it_is && ps2::pcsx2::is_pcsx2(&path);
                return self.state.chose_emulator(Console::Ps2, path, good, now);
            }
            File::Bios => return self.ps2(ps2::work::Ask::Bios(path)),
            File::Ps2Card => return self.state.ps2_card(path),
            File::Ps2Codes => return self.state.ps2_codes(path),
            File::Ps3Folder => return self.state.ps3_folder(path, now),
            File::Rpcs3 => {
                let good = self.state.ps3.hunt.as_it_is && ps3::rpcs3::is_rpcs3(&path);
                return self.state.chose_emulator(Console::Ps3, path, good, now);
            }
            File::Sony => return self.state.ps3_sony(path, now),
            File::Ps3Saves => return self.state.ps3_saves(path),
            File::Ps3Update => return self.state.ps3_package(path, now),
            File::Ps3Codes => return self.state.ps3_codes(path),
            // It was looked through where it was chosen.
            File::Profile => return,
            File::Background => "background",
            File::GamerPicture => "gamer",
        };
        if self.state.signed_out {
            return self.state.say("Sign in first", now);
        }
        let r = keep_picture(&path, &self.home, name);
        if self.check("Could not use that", r) {
            if name == "background" {
                self.state.settings.background = "picture".into();
                self.check_save();
            }
            self.load_pictures();
            if name == "gamer" {
                self.state.gamer_done(now);
            }
        }
    }

    /// The saved games of a profile from a file are in place, unless something went wrong.
    fn imported(&mut self, pack: pack::Pack, new: bool, r: Result<(), String>) {
        let now = self.now();
        if !self.check("The profile was not added", r) {
            return;
        }
        let name = pack.note.name.clone();
        if new {
            let r = people::add(&self.dir, &mut self.state.people, &name, &self.state.settings).and_then(|id| {
                if let Some(p) = self.state.people.list.iter_mut().find(|p| p.id == id) {
                    (p.xbox, p.plain) = (pack.note.xbox.clone(), pack.note.plain);
                }
                pack.put_cards(&self.dir, &id)?;
                pack.put_home(&self.dir, &id)?;
                pack.put_person(&people::home(&self.dir, &id))
            });
            self.save_people();
            self.state.people_changed();
            self.load_pictures();
            if !self.check("The profile was not added", r) {
                return;
            }
            note!(Info, "profile.import", "added someone from a file"; xbox = pack.note.xbox.is_some());
            self.state.say(t!("{} is here now. Find them under Switch profile", name), now);
        } else {
            let who = self.state.people.list.iter().find(|p| p.xbox.as_ref().is_some_and(|x| xbox::profile::Xuid::parse(&x.xuid) == pack.xuid())).map(|p| p.id.clone());
            let r = who.map_or(Ok(0), |w| Ok::<_, String>(pack.put_cards(&self.dir, &w)? + pack.put_home(&self.dir, &w)?));
            if !self.check("The profile was not added", r.map(drop)) {
                return;
            }
            self.state.say(t!("The saved games of {} are in place", name), now);
        }
        self.xbox(xbox::work::Ask::Look);
    }

    /// Read the user's own pictures again. The one of their Steam account stands in for a gamer picture.
    fn load_pictures(&mut self) {
        let s = &mut self.state;
        for p in &mut s.people.list {
            let own = find_pictures(&people::home(&self.dir, &p.id)).remove("gamer").map(PathBuf::from);
            let steam = p.linked().filter(|_| !p.plain).and_then(|id| s.accounts.iter().find(|a| a.id == id)?.profile.picture.clone());
            p.picture = own.or(steam);
        }
        // The dashboard is still that of somebody else.
        if s.behind.is_some() {
            return;
        }
        // With nobody signed in it looks as it did when it was new.
        self.pictures = if s.signed_out { HashMap::new() } else { find_pictures(&self.home) };
        let me = s.people.list.iter().find(|p| p.id == s.people.current).filter(|_| !s.signed_out);
        if let Some(p) = me.and_then(|p| p.picture.as_ref()) {
            self.pictures.insert("gamer".into(), p.to_string_lossy().into_owned());
        }
        if let Some(g) = &mut self.gfx {
            g.renderer.forget_pictures();
        }
    }

    /// A borderless, see-through window above everything on the game's screen.
    fn open_overlay(&mut self, el: &ActiveEventLoop) -> Result<(), String> {
        if self.overlay_focus && self.gfx.as_ref().is_some_and(|g| g.overlay.is_some()) {
            self.restart_guide();
            self.redraw();
            return Ok(());
        }
        let Some(g) = &self.gfx else { return Ok(()) };
        let screen = screen_of(self.front, el, &g.main.window)?;
        let view = g.new_overlay(el, screen.position(), screen.size())?;
        let window = view.window.clone();
        if view.config.format != g.main.config.format {
            return Err("the two windows need different colour formats".into());
        }
        self.gfx.as_mut().unwrap().overlay = Some(view);
        self.pointer = None;
        self.restart_guide();
        self.paint(window.id());
        window.set_visible(true);
        platform::take_front(&window);
        note!(Debug, "guide", "its window is there");
        self.restart_guide();
        Ok(())
    }

    /// Whether news needs a window of its own: a game is in front of the dashboard, and not the Guide.
    fn wants_notice(&self) -> bool {
        !self.main_focus && !self.booting && self.state.shows_news() && self.state.playing_in_front(platform::in_front) && self.gfx.as_ref().is_some_and(|g| g.overlay.is_none())
    }

    /// Open or close that window, and go on to the next message, also while nothing else is being drawn.
    fn look_after_notices(&mut self, el: &ActiveEventLoop) {
        let now = self.now();
        let guide = self.gfx.as_ref().is_some_and(|g| g.overlay.is_some());
        self.state.set_noticed(guide || !self.hidden || self.state.playing_in_front(platform::in_front));
        if self.state.has_news() && self.state.notices_tick(now) {
            self.after(el);
        }
        let (wanted, there) = (self.wants_notice(), self.gfx.as_ref().is_some_and(|g| g.notice.is_some()));
        if wanted && !there {
            if let Err(e) = self.open_notice(el) {
                note!(Warn, "notice", "there is no window for it over the game"; error = e);
                self.state.set_noticed(false);
            }
        } else if there && !wanted {
            self.state.apart = false;
            if let Some(g) = &mut self.gfx {
                g.notice = None;
            }
            // The dashboard or the Guide may have to show the rest of it.
            self.redraw();
        }
    }

    /// A small, see-through window at the bottom of the game's screen. The game keeps the focus, and all
    /// clicks and buttons.
    fn open_notice(&mut self, el: &ActiveEventLoop) -> Result<(), String> {
        let Some(g) = &mut self.gfx else { return Ok(()) };
        let screen = screen_of(platform::front(), el, &g.main.window)?;
        let (at, size) = (screen.position(), screen.size());
        let [x, y, w, h] = Fit::new(size.width, size.height).place(scene::NOTICE_AREA);
        let window = Arc::new(el.create_window(notice_window(PhysicalPosition::new(at.x + x, at.y + y), PhysicalSize::new(w.max(1) as u32, h.max(1) as u32))).map_err(|e| e.to_string())?);
        let surface = g.gpu.instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
        let view = View::new(&g.gpu, window.clone(), surface, true)?;
        if view.config.format != g.main.config.format {
            return Err("the two windows need different colour formats".into());
        }
        // Better none than a black box over the game.
        if cfg!(windows) && view.config.alpha_mode != wgpu::CompositeAlphaMode::PreMultiplied {
            return Err("the window cannot be see-through".into());
        }
        g.notice = Some(view);
        self.state.apart = true;
        let _ = window.set_cursor_hittest(false);
        platform::let_through(&window);
        self.state.restart_notice(self.now());
        self.paint(window.id());
        window.set_visible(true);
        // Showing it has set its styles again.
        platform::let_through(&window);
        self.state.restart_notice(self.now());
        window.request_redraw();
        Ok(())
    }

    /// Making its window took a moment: play the opening from its first frame.
    fn restart_guide(&mut self) {
        let now = self.now();
        if let Some(g) = &mut self.state.guide {
            g.opened = now;
        }
    }

    fn key(&mut self, ev: KeyEvent, el: &ActiveEventLoop) {
        if ev.state != ElementState::Pressed {
            return;
        }
        let typing = self.state.typing();
        // With a real keyboard, Enter means done, whichever key of the on-screen one is selected.
        if ev.logical_key == Key::Named(NamedKey::Enter) && typing {
            let now = self.now();
            self.state.submit_text(now);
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
                if self.state.wants_key() {
                    self.state.input(Action::Details, now);
                } else if typing {
                    platform::clipboard().iter().flat_map(|t| t.chars()).for_each(|c| self.state.type_char(c));
                }
                return self.after(el);
            }
            Key::Character(c) if self.ctrl && c.eq_ignore_ascii_case("f") && !typing => Action::Options,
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
        if let Some(h) = self.hit() {
            let now = self.now();
            self.state.point(h, now);
        }
    }

    fn draw(&mut self, id: WindowId, el: &ActiveEventLoop) {
        let now = self.now();
        self.state.tick(now);
        self.effects(el);
        self.share_windows();
        self.paint(id);
    }

    fn paint(&mut self, id: WindowId) {
        use wgpu::CurrentSurfaceTexture as T;
        let hidden = self.hidden;
        let Some(g) = &mut self.gfx else { return };
        // The window may have closed since this redraw was asked for.
        let Some(pane) = g.pane(id) else { return };
        let Some(v) = std::iter::once(&mut g.main).chain(&mut g.overlay).chain(&mut g.notice).find(|v| v.window.id() == id) else { return };
        if (hidden && pane == Pane::Main) || v.config.width == 0 || v.config.height == 0 {
            return;
        }
        let frame = match v.surface.get_current_texture() {
            T::Success(f) | T::Suboptimal(f) => f,
            T::Lost => {
                match g.gpu.instance.create_surface(v.window.clone()) {
                    Ok(s) => v.surface = s,
                    Err(e) => return note!(Error, "render", "nothing can be drawn into the window"; error = e),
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
        let pics = |id: &str| self.pictures.get(id).cloned();
        let (w, h) = (v.config.width, v.config.height);
        let (layers, fit, clear) = match pane {
            Pane::Main => (scene::build(&self.state, &pics, now), Fit::new(w, h), wgpu::Color::BLACK),
            Pane::Guide => (scene::build_overlay(&self.state, &pics, now), Fit::new(w, h), wgpu::Color::TRANSPARENT),
            Pane::Notice => (scene::build_notice(&self.state, now), Fit::part(scene::NOTICE_AREA, w), wgpu::Color::TRANSPARENT),
        };
        g.renderer.draw_part(&layers, fit, w, h, &frame.texture.create_view(&Default::default()), clear);
        v.window.pre_present_notify();
        g.renderer.queue.present(frame);
        if more {
            v.window.request_redraw();
        }
        self.start_the_rest("the dashboard is there");
    }

    /// Get ready for the screens that could come next, while nothing is moving.
    fn prepare(&mut self, el: &ActiveEventLoop) {
        let Some(g) = &mut self.gfx else { return };
        // The first window of its kind takes much longer than those after it. Nobody should wait for that over a game.
        if !std::mem::replace(&mut self.practised, true) && g.overlay.is_none() {
            drop(g.new_overlay(el, Default::default(), winit::dpi::PhysicalSize::new(64, 64)));
        }
        for l in scene::upcoming(&self.state, &|id| self.pictures.get(id).cloned()) {
            g.renderer.warm(&l, g.main.config.width, g.main.config.height);
        }
        self.warm = false;
    }

    fn open_window(&mut self, el: &ActiveEventLoop) -> Result<Gfx, String> {
        // Nearly always this is all.
        if let Some(e) = self.early.take()
            && let Ok(g) = self.open_with(el, wgpu::Backends::all(), Some(e))
        {
            return Ok(g);
        }
        platform::load_system_libraries();
        let mut problems = String::new();
        for (name, b) in backends() {
            match self.open_with(el, b, None) {
                Ok(g) => return Ok(g),
                Err(e) => problems += &format!("{name}: {e}\n"),
            }
        }
        Err(problems)
    }

    fn open_with(&self, el: &ActiveEventLoop, backends: wgpu::Backends, early: Option<std::thread::JoinHandle<Option<Early>>>) -> Result<Gfx, Box<dyn std::error::Error>> {
        let s = &self.state.settings;
        let mut attrs = Window::default_attributes()
            .with_title("RX360")
            .with_visible(false) // until there is something to show
            .with_inner_size(LogicalSize::new(1280.0, 720.0))
            .with_min_inner_size(LogicalSize::new(480.0, 270.0))
            .with_window_icon(platform::icon());
        // Where it was last time, if that screen is still there.
        let screens: Vec<_> = el.available_monitors().map(|m| (m.position().x, m.position().y, m.size().width, m.size().height)).collect();
        let screen = find_screen(el.available_monitors(), el.primary_monitor(), &s.screen);
        if let Some(p) = s.place.filter(|p| is_visible(p, &screens)) {
            attrs = attrs.with_position(PhysicalPosition::new(p.x, p.y)).with_inner_size(PhysicalSize::new(p.w, p.h)).with_maximized(p.maximised && !s.fullscreen);
        } else if let Some(m) = screen.as_ref().filter(|_| !s.screen.is_empty()) {
            attrs = attrs.with_position(PhysicalPosition::new(m.position().x + 80, m.position().y + 80));
        }
        // Going full screen also takes the front, so it has to wait when starting in the background.
        let full = (s.fullscreen && !self.state.away).then_some(Fullscreen::Borderless(screen));
        // On Windows, a window made in full screen presses the Alt key to get to the front.
        let attrs = if cfg!(windows) { attrs } else { attrs.with_fullscreen(full.clone()) };
        let window = Arc::new(el.create_window(attrs)?);
        let (proxy, saver) = (self.proxy.clone(), self.saver.clone());
        platform::when_told_to_end(platform::handle(&window), move || {
            let _ = proxy.send_event(Msg::End);
            // Windows may not wait for more than this.
            saver.finish();
        });
        if cfg!(windows) && full.is_some() {
            window.set_fullscreen(full);
        }
        times::step("the window is made");
        let ids = platform::screen_gpu(&window);
        let (instance, surface, card, ready) = match early {
            Some(e) => {
                let e = e.join().ok().flatten().ok_or("there is no graphics card")?;
                let surface = e.instance.create_surface(window.clone())?;
                if e.ids != ids || !e.card.3.is_surface_supported(&surface) {
                    return Err("the window is on the screen of another graphics card".into());
                }
                (e.instance, surface, e.card, Some(e.renderer))
            }
            None => {
                let instance = new_instance(backends);
                let surface = instance.create_surface(window.clone())?;
                let card = shot::gpu(&instance, Some(&surface), backends, ids)?;
                (instance, surface, card, None)
            }
        };
        let (info, device, queue, adapter) = card;
        let gpu = Gpu { instance, adapter, small: info.device_type == wgpu::DeviceType::IntegratedGpu, name: info.name, device };
        let main = View::new(&gpu, window, surface, false)?;
        times::step("the screen is ready to draw to");
        let renderer = match ready.filter(|r| r.format() == main.config.format) {
            Some(r) => r,
            None => Renderer::new(gpu.device.clone(), queue, main.config.format, new_loader(&self.proxy), render::read_fonts(), render::Needs::of(s)),
        };
        // Windows would fade it in, which only makes it later.
        platform::animate(&main.window, false);
        main.window.set_visible(!self.state.away);
        if !self.state.away {
            platform::take_front(&main.window);
        }
        Ok(Gfx { gpu, main, overlay: None, notice: None, renderer })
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
                self.state.window = Fit::new(g.main.config.width, g.main.config.height).window();
                self.state.dark = platform::dark_apps();
                self.gfx = Some(g);
            }
            Err(e) => {
                report(&self.dir, &format!("RX360 could not start the graphics.\n\n{e}"));
                return el.exit();
            }
        }
        self.warm = true; // once there is nothing better to do
        // Start-up work is over: play the entrance from its first frame.
        self.state.entrance.start = self.now();
        if self.booting {
            self.show();
        }
        if !self.state.away {
            let now = self.now();
            self.state.start_opening(now);
        }
        if self.state.away {
            self.start_the_rest("it waits in the background");
        }
        self.after(el);
    }

    fn new_events(&mut self, _: &ActiveEventLoop, cause: StartCause) {
        // Something was due now, such as the next step of a progress bar.
        if matches!(cause, StartCause::ResumeTimeReached { .. }) {
            self.redraw();
        }
    }

    fn user_event(&mut self, el: &ActiveEventLoop, m: Msg) {
        match m {
            Msg::Hotkey => {
                self.check_focus();
                self.act(Action::Guide, el);
            }
            Msg::Pad(input::Event::Action(a, pad)) => {
                let changed = self.check_focus();
                // It may have been pressed just before another program came, or for one that lies over the dashboard.
                if !matches!(a, Action::Guide | Action::Power) && !self.has_pads() {
                    if changed {
                        self.after(el);
                    }
                    return;
                }
                // Nothing happens in the Guide or on the dashboard of somebody else.
                let now = self.now();
                if self.state.pad_acts(pad, a, now) {
                    self.show_pointer(false);
                    self.act(a, el);
                    self.state.seats.acting = None;
                } else {
                    // It may have been told why.
                    self.redraw();
                }
            }
            Msg::Pad(input::Event::Pads(p, windows)) => {
                let now = self.now();
                self.state.pads_elsewhere = !windows;
                self.state.set_pads(p, now);
                // The Guide may have lost its controller.
                self.after(el);
            }
            Msg::Pad(input::Event::Off(off)) => {
                let now = self.now();
                self.state.pad_off(off, now);
                self.after(el);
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
                times::step("the games are known");
                self.state.set_games(g);
                self.warm = true;
                self.redraw();
            }
            Msg::Apps(a) => {
                times::step("the apps are known");
                self.state.set_apps(a);
                // Now that the dashboard's own apps are among them.
                art::use_saved(&self.dir.join("art"), &mut self.state.apps);
                self.warm = true;
                let (now, in_front) = (self.now(), self.main_focus);
                self.state.liner_ready(in_front, now);
                self.after(el);
            }
            Msg::Icon(target, icon) => {
                self.state.set_icon(&target, icon);
                self.redraw();
            }
            Msg::Info(i) => {
                self.state.set_info(i);
                self.redraw();
            }
            Msg::Hero(target, p) => {
                self.state.set_hero(&target, p);
                self.redraw();
            }
            // An answer to someone who is not here any more.
            Msg::Friends(turn, _) | Msg::Achievements(turn, _) if turn != self.state.turn => {
                let now = self.now();
                // Unless they only wait behind the Guide of somebody else.
                if let Some(b) = self.state.behind.as_mut().filter(|b| b.turn == turn) {
                    match m {
                        Msg::Friends(_, f) => b.friends_reply(f, now),
                        Msg::Achievements(_, r) => b.achievements_reply(r, now),
                        _ => {}
                    }
                }
            }
            Msg::Friends(_, f) => {
                let now = self.now();
                self.state.friends_reply(f, now);
                self.after(el);
            }
            Msg::Achievements(_, r) => {
                let now = self.now();
                self.state.achievements_reply(r, now);
                self.after(el);
            }
            Msg::Steam(all, now) => {
                let (old, whose) = (self.state.accounts.clone(), self.state.steam_id());
                self.state.steam_found(all, now);
                if old != self.state.accounts || whose != self.state.steam_id() {
                    self.load_pictures();
                }
                self.after(el);
            }
            Msg::Gamer(r) => {
                let now = self.now();
                self.state.gamer_reply(r, now);
                self.after(el);
            }
            Msg::Update(e) => {
                let now = self.now();
                let in_front = self.main_focus;
                self.state.update_event(e, in_front, now);
                self.after(el);
            }
            Msg::Xbox(e) => {
                if let xbox::work::Event::Ended { target, .. } | xbox::work::Event::NotStarted { target, .. } = &e {
                    // A Xenia that is opened later is not that game.
                    self.launches.retain(|l| l.target != *target);
                }
                let now = self.now();
                if let xbox::work::Event::Asks(wanted) = e {
                    // It may have opened its window only just now.
                    self.look(recall::now());
                    self.state.game_asks(wanted, input::last(), now);
                    self.ask_for_game(el);
                    return;
                }
                let told = matches!(e, xbox::work::Event::Answered { .. });
                self.state.xbox_event(e, now);
                // It went on to hear the answer. The dashboard is in front by now, or it did not work.
                if told && (self.main_focus || self.state.joining.is_some()) {
                    self.hold_games(true);
                }
                self.after(el);
            }
            Msg::Ps2(e) => {
                if let ps2::work::Event::Ended { target, .. } | ps2::work::Event::NotStarted { target, .. } = &e {
                    self.launches.retain(|l| l.target != *target);
                }
                let now = self.now();
                self.state.ps2_event(e, now);
                self.after(el);
            }
            Msg::Ps3(e) => {
                if let ps3::work::Event::Ended { target, .. } | ps3::work::Event::NotStarted { target, .. } = &e {
                    self.launches.retain(|l| l.target != *target);
                }
                let now = self.now();
                self.state.ps3_event(e, now);
                self.after(el);
            }
            Msg::ChoseNothing => {
                self.state.xbox.next = None;
                self.state.chose_no_ps2_file();
                self.state.chose_no_ps3_file();
            }
            Msg::Liner(e) => {
                let now = self.now();
                self.state.liner_event(e, now);
                self.after(el);
            }
            Msg::Tube(e) => {
                let now = self.now();
                self.state.tube_event(e, now);
                self.state.tube_ready(self.main_focus, now);
                self.after(el);
            }
            Msg::Media((song, volume)) => {
                let song = song.map(|mut s| {
                    let id = format!(r"shell:AppsFolder\{}", s.app);
                    let app = self.state.apps.iter().find(|a| a.target.eq_ignore_ascii_case(&id));
                    s.app = app.map_or_else(|| media::app_name(&s.app), |a| a.title.clone());
                    s
                });
                let now = self.now();
                let changed = self.state.set_player(song, volume, now);
                if changed {
                    let tile = self.state.layout.tabs.iter().flat_map(|t| &t.tiles).find(|t| self.state.song_on(t).is_some());
                    // installer/song.ps1 reads this.
                    note!(Debug, "media", "a tile shows the song"; tile = tile.map_or("", |t| &t.id));
                }
                // The Guide also shows how far it is.
                if changed || self.state.guide.is_some() {
                    self.redraw();
                }
            }
            Msg::Open(now) => {
                self.look(now);
                self.check_focus();
                self.after(el);
            }
            Msg::Chosen(what, path, game) => {
                self.chosen(what, path, game);
                self.after(el);
            }
            Msg::Pack(r) => {
                let now = self.now();
                match r {
                    Ok(p) => self.state.found_pack(p, now),
                    Err(e) => self.state.say(e, now),
                }
                self.after(el);
            }
            Msg::Exported(r) => {
                let file = r.as_ref().ok().cloned();
                if self.check("Your profile was not saved to a file", r.map(drop))
                    && let Some(p) = file
                {
                    let now = self.now();
                    self.state.say("Your profile is in the folder exports", now);
                    let r = platform::show_file(&p);
                    self.check("Could not open the folder", r);
                }
                self.after(el);
            }
            Msg::Imported { pack, new, result } => {
                self.imported(*pack, new, result.map(drop));
                self.after(el);
            }
            Msg::NotSaved(what, why) => {
                self.check(what, Err(why));
                self.redraw();
            }
            Msg::OwnChanged { app: true } => scan_apps(self.dir.clone(), self.proxy.clone()),
            Msg::OwnChanged { app: false } => self.scan(),
            Msg::LookSaved(name) => {
                self.find_own();
                let now = self.now();
                self.state.say(t!("Saved as {}", name), now);
                self.redraw();
            }
            Msg::Mistake(p) => {
                self.state.warn(p);
                self.redraw();
            }
            Msg::Say(text) => {
                let now = self.now();
                self.state.say(text, now);
                self.redraw();
            }
            Msg::Show => {
                let now = self.now();
                self.state.close_guide(false, now);
                self.show();
                self.after(el);
            }
            Msg::End => el.exit(),
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, ev: WindowEvent) {
        // Events also arrive from windows that are already gone.
        let Some(g) = self.gfx.as_mut() else { return };
        let Some(pane) = g.pane(id) else { return };
        if pane == Pane::Notice {
            // It can only be looked at.
            match ev {
                WindowEvent::RedrawRequested => self.draw(id, el),
                WindowEvent::Resized(s) if s.width > 0 && s.height > 0 => {
                    let device = g.gpu.device.clone();
                    if let Some(v) = g.view(id) {
                        v.resize(&device, s.width, s.height);
                        v.window.request_redraw();
                    }
                }
                _ => {}
            }
            return;
        }
        let overlay = pane == Pane::Guide;
        // Nobody types into what cannot be seen, though Windows may leave the keyboard there.
        if !overlay && matches!(ev, WindowEvent::KeyboardInput { .. }) && (self.state.away || g.main.window.is_minimized() == Some(true)) {
            return;
        }
        let key = match &ev {
            WindowEvent::KeyboardInput { event, .. } => Some((input::Key::Board(event.physical_key), event.state)),
            WindowEvent::MouseInput { button, state, .. } => Some((input::Key::Mouse(*button), *state)),
            _ => None,
        };
        match key {
            Some((k, ElementState::Pressed)) => _ = self.keys.insert(k),
            Some((k, ElementState::Released)) => _ = self.keys.remove(&k),
            None => {}
        }
        match ev {
            WindowEvent::CloseRequested if overlay => self.act(Action::Back, el),
            // Settings > Exit still turns it off.
            WindowEvent::CloseRequested => {
                let kind = if self.state.settings.startup { interlude::Kind::Leaving } else { interlude::Kind::Exiting };
                // Nothing can be seen go from a window that is not on the screen.
                let seen = !self.hidden && self.gfx.as_ref().is_some_and(|g| g.main.window.is_minimized() != Some(true));
                let now = self.now();
                self.state.go(kind, seen, now);
                self.after(el);
            }
            WindowEvent::Focused(f) => {
                self.focused(overlay, f);
                if f && !overlay {
                    self.state.back_from_page();
                }
                self.after(el);
            }
            WindowEvent::Occluded(o) if !overlay && !self.state.away => {
                self.hidden = o;
                if !o {
                    g.main.window.request_redraw();
                }
            }
            WindowEvent::Resized(s) => {
                // Windows reports a minimised window as 0x0.
                let empty = s.width == 0 || s.height == 0;
                if !overlay {
                    self.hidden = empty || self.state.away;
                }
                if !empty {
                    if !overlay {
                        self.state.window = Fit::new(s.width, s.height).window();
                    }
                    let device = g.gpu.device.clone();
                    if let Some(v) = g.view(id) {
                        v.resize(&device, s.width, s.height);
                        v.window.request_redraw();
                    }
                }
                self.warm |= !overlay;
                if !overlay {
                    self.note_place();
                }
            }
            // Perhaps onto another screen, with another refresh rate.
            WindowEvent::ThemeChanged(_) => {
                self.state.dark = platform::dark_apps();
                self.redraw();
            }
            WindowEvent::Moved(_) if !overlay => {
                let hz = refresh_rate(&g.main.window);
                if hz != self.hz {
                    self.hz = hz;
                    g.main.config.desired_maximum_frame_latency = pace::frames_in_flight(hz);
                    g.main.surface.configure(&g.gpu.device, &g.main.config);
                    self.redraw();
                }
                self.note_place();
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
            WindowEvent::MouseWheel { delta, .. } => {
                let y = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y as f64,
                    MouseScrollDelta::PixelDelta(p) => p.y,
                };
                if y != 0.0
                    && let Some(a) = self.state.wheel(y > 0.0)
                {
                    self.act(a, el);
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button, .. } => match (button, self.hit()) {
                (MouseButton::Left, Some(h)) => {
                    let now = self.now();
                    self.state.click(h, now);
                    self.after(el);
                }
                (MouseButton::Right | MouseButton::Back, _) => self.act(Action::Back, el),
                _ => {}
            },
            WindowEvent::RedrawRequested => self.draw(id, el),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        self.look_after_notices(el);
        let now = self.now();
        let overlay = self.gfx.as_ref().is_some_and(|g| g.overlay.is_some());
        let notice = self.gfx.as_ref().is_some_and(|g| g.notice.is_some());
        let seen = overlay || notice || !self.hidden;
        if self.booting {
            // The desktop appears a moment after signing in, on top of everything.
            if now > BOOT {
                self.booting = false;
            } else if !self.main_focus && !overlay && platform::desktop_in_front() {
                self.show();
            }
        }
        // What waits for an animation happens even if nothing of it gets drawn.
        let ends = self.state.interlude.map(|i| i.ends());
        if ends.is_some_and(|t| now >= t) {
            self.state.tick(now);
            self.after(el);
        }
        if seen && now >= self.clock_due {
            self.clock_due = now + (60 - library::unix_now() % 60) as f64 + 0.05;
            if self.set_clock() {
                self.redraw();
            }
        }
        if let Some((_, on)) = self.hold.filter(|h| now >= h.0) {
            self.hold = None;
            if on { platform::hold(&self.state.to_hold()) } else { platform::let_go() }
        }
        if !self.later.is_empty() {
            self.after(el);
        }
        if self.state.asked.is_some() {
            self.ask_for_game(el);
        }
        // Not while it is still being moved.
        if self.placed.is_some_and(|t| now > t + 1.0) {
            self.check_save();
        }
        let mut next = match self.state.wake(now) {
            _ if !seen => f64::MAX,
            Wake::Never => f64::MAX,
            Wake::At(t) if t > now => t,
            Wake::Now | Wake::At(_) => {
                self.redraw();
                f64::MAX
            }
        };
        // News waits its turn even while nothing can be drawn.
        if !seen && self.state.has_news() {
            next = now + 0.25;
        }
        if self.warm && self.state.wake(now) != Wake::Now && !self.hidden {
            self.prepare(el);
        }
        if seen {
            next = next.min(self.clock_due);
        }
        if self.booting {
            next = next.min(now + 0.4);
        }
        if let Some((t, _)) = self.hold {
            next = next.min(t);
        }
        if self.state.asked.is_some() {
            next = next.min(now + 0.25);
        }
        if !self.later.is_empty() {
            next = next.min(now + 0.008);
        }
        if let Some(t) = self.placed {
            next = next.min(t + 1.01);
        }
        if let Some(i) = self.state.interlude {
            next = next.min(i.ends().max(now));
        }
        el.set_control_flow(if next == f64::MAX { ControlFlow::Wait } else { ControlFlow::WaitUntil(self.t0 + Duration::from_secs_f64(next)) });
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        platform::let_go();
        if self.placed.is_some() {
            self.check_save();
        }
        self.saver.finish();
    }
}

/// A window that is only there to be seen. `platform::let_through` does the rest.
fn notice_window(at: PhysicalPosition<i32>, size: PhysicalSize<u32>) -> winit::window::WindowAttributes {
    let attrs = Window::default_attributes()
        .with_title("RX360 notification")
        .with_visible(false)
        .with_active(false)
        .with_transparent(true)
        .with_decorations(false)
        .with_resizable(false)
        .with_window_level(WindowLevel::AlwaysOnTop)
        .with_inner_size(size)
        .with_position(at);
    #[cfg(windows)]
    let attrs = {
        use winit::platform::windows::WindowAttributesExtWindows;
        // Without a picture of its own that Windows keeps, there is nothing behind what is drawn.
        attrs.with_skip_taskbar(true).with_drag_and_drop(false).with_no_redirection_bitmap(true)
    };
    // Elsewhere it would be given the focus as soon as it is there.
    #[cfg(target_os = "linux")]
    let attrs = winit::platform::x11::WindowAttributesExtX11::with_override_redirect(attrs, true);
    attrs
}

/// The screen that a window is on, or else the one of the dashboard.
fn screen_of(front: Option<platform::Front>, el: &ActiveEventLoop, main: &Window) -> Result<MonitorHandle, String> {
    let on = |f: platform::Front| {
        el.available_monitors().find(|m| {
            let (p, s) = (m.position(), m.size());
            (p.x..p.x + s.width as i32).contains(&f.centre.0) && (p.y..p.y + s.height as i32).contains(&f.centre.1)
        })
    };
    front.and_then(on).or_else(|| main.current_monitor()).or_else(|| el.available_monitors().next()).ok_or("no screen found".into())
}

/// What is open, and what was open and now stands still, which can seem to have no window.
fn still_there(mut open: Vec<play::Open>, before: &[play::Open], held: &[isize]) -> Vec<play::Open> {
    let is_held = |o: &&play::Open| o.windows.iter().any(|w| held.contains(w));
    for (i, o) in before.iter().enumerate().filter(|(_, o)| is_held(o)) {
        if !open.iter().any(|n| n.windows.iter().any(|w| o.windows.contains(w))) {
            open.retain(|n| !(n.is(&o.title, o.target.as_deref()) && n.windows.is_empty()));
            open.insert(i.min(open.len()), o.clone());
        }
    }
    open
}

/// The folder the sounds of a set are in.
fn sound_dir(dir: &Path, set: audio::SoundSet, pack: &str) -> PathBuf {
    match set {
        audio::SoundSet::SteamDeck => platform::steam_dir().unwrap_or_default().join("steamui").join("sounds"),
        audio::SoundSet::Windows => PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into())).join("Media"),
        // Only ever a folder in there.
        _ if !pack.is_empty() && Path::new(pack).file_name() == Some(pack.as_ref()) => dir.join("sounds").join(pack),
        _ => dir.join("sounds"),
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
    times::step("the program is loaded");
    let has = |a: &str| args.iter().any(|b| b == a);
    let background = has("--background");
    // The window code is not there yet, so keep calls from later copies until it is.
    let (call, calls) = mpsc::channel();
    if !platform::only_copy(!background, move || call.send(()).is_ok()) {
        return;
    }
    platform::hurry(has("--boot"));
    let dir = platform::data_dir();
    let _ = fs::create_dir_all(dir.join("tiles"));
    log::start(&dir, has("--debug"));
    note!(Info, "start", "RX360 starts"; version = env!("CARGO_PKG_VERSION"), system = platform::system(), language = platform::language(), arguments = args.join(" "));
    let folder = dir.clone();
    std::panic::set_hook(Box::new(move |p| {
        platform::let_go();
        note!(Error, "crash", "RX360 stopped working"; why = p);
        report(&folder, &format!("RX360 stopped working.\n\n{p}"));
    }));
    let mut problems = vec![];
    // Nothing has been saved yet, so this is the very first start.
    let first = !dir.join("profiles.json").exists() && !dir.join("settings.json").exists();
    let people = people::load(&dir, &mut problems);
    if let Err(e) = keys::move_old(&dir) {
        note!(Error, "keys", "the keys are still in the settings"; why = e);
    }
    let settings: Settings = people::settings(&dir, &people.current, &mut problems).unwrap_or_else(|| {
        let (clock_24, high_contrast, still) = platform::preferences();
        keys::with(&dir, Settings { clock_24, high_contrast, motion: if still { looks::Motion::Off } else { looks::Motion::Full }, ..Default::default() })
    });
    for key in [&settings.steam_key, &settings.steamgriddb_key] {
        log::hide_key(key);
    }
    let kept = xbox::xenia::Kept::read(&dir, &mut problems);
    let ps2_kept = ps2::pcsx2::Kept::read(&dir, &mut problems);
    let ps3_kept = ps3::rpcs3::Kept::read(&dir, &mut problems);
    let layout = match fs::read_to_string(dir.join("layout.json")) {
        Ok(t) => Layout::parse(&t).unwrap_or_else(|e| {
            problems.push(library::Problem::Layout(e.to_string()));
            Layout::built_in()
        }),
        Err(_) => Layout::built_in(),
    };

    times::step("the settings are read");
    let el = EventLoop::<Msg>::with_user_event().build().expect("event loop");
    let proxy = el.create_proxy();
    // This takes longest by far, so it comes first and the rest goes on beside it.
    let (screen, needs, own) = (settings.screen.clone(), render::Needs::of(&settings), proxy.clone());
    let early = std::thread::spawn(move || get_ready(&screen, needs, &own));
    let shared = input::Shared::default();
    shared.tell_focus(!background);
    let pad = proxy.clone();
    input::start(shared.clone(), move |e| pad.send_event(Msg::Pad(e)).is_ok());
    let press = proxy.clone();
    platform::watch_hotkey(move || press.send_event(Msg::Hotkey).is_ok());
    let show = proxy.clone();
    std::thread::spawn(move || while calls.recv().is_ok() && show.send_event(Msg::Show).is_ok() {});
    scan_games(dir.clone(), proxy.clone(), kept.folders.clone(), ps2_kept.clone(), ps3_kept.folders.clone(), settings.download_artwork, settings.steamgriddb_key.clone());
    art::clear_previews(&dir.join("art"));
    let song = proxy.clone();
    let media = media::start(dir.join("art/previews"), move |n| song.send_event(Msg::Media(n)).is_ok());
    let (startup, wanted) = mpsc::channel::<platform::AtStart>();
    let say = proxy.clone();
    std::thread::spawn(move || {
        for w in wanted {
            if let Err(e) = platform::start_with_windows(w) {
                let _ = say.send_event(Msg::Say(e));
            }
        }
    });
    let told = proxy.clone();
    let saver = saver::Saver::start(move |what, why| drop(told.send_event(Msg::NotSaved(what, why))));
    let mut state = State::new(layout, settings, 0.0);
    match people::book(&dir, &people.current) {
        Ok(book) => state.book = book,
        Err(e) => problems.push(e),
    }
    state.arrange();
    // The first section may be one where the service that was used last is selected.
    state.start_over(0.0);
    state.people = people;
    state.xbox.seen = xbox::work::Seen::of(&dir, &kept);
    state.xbox.kept = kept;
    state.ps2.seen = ps2::work::Seen::of(&dir, &ps2_kept);
    state.ps2.kept = ps2_kept;
    state.ps3.seen = ps3::work::Seen::of(&dir, &ps3_kept);
    state.ps3.kept = ps3_kept;
    // What is on this PC is there from the first frame.
    state.welcome = first && !background;
    let (accounts, steam_now) = local_accounts();
    state.steam_found(accounts, steam_now);
    if !first && state.people.should_ask() {
        // Nobody has signed in yet, whoever was here the last time.
        state.become_guest(0.0);
    }
    // This is not the copy that Windows was told to start, or it was told so in the old way.
    let s = &state.settings;
    let moved = std::env::current_exe().is_ok_and(|e| *e.to_string_lossy() != *s.startup_exe);
    if !background && ((s.startup || s.boot) && moved || s.boot && !s.startup_listed) {
        state.ask_startup(0.0);
    }
    for p in problems {
        note!(Warn, "start", "a file has something wrong with it"; why = p.words());
        state.warn(p);
    }
    if has("--windowed") {
        state.settings.fullscreen = false;
    }
    let busy = Arc::new(AtomicBool::new(false));
    let look = proxy.clone();
    recall::start(busy.clone(), move |n| look.send_event(Msg::Open(n)).is_ok());
    let sounds = audio::start(state.settings.sound_set, state.settings.sound_volume as f32 / 100.0, sound_dir(&dir, state.settings.sound_set, &state.settings.sound_pack));
    state.away = background;
    let mut app = App {
        pictures: HashMap::new(),
        home: people::home(&dir, &state.people.current),
        dir,
        t0: Instant::now(),
        state,
        proxy,
        sounds,
        pads: shared,
        pacer: Default::default(),
        meter: Default::default(),
        meter_shown: 0.0,
        hz: 60.0,
        warm: false,        practised: false,
        main_focus: !background,
        settled: background,
        covering: false,
        overlay_focus: false,
        hold: None,
        later: vec![],
        release: Default::default(),
        keys: Default::default(),
        front: None,
        hidden: background,
        booting: has("--boot"),
        by_windows: background || has("--boot"),
        started: false,
        launches: vec![],
        busy,
        adding: false,
        placed: None,
        media,
        watching: Default::default(),
        startup,
        saver,
        clock_due: 0.0,
        pointer: None,
        pointer_in: None,
        shift: false,
        ctrl: false,
        gfx: None,
        early: Some(early),
    };
    app.load_pictures();
    app.find_own();
    app.restyle();
    if first && !background {
        app.state.open_welcome(0.0);
    } else if app.state.people.should_ask() && !background {
        app.state.open_people(0.0);
    }
    times::step("everything else is started");
    el.run_app(&mut app).expect("event loop");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_that_stands_still_is_still_open() {
        let game = |t: &str, windows: &[isize]| play::Open { title: t.into(), target: Some(t.into()), windows: windows.to_vec(), ..Default::default() };
        let before = [game("a", &[1]), game("b", &[2])];
        assert_eq!(still_there(vec![], &before, &[1]), [game("a", &[1])], "the other one has closed");
        assert_eq!(still_there(vec![game("c", &[3]), game("a", &[])], &before, &[1]), [game("a", &[1]), game("c", &[3])]);
        assert_eq!(still_there(vec![game("a", &[1])], &before, &[1]), [game("a", &[1])]);
        assert!(still_there(vec![], &before, &[]).is_empty());
    }

    #[test]
    fn a_window_only_goes_back_to_where_it_can_be_seen() {
        let two = [(0, 0, 1920, 1080), (1920, 0, 1920, 1080)];
        let at = |x, y| Place { x, y, w: 1280, h: 720, maximised: false };
        assert!(is_visible(&at(100, 100), &two) && is_visible(&at(2000, 100), &two) && is_visible(&at(-8, -8), &two));
        assert!(!is_visible(&at(2000, 100), &two[..1]), "that screen is gone");
        assert!(!is_visible(&at(100, 1050), &two) && !is_visible(&at(100, -700), &two), "its title bar has to be in reach");
        assert!(!is_visible(&Place { w: 0, h: 0, ..at(0, 0) }, &two));
    }

    #[test]
    fn a_pack_of_sounds_is_only_a_folder_beside_the_others() {
        let d = Path::new("/data");
        assert_eq!(sound_dir(d, audio::SoundSet::Own, "Arcade"), d.join("sounds/Arcade"));
        for bad in ["../..", "a/b", "/etc", "..", ""] {
            assert_eq!(sound_dir(d, audio::SoundSet::Own, bad), d.join("sounds"), "{bad}");
        }
    }
}
