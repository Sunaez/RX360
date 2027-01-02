//! The slow parts, each on a thread of its own: putting Sony's file in place, looking for games, and playing. How it
//! went comes back to the dashboard as an `Event`.
use super::{
    codes, config,
    config::Pads,
    disc,
    library::{self, More},
    lists::{self, Sites},
    rpcs3::{self, Here, Kept},
    sony,
    trophies,
};
use crate::{
    achievements::Grade,
    emu::{
        cover::{self, Alone, Veil},
        own,
    },
    library::Game,
    note,
    ps2::config::Screen,
};
use std::{
    collections::{BTreeSet, HashMap},
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

/// What there is on this PC.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub rpcs3: Option<Here>,
    /// The version of Sony's file that is in place.
    pub sony: Option<String>,
    pub can_go_back: bool,
}

impl Seen {
    /// Quick: it only looks whether a few files are there.
    pub fn of(dir: &Path, kept: &Kept) -> Self {
        Self { rpcs3: rpcs3::find(dir, kept), sony: sony::installed(&rpcs3::data(dir)), can_go_back: kept.can_go_back(dir) }
    }
}

/// A game to start.
#[derive(Clone, Debug, PartialEq)]
pub struct Start {
    pub title: String,
    pub target: String,
    /// The folder or the file it is in.
    pub place: PathBuf,
    /// Whose saved games it has, and the name that is shown in it.
    pub who: String,
    pub name: String,
    pub more: More,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Write down the choices for this PC.
    Save,
    /// See again what there is.
    Look,
    /// Look for Sony's file where it could be.
    Find,
    /// Wait for it to be downloaded.
    Wait,
    /// Get hold of the one the user has downloaded.
    Own(own::Ask),
    /// Get the lists that RPCS3's people have about the games again.
    Lists,
    /// Put Sony's file in place.
    Sony(PathBuf),
    /// Put in an update of this game.
    Package { file: PathBuf, serial: String },
    /// Bring along the saved games that are in this folder.
    Saves { from: PathBuf, who: String },
    /// Add these codes to a game.
    Codes { file: PathBuf, serial: String },
    Start(Box<Start>),
    /// Close the game.
    Close(String),
    /// End it, whatever it is doing.
    Stop(String),
}

static CLOSE: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
static STOP: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
/// Somebody waits for a download already.
static WAITING: AtomicBool = AtomicBool::new(false);

/// Take note of what has to be known in the order it was asked for. Call this before the work goes to a thread of its
/// own.
pub fn heed(ask: &Ask) {
    match ask {
        // An order for the last time it was played says nothing about this time.
        Ask::Start(s) => _ = (ordered(&CLOSE, &s.target), ordered(&STOP, &s.target)),
        Ask::Close(t) | Ask::Stop(t) => {
            let stop = matches!(ask, Ask::Stop(_));
            note!(Info, "ps3.play", "the game is to be closed"; game = t, whatever_it_does = stop);
            (if stop { &STOP } else { &CLOSE }).lock().unwrap().insert(t.clone());
        }
        _ => {}
    }
}

/// Whether there is such an order. It is carried out only once.
fn ordered(all: &Mutex<BTreeSet<String>>, target: &str) -> bool {
    all.lock().unwrap().remove(target)
}

#[derive(Debug, PartialEq)]
pub enum Event {
    Seen(Box<Seen>),
    Own(own::Event),
    /// The lists are as new as they can be.
    /// The lists of RPCS3's people were asked for. Whether all of them came.
    Lists(bool),
    /// Everything was looked through for Sony's file.
    Looked(Option<PathBuf>),
    /// It came while that was waited for.
    Came(PathBuf),
    /// Sony's file is in place, or is none.
    Sony(Result<Option<String>, String>),
    /// An update is in place, which is this version now, or it was for something else.
    Package(Result<Option<String>, String>),
    /// So many saved games came along.
    Saves(Result<usize, String>),
    /// How many codes there were in the file.
    Codes(Result<Option<usize>, String>),
    /// All games were looked for: how many there are.
    Found(usize),
    More(HashMap<String, More>),
    /// It is being made ready for this PC, and so many parts of it are.
    Preparing { target: String, parts: usize },
    /// That is done, and this is its window.
    Ready { target: String, window: isize },
    /// Someone unlocked these in the running game, and is that far along now.
    Trophies { target: String, who: String, new: Vec<(String, Option<Grade>)>, progress: (u32, u32) },
    /// The game could not even be started.
    NotStarted { target: String, why: String },
    Ended { target: String, code: Option<i32>, seconds: u64, why: Option<Why> },
}

