//! What the dashboard does with PS2 games: the way from choosing one to playing it, with the questions there are to ask
//! the first time, and the menus with their settings. It is the same way as for Xbox 360 games, so that whoever knows
//! one knows the other. Nothing here touches the disk or the network.
use super::{
    bios, config::Own,
    library::More,
    names,
    pcsx2::{DAY, Kept},
    work::{Ask, Event, Seen, Start, Why},
};
use crate::{
    audio::Sound,
    library::unix_now,
    lists::{Answer, Choice as Line, File, Pick, Purpose, Question},
    note,
    settings::{Item, Page, Shown},
    state::{Effect, Ref, State, What},
    t,
    xbox::{
        config::Choice,
        menu::{EARLY, NO_RUNTIME, ORDERLY, RUNTIME, Stage, turn},
    },
};
use std::{collections::HashMap, path::PathBuf};

/// Where PCSX2 explains how to copy the BIOS of one's own console.
const HOW_BIOS: &str = "https://pcsx2.net/docs/setup/bios/";
const WIKI: &str = "https://wiki.pcsx2.net/index.php?search=";

/// Everything about PS2 games that the dashboard knows.
#[derive(Clone, Default)]
pub struct Ps2 {
    pub kept: Kept,
    pub seen: Seen,
    pub more: HashMap<String, More>,
    pub stage: Stage,
    /// The game that is being played, by its target, and its title.
    pub running: Option<(String, String)>,
    /// The profile whose memory cards it has.
    pub who: String,
    /// To be started as soon as there is everything it needs.
    pub next: Option<String>,
    /// The game whose settings are open.
    pub at: Option<String>,
    /// This PC was looked through for a BIOS since RX360 started.
    pub looked: bool,
    looking: bool,
    /// The user asked for this, and wants to hear how it went.
    by_hand: bool,
    /// They ended the game themselves, however that looks to Windows.
    stopped: bool,
    /// They chose a folder, and want to hear what is in it.
    counting: bool,
    /// RX360 is in front of the game while that is saving.
    covering: bool,
}

/// What the answers to this module's questions do.
#[derive(Clone, Debug, PartialEq)]
pub enum Say {
    Get,
    OwnPcsx2,
    NotNow,
    Bios,
    HowBios,
    Card,
    Again(String),
    Safer(String),
    Runtime,
    Forget(PathBuf),
    BackToOurs,
    /// End a PCSX2 without a window.
    Stop(String),
}

/// The rows of the menus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Row {
    Folders,
    Pcsx2,
    Bios,
    Cards,
    Optimised,
    Faster,
    Wide,
    Quality,
    Sharpening,
    Vsync,
    Graphics,
    AutoUpdate,
    GoBack,
    OwnPcsx2,
    // Of one game.
    GameOptimised,
    GameFaster,
    GameCodes,
    GameWide,
    GameQuality,
    GameSharpening,
    GameVsync,
    GameGraphics,
    GameSafer,
    GameNotes,
    GameReset,
}

pub const ALL_GAMES: &[Item] = &[
    Item::Ps2(Row::Folders), Item::Ps2(Row::Pcsx2), Item::Ps2(Row::Bios), Item::Ps2(Row::Cards), Item::Ps2(Row::Optimised), Item::Ps2(Row::Faster), Item::Ps2(Row::Wide), Item::Ps2(Row::Quality),
    Item::Ps2(Row::Sharpening), Item::Ps2(Row::Vsync), Item::Ps2(Row::Graphics), Item::Ps2(Row::AutoUpdate), Item::Ps2(Row::GoBack), Item::Ps2(Row::OwnPcsx2),
];
pub const ONE_GAME: &[Item] = &[
    Item::Ps2(Row::GameOptimised), Item::Ps2(Row::GameFaster), Item::Ps2(Row::GameCodes), Item::Ps2(Row::GameWide), Item::Ps2(Row::GameQuality), Item::Ps2(Row::GameSharpening), Item::Ps2(Row::GameVsync),
    Item::Ps2(Row::GameGraphics), Item::Ps2(Row::GameSafer), Item::Ps2(Row::GameNotes), Item::Ps2(Row::GameReset),
];

pub fn is_ps2(target: &str) -> bool {
    target.starts_with(super::library::PREFIX)
}

/// The next of: as all games, on, off.
fn turn_on(now: Option<bool>, forward: bool) -> Option<bool> {
    let all = [None, Some(true), Some(false)];
    let i = all.iter().position(|a| *a == now).unwrap_or(0);
    all[(i + if forward { 1 } else { 2 }) % 3]
}

