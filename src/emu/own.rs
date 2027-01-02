//! The emulators. After a yes RX360 gets one from the page it is published on. Or it opens that page, finds the program
//! once the user has unpacked it, and asks whether to use it. It never gets a newer one by itself.
use crate::{
    emu::get::{self, Release},
    lists::{Answer, File, Question},
    note,
    state::{Effect, State, What},
    t,
};
use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

pub struct Program {
    pub name: &'static str,
    /// What its file is called.
    pub file: &'static str,
    /// Where the people who make it publish it.
    pub page: &'static str,
    /// Where the log says things about it.
    pub area: &'static str,
    /// Its file there.
    pub on_github: get::Program,
    /// Whether RX360 can use this one.
    pub good: fn(&Path) -> bool,
}

/// Which of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Console {
    Xbox,
    Ps2,
    Ps3,
}

pub const ALL: [Console; 3] = [Console::Xbox, Console::Ps2, Console::Ps3];

impl Console {
    pub fn program(self) -> &'static Program {
        match self {
            Self::Xbox => &crate::xbox::xenia::XENIA,
            Self::Ps2 => &crate::ps2::pcsx2::PCSX2,
            Self::Ps3 => &crate::ps3::rpcs3::RPCS3,
        }
    }

    fn file(self) -> File {
        match self {
            Self::Xbox => File::Xenia,
            Self::Ps2 => File::Pcsx2,
            Self::Ps3 => File::Rpcs3,
        }
    }

    fn ask(self, a: Ask) -> Effect {
        match self {
            Self::Xbox => Effect::Xbox(crate::xbox::work::Ask::Own(a)),
            Self::Ps2 => Effect::Ps2(crate::ps2::work::Ask::Own(a)),
            Self::Ps3 => Effect::Ps3(crate::ps3::work::Ask::Own(a)),
        }
    }
}

/// What the answers to the questions about them do.
#[derive(Clone, Debug, PartialEq)]
pub enum Way {
    /// Download and unpack the newest one.
    Install,
    /// Open its download page.
    Page,
    Choose,
    NotNow,
    Take(PathBuf),
    /// Play with its own settings and saved games.
    Own(PathBuf),
    /// Play with those of RX360.
    Ours(PathBuf),
}

/// The slow parts.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Look where people unpack and install things.
    Seek,
    /// Get the newest one, and use it with the settings and saved games of RX360.
    Install,
    /// Use this one, with the settings and saved games of RX360. `sure`: also if it has some of its own.
    Take { exe: PathBuf, sure: bool },
}

#[derive(Debug, PartialEq)]
pub enum Event {
    /// One that is not in use yet.
    Sought(Option<PathBuf>),
    /// It has saved games of its own.
    HasOwn(PathBuf),
    /// So much of the download is here, in hundredths.
    Loading(u8),
    /// The one that is used already is the newest.
    Newest,
    /// It was not got, and why.
    Failed(String),
    /// It can be used. This is what `build` is from now on.
    Ready(String),
    /// It cannot, and why.
    Not(String),
}

/// How far the user is with getting one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hunt {
    looking: bool,
    /// They are waiting for what comes of it.
    ask: bool,
    /// They went to the download page. What is new when they come back is offered.
    page_open: bool,
    taking: bool,
    /// It is being installed, and so much of it is here, in hundredths.
    pub getting: Option<u8>,
    /// The one being chosen keeps its own settings and saved games.
    pub as_it_is: bool,
    /// It has just come, so what else is missing is asked for now.
    pub fresh: bool,
}

impl Hunt {
    pub fn busy(&self) -> bool {
        self.looking && self.ask || self.taking || self.getting.is_some()
    }
}

/// Where a version is. Its name is that of a folder in `builds`, or the whole path of a program elsewhere.
pub fn place(builds: &Path, build: &str, file: &str) -> PathBuf {
    if Path::new(build).is_absolute() { build.into() } else { builds.join(build).join(file) }
}

