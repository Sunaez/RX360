//! The slow parts, each on a thread of its own: getting PCSX2, looking for games and for a BIOS, and playing. How it
//! went comes back to the dashboard as an `Event`.
use super::{
    bios::{self, Region},
    card,
    codes::{self, Archive},
    config::{self, Pads, Screen},
    disc::Disc,
    library::{self, More},
    pcsx2::{self, Here, Kept},
};
use crate::{
    emu::{
        cover::{self, Say, Veil},
        get::{self, Sites},
    },
    library::Game,
    note,
};
use std::{
    collections::{BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};

/// What there is on this PC.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub pcsx2: Option<Here>,
    pub bios: Vec<Region>,
    pub can_go_back: bool,
}

impl Seen {
    /// Quick: it only looks whether a few files are there.
    pub fn of(dir: &Path, kept: &Kept) -> Self {
        Self { pcsx2: pcsx2::find(dir, kept), bios: pcsx2::regions(dir), can_go_back: kept.can_go_back(dir) }
    }
}

/// A game to start.
#[derive(Clone, Debug, PartialEq)]
pub struct Start {
    pub title: String,
    pub target: String,
    pub file: PathBuf,
    /// Whose memory cards it has.
    pub who: String,
    pub disc: Option<Disc>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Write down the choices for this PC.
    Save,
    /// See again what there is.
    Look,
    /// Look for a BIOS, and the first time for the saved games of another PCSX2, which then belong to this one.
    Find { who: String },
    /// Get the newest PCSX2, if there is a newer one. By hand, one the user went back from counts too.
    Update { by_hand: bool },
    /// Keep this file as the BIOS.
    Bios(PathBuf),
    /// Use this memory card from now on.
    Card { file: PathBuf, who: String },
    /// Add these codes to a game.
    Codes { file: PathBuf, disc: Disc },
    Start(Box<Start>),
    /// Close the game, as soon as it is not saving any more.
    Close(String),
    /// End it, whatever it is doing, but for that.
    Stop(String),
}