/// What may help with a game that ended by itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Help {
    Nothing,
    /// Other settings.
    Safer,
    /// A part of Windows is missing.
    Runtime,
    Sony,
    /// The key of the game.
    Key,
}

/// Why a game ended by itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Why {
    pub title: &'static str,
    pub text: &'static str,
    pub help: Help,
}

/// Put what RPCS3 says when it gives up into plain words.
pub fn explain(said: &str) -> Why {
    let s = said.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|w| s.contains(w));
    let why = |title, text, help| Why { title, text, help };
    if has(&["firmware is missing", "firmware missing", "missing firmware"]) {
        return why("The file from Sony is missing", "PS3 games need the console's own software, and it is not there or not complete. Get it again from Sony's page.", Help::Sony);
    }
    if s.contains("firmware") && has(&["too old", "newer", "update"]) {
        return why("The file from Sony is too old", "This game wants newer software of the console. Get the newest from Sony's page.", Help::Sony);
    }
    if has(&["decryption key", "failed to decrypt"]) {
        return why("This game is still locked", "RPCS3 cannot read this copy, because the key of your disc is not beside it, or is not the right one.", Help::Key);
    }
    if has(&["another instance", "already running"]) {
        return why("RPCS3 is still open", "It is running already, perhaps without a window. Close it, or wait a moment, then try again.", Help::Nothing);
    }
    if has(&["visual c++", "vcruntime", "msvcp"]) {
        return why("Windows lacks a part", "RPCS3 needs a newer Microsoft Visual C++ Redistributable. It is free, and from Microsoft.", Help::Runtime);
    }
    if has(&["avx", "sse2", "sse4", "ssse3", "your cpu", "processor", "not meet the minimum"]) {
        return why("This PC cannot play PS3 games", "Its processor is too old for RPCS3. Your other games are not affected.", Help::Nothing);
    }
    if has(&["not enough memory", "out of memory", "bad_alloc", "bad allocation", "virtualalloc", "commit", "memory allocation"]) {
        return why("There is not enough memory", "Close other programs, and try again.", Help::Nothing);
    }
    if has(&["disk space", "no space", "could not create important files", "couldn't create"]) {
        return why("There is not enough room", "RPCS3 could not write its files. Is the drive full, or is its folder protected?", Help::Nothing);
    }
    if has(&["vulkan", "opengl", "graphics", "gpu", "device lost", "vk::", "vk_", "renderer", "swapchain"]) {
        return why("The picture could not be started", "The graphics card did not do what was asked of it. Other settings often help, and so does a newer driver.", Help::Safer);
    }
    if has(&["invalid file or folder", "unsupported disc", "no such file", "nothing to boot", "path is invalid"]) {
        return why("The game could not be started", "Its files cannot be read. Is its drive connected, and is the copy complete?", Help::Nothing);
    }
    if has(&["booting"]) {
        return why("The game could not be started", "RPCS3 does not know what to do with it. Is the copy complete?", Help::Nothing);
    }
    why("The game stopped", "It came to a place where RPCS3 does not know what to do. Safer settings may help. What you saved is still there.", Help::Safer)
}

/// What a game has to know of this PC.
#[derive(Clone, Debug, Default)]
pub struct Pc {
    pub screen: Screen,
    pub pads: Pads,
    pub language: String,
}

/// Where RPCS3 writes down what it does.
pub fn log_file(dir: &Path) -> PathBuf {
    rpcs3::data(dir).join("log/RPCS3.log")
}
/// Nothing in the log is from before. Its folder has to be there, as RPCS3 writes none the first time otherwise.
fn fresh_log(dir: &Path) {
    let log = log_file(dir);
    let _ = fs::create_dir_all(log.parent().unwrap_or(dir));
    let _ = fs::remove_file(log);
}
/// What it says when it gives up.
fn mistakes(dir: &Path) -> PathBuf {
    rpcs3::root(dir).join("rpcs3.err")
}