/// The name of a version for a program, which is its path unless it is one of those in `builds`.
pub fn build(builds: &Path, exe: &Path) -> Result<String, String> {
    let inside = exe.strip_prefix(builds).ok().and_then(|p| p.iter().next()).and_then(|n| n.to_str());
    inside.or(exe.to_str()).map(String::from).ok_or_else(|| exe.display().to_string())
}

/// What a copy of the user's program is called, before its number.
pub const COPY: &str = "copy-";

/// The version, if that is known, as it is of those an older RX360 has downloaded.
pub fn version(build: &str) -> Option<&str> {
    (!Path::new(build).is_absolute() && !build.starts_with(COPY)).then_some(build)
}

/// The same for the screen.
pub fn shown(build: Option<&str>) -> String {
    build.map_or(String::new(), |b| version(b).map_or_else(|| t!("Ready"), String::from))
}

/// What the row in the settings says of it. `ours`: whether RX360 keeps the settings and saved games, if there is one.
pub fn state(h: &Hunt, ours: Option<bool>, build: Option<&str>) -> String {
    match ours {
        _ if h.getting.is_some() => format!("{} %", h.getting.unwrap_or_default()),
        _ if h.busy() => t!("One moment"),
        None => t!("Not here yet"),
        Some(false) => t!("My own"),
        Some(true) => shown(build),
    }
}

/// Where a program could have been unpacked or installed, and how many folders deep to look.
fn places() -> Vec<(PathBuf, usize)> {
    let of = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let mut all: Vec<(PathBuf, usize)> = crate::ps3::sony::downloads().map(|d| (d, 3)).into_iter().collect();
    if let Some(home) = of("USERPROFILE") {
        all.extend(["Desktop", "Documents", r"OneDrive\Desktop", r"OneDrive\Documents", "Games", "Emulators"].map(|n| (home.join(n), 2)));
    }
    all.extend(of("LOCALAPPDATA").map(|d| (d.join("Programs"), 2)));
    all.extend(of("ProgramFiles").map(|d| (d, 1)));
    if let Some(drive) = of("SystemDrive") {
        let root = PathBuf::from(format!("{}\\", drive.display()));
        all.extend([(root.join("Games"), 2), (root.join("Emulators"), 2), (root, 1)]);
    }
    all
}

/// So many folders are looked into at most.
const MOST: usize = 4000;

/// The files of this name in these places, the newest first. Only names are looked at.
fn search(places: &[(PathBuf, usize)], file: &str) -> Vec<PathBuf> {
    let mut left = MOST;
    let mut all: Vec<(SystemTime, PathBuf)> = vec![];
    let mut next: std::collections::VecDeque<(PathBuf, usize)> = places.iter().cloned().collect();
    while let Some((folder, deep)) = next.pop_front() {
        if left == 0 {
            break;
        }
        left -= 1;
        for e in fs::read_dir(&folder).into_iter().flatten().flatten() {
            let Ok(kind) = e.file_type() else { continue };
            if kind.is_dir() && deep > 0 {
                next.push_back((e.path(), deep - 1));
            } else if kind.is_file() && e.file_name().to_str().is_some_and(|n| n.eq_ignore_ascii_case(file)) && !all.iter().any(|a| a.1 == e.path()) {
                all.push((e.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH), e.path()));
            }
        }
    }
    all.sort_by(|a, b| b.0.cmp(&a.0));
    all.into_iter().map(|a| a.1).collect()
}

