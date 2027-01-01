//! What the dashboard does with PS3 games: the way from choosing one to playing it, with the questions there are to ask
//! the first time, and the menus with their settings. It is the same way as for Xbox 360 and PS2 games. Nothing here
//! touches the disk or the network.
use super::{
    config::Own,
    library::More,
    lists,
    rpcs3::{Kept, WEEK},
    sony,
    trophies::Wanted,
    work::{Ask, Event, Help, Seen, Start, Why},
};
use crate::{
    achievements::{Local, Of, Reply},
    audio::Sound,
    library::unix_now,
    lists::{Answer, Choice as Line, File, Pick, Purpose, Question},
    note,
    notice::Notice,
    settings::{Item, Page, Shown},
    state::{Effect, Ref, State, What},
    t,
    xbox::{
        config::Choice,
        menu::{EARLY, NO_RUNTIME, ORDERLY, RUNTIME, Stage, turn},
    },
};
use std::{collections::HashMap, path::PathBuf};

/// Where RPCS3 explains how to copy one's own games, and how to get their keys.
const HOW_GAMES: &str = "https://rpcs3.net/quickstart";
const WIKI: &str = "https://wiki.rpcs3.net/index.php?search=";

/// Everything about PS3 games that the dashboard knows.
#[derive(Clone, Default)]
pub struct Ps3 {
    pub kept: Kept,
    pub seen: Seen,
    pub more: HashMap<String, More>,
    pub stage: Stage,
    /// The game that is being played, by its target, and its title.
    pub running: Option<(String, String)>,
    /// The profile whose saved games it has.
    pub who: String,
    /// To be started as soon as there is everything it needs.
    pub next: Option<String>,
    /// The game whose settings are open.
    pub at: Option<String>,
    /// So many parts of the running game are ready. Nothing once it has begun.
    pub preparing: Option<usize>,
    /// This PC was looked through for Sony's file.
    pub looked: bool,
    looking: bool,
    /// Sony's file, to be put in place once RPCS3 is there.
    file: Option<PathBuf>,
    /// It is being put in place.
    pub putting: bool,
    /// Sony's page is open, and RX360 waits for the download.
    pub waiting: bool,
    by_hand: bool,
    stopped: bool,
    counting: bool,
}

/// What the answers to this module's questions do.
#[derive(Clone, Debug, PartialEq)]
pub enum Say {
    Get,
    OwnRpcs3,
    NotNow,
    /// Open Sony's page, and wait for the file.
    Sony,
    SonyFile,
    Saves,
    HowKey,
    /// Play it although it is known not to work.
    Try(String),
    Again(String),
    Safer(String),
    Runtime,
    Forget(PathBuf),
    BackToOurs,
    Stop(String),
}

/// The rows of the menus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Row {
    Folders,
    Rpcs3,
    Sony,
    Saves,
    Optimised,
    Faster,
    Quality,
    Sharper,
    Vsync,
    Graphics,
    AutoUpdate,
    GoBack,
    OwnRpcs3,
    // Of one game.
    GameOptimised,
    GameFaster,
    GameCodes,
    GameUpdate,
    GameQuality,
    GameSharper,
    GameVsync,
    GameGraphics,
    GameSafer,
    GameNotes,
    GameReset,
}

pub const ALL_GAMES: &[Item] = &[
    Item::Ps3(Row::Folders), Item::Ps3(Row::Rpcs3), Item::Ps3(Row::Sony), Item::Ps3(Row::Saves), Item::Ps3(Row::Optimised), Item::Ps3(Row::Faster), Item::Ps3(Row::Quality), Item::Ps3(Row::Sharper),
    Item::Ps3(Row::Vsync), Item::Ps3(Row::Graphics), Item::Ps3(Row::AutoUpdate), Item::Ps3(Row::GoBack), Item::Ps3(Row::OwnRpcs3),
];
pub const ONE_GAME: &[Item] = &[
    Item::Ps3(Row::GameOptimised), Item::Ps3(Row::GameFaster), Item::Ps3(Row::GameCodes), Item::Ps3(Row::GameUpdate), Item::Ps3(Row::GameQuality), Item::Ps3(Row::GameSharper), Item::Ps3(Row::GameVsync),
    Item::Ps3(Row::GameGraphics), Item::Ps3(Row::GameSafer), Item::Ps3(Row::GameNotes), Item::Ps3(Row::GameReset),
];

pub fn is_ps3(target: &str) -> bool {
    target.starts_with(super::library::PREFIX)
}

fn turn_on(now: Option<bool>, forward: bool) -> Option<bool> {
    let all = [None, Some(true), Some(false)];
    let i = all.iter().position(|a| *a == now).unwrap_or(0);
    all[(i + if forward { 1 } else { 2 }) % 3]
}

