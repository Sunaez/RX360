//! Games ask the console who is playing. Xenia then opens a small window of its own inside the game, made for
//! a mouse. RX360 hears of it from what Xenia writes down, asks in the way of the Guide instead, and then fills
//! in that window for the player, with the same keys they would use themselves. So nothing has to be started
//! again. Whether it worked is in what Xenia writes down, too.
use super::{
    profile::{self, Xuid},
    work::Id,
};
use crate::{note, seats::SLOTS};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    sync::{Mutex, mpsc::Sender},
    time::{Duration, Instant},
};

/// The keys the window of Xenia is filled in with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Home,
    End,
    Left,
    Right,
    Down,
    Tab,
    Enter,
    Char(char),
}

/// Someone who is to be signed in.
#[derive(Clone, Debug, PartialEq)]
pub struct Pick {
    /// Which controller of the console, from 0.
    pub slot: usize,
    /// The number of the profile here, and who they are in Xenia. Without a number they are new there.
    pub who: String,
    pub id: Id,
}

/// What Xenia's window is to be answered with. With nobody, it is cancelled.
#[derive(Clone, Debug, PartialEq)]
pub struct Answers {
    pub target: String,
    pub window: isize,
    /// How many players the game asked for: one, two or four.
    pub wanted: usize,
    /// The controller that Xenia asks about when it is only one.
    pub slot: usize,
    pub picks: Vec<Pick>,
}

#[derive(Debug, PartialEq)]
enum Heard {
    /// The game wants this many players to sign in.
    Asks(usize),
    In(usize, Xuid),
}

/// What one line of Xenia's says about who is playing.
fn hear(line: &str) -> Option<Heard> {
    // "d> F8000008 XamShowSigninUI(00000001, 00000000)": how many, and flags. Two others have something before that.
    if let Some((_, call)) = line.split_once(" XamShow").filter(|_| line.starts_with("d>")) {
        let (name, values) = call.split_once('(')?;
        let at = match name {
            "SigninUI" | "SigninUIEx" => 0,
            "SigninUIp" => 1,
            _ => return None,
        };
        let n = values.trim_end().trim_end_matches(')').split(", ").nth(at)?;
        // Xenia opens nothing for any other number.
        return usize::from_str_radix(n, 16).ok().filter(|n| matches!(n, 1 | 2 | 4)).map(Heard::Asks);
    }
    // "i> 00000024 Loaded Ann (GUID: E030000012EEC33D) to slot 0"
    let (_, rest) = line.strip_prefix("i>")?.split_once(" Loaded ")?;
    let (xuid, slot) = rest.rsplit_once(" (GUID: ")?.1.split_once(") to slot ")?;
    Some(Heard::In(slot.trim().parse().ok().filter(|s| *s < SLOTS)?, Xuid::parse(xuid)?))
}

/// What is known of a Xenia that is running.
#[derive(Default)]
struct Live {
    /// Every profile it knows. One that was made since by RX360 is not among them.
    all: BTreeSet<u64>,
    signed: [Option<u64>; SLOTS],
    /// Everyone who was signed in since it was asked for, in that order.
    news: Vec<(usize, u64)>,
    /// When the game last asked for the window that is open.
    asked: Option<Instant>,
}

/// By the folder that its profiles are in.
static LIVE: Mutex<BTreeMap<PathBuf, Live>> = Mutex::new(BTreeMap::new());

fn live<T>(content: &Path, f: impl FnOnce(&mut Live) -> T) -> T {
    f(LIVE.lock().unwrap_or_else(|e| e.into_inner()).entry(content.into()).or_default())
}

/// The numbers of the profiles that are there.
fn there(content: &Path) -> BTreeSet<u64> {
    profile::list(content).into_iter().map(|f| f.id.0).collect()
}

/// A Xenia is about to start with the profiles that are there now.
pub fn begin(content: &Path) {
    live(content, |l| *l = Live { all: there(content), ..Default::default() });
}

/// Some games go on asking while the window is open, many times a second. After this many seconds without
/// that, it is a new question.
const AGAIN: f64 = 0.5;

/// Xenia stood still, and goes on now. What it still says about the window that is open is not new.
pub fn goes_on(content: &Path) {
    live(content, |l| l.asked = l.asked.map(|_| Instant::now()));
}

