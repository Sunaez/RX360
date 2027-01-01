//! The slow parts, each on a thread of its own: getting Xenia, looking for games, making profiles and
//! playing. How it went comes back to the dashboard as an `Event`.
use super::{
    config::{self, Known, Value},
    gpd, library, names,
    pages::{Pages, Read},
    profile::{self, Found, Xuid},
    signin::{self, Answers, Pick},
    title::Entry,
    wiki,
    xenia::{self, Here, Kept, Sites},
};
use crate::{achievements::Achievement, library::Game, note};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, HashMap},
    fs,
    io::{BufRead, BufReader, Read as _, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::{Child, ExitStatus},
    sync::{Mutex, mpsc},
    time::{Duration, Instant},
};

/// The Xbox 360 side of someone who uses the dashboard. It is made here and written into Xenia, so that
/// it is the same person in both.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Id {
    /// Sixteen digits, which are also the name of the folder with the saved games.
    pub xuid: String,
    pub gamertag: String,
    /// The console's numbers for them.
    pub country: u8,
    pub language: u8,
}

/// What there is on this PC.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub xenia: Option<Here>,
    pub profiles: Vec<Found>,
    pub can_go_back: bool,
}

impl Seen {
    /// Quick: a few small files.
    pub fn of(dir: &Path, kept: &Kept) -> Self {
        let xenia = xenia::find(dir, kept);
        Self { profiles: xenia.as_ref().map_or(vec![], |x| profile::list(&x.content)), can_go_back: kept.can_go_back(dir), xenia }
    }
}

/// A game to start.
#[derive(Clone, Debug, PartialEq)]
pub struct Start {
    pub title: String,
    pub target: String,
    pub file: PathBuf,
    /// Who starts it. The console speaks their language.
    pub id: Id,
    /// RX360 tells of achievements, so Xenia does not have to.
    pub notices: bool,
    /// Everyone who is signed in, by the controllers of the console.
    pub players: [Option<Id>; crate::seats::SLOTS],
    /// Everyone who has a profile, as they may join in the middle of the game.
    pub everyone: Vec<Id>,
    /// There are controllers that Windows itself numbers.
    pub xinput: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Write down the choices for this PC.
    Save,
    /// See again what there is of Xenia.
    Look,
    /// Get the newest Xenia, if there is a newer one. By hand, one the user went back from counts too.
    Update { by_hand: bool },
    /// Make a profile for this one of the people here.
    Make { who: String, id: Id },
    Rename { xuid: String, gamertag: String },
    Start(Box<Start>),
    /// Tell Xenia who is playing, as its game wants to know.
    Answer(Box<Answers>),
    /// End the Xenia that plays this, whatever it is doing.
    Stop(String),
}

/// The games that are to be ended.
static STOP: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// Take note of what has to be known in the order it was asked for. Call this before the work goes to a
/// thread of its own: a game that is still being got ready must not miss that it is to be ended.
pub fn heed(ask: &Ask) {
    match ask {
        // An order for the last time it was played says nothing about this time.
        Ask::Start(s) => _ = stopped(&s.target),
        Ask::Stop(target) => {
            note!(Info, "xbox.play", "the game is to be ended"; game = target);
            STOP.lock().unwrap().insert(target.clone());
        }
        _ => {}
    }
}

/// Whether this is to be ended. The order is carried out only once.
fn stopped(target: &str) -> bool {
    STOP.lock().unwrap().remove(target)
}

#[derive(Debug, PartialEq)]
pub enum Event {
    Seen(Box<Seen>),
    /// Which settings this Xenia has.
    Known(Known),
    /// So many in a hundred of the download.
    Loading(u8),
    /// This one was not put in, because it is here, or because the user went back from it.
    Newest(String),
    Installed(String),
    NoXenia(String),
    /// All games were looked for: how many there are.
    Found(usize),
    Pages(HashMap<String, Read>),
    Made { who: String, made: Result<Id, String> },
    Renamed { xuid: String, renamed: Result<String, String> },
    /// The game wants so many players to sign in.
    Asks(usize),
    /// Who is signed in in it now, or why that is not known.
    Answered { target: String, now: Result<Vec<Pick>, String> },
    /// The game could not even be started.
    NotStarted { target: String, why: String },
    /// A player unlocked these just now, each with what it is worth. If it is the one who is signed in to
    /// RX360, then also how many of all they have.
    Unlocked { game: u32, who: Xuid, player: Option<u8>, new: Vec<(String, Option<u32>)>, progress: (u32, u32) },
    Ended { target: String, code: Option<i32>, seconds: u64 },
}

/// Where Xenia writes down what it does, for every Xenia that can be told.
pub fn log_file(dir: &Path) -> PathBuf {
    xenia::root(dir).join("xenia.log")
}

/// Do what was asked. `send` returns false to stop.
pub fn run(sites: &Sites, dir: &Path, kept: &Kept, ask: Ask, send: impl Fn(Event) -> bool) {
    match ask {
        // The window code does this itself, so that nothing is written twice at once.
        Ask::Save => {}
        Ask::Look => {
            if kept.build.is_some() {
                xenia::tidy(dir, kept);
            }
            look(dir, kept, &send);
        }
        Ask::Update { by_hand } => {
            let e = update(sites, dir, kept, by_hand, |p| _ = send(Event::Loading(p))).unwrap_or_else(|e| {
                note!(Warn, "xenia.update", "Xenia was not updated"; by_hand = by_hand, error = e);
                Event::NoXenia(e)
            });
            send(e);
        }
        Ask::Make { who, id } => _ = send(Event::Made { who, made: make(dir, kept, id) }),
        Ask::Rename { xuid, gamertag } => {
            let renamed = rename(dir, kept, &xuid, &gamertag);
            send(Event::Renamed { xuid, renamed });
        }
        // That is noted already.
        Ask::Stop(_) => {}
        Ask::Answer(a) => {
            let now = answer(dir, kept, &a);
            match &now {
                Ok(p) => note!(Info, "xbox.signin", "signed in"; game = a.target, wanted = a.wanted, controllers = p.iter().map(|p| (p.slot + 1).to_string()).collect::<Vec<_>>().join(",")),
                Err(why) => note!(Warn, "xbox.signin", "Xenia could not be answered"; game = a.target, wanted = a.wanted, why = why),
            }
            send(Event::Answered { target: a.target, now });
        }
        Ask::Start(s) => {
            let target = s.target.clone();
            send(play(dir, kept, *s, &send).unwrap_or_else(|why| {
                note!(Error, "xbox.play", "the game was not started"; game = target, why = why);
                Event::NotStarted { target, why }
            }));
            // A profile may have been made in Xenia itself.
            look(dir, kept, &send);
        }
    }
}