/// Do what was asked. `in_use`: this one is the one that is used already. `has_own`: it has saved games of its own. `take`
/// makes it the one to use, and says what its `build` is.
pub fn work(p: &Program, ask: Ask, in_use: impl Fn(&Path) -> bool, has_own: impl Fn(&Path) -> bool, take: impl FnOnce(&Path) -> Result<String, String>) -> Event {
    match ask {
        Ask::Seek => {
            let all = search(&places(), p.file);
            let found = all.iter().find(|f| (p.good)(f));
            note!(Info, p.area, "looked for the program on this PC"; of_that_name = all.len(), newest = found.map_or("none".into(), |f| f.display().to_string()));
            Event::Sought(found.filter(|f| !in_use(f)).cloned())
        }
        // See install.
        Ask::Install => Event::Failed(String::new()),
        Ask::Take { exe, .. } if !(p.good)(&exe) => {
            note!(Warn, p.area, "that is no program that RX360 can use"; program = exe.display());
            Event::Not(t!("That is no {} that RX360 can use", p.name))
        }
        Ask::Take { exe, sure: false } if has_own(&exe) => Event::HasOwn(exe),
        Ask::Take { exe, .. } => match take(&exe) {
            Ok(build) => {
                note!(Info, p.area, "this program is used from now on"; program = exe.display(), build = build);
                Event::Ready(build)
            }
            Err(why) => {
                note!(Error, p.area, "the program cannot be used"; program = exe.display(), why = why);
                Event::Not(t!("{} cannot be used: {}", p.name, why))
            }
        },
    }
}

/// Get the newest one and put it in `builds`, unless it is there. `here` is the one in use. `back_up` copies the saved games
/// first, and `ready` puts in the folder what it needs there.
pub fn install(p: &Program, builds: &Path, here: Option<&str>, newest: Result<Release, String>, back_up: impl FnOnce() -> Result<(), String>, ready: impl Fn(&Path) -> std::io::Result<()>, progress: impl Fn(u8)) -> Event {
    let go = || {
        let r = newest?;
        let (new, at) = (builds.join(format!("{}.new", r.tag)), builds.join(&r.tag));
        let there = (p.good)(&at.join(p.file));
        note!(Info, p.area, "looked for the newest version"; newest = r.tag, here = here.unwrap_or("none"), there = there);
        if there {
            return Ok(if here == Some(&r.tag) { Event::Newest } else { Event::Ready(r.tag) });
        }
        let archive = get::download(&p.on_github, &r, get::in_hundred(progress))?;
        back_up()?;
        let words = |e: std::io::Error| e.to_string();
        let _ = fs::remove_dir_all(&new);
        let unpacked = || {
            fs::create_dir_all(&new).map_err(words)?;
            let files = get::unpack(&archive, &new)?;
            let exe = new.join(p.file);
            if !exe.is_file() {
                return Err(t!("It is gone again. Microsoft Defender may have blocked it."));
            }
            if !(p.good)(&exe) {
                return Err(t!("That is no {} that RX360 can use", p.name));
            }
            ready(&new).map_err(words)?;
            if at.exists() {
                fs::remove_dir_all(&at).map_err(words)?;
            }
            fs::rename(&new, &at).map_err(words)?;
            note!(Info, p.area, "unpacked the newest version"; version = r.tag, files = files);
            Ok(())
        };
        unpacked().inspect_err(|_| drop(fs::remove_dir_all(&new)))?;
        Ok(Event::Ready(r.tag))
    };
    go().unwrap_or_else(|why: String| {
        note!(Error, p.area, "it was not installed"; why = why);
        Event::Failed(why)
    })
}

/// A path that fits into a question.
fn short(p: &Path) -> String {
    let all: Vec<char> = p.to_string_lossy().chars().collect();
    if all.len() <= 60 {
        return all.into_iter().collect();
    }
    format!("{}…{}", all[..20].iter().collect::<String>(), all[all.len() - 38..].iter().collect::<String>())
}

impl State {
    fn hunt(&mut self, c: Console) -> &mut Hunt {
        match c {
            Console::Xbox => &mut self.xbox.hunt,
            Console::Ps2 => &mut self.ps2.hunt,
            Console::Ps3 => &mut self.ps3.hunt,
        }
    }

    /// The game that waits for it is not started after all.
    fn let_it_be(&mut self, c: Console) {
        match c {
            Console::Xbox => self.xbox.next = None,
            Console::Ps2 => self.ps2.next = None,
            Console::Ps3 => self.ps3.next = None,
        }
    }

