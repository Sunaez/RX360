//! What the dashboard does with Xbox 360 games: the way from choosing one to playing it, with the
//! questions there are to ask the first time, and the menus with their settings. As with the rest of the
//! state, nothing here touches the disk or the network.
use super::{
    config::{self, Choice, Known, Own},
    library,
    pages::Read,
    profile,
    work::{Ask, Event, Id, Seen, Start},
    xenia::{DAY, Kept},
};
use crate::{
    achievements::{Of, Reply},
    audio::Sound,
    library::unix_now,
    lists::{Answer, EntryFor, File, Pick, Purpose, Question},
    note,
    notice::Notice,
    settings::{Item, Page, Shown},
    shelf::Screen,
    state::{Effect, Ref, State, What},
    t,
};
use std::{collections::HashMap, path::PathBuf};

const HOME: &str = "https://github.com/A1eNaz/Xenia-Game-Settings/wiki";
/// Microsoft's own address for what programs made with its tools need, Xenia among them.
pub(crate) const RUNTIME: &str = "https://aka.ms/vc14/vc_redist.x64.exe";
/// What Windows says when that is missing.
pub(crate) const NO_RUNTIME: i32 = 0xC000_0135u32 as i32;
/// A game that ends sooner than this, in seconds, and with an error, most likely never got going.
pub(crate) const EARLY: u64 = 120;
/// Seconds between the window and the program going, from which on someone must have closed it.
pub(crate) const ORDERLY: f64 = 0.8;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Idle,
    Checking,
    /// So many in a hundred.
    Loading(u8),
    Newest,
    Failed,
}

/// Everything about Xbox 360 games that the dashboard knows.
#[derive(Clone, Default)]
pub struct Xbox {
    pub kept: Kept,
    pub seen: Seen,
    pub known: Known,
    pub pages: HashMap<String, Read>,
    pub stage: Stage,
    /// The game that is being played, by its target, and its title.
    pub running: Option<(String, String)>,
    /// Which of the profiles here are signed in in it.
    pub players: Vec<String>,
    /// To be started as soon as there is a Xenia, and a profile for it.
    pub next: Option<String>,
    /// The game whose settings are open.
    pub at: Option<String>,
    /// The profile that is being filled in.
    pub form: Id,
    /// The user asked for this, and wants to hear how it went.
    by_hand: bool,
    /// They ended the game themselves, however that looks to Windows.
    stopped: bool,
    /// Whose profile is being made in Xenia.
    making: Option<String>,
    /// New gamertags, by the number of the profile, for when the game is over that has them open.
    renames: HashMap<String, String>,
    /// They chose a folder, and want to hear what is in it.
    counting: bool,
}

/// What can be answered to the questions about Xbox 360 games.
#[derive(Clone, Debug, PartialEq)]
pub enum Say {
    Get,
    OwnXenia,
    NotNow,
    NewProfile,
    PickProfile,
    ChangeProfile,
    Again(String),
    Safer(String),
    Runtime,
    Forget(PathBuf),
    BackToOurs,
    /// End a Xenia without a window.
    Stop(String),
}

/// The rows of the menus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Row {
    Folders,
    Xenia,
    Profile,
    Optimised,
    Quality,
    Sharpening,
    Vsync,
    Graphics,
    SignIn,
    AutoUpdate,
    GoBack,
    OwnXenia,
    // Of one game.
    GameOptimised,
    GameFrames,
    GameQuality,
    GameSharpening,
    GameVsync,
    GameGraphics,
    GameSafer,
    GameNotes,
    GameReset,
    // Of a new profile.
    Gamertag,
    Country,
    Language,
    Make,
}

pub const ALL_GAMES: &[Item] = &[
    Item::Xbox(Row::Folders), Item::Xbox(Row::Xenia), Item::Xbox(Row::Profile), Item::Xbox(Row::Optimised), Item::Xbox(Row::Quality), Item::Xbox(Row::Sharpening),
    Item::Xbox(Row::Vsync), Item::Xbox(Row::Graphics), Item::Xbox(Row::SignIn), Item::Xbox(Row::AutoUpdate), Item::Xbox(Row::GoBack), Item::Xbox(Row::OwnXenia),
];
pub const ONE_GAME: &[Item] = &[
    Item::Xbox(Row::GameOptimised), Item::Xbox(Row::GameFrames), Item::Xbox(Row::GameQuality), Item::Xbox(Row::GameSharpening), Item::Xbox(Row::GameVsync),
    Item::Xbox(Row::GameGraphics), Item::Xbox(Row::GameSafer), Item::Xbox(Row::GameNotes), Item::Xbox(Row::GameReset),
];
pub const FORM: &[Item] = &[Item::Xbox(Row::Gamertag), Item::Xbox(Row::Country), Item::Xbox(Row::Language), Item::Xbox(Row::Make)];

/// The next of the choices for one game, of which the first is to do the same as for all games.
pub(crate) fn turn<T: Choice>(now: Option<T>, forward: bool) -> Option<T> {
    let all: Vec<Option<T>> = std::iter::once(None).chain(T::ALL.iter().map(|c| Some(*c))).collect();
    let (i, n) = (all.iter().position(|a| *a == now).unwrap_or(0), all.len());
    all[if forward { (i + 1) % n } else { (i + n - 1) % n }]
}