static CLOSE: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
static STOP: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// Take note of what has to be known in the order it was asked for. Call this before the work goes to a thread of its
/// own.
pub fn heed(ask: &Ask) {
    match ask {
        // An order for the last time it was played says nothing about this time.
        Ask::Start(s) => _ = (ordered(&CLOSE, &s.target), ordered(&STOP, &s.target)),
        Ask::Close(t) | Ask::Stop(t) => {
            let stop = matches!(ask, Ask::Stop(_));
            note!(Info, "ps2.play", "the game is to be closed"; game = t, whatever_it_does = stop);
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
    /// So many in a hundred of the download.
    Loading(u8),
    /// This one was not put in, because it is here, or because the user went back from it.
    Newest(String),
    Installed(String),
    NoPcsx2(String),
    /// Everything was looked through: whether there is a BIOS now, and how many memory cards were copied.
    Looked { bios: Vec<Region>, cards: usize },
    /// The file that was chosen is a BIOS from there, or none at all.
    Bios(Result<Option<Region>, String>),
    Card(Result<(), String>),
    /// How many codes there were in the file.
    Codes(Result<Option<usize>, String>),
    /// All games were looked for: how many there are.
    Found(usize),
    More(HashMap<String, More>),
    /// The game cannot close yet. This is its window, which has to be in front for it to go on.
    Saving { target: String, window: isize },
    /// It was still saving after a minute, and stays open.
    StillSaving { target: String },
    /// PCSX2 had something to say.
    Tells { title: &'static str, text: String },
    /// The game could not even be started.
    NotStarted { target: String, why: String },
    Ended { target: String, code: Option<i32>, seconds: u64, why: Option<Why> },
}

/// Why a game ended by itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Why {
    pub title: &'static str,
    pub text: String,
    /// Safer settings may help.
    pub safer: bool,
    /// A part of Windows is missing.
    pub runtime: bool,
}

fn why(s: Say) -> Option<Why> {
    match s {
        Say::Stop { title, text, safer } => Some(Why { runtime: title == "Windows lacks a part", title, text, safer }),
        _ => None,
    }
}

/// What a game has to know of this PC.
#[derive(Clone, Debug, Default)]
pub struct Pc {
    pub screen: Screen,
    pub pads: Pads,
}

/// Where PCSX2 writes down what it does.
pub fn log_file(dir: &Path) -> PathBuf {
    pcsx2::root(dir).join("pcsx2.log")
}

/// Do what was asked. `send` returns false to stop.
pub fn run(sites: &Sites, dir: &Path, kept: &Kept, ask: Ask, pc: Pc, send: impl Fn(Event) -> bool) {
    match ask {
        // The window code writes that down itself, and the other two are noted already.
        Ask::Save | Ask::Close(_) | Ask::Stop(_) => {}
        Ask::Look => {
            if kept.build.is_some() {
                pcsx2::tidy(dir, kept);
            }
            look(dir, kept, &send);
        }
        Ask::Find { who } => {
            let mine = kept.folders.clone();
            bios::look(&pcsx2::places(dir, kept, &mine), &pcsx2::bioses(dir));
            let cards = if kept.taken { 0 } else { take(dir, &who) };
            send(Event::Looked { bios: pcsx2::regions(dir), cards });
        }
        Ask::Update { by_hand } => {
            let e = update(sites, dir, kept, by_hand, |p| _ = send(Event::Loading(p))).unwrap_or_else(|e| {
                note!(Warn, "pcsx2.update", "PCSX2 was not updated"; by_hand = by_hand, error = e);
                Event::NoPcsx2(e)
            });
            send(e);
        }
        Ask::Bios(file) => _ = send(Event::Bios(bios::keep(&file, &pcsx2::bioses(dir)))),
        Ask::Card { file, who } => {
            let go = || {
                if !card::is_card(&file) {
                    return Err(crate::lang::tr("That is no memory card of PCSX2.").into_owned());
                }
                pcsx2::back_up(dir, "before-another-card")?;
                card::put(&file, &pcsx2::cards(dir, &who), 0)
            };
            send(Event::Card(go()));
        }
        Ask::Codes { file, disc } => _ = send(Event::Codes(codes::add(&file, &pcsx2::codes(dir), &disc))),
        Ask::Start(s) => {
            let target = s.target.clone();
            send(play(dir, kept, *s, pc, &send).unwrap_or_else(|why| {
                note!(Error, "ps2.play", "the game was not started"; game = target, why = why);
                Event::NotStarted { target, why }
            }));
        }
    }
}

/// See what there is.
pub fn look(dir: &Path, kept: &Kept, send: &impl Fn(Event) -> bool) {
    let seen = Seen::of(dir, kept);
    match &seen.pcsx2 {
        Some(x) => note!(Info, "ps2", "there is a PCSX2"; program = x.exe.display(), ours = x.ours, version = kept.build.as_deref().filter(|_| x.ours).unwrap_or("unknown"), bios = seen.bios.len(), can_go_back = seen.can_go_back),
        None => note!(Info, "ps2", "there is no PCSX2 yet"; own = kept.own.is_some(), version = kept.build.as_deref().unwrap_or("none"), bios = seen.bios.len()),
    }
    send(Event::Seen(Box::new(seen)));
}

/// Copy the saved games of another PCSX2 on this PC for this one, unless they have played here before.
fn take(dir: &Path, who: &str) -> usize {
    let to = pcsx2::cards(dir, who);
    let Some(other) = pcsx2::other().filter(|_| !to.join(card::NAMES[0]).exists()) else { return 0 };
    let all = pcsx2::other_cards(&other);
    all.iter().enumerate().filter(|(i, c)| card::put(c, &to, *i).inspect_err(|e| note!(Warn, "ps2.cards", "a memory card was not copied"; error = e)).is_ok()).count()
}

fn update(sites: &Sites, dir: &Path, kept: &Kept, by_hand: bool, progress: impl Fn(u8)) -> Result<Event, String> {
    let r = get::latest(&pcsx2::PCSX2, sites)?;
    let new = if by_hand { kept.build.as_ref() != Some(&r.tag) || pcsx2::find(dir, kept).is_none() } else { kept.wants(&r) };
    note!(Info, "pcsx2.update", "looked for the newest version"; newest = r.tag, here = kept.build.as_deref().unwrap_or("none"), skipped = kept.skip.as_deref().unwrap_or("none"), by_hand = by_hand, get_it = new);
    if !new {
        return Ok(Event::Newest(r.tag));
    }
    let archive = get::download(&pcsx2::PCSX2, &r, get::in_hundred(progress))?;
    pcsx2::back_up(dir, "before-update")?;
    pcsx2::install(dir, &r.tag, &archive)?;
    Ok(Event::Installed(r.tag))
}

/// The options PCSX2 is started with, the file last. What RX360 wants of its own PCSX2 is written down first.
fn arguments(dir: &Path, kept: &Kept, x: &Here, s: &Start, pc: Pc) -> Result<Vec<String>, String> {
    let mut args = vec!["-batch", "-nogui", "-fullscreen"];
    if x.ours {
        args.extend(["-portable", "-fastboot"]);
        let words = s.disc.as_ref().map(|d| codes::text(&Archive::open(&x.resources().join("patches.zip")), &pcsx2::codes(dir), d)).unwrap_or_default();
        let (none, own) = (config::Own::default(), kept.games.get(&s.target));
        let mut plan = config::plan(&kept.every, own.unwrap_or(&none), &codes::read(&words), pc.screen, pc.pads);
        plan.who = s.who.clone();
        plan.bios = bios::best(&pcsx2::bioses(dir), s.disc.as_ref().map(|d| &*d.serial)).ok_or_else(|| crate::lang::tr("The BIOS is not there any more.").into_owned())?;
        note!(Info, "ps2.play", "chose the settings"; game = s.target, title = s.title, bios = plan.bios, codes = format_args!("{:?}", plan.codes), speed = plan.speed, wide = plan.wide, detail = plan.detail, graphics = format_args!("{:?}", plan.graphics), optimised = plan.optimised, safer = plan.safer, xinput = plan.pads.xinput.len(), other_pads = plan.pads.others, sound = !plan.mute);
        pcsx2::write(dir, &plan, s.disc.as_ref().filter(|_| !words.is_empty()).map(|d| (d, &*words)))?;
    }
    let mut args: Vec<String> = args.into_iter().map(String::from).collect();
    args.extend(["-logfile".into(), log_file(dir).to_string_lossy().into_owned(), "--".into(), s.file.to_string_lossy().into_owned()]);
    Ok(args)
}

/// How long a game may go on saving once it is to be closed.
const SAVING: Duration = Duration::from_secs(60);
/// Ask it again to close after this long.
const AGAIN: Duration = Duration::from_millis(1500);
/// It is stuck if it is still there so long after its window went, or never had one.
const STUCK: Duration = Duration::from_secs(15);

/// What is happening while a game runs.
struct Watch<'a> {
    target: &'a str,
    /// It is the PCSX2 that RX360 looks after.
    ours: bool,
    log: &'a Path,
    /// It is to be closed since then, and when it was last asked to.
    closing: Option<(Instant, Option<Instant>)>,
    /// The user does not want to wait for anything.
    force: bool,
    busy: bool,
    why: Option<Why>,
    /// What the user has been told of already.
    told: Vec<&'static str>,
    /// Since when there is no window, though there was one.
    gone: Option<Instant>,
    had: bool,
}

impl Watch<'_> {
    /// Look at it once. True if the program has to be ended.
    fn step(&mut self, veil: &Veil, send: &impl Fn(Event) -> bool) -> bool {
        let now = Instant::now();
        let window = veil.game();
        self.had |= window.is_some();
        self.gone = if window.is_some() || !self.had { None } else { self.gone.or(Some(now)) };
        let stop = ordered(&STOP, self.target);
        self.force |= stop;
        if (ordered(&CLOSE, self.target) || stop) && self.closing.is_none() {
            self.closing = Some((now, None));
        }
        while let Ok(w) = veil.asked.try_recv() {
            self.message(veil, &w, window, send);
        }
        if let (Some((since, asked)), Some(w), false) = (self.closing, window, veil.revealed()) {
            if self.busy && since.elapsed() > SAVING && !self.force {
                (self.closing, self.busy) = (None, false);
                send(Event::StillSaving { target: self.target.into() });
            } else if asked.is_none_or(|a| a.elapsed() > if self.busy { AGAIN } else { AGAIN * 4 }) {
                self.closing = Some((since, Some(now)));
                cover::dismiss(w);
            }
        }
        let long = |t: Option<Instant>| t.is_some_and(|t| t.elapsed() > STUCK);
        let closing = self.closing.map(|c| c.0);
        // A message that says there is nothing to go on with leaves it sitting there without a window.
        (self.why.is_some() && window.is_none()) || long(self.gone) || (window.is_none() && self.force) || (window.is_none() && long(closing)) || (self.force && !self.busy && long(closing))
    }

    fn message(&mut self, veil: &Veil, w: &cover::Win, window: Option<isize>, send: &impl Fn(Event) -> bool) {
        // The text of a message cannot be read from outside, but it is in the log as well.
        let log = cover::messages(&tail(self.log));
        let text = log.iter().rev().find(|m| m.0 == w.title).map_or("", |m| &m.1);
        let say = cover::explain(&w.title, text);
        note!(Info, "ps2.play", "hid a message of PCSX2"; game = self.target, title = w.title, text = text, means = format_args!("{say:?}"));
        match say {
            // In a PCSX2 of the user's own it may be a question in another language. Only they can answer that.
            Say::Else(_) if !self.ours => return veil.reveal(w.id),
            Say::Sure => {
                self.closing.get_or_insert((Instant::now(), Some(Instant::now())));
                return cover::agree(w.id);
            }
            _ => cover::dismiss(w.id),
        }
        match say {
            Say::Nothing | Say::Sure => {}
            Say::Else(text) => _ = send(Event::Tells { title: "A message from PCSX2", text }),
            Say::Saving => {
                let now = Instant::now();
                // Whoever closed the window meant to close the game, so it is asked again soon.
                let since = self.closing.map_or(now, |c| c.0);
                self.closing = Some((since, Some(now)));
                if let Some(window) = window.filter(|_| !std::mem::replace(&mut self.busy, true)) {
                    send(Event::Saving { target: self.target.into(), window });
                }
            }
            Say::Tell { title, .. } if self.told.contains(&title) => {}
            Say::Tell { title, text } => {
                self.told.push(title);
                send(Event::Tells { title, text });
            }
            stop => self.why = why(stop),
        }
    }
}