/// Read what Xenia says until it ends. What it would have written down by itself goes to the file `log`; the
/// rest is much more, and only for listening.
pub fn listen(from: impl Read, content: &Path, log: &Path, asked: &Sender<usize>) {
    let mut from = BufReader::with_capacity(1 << 16, from);
    let mut log = fs::File::create(log).map(std::io::BufWriter::new).ok();
    let (mut line, mut extra) = (vec![], false);
    loop {
        line.clear();
        // Not all of it is text.
        if !from.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
            break;
        }
        // A letter, then the thread. Something longer goes on in lines without those.
        if line.get(1) == Some(&b'>') {
            // Those are about everything, sound and graphics.
            extra = matches!(line[0], b'd' | b'A' | b'G');
        }
        match hear(String::from_utf8_lossy(&line).trim_end()) {
            Some(Heard::Asks(n)) => {
                let before = live(content, |l| l.asked.replace(Instant::now()));
                if before.is_none_or(|t| t.elapsed().as_secs_f64() > AGAIN) {
                    let _ = asked.send(n);
                }
            }
            Some(Heard::In(slot, id)) => live(content, |l| {
                // That closes the window, so whatever comes next is about another.
                l.asked = None;
                l.signed.iter_mut().filter(|s| **s == Some(id.0)).for_each(|s| *s = None);
                l.signed[slot] = Some(id.0);
                l.news.push((slot, id.0));
            }),
            None => {}
        }
        if let Some(f) = log.as_mut().filter(|_| !extra) {
            let _ = f.write_all(&line);
        }
        // Written out whenever Xenia has nothing more to say, as it does itself.
        if from.buffer().is_empty()
            && let Some(f) = &mut log
        {
            let _ = f.flush();
        }
    }
}

/// Xenia's window as it is now, to know which keys lead where. Tab goes through its fields one by one, and
/// from the last back to the first: for each player the controller and the profile, then Create Profile, OK and
/// Cancel. For one player the controller is given and cannot be reached.
struct Dialog {
    slots: Vec<usize>,
    who: Vec<Option<u64>>,
    all: BTreeSet<u64>,
    /// The field that is selected.
    at: usize,
    keys: Vec<Key>,
}

impl Dialog {
    fn new(wanted: usize, slot: usize, all: BTreeSet<u64>, signed: &[Option<u64>; SLOTS]) -> Self {
        let slots: Vec<usize> = if wanted == 1 { vec![slot] } else { (0..wanted).collect() };
        // Whoever is signed in is chosen already.
        let who = slots.iter().map(|&s| signed[s].filter(|w| all.contains(w))).collect();
        // The first field is selected, unless someone touched something in the meantime.
        Self { slots, who, all, at: 0, keys: vec![Key::Home, Key::Left] }
    }

    fn slot_field(&self, i: usize) -> usize {
        2 * i
    }
    fn profile_field(&self, i: usize) -> usize {
        if self.slots.len() == 1 { 0 } else { 2 * i + 1 }
    }
    fn create(&self) -> usize {
        if self.slots.len() == 1 { 1 } else { 2 * self.slots.len() }
    }

    fn go(&mut self, field: usize) {
        let fields = self.create() + 3;
        self.keys.extend(std::iter::repeat_n(Key::Tab, (field + fields - self.at) % fields));
        self.at = field;
    }

    fn press(&mut self, field: usize) {
        self.go(field);
        self.keys.push(Key::Enter);
    }

    /// Choose one of a list. The first in it is always nothing.
    fn choose(&mut self, field: usize, row: usize) {
        self.press(field);
        self.keys.push(Key::Home);
        self.keys.extend(std::iter::repeat_n(Key::Down, row));
        self.keys.push(Key::Enter);
    }

    fn set_who(&mut self, i: usize, to: Option<u64>) {
        if self.who[i] == to {
            return;
        }
        // Without those who are chosen for another player. They are listed by their numbers.
        let free = |x: &&u64| !self.who.iter().enumerate().any(|(j, w)| j != i && *w == Some(**x));
        let row = to.map_or(0, |to| 1 + self.all.iter().filter(free).take_while(|x| **x != to).count());
        self.choose(self.profile_field(i), row);
        self.who[i] = to;
    }