/// Do what was asked. `send` returns false to stop.
pub fn run(sites: &Sites, dir: &Path, kept: &Kept, ask: Ask, pc: Pc, send: impl Fn(Event) -> bool) {
    match ask {
        // The window code writes that down itself, and the other two are noted already.
        Ask::Save | Ask::Close(_) | Ask::Stop(_) => {}
        Ask::Look => {
            if kept.build.is_some() {
                rpcs3::tidy(dir, kept);
            }
            look(dir, kept, &send);
        }
        Ask::Find => {
            let found = sony::find(&rpcs3::places(&kept.folders));
            note!(Info, "ps3.sony", "looked for the file from Sony"; found = found.as_ref().map_or("none".into(), |f| format!("{} {}", f.1, f.0.display())));
            send(Event::Looked(found.map(|f| f.0)));
        }
        Ask::Wait => wait(&send),
        Ask::Own(own::Ask::Install) => {
            let back_up = || rpcs3::back_up(dir, "before another version").map(drop);
            let e = own::install(&rpcs3::RPCS3, &rpcs3::builds(dir), kept.build.as_deref(), rpcs3::latest(sites), back_up, |_| Ok(()), |n| _ = send(Event::Own(own::Event::Loading(n))));
            if matches!(e, own::Event::Ready(_)) {
                // What is known about each game has to be there before the first one starts.
                let all = lists::refresh(sites, &rpcs3::lists(dir), &rpcs3::patches(dir));
                send(Event::Own(e));
                if !all {
                    send(Event::Lists(false));
                }
                return;
            }
            send(Event::Own(e));
        }
        Ask::Own(a) => {
            let in_use = |exe: &Path| rpcs3::find(dir, kept).is_some_and(|h| h.exe == exe);
            let mut all = true;
            let take = |exe: &Path| {
                // What is known about each game has to be there before the first one starts.
                let build = rpcs3::take(dir, exe)?;
                all = lists::refresh(sites, &rpcs3::lists(dir), &rpcs3::patches(dir));
                Ok(build)
            };
            send(Event::Own(own::work(&rpcs3::RPCS3, a, in_use, rpcs3::has_own, take)));
            if !all {
                send(Event::Lists(false));
            }
        }
        Ask::Lists => {
            send(Event::Lists(lists::refresh(sites, &rpcs3::lists(dir), &rpcs3::patches(dir))));
        }
        Ask::Sony(file) => _ = send(Event::Sony(put_sony(dir, kept, &file))),
        Ask::Package { file, serial } => _ = send(Event::Package(put_package(dir, kept, &file, &serial))),
        Ask::Saves { from, who } => _ = send(Event::Saves(rpcs3::bring(dir, &who, &from))),
        Ask::Codes { file, serial } => _ = send(Event::Codes(codes::add(&file, &rpcs3::patches(dir), &serial))),
        Ask::Start(s) => {
            let target = s.target.clone();
            send(play(dir, kept, *s, pc, &send).unwrap_or_else(|why| {
                note!(Error, "ps3.play", "the game was not started"; game = target, why = why);
                Event::NotStarted { target, why }
            }));
        }
    }
}

/// See what there is.
pub fn look(dir: &Path, kept: &Kept, send: &impl Fn(Event) -> bool) {
    let seen = Seen::of(dir, kept);
    match &seen.rpcs3 {
        Some(x) => note!(Info, "ps3", "there is an RPCS3"; program = x.exe.display(), ours = x.ours, version = kept.build.as_deref().filter(|_| x.ours).unwrap_or("unknown"), sony = seen.sony.as_deref().unwrap_or("none"), can_go_back = seen.can_go_back),
        None => note!(Info, "ps3", "there is no RPCS3 yet"; own = kept.own.is_some(), version = kept.build.as_deref().unwrap_or("none")),
    }
    send(Event::Seen(Box::new(seen)));
}