/// See what there is, and what it can do.
pub fn look(dir: &Path, kept: &Kept, send: &impl Fn(Event) -> bool) {
    let seen = Seen::of(dir, kept);
    if let Some(x) = &seen.xenia {
        note!(Info, "xenia", "there is a Xenia"; program = x.exe.display(), content = x.content.display(), ours = x.ours, version = kept.build.as_deref().filter(|_| x.ours).unwrap_or("unknown"), profiles = seen.profiles.len(), can_go_back = seen.can_go_back);
    } else {
        note!(Info, "xenia", "there is no Xenia yet"; own = kept.own.is_some(), version = kept.build.as_deref().unwrap_or("none"));
    }
    let exe = seen.xenia.as_ref().map(|x| x.exe.clone());
    if !send(Event::Seen(Box::new(seen))) {
        return;
    }
    match exe.map(|e| xenia::known(&xenia::cache(dir), &e)) {
        Some(Ok(k)) => _ = send(Event::Known(k)),
        Some(Err(e)) => note!(Warn, "xenia.settings", "the program cannot be read"; error = e),
        None => {}
    }
}

fn update(sites: &Sites, dir: &Path, kept: &Kept, by_hand: bool, progress: impl Fn(u8)) -> Result<Event, String> {
    let r = xenia::latest(sites)?;
    let new = if by_hand { kept.build.as_ref() != Some(&r.tag) || xenia::find(dir, kept).is_none() } else { kept.wants(&r) };
    note!(Info, "xenia.update", "looked for the newest version"; newest = r.tag, here = kept.build.as_deref().unwrap_or("none"), skipped = kept.skip.as_deref().unwrap_or("none"), by_hand = by_hand, get_it = new);
    if !new {
        return Ok(Event::Newest(r.tag));
    }
    let shown = std::cell::Cell::new(u8::MAX);
    let archive = xenia::download(&r, |n, of| {
        let p = (n * 100).checked_div(of).unwrap_or(0).min(100) as u8;
        if shown.replace(p) != p {
            progress(p);
        }
    })?;
    // Nothing of it is touched, but a newer Xenia could change it in a way that an older one cannot read.
    xenia::back_up(dir, &xenia::data(dir).join("content"), "before-update")?;
    xenia::install(dir, &r.tag, &archive)?;
    Ok(Event::Installed(r.tag))
}

fn place(dir: &Path, kept: &Kept) -> Result<Here, String> {
    xenia::find(dir, kept).ok_or_else(|| crate::lang::tr("Xenia is not there any more.").into_owned())
}

fn make(dir: &Path, kept: &Kept, id: Id) -> Result<Id, String> {
    let x = place(dir, kept)?;
    let xuid = profile::create(&x.content, &id.gamertag, id.country)?;
    Ok(Id { xuid: xuid.to_string(), ..id })
}

fn rename(dir: &Path, kept: &Kept, xuid: &str, gamertag: &str) -> Result<String, String> {
    let x = place(dir, kept)?;
    let id = Xuid::parse(xuid).ok_or("no profile")?;
    if profile::exists(&x.content, id) {
        xenia::back_up(dir, &x.content, "before-rename")?;
        profile::rename(&x.content, id, gamertag)?;
    }
    Ok(gamertag.into())
}

/// Fill in Xenia's window for the players.
fn answer(dir: &Path, kept: &Kept, a: &Answers) -> Result<Vec<Pick>, String> {
    let x = place(dir, kept)?;
    // The window of Xenia listens to controllers as well, so whoever chose has to have let go of the button.
    let since = Instant::now();
    while crate::input::touched() && since.elapsed().as_secs() < 3 {
        std::thread::sleep(Duration::from_millis(4));
    }
    signin::goes_on(&x.content);
    crate::platform::let_go();
    signin::answer(&x.content, a, signin::PATIENCE, &mut crate::platform::Keys(a.window))
}

/// Whether what this Xenia says is listened to.
fn listens(kept: &Kept, known: &Known) -> bool {
    kept.ask && ["log_file", "log_level", "log_to_stdout"].iter().all(|k| known.has(k))
}

/// A file that keeps nothing.
const NOWHERE: &str = if cfg!(windows) { "NUL" } else { "/dev/null" };