impl State {
    fn ask_ps2(&mut self, title: String, text: String, answers: Vec<(&'static str, Answer)>, sel: usize, now: f64) {
        self.question = Some(Question { title, text, answers, sel, opened: now });
    }

    /// Nothing else has to be seen to first, so a game that was waiting may start.
    fn nothing_open(&self) -> bool {
        !self.away && self.guide.is_none() && self.question.is_none() && self.live.starting.is_none()
    }

    /// Let go of the game that is running. If it is saving, that is waited for.
    pub(crate) fn end_ps2(&mut self) {
        self.ps2.next = None;
        if let Some((target, _)) = &self.ps2.running {
            self.ps2.stopped = true;
            self.fx.push(Effect::Ps2(Ask::Stop(target.clone())));
            self.stop_following();
        }
    }

    /// Whether the game that is running saves for the one with the dashboard.
    pub(crate) fn plays_ps2(&self) -> bool {
        self.ps2.running.is_some() && self.here() == Some(&*self.ps2.who)
    }

    /// The user wants this closed. True if it is a PS2 game, which is closed with care.
    pub(crate) fn close_ps2(&mut self, target: Option<&str>) -> bool {
        let Some((t, _)) = self.ps2.running.as_ref().filter(|r| Some(&*r.0) == target) else { return false };
        self.fx.push(Effect::Ps2(Ask::Close(t.clone())));
        self.ps2.stopped = true;
        true
    }

    pub(crate) fn keep_ps2_open(&mut self, target: Option<&str>) {
        if self.ps2.running.as_ref().is_some_and(|r| Some(&*r.0) == target) {
            self.ps2.stopped = false;
        }
    }

    /// Start a game, or first see to what is missing for it.
    pub(crate) fn start_ps2(&mut self, r: Ref, now: f64) {
        let g = self.item(r).clone();
        if let Some((target, title)) = self.ps2.running.clone() {
            // Two at once would write to the same memory card.
            return match self.open_as(&target).filter(|o| !o.windows.is_empty()).cloned() {
                Some(o) => self.ask_ps2(
                    t!("{} is still open", title),
                    t!("Only one PS2 game can be open at a time. Anything you have not saved in it is lost when it closes."),
                    vec![("Close it", Answer::Close(o.clone())), ("Go to it", Answer::GoTo(o)), ("Leave it open", Answer::Nothing)],
                    1,
                    now,
                ),
                None => self.ask_ps2(
                    t!("{} is still open", title),
                    t!("PCSX2 is running, but has no window that RX360 can see. It may still be starting."),
                    vec![("Leave it open", Answer::Nothing), ("Close it", Answer::Ps2(Say::Stop(target)))],
                    0,
                    now,
                ),
            };
        }
        // Saved games belong to someone.
        if self.must_sign_in(now) {
            return;
        }
        self.ps2.next = Some(g.target.clone());
        let Some(here) = &self.ps2.seen.pcsx2 else { return self.ask_for_pcsx2(now) };
        if here.ours && self.ps2.seen.bios.is_empty() {
            return if self.ps2.looked { self.ask_for_bios(now) } else { self.look_for_bios() };
        }
        self.ps2.next = None;
        let Some(file) = g.place.clone() else { return self.say("Could not open that", now) };
        self.remember(&g.target);
        self.ps2.running = Some((g.target.clone(), g.title.clone()));
        (self.ps2.stopped, self.ps2.who) = (false, self.people.current.clone());
        let (who, disc) = (self.people.current.clone(), self.ps2.more.get(&g.target).map(|m| m.disc.clone()));
        self.fx.push(Effect::Ps2(Ask::Start(Box::new(Start { title: g.title.clone(), target: g.target.clone(), file, who, disc }))));
        self.begin(&g.title, &g.target, false, now);
    }

    /// Go on with the game that was waiting for something.
    fn next_ps2(&mut self, now: f64) {
        if self.question.is_some() {
            // That is about the same game most likely, and its answer goes on from here.
            return;
        }
        let quiet = self.nothing_open();
        let Some(t) = self.ps2.next.take() else { return };
        match self.find(&t).filter(|_| quiet) {
            Some(r) => self.start_ps2(r, now),
            None => note!(Info, "ps2.play", "the game that was waiting is not started any more"; game = t, quiet = quiet),
        }
    }

    fn getting_pcsx2(&self) -> bool {
        matches!(self.ps2.stage, Stage::Checking | Stage::Loading(_))
    }

    fn ask_for_pcsx2(&mut self, now: f64) {
        if self.getting_pcsx2() {
            self.ps2.by_hand = true;
            if self.ps2.looked && self.ps2.seen.bios.is_empty() {
                return self.ask_for_bios(now);
            }
            return self.say("Getting PCSX2. The game starts when it is there", now);
        }
        self.ask_ps2(
            t!("Get PCSX2?"),
            t!("PS2 games are played with PCSX2, a free program by other people. RX360 gets it from its page on GitHub, sets it up and keeps it up to date. It is about 27 MB."),
            vec![("Get PCSX2", Answer::Ps2(Say::Get)), ("Use one I have", Answer::Ps2(Say::OwnPcsx2)), ("Not now", Answer::Ps2(Say::NotNow))],
            0,
            now,
        );
    }

    fn look_for_bios(&mut self) {
        if !std::mem::replace(&mut self.ps2.looking, true) {
            self.fx.push(Effect::Ps2(Ask::Find { who: self.people.current.clone() }));
        }
    }

    fn ask_for_bios(&mut self, now: f64) {
        self.ask_ps2(
            t!("One file from your PS2"),
            t!("PS2 games need the BIOS of a console, which is Sony's, and none was found on this PC. Choose the file you copied from your own PS2. Once is enough."),
            vec![("Choose the file", Answer::Ps2(Say::Bios)), ("How to get it", Answer::Ps2(Say::HowBios)), ("Not now", Answer::Ps2(Say::NotNow))],
            0,
            now,
        );
    }

    pub(crate) fn answer_ps2(&mut self, say: Say, now: f64) {
        match say {
            Say::Get => {
                (self.ps2.by_hand, self.ps2.stage) = (true, Stage::Checking);
                self.say(if self.ps2.next.is_some() { "Getting PCSX2. The game starts when it is there" } else { "Getting PCSX2" }, now);
                self.fx.push(Effect::Ps2(Ask::Update { by_hand: true }));
                // The download takes a moment, which is time enough to see what else is missing.
                if self.ps2.seen.bios.is_empty() || !self.ps2.kept.taken {
                    self.look_for_bios();
                }
            }
            Say::OwnPcsx2 => self.fx.push(Effect::Choose(File::Pcsx2)),
            Say::NotNow => self.ps2.next = None,
            Say::Bios => self.fx.push(Effect::Choose(File::Bios)),
            Say::HowBios => {
                self.ps2.next = None;
                self.fx.push(Effect::Open { target: HOW_BIOS.into(), args: String::new(), what: What::Link });
            }
            Say::Card => self.fx.push(Effect::Choose(File::Ps2Card)),
            Say::Again(t) => {
                self.ps2.next = Some(t);
                self.next_ps2(now);
            }
            Say::Safer(t) => {
                self.ps2.kept.games.entry(t.clone()).or_default().safer = true;
                self.fx.push(Effect::Ps2(Ask::Save));
                self.ps2.next = Some(t);
                self.next_ps2(now);
            }
            Say::Stop(t) => {
                self.ps2.stopped = true;
                self.fx.push(Effect::Ps2(Ask::Stop(t)));
            }
            Say::Runtime => self.fx.push(Effect::Open { target: RUNTIME.into(), args: String::new(), what: What::Link }),
            Say::Forget(f) => {
                self.ps2.kept.folders.retain(|x| *x != f);
                self.say("The folder is off the list", now);
                self.look_for_ps2_games();
            }
            Say::BackToOurs => {
                self.ps2.kept.own = None;
                self.fx.extend([Effect::Ps2(Ask::Save), Effect::Ps2(Ask::Look)]);
                self.say("Using the PCSX2 that RX360 looks after", now);
            }
        }
    }

    fn look_for_ps2_games(&mut self) {
        self.scanning = true;
        self.fx.extend([Effect::Ps2(Ask::Save), Effect::GetArtwork]);
    }

    /// The user chose a folder with games in it.
    pub fn ps2_folder(&mut self, folder: PathBuf, now: f64) {
        let all = &mut self.ps2.kept.folders;
        if all.iter().any(|f| folder.starts_with(f)) {
            return self.say("That folder is on the list already", now);
        }
        // Those inside of it are looked through anyway.
        all.retain(|f| !f.starts_with(&folder));
        all.push(folder);
        self.ps2.counting = true;
        // A BIOS is often kept beside the games.
        self.ps2.looked = false;
        self.say("Looking for games and apps", now);
        self.look_for_ps2_games();
    }

    /// The user chose a program of their own. `good` is whether it is a PCSX2 that can be used.
    pub fn own_pcsx2(&mut self, exe: PathBuf, good: bool, now: f64) {
        if !good {
            self.ps2.next = None;
            return self.say("That is no PCSX2 that RX360 can use", now);
        }
        self.ps2.kept.own = Some(exe);
        self.say("Using your own PCSX2. RX360 does not update it", now);
        self.fx.extend([Effect::Ps2(Ask::Save), Effect::Ps2(Ask::Look), Effect::GetArtwork]);
    }

    /// The user closed the window to choose a file without choosing one.
    pub fn chose_no_ps2_file(&mut self) {
        self.ps2.next = None;
    }

    /// Codes from a file, for the game whose settings are open.
    pub fn ps2_codes(&mut self, file: PathBuf) {
        if let Some(disc) = self.more_here().map(|m| m.disc.clone()) {
            self.fx.push(Effect::Ps2(Ask::Codes { file, disc }));
        }
    }

    pub fn ps2_card(&mut self, file: PathBuf) {
        self.fx.push(Effect::Ps2(Ask::Card { file, who: self.people.current.clone() }));
    }

    /// Look for a newer PCSX2, if that was not done today. Only once the user has said yes to having it.
    pub fn check_pcsx2(&mut self) {
        let k = &self.ps2.kept;
        let due = unix_now() > k.checked.saturating_add(DAY);
        if due && k.auto_update && k.own.is_none() && k.build.is_some() && self.ps2.running.is_none() && !self.getting_pcsx2() {
            (self.ps2.stage, self.ps2.by_hand) = (Stage::Checking, false);
            self.fx.push(Effect::Ps2(Ask::Update { by_hand: false }));
        }
    }

    pub fn ps2_event(&mut self, e: Event, now: f64) {
        let by_hand = self.ps2.by_hand;
        match e {
            Event::Seen(s) => {
                self.ps2.seen = *s;
                if self.ps2.seen.pcsx2.is_some() {
                    self.next_ps2(now);
                }
            }
            Event::Loading(p) => self.ps2.stage = Stage::Loading(p),
            Event::Newest(tag) => {
                self.ps2.stage = Stage::Newest;
                self.checked_pcsx2(0);
                note!(Debug, "pcsx2.update", "nothing newer"; version = tag);
                if by_hand {
                    self.say("PCSX2 is up to date", now);
                }
            }
            Event::Installed(tag) => {
                self.ps2.stage = Stage::Newest;
                self.ps2.kept.switch(&tag);
                self.checked_pcsx2(0);
                // It knows what the games are called, and the codes for them.
                self.fx.extend([Effect::Ps2(Ask::Look), Effect::GetArtwork]);
                if by_hand && self.question.is_none() {
                    self.say("PCSX2 is ready", now);
                }
            }
            Event::NoPcsx2(why) => {
                self.ps2.stage = Stage::Failed;
                self.ps2.next = None;
                // Most likely there was no network, so it is worth another try in an hour.
                self.checked_pcsx2(DAY - 3600);
                if by_hand {
                    self.say(t!("PCSX2 was not downloaded: {}", why), now);
                }
            }
            Event::Looked { bios, cards } => {
                (self.ps2.looked, self.ps2.looking) = (true, false);
                self.ps2.seen.bios = bios;
                if !std::mem::replace(&mut self.ps2.kept.taken, true) {
                    self.fx.push(Effect::Ps2(Ask::Save));
                }
                if cards > 0 {
                    self.say("Your saved games from PCSX2 are here too", now);
                }
                let ours = self.ps2.kept.own.is_none();
                if ours && self.ps2.seen.bios.is_empty() && self.nothing_open() && (self.ps2.next.is_some() || self.ps2.by_hand && self.getting_pcsx2()) {
                    self.ask_for_bios(now);
                } else if self.ps2.seen.pcsx2.is_some() {
                    self.next_ps2(now);
                }
            }
            Event::Bios(Ok(Some(r))) => {
                if !self.ps2.seen.bios.contains(&r) {
                    self.ps2.seen.bios.push(r);
                }
                let next = self.ps2.next.is_some() && self.ps2.seen.pcsx2.is_none();
                self.say(if next { "That is it. The game starts when PCSX2 is there" } else { "That is it. The BIOS is ready" }, now);
                if self.ps2.seen.pcsx2.is_some() {
                    self.next_ps2(now);
                }
            }
            Event::Bios(Ok(None)) => {
                self.say("That file is no BIOS of a PS2", now);
                if self.ps2.next.is_some() && self.nothing_open() {
                    self.ask_for_bios(now);
                }
            }
            Event::Bios(Err(why)) => {
                self.ps2.next = None;
                self.say(t!("The file could not be read: {}", why), now);
            }
            Event::Card(Ok(())) => self.say("Your saved games are on that memory card now", now),
            Event::Card(Err(why)) => self.say(why, now),
            Event::Codes(Ok(Some(n))) => {
                self.say(if n == 1 { t!("1 code added") } else { t!("{} codes added", n) }, now);
                self.fx.push(Effect::GetArtwork);
            }
            Event::Codes(Ok(None)) => self.say("There are no codes for this game in that file", now),
            Event::Codes(Err(why)) => self.say(t!("The file could not be read: {}", why), now),
            Event::Found(n) => {
                if std::mem::take(&mut self.ps2.counting) {
                    self.say(if n == 1 { t!("1 PS2 game found") } else { t!("{} PS2 games found", n) }, now);
                    // Everything there is to ask is asked now, so that the first game simply starts.
                    if n > 0 && self.ps2.seen.pcsx2.is_none() && self.nothing_open() && !self.getting_pcsx2() {
                        self.ask_for_pcsx2(now);
                    }
                }
            }
            Event::More(m) => self.ps2.more = m,
            Event::Saving { target, window } => {
                let title = self.ps2.running.as_ref().filter(|r| r.0 == target).map_or(String::new(), |r| r.1.clone());
                self.ps2.covering = true;
                self.fx.push(Effect::Cover(Some(window)));
                self.still_closing(now);
                self.say(t!("{} is still saving. It closes when that is done", title), now);
            }
            Event::StillSaving { target } => {
                self.uncover();
                self.keep_ps2_open(Some(&target));
                let title = self.ps2.running.as_ref().map_or(String::new(), |r| r.1.clone());
                self.say(t!("{} is still saving, so it stays open. Close it a little later", title), now);
            }
            Event::Tells { title, text } => {
                if self.question.is_none() {
                    self.ask_ps2(crate::lang::tr(title).into_owned(), crate::lang::tr(&text).into_owned(), vec![("OK", Answer::Nothing)], 0, now);
                }
            }
            Event::NotStarted { target, why } => {
                self.ps2_over(&target);
                self.say(why, now);
            }
            Event::Ended { target, code, seconds, why } => self.ps2_ended(target, code, seconds, why, now),
        }
    }

    fn checked_pcsx2(&mut self, ago: u64) {
        self.ps2.kept.checked = unix_now().saturating_sub(ago);
        self.fx.push(Effect::Ps2(Ask::Save));
    }

    fn uncover(&mut self) {
        if std::mem::take(&mut self.ps2.covering) {
            self.fx.push(Effect::Cover(None));
        }
    }

    /// It is not being played any more. Whether it ever had a window.
    fn ps2_over(&mut self, target: &str) -> bool {
        self.ps2.running = None;
        self.uncover();
        let seen = self.was_seen(target);
        if !seen {
            self.launch_failed();
        }
        seen
    }

    fn ps2_ended(&mut self, target: String, code: Option<i32>, seconds: u64, why: Option<Why>, now: f64) {
        let title = self.ps2.running.as_ref().map_or(String::new(), |r| r.1.clone());
        let closed = self.gone_for(&target, now).is_some_and(|t| t > ORDERLY);
        let meant_to = std::mem::take(&mut self.ps2.stopped) || closed;
        let seen = self.ps2_over(&target);
        let failed = !meant_to && (why.is_some() || seconds < EARLY && (!seen || code != Some(0)));
        note!(Info, "ps2.play", "what the end of the game means"; game = target, asked_to = meant_to, window_closed_first = closed, had_window = seen, ask_about_it = failed);
        if !failed || self.question.is_some() {
            return;
        }
        if code == Some(NO_RUNTIME) || why.as_ref().is_some_and(|w| w.runtime) {
            return self.ask_ps2(
                t!("Something is missing in Windows"),
                t!("PCSX2 needs Microsoft's Visual C++ Redistributable, which is not on this PC or too old. Install it from Microsoft, then start the game again."),
                vec![("Get it from Microsoft", Answer::Ps2(Say::Runtime)), ("Not now", Answer::Nothing)],
                0,
                now,
            );
        }
        let already = self.ps2.kept.games.get(&target).is_some_and(|o| o.safer);
        let ours = self.ps2.seen.pcsx2.as_ref().is_some_and(|h| h.ours);
        let safer = ours && !already && why.as_ref().is_none_or(|w| w.safer);
        let mut answers = vec![("Try again", Answer::Ps2(Say::Again(target.clone()))), ("Leave it", Answer::Nothing)];
        if safer {
            answers.insert(0, ("Try safer settings", Answer::Ps2(Say::Safer(target))));
        }
        let (title, text) = match why {
            Some(w) => (crate::lang::tr(w.title).into_owned(), crate::lang::tr(&w.text).into_owned()),
            None if safer => (t!("{} stopped early", title), t!("PCSX2 ended after {} seconds. Safer settings are slower or less sharp, but more likely to work.", seconds)),
            None => (t!("{} stopped early", title), t!("PCSX2 ended after {} seconds. Not every game works in it. What it said is in the log, under Settings > System.", seconds)),
        };
        self.ask_ps2(title, text, answers, 0, now);
    }

    fn more_here(&self) -> Option<&More> {
        self.ps2.more.get(self.ps2.at.as_ref()?)
    }

    fn own_ps2(&self) -> Own {
        self.ps2.at.as_ref().and_then(|t| self.ps2.kept.games.get(t)).cloned().unwrap_or_default()
    }

    /// Keep what was chosen for the game whose settings are open.
    fn keep_own(&mut self, own: Own, now: f64) {
        let Some(t) = self.ps2.at.clone() else { return };
        if own.is_empty() {
            self.ps2.kept.games.remove(&t);
        } else {
            self.ps2.kept.games.insert(t, own);
        }
        self.kept_ps2(now);
    }

    fn kept_ps2(&mut self, now: f64) {
        self.play(Sound::Focus);
        self.fx.push(Effect::Ps2(Ask::Save));
        if self.ps2.running.is_some() {
            self.say("This counts from the next time you start a game", now);
        }
    }

    /// What there is to choose from in the lists of PS2 games: name, note, icon.
    pub(crate) fn ps2_choices(&self, p: &Purpose) -> Vec<Line> {
        let one = |label: String, note: &'static str, icon: &str, what| Line { label, note, icon: Some(format!("icon:{icon}")), what };
        match p {
            Purpose::Ps2Folders => std::iter::once(one(t!("Add a folder"), "", "plus", Pick::Browse))
                .chain(self.ps2.kept.folders.iter().enumerate().map(|(i, f)| one(f.to_string_lossy().into_owned(), "Take it off the list", "folder", Pick::Ps2(i))))
                .collect(),
            Purpose::Ps2Codes => {
                let own = self.own_ps2();
                let on = |n: &String| if own.codes.contains(n) { ("On", "tick") } else { ("Off", "grid") };
                self.more_here().into_iter().flat_map(|m| m.codes.others()).enumerate().map(|(i, c)| one(c.name.clone(), on(&c.name).0, on(&c.name).1, Pick::Ps2(i))).chain([one(t!("Add codes from a file"), "", "plus", Pick::Browse)]).collect()
            }
            _ => vec![],
        }
    }

    pub(crate) fn chose_ps2(&mut self, p: Purpose, i: usize, now: f64) {
        match p {
            Purpose::Ps2Folders => {
                let Some(f) = self.ps2.kept.folders.get(i).cloned() else { return };
                self.ask_ps2(
                    t!("Take this folder off the list?"),
                    t!("{} is not looked through any more, and its games are not shown. Nothing on your PC is deleted.", f.display()),
                    vec![("Take it off", Answer::Ps2(Say::Forget(f))), ("Keep it", Answer::Nothing)],
                    1,
                    now,
                );
            }
            Purpose::Ps2Codes => {
                let Some(name) = self.more_here().and_then(|m| m.codes.others().nth(i)).map(|c| c.name.clone()) else { return };
                let mut own = self.own_ps2();
                if !own.codes.remove(&name) {
                    own.codes.insert(name);
                }
                self.keep_own(own, now);
            }
            _ => {}
        }
    }

    /// The settings of a game, from its details.
    pub(crate) fn open_ps2_game(&mut self, target: String, now: f64) {
        self.ps2.at = Some(target);
        self.open_page(Page::Ps2Game, now);
    }

    /// The name of the game whose settings are open.
    pub fn ps2_title(&self) -> &str {
        self.ps2.at.as_ref().and_then(|t| self.games.iter().find(|g| g.target == *t)).map_or("", |g| &g.title)
    }

    pub(crate) fn show_ps2(&self, r: Row) -> Shown {
        let tr = |s: &str| crate::lang::tr(s).into_owned();
        let on = |b: bool| tr(if b { "On" } else { "Off" });
        let (x, k) = (&self.ps2, &self.ps2.kept);
        let (own, more) = (self.own_ps2(), self.more_here());
        let same = || tr("As all games");
        let three = |v: Option<bool>| v.map_or_else(same, on);
        let version = k.build.clone().filter(|_| k.own.is_none()).unwrap_or_default();
        let (icon, label, value, help) = match r {
            Row::Folders => ("folder", "Folders with games", k.folders.len().to_string(), "Games you have copied from your own discs. Folders inside these are looked through as well, and so are those for Xbox 360 games."),
            Row::Pcsx2 => {
                let (label, value) = match (&x.stage, &x.seen.pcsx2) {
                    (Stage::Checking, _) => ("Look for a newer PCSX2", tr("Checking")),
                    (Stage::Loading(p), _) => ("Get PCSX2", format!("{p}%")),
                    (_, None) => ("Get PCSX2", tr("Not here yet")),
                    (_, Some(h)) if !h.ours => ("PCSX2", tr("My own")),
                    (Stage::Failed, _) => ("Look for a newer PCSX2", tr("Did not work")),
                    _ => ("Look for a newer PCSX2", version),
                };
                ("down", label, value, "PCSX2 is the program that plays PS2 games. It is made by other people, and is not a part of RX360. Your memory cards are copied before each update.")
            }
            Row::Bios => {
                let all: Vec<String> = x.seen.bios.iter().map(|r| tr(bios::name(*r))).collect();
                ("info", "BIOS", if all.is_empty() { tr("Not here yet") } else { all.join(", ") }, "The one file every PS2 game needs, copied from your own console. RX360 finds it if it is on this PC, and uses the one that fits the game.")
            }
            Row::Cards => ("person", "Saved games", self.gamertag(), "Everyone who has a profile in RX360 has memory cards of their own, ready to use. Here you can bring one along from another PCSX2."),
            Row::Optimised => ("resume", "Optimised settings", on(k.every.optimised), "Uses what PCSX2 knows about each game: what it needs to run without mistakes, and with a calm picture. Your own choices for a game come first."),
            Row::Faster => ("play", "60 fps if possible", on(k.every.faster), "Uses the code for 60 pictures a second, for each game that has one. That needs a faster PC, and a few games then run too fast."),
            Row::Wide => ("screen", "Widescreen", on(k.every.wide), "Fills a wide screen, for each game that has a code for it. The others keep the shape they had."),
            Row::Quality => ("screen", "Quality", tr(k.every.quality.name()), "Automatic fits the detail to your screen. High and Highest go beyond that, for a fast graphics card. Performance is what the console had."),
            Row::Sharpening => ("brush", "Sharpening", tr(k.every.sharpening.name()), "Sharpen makes edges clearer. Upscale also makes up for a low resolution, and costs a little speed."),
            Row::Vsync => ("resume", "V-Sync", tr(k.every.vsync.name()), "On never shows two pictures at once. Off reacts faster, and suits screens with a changing refresh rate."),
            Row::Graphics => ("grid", "Graphics", tr(k.every.graphics.name()), "How PCSX2 talks to the graphics card. If games look wrong with one of them, try another."),
            Row::AutoUpdate => ("globe", "Update PCSX2 automatically", on(k.auto_update), "Looks for a newer PCSX2 once a day, and puts it in place while no game is open."),
            Row::GoBack => ("refresh", "Go back to the version before", k.before.clone().filter(|_| x.seen.can_go_back).unwrap_or_else(|| tr("None")), "If games run worse after an update. Choose it again to undo it. Saved games are not touched."),
            Row::OwnPcsx2 => ("pencil", "Use my own PCSX2", on(k.own.is_some()), "Plays with a PCSX2 you have set up yourself, with its settings and saved games. RX360 does not update it, or change anything in it."),
            Row::GameOptimised => ("resume", "Optimised settings", three(own.optimised), "Uses what PCSX2 knows about this game: what it needs to run without mistakes, and with a calm picture."),
            Row::GameFaster => {
                let rate = more.and_then(|m| m.codes.faster()).map(|f| f.1);
                let used = own.faster.unwrap_or(k.every.faster);
                let value = match rate {
                    None => tr("None known"),
                    Some(n) if used => t!("{} fps", n),
                    Some(_) => tr("As the game has it"),
                };
                ("play", "Frame rate", value, "A code makes this game run smoother than on the console. That needs a faster PC. If it then plays too fast, go back.")
            }
            Row::GameCodes => {
                let n = more.map_or(0, |m| m.codes.others().count());
                let value = if n == 0 { tr("None known") } else { t!("{} of {} on", more.map_or(0, |m| m.codes.others().filter(|c| own.codes.contains(&c.name)).count()), n) };
                ("grid", "Codes", value, "Other things that can be changed in this game. They come with PCSX2, or from a file of yours.")
            }
            Row::GameWide => ("screen", "Widescreen", if more.is_some_and(|m| m.codes.wide) { three(own.wide) } else { tr("None known") }, "Fills a wide screen with a code for this game, without stretching anything."),
            Row::GameQuality => ("screen", "Quality", own.quality.map_or_else(same, |v| tr(v.name())), "Automatic fits the detail to your screen. High and Highest go beyond that, for a fast graphics card. Performance is what the console had."),
            Row::GameSharpening => ("brush", "Sharpening", own.sharpening.map_or_else(same, |v| tr(v.name())), "Sharpen makes edges clearer. Upscale also makes up for a low resolution, and costs a little speed."),
            Row::GameVsync => ("resume", "V-Sync", own.vsync.map_or_else(same, |v| tr(v.name())), "On never shows two pictures at once. Off reacts faster, and suits screens with a changing refresh rate."),
            Row::GameGraphics => ("grid", "Graphics", own.graphics.map_or_else(same, |v| tr(v.name())), "How PCSX2 talks to the graphics card. If games look wrong with one of them, try another."),
            Row::GameSafer => ("info", "Safer settings", on(own.safer), "For a game that stops or shows mistakes. They are slower or less sharp, but more likely to work."),
            Row::GameNotes => ("globe", "Notes about this game", more.and_then(|m| names::words(m.runs)).map_or(String::new(), tr), "How well it runs, as the people who make PCSX2 have tested it. Opens its page in their wiki, with known problems and what helps."),
            Row::GameReset => ("refresh", "Forget my choices", String::new(), "This game is played with the same settings as all others again."),
        };
        let steps = matches!(
            r,
            Row::Optimised | Row::Faster | Row::Wide | Row::Quality | Row::Sharpening | Row::Vsync | Row::Graphics | Row::AutoUpdate | Row::GameOptimised | Row::GameFaster | Row::GameWide | Row::GameQuality
                | Row::GameSharpening | Row::GameVsync | Row::GameGraphics | Row::GameSafer
        );
        Shown { label, value, help, steps, icon }
    }

    /// Left or right on a row with values.
    pub(crate) fn change_ps2(&mut self, r: Row, forward: bool, now: f64) {
        // Nothing that is changed here would reach a PCSX2 of the user's own.
        if self.ps2.kept.own.is_some() && r != Row::AutoUpdate {
            return self.say("Your own PCSX2 keeps its own settings", now);
        }
        let every = &mut self.ps2.kept.every;
        match r {
            Row::Optimised => every.optimised ^= true,
            Row::Faster => every.faster ^= true,
            Row::Wide => every.wide ^= true,
            Row::Quality => every.quality = every.quality.next(!forward),
            Row::Sharpening => every.sharpening = every.sharpening.next(!forward),
            Row::Vsync => every.vsync = every.vsync.next(!forward),
            Row::Graphics => every.graphics = every.graphics.next(!forward),
            Row::AutoUpdate => self.ps2.kept.auto_update ^= true,
            _ => {
                let all = every.faster;
                let mut own = self.own_ps2();
                let codes = self.more_here().map(|m| &m.codes);
                match r {
                    Row::GameOptimised => own.optimised = turn_on(own.optimised, forward),
                    Row::GameFaster if codes.and_then(|c| c.faster()).is_none() => return self.say("No other frame rate is known for this game", now),
                    Row::GameFaster => own.faster = Some(!own.faster.unwrap_or(all)).filter(|f| *f != all),
                    Row::GameWide if !codes.is_some_and(|c| c.wide) => return self.say("No code for a wide picture is known for this game", now),
                    Row::GameWide => own.wide = turn_on(own.wide, forward),
                    Row::GameQuality => own.quality = turn(own.quality, forward),
                    Row::GameSharpening => own.sharpening = turn(own.sharpening, forward),
                    Row::GameVsync => own.vsync = turn(own.vsync, forward),
                    Row::GameGraphics => own.graphics = turn(own.graphics, forward),
                    Row::GameSafer => own.safer ^= true,
                    _ => return,
                }
                return self.keep_own(own, now);
            }
        }
        self.kept_ps2(now);
    }

    /// A on a row without values.
    pub(crate) fn use_ps2(&mut self, r: Row, now: f64) {
        match r {
            Row::Folders if self.ps2.kept.folders.is_empty() => self.fx.push(Effect::Choose(File::Ps2Folder)),
            Row::Folders => self.open_chooser(Purpose::Ps2Folders, now),
            Row::Pcsx2 => {
                self.ps2.next = None;
                match &self.ps2.seen.pcsx2 {
                    None => self.ask_for_pcsx2(now),
                    Some(h) if !h.ours => self.say("Using your own PCSX2. RX360 does not update it", now),
                    Some(_) if self.ps2.running.is_some() => self.say(t!("Close {} first", self.ps2.running.as_ref().unwrap().1), now),
                    Some(_) if self.getting_pcsx2() => self.say("Getting PCSX2", now),
                    Some(_) => {
                        (self.ps2.stage, self.ps2.by_hand) = (Stage::Checking, true);
                        self.say("Looking for a newer PCSX2", now);
                        self.fx.push(Effect::Ps2(Ask::Update { by_hand: true }));
                    }
                }
            }
            Row::Bios => {
                self.ps2.next = None;
                if self.ps2.seen.bios.is_empty() { self.ask_for_bios(now) } else { self.fx.push(Effect::Choose(File::Bios)) }
            }
            Row::Cards => {
                if let Some((_, title)) = &self.ps2.running {
                    return self.say(t!("Close {} first", title), now);
                }
                if !self.must_sign_in(now) {
                    self.ask_ps2(
                        t!("Bring along a memory card?"),
                        t!("It takes the place of the one {} has now. A copy of that one is kept in the folder pcsx2\\backups.", self.gamertag()),
                        vec![("Choose the file", Answer::Ps2(Say::Card)), ("Not now", Answer::Nothing)],
                        0,
                        now,
                    );
                }
            }
            Row::GoBack => {
                if let Some((_, title)) = &self.ps2.running {
                    return self.say(t!("Close {} first", title), now);
                }
                if !self.ps2.seen.can_go_back {
                    return self.say("There is no version to go back to", now);
                }
                self.ps2.kept.go_back();
                let tag = self.ps2.kept.build.clone().unwrap_or_default();
                note!(Info, "pcsx2.update", "went back a version"; version = tag, from = self.ps2.kept.before.as_deref().unwrap_or("none"));
                self.say(t!("PCSX2 {} is in use now", tag), now);
                self.fx.extend([Effect::Ps2(Ask::Save), Effect::Ps2(Ask::Look)]);
            }
            Row::OwnPcsx2 if self.ps2.kept.own.is_some() => self.ask_ps2(
                t!("Stop using your own PCSX2?"),
                t!("RX360 plays with the PCSX2 it looks after instead. Saved games stay where they are, so those of your own PCSX2 are not in the other one."),
                vec![("Use RX360's", Answer::Ps2(Say::BackToOurs)), ("Choose another one", Answer::Ps2(Say::OwnPcsx2)), ("Leave it", Answer::Nothing)],
                2,
                now,
            ),
            Row::OwnPcsx2 => self.fx.push(Effect::Choose(File::Pcsx2)),
            Row::GameCodes if self.ps2.kept.own.is_some() => self.say("Your own PCSX2 keeps its own settings", now),
            Row::GameCodes if self.more_here().is_none() => self.say("PCSX2 cannot tell which game this is, so there are no codes for it", now),
            Row::GameCodes => self.open_chooser(Purpose::Ps2Codes, now),
            Row::GameNotes => {
                let title: String = self.ps2_title().bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
                self.fx.push(Effect::Open { target: format!("{WIKI}{title}"), args: String::new(), what: What::Link });
            }
            Row::GameReset => {
                self.keep_own(Own::default(), now);
                self.say("It is played like all other games again", now);
            }
            _ => self.change_ps2(r, true, now),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        library::{Game, Source},
        play::Open,
        ps2::{codes, disc::Disc, pcsx2::Here},
        state::{Action, tests::state},
    };

    const GTA: &str = "pcsx2:SLUS-20946";
    const ICO: &str = "pcsx2:SCUS-97113";

    fn game(title: &str, target: &str) -> Game {
        Game { title: title.into(), target: target.into(), source: Source::Ps2, place: Some(format!("C:/Games/{title}.iso").into()), ..Default::default() }
    }
    fn there() -> Event {
        Event::Seen(Box::new(Seen { pcsx2: Some(Here { exe: "x.exe".into(), ours: true }), bios: vec![], can_go_back: false }))
    }
    /// A dashboard with two games, and nothing else yet.
    fn new() -> State {
        let mut s = state();
        s.set_games(vec![game("San Andreas", GTA), game("Ico", ICO)]);
        let codes = codes::read("[Widescreen 16:9]\n[60 FPS]\n[No Blur]\n[Moon Jump]\n");
        s.ps2_event(Event::More([(GTA.to_string(), More { disc: Disc { serial: "SLUS-20946".into(), crc: 1 }, codes, runs: 5 })].into()), 0.0);
        s.take_effects();
        s
    }
    /// One that has all it takes to play.
    pub(crate) fn ready() -> State {
        let mut s = new();
        s.ps2_event(there(), 0.0);
        s.ps2.seen.bios = vec!['A'];
        (s.ps2.looked, s.ps2.kept.taken) = (true, true);
        s.take_effects();
        s
    }
    fn go(s: &mut State, target: &str, now: f64) {
        let r = s.find(target).unwrap();
        s.launch(r, now);
    }
    fn asked(s: &mut State) -> Vec<Ask> {
        s.take_effects().into_iter().filter_map(|e| if let Effect::Ps2(a) = e { Some(a) } else { None }).collect()
    }
    fn answers(s: &State) -> Vec<&'static str> {
        s.question.as_ref().map_or(vec![], |q| q.answers.iter().map(|a| a.0).collect())
    }
    fn say(s: &mut State, what: &str, now: f64) {
        let i = answers(s).iter().position(|a| *a == what).unwrap_or_else(|| panic!("{what}: {:?}", answers(s)));
        s.question.as_mut().unwrap().sel = i;
        s.input(Action::Activate, now);
    }
    fn toast(s: &State) -> &str {
        s.toast.as_ref().map_or("", |t| &t.title)
    }
    fn started(asks: &[Ask]) -> Option<&Start> {
        asks.iter().find_map(|a| if let Ask::Start(s) = a { Some(&**s) } else { None })
    }
    fn window(s: &mut State, windows: &[isize], now: f64) {
        s.set_open(vec![Open { title: "San Andreas".into(), target: Some(GTA.into()), app: false, shared: false, windows: windows.to_vec() }], None, true, now);
    }
    fn ended(code: i32, seconds: u64, why: Option<Why>) -> Event {
        Event::Ended { target: GTA.into(), code: Some(code), seconds, why }
    }

    /// Put everything of these menus on the screen, one after the other.
    pub(crate) fn show_all(mut draw: impl FnMut(&State, f64)) {
        for (kind, rows) in [(Page::Ps2, ALL_GAMES), (Page::Ps2Game, ONE_GAME)] {
            for known in [false, true] {
                for (i, item) in rows.iter().enumerate() {
                    let mut s = if known { ready() } else { new() };
                    s.settings.language = "de".into();
                    if known {
                        s.ps2.kept.switch("a");
                        s.ps2.kept.switch("b");
                        s.ps2.seen.can_go_back = true;
                        s.ps2.seen.bios = vec!['A', 'E', 'J', 'H', 'C', 'X'];
                    } else {
                        s.ps2.more.clear();
                    }
                    s.ps2.at = Some(GTA.into());
                    s.open_page(kind, 1.0);
                    (0..i).for_each(|_| s.input(Action::Down, 2.0));
                    for _ in 0..if s.show_item(*item).steps { 6 } else { 1 } {
                        draw(&s, 3.0);
                        s.input(Action::Activate, 4.0);
                        draw(&s, 5.0);
                        if s.screens.len() != 1 || s.question.is_some() {
                            break;
                        }
                    }
                }
            }
        }
        for runs in 1..=6 {
            let mut s = ready();
            s.ps2.more.get_mut(GTA).unwrap().runs = runs;
            s.open_ps2_game(GTA.into(), 1.0);
            draw(&s, 2.0);
        }
        let mut s = ready();
        for (stage, ours) in [(Stage::Checking, true), (Stage::Failed, true), (Stage::Newest, true), (Stage::Idle, false)] {
            s.ps2.stage = stage;
            s.ps2.seen.pcsx2.as_mut().unwrap().ours = ours;
            s.open_page(Page::Ps2, 1.0);
            draw(&s, 2.0);
        }
        s.ps2.at = Some(GTA.into());
        s.ps2.kept.games.entry(GTA.into()).or_default().codes.insert("No Blur".into());
        for p in [Purpose::Ps2Folders, Purpose::Ps2Codes] {
            s.ps2.kept.folders = vec!["/a".into()];
            s.open_chooser(p, 1.0);
            draw(&s, 2.0);
        }
        s.leave_screens(3.0);
        let r = s.find(GTA).unwrap();
        s.open_details(r, None, 3.0);
        draw(&s, 4.0);
        // Every message there is, by what PCSX2 says.
        for (title, text) in [
            ("Error", "load BIOS"), ("Hardware Check Failed", ""), ("Old Visual C++ Runtime Detected", ""), ("GS", "x"), ("Error", "VM memory"), ("R5900 Exception", ""), ("Startup Error", ""), ("Memory Card Creation Failed", ""),
        ] {
            let mut s = ready();
            s.ps2.running = Some((GTA.into(), "San Andreas".into()));
            match crate::emu::cover::explain(title, text) {
                crate::emu::cover::Say::Tell { title, text } => s.ps2_event(Event::Tells { title, text }, 9.0),
                crate::emu::cover::Say::Stop { title, text, safer } => s.ps2_event(ended(1, 2, Some(Why { runtime: title == "Windows lacks a part", title, text, safer })), 9.0),
                _ => panic!("{title}"),
            }
            assert!(s.question.is_some(), "{title}");
            draw(&s, 10.0);
        }
        // Each question, by what leads to it, and each thing that is said in passing.
        let ways: [fn(&mut State); 22] = [
            |s| {
                *s = new();
                go(s, GTA, 9.0);
            },
            |s| {
                s.ps2.seen.bios.clear();
                go(s, GTA, 9.0);
            },
            |s| {
                s.ps2.running = Some((ICO.into(), "Ico".into()));
                go(s, GTA, 9.0);
            },
            |s| {
                s.ps2.running = Some((GTA.into(), "San Andreas".into()));
                window(s, &[4], 9.0);
                go(s, ICO, 9.0);
            },
            |s| s.ps2_event(ended(1, 2, None), 9.0),
            |s| {
                s.ps2.kept.games.entry(GTA.into()).or_default().safer = true;
                s.ps2_event(ended(1, 2, None), 9.0);
            },
            |s| s.chose_ps2(Purpose::Ps2Folders, 0, 9.0),
            |s| s.use_ps2(Row::Cards, 9.0),
            |s| {
                s.ps2.kept.own = Some("x".into());
                s.use_ps2(Row::OwnPcsx2, 9.0);
            },
            |s| s.ps2_event(Event::Found(1), 9.0),
            |s| {
                s.ps2.counting = true;
                s.ps2_event(Event::Found(2), 9.0);
            },
            |s| {
                s.ps2.running = Some((GTA.into(), "San Andreas".into()));
                s.ps2_event(Event::Saving { target: GTA.into(), window: 1 }, 9.0);
            },
            |s| {
                s.ps2.running = Some((GTA.into(), "San Andreas".into()));
                s.ps2_event(Event::StillSaving { target: GTA.into() }, 9.0);
            },
            |s| s.ps2_event(Event::Bios(Ok(Some('E'))), 9.0),
            |s| s.ps2_event(Event::Bios(Ok(None)), 9.0),
            |s| s.ps2_event(Event::Codes(Ok(Some(3))), 9.0),
            |s| s.ps2_event(Event::Codes(Ok(None)), 9.0),
            |s| s.ps2_event(Event::Card(Ok(())), 9.0),
            |s| s.ps2_event(Event::Looked { bios: vec![], cards: 1 }, 9.0),
            |s| s.own_pcsx2("x".into(), false, 9.0),
            |s| s.own_pcsx2("x".into(), true, 9.0),
            |s| s.answer_ps2(Say::Get, 9.0),
        ];
        for way in ways {
            let mut s = ready();
            s.ps2.kept.folders = vec!["/a".into()];
            way(&mut s);
            draw(&s, 10.0);
        }
    }

    #[test]
    fn from_a_folder_to_playing_with_two_answers() {
        let mut s = new();
        s.open_page(Page::Ps2, 1.0);
        s.input(Action::Activate, 2.0);
        assert!(s.take_effects().contains(&Effect::Choose(File::Ps2Folder)));
        s.ps2_folder("D:/PS2".into(), 3.0);
        assert!(s.take_effects().contains(&Effect::GetArtwork));
        // The games are there, so what is missing for them is asked at once.
        s.ps2_event(Event::Found(2), 4.0);
        assert_eq!((toast(&s), answers(&s)), ("2 PS2 games found", vec!["Get PCSX2", "Use one I have", "Not now"]));
        say(&mut s, "Get PCSX2", 5.0);
        assert_eq!(asked(&mut s), [Ask::Update { by_hand: true }, Ask::Find { who: s.people.current.clone() }], "the BIOS is looked for while it loads");
        s.ps2_event(Event::Loading(50), 6.0);
        s.ps2_event(Event::Looked { bios: vec!['E'], cards: 1 }, 7.0);
        assert!(s.question.is_none() && s.ps2.kept.taken, "there is nothing to ask if it was found");
        s.ps2_event(Event::Installed("v2.6.3".into()), 8.0);
        assert_eq!(s.ps2.kept.build.as_deref(), Some("v2.6.3"));
        assert!(asked(&mut s).contains(&Ask::Look));
        s.ps2.seen = Seen { pcsx2: Some(Here { exe: "x".into(), ours: true }), bios: vec!['E'], can_go_back: false };
        s.leave_screens(9.0);
        go(&mut s, GTA, 10.0);
        let a = asked(&mut s);
        let g = started(&a).unwrap();
        assert_eq!((g.title.as_str(), g.disc.as_ref().unwrap().serial.as_str()), ("San Andreas", "SLUS-20946"));
        assert!(s.live.starting.is_some(), "on the launch screen of every other game");
    }

    #[test]
    fn the_game_that_was_wanted_starts_by_itself() {
        let mut s = new();
        go(&mut s, GTA, 1.0);
        say(&mut s, "Get PCSX2", 2.0);
        assert_eq!(toast(&s), "Getting PCSX2. The game starts when it is there");
        // No BIOS is on this PC. That is asked while it loads, and the download goes on behind the question.
        s.ps2_event(Event::Looked { bios: vec![], cards: 0 }, 3.0);
        assert_eq!(answers(&s), ["Choose the file", "How to get it", "Not now"]);
        s.ps2_event(Event::Installed("v2.6.3".into()), 4.0);
        s.ps2_event(there(), 4.5);
        assert_eq!(answers(&s)[0], "Choose the file", "the question stays");
        say(&mut s, "Choose the file", 5.0);
        assert!(s.take_effects().contains(&Effect::Choose(File::Bios)));
        // A wrong file first.
        s.ps2_event(Event::Bios(Ok(None)), 6.0);
        assert_eq!((toast(&s), answers(&s)[0]), ("That file is no BIOS of a PS2", "Choose the file"));
        say(&mut s, "Choose the file", 7.0);
        s.ps2_event(Event::Bios(Ok(Some('A'))), 8.0);
        assert!(started(&asked(&mut s)).is_some());
    }

    #[test]
    fn a_bios_that_comes_first_waits_for_pcsx2() {
        let mut s = new();
        go(&mut s, GTA, 1.0);
        say(&mut s, "Get PCSX2", 2.0);
        s.ps2_event(Event::Looked { bios: vec![], cards: 0 }, 3.0);
        say(&mut s, "Choose the file", 4.0);
        s.ps2_event(Event::Bios(Ok(Some('A'))), 5.0);
        assert!(started(&asked(&mut s)).is_none());
        s.ps2_event(Event::Installed("v2.6.3".into()), 6.0);
        let Event::Seen(mut seen) = there() else { panic!() };
        seen.bios = vec!['A'];
        s.ps2_event(Event::Seen(seen), 7.0);
        assert!(started(&asked(&mut s)).is_some());
        // Whoever says no is left in peace.
        let mut s = new();
        go(&mut s, GTA, 1.0);
        say(&mut s, "Not now", 2.0);
        s.ps2_event(there(), 3.0);
        assert!(s.question.is_none() && asked(&mut s).is_empty());
    }

    #[test]
    fn a_game_that_is_saving_is_not_hurried() {
        let mut s = ready();
        go(&mut s, GTA, 1.0);
        window(&mut s, &[7], 3.0);
        s.take_effects();
        let o = s.open_as(GTA).unwrap().clone();
        s.close_now(o.clone(), 20.0);
        let fx = s.take_effects();
        assert!(fx.contains(&Effect::Ps2(Ask::Close(GTA.into()))) && !fx.iter().any(|f| matches!(f, Effect::Close(_))), "only its own thread closes it");
        s.ps2_event(Event::Saving { target: GTA.into(), window: 7 }, 21.0);
        assert!(s.take_effects().contains(&Effect::Cover(Some(7))) && toast(&s).contains("still saving"));
        window(&mut s, &[7], 40.0);
        assert!(s.question.is_none(), "nobody is asked to end it now");
        s.set_open(vec![], None, false, 41.0);
        s.ps2_event(ended(0, 30, None), 42.0);
        assert!(s.question.is_none() && s.ps2.running.is_none() && s.take_effects().contains(&Effect::Cover(None)));
        // If it goes on and on, it stays open.
        go(&mut s, GTA, 50.0);
        window(&mut s, &[7], 53.0);
        s.close_now(o, 60.0);
        s.ps2_event(Event::Saving { target: GTA.into(), window: 7 }, 61.0);
        s.take_effects();
        s.ps2_event(Event::StillSaving { target: GTA.into() }, 125.0);
        assert!(s.ps2.running.is_some() && !s.ps2.stopped && s.take_effects().contains(&Effect::Cover(None)));
    }

    #[test]
    fn a_game_that_breaks_can_be_tried_again_with_safer_settings() {
        let mut s = ready();
        go(&mut s, GTA, 1.0);
        s.take_effects();
        s.ps2_event(ended(3, 2, Some(Why { title: "The picture could not be started", text: "x".into(), safer: true, runtime: false })), 4.0);
        assert_eq!(s.question.as_ref().unwrap().title, "The picture could not be started");
        say(&mut s, "Try safer settings", 5.0);
        assert!(s.ps2.kept.games[GTA].safer && started(&asked(&mut s)).is_some());
        s.ps2_event(ended(3, 2, None), 6.0);
        assert_eq!(answers(&s), ["Try again", "Leave it"], "there is nothing safer left");
        say(&mut s, "Leave it", 7.0);
        // Who closed it knows why it ended.
        go(&mut s, GTA, 8.0);
        window(&mut s, &[7], 10.0);
        s.set_open(vec![], None, false, 30.0);
        s.ps2_event(ended(1, 25, None), 34.0);
        assert!(s.question.is_none());
    }

    #[test]
    fn each_game_has_choices_of_its_own() {
        let mut s = ready();
        s.open_ps2_game(GTA.into(), 1.0);
        assert_eq!((s.ps2_title(), s.show_ps2(Row::GameFaster).value.as_str()), ("San Andreas", "As the game has it"));
        s.change_ps2(Row::GameFaster, true, 2.0);
        assert_eq!(s.show_ps2(Row::GameFaster).value, "60 fps");
        s.change_ps2(Row::GameFaster, true, 3.0);
        assert!(s.ps2.kept.games.is_empty(), "what is as for all games takes no room");
        // For all games, and off again for this one.
        s.change_ps2(Row::Faster, true, 4.0);
        assert_eq!(s.show_ps2(Row::GameFaster).value, "60 fps");
        s.change_ps2(Row::GameFaster, true, 5.0);
        assert_eq!((s.ps2.kept.games[GTA].faster, s.show_ps2(Row::GameFaster).value.as_str()), (Some(false), "As the game has it"));
        s.use_ps2(Row::GameCodes, 6.0);
        let all: Vec<_> = s.choices(&Purpose::Ps2Codes).into_iter().map(|c| (c.label, c.note)).collect();
        assert_eq!(all, [("No Blur".to_string(), "Off"), ("Moon Jump".into(), "Off"), ("Add codes from a file".into(), "")]);
        s.chose_ps2(Purpose::Ps2Codes, 0, 7.0);
        assert_eq!((s.choices(&Purpose::Ps2Codes)[0].note, s.show_ps2(Row::GameCodes).value.as_str()), ("On", "1 of 2 on"));
        s.use_ps2(Row::GameReset, 8.0);
        assert!(s.ps2.kept.games.is_empty());
        // One nothing is known of.
        s.ps2.at = Some(ICO.into());
        assert_eq!(s.show_ps2(Row::GameFaster).value, "None known");
        s.change_ps2(Row::GameFaster, true, 9.0);
        assert_eq!(toast(&s), "No other frame rate is known for this game");
        // Nothing here reaches a PCSX2 of the user's own.
        s.own_pcsx2("x".into(), true, 10.0);
        s.change_ps2(Row::Wide, true, 11.0);
        assert!(!s.ps2.kept.every.wide && toast(&s).contains("own settings"));
    }

    #[test]
    fn signing_out_ends_the_game() {
        let mut s = ready();
        go(&mut s, GTA, 1.0);
        s.take_effects();
        s.sign_out(2.0);
        assert!(asked(&mut s).contains(&Ask::Stop(GTA.into())));
    }
}