/// Wait for Sony's file to come into the Downloads folder, for as long as that can take on a slow line.
fn wait(send: &impl Fn(Event) -> bool) {
    if WAITING.swap(true, Ordering::Relaxed) {
        return;
    }
    let since = Instant::now();
    let place: Vec<PathBuf> = sony::downloads().into_iter().collect();
    while since.elapsed() < Duration::from_secs(2 * 3600) {
        // All of it has to be there, which its front says.
        if let Some((p, v)) = sony::find(&place) {
            note!(Info, "ps3.sony", "the file from Sony has come"; version = v, seconds = since.elapsed().as_secs());
            send(Event::Came(p));
            break;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    WAITING.store(false, Ordering::Relaxed);
}


/// Have the RPCS3 that RX360 looks after do something without a window.
fn quietly(dir: &Path, kept: &Kept, what: &str, file: &Path) -> Result<(), String> {
    let x = rpcs3::find(dir, kept).filter(|x| x.ours).ok_or_else(|| crate::t!("RPCS3 is not there any more."))?;
    fs::create_dir_all(rpcs3::data(dir)).map_err(|e| e.to_string())?;
    let said = fs::File::create(mistakes(dir)).map_err(|e| e.to_string())?;
    fresh_log(dir);
    let args = ["--headless".to_string(), what.into(), file.to_string_lossy().into_owned()];
    let child = cover::quiet_start(|| crate::platform::run_with(&x.exe, &args, false, &rpcs3::place(dir), Some(said))).map_err(|e| e.to_string())?;
    let _alone = Alone::with(&child);
    // It should not show anything, but if it does, nobody is asked.
    let veil = Veil::over(child.id());
    sony::wait(child)?;
    while let Ok(w) = veil.asked.try_recv() {
        note!(Warn, "rpcs3.install", "RPCS3 showed something"; title = w.title);
    }
    Ok(())
}

/// The last reason in RPCS3's log why something was not installed.
fn why_not(dir: &Path) -> String {
    errors_in(&tail(&log_file(dir))).iter().for_each(|l| note!(Warn, "rpcs3.log", l));
    let said = fs::read_to_string(mistakes(dir)).unwrap_or_default();
    if !said.trim().is_empty() {
        note!(Warn, "rpcs3.install", "what RPCS3 said"; text = said.trim());
    }
    crate::t!("RPCS3 could not put it in place. Is the file complete, and is there enough room?")
}

fn put_sony(dir: &Path, kept: &Kept, file: &Path) -> Result<Option<String>, String> {
    let Some(v) = sony::version(file).map_err(|e| e.to_string())? else { return Ok(None) };
    note!(Info, "ps3.sony", "putting the file from Sony in place"; version = v);
    quietly(dir, kept, "--installfw", file)?;
    sony::installed(&rpcs3::data(dir)).map(Some).ok_or_else(|| why_not(dir))
}

fn put_package(dir: &Path, kept: &Kept, file: &Path, serial: &str) -> Result<Option<String>, String> {
    if sony::package(file).map_err(|e| e.to_string())?.as_deref() != Some(serial) {
        return Ok(None);
    }
    quietly(dir, kept, "--installpkg", file)?;
    disc::version_in(&rpcs3::updates(dir, serial)).map(Some).ok_or_else(|| why_not(dir))
}

/// The options RPCS3 is started with, the game last. What RX360 wants of its own RPCS3 is written down first.
fn arguments(dir: &Path, kept: &Kept, x: &Here, s: &Start, pc: Pc) -> Result<Vec<String>, String> {
    let mut args = vec!["--no-gui".to_string(), "--fullscreen".into()];
    if x.ours {
        let (none, own) = (config::Own::default(), kept.games.get(&s.target));
        let mut plan = config::plan(&kept.every, own.unwrap_or(&none), &s.more.codes, &s.more.config, pc.screen, pc.pads);
        (plan.who, plan.name, plan.language) = (rpcs3::number(&s.who), s.name.clone(), pc.language);
        let names: BTreeSet<&str> = plan.codes.iter().map(|c| &*c.name).collect();
        note!(Info, "ps3.play", "chose the settings"; game = s.target, title = s.title, version = s.more.disc.version, codes = format_args!("{names:?}"), capped = plan.capped, detail = plan.detail, graphics = format_args!("{:?}", plan.graphics), from_the_list = plan.list.lines().count(), safer = plan.safer, xinput = plan.pads.xinput.len(), other_pads = plan.pads.sony.len(), sound = !plan.mute);
        rpcs3::write(dir, &plan)?;
        args.extend(["--user-id".into(), format!("{:08}", plan.who)]);
    }
    args.push(s.place.to_string_lossy().into_owned());
    Ok(args)
}

/// A game may take this long to end itself once it was asked to.
const ORDERLY: Duration = Duration::from_secs(20);
/// And if the user does not want to wait.
const HURRY: Duration = Duration::from_secs(6);
/// It is stuck if it is still there so long after its window went.
const STUCK: Duration = Duration::from_secs(15);
/// If RPCS3 does nothing that it writes down for this long, the game is shown, whatever it is doing.
const QUIET: Duration = Duration::from_secs(40);
/// Between these times after it has begun, a game is shown as soon as it draws.
const FIRST: (Duration, Duration) = (Duration::from_millis(600), Duration::from_secs(6));
/// How often to look for new trophies.
const LOOK: Duration = Duration::from_secs(3);

/// RPCS3's log, as it grows.
#[derive(Default)]
struct Log {
    at: u64,
    rest: String,
}

impl Log {
    /// The lines that were added since the last time.
    fn more(&mut self, file: &Path) -> Vec<String> {
        let mut read = || {
            let mut f = fs::File::open(file)?;
            f.seek(SeekFrom::Start(self.at))?;
            let mut b = vec![];
            self.at += f.take(8 << 20).read_to_end(&mut b)? as u64;
            std::io::Result::Ok(String::from_utf8_lossy(&b).into_owned())
        };
        let Ok(new) = read() else { return vec![] };
        self.rest.push_str(&new);
        let Some(end) = self.rest.rfind('\n') else { return vec![] };
        let all = self.rest.drain(..=end).collect::<String>();
        all.lines().map(String::from).collect()
    }
}

/// How far RPCS3 is with getting a game ready for this PC.
#[derive(Debug, Default, PartialEq)]
struct Progress {
    parts: usize,
    /// The game itself has begun.
    begun: Option<Instant>,
    /// RPCS3 is busy.
    busy: bool,
}

impl Progress {
    fn read(&mut self, lines: &[String]) {
        self.busy = false;
        for l in lines {
            if l.contains("cellGcmSys: _cellGcmInitBody(") || l.contains("cellSysutil: cellVideoOutConfigure(") {
                self.begun.get_or_insert_with(Instant::now);
            }
            self.parts += l.contains("LLVM: Compiled module") as usize;
            self.busy |= l.contains("LLVM: ") || l.contains("SPU: ") || l.contains("PPU: ");
        }
    }
}

/// What is happening while a game runs.
struct Watch<'a> {
    target: &'a str,
    ours: bool,
    dir: &'a Path,
    log: Log,
    progress: Progress,
    /// Its window is hidden until it has begun.
    holding: bool,
    heard: Instant,
    /// It is to be closed since then.
    closing: Option<Instant>,
    asked: bool,
    /// The user does not want to wait for anything.
    force: bool,
    /// Since when there is no window, though there was one.
    gone: Option<Instant>,
    had: bool,
    why: Option<(Instant, Why)>,
}

impl Watch<'_> {
    /// Look at it once. True if the program has to be ended.
    fn step(&mut self, veil: &Veil, send: &impl Fn(Event) -> bool) -> bool {
        let now = Instant::now();
        let window = veil.game();
        self.had |= window.is_some();
        self.gone = if window.is_some() || !self.had { None } else { self.gone.or(Some(now)) };
        self.force |= ordered(&STOP, self.target);
        if ordered(&CLOSE, self.target) || self.force {
            self.closing.get_or_insert(now);
        }
        if self.holding {
            self.hold(veil, window, now, send);
        }
        while let Ok(w) = veil.asked.try_recv() {
            note!(Info, "ps3.play", "hid a message of RPCS3"; game = self.target, title = w.title);
            // In an RPCS3 of the user's own it may be a question that only they can answer.
            if !self.ours {
                veil.reveal(w.id);
                continue;
            }
            // Closed, they mean to wait, or that it was read.
            cover::dismiss(w.id);
            if w.title.to_lowercase().contains("error") {
                self.why.get_or_insert((now, explain("")));
            }
        }
        if self.ours && self.why.is_none() {
            let said = fs::read_to_string(mistakes(self.dir)).unwrap_or_default();
            if let Some(i) = said.find("RPCS3: ") {
                note!(Warn, "ps3.play", "RPCS3 gave up"; game = self.target, text = said[i..].trim());
                self.why = Some((now, explain(&said[i + 7..])));
            }
        }
        if let (Some(_), Some(w), false) = (self.closing, window, self.asked) {
            self.asked = true;
            cover::dismiss(w);
        }
        let long = |t: Option<Instant>, d| t.is_some_and(|t| t.elapsed() > d);
        // It writes down why it stops, and then waits for somebody to have read it.
        long(self.why.as_ref().map(|w| w.0), Duration::from_millis(1500))
            || long(self.gone, STUCK)
            || long(self.closing, if self.force { HURRY } else { ORDERLY })
            // There is nothing to lose yet.
            || self.closing.is_some() && self.holding
    }

    fn hold(&mut self, veil: &Veil, window: Option<isize>, now: Instant, send: &impl Fn(Event) -> bool) {
        let lines = self.log.more(&log_file(self.dir));
        let before = self.progress.parts;
        self.progress.read(&lines);
        if self.progress.busy {
            self.heard = now;
        }
        if self.progress.parts != before {
            send(Event::Preparing { target: self.target.into(), parts: self.progress.parts });
        }
        let Some(window) = window else { return };
        // Until it has drawn something, RPCS3's own last picture is still there. Its title says how fast it draws.
        let drawn = |b: Instant| b.elapsed() > FIRST.1 || b.elapsed() > FIRST.0 && !cover::title(window).starts_with("FPS: 0.00");
        if self.progress.begun.is_some_and(drawn) || self.heard.elapsed() > QUIET {
            note!(Info, "ps3.play", "the game is shown"; game = self.target, begun = self.progress.begun.is_some(), parts = self.progress.parts);
            self.holding = false;
            veil.release();
            send(Event::Ready { target: self.target.into(), window });
        }
    }
}