    fn set_slot(&mut self, i: usize, to: usize) {
        let row = 1 + (0..to).filter(|s| !self.slots.iter().enumerate().any(|(j, o)| j != i && o == s)).count();
        self.choose(self.slot_field(i), row);
        self.slots[i] = to;
    }

    /// Fill it in for these, each a controller and a profile, and say OK. With nobody, cancel.
    fn fill(&mut self, picks: &[(usize, u64)]) {
        if picks.is_empty() {
            // The last of all, wherever it was before, and whatever else there is.
            self.keys = vec![Key::End, Key::Right, Key::Enter];
            return;
        }
        // Nobody can be on two controllers.
        for i in 0..self.slots.len() {
            if self.slots.len() > 1 && picks.iter().any(|p| self.who[i] == Some(p.1) && self.slots[i] != p.0) {
                self.set_who(i, None);
            }
        }
        for &(slot, who) in picks {
            let i = match self.slots.iter().position(|s| *s == slot) {
                Some(i) => i,
                None if self.slots.len() == 1 => 0,
                None => {
                    // Take the place of a controller that nobody new is on, best of all one without anybody.
                    let spare = |i: &usize| !picks.iter().any(|p| p.0 == self.slots[*i]);
                    let Some(i) = (0..self.slots.len()).filter(spare).min_by_key(|&i| self.who[i].is_some()) else { continue };
                    self.set_slot(i, slot);
                    i
                }
            };
            self.set_who(i, Some(who));
        }
        self.press(self.create() + 1);
    }
}

/// Where the keys go. Xenia takes one more of them with each picture it draws, which can be slow in some games.
pub trait Window {
    /// Returns false if it is gone.
    fn press(&mut self, k: Key) -> bool;
    /// Wait until it has drawn another picture.
    fn picture(&mut self);
}

/// How many pictures a key takes: one for down and one for up. One that opens or closes something takes more.
const KEY: usize = 3;
const SETTLE: usize = 10;
/// For the window to be there, when Xenia stood still just as it was going to open it.
const OPENS: usize = 6;
/// Xenia tells a game a fifth of a second later that its window is closed. Some then ask at once again, so wait for
/// that before the game can be seen. In milliseconds.
const ASKS_AGAIN: u64 = 300;
/// For Xenia to have done what was asked, in milliseconds.
pub const PATIENCE: u64 = 6000;