/// The end of a log.
fn tail(log: &Path) -> String {
    use std::io::{Read, Seek, SeekFrom};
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
    let x = pcsx2::find(dir, kept).ok_or_else(|| crate::lang::tr("PCSX2 is not there any more.").into_owned())?;
    if !s.file.exists() {
        return Err(crate::lang::tr("The file of the game is not there any more.").into_owned());
    }
    pc.screen.mute = !cover::sound();
    let args = arguments(dir, kept, &x, &s, pc)?;
    let log = log_file(dir);
    fs::create_dir_all(pcsx2::root(dir)).map_err(|e| e.to_string())?;
    // What it wrote last time says nothing about this time.
    let _ = fs::remove_file(&log);
    // Someone may have signed out in the meantime.
    if ordered(&STOP, &s.target) || ordered(&CLOSE, &s.target) {
        note!(Info, "ps2.play", "ended before PCSX2 was started"; game = s.target);
        return Ok(Event::Ended { target: s.target, code: None, seconds: 0, why: None });
    }
    note!(Info, "ps2.play", "starting PCSX2"; game = s.target, program = x.exe.display(), arguments = crate::xbox::config::line(&args));
    let since = Instant::now();
    let mut child = cover::quiet_start(|| crate::platform::run(&x.exe, &args, false)).map_err(|e| e.to_string())?;
    let veil = Veil::over(child.id());
    let mut w = Watch { target: &s.target, ours: x.ours, log: &log, closing: None, force: false, busy: false, why: None, told: vec![], gone: None, had: false };
    let (code, ended) = loop {
        if let Some(c) = child.try_wait().map_err(|e| e.to_string())? {
            break (c.code(), false);
        }
        if w.step(&veil, send) {
            note!(Warn, "ps2.play", "PCSX2 did not end by itself"; game = s.target, had_window = w.had, had_message = w.why.is_some());
            child.kill().map_err(|e| e.to_string())?;
            break (child.wait().map_err(|e| e.to_string())?.code(), true);
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let (had, asked) = (w.had, w.closing.is_some());
    // It may have gone without showing its message.
    let reason = w.why.take().or_else(|| cover::messages(&tail(&log)).iter().rev().find_map(|m| why(cover::explain(&m.0, &m.1))).filter(|_| !asked && !had));
    let seconds = since.elapsed().as_secs();
    let odd = !asked && (code != Some(0) || seconds < 20);
    let code_said = code.map_or("none".into(), |c| format!("{:#010x}", c as u32));
    note!(Info, "ps2.play", "the game ended"; game = s.target, code = code_said, seconds = seconds, asked_to = asked, had_window = had, killed = ended, why = reason.as_ref().map_or("", |w| w.title));
    if odd {
        note!(Warn, "ps2.play", "it ended early or with an error"; game = s.target);
        errors_in(&tail(&log)).iter().for_each(|l| note!(Warn, "pcsx2.log", l));
    }
    Ok(Event::Ended { target: s.target, code, seconds, why: reason })
}

/// The last things PCSX2 wrote down that sound like something went wrong, without repeats.
fn errors_in(log: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let bad = |l: &str| ["error", "fail", "could not", "unable", "exception"].iter().any(|w| l.to_lowercase().contains(w));
    let plain = |l: &str| l.split_once("] ").map_or(l, |l| l.1).trim().chars().take(400).collect::<String>();
    let mut v: Vec<String> = log.lines().rev().filter(|l| bad(l)).map(plain).filter(|l| seen.insert(l.clone())).take(12).collect();
    v.reverse();
    v
}

/// The games in these folders: at once what was there last time, then what is there now. `send` gets the games and what
/// more is known about them.
pub fn games(dir: &Path, kept: &Kept, folders: &[PathBuf], send: impl Fn(Vec<Game>, HashMap<String, More>) -> bool) -> usize {
    let (cache, here) = (pcsx2::cache(dir), pcsx2::find(dir, kept));
    let before = library::before(&cache, folders);
    let (games, more) = library::games(dir, here.as_ref(), &before);
    let n = games.len();
    if !send(games, more) || (folders.is_empty() && before.is_empty()) {
        return n;
    }
    let found = library::look(&cache, folders, &before);
    if found == before {
        return n;
    }
    let (games, more) = library::games(dir, here.as_ref(), &found);
    let n = games.len();
    send(games, more);
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        log::tests::said,
        ps2::{bios::tests::made_up, disc::tests::iso, pcsx2::tests::github},
        xbox::tests::dir,
    };
    use std::cell::RefCell;

    fn ask(sites: &Sites, d: &Path, kept: &Kept, a: Ask) -> Vec<Event> {
        let all = RefCell::new(vec![]);
        heed(&a);
        run(sites, d, kept, a, Pc::default(), |e| {
            all.borrow_mut().push(e);
            true
        });
        all.into_inner()
    }
    fn nowhere() -> Sites {
        Sites { api: "http://127.0.0.1:9".into(), web: "http://127.0.0.1:9".into() }
    }

    #[test]
    fn from_nothing_to_everything_a_game_needs() {
        let d = dir("ps2-work");
        let sites = github("v2.6.3", true);
        let mut kept = Kept::default();
        assert_eq!(ask(&sites, &d, &kept, Ask::Look), [Event::Seen(Box::default())]);
        let got = ask(&sites, &d, &kept, Ask::Update { by_hand: true });
        assert_eq!((got.first(), got.last()), (Some(&Event::Loading(100)), Some(&Event::Installed("v2.6.3".into()))));
        kept.switch("v2.6.3");
        assert_eq!(ask(&sites, &d, &kept, Ask::Update { by_hand: true }), [Event::Newest("v2.6.3".into())]);
        // The BIOS is with the games.
        let g = d.join("Games");
        fs::create_dir_all(&g).unwrap();
        kept.folders = vec![g.clone()];
        assert_eq!(ask(&sites, &d, &kept, Ask::Find { who: "1".into() }), [Event::Looked { bios: vec![], cards: 0 }]);
        fs::write(g.join("mine.bin"), made_up('E')).unwrap();
        assert_eq!(ask(&sites, &d, &kept, Ask::Find { who: "1".into() }), [Event::Looked { bios: vec!['E'], cards: 0 }]);
        assert_eq!(ask(&sites, &d, &kept, Ask::Bios(g.join("mine.bin"))), [Event::Bios(Ok(Some('E')))]);
        assert!(matches!(&ask(&sites, &d, &kept, Ask::Look)[..], [Event::Seen(s)] if s.pcsx2.is_some() && s.bios == ['E']));
        assert!(matches!(&ask(&sites, &d, &kept, Ask::Card { file: g.join("mine.bin"), who: "1".into() })[..], [Event::Card(Err(_))]));
        fs::write(g.join("a.ps2"), card::empty([0; 8])).unwrap();
        assert_eq!(ask(&sites, &d, &kept, Ask::Card { file: g.join("a.ps2"), who: "1".into() }), [Event::Card(Ok(()))]);
        assert!(matches!(&ask(&nowhere(), &d, &kept, Ask::Update { by_hand: false })[..], [Event::NoPcsx2(_)]));
        // Games show up with their names.
        fs::write(g.join("x.iso"), iso("SLUS-20946", b"abcd")).unwrap();
        let all = RefCell::new(vec![]);
        let n = games(&d, &kept, &kept.folders, |g, m| {
            all.borrow_mut().push((g.iter().map(|g| g.title.clone()).collect::<Vec<_>>(), m.len()));
            true
        });
        assert_eq!((n, all.into_inner()), (1, vec![(vec![], 0), (vec!["Some Game".into()], 1)]));
    }

    #[cfg(unix)]
    fn pretend(d: &Path, script: &str) -> (Kept, Start) {
        use std::os::unix::fs::PermissionsExt;
        let exe = d.join("pcsx2/builds/v1/pcsx2-qt.exe");
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
        fs::create_dir_all(pcsx2::bioses(d)).unwrap();
        fs::write(pcsx2::bioses(d).join("bios-america.bin"), made_up('A')).unwrap();
        let file = d.join("Some Game.iso");
        fs::write(&file, "x").unwrap();
        let mut kept = Kept::default();
        kept.switch("v1");
        (kept, Start { title: "Some Game".into(), target: format!("pcsx2:{}", d.file_name().unwrap().to_string_lossy()), file, who: "1".into(), disc: Some(Disc { serial: "SLUS-20946".into(), crc: 1 }) })
    }

    #[cfg(unix)]
    #[test]
    fn a_game_is_started_and_ends() {
        let d = dir("ps2-work-play");
        let (mut kept, s) = pretend(&d, r#"printf '%s\n' "$@" > "$(dirname "$0")/said.txt""#);
        kept.every.optimised = false;
        let got = ask(&nowhere(), &d, &kept, Ask::Start(Box::new(s.clone())));
        assert!(matches!(&got[..], [Event::Ended { code: Some(0), why: None, .. }]), "{got:?}");
        let args = fs::read_to_string(d.join("pcsx2/builds/v1/said.txt")).unwrap();
        let args: Vec<&str> = args.lines().collect();
        assert!(args.contains(&"-portable") && args.contains(&"-batch"));
        assert_eq!(args[args.len() - 2..], ["--", s.file.to_str().unwrap()]);
        let ini = fs::read_to_string(d.join("pcsx2/data/inis/PCSX2.ini")).unwrap();
        assert!(ini.contains("BIOS = bios-america.bin") && ini.contains("EnableGameFixes = false") && d.join("pcsx2/data/memcards/1/Mcd001.ps2").is_file());
        fs::remove_file(pcsx2::bioses(&d).join("bios-america.bin")).unwrap();
        assert!(matches!(&ask(&nowhere(), &d, &kept, Ask::Start(Box::new(s)))[..], [Event::NotStarted { .. }]));
    }

    #[cfg(unix)]
    #[test]
    fn what_it_said_before_it_went_is_passed_on() {
        let d = dir("ps2-work-why");
        let (kept, s) = pretend(&d, &format!("echo '[    0.1] ReportErrorAsync: Error: Failed to create render device.' > '{}'\nexit 3", log_file(&d).display()));
        let got = ask(&nowhere(), &d, &kept, Ask::Start(Box::new(s)));
        assert!(matches!(&got[..], [Event::Ended { code: Some(3), why: Some(Why { safer: true, .. }), .. }]), "{got:?}");
        assert!(said().iter().any(|l| l.contains("pcsx2.log") && l.contains("render device")));
    }

    /// Plays for a few seconds with the real PCSX2, and closes it. `RX360_PS2` is a folder with its archive, a BIOS and a
    /// game, called pcsx2.7z, bios.bin and game.iso.
    #[cfg(windows)]
    #[test]
    #[ignore = "needs PCSX2, a BIOS and a game"]
    fn the_real_pcsx2_plays() {
        let from = PathBuf::from(std::env::var_os("RX360_PS2").unwrap());
        let d = dir("ps2-real");
        let mut kept = Kept::default();
        pcsx2::install(&d, "v2", &fs::read(from.join("pcsx2.7z")).unwrap()).unwrap();
        kept.switch("v2");
        println!("bios {:?}", bios::keep(&from.join("bios.bin"), &pcsx2::bioses(&d)));
        let found = library::scan(std::slice::from_ref(&from), &[]);
        let (games, more) = library::games(&d, pcsx2::find(&d, &kept).as_ref(), &found);
        let g = &games[0];
        println!("{g:?} {more:?}");
        if let Some(own) = std::env::var_os("RX360_OWN") {
            // As a PCSX2 the user has set up, which asks before it closes.
            kept.own = Some(pcsx2::find(&d, &kept).unwrap().exe);
            pcsx2::write(&d, &config::Plan { bios: bios::best(&pcsx2::bioses(&d), None).unwrap(), detail: 1, mute: !cover::sound(), ..Default::default() }, None).unwrap();
            let ini = pcsx2::data(&d).join("inis/PCSX2.ini");
            fs::write(&ini, fs::read_to_string(&ini).unwrap().replace("ConfirmShutdown = false", "ConfirmShutdown = true")).unwrap();
            if own == "german" {
                fs::write(&ini, fs::read_to_string(&ini).unwrap().replace("en-US", "de-DE")).unwrap();
            }
            if own == "broken" {
                // It cannot make its memory cards either, and says so a few times.
                fs::remove_dir_all(pcsx2::cards(&d, "")).unwrap();
                fs::write(pcsx2::cards(&d, ""), "").unwrap();
            }
        }
        let start = Ask::Start(Box::new(Start { title: g.title.clone(), target: g.target.clone(), file: g.place.clone().unwrap(), who: String::new(), disc: more.get(&g.target).map(|m| m.disc.clone()) }));
        let (t, since) = (g.target.clone(), Instant::now());
        heed(&start);
        std::thread::spawn(move || {
            for _ in 0..24 {
                std::thread::sleep(Duration::from_millis(500));
                let open: Vec<_> = crate::recall::open().iter().map(|w| (w.program.rsplit('\\').next().unwrap_or("").to_string(), w.title.clone(), w.fills)).collect();
                println!("{:?} {open:?}", since.elapsed());
            }
            println!("closing {:?}", since.elapsed());
            heed(&Ask::Close(t));
        });
        run(&nowhere(), &d, &kept, start, Pc { screen: Screen { rows: 720, ..Default::default() }, pads: Pads::default() }, |e| {
            println!("{:?} {e:?}", since.elapsed());
            true
        });
        println!("{}", said().join("\n"));
        println!("{:?}", fs::read_dir(pcsx2::data(&d)).unwrap().flatten().map(|e| e.file_name()).collect::<Vec<_>>());
    }

    #[cfg(unix)]
    #[test]
    fn a_pcsx2_that_hangs_can_be_ended() {
        let d = dir("ps2-work-hang");
        let (kept, s) = pretend(&d, "exec sleep 60");
        let t = s.target.clone();
        let (k, d2) = (kept.clone(), d.clone());
        let playing = std::thread::spawn(move || ask(&nowhere(), &d2, &k, Ask::Start(Box::new(s))));
        let since = Instant::now();
        while !playing.is_finished() && since.elapsed().as_secs() < 20 {
            std::thread::sleep(Duration::from_millis(100));
            heed(&Ask::Stop(t.clone()));
        }
        assert!(matches!(&playing.join().unwrap()[0], Event::Ended { code: None, .. }));
    }
}