/// The end of a log.
fn tail(log: &Path) -> String {
    let read = || {
        let mut f = fs::File::open(log)?;
        let from = f.metadata()?.len().saturating_sub(256 << 10);
        f.seek(SeekFrom::Start(from))?;
        let mut b = vec![];
        f.read_to_end(&mut b)?;
        std::io::Result::Ok(String::from_utf8_lossy(&b).into_owned())
    };
    read().unwrap_or_default()
}

/// Play a game, and wait until it is over.
fn play(dir: &Path, kept: &Kept, s: Start, mut pc: Pc, send: &impl Fn(Event) -> bool) -> Result<Event, String> {
    let x = rpcs3::find(dir, kept).ok_or_else(|| crate::t!("RPCS3 is not there any more."))?;
    if !s.place.exists() {
        return Err(crate::t!("The file of the game is not there any more."));
    }
    pc.screen.mute = !cover::sound();
    let args = arguments(dir, kept, &x, &s, pc)?;
    fs::create_dir_all(rpcs3::root(dir)).map_err(|e| e.to_string())?;
    // What it wrote last time says nothing about this time.
    fresh_log(dir);
    let said = fs::File::create(mistakes(dir)).map_err(|e| e.to_string())?;
    // Someone may have signed out in the meantime.
    if ordered(&STOP, &s.target) || ordered(&CLOSE, &s.target) {
        note!(Info, "ps3.play", "ended before RPCS3 was started"; game = s.target);
        return Ok(Event::Ended { target: s.target, code: None, seconds: 0, why: None });
    }
    note!(Info, "ps3.play", "starting RPCS3"; game = s.target, program = x.exe.display(), arguments = crate::xbox::config::line(&args));
    let since = Instant::now();
    let with = if x.ours { rpcs3::place(dir) } else { vec![] };
    let mut child = cover::quiet_start(|| crate::platform::run_with(&x.exe, &args, false, &with, Some(said))).map_err(|e| e.to_string())?;
    let _alone = x.ours.then(|| Alone::with(&child));
    let veil = if x.ours { Veil::holding(child.id()) } else { Veil::over(child.id()) };
    let mut w = Watch {
        target: &s.target,
        ours: x.ours,
        dir,
        log: Log::default(),
        progress: Progress::default(),
        holding: x.ours,
        heard: since,
        closing: None,
        asked: false,
        force: false,
        gone: None,
        had: false,
        why: None,
    };
    // In an RPCS3 of the user's own it is not known who is playing, and it tells of trophies itself.
    let mut won = x.ours.then(|| trophies::Watch::new(&rpcs3::trophies(dir, kept, &s.who), &s.more.sets));
    let mut look = || {
        let Some((new, progress)) = won.as_mut().and_then(|w| w.look()) else { return };
        note!(Info, "ps3.trophies", "unlocked"; game = s.target, new = new.len(), unlocked = progress.0, all = progress.1);
        send(Event::Trophies { target: s.target.clone(), who: s.who.clone(), new: new.into_iter().map(|a| (a.name, a.grade)).collect(), progress });
    };
    let mut looked = Instant::now();
    let (code, ended) = loop {
        if looked.elapsed() > LOOK {
            looked = Instant::now();
            look();
        }
        if let Some(c) = child.try_wait().map_err(|e| e.to_string())? {
            break (c.code(), false);
        }
        if w.step(&veil, send) {
            note!(Warn, "ps3.play", "RPCS3 was ended"; game = s.target, had_window = w.had, had_reason = w.why.is_some(), asked_to = w.closing.is_some());
            child.kill().map_err(|e| e.to_string())?;
            break (child.wait().map_err(|e| e.to_string())?.code(), true);
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    // What was unlocked in the last seconds.
    look();
    let (had, asked, parts) = (w.had, w.closing.is_some(), w.progress.parts);
    // It may have gone right after it had said why.
    let said = fs::read_to_string(mistakes(dir)).unwrap_or_default();
    let why = w.why.take().map(|w| w.1).or_else(|| said.find("RPCS3: ").map(|i| explain(&said[i + 7..]))).filter(|_| !asked);
    let seconds = since.elapsed().as_secs();
    let code_said = code.map_or("none".into(), |c| format!("{:#010x}", c as u32));
    note!(Info, "ps3.play", "the game ended"; game = s.target, code = code_said, seconds = seconds, asked_to = asked, had_window = had, parts = parts, killed = ended, why = why.as_ref().map_or("", |w| w.title));
    if !asked && (code != Some(0) || seconds < 20) {
        note!(Warn, "ps3.play", "it ended early or with an error"; game = s.target);
        errors_in(&tail(&log_file(dir))).iter().for_each(|l| note!(Warn, "rpcs3.log", l));
    }
    Ok(Event::Ended { target: s.target, code, seconds, why })
}

/// The last errors RPCS3 wrote down, without repeats. Its lines begin with what kind they are.
fn errors_in(log: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let bad = |l: &&str| l.starts_with("·F ") || l.starts_with("·E ");
    let plain = |l: &str| l.splitn(3, ' ').nth(2).unwrap_or(l).trim().chars().take(400).collect::<String>();
    let mut v: Vec<String> = log.lines().rev().filter(bad).map(plain).filter(|l| seen.insert(l.clone())).take(12).collect();
    v.reverse();
    v
}

/// The games in these folders: at once what was there last time, then what is there now. `send` gets the games and what
/// more is known about them.
pub fn games(dir: &Path, folders: &[PathBuf], send: impl Fn(Vec<Game>, HashMap<String, More>) -> bool) -> usize {
    let cache = rpcs3::cache(dir);
    let before = library::before(&cache, folders);
    let (games, more) = library::games(dir, &before);
    let n = games.len();
    if !send(games, more) || (folders.is_empty() && before.is_empty()) {
        return n;
    }
    let found = library::look(&cache, folders, &before);
    if found == before {
        return n;
    }
    let (games, more) = library::games(dir, &found);
    let n = games.len();
    send(games, more);
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ps3::rpcs3::tests::unpacked,
        xbox::tests::{dir, server},
    };
    use std::cell::RefCell;

    fn done(s: &Sites, d: &Path, k: &Kept, ask: Ask) -> Vec<Event> {
        let all = RefCell::new(vec![]);
        run(s, d, k, ask, Pc::default(), |e| {
            all.borrow_mut().push(e);
            true
        });
        all.into_inner()
    }

    #[test]
    fn rpcs3_comes_with_its_lists() {
        let (d, mut k) = (dir("ps3-work"), Kept::default());
        let (base, _) = server(lists::tests::answer);
        let s = Sites { update: base.clone(), site: base.clone(), config: base };
        let all = done(&s, &d, &k, Ask::Own(own::Ask::Take { exe: unpacked(&dir("ps3-work-unpacked")), sure: false }));
        let [Event::Own(own::Event::Ready(build))] = &all[..] else { panic!("{all:?}") };
        assert!(rpcs3::patches(&d).join(lists::CODES).is_file() && rpcs3::lists(&d).join(lists::CONFIGS).is_file());
        k.switch(build);
        let all = done(&s, &d, &k, Ask::Look);
        assert!(matches!(&all[..], [Event::Seen(s)] if s.rpcs3.as_ref().unwrap().ours && s.sony.is_none()));
        // Without a network, what is there stays.
        let gone = Sites { update: "http://127.0.0.1:1".into(), site: "http://127.0.0.1:1".into(), config: "http://127.0.0.1:1".into() };
        assert_eq!(done(&gone, &d, &k, Ask::Lists), [Event::Lists(false)]);
        let all = done(&gone, &d, &k, Ask::Own(own::Ask::Take { exe: unpacked(&dir("ps3-work-offline")), sure: false }));
        assert!(matches!(&all[..], [Event::Own(own::Event::Ready(_)), Event::Lists(false)]), "{all:?}");
        assert!(rpcs3::lists(&d).join(lists::CONFIGS).is_file());
    }

    #[test]
    fn files_that_are_something_else_are_told_apart() {
        let (d, s) = (dir("ps3-files"), Sites::default());
        fs::write(d.join("a"), "a letter").unwrap();
        let (k, file) = (Kept::default(), d.join("a"));
        assert_eq!(done(&s, &d, &k, Ask::Sony(file.clone())), [Event::Sony(Ok(None))]);
        assert_eq!(done(&s, &d, &k, Ask::Package { file: file.clone(), serial: "BLUS30443".into() }), [Event::Package(Ok(None))]);
        assert_eq!(done(&s, &d, &k, Ask::Codes { file: file.clone(), serial: "BLUS30443".into() }), [Event::Codes(Ok(None))]);
        assert_eq!(done(&s, &d, &k, Ask::Saves { from: d.clone(), who: String::new() }), [Event::Saves(Ok(0))]);
        fs::write(&file, sony::tests::made_up("4.91")).unwrap();
        assert!(matches!(&done(&s, &d, &k, Ask::Sony(file))[..], [Event::Sony(Err(_))]), "there is no RPCS3 to put it in place");
    }

    #[test]
    fn what_rpcs3_says_is_put_into_plain_words() {
        let of = |s: &str| (explain(s).title, explain(s).help);
        assert_eq!(of("Booting 'x' failed!\n\nReason: Firmware is missing (or old)"), ("The file from Sony is missing", Help::Sony));
        assert_eq!(of("Booting 'x' failed!\n\nReason: Missing decryption key for the disc"), ("This game is still locked", Help::Key));
        assert_eq!(of("Booting 'x' failed!\n\nReason: Invalid file or folder"), ("The game could not be started", Help::Nothing));
        assert_eq!(of("Another instance of RPCS3 is running."), ("RPCS3 is still open", Help::Nothing));
        assert_eq!(of("Assertion Failed! Vulkan API call failed: Device lost"), ("The picture could not be started", Help::Safer));
        assert_eq!(of("Access violation reading location 0x0"), ("The game stopped", Help::Safer));
    }

    #[test]
    fn the_log_tells_when_the_game_begins() {
        let d = dir("ps3-log");
        let f = d.join("RPCS3.log");
        let (mut log, mut p) = (Log::default(), Progress::default());
        assert!(log.more(&f).is_empty());
        let first = "·W 0:00:00.75 {PPUW.1.1} PPU: LLVM: Compiling module x\n·S 0:00:07.49 {PPUW.1.1} PPU: LLVM: Compiled module x\n·W 0:00:08 cellGcmSys: _cellGcm";
        fs::write(&f, first).unwrap();
        p.read(&log.more(&f));
        assert!(p == Progress { parts: 1, begun: None, busy: true });
        fs::write(&f, format!("{first}InitBody(context=*0x1)\n")).unwrap();
        p.read(&log.more(&f));
        assert!(p.begun.is_some() && !p.busy);
        assert_eq!(errors_in("·E 0:00:01 RSX: One\n·! 0:00:02 two\n·E 0:00:03 RSX: One\n·F 0:00:04 {main} SYS: Three\n"), ["RSX: One", "{main} SYS: Three"]);
    }

    /// A small script in place of the emulator.
    #[cfg(unix)]
    fn stand_in(d: &Path, script: &str) -> Kept {
        use std::os::unix::fs::PermissionsExt;
        let exe = d.join("rpcs3/builds/v1/rpcs3.exe");
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
        Kept { build: Some("v1".into()), ..Default::default() }
    }

    #[cfg(unix)]
    fn start(d: &Path, target: &str) -> Box<Start> {
        crate::ps3::disc::tests::copied(&d.join("game"), "BLUS30443", "Iron Tide");
        Box::new(Start { title: "Iron Tide".into(), target: target.into(), place: d.join("game"), who: "2".into(), name: "Someone".into(), more: More::default() })
    }

    #[cfg(unix)]
    #[test]
    fn a_game_is_played_with_everything_in_its_place() {
        let d = dir("ps3-play");
        let k = stand_in(&d, "echo \"$@\" > \"${RPCS3_CONFIG_DIR}args\"");
        let all = done(&Sites::default(), &d, &k, Ask::Start(start(&d, "rpcs3:BLUS30443")));
        assert!(matches!(&all[..], [Event::Ended { code: Some(0), why: None, .. }]), "{all:?}");
        let args = fs::read_to_string(rpcs3::data(&d).join("args")).unwrap();
        assert_eq!(args.trim(), format!("--no-gui --fullscreen --user-id 00000002 {}", d.join("game").display()));
        assert!(rpcs3::data(&d).join("config/config.yml").is_file());
    }

    #[cfg(unix)]
    #[test]
    fn one_that_gives_up_says_why_and_is_ended() {
        let d = dir("ps3-gives-up");
        let k = stand_in(&d, "echo \"RPCS3: Booting 'x' failed!\n\nReason: Firmware is missing\" >&2; exec sleep 60");
        let t = Instant::now();
        let all = done(&Sites::default(), &d, &k, Ask::Start(start(&d, "rpcs3:BLUS30444")));
        assert!(matches!(&all[..], [Event::Ended { why: Some(Why { help: Help::Sony, .. }), .. }]) && t.elapsed().as_secs() < 20, "{all:?}");
    }

    #[cfg(unix)]
    #[test]
    fn getting_ready_is_told_and_can_be_stopped() {
        let d = dir("ps3-ready");
        let k = stand_in(&d, "mkdir -p \"${RPCS3_CONFIG_DIR}log\"; echo '·S 0:00:07 PPU: LLVM: Compiled module x' > \"${RPCS3_CONFIG_DIR}log/RPCS3.log\"; exec sleep 60");
        let all = RefCell::new(vec![]);
        run(&Sites::default(), &d, &k, Ask::Start(start(&d, "rpcs3:BLUS30445")), Pc::default(), |e| {
            if matches!(e, Event::Preparing { parts: 1, .. }) {
                heed(&Ask::Close("rpcs3:BLUS30445".into()));
            }
            all.borrow_mut().push(e);
            true
        });
        assert!(matches!(&all.into_inner()[..], [Event::Preparing { .. }, Event::Ended { why: None, .. }]));
    }
}