    fn ask_emulator(&mut self, c: Console, title: String, text: String, ways: Vec<(&'static str, Way)>, now: f64) {
        let answers = ways.into_iter().map(|(label, way)| (label, Answer::Emulator(c, way))).collect();
        self.question = Some(Question { title, text, answers, sel: 0, opened: now });
    }

    /// There is none. Perhaps it is on this PC already, and otherwise the user is told where to get it.
    pub(crate) fn need_emulator(&mut self, c: Console, now: f64) {
        if self.hunt(c).getting.is_some() {
            return self.say_getting(c, now);
        }
        self.hunt(c).ask = true;
        self.say("One moment", now);
        self.seek_emulator(c);
    }

    fn say_getting(&mut self, c: Console, now: f64) {
        let n = self.hunt(c).getting.unwrap_or_default();
        self.say(t!("Getting {}, {}%", c.program().name, n), now);
    }

    fn seek_emulator(&mut self, c: Console) {
        let h = self.hunt(c);
        if !h.taking && h.getting.is_none() && !std::mem::replace(&mut h.looking, true) {
            self.fx.push(c.ask(Ask::Seek));
        }
    }

    /// The row in the settings, while there is one that RX360 keeps the saved games for.
    pub(crate) fn another_emulator(&mut self, c: Console, now: f64) {
        if self.hunt(c).getting.is_some() {
            return self.say_getting(c, now);
        }
        if self.hunt(c).busy() {
            return self.say("One moment", now);
        }
        self.ask_emulator(
            c,
            t!("Another version of {}?", c.program().name),
            t!("You can go back to the one you have. RX360 can install the newest one for you, but is not signed, so Microsoft Defender may show an alert or block it."),
            vec![("Install it for me", Way::Install), ("Open the download page", Way::Page), ("Use one I have", Way::Choose), ("Leave it", Way::NotNow)],
            now,
        );
    }

    /// The dashboard is in front again. Whoever was on a download page may have got something there.
    pub fn back_from_page(&mut self) {
        if self.away {
            return;
        }
        for c in ALL {
            let plays = [&self.xbox.running, &self.ps2.running, &self.ps3.running].iter().any(|r| r.is_some());
            if self.hunt(c).page_open && !plays {
                self.seek_emulator(c);
            }
        }
    }

    /// The user chose a file. `good` is whether it can be used, and only counts for one that is used as it is.
    pub fn chose_emulator(&mut self, c: Console, exe: PathBuf, good: bool, now: f64) {
        if !std::mem::take(&mut self.hunt(c).as_it_is) {
            return self.take_emulator(c, exe, false);
        }
        self.own_emulator(c, exe, good, now);
    }

    pub(crate) fn take_emulator(&mut self, c: Console, exe: PathBuf, sure: bool) {
        self.hunt(c).taking = true;
        self.fx.push(c.ask(Ask::Take { exe, sure }));
    }

    fn own_emulator(&mut self, c: Console, exe: PathBuf, good: bool, now: f64) {
        self.hunt(c).page_open = false;
        match c {
            Console::Xbox => self.own_xenia(exe, good, now),
            Console::Ps2 => self.own_pcsx2(exe, good, now),
            Console::Ps3 => self.own_rpcs3(exe, good, now),
        }
    }

    pub(crate) fn answer_emulator(&mut self, c: Console, way: Way, now: f64) {
        match way {
            Way::Install => {
                let h = self.hunt(c);
                if h.getting.is_none() && !h.taking {
                    (h.getting, h.page_open) = (Some(0), false);
                    self.fx.push(c.ask(Ask::Install));
                }
                self.say_getting(c, now);
            }
            Way::Page => {
                self.hunt(c).page_open = true;
                self.fx.push(Effect::Open { target: c.program().page.into(), args: String::new(), what: What::Link });
                self.say("Come back here when it is unpacked", now);
            }
            Way::Choose => {
                self.hunt(c).as_it_is = false;
                self.fx.push(Effect::Choose(c.file()));
            }
            Way::NotNow => {
                self.hunt(c).page_open = false;
                self.let_it_be(c);
            }
            Way::Take(exe) => self.take_emulator(c, exe, false),
            Way::Ours(exe) => self.take_emulator(c, exe, true),
            Way::Own(exe) => self.own_emulator(c, exe, true, now),
        }
    }

    pub(crate) fn emulator_event(&mut self, c: Console, e: Event, now: f64) {
        let name = c.program().name;
        let guide = self.guide.as_ref().is_some_and(|g| g.closing.is_none());
        let free = !self.away && !guide && self.question.is_none() && self.live.starting.is_none();
        match e {
            Event::Sought(found) => {
                self.hunt(c).looking = false;
                let ask = std::mem::take(&mut self.hunt(c).ask);
                if !free {
                    if ask {
                        self.let_it_be(c);
                    }
                    return;
                }
                if let Some(exe) = found {
                    self.hunt(c).page_open = false;
                    self.ask_emulator(
                        c,
                        t!("Use this {}?", name),
                        t!("It was found here: {}. RX360 plays with it, and keeps the settings and saved games itself.", short(exe.parent().unwrap_or(&exe))),
                        vec![("Use it", Way::Take(exe)), ("Choose another one", Way::Choose), ("Not now", Way::NotNow)],
                        now,
                    );
                } else if ask {
                    self.ask_emulator(
                        c,
                        t!("{} is missing", name),
                        t!("These games need {}, a free program by other people. RX360 can install it for you, but is not signed, so Microsoft Defender may show an alert or block it.", name),
                        vec![("Install it for me", Way::Install), ("Open the download page", Way::Page), ("Use one I have", Way::Choose), ("Not now", Way::NotNow)],
                        now,
                    );
                }
            }
            Event::HasOwn(exe) => {
                self.hunt(c).taking = false;
                if !free {
                    return self.let_it_be(c);
                }
                self.ask_emulator(
                    c,
                    t!("Which saved games?"),
                    t!("This {} has saved games of its own. RX360 can play with those, or keep its own for everyone who has a profile here. Nothing is deleted.", name),
                    vec![("Use its own", Way::Own(exe.clone())), ("Use RX360's", Way::Ours(exe)), ("Not now", Way::NotNow)],
                    now,
                );
            }
            Event::Loading(n) => self.hunt(c).getting = Some(n),
            Event::Newest => {
                self.hunt(c).getting = None;
                self.say(t!("{} is up to date", name), now);
            }
            Event::Failed(why) => {
                self.hunt(c).getting = None;
                self.let_it_be(c);
                self.say(t!("{} was not installed: {}", name, why), now);
            }
            Event::Ready(build) => {
                *self.hunt(c) = Hunt { fresh: true, ..Default::default() };
                match c {
                    Console::Xbox => self.xenia_ready(&build),
                    Console::Ps2 => self.pcsx2_ready(&build),
                    Console::Ps3 => self.rpcs3_ready(&build),
                }
                self.say(t!("{} is ready", name), now);
            }
            Event::Not(why) => {
                self.hunt(c).taking = false;
                self.let_it_be(c);
                self.say(why, now);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xbox::tests::dir;

    #[test]
    fn the_newest_one_is_found_wherever_it_was_unpacked() {
        let d = dir("own");
        let put = |at: &str, seconds: u64| {
            let f = d.join(at);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            let file = fs::File::create(&f).unwrap();
            file.set_modified(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(seconds)).unwrap();
            f
        };
        let (old, new) = (put("a/b.exe", 5), put("x/y/B.EXE", 9));
        put("x/y/z/b.exe", 20);
        put("a/c.exe", 30);
        fs::create_dir_all(d.join("b.exe")).unwrap();
        assert_eq!(search(&[(d.clone(), 2), (d.join("a"), 0), (d.join("none"), 2)], "b.exe"), [new, old.clone()]);
        assert_eq!(search(&[(d.join("a"), 0)], "b.exe"), [old]);
    }

    #[test]
    fn a_build_is_a_folder_of_rx360_or_a_path() {
        let d = dir("own-build");
        let (inside, outside) = (d.join("v1/x.exe"), std::env::temp_dir().join("x.exe"));
        assert_eq!(build(&d, &inside).unwrap(), "v1");
        assert_eq!(place(&d, "v1", "x.exe"), inside);
        let b = build(&d, &outside).unwrap();
        assert_eq!(place(&d, &b, "y.exe"), outside);
        assert_eq!((version("v1"), version(&b), version("copy-1")), (Some("v1"), None, None));
    }

    /// A server with one file, and the release that it is in.
    fn published(tag: &str, file: &'static [u8]) -> Release {
        let (base, _) = crate::xbox::tests::server(move |_| Some(file.to_vec()));
        Release { tag: tag.into(), url: format!("{base}/x.7z"), size: Some(file.len() as u64), sum: None }
    }

    #[test]
    fn the_newest_one_is_installed_into_its_own_folder() {
        let (x, p2, p3): (&[u8], &[u8], &[u8]) = (include_bytes!("../../assets/tests/xenia.7z"), include_bytes!("../../assets/tests/pcsx2.7z"), include_bytes!("../../assets/tests/rpcs3.7z"));
        for (i, (c, file, other)) in [(Console::Xbox, x, p2), (Console::Ps2, p2, p3), (Console::Ps3, p3, x)].into_iter().enumerate() {
            let (d, p) = (dir(&format!("own-install-{i}")), c.program());
            let backed_up = std::cell::Cell::new(0);
            let get = |tag: &str, here: Option<&str>, file| {
                install(p, &d, here, Ok(published(tag, file)), || {
                    backed_up.set(backed_up.get() + 1);
                    Ok(())
                }, |at| fs::write(at.join("ready"), ""), |_| {})
            };
            assert_eq!(get("v1", None, file), Event::Ready("v1".into()), "{}", p.name);
            assert!((p.good)(&place(&d, "v1", p.file)) && d.join("v1/ready").is_file());
            assert_eq!(get("v1", Some("v1"), file), Event::Newest);
            assert_eq!(get("v1", Some("v0"), file), Event::Ready("v1".into()), "it is there already");
            assert_eq!(backed_up.get(), 1);
            // Something else, or something broken, never takes the place of anything.
            assert!(matches!(get("v2", Some("v1"), other), Event::Failed(_)) && matches!(get("v2", Some("v1"), b"no archive"), Event::Failed(_)));
            assert!(!d.join("v2").exists() && !d.join("v2.new").exists());
            assert_eq!(install(p, &d, None, Err("no".into()), || Ok(()), |_| Ok(()), |_| {}), Event::Failed("no".into()));
        }
    }

    #[test]
    fn it_is_installed_after_a_yes() {
        use crate::state::{Action, Layout, Settings, State};
        for c in [Console::Xbox, Console::Ps2, Console::Ps3] {
            let name = c.program().name;
            let mut s = State::new(Layout::built_in(), Settings::default(), 0.0);
            let installs = |s: &mut State| s.take_effects().contains(&c.ask(Ask::Install));
            s.need_emulator(c, 1.0);
            s.emulator_event(c, Event::Sought(None), 1.5);
            assert!(s.question.as_ref().is_some_and(|q| q.text.contains("Microsoft Defender")) && !installs(&mut s), "asked first");
            s.input(Action::Activate, 2.0);
            assert!(installs(&mut s));
            s.emulator_event(c, Event::Loading(40), 3.0);
            s.need_emulator(c, 4.0);
            s.another_emulator(c, 4.0);
            assert!(s.question.is_none() && !installs(&mut s), "one at a time");
            s.back_from_page();
            assert!(!s.take_effects().contains(&c.ask(Ask::Seek)), "{name} is on its way");
            s.emulator_event(c, Event::Failed("no".into()), 5.0);
            assert!(s.hunt(c).getting.is_none());
            s.another_emulator(c, 6.0);
            s.input(Action::Activate, 7.0);
            assert!(installs(&mut s), "another try");
            s.emulator_event(c, Event::Ready("v1".into()), 8.0);
            assert!(s.hunt(c).getting.is_none() && !s.hunt(c).busy());
        }
    }

    /// The same keys as in installer/install.ps1, which tries this on a real Windows.
    #[test]
    fn a_few_keys_lead_to_it_in_the_settings() {
        use crate::state::{Action::*, Layout, Settings, State};
        for (c, right) in [(Console::Xbox, 1), (Console::Ps2, 2), (Console::Ps3, 3)] {
            let mut s = State::new(Layout::built_in(), Settings { start_section: "settings".into(), ..Default::default() }, 0.0);
            let keys = [vec![Down], vec![Right; right], vec![Activate, Down, Activate]].concat();
            for (i, a) in keys.into_iter().enumerate() {
                s.input(a, 1.0 + i as f64);
            }
            assert!(s.take_effects().contains(&c.ask(Ask::Seek)), "{}", c.program().name);
            s.emulator_event(c, Event::Sought(None), 20.0);
            s.input(Activate, 21.0);
            assert!(s.take_effects().contains(&c.ask(Ask::Install)));
        }
    }

    /// Gets the newest Xenia, PCSX2 and RPCS3: cargo test the_real_ones_are_installed -- --ignored --nocapture
    #[test]
    #[ignore = "needs the internet, and downloads 70 MB"]
    fn the_real_ones_are_installed() {
        let gh = |p: &Program| get::latest(&p.on_github, &get::Sites::default());
        for c in [Console::Xbox, Console::Ps2, Console::Ps3] {
            let (d, p) = (dir(&format!("own-real-{}", c.program().name)), c.program());
            let newest = if c == Console::Ps3 { crate::ps3::rpcs3::latest(&Default::default()) } else { gh(p) };
            println!("{}: {newest:?}", p.name);
            let Event::Ready(tag) = install(p, &d, None, newest, || Ok(()), |_| Ok(()), |_| {}) else { panic!("{} was not installed", p.name) };
            assert!((p.good)(&place(&d, &tag, p.file)));
        }
    }

    /// With the newest Xenia, PCSX2 and RPCS3 unpacked in Downloads: cargo test the_real_ones -- --ignored --nocapture
    #[test]
    #[ignore = "needs the real programs"]
    fn the_real_ones_are_found_and_can_be_used() {
        let d = dir("own-real");
        for c in ALL {
            let p = c.program();
            let Event::Sought(Some(exe)) = work(p, Ask::Seek, |_| false, |_| false, |_| Err(String::new())) else { panic!("{} was not found", p.name) };
            let (take, ours): (fn(&Path, &Path) -> Result<String, String>, fn(&Path, String) -> Option<PathBuf>) = match c {
                Console::Xbox => (crate::xbox::xenia::take, |d, b| crate::xbox::xenia::find(d, &crate::xbox::xenia::Kept { build: Some(b), ..Default::default() }).map(|h| h.exe)),
                Console::Ps2 => (crate::ps2::pcsx2::take, |d, b| crate::ps2::pcsx2::find(d, &crate::ps2::pcsx2::Kept { build: Some(b), ..Default::default() }).map(|h| h.exe)),
                Console::Ps3 => (crate::ps3::rpcs3::take, |d, b| crate::ps3::rpcs3::find(d, &crate::ps3::rpcs3::Kept { build: Some(b), ..Default::default() }).map(|h| h.exe)),
            };
            let Event::Ready(b) = work(p, Ask::Take { exe: exe.clone(), sure: true }, |_| false, |_| false, |e| take(&d, e)) else { panic!("{} cannot be used", p.name) };
            println!("{}: {} is {b}", p.name, exe.display());
            assert!(ours(&d, b).is_some_and(|e| e.is_file() && (p.good)(&e)));
        }
        let missing: Vec<&str> = {
            let exe = search(&places(), crate::xbox::xenia::XENIA.file).remove(0);
            let known = crate::xbox::xenia::known(&d, &exe).unwrap();
            crate::xbox::config::names().filter(|n| !known.has(n)).collect()
        };
        assert!(missing.is_empty(), "Xenia has no {missing:?}");
    }

    #[test]
    fn a_long_path_is_cut_in_the_middle() {
        assert_eq!(short(Path::new("C:/a")), "C:/a");
        let s = short(Path::new(&format!("C:/{}/end", "ä".repeat(200))));
        assert!(s.chars().count() == 59 && s.starts_with("C:/") && s.ends_with("/end"));
    }
}
