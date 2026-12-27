#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod anim;
mod apps;
mod art;
mod audio;
mod brands;
mod friends;
mod gamer;
mod guide;
mod images;
mod input;
mod library;
mod lists;
mod media;
mod osk;
mod pace;
mod pad;
mod picker;
mod platform;
mod recall;
mod render;
mod scene;
mod screens;
mod settings;
mod shelf;
mod shot;
mod state;
mod tube;

use library::Game;
use lists::{File, Keys};
use render::{Fit, Renderer};
use state::{Action, Effect, Hit, Layout, Settings, State, Wake};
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
    event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, StartCause, WindowEvent},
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
    Games(Vec<Game>),
    Apps(Vec<Game>),
    Icon(String, PathBuf),
    Info(Vec<(String, Arc<library::Info>)>),
    Hero(String, PathBuf),
    Friends(friends::Reply),
    Profile(state::Profile),
    Gamer(gamer::Reply),
    Tube(tube::Event),
    Media(media::Now),
    /// The user picked a file; for a program, with what is known of it.
    Chosen(File, PathBuf, Option<Game>),
    /// Something went wrong out of sight.
    Say(String),
    /// The program was started again while this copy was running.
    Show,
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
    sounds: mpsc::Sender<audio::Order>,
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
    /// Nothing of the launcher can be seen, so nothing needs drawing.
    hidden: bool,
    /// Waiting in the background, without even a place on the taskbar.
    away: bool,
    /// Started by Windows, and still making sure of being in front.
    booting: bool,
    /// The window of the game that was used last.
    game: Option<isize>,
    /// Games started from here.
    launches: Vec<recall::Launch>,
    media: mpsc::Sender<media::Ask>,
    startup: mpsc::Sender<platform::AtStart>,
    clock_due: f64,
    pointer: Option<(f64, f64)>,
    /// The window the pointer was last in.
    pointer_in: Option<WindowId>,
    shift: bool,
    ctrl: bool,
    gfx: Option<Gfx>,
}

type Proxy = EventLoopProxy<Msg>;

/// List the games at once, then fill in missing artwork and details as they arrive.
fn scan_games(dir: PathBuf, proxy: Proxy, download: bool, key: String) {
    std::thread::spawn(move || {
        let (art, icons) = (dir.join("art"), dir.join("icons"));
        let mut games = library::load(&dir);
        let missing = art::use_saved(&art, &mut games);
        art::use_info(&art, &mut games);
        apps::saved_icons(&icons, &mut games);
        if proxy.send_event(Msg::Games(games.clone())).is_err() {
            return;
        }
        if download {
            let (art, proxy, games) = (art.clone(), proxy.clone(), games.clone());
            std::thread::spawn(move || art::learn(art::Sites::default(), &art, &games, |i| proxy.send_event(Msg::Info(i)).is_ok()));
        }
        apps::icons(&icons, &games, |t, p| proxy.send_event(Msg::Icon(t.into(), p)).is_ok());
        if download {
            art::download(art::Sites::default(), &key, &art, missing, |f| proxy.send_event(Msg::Art(f)).is_ok());
        }
    });
}