/// Look again and again until there is something, but not forever.
fn until<T>(patience: u64, look: impl Fn() -> Option<T>) -> Option<T> {
    let since = Instant::now();
    loop {
        match look() {
            Some(x) => return Some(x),
            None if since.elapsed().as_millis() as u64 >= patience => return None,
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    }
}

/// Fill in Xenia's window. Returns who is signed in
/// now, with the numbers that Xenia gave to those who are new.
pub fn answer(content: &Path, a: &Answers, patience: u64, to: &mut impl Window) -> Result<Vec<Pick>, String> {
    (0..OPENS).for_each(|_| to.picture());
    let mut send = |keys: &mut Vec<Key>| {
        for k in keys.drain(..) {
            if !to.press(k) {
                return Err("the window of the game is gone".to_string());
            }
            (0..if k == Key::Enter { SETTLE } else { KEY }).for_each(|_| to.picture());
        }
        Ok(())
    };
    let mut d = live(content, |l| {
        l.news.clear();
        Dialog::new(a.wanted, a.slot, l.all.clone(), &l.signed)
    });
    let mut picks = a.picks.clone();
    for p in &mut picks {
        if let Some(x) = Xuid::parse(&p.id.xuid) {
            if !d.all.contains(&x.0) {
                return Err(format!("this Xenia does not know the profile {x} yet"));
            }
            continue;
        }
        // Xenia only knows someone new in the middle of a game if it makes the profile itself.
        d.press(d.create());
        d.keys.extend(p.id.gamertag.chars().map(Key::Char));
        d.keys.push(Key::Enter);
        send(&mut d.keys)?;
        let new = until(patience, || there(content).difference(&d.all).next().copied()).ok_or("Xenia made no profile")?;
        d.all.insert(new);
        live(content, |l| l.all.insert(new));
        p.id.xuid = Xuid(new).to_string();
        note!(Info, "xbox.signin", "Xenia made a profile"; xuid = p.id.xuid);
    }
    let all: Vec<(usize, u64)> = picks.iter().filter_map(|p| Some((p.slot, Xuid::parse(&p.id.xuid)?.0))).collect();
    d.fill(&all);
    if all.is_empty() {
        let enter = d.keys.split_off(d.keys.len() - 1);
        send(&mut d.keys)?;
        // From here on it is a new question, even if it comes before all is said and done here.
        live(content, |l| l.asked = None);
        if !to.press(enter[0]) {
            return Err("the window of the game is gone".into());
        }
        let _ = until(patience.min(ASKS_AGAIN), || live(content, |l| l.asked));
        return Ok(picks);
    }
    send(&mut d.keys)?;
    // It says for each of them where they are now. That counts, not what was meant.
    let done = |p: &Pick| {
        let id = Xuid::parse(&p.id.xuid)?.0;
        // It does not say anything about someone who was there all along.
        live(content, |l| l.news.iter().rev().find(|n| n.1 == id).map(|n| n.0).or_else(|| (l.signed[p.slot] == Some(id)).then_some(p.slot)))
    };
    let slots = until(patience, || picks.iter().map(done).collect::<Option<Vec<usize>>>()).ok_or("Xenia has not signed everyone in")?;
    for (p, slot) in picks.iter_mut().zip(slots) {
        if p.slot != slot {
            note!(Warn, "xbox.signin", "Xenia put someone on another controller"; wanted = p.slot, got = slot);
        }
        p.slot = slot;
    }
    // Xenia did not mention anyone who was there all along, but its window is closed.
    live(content, |l| if l.news.is_empty() { l.asked = None });
    Ok(picks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xbox::tests::dir;
    use std::cell::RefCell;

    const A: u64 = 0xE030_0000_12EE_C33D;
    const B: u64 = 0xE030_0000_5DB1_0817;
    const C: u64 = 0xE030_0000_7000_0000;

    /// Lines of a real one.
    #[test]
    fn it_is_heard_when_a_game_asks_and_who_signs_in() {
        assert_eq!(hear("d> F8000008 XamShowSigninUI(00000001, 00000000)"), Some(Heard::Asks(1)));
        assert_eq!(hear("d> F8000008 XamShowSigninUIEx(00000004, 00800000, 70010000)"), Some(Heard::Asks(4)));
        assert_eq!(hear("d> F8000008 XamShowSigninUIp(00000001, 00000002, 04000000)"), Some(Heard::Asks(2)));
        assert_eq!(hear("i> 00000024 Loaded Ann (GUID: E030000012EEC33D) to slot 0"), Some(Heard::In(0, Xuid(A))));
        assert_eq!(hear("i> 00000024 Loaded to slot (GUID: E03000005DB10817) to slot 3"), Some(Heard::In(3, Xuid(B))));
        for l in [
            "d> F8000008 XamShowSigninUI(00000003, 00000000)",
            "d> F8000008 XamShowGamerCardUI(00000001)",
            "d> F8000008 XamShowSigninUI",
            "i> 00000024 XamShowSigninUI(00000001, 00000000)",
            "i> 0100000C Loaded 0 shaders from storage",
            "i> 00000024 Loaded Ann (GUID: E030000012EEC33D) to slot 9",
            "",
        ] {
            assert_eq!(hear(l), None, "{l}");
        }
    }

    #[test]
    fn the_log_stays_what_it_was_and_a_game_that_repeats_itself_is_heard_once() {
        let d = dir("signin-listen");
        begin(&d);
        let (tx, rx) = std::sync::mpsc::channel();
        let ask = "d> F8000008 XamShowSigninUI(00000002, 00000000)\r\n";
        let said = format!("i> 00000001 Starting\r\nmore of it\r\nd> 00000001 NtClose(F8000008)\r\nwith more\r\n{ask}{ask}{ask}G> 1 Drawing \u{fffd}\ni> 00000024 Loaded Ann (GUID: E030000012EEC33D) to slot 1\r\n!> 00000001 Broken");
        listen(said.as_bytes(), &d, &d.join("log"), &tx);
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [2]);
        assert_eq!(fs::read_to_string(d.join("log")).unwrap(), "i> 00000001 Starting\r\nmore of it\r\ni> 00000024 Loaded Ann (GUID: E030000012EEC33D) to slot 1\r\n!> 00000001 Broken");
        assert_eq!(live(&d, |l| l.signed), [None, Some(A), None, None]);
        // They go to another controller, and are only there from then on.
        listen(&b"i> 00000024 Loaded Ann (GUID: E030000012EEC33D) to slot 0\n"[..], &d, &d.join("log"), &tx);
        assert_eq!(live(&d, |l| l.signed), [Some(A), None, None, None]);
    }

    #[test]
    fn a_game_that_asks_again_right_away_is_heard() {
        let d = dir("signin-again");
        begin(&d);
        let (tx, rx) = std::sync::mpsc::channel();
        let ask = "d> F8000008 XamShowSigninUI(00000001, 00000000)\n";
        let hears = |said: String| {
            listen(said.as_bytes(), &d, &d.join("log"), &tx);
            rx.try_iter().count()
        };
        assert_eq!(hears(ask.repeat(3)), 1);
        // It stood still for long, and then goes on about the same window.
        live(&d, |l| l.asked = l.asked.map(|t| t - Duration::from_secs(9)));
        goes_on(&d);
        assert_eq!(hears(ask.repeat(3)), 0);
        // Somebody signed in, and that was not enough.
        assert_eq!(hears(format!("{ask}i> 00000024 Loaded Ann (GUID: E030000012EEC33D) to slot 1\n{ask}{ask}")), 1);
        // It asks while the window is still being cancelled. That is seen without waiting any longer.
        let a = Answers { target: String::new(), window: 0, wanted: 1, slot: 0, picks: vec![] };
        let mut heard = 0;
        let since = Instant::now();
        answer(&d, &a, 60_000, &mut Fake(|k| {
            if k == Key::Enter {
                heard = hears(ask.into());
            }
            true
        })).unwrap();
        assert!(heard == 1 && since.elapsed().as_millis() < 250);
    }

    /// Xenia's window, going by its source and by what the real one did with the same keys.
    struct Pretend {
        wanted: usize,
        slots: Vec<Option<usize>>,
        who: Vec<Option<u64>>,
        pub all: Vec<u64>,
        at: usize,
        /// The list that is open: what can be chosen, and what is selected.
        list: Option<(Vec<Option<u64>>, usize)>,
        name: Option<String>,
        /// How it was closed: with whom, or cancelled.
        pub done: Option<Vec<(usize, u64)>>,
        pub made: Vec<String>,
    }

    impl Pretend {
        fn new(wanted: usize, slot: usize, all: &[u64], signed: [Option<u64>; 4]) -> Self {
            let slots: Vec<Option<usize>> = if wanted == 1 { vec![Some(slot)] } else { (0..wanted).map(Some).collect() };
            let who = slots.iter().map(|s| signed[s.unwrap()]).collect();
            let mut all = all.to_vec();
            all.sort();
            // Someone moved about in it before.
            let at = if wanted == 1 { 1 } else { 3 };
            Self { wanted, slots, who, all, at, list: None, name: None, done: None, made: vec![] }
        }

        fn options(&self, field: usize) -> Vec<Option<u64>> {
            let i = if self.wanted == 1 { 0 } else { field / 2 };
            let mut v = vec![None];
            if self.wanted > 1 && field.is_multiple_of(2) {
                v.extend((0..4).filter(|s| !self.slots.iter().enumerate().any(|(j, o)| j != i && *o == Some(*s))).map(|s| Some(s as u64)));
            } else if self.slots[i].is_some() {
                v.extend(self.all.iter().filter(|x| !self.who.iter().enumerate().any(|(j, w)| j != i && *w == Some(**x))).map(|x| Some(*x)));
            }
            v
        }

        fn press(&mut self, k: Key) {
            assert!(self.done.is_none(), "it is closed, and the game gets {k:?}");
            let create = if self.wanted == 1 { 1 } else { 2 * self.wanted };
            if let Some(n) = &mut self.name {
                match k {
                    Key::Char(c) => n.push(c),
                    Key::Enter => {
                        assert_eq!(profile::wrong(n), None, "Xenia would not take that name");
                        self.made.push(self.name.take().unwrap());
                        // New ones have a number of their own, which can come before the others.
                        let new = 0xE030_0000_4000_0000 + self.made.len() as u64;
                        self.all.push(new);
                        self.all.sort();
                    }
                    _ => panic!("{k:?} in a name"),
                }
                return;
            }
            if let Some((rows, at)) = &mut self.list {
                match k {
                    Key::Home => *at = 0,
                    Key::Down => *at = (*at + 1) % rows.len(),
                    Key::Enter => {
                        let to = rows[*at];
                        self.list = None;
                        match self.at {
                            f if self.wanted > 1 && f % 2 == 0 => self.slots[f / 2] = to.map(|s| s as usize),
                            f => self.who[if self.wanted == 1 { 0 } else { f / 2 }] = to,
                        }
                    }
                    _ => panic!("{k:?} in a list"),
                }
                return;
            }
            match k {
                Key::Home => self.at = if self.wanted == 1 { 0 } else if self.at < create { 2 * (self.at / 2 % 2) } else { 0 },
                Key::End => self.at = create + 1,
                Key::Right if self.at == create + 1 => self.at += 1,
                Key::Left if self.at >= create => {}
                Key::Left if self.wanted > 1 && self.at / 2 % 2 == 1 => self.at -= 2,
                Key::Left => {}
                Key::Tab => self.at = (self.at + 1) % (create + 3),
                Key::Enter if self.at < create => {
                    let rows = self.options(self.at);
                    let is = if self.wanted > 1 && self.at.is_multiple_of(2) { self.slots[self.at / 2].map(|s| s as u64) } else { self.who[if self.wanted == 1 { 0 } else { self.at / 2 }] };
                    let at = rows.iter().position(|r| *r == is).unwrap_or(0);
                    self.list = Some((rows, at));
                }
                Key::Enter if self.at == create => self.name = Some(String::new()),
                Key::Enter if self.at == create + 1 => self.done = Some(self.slots.iter().zip(&self.who).filter_map(|(s, w)| Some(((*s)?, (*w)?))).collect()),
                Key::Enter => self.done = Some(vec![]),
                _ => panic!("{k:?} here"),
            }
        }
    }

    fn filled(wanted: usize, slot: usize, signed: [Option<u64>; 4], picks: &[(usize, u64)]) -> Vec<(usize, u64)> {
        let all = [C, A, B];
        let mut d = Dialog::new(wanted, slot, all.into(), &signed);
        d.fill(picks);
        let mut x = Pretend::new(wanted, slot, &all, signed);
        d.keys.iter().for_each(|k| x.press(*k));
        let mut v = x.done.expect("it is still open");
        v.sort();
        v
    }

    #[test]
    fn every_window_of_xenia_is_filled_in_right() {
        let none = [None; 4];
        for (slot, who) in [(0, A), (1, B), (3, C)] {
            assert_eq!(filled(1, slot, none, &[(slot, who)]), [(slot, who)]);
        }
        // Someone else had that controller, or it is the same one again.
        assert_eq!(filled(1, 1, [Some(A), Some(B), None, None], &[(1, C)]), [(1, C)]);
        assert_eq!(filled(1, 1, [Some(A), Some(B), None, None], &[(1, B)]), [(1, B)]);
        // Nobody wants to.
        for wanted in [1, 2, 4] {
            assert_eq!(filled(wanted, 0, [Some(A), None, None, None], &[]), []);
        }
        let ann = [Some(A), None, None, None];
        for wanted in [2, 4] {
            assert_eq!(filled(wanted, 0, ann, &[(1, B)]), [(0, A), (1, B)], "whoever is there stays");
            assert_eq!(filled(wanted, 0, none, &[(0, C), (1, A)]), [(0, C), (1, A)]);
            assert_eq!(filled(wanted, 0, ann, &[(0, B), (1, A)]), [(0, B), (1, A)], "they swap");
        }
        // It shows the first two controllers, and theirs is another.
        assert_eq!(filled(2, 0, ann, &[(3, C)]), [(0, A), (3, C)]);
        assert_eq!(filled(2, 0, none, &[(2, C), (3, B)]), [(2, C), (3, B)]);
        assert_eq!(filled(4, 0, ann, &[(3, C), (1, B)]), [(0, A), (1, B), (3, C)]);
    }

    fn pick(slot: usize, xuid: &str, gamertag: &str) -> Pick {
        Pick { slot, who: slot.to_string(), id: Id { xuid: xuid.into(), gamertag: gamertag.into(), ..Default::default() } }
    }

    const HURRY: u64 = 150;
    struct Fake<F>(F);
    impl<F: FnMut(Key) -> bool> Window for Fake<F> {
        fn press(&mut self, k: Key) -> bool {
            self.0(k)
        }
        fn picture(&mut self) {}
    }

    /// Answers a pretended Xenia that says what it does, and makes profiles.
    fn answered(d: &Path, wanted: usize, picks: Vec<Pick>, deaf: bool) -> (Result<Vec<Pick>, String>, Option<Vec<(usize, u64)>>) {
        begin(d);
        let all: Vec<u64> = there(d).into_iter().collect();
        let x = RefCell::new(Pretend::new(wanted, 0, &all, [None; 4]));
        let a = Answers { target: "xenia:4D5307E6".into(), window: 1, wanted, slot: 0, picks };
        let r = answer(d, &a, HURRY, &mut Fake(|k| {
            let mut x = x.borrow_mut();
            let n = x.made.len();
            x.press(k);
            if x.made.len() > n {
                profile::put(d, Xuid(0xE030_0000_4000_0000 + x.made.len() as u64), x.made.last().unwrap(), 0).unwrap();
            }
            for (slot, who) in x.done.iter().flatten().filter(|_| !deaf) {
                live(d, |l| l.news.push((*slot, *who)));
            }
            true
        }));
        (r, x.into_inner().done)
    }

    #[test]
    fn someone_new_gets_a_profile_in_the_middle_of_a_game() {
        let d = dir("signin-new");
        profile::put(&d, Xuid(A), "Ann", 0).unwrap();
        profile::put(&d, Xuid(B), "Ben", 0).unwrap();
        let (r, done) = answered(&d, 1, vec![pick(0, "", "Carl")], false);
        assert_eq!(r.unwrap(), [pick(0, "E030000040000001", "Carl")]);
        assert_eq!(done.unwrap(), [(0, 0xE030_0000_4000_0001)]);
        // Two at once, one of them new.
        let (r, done) = answered(&d, 2, vec![pick(0, &Xuid(B).to_string(), "Ben"), pick(1, "", "Dora")], true);
        assert!(r.unwrap_err().contains("made no profile"));
        assert_eq!(done, None, "that number is taken, so nothing new was found");
        // Someone who is there already, which Xenia does not mention.
        begin(&d);
        live(&d, |l| l.signed[1] = Some(A));
        let a = Answers { target: String::new(), window: 0, wanted: 1, slot: 1, picks: vec![pick(1, &Xuid(A).to_string(), "Ann")] };
        assert_eq!(answer(&d, &a, HURRY, &mut Fake(|_| true)).unwrap()[0].slot, 1);
        // Nobody at all.
        let (r, done) = answered(&d, 1, vec![], false);
        assert_eq!((r.unwrap().len(), done), (0, Some(vec![])));
    }

    #[test]
    fn what_did_not_work_is_not_said_to_have() {
        let d = dir("signin-not");
        profile::put(&d, Xuid(A), "Ann", 0).unwrap();
        assert!(answered(&d, 1, vec![pick(0, &Xuid(A).to_string(), "Ann")], true).0.is_err(), "Xenia said nothing");
        assert!(answered(&d, 1, vec![pick(0, &Xuid(C).to_string(), "Carl")], false).0.unwrap_err().contains("does not know"));
        let a = Answers { target: String::new(), window: 0, wanted: 1, slot: 0, picks: vec![] };
        assert!(answer(&d, &a, HURRY, &mut Fake(|_| false)).unwrap_err().contains("gone"));
    }
}