impl State {
    fn ask_ps3(&mut self, title: String, text: String, answers: Vec<(&'static str, Answer)>, sel: usize, now: f64) {
        self.question = Some(Question { title, text, answers, sel, opened: now });
    }

    fn free_for_ps3(&self) -> bool {
        self.guide.is_none() && self.question.is_none() && self.live.starting.is_none()
    }

    /// Let go of the game that is running.
    pub(crate) fn end_ps3(&mut self) {
        self.ps3.next = None;
        if let Some((target, _)) = &self.ps3.running {
            self.ps3.stopped = true;
            self.fx.push(Effect::Ps3(Ask::Stop(target.clone())));
            self.stop_following();
        }
    }

    /// Whether the game that is running saves for the one with the dashboard.
    pub(crate) fn plays_ps3(&self) -> bool {
        self.ps3.running.is_some() && self.here() == Some(&*self.ps3.who)
    }

    /// The user wants this closed. True if it is a PS3 game.
    pub(crate) fn close_ps3(&mut self, target: Option<&str>) -> bool {
        let Some((t, _)) = self.ps3.running.as_ref().filter(|r| Some(&*r.0) == target) else { return false };
        self.fx.push(Effect::Ps3(Ask::Close(t.clone())));
        self.ps3.stopped = true;
        true
    }

    fn sets_of(&self, target: &str) -> Vec<String> {
        self.ps3.more.get(target).map(|m| m.sets.clone()).unwrap_or_default()
    }

    /// Who is playing, and the sets of trophies of each game.
    pub(crate) fn ps3_records(&self) -> Option<(String, Vec<(Of, Vec<String>)>)> {
        let who = self.here()?.to_string();
        let all: Vec<_> = self.games_with_records().into_iter().filter(|g| matches!(g.0, Of::Ps3(_))).map(|(of, g)| (of, self.sets_of(&g.target))).collect();
        (!all.is_empty()).then_some((who, all))
    }

    /// What has to be done to show the trophies of this game.
    pub(crate) fn ps3_trophies(&self, of: Of) -> Option<Effect> {
        let g = self.games.iter().find(|g| Of::target(&g.target) == Some(of))?;
        let language = crate::lang::code(&self.settings.language);
        Some(Effect::Ps3Trophies(Wanted { of, who: self.people.current.clone(), sets: self.sets_of(&g.target), place: g.place.clone(), language }))
    }

    /// Whether this is being made ready, which takes as long as it takes.
    pub(crate) fn prepares_ps3(&self, target: &str) -> bool {
        self.ps3.preparing.is_some() && self.ps3.running.as_ref().is_some_and(|r| r.0 == target)
    }

    /// Whether RPCS3 may open a window that nobody should see yet.
    pub fn covers_ps3(&self) -> bool {
        self.ps3.preparing.is_some() && !self.away
    }

    /// What the launch screen says about that, in two lines.
    pub fn ps3_progress(&self, target: &str) -> Option<(String, String)> {
        let n = self.ps3.preparing.filter(|n| *n > 0 && self.prepares_ps3(target))?;
        let parts = if n == 1 { t!("1 part is ready") } else { t!("{} parts are ready", n) };
        Some((t!("Getting the game ready for your PC. This takes a few minutes, and only the first time."), parts))
    }

    /// Start a game, or first see to what is missing for it.
    pub(crate) fn start_ps3(&mut self, r: Ref, now: f64) {
        let g = self.item(r).clone();
        if let Some((target, title)) = self.ps3.running.clone() {
            return match self.open_as(&target).filter(|o| !o.windows.is_empty()).cloned() {
                Some(o) => self.ask_ps3(
                    t!("{} is still open", title),
                    t!("Only one PS3 game can be open at a time. Anything you have not saved in it is lost when it closes."),
                    vec![("Close it", Answer::Close(o.clone())), ("Go to it", Answer::GoTo(o)), ("Leave it open", Answer::Nothing)],
                    1,
                    now,
                ),
                None if self.ps3.preparing.is_some() => self.ask_ps3(
                    t!("{} is getting ready", title),
                    t!("It opens by itself when that is done. What is ready already stays ready, so you can also stop now and go on later."),
                    vec![("Let it go on", Answer::Nothing), ("Close it", Answer::Ps3(Say::Stop(target)))],
                    0,
                    now,
                ),
                None => self.ask_ps3(
                    t!("{} is still open", title),
                    t!("RPCS3 is running, but has no window that RX360 can see. It may still be starting."),
                    vec![("Leave it open", Answer::Nothing), ("Close it", Answer::Ps3(Say::Stop(target)))],
                    0,
                    now,
                ),
            };
        }
        // Saved games belong to someone.
        if self.must_sign_in(now) {
            return;
        }
        let more = self.ps3.more.get(&g.target).cloned().unwrap_or_default();
        if more.locked {
            self.ps3.next = None;
            return self.ask_ps3(
                t!("This game is still locked"),
                t!("It is as it was on the disc, which only its own key can open. Put the key of your disc beside it, with the same name and the ending .dkey. RPCS3's guide tells how to get it."),
                vec![("Open the guide", Answer::Ps3(Say::HowKey)), ("Not now", Answer::Nothing)],
                0,
                now,
            );
        }
        if matches!(more.runs, 1 | 2) && !self.ps3.kept.tried.contains(&g.target) {
            self.ps3.next = None;
            return self.ask_ps3(
                t!("{} does not work yet", g.title),
                t!("The people who make RPCS3 have tested it, and it cannot be played so far. A later version may change that."),
                vec![("Leave it", Answer::Nothing), ("Try it anyway", Answer::Ps3(Say::Try(g.target.clone())))],
                0,
                now,
            );
        }
        self.ps3.next = Some(g.target.clone());
        let Some(here) = self.ps3.seen.rpcs3.clone() else { return self.ask_for_rpcs3(now) };
        if here.ours && self.ps3.seen.sony.is_none() {
            return self.see_to_sony(now);
        }
        self.ps3.next = None;
        let Some(place) = g.place.clone() else { return self.say("Could not open that", now) };
        self.remember(&g.target);
        self.ps3.running = Some((g.target.clone(), g.title.clone()));
        (self.ps3.stopped, self.ps3.who, self.ps3.preparing) = (false, self.people.current.clone(), here.ours.then_some(0));
        let start = Start { title: g.title.clone(), target: g.target.clone(), place, who: self.people.current.clone(), name: self.gamertag(), more };
        self.fx.push(Effect::Ps3(Ask::Start(Box::new(start))));
        self.begin(&g.title, &g.target, false, now);
    }

    /// Go on with the game that was waiting for something.
    fn next_ps3(&mut self, now: f64) {
        // A question is about the same game most likely, and its answer goes on from here. Out of sight, it waits until
        // somebody is back.
        if self.question.is_some() || self.away {
            return;
        }
        let quiet = self.free_for_ps3();
        let Some(t) = self.ps3.next.take() else { return };
        match self.find(&t).filter(|_| quiet) {
            Some(r) => self.start_ps3(r, now),
            None => note!(Info, "ps3.play", "the game that was waiting is not started any more"; game = t, quiet = quiet),
        }
    }

    /// The dashboard is in front again. What had to wait for that goes on.
    pub fn back_ps3(&mut self, now: f64) {
        if self.ps3.next.is_some() && self.ps3.seen.sony.is_some() && self.ps3.seen.rpcs3.is_some() {
            self.next_ps3(now);
        }
    }

    fn getting_rpcs3(&self) -> bool {
        matches!(self.ps3.stage, Stage::Checking | Stage::Loading(_))
    }

    fn ask_for_rpcs3(&mut self, now: f64) {
        if self.getting_rpcs3() {
            self.ps3.by_hand = true;
            if self.ps3.looked && self.ps3.file.is_none() && self.ps3.seen.sony.is_none() && !self.ps3.waiting {
                return self.ask_for_sony(now);
            }
            return self.say("Getting RPCS3. The game starts when it is there", now);
        }
        self.ask_ps3(
            t!("Get RPCS3?"),
            t!("PS3 games are played with RPCS3, a free program by other people. RX360 gets it from its page on GitHub, sets it up and keeps it up to date. It is about 37 MB."),
            vec![("Get RPCS3", Answer::Ps3(Say::Get)), ("Use one I have", Answer::Ps3(Say::OwnRpcs3)), ("Not now", Answer::Ps3(Say::NotNow))],
            0,
            now,
        );
    }

    /// Sony's file is needed now: put it in place if it was found, look for it, or ask.
    fn see_to_sony(&mut self, now: f64) {
        if self.ps3.putting {
            self.say("Putting the file from Sony in place. This takes a minute", now);
        } else if self.ps3.file.is_some() {
            self.put_sony(now);
        } else if self.ps3.looked {
            self.ask_for_sony(now);
        } else {
            self.look_for_sony();
        }
    }

    fn look_for_sony(&mut self) {
        if !std::mem::replace(&mut self.ps3.looking, true) {
            self.fx.push(Effect::Ps3(Ask::Find));
        }
    }

    fn ask_for_sony(&mut self, now: f64) {
        self.ask_ps3(
            t!("One file from Sony"),
            t!("PS3 games need the console's own software. Sony gives it away on its page, about 200 MB. Download it there, and RX360 does the rest as soon as it is on your PC."),
            vec![("Open Sony's page", Answer::Ps3(Say::Sony)), ("I have it already", Answer::Ps3(Say::SonyFile)), ("Not now", Answer::Ps3(Say::NotNow))],
            0,
            now,
        );
    }

    /// Put Sony's file in place, as soon as there is an RPCS3 that can do it.
    fn put_sony(&mut self, now: f64) {
        if self.ps3.putting || !self.ps3.seen.rpcs3.as_ref().is_some_and(|h| h.ours) {
            return;
        }
        if let Some(f) = self.ps3.file.take() {
            self.ps3.putting = true;
            self.say("Putting the file from Sony in place. This takes a minute", now);
            self.fx.push(Effect::Ps3(Ask::Sony(f)));
        }
    }

    pub(crate) fn answer_ps3(&mut self, say: Say, now: f64) {
        match say {
            Say::Get => {
                (self.ps3.by_hand, self.ps3.stage) = (true, Stage::Checking);
                self.say(if self.ps3.next.is_some() { "Getting RPCS3. The game starts when it is there" } else { "Getting RPCS3" }, now);
                self.fx.push(Effect::Ps3(Ask::Update { by_hand: true }));
                // The download takes a moment, which is time enough to see what else is missing.
                if self.ps3.seen.sony.is_none() {
                    self.look_for_sony();
                }
            }
            Say::OwnRpcs3 => self.fx.push(Effect::Choose(File::Rpcs3)),
            Say::NotNow => self.ps3.next = None,
            Say::Sony => {
                self.ps3.waiting = true;
                self.fx.extend([Effect::Ps3(Ask::Wait), Effect::Open { target: sony::PAGE.into(), args: String::new(), what: What::Link }]);
                self.say("RX360 goes on when the file is in your downloads", now);
            }
            Say::SonyFile => self.fx.push(Effect::Choose(File::Sony)),
            Say::Saves => self.fx.push(Effect::Choose(File::Ps3Saves)),
            Say::HowKey => self.fx.push(Effect::Open { target: HOW_GAMES.into(), args: String::new(), what: What::Link }),
            Say::Try(t) => {
                self.ps3.kept.tried.insert(t.clone());
                self.fx.push(Effect::Ps3(Ask::Save));
                self.ps3.next = Some(t);
                self.next_ps3(now);
            }
            Say::Again(t) => {
                self.ps3.next = Some(t);
                self.next_ps3(now);
            }
            Say::Safer(t) => {
                self.ps3.kept.games.entry(t.clone()).or_default().safer = true;
                self.fx.push(Effect::Ps3(Ask::Save));
                self.ps3.next = Some(t);
                self.next_ps3(now);
            }
            Say::Stop(t) => {
                self.ps3.stopped = true;
                self.fx.push(Effect::Ps3(Ask::Stop(t)));
            }
            Say::Runtime => self.fx.push(Effect::Open { target: RUNTIME.into(), args: String::new(), what: What::Link }),
            Say::Forget(f) => {
                self.ps3.kept.folders.retain(|x| *x != f);
                self.say("The folder is off the list", now);
                self.look_for_ps3_games();
            }
            Say::BackToOurs => {
                self.ps3.kept.own = None;
                self.fx.extend([Effect::Ps3(Ask::Save), Effect::Ps3(Ask::Look)]);
                self.say("Using the RPCS3 that RX360 looks after", now);
            }
        }
    }

    fn look_for_ps3_games(&mut self) {
        self.scanning = true;
        self.fx.extend([Effect::Ps3(Ask::Save), Effect::GetArtwork]);
    }

    /// The user chose a folder with games in it.
    pub fn ps3_folder(&mut self, folder: PathBuf, now: f64) {
        let all = &mut self.ps3.kept.folders;
        if all.iter().any(|f| folder.starts_with(f)) {
            return self.say("That folder is on the list already", now);
        }
        // Those inside of it are looked through anyway.
        all.retain(|f| !f.starts_with(&folder));
        all.push(folder);
        // Sony's file may be beside the games.
        (self.ps3.counting, self.ps3.looked) = (true, false);
        self.say("Looking for games and apps", now);
        self.look_for_ps3_games();
    }

    /// The user chose a program of their own. `good` is whether it is an RPCS3 that can be used.
    pub fn own_rpcs3(&mut self, exe: PathBuf, good: bool, now: f64) {
        if !good {
            self.ps3.next = None;
            return self.say("That is no RPCS3 that RX360 can use", now);
        }
        self.ps3.kept.own = Some(exe);
        self.say("Using your own RPCS3. RX360 does not update it", now);
        self.fx.extend([Effect::Ps3(Ask::Save), Effect::Ps3(Ask::Look)]);
    }

    /// The user closed the window to choose a file without choosing one.
    pub fn chose_no_ps3_file(&mut self) {
        self.ps3.next = None;
    }

    fn serial_here(&self) -> Option<String> {
        self.more_ps3().map(|m| m.disc.serial.clone())
    }

    /// Codes from a file, for the game whose settings are open.
    pub fn ps3_codes(&mut self, file: PathBuf) {
        if let Some(serial) = self.serial_here() {
            self.fx.push(Effect::Ps3(Ask::Codes { file, serial }));
        }
    }

    pub fn ps3_package(&mut self, file: PathBuf, now: f64) {
        if let Some(serial) = self.serial_here() {
            self.say("Putting the update in place", now);
            self.fx.push(Effect::Ps3(Ask::Package { file, serial }));
        }
    }

    pub fn ps3_saves(&mut self, from: PathBuf) {
        self.fx.push(Effect::Ps3(Ask::Saves { from, who: self.people.current.clone() }));
    }

    /// The user chose Sony's file.
    pub fn ps3_sony(&mut self, file: PathBuf, now: f64) {
        self.ps3.file = Some(file);
        if self.ps3.seen.rpcs3.is_none() {
            return self.say("That is it. The game starts when RPCS3 is there", now);
        }
        self.put_sony(now);
    }

    /// Look for a newer RPCS3, if that was not done this week. Only once the user has said yes to having it.
    pub fn check_rpcs3(&mut self) {
        let k = &self.ps3.kept;
        let due = unix_now() > k.checked.saturating_add(WEEK);
        if due && k.auto_update && k.own.is_none() && k.build.is_some() && self.ps3.running.is_none() && !self.getting_rpcs3() {
            (self.ps3.stage, self.ps3.by_hand) = (Stage::Checking, false);
            self.fx.push(Effect::Ps3(Ask::Update { by_hand: false }));
        }
    }

    pub fn ps3_event(&mut self, e: Event, now: f64) {
        let by_hand = self.ps3.by_hand;
        match e {
            Event::Seen(s) => {
                self.ps3.seen = *s;
                if let Some(h) = &self.ps3.seen.rpcs3 {
                    if h.ours && self.ps3.seen.sony.is_none() && self.ps3.file.is_some() {
                        self.put_sony(now);
                    } else if !self.ps3.waiting {
                        self.next_ps3(now);
                    }
                }
            }
            Event::Loading(p) => self.ps3.stage = Stage::Loading(p),
            Event::Newest(tag) => {
                self.ps3.stage = Stage::Newest;
                self.checked_rpcs3(0);
                note!(Debug, "rpcs3.update", "nothing newer"; version = tag);
                // Their lists may be new all the same.
                self.fx.push(Effect::GetArtwork);
                if by_hand {
                    self.say("RPCS3 is up to date", now);
                }
            }
            Event::Installed(tag) => {
                self.ps3.stage = Stage::Newest;
                self.ps3.kept.switch(&tag);
                self.checked_rpcs3(0);
                // What is known about each game came with it.
                self.fx.extend([Effect::Ps3(Ask::Look), Effect::GetArtwork]);
                if by_hand && self.question.is_none() {
                    self.say("RPCS3 is ready", now);
                }
            }
            Event::NoRpcs3(why) => {
                self.ps3.stage = Stage::Failed;
                self.ps3.next = None;
                // Most likely there was no network, so it is worth another try in an hour.
                self.checked_rpcs3(WEEK - 3600);
                if by_hand {
                    self.say(t!("RPCS3 was not downloaded: {}", why), now);
                }
            }
            Event::Looked(file) => {
                (self.ps3.looked, self.ps3.looking) = (true, false);
                let missing = file.is_none();
                self.ps3.file = file.or(self.ps3.file.take());
                let wanted = self.ps3.next.is_some() || by_hand && self.getting_rpcs3();
                if missing && self.ps3.file.is_none() {
                    if self.ps3.kept.own.is_none() && self.ps3.seen.sony.is_none() && wanted && !self.away && self.free_for_ps3() {
                        self.ask_for_sony(now);
                    }
                } else {
                    self.put_sony(now);
                }
            }
            Event::Came(file) => {
                self.ps3.waiting = false;
                if self.ps3.seen.sony.is_some() {
                    return;
                }
                self.ps3.file = Some(file);
                // Nobody has to look for RX360 behind the browser.
                self.fx.push(Effect::ShowLauncher);
                if self.ps3.seen.rpcs3.is_some() {
                    self.put_sony(now);
                } else {
                    self.say("That is it. The game starts when RPCS3 is there", now);
                }
            }
            Event::Sony(r) => {
                self.ps3.putting = false;
                match r {
                    Ok(Some(v)) => {
                        self.say("That is it. PS3 games are ready to play", now);
                        self.ps3.seen.sony = Some(v);
                        (self.ps3.waiting, self.ps3.file) = (false, None);
                        self.next_ps3(now);
                    }
                    Ok(None) => {
                        self.say("That is not the file from Sony, or not all of it", now);
                        if self.ps3.next.is_some() && !self.away && self.free_for_ps3() {
                            self.ask_for_sony(now);
                        }
                    }
                    Err(why) => {
                        self.ps3.next = None;
                        self.say(why, now);
                    }
                }
            }
            Event::Package(Ok(Some(v))) => {
                self.say(t!("The game has version {} now", v), now);
                self.fx.push(Effect::GetArtwork);
            }
            Event::Package(Ok(None)) => self.say("That is no update for this game", now),
            Event::Package(Err(why)) | Event::Saves(Err(why)) => self.say(why, now),
            Event::Saves(Ok(0)) => self.say("There are no saved games in that folder", now),
            Event::Saves(Ok(n)) => self.say(if n == 1 { t!("1 saved game is here too now") } else { t!("{} saved games are here too now", n) }, now),
            Event::Codes(Ok(Some(n))) => {
                self.say(if n == 1 { t!("1 code added") } else { t!("{} codes added", n) }, now);
                self.fx.push(Effect::GetArtwork);
            }
            Event::Codes(Ok(None)) => self.say("There are no codes for this game in that file", now),
            Event::Codes(Err(why)) => self.say(t!("The file could not be read: {}", why), now),
            Event::Found(n) => {
                if std::mem::take(&mut self.ps3.counting) {
                    self.say(if n == 1 { t!("1 PS3 game found") } else { t!("{} PS3 games found", n) }, now);
                    // Everything there is to ask is asked now, so that the first game simply starts.
                    if n > 0 && self.ps3.seen.rpcs3.is_none() && !self.away && self.free_for_ps3() && !self.getting_rpcs3() {
                        self.ask_for_rpcs3(now);
                    }
                }
            }
            Event::More(m) => {
                self.ps3.more = m;
                // Now it is known which trophies belong to which game.
                if let Some(p) = self.ps3_records().filter(|p| !p.1.is_empty()) {
                    self.fx.push(Effect::LocalProgress(Local { ps3: Some(p), xbox: None }));
                }
            }
            Event::Trophies { target, who, new, progress } => {
                // How far along a game is belongs to whoever plays it, also while somebody else has their Guide open.
                if let Some(of) = Of::target(&target) {
                    if self.here() == Some(&*who) {
                        self.achievements_reply(Reply::Progress(of, Some(progress)), now);
                    }
                    if let Some(b) = self.behind.as_deref_mut().filter(|b| b.here() == Some(&*who)) {
                        b.achievements_reply(Reply::Progress(of, Some(progress)), now);
                    }
                }
                for (name, grade) in new {
                    self.announce(Notice::trophy(grade, &name), now);
                }
            }
            Event::Preparing { target, parts } => {
                if self.ps3.running.as_ref().is_some_and(|r| r.0 == target) {
                    self.ps3.preparing = Some(parts);
                    self.still_coming(&target, now);
                }
            }
            Event::Ready { target, window } => {
                let Some((_, title)) = self.ps3.running.clone().filter(|r| r.0 == target) else { return };
                self.ps3.preparing = None;
                // On the launch screen it is seen to come. Whoever went on with something else is taken to it.
                if self.live.starting.is_none() && !self.ps3.stopped {
                    self.question = None;
                    self.enter(crate::play::Open { title, target: Some(target), app: false, shared: false, windows: vec![window] }, now);
                }
            }
            Event::NotStarted { target, why } => {
                self.ps3_over(&target);
                self.say(why, now);
            }
            Event::Ended { target, code, seconds, why } => self.ps3_ended(target, code, seconds, why, now),
        }
    }

    fn checked_rpcs3(&mut self, ago: u64) {
        self.ps3.kept.checked = unix_now().saturating_sub(ago);
        self.fx.push(Effect::Ps3(Ask::Save));
    }

    /// It is not being played any more. Whether it ever had a window.
    fn ps3_over(&mut self, target: &str) -> bool {
        (self.ps3.running, self.ps3.preparing) = (None, None);
        let seen = self.was_seen(target);
        if !seen {
            self.launch_failed();
        }
        seen
    }

    fn ps3_ended(&mut self, target: String, code: Option<i32>, seconds: u64, why: Option<Why>, now: f64) {
        let title = self.ps3.running.as_ref().map_or(String::new(), |r| r.1.clone());
        let prepared = self.ps3.preparing.is_some_and(|n| n > 0);
        let closed = self.gone_for(&target, now).is_some_and(|t| t > ORDERLY);
        let meant_to = std::mem::take(&mut self.ps3.stopped) || closed;
        let seen = self.ps3_over(&target);
        let failed = !meant_to && (why.is_some() || prepared || seconds < EARLY && (!seen || code != Some(0)));
        note!(Info, "ps3.play", "what the end of the game means"; game = target, asked_to = meant_to, window_closed_first = closed, had_window = seen, ask_about_it = failed);
        if !failed || self.question.is_some() {
            return;
        }
        let help = why.as_ref().map_or(Help::Safer, |w| w.help);
        if code == Some(NO_RUNTIME) || help == Help::Runtime {
            return self.ask_ps3(
                t!("Something is missing in Windows"),
                t!("RPCS3 needs Microsoft's Visual C++ Redistributable, which is not on this PC or too old. Install it from Microsoft, then start the game again."),
                vec![("Get it from Microsoft", Answer::Ps3(Say::Runtime)), ("Not now", Answer::Nothing)],
                0,
                now,
            );
        }
        let already = self.ps3.kept.games.get(&target).is_some_and(|o| o.safer);
        let ours = self.ps3.seen.rpcs3.as_ref().is_some_and(|h| h.ours);
        let safer = ours && !already && help == Help::Safer;
        let mut answers = vec![("Try again", Answer::Ps3(Say::Again(target.clone()))), ("Leave it", Answer::Nothing)];
        match help {
            Help::Sony if ours => answers[0] = ("Open Sony's page", Answer::Ps3(Say::Sony)),
            Help::Key => answers[0] = ("Open the guide", Answer::Ps3(Say::HowKey)),
            _ if safer => answers.insert(0, ("Try safer settings", Answer::Ps3(Say::Safer(target)))),
            _ => {}
        }
        if help == Help::Sony && ours {
            // Whatever is there is no use.
            self.ps3.seen.sony = None;
        }
        let (title, text) = match why {
            Some(w) => (crate::lang::tr(w.title).into_owned(), crate::lang::tr(w.text).into_owned()),
            None if safer => (t!("{} stopped early", title), t!("RPCS3 ended after {} seconds. Safer settings are slower or less sharp, but more likely to work.", seconds)),
            None => (t!("{} stopped early", title), t!("RPCS3 ended after {} seconds. Not every game works in it. What it said is in the log, under Settings > System.", seconds)),
        };
        self.ask_ps3(title, text, answers, 0, now);
    }

    fn more_ps3(&self) -> Option<&More> {
        self.ps3.more.get(self.ps3.at.as_ref()?)
    }

    fn own_ps3(&self) -> Own {
        self.ps3.at.as_ref().and_then(|t| self.ps3.kept.games.get(t)).cloned().unwrap_or_default()
    }

    /// Keep what was chosen for the game whose settings are open.
    fn keep_own_ps3(&mut self, own: Own, now: f64) {
        let Some(t) = self.ps3.at.clone() else { return };
        if own.is_empty() {
            self.ps3.kept.games.remove(&t);
        } else {
            self.ps3.kept.games.insert(t, own);
        }
        self.kept_ps3(now);
    }

    fn kept_ps3(&mut self, now: f64) {
        self.play(Sound::Focus);
        self.fx.push(Effect::Ps3(Ask::Save));
        if self.ps3.running.is_some() {
            self.say("This counts from the next time you start a game", now);
        }
    }

    /// What there is to choose from in the lists of PS3 games: name, note, icon.
    pub(crate) fn ps3_choices(&self, p: &Purpose) -> Vec<Line> {
        let one = |label: String, note: &'static str, icon: &str, what| Line { label, note, icon: Some(format!("icon:{icon}")), what };
        match p {
            Purpose::Ps3Folders => std::iter::once(one(t!("Add a folder"), "", "plus", Pick::Browse))
                .chain(self.ps3.kept.folders.iter().enumerate().map(|(i, f)| one(f.to_string_lossy().into_owned(), "Take it off the list", "folder", Pick::Ps3(i))))
                .collect(),
            Purpose::Ps3Codes => {
                let own = self.own_ps3();
                let on = |n: &String| if own.codes.contains(n) { ("On", "tick") } else { ("Off", "grid") };
                self.more_ps3().into_iter().flat_map(|m| m.codes.others()).enumerate().map(|(i, c)| one(c.name.clone(), on(&c.name).0, on(&c.name).1, Pick::Ps3(i))).chain([one(t!("Add codes from a file"), "", "plus", Pick::Browse)]).collect()
            }
            _ => vec![],
        }
    }

    pub(crate) fn chose_ps3(&mut self, p: Purpose, i: usize, now: f64) {
        match p {
            Purpose::Ps3Folders => {
                let Some(f) = self.ps3.kept.folders.get(i).cloned() else { return };
                self.ask_ps3(
                    t!("Take this folder off the list?"),
                    t!("{} is not looked through any more, and its games are not shown. Nothing on your PC is deleted.", f.display()),
                    vec![("Take it off", Answer::Ps3(Say::Forget(f))), ("Keep it", Answer::Nothing)],
                    1,
                    now,
                );
            }
            Purpose::Ps3Codes => {
                let Some(m) = self.more_ps3() else { return };
                let Some(c) = m.codes.others().nth(i).cloned() else { return };
                // Of those that exclude each other, the last one counts.
                let rivals: Vec<String> = m.codes.all.iter().filter(|o| !c.group.is_empty() && o.group == c.group && o.name != c.name).map(|o| o.name.clone()).collect();
                let mut own = self.own_ps3();
                if !own.codes.remove(&c.name) {
                    own.codes.retain(|n| !rivals.contains(n));
                    own.codes.insert(c.name);
                }
                self.keep_own_ps3(own, now);
            }
            _ => {}
        }
    }

    /// The settings of a game, from its details.
    pub(crate) fn open_ps3_game(&mut self, target: String, now: f64) {
        self.ps3.at = Some(target);
        self.open_page(Page::Ps3Game, now);
    }

    /// The name of the game whose settings are open.
    pub fn ps3_title(&self) -> &str {
        self.ps3.at.as_ref().and_then(|t| self.games.iter().find(|g| g.target == *t)).map_or("", |g| &g.title)
    }

    pub(crate) fn show_ps3(&self, r: Row) -> Shown {
        let tr = |s: &str| crate::lang::tr(s).into_owned();
        let on = |b: bool| tr(if b { "On" } else { "Off" });
        let (x, k) = (&self.ps3, &self.ps3.kept);
        let (own, more) = (self.own_ps3(), self.more_ps3());
        let same = || tr("As all games");
        let three = |v: Option<bool>| v.map_or_else(same, on);
        let version = k.build.clone().filter(|_| k.own.is_none()).unwrap_or_default();
        let (icon, label, value, help) = match r {
            Row::Folders => ("folder", "Folders with games", k.folders.len().to_string(), "Games you have copied from your own discs, as a folder or as one file. Folders inside these are looked through as well, and so are those for other consoles."),
            Row::Rpcs3 => {
                let (label, value) = match (&x.stage, &x.seen.rpcs3) {
                    (Stage::Checking, _) => ("Look for a newer RPCS3", tr("Checking")),
                    (Stage::Loading(p), _) => ("Get RPCS3", format!("{p}%")),
                    (_, None) => ("Get RPCS3", tr("Not here yet")),
                    (_, Some(h)) if !h.ours => ("RPCS3", tr("My own")),
                    (Stage::Failed, _) => ("Look for a newer RPCS3", tr("Did not work")),
                    _ => ("Look for a newer RPCS3", version),
                };
                ("down", label, value, "RPCS3 is the program that plays PS3 games. It is made by other people, and is not a part of RX360. Your saved games are copied before each update.")
            }
            Row::Sony => {
                let value = match &x.seen.sony {
                    _ if x.putting => tr("One moment"),
                    _ if x.waiting => tr("Waiting for the download"),
                    Some(v) => v.clone(),
                    None => tr("Not here yet"),
                };
                ("info", "The file from Sony", value, "The console's own software, which every PS3 game needs. Sony gives it away on its page. RX360 finds it in your downloads, and puts it in place.")
            }
            Row::Saves => ("person", "Saved games", self.gamertag(), "Everyone who has a profile in RX360 has saved games of their own. Here you can bring some along from another RPCS3."),
            Row::Optimised => ("resume", "Optimised settings", on(k.every.optimised), "Uses what RPCS3's people know about each game: what it needs to run well. Your own choices for a game come first."),
            Row::Faster => ("play", "60 fps if possible", on(k.every.faster), "Uses the code for 60 pictures a second, for each game that has one. That needs a much faster PC."),
            Row::Quality => ("screen", "Quality", tr(k.every.quality.name()), "Automatic fits the detail to your screen. High and Highest go beyond that, for a fast graphics card. Performance is what the console had."),
            Row::Sharper => ("brush", "Sharpening", on(k.every.sharper), "Makes edges clearer, and makes up for a low resolution. It costs a little speed."),
            Row::Vsync => ("resume", "V-Sync", tr(k.every.vsync.name()), "On never shows two pictures at once. Off reacts faster, and suits screens with a changing refresh rate."),
            Row::Graphics => ("grid", "Graphics", tr(k.every.graphics.name()), "How RPCS3 talks to the graphics card. Vulkan is faster nearly everywhere. If games look wrong, try the other."),
            Row::AutoUpdate => ("globe", "Update RPCS3 automatically", on(k.auto_update), "Looks for a newer RPCS3 once a week, and puts it in place while no game is open."),
            Row::GoBack => ("refresh", "Go back to the version before", k.before.clone().filter(|_| x.seen.can_go_back).unwrap_or_else(|| tr("None")), "If games run worse after an update. Choose it again to undo it. Saved games are not touched."),
            Row::OwnRpcs3 => ("pencil", "Use my own RPCS3", on(k.own.is_some()), "Plays with an RPCS3 you have set up yourself, with its settings and saved games. RX360 does not update it, or change anything in it."),
            Row::GameOptimised => ("resume", "Optimised settings", three(own.optimised), "Uses what RPCS3's people know about this game: what it needs to run well."),
            Row::GameFaster => {
                let codes = more.map(|m| &m.codes);
                let value = match codes.and_then(|c| c.faster()) {
                    Some((_, n)) if own.faster.unwrap_or(k.every.faster) => t!("{} fps", n),
                    Some(_) => tr("As the game has it"),
                    None => codes.and_then(|c| c.later.as_ref()).map_or_else(|| tr("None known"), |v| t!("Needs update {}", v)),
                };
                ("play", "Frame rate", value, "A code makes this game run smoother than on the console. That needs a much faster PC. Some codes only work once the game is updated.")
            }
            Row::GameCodes => {
                let n = more.map_or(0, |m| m.codes.others().count());
                let value = if n == 0 { tr("None known") } else { t!("{} of {} on", more.map_or(0, |m| m.codes.others().filter(|c| own.codes.contains(&c.name)).count()), n) };
                ("grid", "Codes", value, "Other things that can be changed in this game. They come from RPCS3's own list, or from a file of yours.")
            }
            Row::GameUpdate => ("down", "Game update", more.map_or(String::new(), |m| m.disc.version.clone()), "The version this game has now. If you have an update for it, as a .pkg file, choose it here."),
            Row::GameQuality => ("screen", "Quality", own.quality.map_or_else(same, |v| tr(v.name())), "Automatic fits the detail to your screen. High and Highest go beyond that, for a fast graphics card. Performance is what the console had."),
            Row::GameSharper => ("brush", "Sharpening", three(own.sharper), "Makes edges clearer, and makes up for a low resolution. It costs a little speed."),
            Row::GameVsync => ("resume", "V-Sync", own.vsync.map_or_else(same, |v| tr(v.name())), "On never shows two pictures at once. Off reacts faster, and suits screens with a changing refresh rate."),
            Row::GameGraphics => ("grid", "Graphics", own.graphics.map_or_else(same, |v| tr(v.name())), "How RPCS3 talks to the graphics card. Vulkan is faster nearly everywhere. If games look wrong, try the other."),
            Row::GameSafer => ("info", "Safer settings", on(own.safer), "For a game that stops or shows mistakes. They are slower or less sharp, but more likely to work."),
            Row::GameNotes => ("globe", "Notes about this game", more.and_then(|m| lists::words(m.runs)).map_or(String::new(), tr), "How well it runs, as the people who make RPCS3 have tested it. Opens its page in their wiki, with known problems and what helps."),
            Row::GameReset => ("refresh", "Forget my choices", String::new(), "This game is played with the same settings as all others again."),
        };
        let steps = matches!(
            r,
            Row::Optimised | Row::Faster | Row::Quality | Row::Sharper | Row::Vsync | Row::Graphics | Row::AutoUpdate | Row::GameOptimised | Row::GameFaster | Row::GameQuality | Row::GameSharper | Row::GameVsync
                | Row::GameGraphics | Row::GameSafer
        );
        Shown { label, value, help, steps, icon }
    }

    /// Left or right on a row with values.
    pub(crate) fn change_ps3(&mut self, r: Row, forward: bool, now: f64) {
        // Nothing that is changed here would reach an RPCS3 of the user's own.
        if self.ps3.kept.own.is_some() && r != Row::AutoUpdate {
            return self.say("Your own RPCS3 keeps its own settings", now);
        }
        let every = &mut self.ps3.kept.every;
        match r {
            Row::Optimised => every.optimised ^= true,
            Row::Faster => every.faster ^= true,
            Row::Quality => every.quality = every.quality.next(!forward),
            Row::Sharper => every.sharper ^= true,
            Row::Vsync => every.vsync = every.vsync.next(!forward),
            Row::Graphics => every.graphics = every.graphics.next(!forward),
            Row::AutoUpdate => self.ps3.kept.auto_update ^= true,
            _ => {
                let all = every.faster;
                let mut own = self.own_ps3();
                let codes = self.more_ps3().map(|m| &m.codes);
                match r {
                    Row::GameOptimised => own.optimised = turn_on(own.optimised, forward),
                    Row::GameFaster if codes.and_then(|c| c.faster()).is_none() => {
                        let later = codes.and_then(|c| c.later.clone());
                        return match later {
                            Some(v) => self.say(t!("That works once the game has update {}", v), now),
                            None => self.say("No other frame rate is known for this game", now),
                        };
                    }
                    Row::GameFaster => own.faster = Some(!own.faster.unwrap_or(all)).filter(|f| *f != all),
                    Row::GameQuality => own.quality = turn(own.quality, forward),
                    Row::GameSharper => own.sharper = turn_on(own.sharper, forward),
                    Row::GameVsync => own.vsync = turn(own.vsync, forward),
                    Row::GameGraphics => own.graphics = turn(own.graphics, forward),
                    Row::GameSafer => own.safer ^= true,
                    _ => return,
                }
                return self.keep_own_ps3(own, now);
            }
        }
        self.kept_ps3(now);
    }

    /// Whether a game is open that this would disturb, which is said then.
    fn busy_ps3(&mut self, now: f64) -> bool {
        let Some((_, title)) = &self.ps3.running else { return false };
        self.say(t!("Close {} first", title), now);
        true
    }

    /// A on a row without values.
    pub(crate) fn use_ps3(&mut self, r: Row, now: f64) {
        match r {
            Row::Folders if self.ps3.kept.folders.is_empty() => self.fx.push(Effect::Choose(File::Ps3Folder)),
            Row::Folders => self.open_chooser(Purpose::Ps3Folders, now),
            Row::Rpcs3 => {
                self.ps3.next = None;
                match self.ps3.seen.rpcs3.as_ref().map(|h| h.ours) {
                    None => self.ask_for_rpcs3(now),
                    Some(false) => self.say("Using your own RPCS3. RX360 does not update it", now),
                    Some(_) if self.busy_ps3(now) => {}
                    Some(_) if self.getting_rpcs3() => self.say("Getting RPCS3", now),
                    Some(_) => {
                        (self.ps3.stage, self.ps3.by_hand) = (Stage::Checking, true);
                        self.say("Looking for a newer RPCS3", now);
                        self.fx.push(Effect::Ps3(Ask::Update { by_hand: true }));
                    }
                }
            }
            Row::Sony => {
                self.ps3.next = None;
                if self.ps3.kept.own.is_some() {
                    return self.say("Your own RPCS3 keeps its own settings", now);
                }
                if self.ps3.seen.rpcs3.is_none() {
                    return self.ask_for_rpcs3(now);
                }
                if !self.busy_ps3(now) {
                    if self.ps3.seen.sony.is_some() { self.ask_for_sony(now) } else { self.see_to_sony(now) }
                }
            }
            Row::Saves if self.ps3.kept.own.is_some() => self.say("Your own RPCS3 keeps its own settings", now),
            Row::Saves => {
                if !self.busy_ps3(now) && !self.must_sign_in(now) {
                    self.ask_ps3(
                        t!("Bring along saved games?"),
                        t!("Choose the folder of the other RPCS3. Its saved games then belong to {}. Those already here stay, and a copy is kept in the folder rpcs3\\backups.", self.gamertag()),
                        vec![("Choose the folder", Answer::Ps3(Say::Saves)), ("Not now", Answer::Nothing)],
                        0,
                        now,
                    );
                }
            }
            Row::GoBack => {
                if self.busy_ps3(now) {
                    return;
                }
                if !self.ps3.seen.can_go_back {
                    return self.say("There is no version to go back to", now);
                }
                self.ps3.kept.go_back();
                let tag = self.ps3.kept.build.clone().unwrap_or_default();
                note!(Info, "rpcs3.update", "went back a version"; version = tag, from = self.ps3.kept.before.as_deref().unwrap_or("none"));
                self.say(t!("RPCS3 {} is in use now", tag), now);
                self.fx.extend([Effect::Ps3(Ask::Save), Effect::Ps3(Ask::Look)]);
            }
            Row::OwnRpcs3 if self.ps3.kept.own.is_some() => self.ask_ps3(
                t!("Stop using your own RPCS3?"),
                t!("RX360 plays with the RPCS3 it looks after instead. Saved games stay where they are, so those of your own RPCS3 are not in the other one."),
                vec![("Use RX360's", Answer::Ps3(Say::BackToOurs)), ("Choose another one", Answer::Ps3(Say::OwnRpcs3)), ("Leave it", Answer::Nothing)],
                2,
                now,
            ),
            Row::OwnRpcs3 => self.fx.push(Effect::Choose(File::Rpcs3)),
            Row::GameCodes | Row::GameUpdate if self.ps3.kept.own.is_some() => self.say("Your own RPCS3 keeps its own settings", now),
            Row::GameCodes => self.open_chooser(Purpose::Ps3Codes, now),
            Row::GameUpdate => {
                if self.ps3.seen.rpcs3.is_none() || self.ps3.seen.sony.is_none() {
                    return self.say("Start the game once first, so that everything it needs is there", now);
                }
                if !self.busy_ps3(now) {
                    self.fx.push(Effect::Choose(File::Ps3Update));
                }
            }
            Row::GameNotes => {
                let title: String = self.ps3_title().bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
                self.fx.push(Effect::Open { target: format!("{WIKI}{title}"), args: String::new(), what: What::Link });
            }
            Row::GameReset => {
                self.keep_own_ps3(Own::default(), now);
                self.say("It is played like all other games again", now);
            }
            _ => self.change_ps3(r, true, now),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        library::{Game, Source},
        play::Open,
        ps3::{codes::tests::sample, disc::Disc, rpcs3::Here, work::explain},
        state::{Action, tests::state},
    };

    const TIDE: &str = "rpcs3:BLUS30443";
    const ROADS: &str = "rpcs3:BCES00569";

    fn game(title: &str, target: &str) -> Game {
        Game { title: title.into(), target: target.into(), source: Source::Ps3, place: Some(format!("C:/Games/{title}").into()), ..Default::default() }
    }
    fn there(sony: bool) -> Event {
        Event::Seen(Box::new(Seen { rpcs3: Some(Here { exe: "x.exe".into(), ours: true }), sony: sony.then(|| "4.92".into()), can_go_back: false }))
    }
    fn more() -> HashMap<String, More> {
        let of = |serial: &str, version: &str, runs| {
            let disc = Disc { serial: serial.into(), version: version.into() };
            (format!("rpcs3:{serial}"), More { disc, codes: sample(serial, version), runs, newest: "01.05".into(), config: "Video:\n  Frame limit: 30\n".into(), locked: false, sets: vec![format!("NPWR0{}_00", &serial[5..])] })
        };
        [of("BLUS30443", "01.02", 4), of("BCES00569", "01.00", 3)].into()
    }
    /// A dashboard with two games, and nothing else yet.
    fn new() -> State {
        let mut s = state();
        s.set_games(vec![game("Iron Tide", TIDE), game("Wide Roads", ROADS)]);
        s.ps3_event(Event::More(more()), 0.0);
        s.take_effects();
        s
    }
    /// One that has all it takes to play.
    pub(crate) fn ready() -> State {
        let mut s = new();
        s.ps3_event(there(true), 0.0);
        s.ps3.looked = true;
        s.take_effects();
        s
    }
    fn go(s: &mut State, target: &str, now: f64) {
        let r = s.find(target).unwrap();
        s.launch(r, now);
    }
    fn asked(s: &mut State) -> Vec<Ask> {
        s.take_effects().into_iter().filter_map(|e| if let Effect::Ps3(a) = e { Some(a) } else { None }).collect()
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
        s.set_open(vec![Open { title: "Iron Tide".into(), target: Some(TIDE.into()), app: false, shared: false, windows: windows.to_vec() }], None, true, now);
    }
    fn ended(code: i32, seconds: u64, why: Option<Why>) -> Event {
        Event::Ended { target: TIDE.into(), code: Some(code), seconds, why }
    }
    fn plays(s: &mut State) {
        s.ps3.running = Some((TIDE.into(), "Iron Tide".into()));
    }

    /// Put everything of these menus on the screen, one after the other.
    pub(crate) fn show_all(mut draw: impl FnMut(&State, f64)) {
        for (kind, rows) in [(Page::Ps3, ALL_GAMES), (Page::Ps3Game, ONE_GAME)] {
            for known in [false, true] {
                for (i, item) in rows.iter().enumerate() {
                    let mut s = if known { ready() } else { new() };
                    s.settings.language = "de".into();
                    if known {
                        s.ps3.kept.switch("a");
                        s.ps3.kept.switch("b");
                        s.ps3.seen.can_go_back = true;
                    } else {
                        s.ps3.more.clear();
                    }
                    s.ps3.at = Some(TIDE.into());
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
        for runs in 1..=4 {
            let mut s = ready();
            s.ps3.more.get_mut(ROADS).unwrap().runs = runs;
            s.open_ps3_game(ROADS.into(), 1.0);
            draw(&s, 2.0);
        }
        let mut s = ready();
        for (stage, ours) in [(Stage::Checking, true), (Stage::Failed, true), (Stage::Newest, true), (Stage::Idle, false)] {
            s.ps3.stage = stage;
            s.ps3.seen.rpcs3.as_mut().unwrap().ours = ours;
            (s.ps3.putting, s.ps3.waiting) = (ours, !ours);
            s.open_page(Page::Ps3, 1.0);
            draw(&s, 2.0);
        }
        s.ps3.at = Some(TIDE.into());
        s.ps3.kept.games.entry(TIDE.into()).or_default().codes.insert("No Blur: \"soft\"".into());
        for p in [Purpose::Ps3Folders, Purpose::Ps3Codes] {
            s.ps3.kept.folders = vec!["/a".into()];
            s.open_chooser(p, 1.0);
            draw(&s, 2.0);
        }
        s.leave_screens(3.0);
        let r = s.find(TIDE).unwrap();
        s.open_details(r, None, 3.0);
        draw(&s, 4.0);
        // Everything RPCS3 can give up with.
        for text in ["Firmware is missing", "Firmware is too old", "Missing decryption key", "Another instance", "vcruntime140.dll", "AVX", "not enough memory", "disk space", "Vulkan", "Invalid file or folder", "Booting failed", "x"] {
            let mut s = ready();
            plays(&mut s);
            s.ps3_event(ended(1, 2, Some(explain(text))), 9.0);
            assert!(s.question.is_some(), "{text}");
            draw(&s, 10.0);
        }
        // Each question, by what leads to it, and each thing that is said in passing.
        let ways: [fn(&mut State); 34] = [
            |s| {
                *s = new();
                go(s, TIDE, 9.0);
            },
            |s| {
                s.ps3.seen.sony = None;
                go(s, TIDE, 9.0);
            },
            |s| {
                s.ps3.more.get_mut(TIDE).unwrap().locked = true;
                go(s, TIDE, 9.0);
            },
            |s| {
                s.ps3.more.get_mut(TIDE).unwrap().runs = 1;
                go(s, TIDE, 9.0);
            },
            |s| {
                plays(s);
                go(s, ROADS, 9.0);
            },
            |s| {
                plays(s);
                s.ps3.preparing = Some(3);
                go(s, ROADS, 9.0);
            },
            |s| {
                plays(s);
                window(s, &[4], 9.0);
                go(s, ROADS, 9.0);
            },
            |s| {
                go(s, TIDE, 9.0);
                s.ps3_event(Event::Preparing { target: TIDE.into(), parts: 1 }, 9.0);
            },
            |s| {
                go(s, TIDE, 9.0);
                s.ps3_event(Event::Preparing { target: TIDE.into(), parts: 24 }, 9.0);
            },
            |s| s.ps3_event(ended(1, 2, None), 9.0),
            |s| {
                s.ps3.kept.games.entry(TIDE.into()).or_default().safer = true;
                s.ps3_event(ended(1, 2, None), 9.0);
            },
            |s| s.chose_ps3(Purpose::Ps3Folders, 0, 9.0),
            |s| s.use_ps3(Row::Saves, 9.0),
            |s| {
                s.ps3.kept.own = Some("x".into());
                s.use_ps3(Row::OwnRpcs3, 9.0);
            },
            |s| {
                s.ps3.counting = true;
                s.ps3_event(Event::Found(1), 9.0);
            },
            |s| {
                s.ps3.counting = true;
                s.ps3_event(Event::Found(2), 9.0);
            },
            |s| {
                s.ps3.seen.sony = None;
                s.ps3_event(Event::Came("x".into()), 9.0);
            },
            |s| {
                *s = new();
                s.ps3_event(Event::Came("x".into()), 9.0);
            },
            |s| s.ps3_event(Event::Sony(Ok(Some("4.92".into()))), 9.0),
            |s| s.ps3_event(Event::Sony(Ok(None)), 9.0),
            |s| s.ps3_event(Event::Package(Ok(Some("01.05".into()))), 9.0),
            |s| s.ps3_event(Event::Package(Ok(None)), 9.0),
            |s| {
                s.ps3.at = Some(TIDE.into());
                s.ps3_package("x".into(), 9.0);
            },
            |s| {
                s.ps3.at = Some(ROADS.into());
                s.change_ps3(Row::GameFaster, true, 9.0);
            },
            |s| {
                s.ps3.at = Some(TIDE.into());
                s.ps3.seen.sony = None;
                s.use_ps3(Row::GameUpdate, 9.0);
            },
            |s| s.ps3_event(Event::Saves(Ok(0)), 9.0),
            |s| s.ps3_event(Event::Saves(Ok(1)), 9.0),
            |s| s.ps3_event(Event::Saves(Ok(3)), 9.0),
            |s| s.ps3_event(Event::Codes(Ok(Some(3))), 9.0),
            |s| s.ps3_event(Event::Installed("v".into()), 9.0),
            |s| s.own_rpcs3("x".into(), false, 9.0),
            |s| s.own_rpcs3("x".into(), true, 9.0),
            |s| s.answer_ps3(Say::Get, 9.0),
            |s| s.answer_ps3(Say::Sony, 9.0),
        ];
        for way in ways {
            let mut s = ready();
            s.ps3.kept.folders = vec!["/a".into()];
            way(&mut s);
            draw(&s, 10.0);
        }
    }

    #[test]
    fn from_a_folder_to_playing_with_sonys_page_in_between() {
        let mut s = new();
        s.open_page(Page::Ps3, 1.0);
        s.input(Action::Activate, 2.0);
        assert!(s.take_effects().contains(&Effect::Choose(File::Ps3Folder)));
        s.ps3_folder("D:/PS3".into(), 3.0);
        s.ps3_event(Event::Found(2), 4.0);
        assert_eq!((toast(&s), answers(&s)), ("2 PS3 games found", vec!["Get RPCS3", "Use one I have", "Not now"]));
        say(&mut s, "Get RPCS3", 5.0);
        assert_eq!(asked(&mut s)[1..], [Ask::Update { by_hand: true }, Ask::Find], "Sony's file is looked for while it loads");
        s.ps3_event(Event::Looked(None), 6.0);
        assert_eq!(answers(&s), ["Open Sony's page", "I have it already", "Not now"]);
        say(&mut s, "Open Sony's page", 7.0);
        let fx = s.take_effects();
        assert!(fx.contains(&Effect::Ps3(Ask::Wait)) && fx.iter().any(|f| matches!(f, Effect::Open { target, .. } if target.starts_with("https://www.playstation.com/"))));
        // The browser is in front now. RPCS3 is there first, and the file comes later.
        s.ps3_event(Event::Installed("0.0.44-1".into()), 8.0);
        s.ps3_event(there(false), 8.5);
        assert!(s.question.is_none(), "nobody is asked again while they see to it");
        s.take_effects();
        s.ps3_event(Event::Came("PS3UPDAT.PUP".into()), 9.0);
        let fx = s.take_effects();
        assert!(fx.contains(&Effect::ShowLauncher) && fx.contains(&Effect::Ps3(Ask::Sony("PS3UPDAT.PUP".into()))));
        s.ps3_event(Event::Sony(Ok(Some("4.92".into()))), 60.0);
        assert_eq!(toast(&s), "That is it. PS3 games are ready to play");
        s.leave_screens(61.0);
        go(&mut s, TIDE, 62.0);
        let a = asked(&mut s);
        let g = started(&a).unwrap();
        assert_eq!((g.title.as_str(), g.more.disc.serial.as_str()), ("Iron Tide", "BLUS30443"));
        assert!(s.live.starting.is_some(), "on the launch screen of every other game");
    }

    #[test]
    fn the_game_that_was_wanted_starts_by_itself() {
        // Everything is found on this PC.
        let mut s = new();
        go(&mut s, TIDE, 1.0);
        say(&mut s, "Get RPCS3", 2.0);
        s.ps3_event(Event::Looked(Some("a.pup".into())), 3.0);
        assert!(s.question.is_none(), "there is nothing to ask");
        s.ps3_event(Event::Installed("0.0.44-1".into()), 4.0);
        s.take_effects();
        s.ps3_event(there(false), 5.0);
        assert_eq!(asked(&mut s), [Ask::Sony("a.pup".into())]);
        s.ps3_event(Event::Sony(Ok(Some("4.92".into()))), 6.0);
        assert!(started(&asked(&mut s)).is_some());
        // The one who downloads it is somewhere else when it is done.
        let mut s = ready();
        s.ps3.seen.sony = None;
        go(&mut s, TIDE, 1.0);
        say(&mut s, "Open Sony's page", 2.0);
        s.away = true;
        s.ps3_event(Event::Came("a.pup".into()), 3.0);
        s.ps3_event(Event::Sony(Ok(Some("4.92".into()))), 4.0);
        assert!(started(&asked(&mut s)).is_none() && s.ps3.next.is_some());
        s.away = false;
        s.back_ps3(5.0);
        assert!(started(&asked(&mut s)).is_some());
    }

    #[test]
    fn a_wrong_file_is_asked_for_again_and_no_is_no() {
        let mut s = ready();
        s.ps3.seen.sony = None;
        go(&mut s, TIDE, 1.0);
        say(&mut s, "I have it already", 2.0);
        assert!(s.take_effects().contains(&Effect::Choose(File::Sony)));
        s.ps3_sony("x.txt".into(), 3.0);
        s.ps3_event(Event::Sony(Ok(None)), 4.0);
        assert_eq!(answers(&s)[0], "Open Sony's page");
        say(&mut s, "Not now", 5.0);
        s.take_effects();
        s.ps3_event(there(true), 6.0);
        assert!(s.question.is_none() && asked(&mut s).is_empty());
    }

    #[test]
    fn trophies_are_told_of_and_listed() {
        let mut s = ready();
        let of = Of::target(TIDE).unwrap();
        let r = s.find(TIDE).unwrap();
        s.open_details(r, None, 1.0);
        let Some(crate::shelf::Screen::Details(d)) = s.screens.last() else { panic!() };
        let i = s.details_rows(d).iter().position(|r| matches!(r.2, crate::shelf::Do::Achievements)).unwrap();
        (0..i).for_each(|_| s.input(Action::Down, 1.5));
        s.take_effects();
        s.input(Action::Activate, 2.0);
        let fx = s.take_effects();
        let Some(Effect::Ps3Trophies(w)) = fx.iter().find(|e| matches!(e, Effect::Ps3Trophies(_))) else { panic!("{fx:?}") };
        assert_eq!((w.of, &*w.who, w.sets.len(), w.place.is_some()), (of, &*s.people.current, 1, true));
        // Without a key for Steam, they are in the list of all games.
        s.open_all_achievements(3.0);
        let fx = s.take_effects();
        assert!(fx.iter().any(|e| matches!(e, Effect::LocalProgress(l) if l.ps3.as_ref().is_some_and(|p| p.1.iter().any(|g| g.0 == of && g.1.len() == 1)))), "{fx:?}");
        s.achievements_reply(Reply::Local(vec![(of, Some((1, 4)))]), 3.1);
        assert!(s.achievements.all_stage() == crate::achievements::Stage::Ready && s.achievement_games().iter().any(|g| g.0 == of));
        // While playing, the ones who unlock something are told, and it counts for them.
        plays(&mut s);
        let won = |who: &str, n| Event::Trophies { target: TIDE.into(), who: who.into(), new: vec![("Salt".into(), Some(crate::achievements::Grade::Gold))], progress: (n, 4) };
        s.toast = None;
        let me = s.people.current.clone();
        s.ps3_event(won(&me, 2), 20.0);
        assert_eq!(s.toast.as_ref().map(|t| (&*t.title, &*t.text)), Some(("Achievement unlocked", "Gold - Salt")));
        assert_eq!(s.achievements.games[&of], Some((2, 4)));
        s.ps3_event(won("somebody else", 3), 30.0);
        assert_eq!(s.achievements.games[&of], Some((2, 4)));
    }

    #[test]
    fn getting_ready_is_waited_for() {
        let mut s = ready();
        go(&mut s, TIDE, 1.0);
        s.ps3_event(Event::Preparing { target: TIDE.into(), parts: 12 }, 100.0);
        assert!(s.ps3_progress(TIDE).unwrap().1.contains("12"));
        s.play_tick(900.0);
        assert!(s.live.starting.as_ref().is_some_and(|l| l.leaving.is_none()), "however long it takes");
        // A window that RPCS3 opens by now is not the game yet.
        window(&mut s, &[7], 900.5);
        assert!(s.covers_ps3() && s.live.starting.as_ref().is_some_and(|l| l.leaving.is_none()) && s.live.open.is_empty());
        // Left with B, it opens all the same.
        s.input(Action::Back, 901.0);
        s.play_tick(903.0);
        assert!(s.live.starting.is_none());
        go(&mut s, TIDE, 904.0);
        assert_eq!(answers(&s), ["Let it go on", "Close it"]);
        say(&mut s, "Let it go on", 905.0);
        s.take_effects();
        s.ps3_event(Event::Ready { target: TIDE.into(), window: 7 }, 950.0);
        assert!(s.take_effects().iter().any(|f| matches!(f, Effect::Enter { window: 7, .. })));
        assert!(s.ps3_progress(TIDE).is_none() && !s.covers_ps3());
        window(&mut s, &[7], 951.0);
        let o = s.open_as(TIDE).unwrap().clone();
        s.close_now(o, 990.0);
        assert!(asked(&mut s).contains(&Ask::Close(TIDE.into())));
        s.set_open(vec![], None, false, 995.0);
        s.ps3_event(ended(0, 300, None), 996.0);
        assert!(s.question.is_none() && s.ps3.running.is_none());
    }

    #[test]
    fn games_that_cannot_work_say_so_first() {
        let mut s = ready();
        s.ps3.more.get_mut(TIDE).unwrap().locked = true;
        go(&mut s, TIDE, 1.0);
        assert_eq!(answers(&s), ["Open the guide", "Not now"]);
        say(&mut s, "Not now", 2.0);
        s.ps3.more.get_mut(TIDE).unwrap().locked = false;
        s.ps3.more.get_mut(TIDE).unwrap().runs = 1;
        go(&mut s, TIDE, 3.0);
        say(&mut s, "Try it anyway", 4.0);
        assert!(started(&asked(&mut s)).is_some() && s.ps3.kept.tried.contains(TIDE));
        s.ps3_event(ended(1, 3, Some(explain("x"))), 8.0);
        say(&mut s, "Try safer settings", 9.0);
        assert!(s.ps3.kept.games[TIDE].safer && started(&asked(&mut s)).is_some(), "it is not asked twice");
        s.ps3_event(ended(1, 3, Some(explain("Firmware is missing"))), 12.0);
        assert_eq!(answers(&s), ["Open Sony's page", "Leave it"]);
    }

    #[test]
    fn each_game_has_choices_of_its_own() {
        let mut s = ready();
        s.open_ps3_game(TIDE.into(), 1.0);
        assert_eq!((s.ps3_title(), s.show_ps3(Row::GameFaster).value.as_str()), ("Iron Tide", "As the game has it"));
        s.change_ps3(Row::GameFaster, true, 2.0);
        assert_eq!(s.show_ps3(Row::GameFaster).value, "60 fps");
        s.change_ps3(Row::GameFaster, true, 3.0);
        assert!(s.ps3.kept.games.is_empty(), "what is as for all games takes no room");
        s.use_ps3(Row::GameCodes, 4.0);
        s.chose_ps3(Purpose::Ps3Codes, 0, 5.0);
        assert_eq!((s.choices(&Purpose::Ps3Codes)[0].note, s.show_ps3(Row::GameCodes).value.as_str()), ("On", "1 of 1 on"));
        s.use_ps3(Row::GameReset, 6.0);
        assert!(s.ps3.kept.games.is_empty());
        // One whose code needs an update.
        s.ps3.at = Some(ROADS.into());
        assert_eq!(s.show_ps3(Row::GameFaster).value, "Needs update 01.05");
        s.change_ps3(Row::GameFaster, true, 7.0);
        assert!(toast(&s).contains("01.05"));
        s.take_effects();
        s.use_ps3(Row::GameUpdate, 8.0);
        assert!(s.take_effects().contains(&Effect::Choose(File::Ps3Update)));
        s.ps3_package("a.pkg".into(), 9.0);
        assert_eq!(asked(&mut s), [Ask::Package { file: "a.pkg".into(), serial: "BCES00569".into() }]);
        // Nothing here reaches an RPCS3 of the user's own.
        s.own_rpcs3("x".into(), true, 10.0);
        s.change_ps3(Row::Sharper, true, 11.0);
        assert!(!s.ps3.kept.every.sharper && toast(&s).contains("own settings"));
    }

    #[test]
    fn signing_out_ends_the_game() {
        let mut s = ready();
        go(&mut s, TIDE, 1.0);
        s.take_effects();
        s.sign_out(2.0);
        assert!(asked(&mut s).contains(&Ask::Stop(TIDE.into())));
    }
}