/// The options a game is started with, the file last.
fn arguments(dir: &Path, kept: &Kept, x: &Here, known: &Known, s: &Start, id: Xuid) -> Vec<String> {
    let page = Pages::open(&xenia::cache(dir)).read(&s.target);
    let (none, own) = (config::Own::default(), kept.games.get(&s.target));
    let own = own.unwrap_or(&none);
    let mut plan = config::plan(known, &kept.every, page.as_ref().map(|p| &*p.page), own);
    let text = |p: &Path| Value::Text(p.to_string_lossy().into_owned());
    if x.ours {
        plan.need(known, "storage_root", text(&x.storage));
    }
    if listens(kept, known) {
        // It only says that a game asks who is playing when it says nearly everything. That would be a large
        // file, so RX360 writes the usual part of it down itself.
        plan.need(known, "log_file", Value::Text(NOWHERE.into()));
        plan.need(known, "log_to_stdout", Value::Bool(true));
        plan.need(known, "log_level", Value::Int(3));
        // Without what it would add about sound (2) and graphics (8), as that costs time.
        plan.need(known, "log_mask", Value::Int(2 | 8));
    } else {
        plan.need(known, "log_file", text(&log_file(dir)));
    }
    plan.need(known, "fullscreen", Value::Bool(true));
    // That button belongs to the Guide of RX360, which works over games as well.
    plan.need(known, "guide_button", Value::Bool(false));
    // Left to itself, Xenia numbers the controllers in the order it finds them, which need not be that of Windows.
    if s.xinput {
        plan.need(known, "hid", Value::Text("xinput".into()));
    }
    // Every slot is given, as Xenia would sign in whoever was there the last time. No number is that of nobody.
    if config::PLAYERS.iter().all(|k| known.has(k)) {
        for (key, who) in config::PLAYERS.iter().zip(&s.players) {
            let who = who.as_ref().and_then(|p| Xuid::parse(&p.xuid)).unwrap_or_default();
            plan.need(known, key, Value::Text(who.to_string()));
        }
    } else {
        note!(Warn, "xbox.play", "this Xenia only takes one profile"; game = s.target, signed_in = s.players.iter().flatten().count());
        plan.need(known, config::PLAYERS[0], Value::Text(id.to_string()));
    }
    if s.notices {
        plan.need(known, "show_achievement_notification", Value::Bool(false));
    }
    for (key, value, from, why) in &plan.skipped {
        note!(Info, "xbox.play", "left out a setting"; game = s.target, setting = key, value = value, from = from, why = why);
    }
    for (key, (value, from)) in &plan.set {
        note!(Debug, "xbox.play", "a setting"; game = s.target, setting = key, value = value, from = from);
    }
    note!(Info, "xbox.play", "chose the settings"; game = s.target, title = s.title, page = page.is_some(), from_wiki = plan.from_wiki(), left_out = plan.skipped.len(), optimised = own.optimised.unwrap_or(kept.every.optimised), safer = own.safer, frames = own.frames.map_or("as-is".into(), |f| f.to_string()));
    let mut args = plan.args();
    args.push(s.file.to_string_lossy().into_owned());
    args
}

/// Which player everyone is, as Xenia says in its log. Players can sign in and out during a game.
struct Players {
    log: PathBuf,
    /// How much of it was read.
    read: u64,
    of: HashMap<Xuid, u8>,
}

impl Players {
    /// `slots` is who the game starts with, in case the log says nothing.
    fn new(log: &Path, slots: impl IntoIterator<Item = Option<Xuid>>) -> Self {
        let of = (1..).zip(slots).filter_map(|(n, id)| Some((id?, n))).collect();
        Self { log: log.into(), read: 0, of }
    }

    /// Read what was added to the log.
    fn look(&mut self) {
        let Ok(mut f) = fs::File::open(&self.log) else { return };
        if f.seek(SeekFrom::Start(self.read)).is_err() {
            return;
        }
        let (mut f, mut line) = (BufReader::new(f), vec![]);
        // The last line may not be all there yet.
        while f.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) && line.ends_with(b"\n") {
            self.read += line.len() as u64;
            if let Some((id, slot)) = signed_in(&String::from_utf8_lossy(&line)) {
                self.of.insert(id, slot + 1);
            }
            line.clear();
        }
    }
}

/// "i> 0000A1B4 Loaded Some Name (GUID: E030000012345678) to slot 1"
fn signed_in(line: &str) -> Option<(Xuid, u8)> {
    let (who, slot) = line.trim_end().rsplit_once(") to slot ")?;
    let (name, id) = who.rsplit_once(" (GUID: ")?;
    let slot = slot.parse().ok().filter(|s| *s < 4)?;
    name.contains("> ").then_some((Xuid::parse(id)?, slot))
}

/// The achievements of everyone in one game, whoever plays.
struct Everyone {
    game: u32,
    content: PathBuf,
    all: Vec<(Xuid, gpd::Watch)>,
    players: Players,
}

impl Everyone {
    /// Call this before the game starts.
    fn new(game: u32, content: &Path, players: Players) -> Self {
        let all = profile::ids(content).into_iter().map(|id| (id, gpd::Watch::new(&profile::package(content, id), game))).collect();
        Self { game, content: content.into(), all, players }
    }

    /// What was unlocked since the last look: by whom, which player that is, what, and how far along they are.
    #[allow(clippy::type_complexity)]
    fn look(&mut self) -> Vec<(Xuid, Option<u8>, Vec<Achievement>, (u32, u32))> {
        // Somebody may have made a profile in the meantime.
        for id in profile::ids(&self.content) {
            if self.all.iter().all(|a| a.0 != id) {
                self.all.push((id, gpd::Watch::from_nothing(&profile::package(&self.content, id), self.game)));
            }
        }
        let got: Vec<_> = self.all.iter_mut().filter_map(|(id, w)| w.look().map(|(new, progress)| (*id, new, progress))).collect();
        // After that, so that whoever has something new is known.
        self.players.look();
        let mut got: Vec<_> = got.into_iter().map(|(id, new, progress)| (id, self.players.of.get(&id).copied(), new, progress)).collect();
        got.sort_by_key(|g| g.1.unwrap_or(u8::MAX));
        got
    }
}

/// How often to look for new achievements while a game is played.
const LOOK: Duration = Duration::from_secs(5);