/// List the apps at once, then make the icons that are not saved yet.
fn scan_apps(dir: PathBuf, proxy: Proxy) {
    std::thread::spawn(move || {
        let icons = dir.join("icons");
        let own = library::own(&dir.join("apps.json"));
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

/// The user's name and picture on Steam, as far as they are on this PC.
fn local_profile() -> Option<(u64, state::Profile)> {
    let user = platform::steam_user()?;
    Some((user, library::steam_profile(&platform::steam_dir()?, user)))
}

/// Look again at who uses Steam here, and ask Steam for what is not on this PC.
fn find_profile(dir: PathBuf, proxy: Proxy, download: bool) {
    std::thread::spawn(move || {
        let Some((user, here)) = local_profile() else { return };
        let _ = proxy.send_event(Msg::Profile(here.clone()));
        if download && (here.picture.is_none() || here.name.is_empty()) {
            let _ = proxy.send_event(Msg::Profile(art::profile(art::Sites::default(), user, here, &dir.join("art/avatars"))));
        }
    });
}

fn check_tube(proxy: Proxy) {
    std::thread::spawn(move || tube::check(|e| proxy.send_event(Msg::Tube(e)).is_ok()));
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
        scan_games(self.dir.clone(), self.proxy.clone(), s.download_artwork, s.steamgriddb_key.clone());
    }

    fn find_profile(&self) {
        find_profile(self.dir.clone(), self.proxy.clone(), self.state.settings.download_artwork);
    }

    /// Do something slow on a thread of its own.
    fn away(&self, f: impl FnOnce(PathBuf, Proxy) + Send + 'static) {
        let (dir, proxy) = (self.dir.clone(), self.proxy.clone());
        std::thread::spawn(move || f(dir, proxy));
    }

    /// Say so if something did not work.
    fn check(&mut self, what: &str, r: Result<(), impl std::fmt::Display>) -> bool {
        if let Err(e) = &r {
            let now = self.now();
            self.state.say(format!("{what}: {e}"), now);
        }
        r.is_ok()
    }

    /// Bring the dashboard to the front from wherever it is.
    fn show(&mut self) {
        let now = self.now();
        let Some(g) = &self.gfx else { return };
        let w = &g.main.window;
        if std::mem::take(&mut self.away) {
            self.hidden = false;
            if self.state.settings.fullscreen {
                w.set_fullscreen(Some(Fullscreen::Borderless(None)));
            }
            w.set_visible(true);
            self.state.entrance.start = now;
            // Steam may have started, or someone else signed in, since this program did.
            find_profile(self.dir.clone(), self.proxy.clone(), self.state.settings.download_artwork);
        }
        w.set_minimized(false);
        platform::take_front(w);
        w.request_redraw();
    }

    /// Off the screen and the taskbar, but ready for the Guide button.
    fn hide(&mut self) {
        (self.away, self.hidden) = (true, true);
        if let Some(g) = &self.gfx {
            g.main.window.set_visible(false);
        }
        self.set_focus(false, self.overlay_focus);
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
                Effect::Play(s) => drop(self.sounds.send(audio::Order::Play(s))),
                Effect::Listen => drop(self.sounds.send(audio::Order::Listen)),
                Effect::Sounds => {
                    let s = &self.state.settings;
                    let _ = self.sounds.send(audio::Order::Use(s.sound_set, s.sound_volume as f32 / 100.0, self.dir.join("sounds")));
                }
                Effect::SoundFolder => {
                    let dir = self.dir.join("sounds");
                    let r = audio::explain(&dir).and_then(|()| platform::open(&dir.to_string_lossy(), ""));
                    self.check("Could not open the folder", r);
                }
                Effect::Clock => self.state.clock = platform::clock(self.state.settings.clock_24),
                Effect::SteamPicture => {
                    let r = put_aside(&self.dir, "gamer");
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
                Effect::Open { target, args, game } => {
                    if game && let Some(g) = self.state.find(&target).map(|r| self.state.item(r)) {
                        self.launches.push(recall::Launch { title: g.title.clone(), at: library::unix_now() });
                    }
                    let r = platform::open(&target, &args);
                    if self.check("Could not open that", r) && game && self.state.settings.minimise_on_launch && !self.away {
                        if let Some(g) = &self.gfx {
                            g.main.window.set_minimized(true);
                        }
                    }
                }
                Effect::SaveSettings => {
                    let r = library::save(&self.dir.join("settings.json"), &self.state.settings);
                    self.check("Settings were not saved", r);
                }
                Effect::SaveBook => {
                    let r = library::save(&self.dir.join("library.json"), &self.state.book);
                    self.check("That was not saved", r);
                }
                Effect::Fullscreen(on) => {
                    if let Some(g) = &self.gfx {
                        g.main.window.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
                    }
                }
                Effect::Rescan => {
                    self.load_pictures();
                    art::retry_all(&self.dir.join("art"));
                    self.scan();
                    self.find_profile();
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
                    // SteamGridDB may have what Steam did not.
                    if whose == Keys::SteamGridDb && !self.state.settings.steamgriddb_key.is_empty() && self.state.settings.download_artwork {
                        art::retry_all(&self.dir.join("art"));
                        self.scan();
                    }
                    // Saving the key and asking the first question.
                    return self.effects(el);
                }
                Effect::Friends => {
                    let key = self.state.settings.steam_key.clone();
                    self.away(move |dir, proxy| {
                        let send = |r| proxy.send_event(Msg::Friends(r)).is_ok();
                        art::friends_online(art::Sites::default(), &key, platform::steam_user(), &dir.join("art/avatars"), send);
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
                        let program = matches!(what, File::Program(_));
                        let Some(p) = platform::choose_file(owner, !program) else { return };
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
                    let r = library::add_own(&self.own(app), &game);
                    if self.check("That was not saved", r) && !app {
                        self.scan();
                    }
                }
                Effect::RenameOwn { app, target, old, title } => {
                    let r = library::rename_own(&self.own(app), &target, &title);
                    if self.check("That was not saved", r) {
                        art::rename(&self.dir.join("art"), &target, &old, &title);
                        // The new name may be one that artwork can be found by.
                        if app { scan_apps(self.dir.clone(), self.proxy.clone()) } else { self.scan() }
                    }
                }
                Effect::RemoveOwn { app, target } => {
                    let r = library::remove_own(&self.own(app), &target);
                    self.check("That was not saved", r);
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
                Effect::DataFolder => {
                    let _ = fs::write(self.dir.join("layout.example.json"), include_str!("../assets/layout.json"));
                    if let Err(e) = platform::open(&self.dir.to_string_lossy(), "") {
                        self.state.say(format!("Could not open the folder: {e}"), now);
                    }
                }
                Effect::GuideShown { over_game } => {
                    self.front = platform::front().filter(|_| over_game);
                    let found = recall::last_game(&recall::open(), &self.state.games, &self.launches);
                    self.game = found.as_ref().map(|f| f.0);
                    self.state.game_in_front = self.game.is_some() && self.game == self.front.map(|f| f.window);
                    self.state.running = found.map(|f| f.1);
                    self.state.clock = platform::clock(self.state.settings.clock_24);
                    let _ = self.media.send(media::Ask::Watch(true));
                    if over_game {
                        // Even if Windows keeps the game in front, the controller belongs to the Guide now.
                        self.live.store(true, Ordering::Relaxed);
                        if let Err(e) = self.open_overlay(el) {
                            eprintln!("guide window: {e}");
                            self.state.guide = None;
                        }
                    }
                }
                Effect::GuideGone { back_to_game } => {
                    let _ = self.media.send(media::Ask::Watch(false));
                    let front = self.front.take();
                    if back_to_game && let Some(f) = front {
                        platform::resume(f.window);
                    }
                    if let Some(g) = &mut self.gfx {
                        g.overlay = None;
                    }
                    self.set_focus(self.main_focus, false);
                }
                Effect::ShowLauncher => self.show(),
                Effect::Resume => {
                    if let Some(w) = self.game {
                        platform::resume(w);
                    }
                }
                Effect::Media(k) => drop(self.media.send(media::Ask::Press(k))),
                Effect::Exit => el.exit(),
            }
        }
    }

    fn own(&self, app: bool) -> PathBuf {
        self.dir.join(if app { "apps.json" } else { "games.json" })
    }

    fn check_save(&mut self) {
        let r = library::save(&self.dir.join("settings.json"), &self.state.settings);
        self.check("Settings were not saved", r);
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
            File::Background => "background",
            File::GamerPicture => "gamer",
        };
        let r = keep_picture(&path, &self.dir, name);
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

    /// Read the user's own pictures again. The one of their Steam account stands in for a gamer picture.
    fn load_pictures(&mut self) {
        self.pictures = find_pictures(&self.dir);
        let steam = self.state.profile.as_ref().and_then(|p| p.picture.as_ref());
        if let Some(p) = steam.filter(|_| !self.pictures.contains_key("gamer")) {
            self.pictures.insert("gamer".into(), p.to_string_lossy().into_owned());
        }
        if let Some(g) = &mut self.gfx {
            g.renderer.forget_pictures();
        }
    }

    /// A borderless, see-through window above everything on the game's screen.
    fn open_overlay(&mut self, el: &ActiveEventLoop) -> Result<(), String> {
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
            .with_title("RX360 Guide")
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
        self.pointer = None;
        self.restart_guide();
        self.paint(window.id());
        window.set_visible(true);
        platform::take_front(&window);
        self.restart_guide();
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
            (scene::build_overlay(&self.state, &|id| self.pictures.get(id).cloned(), now), wgpu::Color::TRANSPARENT)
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
            .with_title("RX360")
            .with_visible(false) // until there is something to show
            .with_inner_size(LogicalSize::new(1280.0, 720.0))
            .with_min_inner_size(LogicalSize::new(480.0, 270.0))
            .with_window_icon(platform::icon());
        // Going full screen also takes the front, so it has to wait when starting in the background.
        let full = (self.state.settings.fullscreen && !self.away).then_some(Fullscreen::Borderless(None));
        // On Windows, a window made in full screen presses the Alt key to get to the front.
        let attrs = if cfg!(windows) { attrs } else { attrs.with_fullscreen(full.clone()) };
        let window = Arc::new(el.create_window(attrs)?);
        if cfg!(windows) && full.is_some() {
            window.set_fullscreen(full);
        }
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
        main.window.set_visible(!self.away);
        if !self.away {
            platform::take_front(&main.window);
        }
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
                self.state.window = Fit::new(g.main.config.width, g.main.config.height).window();
                self.gfx = Some(g);
            }
            Err(e) => {
                report(&self.dir, &format!("RX360 could not start the graphics.\n\n{e}"));
                return el.exit();
            }
        }
        self.prepare();
        self.warm = true; // again once the games are known
        // Start-up work is over: play the entrance from its first frame.
        self.state.entrance.start = self.now();
        if self.booting {
            self.show();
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
            Msg::Hotkey => self.act(Action::Guide, el),
            Msg::Pad(input::Event::Action(a)) => {
                self.show_pointer(false);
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
            Msg::Apps(a) => {
                self.state.set_apps(a);
                // Now that the dashboard's own apps are among them.
                art::use_saved(&self.dir.join("art"), &mut self.state.apps);
                self.warm = true;
                self.redraw();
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
            Msg::Friends(f) => {
                let now = self.now();
                self.state.friends_reply(f, now);
                self.after(el);
            }
            Msg::Profile(p) => {
                // A name or picture that came from Steam's website stays until there is a newer one.
                let old = self.state.profile.take().unwrap_or_default();
                let new = state::Profile { name: if p.name.is_empty() { old.name.clone() } else { p.name }, picture: p.picture.or(old.picture.clone()) };
                let same = new == old;
                self.state.profile = Some(new);
                if !same {
                    self.load_pictures();
                }
                self.redraw();
            }
            Msg::Gamer(r) => {
                let now = self.now();
                self.state.gamer_reply(r, now);
                self.after(el);
            }
            Msg::Tube(e) => {
                let now = self.now();
                self.state.tube_event(e, now);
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
                self.state.set_player(song, volume, now);
                self.redraw();
            }
            Msg::Chosen(what, path, game) => {
                self.chosen(what, path, game);
                self.after(el);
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
            // Settings > Exit still turns it off.
            WindowEvent::CloseRequested if self.state.settings.startup => self.hide(),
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
            WindowEvent::Occluded(o) if !overlay && !self.away => {
                self.hidden = o;
                if !o {
                    g.main.window.request_redraw();
                }
            }
            WindowEvent::Resized(s) => {
                // Windows reports a minimised window as 0x0.
                let empty = s.width == 0 || s.height == 0;
                if !overlay {
                    self.hidden = empty || self.away;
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
        let now = self.now();
        let overlay = self.gfx.as_ref().is_some_and(|g| g.overlay.is_some());
        let seen = overlay || !self.hidden;
        if self.booting {
            // The desktop appears a moment after signing in, on top of everything.
            if now > BOOT {
                self.booting = false;
            } else if !self.main_focus && !overlay && platform::desktop_in_front() {
                self.show();
            }
        }
        if seen && now >= self.clock_due {
            self.clock_due = now + (60 - library::unix_now() % 60) as f64 + 0.05;
            let clock = platform::clock(self.state.settings.clock_24);
            if clock != self.state.clock {
                self.state.clock = clock;
                self.redraw();
            }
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
        if self.warm && self.state.wake(now) != Wake::Now && !self.hidden {
            self.prepare();
        }
        if seen {
            next = next.min(self.clock_due);
        }
        if self.booting {
            next = next.min(now + 0.4);
        }
        el.set_control_flow(if next == f64::MAX { ControlFlow::Wait } else { ControlFlow::WaitUntil(self.t0 + Duration::from_secs_f64(next)) });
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
    platform::load_system_libraries();
    let has = |a: &str| args.iter().any(|b| b == a);
    let background = has("--background");
    // The window code is not there yet, so keep calls from later copies until it is.
    let (call, calls) = mpsc::channel();
    if !platform::only_copy(!background, move || call.send(()).is_ok()) {
        return;
    }
    let dir = platform::data_dir();
    let _ = fs::create_dir_all(dir.join("tiles"));
    let log = dir.clone();
    std::panic::set_hook(Box::new(move |p| report(&log, &format!("RX360 stopped working.\n\n{p}"))));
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
    live.store(!background, Ordering::Relaxed);
    let pad = proxy.clone();
    input::start(shared, move |e| pad.send_event(Msg::Pad(e)).is_ok());
    let press = proxy.clone();
    platform::watch_hotkey(move || press.send_event(Msg::Hotkey).is_ok());
    let show = proxy.clone();
    std::thread::spawn(move || while calls.recv().is_ok() && show.send_event(Msg::Show).is_ok() {});
    scan_games(dir.clone(), proxy.clone(), settings.download_artwork, settings.steamgriddb_key.clone());
    scan_apps(dir.clone(), proxy.clone());
    check_tube(proxy.clone());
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
    let mut state = State::new(layout, settings, 0.0);
    match fs::read(dir.join("library.json")).map(|b| serde_json::from_slice(&b)) {
        Ok(Ok(book)) => state.book = book,
        Ok(Err(e)) => {
            // Do not write over pins that a person could still rescue.
            let _ = fs::rename(dir.join("library.json"), dir.join("library-damaged.json"));
            problem = Some(format!("library.json could not be read: {e}"));
        }
        Err(_) => {}
    }
    // What is on this PC is there from the first frame.
    state.profile = local_profile().map(|p| p.1);
    find_profile(dir.clone(), proxy.clone(), state.settings.download_artwork);
    state.first_friends(0.0);
    // This is not the copy that Windows was told to start, or it was told so in the old way.
    let s = &state.settings;
    let moved = std::env::current_exe().is_ok_and(|e| *e.to_string_lossy() != *s.startup_exe);
    if !background && ((s.startup || s.boot) && moved || s.boot && !s.startup_listed) {
        state.ask_startup(0.0);
    }
    if let Some(p) = problem {
        state.say(p, 0.0);
    }
    if has("--windowed") {
        state.settings.fullscreen = false;
    }
    recall::start();
    let sounds = audio::start(state.settings.sound_set, state.settings.sound_volume as f32 / 100.0, dir.join("sounds"));
    let mut app = App {
        pictures: HashMap::new(),
        dir,
        t0: Instant::now(),
        state,
        proxy,
        sounds,
        live,
        pacer: Default::default(),
        meter: Default::default(),
        meter_shown: 0.0,
        hz: 60.0,
        warm: false,
        main_focus: !background,
        overlay_focus: false,
        front: None,
        hidden: background,
        away: background,
        booting: has("--boot"),
        game: None,
        launches: vec![],
        media,
        startup,
        clock_due: 0.0,
        pointer: None,
        pointer_in: None,
        shift: false,
        ctrl: false,
        gfx: None,
    };
    app.load_pictures();
    el.run_app(&mut app).expect("event loop");
}