impl State {
    fn put_question(&mut self, title: String, text: String, answers: Vec<(&'static str, Answer)>, sel: usize, now: f64) {
        self.question = Some(Question { title, text, answers, sel, opened: now });
    }

    /// Who the one using the dashboard is in Xbox 360 games.
    pub fn xbox_id(&self) -> Option<&Id> {
        self.people.list.iter().find(|p| p.id == self.people.current).filter(|_| !self.signed_out)?.xbox.as_ref()
    }

    /// What someone with this name starts with. Windows knows the country, and the language is the one here.
    pub(crate) fn default_xbox(&self, name: &str) -> Id {
        let code = crate::lang::code(&self.settings.language);
        // Languages of the user's own have a name instead of a code. Windows' is the best guess then.
        let language = if crate::lang::LANGUAGES.iter().any(|l| l.0 == code) { code } else { crate::platform::language() };
        Id { xuid: String::new(), gamertag: profile::suggest(name), country: profile::country(&crate::platform::country()), language: profile::language(&language) }
    }

    /// Write the profile into Xenia, if there is one that is not there yet, and a Xenia.
    pub(crate) fn make_pending(&mut self) {
        // A Xenia that is running would not know a profile that is made beside it.
        if self.xbox.making.is_some() || self.xbox.running.is_some() || self.xbox.seen.xenia.is_none() {
            return;
        }
        // Whoever has the dashboard comes first, then the others who are signed in.
        let new = |who: &str| self.people.list.iter().find(|p| p.id == who)?.xbox.clone().filter(|i| i.xuid.is_empty());
        let next = self.here().into_iter().chain(self.players().into_iter().flatten()).find_map(|w| Some((w.to_string(), new(w)?)));
        if let Some((who, id)) = next {
            self.xbox.making = Some(who.clone());
            self.fx.push(Effect::Xbox(Ask::Make { who, id }));
        }
    }

    /// Whether the game that is running has the one with the dashboard signed in.
    pub(crate) fn plays(&self) -> bool {
        self.xbox.running.is_some() && (self.xbox.players.is_empty() || self.here().is_some_and(|me| self.xbox.players.iter().any(|p| p == me)))
    }

    /// Let go of the game that is running, whatever it is doing.
    pub(crate) fn end_xbox(&mut self) {
        self.xbox.next = None;
        if let Some((target, _)) = &self.xbox.running {
            self.xbox.stopped = true;
            self.fx.push(Effect::Xbox(Ask::Stop(target.clone())));
            self.stop_following();
        }
    }

    /// Whether that game is on its way out already.
    pub(crate) fn xbox_ending(&self) -> bool {
        self.xbox.stopped
    }

    /// The user wants this closed, or does not want that any more.
    pub(crate) fn meant_to_close(&mut self, target: Option<&str>, yes: bool) {
        if self.xbox.running.as_ref().is_some_and(|r| Some(&*r.0) == target) {
            self.xbox.stopped = yes;
        }
    }

    /// Where the games write down the achievements of the one using the dashboard.
    pub(crate) fn xbox_records(&self) -> Option<PathBuf> {
        let id = profile::Xuid::parse(&self.xbox_id()?.xuid)?;
        Some(profile::package(&self.xbox.seen.xenia.as_ref()?.content, id))
    }

    pub(crate) fn set_xbox_id(&mut self, id: Id) {
        self.set_xbox_of(&self.people.current.clone(), id);
    }

    pub(crate) fn set_xbox_of(&mut self, who: &str, id: Id) {
        if let Some(p) = self.people.list.iter_mut().find(|p| p.id == who) {
            p.xbox = Some(id);
            self.fx.push(Effect::SavePeople);
        }
    }

    /// Start a game, or first see to what is missing for it.
    pub(crate) fn start_xbox(&mut self, r: Ref, now: f64) {
        let g = self.item(r).clone();
        if let Some((target, title)) = self.xbox.running.clone() {
            // Two at once would write to the same profile.
            return match self.open_as(&target).filter(|o| !o.windows.is_empty()).cloned() {
                Some(o) => self.put_question(
                    t!("{} is still open", title),
                    t!("Only one Xbox 360 game can be open at a time. Anything you have not saved in it is lost when it closes."),
                    vec![("Close it", Answer::Close(o.clone())), ("Go to it", Answer::GoTo(o)), ("Leave it open", Answer::Nothing)],
                    1,
                    now,
                ),
                None => self.put_question(
                    t!("{} is still open", title),
                    t!("Xenia is running, but has no window that RX360 can see. It may still be starting."),
                    vec![("Leave it open", Answer::Nothing), ("Close it", Answer::Xbox(Say::Stop(target)))],
                    0,
                    now,
                ),
            };
        }
        // Saved games belong to someone.
        if self.must_sign_in(now) {
            return;
        }
        self.xbox.next = Some(g.target.clone());
        if self.xbox.seen.xenia.is_none() {
            return self.ask_for_xenia(now);
        }
        let Some(id) = self.xbox_id().cloned() else {
            // Only someone who has saved games in Xenia already has anything to choose.
            return if self.free_profiles().is_empty() { self.make_mine() } else { self.ask_for_profile(now) };
        };
        if id.xuid.is_empty() {
            // The game starts once it is there.
            return self.make_pending();
        }
        // The others who are signed in play as themselves too.
        let players: Vec<String> = self.players().into_iter().flatten().map(String::from).collect();
        for who in &players {
            match self.people.list.iter().find(|p| p.id == *who).map(|p| &p.xbox) {
                Some(None) => {
                    let id = self.default_xbox(&self.name_of(who));
                    self.set_xbox_of(who, id);
                    return self.make_pending();
                }
                Some(Some(i)) if i.xuid.is_empty() => return self.make_pending(),
                _ => {}
            }
        }
        let slots = self.players().map(|who| self.people.list.iter().find(|p| Some(&*p.id) == who)?.xbox.clone());
        self.xbox.next = None;
        let Some(file) = g.place.clone() else { return self.say("Could not open that", now) };
        self.remember(&g.target);
        self.xbox.running = Some((g.target.clone(), g.title.clone()));
        self.xbox.players = players;
        let xinput = !self.pads_elsewhere && self.pads.is_some_and(|p| p.iter().any(Option::is_some));
        self.xbox.stopped = false;
        self.fx.push(Effect::Xbox(Ask::Start(Box::new(Start { title: g.title.clone(), target: g.target.clone(), file, id, players: slots, everyone: self.known_to_xenia(), xinput, notices: self.settings.notices }))));
        self.begin(&g.title, &g.target, false, now);
    }

    /// Go on with the game that was waiting for something.
    fn start_next(&mut self, now: f64) {
        let quiet = !self.away && self.guide.is_none() && self.question.is_none() && self.live.starting.is_none();
        let Some(t) = self.xbox.next.take() else { return };
        match self.find(&t).filter(|_| quiet) {
            Some(r) => self.start_xbox(r, now),
            None => note!(Info, "xbox.play", "the game that was waiting is not started any more"; game = t, quiet = quiet),
        }
    }

    fn ask_for_xenia(&mut self, now: f64) {
        if matches!(self.xbox.stage, Stage::Checking | Stage::Loading(_)) {
            self.xbox.by_hand = true;
            return self.say("Getting Xenia. The game starts when it is there", now);
        }
        self.put_question(
            t!("Get Xenia?"),
            t!("Xbox 360 games are played with Xenia, a free program by other people. RX360 gets it from its page on GitHub, sets it up and keeps it up to date. It is about 4 MB."),
            vec![("Get Xenia", Answer::Xbox(Say::Get)), ("Use one I have", Answer::Xbox(Say::OwnXenia)), ("Not now", Answer::Xbox(Say::NotNow))],
            0,
            now,
        );
    }

    /// Profiles that are in Xenia and belong to nobody here.
    pub fn free_profiles(&self) -> Vec<&profile::Found> {
        let taken = |x: &str| self.people.list.iter().filter_map(|p| p.xbox.as_ref()).any(|i| i.xuid == x);
        self.xbox.seen.profiles.iter().filter(|p| !taken(&p.id.to_string())).collect()
    }

    /// A profile with the name of the one here, without anything to ask.
    fn make_mine(&mut self) {
        self.set_xbox_id(self.default_xbox(&self.gamertag()));
        self.make_pending();
    }

    /// There are profiles in Xenia that nobody here has. One of them may be theirs.
    fn ask_for_profile(&mut self, now: f64) {
        let answers = vec![("Make a new one", Answer::Xbox(Say::NewProfile)), ("Use one that is in Xenia", Answer::Xbox(Say::PickProfile)), ("Not now", Answer::Xbox(Say::NotNow))];
        let text = t!("There are profiles in Xenia already, with saved games of their own. Use one of them for {}, or make a new one?", self.gamertag());
        self.put_question(t!("Your Xbox 360 profile"), text, answers, 0, now);
    }

    /// The menu to fill in a profile. What is known already is there, and the button to make it is selected.
    fn open_form(&mut self, now: f64) {
        let old = self.xbox_id().cloned();
        self.xbox.form = old.unwrap_or_else(|| self.default_xbox(&self.gamertag()));
        self.open_page(Page::XboxProfile, now);
        if let Some(Screen::Settings(_, l)) = self.screens.last_mut() {
            l.sel = FORM.len() - 1;
        }
    }

    pub(crate) fn answer_xbox(&mut self, say: Say, now: f64) {
        match say {
            Say::Get => {
                (self.xbox.by_hand, self.xbox.stage) = (true, Stage::Checking);
                self.say(if self.xbox.next.is_some() { "Getting Xenia. The game starts when it is there" } else { "Getting Xenia" }, now);
                self.fx.push(Effect::Xbox(Ask::Update { by_hand: true }));
            }
            Say::OwnXenia => self.fx.push(Effect::Choose(File::Xenia)),
            Say::NotNow => self.xbox.next = None,
            Say::NewProfile => self.make_mine(),
            Say::ChangeProfile => self.open_form(now),
            Say::PickProfile => self.open_chooser(Purpose::XboxProfile, now),
            Say::Again(t) => {
                self.xbox.next = Some(t);
                self.start_next(now);
            }
            Say::Safer(t) => {
                self.xbox.kept.games.entry(t.clone()).or_default().safer = true;
                self.fx.push(Effect::Xbox(Ask::Save));
                self.xbox.next = Some(t);
                self.start_next(now);
            }
            Say::Stop(t) => {
                self.xbox.stopped = true;
                self.fx.push(Effect::Xbox(Ask::Stop(t)));
            }
            Say::Runtime => self.fx.push(Effect::Open { target: RUNTIME.into(), args: String::new(), what: What::Link }),
            Say::Forget(f) => {
                self.xbox.kept.folders.retain(|x| *x != f);
                self.say("The folder is off the list", now);
                self.look_for_xbox_games();
            }
            Say::BackToOurs => {
                self.xbox.kept.own = None;
                self.fx.extend([Effect::Xbox(Ask::Save), Effect::Xbox(Ask::Look)]);
                self.say("Using the Xenia that RX360 looks after", now);
            }
        }
    }

    fn look_for_xbox_games(&mut self) {
        self.scanning = true;
        self.fx.extend([Effect::Xbox(Ask::Save), Effect::GetArtwork]);
    }

    /// The user chose a folder with games in it.
    pub fn xbox_folder(&mut self, folder: PathBuf, now: f64) {
        let all = &mut self.xbox.kept.folders;
        if all.iter().any(|f| folder.starts_with(f)) {
            return self.say("That folder is on the list already", now);
        }
        // Those inside of it are looked through anyway.
        all.retain(|f| !f.starts_with(&folder));
        all.push(folder);
        self.xbox.counting = true;
        self.say("Looking for games and apps", now);
        self.look_for_xbox_games();
    }

    /// The user chose a program of their own. `good` is whether it is a Xenia that can be used.
    pub fn own_xenia(&mut self, exe: PathBuf, good: bool, now: f64) {
        if !good {
            self.xbox.next = None;
            return self.say("That is no Xenia that RX360 can use", now);
        }
        self.xbox.kept.own = Some(exe);
        self.say("Using your own Xenia. RX360 does not update it", now);
        self.fx.extend([Effect::Xbox(Ask::Save), Effect::Xbox(Ask::Look)]);
    }

    /// Look for a newer Xenia, if that was not done today. Only once the user has said yes to having it.
    pub fn check_xenia(&mut self) {
        let k = &self.xbox.kept;
        let due = unix_now() > k.checked.saturating_add(DAY);
        if due && k.auto_update && k.own.is_none() && k.build.is_some() && self.xbox.running.is_none() && !matches!(self.xbox.stage, Stage::Checking | Stage::Loading(_)) {
            (self.xbox.stage, self.xbox.by_hand) = (Stage::Checking, false);
            self.fx.push(Effect::Xbox(Ask::Update { by_hand: false }));
        }
    }

    pub fn xbox_event(&mut self, e: Event, now: f64) {
        let by_hand = self.xbox.by_hand;
        match e {
            Event::Seen(s) => {
                self.xbox.seen = *s;
                if self.xbox.seen.xenia.is_some() {
                    self.start_next(now);
                    self.make_pending();
                }
            }
            Event::Known(k) => self.xbox.known = k,
            Event::Loading(p) => self.xbox.stage = Stage::Loading(p),
            Event::Newest(tag) => {
                self.xbox.stage = Stage::Newest;
                self.checked_xenia(0);
                note!(Debug, "xenia.update", "nothing newer"; version = tag);
                if by_hand {
                    self.say("Xenia is up to date", now);
                }
            }
            Event::Installed(tag) => {
                self.xbox.stage = Stage::Newest;
                self.xbox.kept.switch(&tag);
                self.checked_xenia(0);
                self.fx.push(Effect::Xbox(Ask::Look));
                if by_hand {
                    self.say("Xenia is ready", now);
                }
            }
            Event::NoXenia(why) => {
                self.xbox.stage = Stage::Failed;
                self.xbox.next = None;
                // Most likely there was no network, so it is worth another try in an hour.
                self.checked_xenia(DAY - 3600);
                if by_hand {
                    self.say(t!("Xenia was not downloaded: {}", why), now);
                }
            }
            Event::Found(n) => {
                self.scanning = false;
                if std::mem::take(&mut self.xbox.counting) {
                    self.say(if n == 1 { t!("1 Xbox 360 game found") } else { t!("{} Xbox 360 games found", n) }, now);
                }
            }
            Event::Pages(p) => self.xbox.pages = p,
            Event::Made { who, made: Ok(id) } => {
                self.xbox.making = None;
                self.set_xbox_of(&who, id);
                self.fx.push(Effect::Xbox(Ask::Look));
                if who == self.people.current && !self.signed_out {
                    self.leave_form(now);
                    self.say("Your Xbox 360 profile is ready", now);
                    self.start_next(now);
                } else if self.pad_of(&who).is_some() {
                    // Theirs was all that was missing.
                    self.start_next(now);
                }
                // Someone else may have come in the meantime.
                self.make_pending();
            }
            Event::Made { made: Err(why), .. } => {
                (self.xbox.making, self.xbox.next) = (None, None);
                self.say(t!("The profile was not made: {}", why), now);
            }
            Event::Renamed { xuid, renamed: Ok(gamertag) } => {
                let whose = self.people.list.iter().find(|p| p.xbox.as_ref().is_some_and(|i| i.xuid == xuid)).cloned();
                if let Some((who, id)) = whose.and_then(|p| Some((p.id, p.xbox?))) {
                    self.set_xbox_of(&who, Id { gamertag, ..id });
                }
                self.fx.push(Effect::Xbox(Ask::Look));
                self.leave_form(now);
                self.say("Your gamertag is changed", now);
            }
            Event::Renamed { renamed: Err(why), .. } => self.say(t!("The gamertag was not changed: {}", why), now),
            // The window code knows which controller it was, and has asked already.
            Event::Asks(_) => {}
            Event::Answered { target, now: r } => self.joined(target, r, now),
            Event::NotStarted { target, why } => {
                self.over(&target);
                self.say(why, now);
            }
            Event::Unlocked { game, who, player, new, progress } => {
                // How far along a game is belongs to whoever plays it, also while somebody else has their Guide open.
                let theirs = |s: &State| s.here().is_some_and(|me| s.people.list.iter().any(|p| p.id == me && p.xbox.as_ref().is_some_and(|x| super::profile::Xuid::parse(&x.xuid) == Some(who))));
                if theirs(self) {
                    self.achievements_reply(Reply::Progress(Of::Xbox(game), Some(progress)), now);
                }
                if let Some(b) = self.behind.as_deref_mut().filter(|b| theirs(b)) {
                    b.achievements_reply(Reply::Progress(Of::Xbox(game), Some(progress)), now);
                }
                for (name, score) in new {
                    self.announce(Notice::achievement(player, &name, score), now);
                }
            }
            Event::Ended { target, code, seconds } => self.xbox_ended(target, code, seconds, now),
        }
    }

    fn checked_xenia(&mut self, ago: u64) {
        self.xbox.kept.checked = unix_now().saturating_sub(ago);
        self.fx.push(Effect::Xbox(Ask::Save));
    }

    fn leave_form(&mut self, now: f64) {
        while matches!(self.screens.last(), Some(Screen::Settings(Page::XboxProfile, _) | Screen::Chooser(Purpose::XboxProfile | Purpose::Country | Purpose::GameLanguage, _))) {
            self.pop_screen(now);
        }
    }

    /// It is not being played any more. Whether it ever had a window.
    fn over(&mut self, target: &str) -> bool {
        self.xbox.running = None;
        self.xbox.players.clear();
        self.fx.extend(self.xbox.renames.drain().map(|(xuid, gamertag)| Effect::Xbox(Ask::Rename { xuid, gamertag })));
        let seen = self.was_seen(target);
        if !seen {
            self.launch_failed();
        }
        seen
    }

    fn xbox_ended(&mut self, target: String, code: Option<i32>, seconds: u64, now: f64) {
        let title = self.xbox.running.as_ref().map_or(String::new(), |r| r.1.clone());
        // Whoever closes the window of Xenia itself means to as well. It then takes a while to end, and often
        // ends with an error. When it breaks, its window goes together with it.
        let closed = self.gone_for(&target, now).is_some_and(|t| t > ORDERLY);
        let meant_to = std::mem::take(&mut self.xbox.stopped) || closed;
        self.stop_joining(now);
        let seen = self.over(&target);
        let failed = !meant_to && seconds < EARLY && (!seen || code != Some(0));
        note!(Info, "xbox.play", "what the end of the game means"; game = target, asked_to = meant_to, window_closed_first = closed, had_window = seen, ask_about_it = failed);
        if !failed || self.question.is_some() {
            return;
        }
        if code == Some(NO_RUNTIME) {
            return self.put_question(
                t!("Something is missing in Windows"),
                t!("Xenia needs Microsoft's Visual C++ Redistributable, which is not on this PC. Install it from Microsoft, then start the game again."),
                vec![("Get it from Microsoft", Answer::Xbox(Say::Runtime)), ("Not now", Answer::Nothing)],
                0,
                now,
            );
        }
        let own = self.xbox.kept.games.get(&target).cloned().unwrap_or_default();
        let page = self.xbox.pages.get(&target).map(|r| r.page.clone());
        let mut answers = vec![("Try again", Answer::Xbox(Say::Again(target.clone()))), ("Leave it", Answer::Nothing)];
        let safer = config::can_be_safer(&self.xbox.known, &self.xbox.kept.every, page.as_deref(), &own);
        if safer {
            answers.insert(0, ("Try safer settings", Answer::Xbox(Say::Safer(target))));
        }
        let text = if safer {
            t!("Xenia ended after {} seconds. Safer settings are slower or less sharp, but more likely to work.", seconds)
        } else {
            t!("Xenia ended after {} seconds. Not every game works in it yet. What it said is in the log, under Settings > System.", seconds)
        };
        self.put_question(t!("{} stopped early", title), text, answers, 0, now);
    }

    /// The gamertag that belongs to the name of the profile, if that is what it was called.
    pub(crate) fn follow_name(&mut self, before: &str, now: f64) {
        let new = profile::suggest(&self.gamertag());
        let same = self.xbox_id().is_some_and(|i| i.gamertag == profile::suggest(before) && i.gamertag != new);
        if same {
            self.rename_xbox(new, now);
        }
    }

    fn rename_xbox(&mut self, gamertag: String, now: f64) {
        let Some(id) = self.xbox_id().cloned() else { return };
        let xuid = id.xuid.clone();
        if xuid.is_empty() {
            return self.set_xbox_id(Id { gamertag, ..id });
        }
        if let Some((_, title)) = &self.xbox.running {
            // Xenia has it open, and would write the old one back.
            let text = t!("Your gamertag changes when {} is closed", title);
            self.xbox.renames.insert(xuid, gamertag);
            return self.say(text, now);
        }
        self.fx.push(Effect::Xbox(Ask::Rename { xuid, gamertag }));
    }

    /// A gamertag was typed.
    pub(crate) fn typed_gamertag(&mut self, text: String, now: f64) {
        match profile::wrong(&text) {
            Some(why) => self.say(why, now),
            None => self.xbox.form.gamertag = text,
        }
    }

    /// What there is to choose from in the lists of Xbox 360 games: name, note, icon.
    pub(crate) fn xbox_choices(&self, p: &Purpose) -> Vec<crate::lists::Choice> {
        let one = |label: String, note, icon: &str, what| crate::lists::Choice { label, note, icon: Some(format!("icon:{icon}")), what };
        let mark = |on: bool| if on { "play" } else { "globe" };
        match p {
            Purpose::XboxFolders => std::iter::once(one(t!("Add a folder"), "", "plus", Pick::Browse))
                .chain(self.xbox.kept.folders.iter().enumerate().map(|(i, f)| one(f.to_string_lossy().into_owned(), "Take it off the list", "folder", Pick::Xbox(i))))
                .collect(),
            Purpose::XboxProfile => self.free_profiles().iter().enumerate().map(|(i, f)| one(f.gamertag.clone(), "", "person", Pick::Xbox(i))).collect(),
            Purpose::Country => profile::COUNTRIES.iter().enumerate().map(|(i, c)| one(c.2.into(), "", mark(c.0 == self.xbox.form.country), Pick::Xbox(i))).collect(),
            Purpose::GameLanguage => profile::LANGUAGES.iter().enumerate().map(|(i, l)| one(l.2.into(), "", mark(l.0 == self.xbox.form.language), Pick::Xbox(i))).collect(),
            _ => vec![],
        }
    }

    pub(crate) fn chose_xbox(&mut self, p: Purpose, i: usize, now: f64) {
        match p {
            Purpose::XboxFolders => {
                let Some(f) = self.xbox.kept.folders.get(i).cloned() else { return };
                self.put_question(
                    t!("Take this folder off the list?"),
                    t!("{} is not looked through any more, and its games are not shown. Nothing on your PC is deleted.", f.display()),
                    vec![("Take it off", Answer::Xbox(Say::Forget(f))), ("Keep it", Answer::Nothing)],
                    1,
                    now,
                );
            }
            Purpose::XboxProfile => {
                let Some(f) = self.free_profiles().get(i).map(|f| (*f).clone()) else { return };
                let code = crate::platform::language();
                let old = self.xbox_id().cloned().unwrap_or_else(|| Id { country: profile::country(&crate::platform::country()), language: profile::language(&code), ..Default::default() });
                self.say(t!("You are {} in Xbox 360 games now", f.gamertag), now);
                self.set_xbox_id(Id { xuid: f.id.to_string(), gamertag: f.gamertag, ..old });
                self.leave_form(now);
                self.start_next(now);
            }
            Purpose::Country => {
                self.xbox.form.country = profile::COUNTRIES[i].0;
                self.pop_screen(now);
            }
            Purpose::GameLanguage => {
                self.xbox.form.language = profile::LANGUAGES[i].0;
                self.pop_screen(now);
            }
            _ => {}
        }
    }

    /// The settings of a game, from its details.
    pub(crate) fn open_xbox_game(&mut self, target: String, now: f64) {
        self.xbox.at = Some(target);
        self.open_page(Page::XboxGame, now);
    }

    /// The name of the game whose settings are open.
    pub fn xbox_title(&self) -> &str {
        self.xbox.at.as_ref().and_then(|t| self.games.iter().find(|g| g.target == *t)).map_or("", |g| &g.title)
    }

    fn page_here(&self) -> Option<&Read> {
        self.xbox.pages.get(self.xbox.at.as_ref()?)
    }

    fn own_here(&self) -> Own {
        self.xbox.at.as_ref().and_then(|t| self.xbox.kept.games.get(t)).cloned().unwrap_or_default()
    }

    pub(crate) fn show_xbox(&self, r: Row) -> Shown {
        let tr = |s: &str| crate::lang::tr(s).into_owned();
        let on = |b: bool| tr(if b { "On" } else { "Off" });
        let (x, k) = (&self.xbox, &self.xbox.kept);
        let (own, page) = (self.own_here(), self.page_here());
        let same = || tr("As all games");
        let id = self.xbox_id();
        let editing = id.is_some();
        let version = k.build.clone().filter(|_| k.own.is_none()).unwrap_or_default();
        let (icon, label, value, help) = match r {
            Row::Folders => ("folder", "Folders with games", k.folders.len().to_string(), "Games you have copied from your own discs, or downloads of the console. Folders inside these are looked through as well."),
            Row::Xenia => {
                let (label, value) = match (&x.stage, &x.seen.xenia) {
                    (Stage::Checking, _) => ("Look for a newer Xenia", tr("Checking")),
                    (Stage::Loading(p), _) => ("Get Xenia", format!("{p}%")),
                    (_, None) => ("Get Xenia", tr("Not here yet")),
                    (_, Some(h)) if !h.ours => ("Xenia", tr("My own")),
                    (Stage::Failed, _) => ("Look for a newer Xenia", tr("Did not work")),
                    _ => ("Look for a newer Xenia", version),
                };
                ("down", label, value, "Xenia is the program that plays Xbox 360 games. It is made by other people, and is not a part of RX360. Your profiles are copied before each update.")
            }
            Row::Profile => ("person", "Xbox 360 profile", id.map_or_else(|| tr("Not set up"), |i| i.gamertag.clone()), "Who you are in Xbox 360 games. Everyone who has a profile in RX360 has one of their own, with their own saved games. It has the same name."),
            Row::Optimised => ("resume", "Optimised settings", on(k.every.optimised), "Uses the settings that A1eNaz's list has for each game: what it needs to run well or without mistakes. Your own choices for a game come first."),
            Row::Quality => ("screen", "Quality", tr(k.every.quality.name()), "High and Highest draw games in two or three times the detail, for a fast graphics card. Performance is for a slow one."),
            Row::Sharpening => ("brush", "Sharpening", tr(k.every.sharpening.name()), "Sharpen makes edges clearer. Upscale also makes up for a low resolution, and costs a little speed."),
            Row::Vsync => ("resume", "V-Sync", tr(k.every.vsync.name()), "On never shows two pictures at once. Off reacts faster, and suits screens with a changing refresh rate."),
            Row::Graphics => ("grid", "Graphics", tr(k.every.graphics.name()), "How Xenia talks to the graphics card. If games look wrong with one of them, try the other."),
            Row::SignIn => ("person", "Ask who is playing like the Guide", on(k.ask), "When a game wants someone to sign in, RX360 asks in a window of its own, and tells Xenia. Turn this off if a game runs slower with it. It counts from the next start of a game."),
            Row::AutoUpdate => ("globe", "Update Xenia automatically", on(k.auto_update), "Looks for a newer Xenia once a day, and puts it in place while no game is open."),
            Row::GoBack => ("refresh", "Go back to the version before", k.before.clone().filter(|_| x.seen.can_go_back).unwrap_or_else(|| tr("None")), "If games run worse after an update. Choose it again to undo it. Saved games are not touched."),
            Row::OwnXenia => ("pencil", "Use my own Xenia", on(k.own.is_some()), "Plays with a Xenia Canary you have set up yourself, with its profiles and saved games. RX360 does not update it, or change its settings."),
            Row::GameOptimised => {
                let used = own.optimised.unwrap_or(k.every.optimised);
                let n = page.map_or(0, |p| p.page.good.iter().map(|g| g.lines.len()).sum::<usize>());
                let value = match (own.optimised, page) {
                    (_, None) => tr("None known"),
                    (None, _) if used => t!("As all games ({})", n),
                    (None, _) => same(),
                    (Some(true), _) => t!("On ({})", n),
                    (Some(false), _) => on(false),
                };
                ("resume", "Optimised settings", value, "How many settings A1eNaz's list has for this game, and whether they are used.")
            }
            Row::GameFrames => {
                let name = |f: u32| if f == 0 { tr("As fast as it can") } else { t!("Up to {} fps", f) };
                let value = own.frames_of(page.map(|p| &*p.page)).map_or_else(|| tr("As the game has it"), |f| name(f.most.unwrap_or(0)));
                ("play", "Frame rate", value, "Some games can run faster than they did on the console. Others then play too fast, so go back if this one does.")
            }
            Row::GameQuality => ("screen", "Quality", own.quality.map_or_else(same, |v| tr(v.name())), "High and Highest draw games in two or three times the detail, for a fast graphics card. Performance is for a slow one."),
            Row::GameSharpening => ("brush", "Sharpening", own.sharpening.map_or_else(same, |v| tr(v.name())), "Sharpen makes edges clearer. Upscale also makes up for a low resolution, and costs a little speed."),
            Row::GameVsync => ("resume", "V-Sync", own.vsync.map_or_else(same, |v| tr(v.name())), "On never shows two pictures at once. Off reacts faster, and suits screens with a changing refresh rate."),
            Row::GameGraphics => ("grid", "Graphics", own.graphics.map_or_else(same, |v| tr(v.name())), "How Xenia talks to the graphics card. If games look wrong with one of them, try the other."),
            Row::GameSafer => ("info", "Safer settings", on(own.safer), "For a game that stops or shows mistakes. They are slower or less sharp, but more likely to work."),
            Row::GameNotes => ("globe", "Notes about this game", String::new(), "Opens the page of A1eNaz's list where the optimised settings are from, with known problems and what helps."),
            Row::GameReset => ("refresh", "Forget my choices", String::new(), "This game is played with the same settings as all others again."),
            Row::Gamertag => ("pencil", "Gamertag", x.form.gamertag.clone(), "Your name in Xbox 360 games. Up to 15 letters and numbers. It does not have to be the one you had on the console."),
            Row::Country => ("globe", "Country", profile::COUNTRIES.iter().find(|c| c.0 == x.form.country).map_or("", |c| c.2).into(), "Some games ask the console where it is, for their prices, ages or texts."),
            Row::Language => ("globe", "Language of games", profile::LANGUAGES.iter().find(|l| l.0 == x.form.language).map_or("", |l| l.2).into(), "Games that have this language use it, from the second time you play. Others stay in English."),
            Row::Make => ("person", if editing { "Save" } else { "Make my profile" }, String::new(), "It is made on this PC, and stays on it. It starts with no achievements and no gamerscore, like any new one."),
        };
        let steps = matches!(
            r,
            Row::Optimised | Row::Quality | Row::Sharpening | Row::Vsync | Row::Graphics | Row::SignIn | Row::AutoUpdate | Row::GameOptimised | Row::GameFrames | Row::GameQuality | Row::GameSharpening | Row::GameVsync
                | Row::GameGraphics | Row::GameSafer
        );
        Shown { label, value, help, steps, icon }
    }

    /// Left or right on a row with values.
    pub(crate) fn change_xbox(&mut self, r: Row, forward: bool, now: f64) {
        let page = self.page_here().map(|r| r.page.clone());
        let known = self.xbox.known.clone();
        let every = &mut self.xbox.kept.every;
        match r {
            Row::Optimised => every.optimised ^= true,
            Row::Quality => every.quality = every.quality.next(!forward),
            Row::Sharpening => every.sharpening = every.sharpening.next(!forward),
            Row::Vsync => every.vsync = every.vsync.next(!forward),
            Row::Graphics => every.graphics = every.graphics.next(!forward),
            Row::SignIn => self.xbox.kept.ask ^= true,
            Row::AutoUpdate => self.xbox.kept.auto_update ^= true,
            _ => {
                let Some(target) = self.xbox.at.clone() else { return };
                let every = every.clone();
                let mut own = self.own_here();
                match r {
                    Row::GameOptimised if page.is_none() => return self.say("A1eNaz's list does not have this game yet", now),
                    Row::GameOptimised => {
                        let all = [None, Some(true), Some(false)];
                        let i = all.iter().position(|a| *a == own.optimised).unwrap_or(0);
                        own.optimised = all[(i + if forward { 1 } else { 2 }) % 3];
                    }
                    Row::GameFrames => {
                        let rates: Vec<Option<u32>> = std::iter::once(None).chain(page.iter().flat_map(|p| &p.frames).map(|f| Some(f.most.unwrap_or(0)))).collect();
                        if rates.len() == 1 {
                            return self.say("No other frame rate is known for this game", now);
                        }
                        let i = rates.iter().position(|f| *f == own.frames).unwrap_or(0);
                        own.frames = rates[(i + if forward { 1 } else { rates.len() - 1 }) % rates.len()];
                    }
                    Row::GameQuality => own.quality = turn(own.quality, forward),
                    Row::GameSharpening => own.sharpening = turn(own.sharpening, forward),
                    Row::GameVsync => own.vsync = turn(own.vsync, forward),
                    Row::GameGraphics => own.graphics = turn(own.graphics, forward),
                    Row::GameSafer => {
                        if !own.safer && !config::can_be_safer(&known, &every, page.as_deref(), &own) {
                            return self.say("Nothing safer is known for this game", now);
                        }
                        own.safer ^= true;
                    }
                    _ => return,
                }
                if own.is_empty() {
                    self.xbox.kept.games.remove(&target);
                } else {
                    self.xbox.kept.games.insert(target, own);
                }
            }
        }
        self.play(Sound::Focus);
        self.fx.push(Effect::Xbox(Ask::Save));
        if self.xbox.running.is_some() {
            self.say("This counts from the next time you start a game", now);
        }
    }

    /// A on a row without values.
    pub(crate) fn use_xbox(&mut self, r: Row, now: f64) {
        match r {
            Row::Folders if self.xbox.kept.folders.is_empty() => self.fx.push(Effect::Choose(File::XboxFolder)),
            Row::Folders => self.open_chooser(Purpose::XboxFolders, now),
            Row::Xenia => {
                self.xbox.next = None;
                match &self.xbox.seen.xenia {
                    None => self.ask_for_xenia(now),
                    Some(h) if !h.ours => self.say("Using your own Xenia. RX360 does not update it", now),
                    Some(_) if self.xbox.running.is_some() => self.say(t!("Close {} first", self.xbox.running.as_ref().unwrap().1), now),
                    Some(_) if matches!(self.xbox.stage, Stage::Checking | Stage::Loading(_)) => self.say("Getting Xenia", now),
                    Some(_) => {
                        (self.xbox.stage, self.xbox.by_hand) = (Stage::Checking, true);
                        self.say("Looking for a newer Xenia", now);
                        self.fx.push(Effect::Xbox(Ask::Update { by_hand: true }));
                    }
                }
            }
            Row::Profile => {
                self.xbox.next = None;
                if self.must_sign_in(now) {
                } else if self.xbox_id().is_none() && !self.free_profiles().is_empty() {
                    self.ask_for_profile(now);
                } else if self.free_profiles().is_empty() {
                    self.open_form(now);
                } else {
                    let name = self.xbox_id().unwrap().gamertag.clone();
                    self.put_question(
                        t!("Your Xbox 360 profile"),
                        t!("You are {} in Xbox 360 games. Another profile has saved games of its own.", name),
                        vec![("Change it", Answer::Xbox(Say::ChangeProfile)), ("Use another one", Answer::Xbox(Say::PickProfile)), ("Leave it", Answer::Nothing)],
                        0,
                        now,
                    );
                }
            }
            Row::GoBack => {
                if let Some((_, title)) = &self.xbox.running {
                    return self.say(t!("Close {} first", title), now);
                }
                if !self.xbox.seen.can_go_back {
                    return self.say("There is no version to go back to", now);
                }
                self.xbox.kept.go_back();
                let tag = self.xbox.kept.build.clone().unwrap_or_default();
                note!(Info, "xenia.update", "went back a version"; version = tag, from = self.xbox.kept.before.as_deref().unwrap_or("none"));
                self.say(t!("Xenia {} is in use now", tag), now);
                self.fx.extend([Effect::Xbox(Ask::Save), Effect::Xbox(Ask::Look)]);
            }
            Row::OwnXenia if self.xbox.kept.own.is_some() => self.put_question(
                t!("Stop using your own Xenia?"),
                t!("RX360 plays with the Xenia it looks after instead. Profiles and saved games stay where they are, so those of your own Xenia are not in the other one."),
                vec![("Use RX360's", Answer::Xbox(Say::BackToOurs)), ("Choose another one", Answer::Xbox(Say::OwnXenia)), ("Leave it", Answer::Nothing)],
                2,
                now,
            ),
            Row::OwnXenia => self.fx.push(Effect::Choose(File::Xenia)),
            Row::GameNotes => {
                let target = match self.page_here() {
                    Some(p) => p.address.clone(),
                    None => {
                        self.say("A1eNaz's list does not have this game yet", now);
                        HOME.into()
                    }
                };
                self.fx.push(Effect::Open { target, args: String::new(), what: What::Link });
            }
            Row::GameReset => {
                let had = self.xbox.at.clone().and_then(|t| self.xbox.kept.games.remove(&t));
                self.say("It is played like all other games again", now);
                if had.is_some() {
                    self.fx.push(Effect::Xbox(Ask::Save));
                }
            }
            Row::Gamertag => self.open_entry(EntryFor::XboxName, self.xbox.form.gamertag.clone(), now),
            Row::Country | Row::Language => {
                let p = if r == Row::Country { Purpose::Country } else { Purpose::GameLanguage };
                let at = if r == Row::Country { profile::COUNTRIES.iter().position(|c| c.0 == self.xbox.form.country) } else { profile::LANGUAGES.iter().position(|l| l.0 == self.xbox.form.language) };
                self.open_chooser(p, now);
                self.list_select(at.unwrap_or(0), true, now);
            }
            Row::Make => self.finish_form(now),
            _ => {}
        }
    }

    fn finish_form(&mut self, now: f64) {
        let form = self.xbox.form.clone();
        if let Some(why) = profile::wrong(&form.gamertag) {
            return self.say(why, now);
        }
        match self.xbox_id().cloned() {
            None => {
                self.set_xbox_id(form);
                self.make_pending();
                self.leave_form(now);
                self.say("Your Xbox 360 profile is saved", now);
            }
            Some(old) => {
                self.set_xbox_id(Id { gamertag: old.gamertag.clone(), ..form.clone() });
                self.leave_form(now);
                if form.gamertag != old.gamertag {
                    return self.rename_xbox(form.gamertag, now);
                }
                self.say("Your Xbox 360 profile is saved", now);
            }
        }
    }

}

/// Whether a target is that of an Xbox 360 game.
pub fn is_xbox(target: &str) -> bool {
    target.starts_with(library::PREFIX)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        library::{Game, Source},
        log::tests::said,
        play::Open,
        state::{Action, tests::state},
        xbox::{config::Quality, profile::Xuid, wiki, xenia::Here},
    };
    use std::sync::Arc;