/// Wait until the game is over, or until the user has had enough of it. Meanwhile, pass on how many players it
/// asks for. `look` is called now and then.
fn wait(child: &mut Child, target: &str, asked: &mpsc::Receiver<usize>, asks: impl Fn(usize), mut look: impl FnMut()) -> std::io::Result<ExitStatus> {
    let mut last = Instant::now();
    loop {
        if let Some(s) = child.try_wait()? {
            return Ok(s);
        }
        if last.elapsed() >= LOOK {
            last = Instant::now();
            look();
        }
        if stopped(target) {
            child.kill()?;
        }
        let step = Duration::from_millis(200);
        match asked.recv_timeout(step) {
            Ok(n) => {
                note!(Info, "xbox.signin", "the game asks who is playing"; game = target, players = n);
                // What was pressed for it may have got to the game sooner than to RX360. It has to be known who it was.
                crate::input::look();
                asks(n);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            // It is not listened to, or has said its last.
            Err(mpsc::RecvTimeoutError::Disconnected) => std::thread::sleep(step),
        }
    }
}

/// Play a game, and wait until it is over.
fn play(dir: &Path, kept: &Kept, s: Start, send: &impl Fn(Event) -> bool) -> Result<Event, String> {
    let x = place(dir, kept)?;
    if !s.file.exists() {
        return Err(crate::lang::tr("The file of the game is not there any more.").into_owned());
    }
    let known = xenia::known(&xenia::cache(dir), &x.exe)?;
    let id = Xuid::parse(&s.id.xuid).ok_or("no profile")?;
    // The same person in every Xenia: also in one that was just chosen, or whose folder was emptied.
    for p in s.players.iter().flatten().chain([&s.id]).chain(&s.everyone) {
        let id = Xuid::parse(&p.xuid).ok_or("no profile")?;
        if !profile::exists(&x.content, id) {
            profile::put(&x.content, id, &p.gamertag, p.country)?;
        }
    }
    fs::create_dir_all(&x.storage).map_err(|e| e.to_string())?;
    profile::console::set(&x.storage, s.id.language, s.id.country);
    let args = arguments(dir, kept, &x, &known, &s, id);
    // What it wrote last time says nothing about this time.
    let log = if known.has("log_file") { log_file(dir) } else { x.exe.with_file_name("xenia.log") };
    let _ = fs::remove_file(&log);
    // Someone may have signed out in the meantime.
    if stopped(&s.target) {
        note!(Info, "xbox.play", "ended before Xenia was started"; game = s.target);
        return Ok(Event::Ended { target: s.target, code: None, seconds: 0 });
    }
    note!(Info, "xbox.play", "starting Xenia"; game = s.target, program = x.exe.display(), arguments = config::line(&args));
    let slots: Vec<Option<Xuid>> = if config::PLAYERS.iter().all(|k| known.has(k)) { s.players.iter().map(|p| Xuid::parse(&p.as_ref()?.xuid)).collect() } else { vec![Some(id)] };
    let mut everyone = library::id_of(&s.target).map(|game| Everyone::new(game, &x.content, Players::new(&log, slots)));
    let mut look = || {
        let Some(e) = &mut everyone else { return };
        for (who, player, new, progress) in e.look() {
            note!(Info, "xbox.achievements", "unlocked"; game = s.target, player = player.unwrap_or(0), new = new.len(), unlocked = progress.0, all = progress.1);
            send(Event::Unlocked { game: e.game, player, new: new.into_iter().map(|a| (a.name, a.score)).collect(), who, progress });
        }
    };
    let since = Instant::now();
    let hears = listens(kept, &known);
    signin::begin(&x.content);
    let mut child = crate::platform::run(&x.exe, &args, hears).map_err(|e| e.to_string())?;
    let pid = child.id();
    let ((tell, asked), (done, over)) = (mpsc::channel(), mpsc::channel::<()>());
    if let Some(out) = child.stdout.take() {
        let (content, log) = (x.content.clone(), log.clone());
        std::thread::spawn(move || {
            signin::listen(out, &content, &log, &tell);
            drop(done);
        });
    } else {
        drop((tell, done));
    }
    let code = wait(&mut child, &s.target, &asked, |n| _ = send(Event::Asks(n)), &mut look).map_err(|e| e.to_string())?.code();
    // The end of what it said is still on its way into the log.
    let _ = over.recv_timeout(Duration::from_secs(2));
    // What was unlocked in the last seconds, now that it is known who everyone was.
    look();
    let seconds = since.elapsed().as_secs();
    let errors = errors_in(&log);
    let odd = code != Some(0) || seconds < 20;
    let code_said = code.map_or("none".into(), |c| format!("{:#010x}", c as u32));
    if odd {
        note!(Warn, "xbox.play", "the game ended early or with an error"; game = s.target, process = pid, code = code_said, seconds = seconds, errors = errors.len());
        errors.iter().for_each(|l| note!(Warn, "xenia.log", l));
    } else {
        note!(Info, "xbox.play", "the game ended"; game = s.target, process = pid, code = code_said, seconds = seconds, errors = errors.len());
    }
    Ok(Event::Ended { target: s.target, code, seconds })
}

/// The last things Xenia wrote down that went wrong, for the log of RX360, without repeats.
fn errors_in(log: &Path) -> Vec<String> {
    const TAIL: u64 = 512 << 10;
    let read = || {
        let mut f = fs::File::open(log)?;
        let from = f.metadata()?.len().saturating_sub(TAIL);
        f.seek(SeekFrom::Start(from))?;
        let mut b = vec![];
        f.read_to_end(&mut b)?;
        std::io::Result::Ok(String::from_utf8_lossy(&b).into_owned())
    };
    let text = read().unwrap_or_default();
    let mut seen = std::collections::HashSet::new();
    // "!> 0000A1B4 What went wrong". The number is that of a thread.
    let mut v: Vec<String> = text.lines().rev().filter_map(|l| l.strip_prefix("!>")).map(|l| l.trim().chars().take(400).collect::<String>()).filter(|l| seen.insert(l.get(9..).unwrap_or(l).to_string())).take(12).collect();
    v.reverse();
    v
}

/// The games in these folders: at once what is known of them, then again whenever there is more to show.
/// `send` gets the games and what is known of their settings. Names and settings are looked for whatever the
/// choice about artwork is, as games need them to run well.
pub fn games(site: (&str, &str), dir: &Path, folders: &[PathBuf], send: impl Fn(Vec<Game>, Option<HashMap<String, Read>>) -> bool) -> usize {
    let cache = xenia::cache(dir);
    let mut before = library::before(&cache);
    if folders.is_empty() && before.is_empty() {
        send(vec![], None);
        return 0;
    }
    before.retain(|e| folders.iter().any(|f| e.path.starts_with(f)));
    let (mut names, old) = names::kept(&cache);
    let mut pages = Pages::open(&cache);
    let show = |found: &[Entry], names: &names::Names, pages: &Pages| {
        let (games, wanted) = library::games(found, names, pages);
        let read = games.iter().filter_map(|g| Some((g.target.clone(), pages.read(&g.target)?))).collect();
        (send(games, Some(read)), wanted)
    };
    if !show(&before, &names, &pages).0 {
        return 0;
    }
    let found = library::look(&cache, folders, &before);
    let mut wanted = library::games(&found, &names, &pages).1;
    if found != before {
        wanted = show(&found, &names, &pages).1;
    }
    if found.is_empty() {
        return wanted.len();
    }
    if old && let Some(n) = names::fetch(site.0, &cache) {
        names = n;
        wanted = show(&found, &names, &pages).1;
    }
    if !pages.update(site.1, &wanted).is_empty() {
        show(&found, &names, &pages);
    }
    wanted.len()
}

/// Where names and pages come from.
pub const SITES: (&str, &str) = (names::SITE, wiki::SITE);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        log::tests::said,
        xbox::{
            tests::{dir, server},
            title,
            xenia::tests::github,
        },
    };
    use std::cell::RefCell;

    fn ask(sites: &Sites, d: &Path, kept: &Kept, a: Ask) -> Vec<Event> {
        let all = RefCell::new(vec![]);
        heed(&a);
        run(sites, d, kept, a, |e| {
            all.borrow_mut().push(e);
            true
        });
        all.into_inner()
    }
    fn nowhere() -> Sites {
        Sites { api: "http://127.0.0.1:9".into(), web: "http://127.0.0.1:9".into() }
    }
    fn me() -> Id {
        Id { gamertag: "Tester".into(), country: 103, language: 3, ..Default::default() }
    }

    #[test]
    fn from_nothing_to_a_xenia_with_a_profile() {
        let (d, (sites, _)) = (dir("work"), github("9f27f98", true));
        let mut kept = Kept::default();
        assert_eq!(ask(&sites, &d, &kept, Ask::Look), [Event::Seen(Box::default())]);
        let got = ask(&sites, &d, &kept, Ask::Update { by_hand: true });
        assert_eq!((got.first(), got.last()), (Some(&Event::Loading(100)), Some(&Event::Installed("9f27f98".into()))));
        kept.switch("9f27f98");
        let got = ask(&sites, &d, &kept, Ask::Look);
        assert!(matches!(&got[..], [Event::Seen(s), Event::Known(k)] if s.xenia.is_some() && s.profiles.is_empty() && k.has("vsync")));
        let got = ask(&sites, &d, &kept, Ask::Make { who: "2".into(), id: me() });
        let [Event::Made { who, made: Ok(id) }] = &got[..] else { panic!("{got:?}") };
        assert_eq!(who, "2");
        assert_eq!((id.xuid.len(), id.gamertag.as_str()), (16, "Tester"));
        assert_eq!(ask(&sites, &d, &kept, Ask::Rename { xuid: id.xuid.clone(), gamertag: "Other".into() }), [Event::Renamed { xuid: id.xuid.clone(), renamed: Ok("Other".into()) }]);
        let seen = Seen::of(&d, &kept);
        assert_eq!((seen.profiles[0].id.to_string(), seen.profiles[0].gamertag.as_str()), (id.xuid.clone(), "Other"));
        assert_eq!(ask(&sites, &d, &kept, Ask::Update { by_hand: true }), [Event::Newest("9f27f98".into())]);
        // One that was removed by hand, or by an antivirus, comes back.
        fs::remove_file(&seen.xenia.unwrap().exe).unwrap();
        assert!(matches!(ask(&sites, &d, &kept, Ask::Update { by_hand: true }).last(), Some(Event::Installed(_))));
        assert_eq!(Seen::of(&d, &kept).profiles.len(), 1, "with everyone still there");
        assert!(said().iter().any(|l| l.contains("why=before-update profiles=1")));
        assert!(matches!(&ask(&nowhere(), &d, &kept, Ask::Update { by_hand: false })[..], [Event::NoXenia(_)]));
        assert!(!said().iter().any(|l| l.contains("Tester")), "names are nobody's business");
    }

    /// A program that does as Xenia does, as far as RX360 can tell. It runs on Linux, where these tests do.
    #[cfg(unix)]
    pub(crate) fn pretend(d: &Path, script: &str) -> Kept {
        use std::os::unix::fs::PermissionsExt;
        let exe = d.join("own/xenia_canary.exe");
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        let names = config::names().collect::<Vec<_>>().join("\0");
        fs::write(&exe, format!("#!/bin/sh\n{script}\nexit 0\n\0{names}\0")).unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
        Kept { own: Some(exe), ..Default::default() }
    }

    #[cfg(unix)]
    fn game(d: &Path) -> Start {
        let file = d.join("Some Game.iso");
        fs::write(&file, title::tests::iso(0, "default.xex", &title::tests::xex(0x4D53_07E6, 1, 1))).unwrap();
        let id = Id { xuid: "E0300000ABCDEF01".into(), ..me() };
        Start { title: "Some Game 3".into(), target: "xenia:4D5307E6".into(), file, players: [Some(id.clone()), None, None, None], id, everyone: vec![], xinput: true, notices: true }
    }

    #[cfg(unix)]
    #[test]
    fn a_game_starts_with_the_right_settings_for_the_right_person() {
        let d = dir("work-play");
        let kept = pretend(&d, r#"printf '%s\n' "$@" > "$(dirname "$0")/said.txt""#);
        // A page from the wiki, and a console that has been started before.
        let (site, _) = server(|p| match p {
            "/Home.md" => Some(b"## ![](x) [Some Game 3](https://github.com/A1eNaz/Xenia-Game-Settings/wiki/Some-Game-3)".to_vec()),
            "/Some-Game-3.md" => Some(wiki::tests::PAGE.as_bytes().to_vec()),
            _ => None,
        });
        let s = game(&d);
        Pages::open(&xenia::cache(&d)).update(&site, &[super::super::pages::Wanted::new(&s.target, 0x4D53_07E6, None, &["Some Game 3"])]);
        let got = ask(&nowhere(), &d, &kept, Ask::Start(Box::new(s.clone())));
        assert!(matches!(&got[..], [Event::Ended { code: Some(0), seconds: 0, .. }, Event::Seen(seen), Event::Known(_)] if seen.profiles.len() == 1), "{got:?}");
        let args = fs::read_to_string(d.join("own/said.txt")).unwrap();
        let args: Vec<&str> = args.lines().collect();
        let log = format!("--log_file={NOWHERE}");
        for want in ["--protect_zero=false", "--occlusion_query=fast", "--fullscreen=true", "--guide_button=false", "--show_achievement_notification=false", "--hid=xinput", "--logged_profile_slot_0_xuid=E0300000ABCDEF01", "--logged_profile_slot_1_xuid=0000000000000000", "--log_level=3", "--log_to_stdout=true", &log] {
            assert!(args.contains(&want), "{want}: {args:#?}");
        }
        assert_eq!(args.last().copied(), s.file.to_str());
        assert!(!args.iter().any(|a| a.starts_with("--storage_root")), "the user's own Xenia knows where its things are");
        assert!(args[..args.len() - 1].iter().all(|a| a.starts_with("--")));
        let lines = said();
        assert!(lines.iter().any(|l| l.contains(r#""starting Xenia" game=xenia:4D5307E6"#) && l.contains("--protect_zero=false")));
        assert!(lines.iter().any(|l| l.contains(r#""chose the settings""#) && l.contains("page=true from_wiki=8")), "{lines:#?}");

        // Without listening to it, it writes everything down itself.
        ask(&nowhere(), &d, &Kept { ask: false, ..kept.clone() }, Ask::Start(Box::new(s.clone())));
        let args = fs::read_to_string(d.join("own/said.txt")).unwrap();
        assert!(args.contains(&format!("--log_file={}\n", log_file(&d).display())) && !args.contains("log_level"));

        // RX360's own keeps everything in one place, whichever version it is.
        let exe = kept.own.clone().unwrap();
        fs::create_dir_all(d.join("xenia/builds/abc")).unwrap();
        fs::rename(&exe, d.join("xenia/builds/abc/xenia_canary.exe")).unwrap();
        let mut kept = Kept::default();
        kept.switch("abc");
        kept.every.optimised = false;
        ask(&nowhere(), &d, &kept, Ask::Start(Box::new(s)));
        let args = fs::read_to_string(d.join("xenia/builds/abc/said.txt")).unwrap();
        assert!(args.contains(&format!("--storage_root={}\n", d.join("xenia/data").display())) && !args.contains("protect_zero"));
        assert!(profile::exists(&d.join("xenia/data/content"), Xuid::parse("E0300000ABCDEF01").unwrap()), "the same profile as in the other one");
    }

    #[cfg(unix)]
    #[test]
    fn what_is_unlocked_in_a_game_is_told_with_the_player_it_was() {
        use crate::xbox::gpd::tests::{gpd, one};
        let d = dir("work-unlocked");
        let log = log_file(&d);
        // The game unlocks what is in `after` for each profile there. Bob signs in as the third player while it runs.
        let script = format!(
            r#"cd "$(dirname "$0")"; printf '%s\n' "$@" > said.txt; [ -d after ] || exit 0
printf 'i> 00000001 Loaded Ann (GUID: E0300000ABCDEF01) to slot 0\ni> 00000001 Loaded Bob (GUID: E0300000ABCDEF02) to slot 1\ni> 00000001 Loaded Bob (GUID: E0300000ABCDEF02) to slot 2\n' > '{}'
for f in after/*; do cp "$f" "content/${{f#after/}}/FFFE07D1/00010000/${{f#after/}}/4D5307E6.gpd"; done"#,
            log.display()
        );
        let kept = pretend(&d, &script);
        fs::create_dir_all(log.parent().unwrap()).unwrap();
        let s = game(&d);
        let content = place(&d, &kept).unwrap().content;
        let (ann, bob, eve) = (Xuid(0xE030_0000_ABCD_EF01), Xuid(0xE030_0000_ABCD_EF02), Xuid(0xE030_0000_ABCD_EF03));
        let file = |marathon: u32| gpd(&[one(1, 1, 5, 0x2_000B, None, ["Landfall", "", ""]), one(2, 2, 20, marathon, None, ["Marathon", "", ""])]);
        fs::create_dir_all(d.join("own/after")).unwrap();
        for (id, name) in [(ann, "Ann"), (bob, "Bob"), (eve, "Eve")] {
            profile::put(&content, id, name, 103).unwrap();
            fs::write(profile::package(&content, id).join("4D5307E6.gpd"), file(0xB)).unwrap();
            fs::write(d.join("own/after").join(id.to_string()), file(if id == eve { 0xB } else { 0x2_000B })).unwrap();
        }
        let got = ask(&nowhere(), &d, &kept, Ask::Start(Box::new(s)));
        let [Event::Unlocked { game: 0x4D53_07E6, who: Xuid(0xE030_0000_ABCD_EF01), player: Some(1), new: a, progress: (2, 2) }, Event::Unlocked { who: Xuid(0xE030_0000_ABCD_EF02), player: Some(3), new: b, progress: (2, 2), .. }, Event::Ended { .. }, ..] = &got[..] else { panic!("{got:?}") };
        assert!(a == b && a[..] == [("Marathon".into(), Some(20))], "each has it for themselves: {got:?}");
    }

    #[test]
    fn the_log_says_who_is_which_player() {
        let at = |l: &str| signed_in(l).map(|(id, s)| (id.to_string(), s));
        assert_eq!(at("i> 0000A1B4 Loaded Some (GUID: x) to slot 9 (GUID: E0300000ABCDEF02) to slot 3\r\n"), Some(("E0300000ABCDEF02".into(), 3)));
        assert_eq!(at("i> 0000A1B4 Loaded Bob (GUID: E0300000ABCDEF02) to slot 7"), None);
        assert_eq!(at("!> 0000A1B4 Cannot login account"), None);
        // It is read bit by bit, and never half a line.
        let f = dir("work-log").join("xenia.log");
        let mut p = Players::new(&f, [Some(Xuid(0xE030_0000_ABCD_EF01))]);
        p.look();
        for (add, player) in [("i> 1 Loaded B (GUID: E0300000ABCDEF02) to sl", None), ("ot 1\ni> 1 x\n", Some(2)), ("i> 1 Loaded B (GUID: E0300000ABCDEF02) to slot 3\n", Some(4))] {
            fs::write(&f, fs::read_to_string(&f).unwrap_or_default() + add).unwrap();
            p.look();
            assert_eq!(p.of.get(&Xuid(0xE030_0000_ABCD_EF02)).copied(), player, "{add}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn everyone_is_signed_in_on_the_slot_of_their_controller() {
        let d = dir("work-players");
        let kept = pretend(&d, r#"printf '%s\n' "$@" > "$(dirname "$0")/said.txt""#);
        let slots = |kept: &Kept, s: &Start| {
            ask(&nowhere(), &d, kept, Ask::Start(Box::new(s.clone())));
            let all = fs::read_to_string(d.join("own/said.txt")).unwrap();
            let of = |start: &str| all.lines().filter(|l| l.starts_with(start)).map(|l| l["--".len()..].to_string()).collect::<Vec<_>>();
            (of("--logged_profile_slot_"), of("--hid"))
        };
        // Ann starts it on controller 2, and Ben is on controller 4.
        let ben = Id { xuid: "E0300000ABCDEF02".into(), gamertag: "Ben".into(), ..me() };
        let mut s = game(&d);
        s.players = [None, Some(s.id.clone()), None, Some(ben)];
        let all = ["0000000000000000", "E0300000ABCDEF01", "0000000000000000", "E0300000ABCDEF02"];
        let want: Vec<String> = all.iter().enumerate().map(|(i, x)| format!("logged_profile_slot_{i}_xuid={x}")).collect();
        assert_eq!(slots(&kept, &s), (want, vec!["hid=xinput".to_string()]));
        let there = profile::list(&d.join("own/content"));
        assert_eq!(there.iter().map(|f| f.gamertag.as_str()).collect::<Vec<_>>(), ["Ben", "Tester"], "both have a profile in it");
        // Without a controller that Windows knows, Xenia looks for others by itself.
        s.xinput = false;
        assert!(slots(&kept, &s).1.is_empty());
        // One that is too old for that has whoever starts the game.
        let exe = kept.own.clone().unwrap();
        let old = fs::read_to_string(&exe).unwrap().replace("logged_profile_slot_3_xuid", "x");
        fs::write(&exe, old).unwrap();
        assert_eq!(slots(&kept, &s).0, ["logged_profile_slot_0_xuid=E0300000ABCDEF01"]);
    }

    #[cfg(unix)]
    #[test]
    fn what_went_wrong_in_xenia_ends_up_in_the_log() {
        let d = dir("work-crash");
        let log = log_file(&d);
        let script = format!("cat > '{}' <<END\ni> 00000001 Starting\n!> 0000A1B4 Failed to launch target\n!> 0000A1B5 Failed to launch target\n!> 0000A1B4 No module\nEND\nexit 57", log.display());
        fs::create_dir_all(log.parent().unwrap()).unwrap();
        fs::write(&log, "!> 00000001 From another time").unwrap();
        // It writes this down itself.
        let kept = Kept { ask: false, ..pretend(&d, &script) };
        let got = ask(&nowhere(), &d, &kept, Ask::Start(Box::new(game(&d))));
        assert!(matches!(&got[0], Event::Ended { code: Some(57), .. }));
        let lines = said();
        assert!(lines.iter().any(|l| l.contains("the game ended early or with an error") && l.contains("code=0x00000039") && l.contains("errors=2")), "{lines:#?}");
        let from: Vec<&String> = lines.iter().filter(|l| l.contains("WARN  xenia.log")).collect();
        assert!(from.len() == 2 && from[0].contains("Failed to launch target") && from[1].contains("No module"), "{from:?}");
        // The game is gone, or everything is.
        let mut s = game(&d);
        s.file = d.join("gone.iso");
        assert!(matches!(&ask(&nowhere(), &d, &kept, Ask::Start(Box::new(s)))[0], Event::NotStarted { why, .. } if why.contains("not there")));
        assert!(matches!(&ask(&nowhere(), &d, &Kept::default(), Ask::Start(Box::new(game(&d))))[0], Event::NotStarted { why, .. } if why.contains("Xenia")));
    }

    /// The game asks for someone, and gets them, in the words of the real one.
    #[cfg(unix)]
    #[test]
    fn a_game_that_asks_who_is_playing_is_heard() {
        let d = dir("work-asks");
        let script = "cat <<END\ni> 00000001 Starting\nd> F8000008 XamShowSigninUI(00000002, 00000000)\nd> F8000008 XamShowSigninUI(00000002, 00000000)\ni> 00000002 Playing\nEND\nsleep 0.5";
        let kept = pretend(&d, script);
        let got = ask(&nowhere(), &d, &kept, Ask::Start(Box::new(game(&d))));
        assert!(matches!(&got[..], [Event::Asks(2), Event::Ended { code: Some(0), .. }, ..]), "{got:?}");
        assert_eq!(fs::read_to_string(log_file(&d)).unwrap(), "i> 00000001 Starting\ni> 00000002 Playing\n");
        // Its window cannot be reached from here.
        let a = Answers { target: game(&d).target, window: 1, wanted: 1, slot: 0, picks: vec![] };
        let got = ask(&nowhere(), &d, &kept, Ask::Answer(Box::new(a)));
        assert!(matches!(&got[..], [Event::Answered { now: Err(_), .. }]), "{got:?}");
    }

    /// A real Xenia is answered. `RX360_REAL` is a folder with `xenia\builds\real` and `game.xex`, which asks for
    /// as many players as `RX360_WHO` has: each the slot and the number of a profile, or a new name, as in
    /// `0=E030000012EEC33D,1=Dora`.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn a_real_xenia_is_answered() {
        let d = PathBuf::from(std::env::var("RX360_REAL").unwrap());
        let who = std::env::var("RX360_WHO").unwrap();
        let picks: Vec<Pick> = who.split(',').filter_map(|w| w.split_once('=')).map(|(slot, w)| {
            let id = if Xuid::parse(w).is_some() { Id { xuid: w.into(), ..me() } } else { Id { gamertag: w.into(), ..me() } };
            Pick { slot: slot.parse().unwrap(), who: w.into(), id }
        }).collect();
        let mut kept = Kept::default();
        kept.switch("real");
        kept.every.graphics = config::Graphics::Vulkan;
        let id = Id { xuid: "E030000012EEC33D".into(), ..me() };
        let target = "xenia:4D5307E6".to_string();
        let s = Start { title: "Game".into(), target: target.clone(), file: d.join("game.xex"), players: [Some(id.clone()), None, None, None], id, everyone: vec![], xinput: false, notices: true };
        let (tx, rx) = mpsc::channel();
        let (k, d2) = (kept.clone(), d.clone());
        let playing = std::thread::spawn(move || run(&nowhere(), &d2, &k, Ask::Start(Box::new(s)), &|e| tx.send(e).is_ok()));
        let wanted = loop {
            match rx.recv_timeout(Duration::from_secs(60)).unwrap() {
                Event::Asks(n) => break n,
                Event::Ended { code, .. } => panic!("it ended: {code:?}"),
                _ => {}
            }
        };
        let since = Instant::now();
        let window = loop {
            let all = crate::recall::now().windows;
            match all.iter().find(|w| Path::new(&w.program).starts_with(&d)) {
                Some(w) => break w.window,
                None => assert!(since.elapsed().as_secs() < 10, "no window of it among {all:?}"),
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        let since = Instant::now();
        let got = ask(&nowhere(), &d, &kept, Ask::Answer(Box::new(Answers { target: target.clone(), window, wanted, slot: 0, picks: picks.clone() })));
        println!("{wanted} players, {:?}: {got:#?}", since.elapsed());
        ask(&nowhere(), &d, &kept, Ask::Stop(target));
        playing.join().unwrap();
        let [Event::Answered { now: Ok(now), .. }] = &got[..] else { panic!("not answered") };
        assert_eq!(now.iter().map(|p| (p.slot, &p.who)).collect::<Vec<_>>(), picks.iter().map(|p| (p.slot, &p.who)).collect::<Vec<_>>());
        println!("{}", fs::read_to_string(log_file(&d)).unwrap().lines().filter(|l| l.contains("to slot")).collect::<Vec<_>>().join("\n"));
    }

    /// Someone signs out while the game is still being got ready.
    #[cfg(unix)]
    #[test]
    fn a_game_that_is_ended_before_it_starts_does_not_start() {
        let d = dir("work-early");
        let kept = pretend(&d, r#"touch "$(dirname "$0")/ran"; exec sleep 5"#);
        let mut s = game(&d);
        s.target = "xenia:4D5307E8".into();
        let (start, stop) = (Ask::Start(Box::new(s.clone())), Ask::Stop(s.target.clone()));
        // Both are given, in this order, before the first has got anywhere.
        heed(&start);
        heed(&stop);
        let got = std::sync::Mutex::new(vec![]);
        let send = |e| {
            got.lock().unwrap().push(e);
            true
        };
        run(&nowhere(), &d, &kept, stop, &send);
        run(&nowhere(), &d, &kept, start.clone(), &send);
        assert!(matches!(&got.lock().unwrap()[0], Event::Ended { code: None, seconds: 0, .. }));
        assert!(!d.join("own/ran").exists());
        // The next time it is wanted again.
        heed(&start);
        assert!(!stopped(&s.target));
    }

    #[cfg(unix)]
    #[test]
    fn a_xenia_that_hangs_can_be_ended() {
        let d = dir("work-hang");
        let kept = pretend(&d, "exec sleep 60");
        let mut s = game(&d);
        s.target = "xenia:4D5307E7".into();
        let (k, d2, t) = (kept.clone(), d.clone(), s.target.clone());
        let playing = std::thread::spawn(move || ask(&nowhere(), &d2, &k, Ask::Start(Box::new(s))));
        let since = Instant::now();
        while !playing.is_finished() && since.elapsed().as_secs() < 20 {
            std::thread::sleep(Duration::from_millis(100));
            assert!(ask(&nowhere(), &d, &kept, Ask::Stop(t.clone())).is_empty());
        }
        assert!(matches!(&playing.join().unwrap()[0], Event::Ended { code: None, .. }));
    }

    #[test]
    fn games_show_at_once_and_get_better_as_more_is_known() {
        let d = dir("work-games");
        let g = d.join("Games");
        fs::create_dir_all(&g).unwrap();
        fs::write(g.join("sg3 [EU].iso"), title::tests::iso(0, "default.xex", &title::tests::xex(0x4D53_07E6, 1, 1))).unwrap();
        let (site, asked) = server(|p| match p {
            "/games.json" => Some(names::tests::LIST.as_bytes().to_vec()),
            "/Home.md" => Some(b"## ![](x) [Some Game 3](https://github.com/A1eNaz/Xenia-Game-Settings/wiki/Some-Game-3)".to_vec()),
            "/Some-Game-3.md" => Some(wiki::tests::PAGE.as_bytes().to_vec()),
            _ => None,
        });
        let see = |folders: &[PathBuf]| {
            let all = RefCell::new(vec![]);
            let n = games((&site, &site), &d, folders, |g, p| {
                all.borrow_mut().push((g.iter().map(|g| g.title.clone()).collect::<Vec<_>>(), p.map_or(0, |p| p.len())));
                true
            });
            (n, all.into_inner())
        };
        let one = |t: &str| vec![t.to_string()];
        assert_eq!(see(&[]), (0, vec![(vec![], 0)]), "nobody is asked anything without a folder with games");
        assert!(asked.lock().unwrap().is_empty());
        assert_eq!(see(std::slice::from_ref(&g)), (1, vec![(vec![], 0), (one("sg3"), 0), (one("Some Game 3"), 0), (one("Some Game 3"), 1)]));
        asked.lock().unwrap().clear();
        assert_eq!(see(std::slice::from_ref(&g)), (1, vec![(one("Some Game 3"), 1)]), "the next time it is all there");
        assert!(asked.lock().unwrap().is_empty());
        assert_eq!(see(&[]), (0, vec![(vec![], 0), ]), "and gone with its folder");
    }
}