    const HALO: &str = "xenia:4D5307E6";
    const FABLE: &str = "xenia:4D5307F1";

    fn game(title: &str, target: &str) -> Game {
        Game { title: title.into(), target: target.into(), source: Source::Xbox, place: Some(format!("C:/Games/{title}.iso").into()), ..Default::default() }
    }
    fn xenia(profiles: &[(u64, &str)]) -> Event {
        let xenia = Some(Here { exe: "x.exe".into(), storage: "data".into(), content: "content".into(), ours: true });
        Event::Seen(Box::new(Seen { xenia, profiles: profiles.iter().map(|p| profile::Found { id: Xuid(p.0), gamertag: p.1.into() }).collect(), can_go_back: false }))
    }
    /// A dashboard with two games, and nothing else yet.
    fn new() -> State {
        let mut s = state();
        s.settings.gamertag = "Márlowe".into();
        s.settings.language = "de".into();
        s.set_games(vec![game("Halo 3", HALO), game("Fable II", FABLE)]);
        s.take_effects();
        s
    }
    /// One that has all it takes to play.
    pub(crate) fn ready() -> State {
        let mut s = new();
        s.set_xbox_id(Id { xuid: "E030000000000001".into(), gamertag: "Marlowe".into(), country: 103, language: 1 });
        s.xbox_event(xenia(&[(0xE030_0000_0000_0001, "Marlowe")]), 0.0);
        s.xbox_event(Event::Known(Known::built_in()), 0.0);
        s.take_effects();
        s
    }
    fn go(s: &mut State, target: &str, now: f64) {
        let r = s.find(target).unwrap();
        s.launch(r, now);
    }
    fn asked(s: &mut State) -> Vec<Ask> {
        s.take_effects().into_iter().filter_map(|e| if let Effect::Xbox(a) = e { Some(a) } else { None }).collect()
    }
    fn answers(s: &State) -> Vec<&'static str> {
        s.question.as_ref().map_or(vec![], |q| q.answers.iter().map(|a| a.0).collect())
    }
    /// Choose this answer to the question.
    fn say(s: &mut State, what: &str, now: f64) {
        let i = answers(s).iter().position(|a| *a == what).unwrap_or_else(|| panic!("{what}: {:?}", answers(s)));
        s.question.as_mut().unwrap().sel = i;
        s.input(Action::Activate, now);
    }
    fn toast(s: &State) -> &str {
        s.toast.as_ref().map_or("", |t| &t.title)
    }
    fn window(s: &mut State, title: &str, target: &str, windows: &[isize], now: f64) {
        s.set_open(vec![Open { title: title.into(), target: Some(target.into()), app: false, shared: false, windows: windows.to_vec() }], None, true, now);
    }
    fn row(s: &mut State, r: Row, a: Action, now: f64) {
        let page = [(Page::Xbox, ALL_GAMES), (Page::XboxGame, ONE_GAME), (Page::XboxProfile, FORM)].into_iter().find_map(|(p, rows)| Some((p, rows.iter().position(|i| *i == Item::Xbox(r))?)));
        let (page, i) = page.unwrap();
        if !matches!(s.screens.last(), Some(Screen::Settings(p, _)) if *p == page) {
            s.open_page(page, now);
        }
        let Some(Screen::Settings(_, l)) = s.screens.last_mut() else { panic!() };
        l.sel = i;
        s.input(a, now + 1.0);
    }

    /// Put everything of these menus on the screen, one after the other.
    pub(crate) fn show_all(mut draw: impl FnMut(&State, f64)) {
        let page = || Read { page: Arc::new(wiki::read(wiki::tests::PAGE)), title: None, address: "https://x/wiki/H".into() };
        for (kind, rows) in [(Page::Xbox, ALL_GAMES), (Page::XboxGame, ONE_GAME), (Page::XboxProfile, FORM)] {
            for known in [false, true] {
                for (i, item) in rows.iter().enumerate() {
                    let mut s = if known { ready() } else { new() };
                    s.settings.language = "de".into();
                    if known {
                        s.xbox.pages.insert(HALO.into(), page());
                        s.xbox.kept.switch("a");
                        s.xbox.kept.switch("b");
                        s.xbox.seen.can_go_back = true;
                        s.xbox.form = s.xbox_id().unwrap().clone();
                    }
                    s.xbox.at = Some(HALO.into());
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
        let mut s = ready();
        for (stage, ours) in [(Stage::Checking, true), (Stage::Failed, true), (Stage::Newest, true), (Stage::Idle, false)] {
            s.xbox.stage = stage;
            s.xbox.seen.xenia.as_mut().unwrap().ours = ours;
            s.open_page(Page::Xbox, 1.0);
            draw(&s, 2.0);
        }
        for p in [Purpose::XboxFolders, Purpose::XboxProfile, Purpose::GameLanguage] {
            s.xbox.kept.folders = vec!["/a".into()];
            s.open_chooser(p, 1.0);
            draw(&s, 2.0);
        }
        s.open_entry(EntryFor::XboxName, "x".into(), 1.0);
        draw(&s, 2.0);
        s.leave_screens(3.0);
        let r = s.find(HALO).unwrap();
        s.open_details(r, None, 3.0);
        draw(&s, 4.0);
        // Each question, by what leads to it.
        let ways: [fn(&mut State); 9] = [
            |s| *s = new(),
            |s| {
                s.people.list[0].xbox = None;
                s.xbox_event(xenia(&[(1, "x")]), 9.0);
            },
            |s| s.xbox.running = Some((FABLE.into(), "Fable II".into())),
            |s| {
                s.xbox.running = Some((FABLE.into(), "Fable II".into()));
                window(s, "Fable II", FABLE, &[4], 9.0);
            },
            |s| s.xbox_event(Event::Ended { target: HALO.into(), code: Some(1), seconds: 2 }, 9.0),
            |s| {
                s.xbox.kept.every.quality = Quality::High;
                s.xbox_event(Event::Ended { target: HALO.into(), code: Some(1), seconds: 2 }, 9.0);
            },
            |s| s.xbox_event(Event::Ended { target: HALO.into(), code: Some(NO_RUNTIME), seconds: 2 }, 9.0),
            |s| s.chose_xbox(Purpose::XboxFolders, 0, 9.0),
            |s| {
                s.xbox_event(xenia(&[(0xE030_0000_0000_0001, "a"), (1, "x")]), 9.0);
                s.use_xbox(Row::Profile, 9.0);
            },
        ];
        for way in ways {
            let mut s = ready();
            s.xbox.kept.folders = vec!["/a".into()];
            way(&mut s);
            if s.question.is_none() {
                go(&mut s, HALO, 9.5);
            }
            assert!(s.question.is_some());
            draw(&s, 11.0);
        }
        // Signing out and closing with a game running.
        let mut s = ready();
        playing(&mut s);
        s.guide_press(false, 12.0);
        s.input(Action::Details, 13.0);
        draw(&s, 14.0);
        s.guide = None;
        s.ask_close(s.open_as(HALO).unwrap().clone(), 15.0);
        draw(&s, 16.0);
        let mut s = ready();
        s.xbox.kept.own = Some("x".into());
        s.use_xbox(Row::OwnXenia, 9.0);
        draw(&s, 11.0);
    }

    #[test]
    fn the_first_game_needs_nothing_but_a_few_presses_of_a() {
        let mut s = new();
        go(&mut s, HALO, 1.0);
        assert_eq!(answers(&s), ["Get Xenia", "Use one I have", "Not now"]);
        assert!(asked(&mut s).is_empty(), "nothing is downloaded before the user says so");
        s.input(Action::Activate, 2.0);
        assert_eq!(asked(&mut s), [Ask::Update { by_hand: true }]);
        // Impatient, but it is only fetched once.
        go(&mut s, HALO, 3.0);
        assert!(s.question.is_none() && asked(&mut s).is_empty() && toast(&s).starts_with("Getting Xenia."));
        s.xbox_event(Event::Loading(40), 4.0);
        assert_eq!(s.show_xbox(Row::Xenia).value, "40%");
        s.xbox_event(Event::Installed("9f27f98".into()), 5.0);
        assert_eq!(asked(&mut s), [Ask::Save, Ask::Look]);
        assert_eq!(s.xbox.kept.build.as_deref(), Some("9f27f98"));
        // Now it goes on by itself.
        s.xbox_event(xenia(&[]), 6.0);
        assert!(s.question.is_none(), "a profile with the name of the one here is made without asking");
        let a = asked(&mut s);
        let [Ask::Make { who, id }] = &a[..] else { panic!("{a:?}") };
        assert_eq!((id.gamertag.as_str(), profile::LANGUAGES.iter().find(|l| l.0 == id.language).unwrap().2), ("Marlowe", "Deutsch"));
        // Looking again while it is being made does not make another.
        s.xbox_event(xenia(&[]), 8.0);
        assert!(asked(&mut s).is_empty());
        s.xbox_event(Event::Made { who: who.clone(), made: Ok(Id { xuid: "E030000000000001".into(), ..id.clone() }) }, 9.0);
        assert!(s.screens.is_empty());
        let fx = s.take_effects();
        assert!(fx.contains(&Effect::SavePeople) && fx.contains(&Effect::Xbox(Ask::Look)), "{fx:?}");
        let Some(Effect::Xbox(Ask::Start(start))) = fx.iter().find(|e| matches!(e, Effect::Xbox(Ask::Start(_)))) else { panic!("{fx:?}") };
        assert_eq!((start.target.as_str(), start.file.to_str(), start.id.gamertag.as_str()), (HALO, Some("C:/Games/Halo 3.iso"), "Marlowe"));
        assert!(s.live.starting.is_some() && s.xbox.next.is_none());
        assert_eq!(s.launched().unwrap().1, HALO);
    }

    #[test]
    fn afterwards_a_game_starts_at_once() {
        let mut s = ready();
        go(&mut s, FABLE, 1.0);
        assert!(s.question.is_none());
        assert!(matches!(&asked(&mut s)[..], [Ask::Start(g)] if g.title == "Fable II"));
        assert!(s.find(FABLE).is_some_and(|r| s.item(r).last_played > 0), "it is among the recent ones");
        window(&mut s, "Fable II", FABLE, &[5], 9.0);
        s.set_open(vec![], None, true, 700.0);
        s.xbox_event(Event::Ended { target: FABLE.into(), code: Some(0), seconds: 700 }, 701.0);
        assert!(s.question.is_none() && s.xbox.running.is_none());
    }

    #[test]
    fn saying_no_or_having_no_network_leaves_nothing_behind() {
        let mut s = new();
        go(&mut s, HALO, 1.0);
        s.input(Action::Back, 2.0);
        s.xbox_event(xenia(&[]), 3.0);
        assert!(s.question.is_none(), "the user did not want it any more");
        let mut s = new();
        go(&mut s, HALO, 1.0);
        s.input(Action::Activate, 2.0);
        s.xbox_event(Event::NoXenia("no route".into()), 3.0);
        assert!(toast(&s).contains("no route") && s.xbox.next.is_none());
        assert_eq!(s.show_xbox(Row::Xenia).value, "Not here yet");
        go(&mut s, HALO, 4.0);
        assert_eq!(answers(&s)[0], "Get Xenia", "and can be tried again");
        // The game that waits is not forced on someone who does something else by then.
        s.input(Action::Activate, 5.0);
        s.away = true;
        s.take_effects();
        s.xbox_event(xenia(&[(0xE030_0000_0000_0001, "x")]), 6.0);
        assert!(s.question.is_none() && asked(&mut s).is_empty());
    }

    #[test]
    fn only_one_game_is_played_at_a_time() {
        let mut s = ready();
        go(&mut s, HALO, 1.0);
        asked(&mut s);
        window(&mut s, "Halo 3", HALO, &[7], 5.0);
        s.tick(10.0);
        go(&mut s, FABLE, 11.0);
        assert_eq!(answers(&s), ["Close it", "Go to it", "Leave it open"]);
        assert_eq!(s.answer_label(&s.question.as_ref().unwrap().answers[0]), "Close Halo 3");
        say(&mut s, "Go to it", 12.0);
        assert!(s.take_effects().contains(&Effect::Enter { window: 7, hide: true }));
        // It hangs, or shows nothing.
        window(&mut s, "Halo 3", HALO, &[], 13.0);
        go(&mut s, FABLE, 14.0);
        say(&mut s, "Close it", 15.0);
        assert_eq!(asked(&mut s), [Ask::Stop(HALO.into())]);
        s.xbox_event(Event::Ended { target: HALO.into(), code: None, seconds: 14 }, 16.0);
        assert!(s.question.is_none(), "ended on purpose");
        go(&mut s, FABLE, 17.0);
        assert!(matches!(&asked(&mut s)[..], [Ask::Start(_)]));
    }

    #[test]
    fn a_game_that_does_not_get_going_can_be_tried_more_carefully() {
        let mut s = ready();
        s.xbox.kept.every.quality = Quality::Highest;
        go(&mut s, HALO, 1.0);
        asked(&mut s);
        s.xbox_event(Event::Ended { target: HALO.into(), code: Some(-1), seconds: 3 }, 4.0);
        assert!(s.live.starting.is_none(), "the launch screen is gone");
        assert_eq!(answers(&s), ["Try safer settings", "Try again", "Leave it"]);
        s.input(Action::Activate, 5.0);
        assert!(matches!(&asked(&mut s)[..], [Ask::Save, Ask::Start(_)]));
        assert!(s.xbox.kept.games[HALO].safer);
        s.xbox_event(Event::Ended { target: HALO.into(), code: Some(-1), seconds: 3 }, 9.0);
        assert_eq!(answers(&s), ["Try again", "Leave it"], "there is nothing safer than that");
        s.input(Action::Back, 10.0);
        // After hours of playing, an error at the end is nobody's concern.
        go(&mut s, HALO, 11.0);
        window(&mut s, "Halo 3", HALO, &[7], 15.0);
        s.xbox_event(Event::Ended { target: HALO.into(), code: Some(-1), seconds: 4000 }, 4011.0);
        assert!(s.question.is_none());
    }

    /// A game that is being played, with its window there.
    fn playing(s: &mut State) {
        go(s, HALO, 1.0);
        window(s, "Halo 3", HALO, &[7], 5.0);
        s.tick(10.0);
        s.take_effects();
    }
    fn ended(s: &mut State, code: i32, seconds: u64, now: f64) {
        s.xbox_event(Event::Ended { target: HALO.into(), code: Some(code), seconds }, now);
    }

    #[test]
    fn a_game_that_was_closed_did_not_stop_early() {
        // From the dashboard. The window goes first, then the dashboard says so, then Xenia ends, with an error.
        let mut s = ready();
        playing(&mut s);
        s.ask_close(s.open_as(HALO).unwrap().clone(), 100.0);
        assert!(s.question.is_none() && s.guide.as_ref().unwrap().is_window());
        assert_eq!(s.guide_rows().iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), ["Close Halo 3", "Cancel"]);
        s.input(Action::Up, 101.0);
        s.input(Action::Activate, 101.0);
        assert!(s.take_effects().contains(&Effect::Close(vec![7])));
        s.set_open(vec![], None, false, 102.0);
        assert_eq!(toast(&s), "Halo 3 is closed");
        ended(&mut s, -1, 112, 113.0);
        assert!(s.question.is_none());

        // With the button of its own window, or Alt+F4.
        let mut s = ready();
        playing(&mut s);
        s.set_open(vec![], None, false, 60.0);
        ended(&mut s, -1, 60, 62.0);
        assert!(s.question.is_none());

        // By itself: the window goes together with the program.
        let mut s = ready();
        playing(&mut s);
        s.set_open(vec![], None, false, 60.0);
        ended(&mut s, -1, 60, 60.2);
        assert!(answers(&s).contains(&"Try again"));

        // Not closed after all, and then it breaks.
        let mut s = ready();
        playing(&mut s);
        s.close_now(s.open_as(HALO).unwrap().clone(), 20.0);
        window(&mut s, "Halo 3", HALO, &[7], 30.0);
        say(&mut s, "Leave it open", 31.0);
        ended(&mut s, -1, 60, 60.0);
        assert!(answers(&s).contains(&"Try again"));

        // The dashboard was put away in the meantime, and the game ended as it should.
        let mut s = ready();
        playing(&mut s);
        s.stop_following();
        ended(&mut s, 0, 7000, 7001.0);
        assert!(s.question.is_none());
    }

    #[test]
    fn signing_out_ends_the_game_and_leaves_nothing_of_whoever_it_was() {
        let mut s = ready();
        (s.settings.accent, s.settings.fullscreen) = ([9, 9, 9], false);
        s.book.pins = vec![HALO.into()];
        playing(&mut s);
        s.guide_press(true, 50.0);
        s.input(Action::Details, 51.0);
        assert!(s.power_note().contains("Halo 3 will be closed") && s.power_note().contains("unsaved"), "{}", s.power_note());
        s.input(Action::Up, 52.0);
        s.input(Action::Activate, 52.0);
        let fx = s.take_effects();
        assert!([Effect::Xbox(Ask::Stop(HALO.into())), Effect::ShowLauncher, Effect::Pictures].iter().all(|e| fx.contains(e)), "{fx:?}");
        assert!(!fx.contains(&Effect::SaveSettings) && !fx.contains(&Effect::SaveBook), "their things are not written over");
        assert!(s.signed_out && s.book.pins.is_empty() && s.layout.tabs[s.tab].key == "home");
        assert_eq!((s.settings.accent, s.settings.fullscreen, s.settings.language.as_str()), (crate::state::Settings::default().accent, false, "de"));
        assert!(s.games.iter().all(|g| g.last_played == 0) && s.friends.stage == crate::friends::Stage::NotLinked);
        ended(&mut s, 1, 52, 53.0);
        assert!(s.question.is_none() && s.xbox.running.is_none());
        // A game would save to nobody's profile.
        s.set_open(vec![], None, false, 54.0);
        s.tick(60.0);
        s.take_effects();
        go(&mut s, HALO, 60.0);
        assert_eq!(asked(&mut s), []);
        assert!(matches!(s.screens.last(), Some(Screen::People(_))), "{:?} {:?}", s.toast, s.interlude.is_some());
        s.input(Action::Activate, 61.0);
        assert!(s.take_effects().contains(&Effect::Switch(String::new())), "their things are read again");
    }

    #[test]
    fn a_new_profile_gets_one_for_the_xbox_as_soon_as_there_is_a_xenia() {
        let mut s = new();
        s.set_xbox_id(s.default_xbox("Zoë"));
        s.make_pending();
        assert!(asked(&mut s).is_empty());
        s.xbox_event(xenia(&[(5, "Old Me")]), 1.0);
        let a = asked(&mut s);
        let [Ask::Make { who, id }] = &a[..] else { panic!("{a:?}") };
        assert_eq!((who.as_str(), id.gamertag.as_str()), ("", "Zoe"));
        // Someone else is here by the time it is made.
        s.people.list.push(crate::people::Person { id: "2".into(), xbox: Some(Id { gamertag: "Ben".into(), ..Default::default() }), ..Default::default() });
        s.people.current = "2".into();
        s.xbox_event(Event::Made { who: who.clone(), made: Ok(Id { xuid: "E030000000000001".into(), ..id.clone() }) }, 2.0);
        assert_eq!(s.people.list[0].xbox.as_ref().unwrap().xuid, "E030000000000001");
        assert!(asked(&mut s).iter().any(|a| matches!(a, Ask::Make { who, .. } if who == "2")), "and then it is their turn");
    }

    #[test]
    fn what_windows_lacks_is_said_with_where_to_get_it() {
        let mut s = ready();
        go(&mut s, HALO, 1.0);
        s.xbox_event(Event::Ended { target: HALO.into(), code: Some(-1073741515), seconds: 0 }, 2.0);
        assert_eq!(answers(&s), ["Get it from Microsoft", "Not now"]);
        s.take_effects();
        s.input(Action::Activate, 3.0);
        assert!(matches!(&s.take_effects()[..], [.., Effect::Open { target, what: What::Link, .. }] if target.starts_with("https://aka.ms/")));
        go(&mut s, HALO, 4.0);
        s.xbox_event(Event::NotStarted { target: HALO.into(), why: "gone".into() }, 5.0);
        assert!(s.live.starting.is_none() && toast(&s) == "gone" && s.xbox.running.is_none());
    }

    #[test]
    fn everyone_has_a_profile_of_their_own() {
        let mut s = ready();
        s.people.list.push(crate::people::Person { id: "2".into(), name: "Ann".into(), ..Default::default() });
        s.xbox_event(xenia(&[(0xE030_0000_0000_0001, "Marlowe"), (0xE030_0000_0000_0002, "Old Me")]), 0.0);
        s.people.current = "2".into();
        s.settings.gamertag = "Ann".into();
        go(&mut s, HALO, 1.0);
        assert_eq!(answers(&s), ["Make a new one", "Use one that is in Xenia", "Not now"]);
        assert!(s.question.as_ref().unwrap().text.contains("Ann"));
        say(&mut s, "Use one that is in Xenia", 2.0);
        assert_eq!(s.choices(&Purpose::XboxProfile).iter().map(|c| c.label.as_str()).collect::<Vec<_>>(), ["Old Me"], "not the one that is somebody's");
        s.input(Action::Activate, 3.0);
        assert!(matches!(&asked(&mut s)[..], [Ask::Start(g)] if g.id.xuid == "E030000000000002" && g.id.gamertag == "Old Me"));
        assert_eq!(s.people.list[0].xbox.as_ref().unwrap().gamertag, "Marlowe");
    }

    #[test]
    fn a_new_name_is_the_gamertag_too() {
        let mut s = ready();
        s.settings.gamertag = "Philip".into();
        s.follow_name("Márlowe", 1.0);
        assert!(s.question.is_none(), "they are the same person, so there is nothing to ask");
        assert_eq!(asked(&mut s), [Ask::Rename { xuid: "E030000000000001".into(), gamertag: "Philip".into() }]);
        assert_eq!(s.xbox_id().unwrap().gamertag, "Marlowe", "not before it is done");
        s.xbox_event(Event::Renamed { xuid: "E030000000000001".into(), renamed: Ok("Philip".into()) }, 3.0);
        assert_eq!(s.xbox_id().unwrap().gamertag, "Philip");
        // One that was chosen apart from the name stays as it is.
        s.settings.gamertag = "Sam".into();
        s.take_effects();
        s.follow_name("Someone", 4.0);
        assert!(asked(&mut s).is_empty());
        // Xenia would write the old one back, so it waits.
        s.xbox.running = Some((HALO.into(), "Halo 3".into()));
        s.follow_name("Philip", 5.0);
        assert!(asked(&mut s).is_empty() && toast(&s) == "Your gamertag changes when Halo 3 is closed");
        s.xbox_event(Event::Ended { target: HALO.into(), code: Some(0), seconds: 700 }, 6.0);
        assert_eq!(asked(&mut s), [Ask::Rename { xuid: "E030000000000001".into(), gamertag: "Sam".into() }]);
    }

    #[test]
    fn a_profile_is_changed_where_it_was_made() {
        let mut s = ready();
        row(&mut s, Row::Profile, Action::Activate, 1.0);
        assert_eq!(s.show_xbox(Row::Make).label, "Save");
        s.typed_gamertag("no good!".into(), 2.0);
        assert!(toast(&s).starts_with("A gamertag has only"));
        s.typed_gamertag("Sleuth 1".into(), 2.0);
        row(&mut s, Row::Country, Action::Activate, 3.0);
        assert!(matches!(s.screens.last(), Some(Screen::Chooser(Purpose::Country, l)) if profile::COUNTRIES[l.sel].0 == 103), "it starts at the one that is set");
        s.chose_xbox(Purpose::Country, 0, 4.0);
        s.take_effects();
        row(&mut s, Row::Make, Action::Activate, 5.0);
        assert_eq!(asked(&mut s), [Ask::Rename { xuid: "E030000000000001".into(), gamertag: "Sleuth 1".into() }]);
        assert_eq!(s.xbox_id().unwrap().country, profile::COUNTRIES[0].0);
    }

    #[test]
    fn folders_are_added_where_people_look_for_it() {
        let mut s = new();
        s.open_chooser(Purpose::AddGame, 1.0);
        s.input(Action::Down, 2.0);
        s.input(Action::Activate, 3.0);
        assert!(s.take_effects().contains(&Effect::Choose(File::XboxFolder)));
        s.xbox.kept.folders = vec!["/a".into()];
        s.input(Action::Activate, 4.0);
        assert!(matches!(s.screens.last(), Some(Screen::Chooser(Purpose::XboxFolders, _))), "those there are already can be seen");
    }

    #[test]
    fn folders_are_added_and_taken_off() {
        let mut s = new();
        row(&mut s, Row::Folders, Action::Activate, 1.0);
        assert!(s.take_effects().contains(&Effect::Choose(File::XboxFolder)), "with none yet, straight to choosing one");
        s.xbox_folder("/games/x360".into(), 2.0);
        let fx = s.take_effects();
        assert!(fx.contains(&Effect::Xbox(Ask::Save)) && fx.contains(&Effect::GetArtwork) && s.scanning);
        s.xbox_event(Event::Found(1), 3.0);
        assert_eq!((toast(&s), s.scanning), ("1 Xbox 360 game found", false));
        s.xbox_folder("/games/x360/more".into(), 4.0);
        assert!(s.take_effects().is_empty(), "that one is looked through anyway");
        s.xbox_folder("/games".into(), 5.0);
        assert_eq!(s.xbox.kept.folders, [PathBuf::from("/games")]);
        s.toast = None;
        s.xbox_event(Event::Found(4), 6.0);
        s.xbox_event(Event::Found(5), 7.0);
        assert_eq!(toast(&s), "4 Xbox 360 games found", "only after choosing a folder");
        row(&mut s, Row::Folders, Action::Activate, 8.0);
        assert_eq!(s.choices(&Purpose::XboxFolders).len(), 2);
        s.chose_xbox(Purpose::XboxFolders, 0, 9.0);
        s.input(Action::Activate, 10.0);
        assert_eq!(s.xbox.kept.folders.len(), 1, "that takes a second thought");
        s.chose_xbox(Purpose::XboxFolders, 0, 11.0);
        say(&mut s, "Take it off", 12.0);
        assert!(s.xbox.kept.folders.is_empty());
    }

    #[test]
    fn choices_for_one_game_are_kept_apart_from_those_for_all() {
        let mut s = ready();
        let page = wiki::read(wiki::tests::PAGE);
        s.xbox.pages.insert(HALO.into(), Read { page: Arc::new(page), title: None, address: "https://github.com/A1eNaz/Xenia-Game-Settings/wiki/Halo-3".into() });
        row(&mut s, Row::Quality, Action::Right, 1.0);
        assert_ne!(s.xbox.kept.every.quality, Quality::default());
        assert_eq!(asked(&mut s), [Ask::Save]);
        s.open_xbox_game(HALO.into(), 2.0);
        assert_eq!((s.xbox_title(), s.show_xbox(Row::GameQuality).value.as_str(), s.show_xbox(Row::GameOptimised).value.as_str()), ("Halo 3", "As all games", "As all games (8)"));
        for r in [Row::GameOptimised, Row::GameFrames, Row::GameQuality, Row::GameSharpening, Row::GameVsync, Row::GameGraphics] {
            let before = s.show_xbox(r).value;
            row(&mut s, r, Action::Right, 3.0);
            assert!(s.show_xbox(r).value != before && s.xbox.kept.games.contains_key(HALO), "{r:?}");
            row(&mut s, r, Action::Left, 4.0);
            assert!(s.show_xbox(r).value == before && s.xbox.kept.games.is_empty(), "{r:?}: back where it was, with nothing left over");
            assert_eq!(asked(&mut s), [Ask::Save, Ask::Save]);
        }
        assert_eq!(s.show_xbox(Row::GameFrames).value, "As the game has it");
        row(&mut s, Row::GameFrames, Action::Right, 5.0);
        assert_eq!(s.show_xbox(Row::GameFrames).value, "Up to 60 fps");
        s.take_effects();
        row(&mut s, Row::GameNotes, Action::Activate, 6.0);
        assert!(s.take_effects().iter().any(|e| matches!(e, Effect::Open { target, .. } if target.ends_with("/wiki/Halo-3"))));
        row(&mut s, Row::GameReset, Action::Activate, 7.0);
        assert!(s.xbox.kept.games.is_empty());
        // A game that is not on the list has nothing to turn on.
        s.open_xbox_game(FABLE.into(), 8.0);
        assert_eq!(s.show_xbox(Row::GameOptimised).value, "None known");
        row(&mut s, Row::GameOptimised, Action::Right, 9.0);
        row(&mut s, Row::GameFrames, Action::Right, 10.0);
        assert!(s.xbox.kept.games.is_empty() && toast(&s).starts_with("No other frame rate"));
    }

    #[test]
    fn a_newer_xenia_is_looked_for_once_a_day_and_only_if_there_is_one() {
        let mut s = ready();
        s.check_xenia();
        assert!(asked(&mut s).is_empty(), "the user has not asked for any yet");
        s.xbox.kept.build = Some("a".into());
        s.check_xenia();
        s.check_xenia();
        assert_eq!(asked(&mut s), [Ask::Update { by_hand: false }]);
        s.toast = None;
        s.xbox_event(Event::Newest("a".into()), 1.0);
        s.check_xenia();
        assert!(asked(&mut s) == [Ask::Save] && toast(&s).is_empty(), "quietly, and not again today");
        s.xbox.kept.checked = 0;
        s.check_xenia();
        s.xbox_event(Event::NoXenia("offline".into()), 2.0);
        assert!(toast(&s).is_empty() && unix_now() - s.xbox.kept.checked >= DAY - 3601, "again in an hour");
        for f in [|k: &mut Xbox| k.kept.auto_update = false, |k: &mut Xbox| k.kept.own = Some("x".into()), |k: &mut Xbox| k.running = Some((HALO.into(), String::new()))] {
            let mut s = ready();
            s.xbox.kept.build = Some("a".into());
            f(&mut s.xbox);
            s.check_xenia();
            assert!(asked(&mut s).is_empty());
        }
    }

    #[test]
    fn the_version_before_is_a_press_away() {
        let mut s = ready();
        s.xbox.kept.switch("a");
        row(&mut s, Row::GoBack, Action::Activate, 1.0);
        assert_eq!(toast(&s), "There is no version to go back to");
        s.xbox.kept.switch("b");
        s.xbox.seen.can_go_back = true;
        assert_eq!(s.show_xbox(Row::GoBack).value, "a");
        s.take_effects();
        row(&mut s, Row::GoBack, Action::Activate, 2.0);
        assert_eq!((s.xbox.kept.build.as_deref(), s.xbox.kept.skip.as_deref()), (Some("a"), Some("b")));
        assert_eq!(asked(&mut s), [Ask::Save, Ask::Look]);
        assert!(said().iter().any(|l| l.contains("went back a version") && l.contains("version=a from=b")));
    }

    #[test]
    fn the_users_own_xenia_is_theirs() {
        let mut s = new();
        go(&mut s, HALO, 1.0);
        say(&mut s, "Use one I have", 2.0);
        assert!(s.take_effects().contains(&Effect::Choose(File::Xenia)));
        s.own_xenia("notepad.exe".into(), false, 3.0);
        assert!(s.xbox.kept.own.is_none() && s.xbox.next.is_none());
        go(&mut s, HALO, 4.0);
        say(&mut s, "Use one I have", 5.0);
        s.own_xenia("D:/x/xenia_canary.exe".into(), true, 6.0);
        let mut seen = xenia(&[]);
        if let Event::Seen(x) = &mut seen {
            x.xenia.as_mut().unwrap().ours = false;
        }
        s.xbox_event(seen, 7.0);
        assert!(asked(&mut s).iter().any(|a| matches!(a, Ask::Make { .. })), "and the game goes on");
        row(&mut s, Row::Xenia, Action::Activate, 9.0);
        assert!(asked(&mut s).is_empty(), "it is not updated");
        row(&mut s, Row::OwnXenia, Action::Activate, 10.0);
        say(&mut s, "Use RX360's", 11.0);
        assert!(s.xbox.kept.own.is_none() && asked(&mut s) == [Ask::Save, Ask::Look]);
    }
}
