//! The Guide: five sections of shortcuts over the dashboard or over a running game. The power menu is a
//! window of its own to the user, and takes the Guide's place on the screen.
use crate::{
    anim::{self, Ease, Tween},
    audio::Sound,
    friends::Stage,
    pad::Battery,
    play::Open,
    settings::{Item, Page},
    shelf::keep_in_view,
    state::{Action, Effect, Ref, State, TileAction},
    t,
};
use std::path::PathBuf;

pub const PAGES: usize = 5;
pub const HOME: usize = 2;
pub const MUSIC: usize = 3;
/// Rows that fit in the Guide.
pub const ROWS: usize = 7;
pub const OPENING: f64 = 0.460;
pub const CLOSING: f64 = 0.280;
/// One press can arrive twice, from the controller and from the system. Count it once. Two from the same one are two
/// presses, however fast they come.
const DEBOUNCE: f64 = 0.350;
/// How long the bar of an almost empty battery is on, and off.
const FLASH: f64 = 0.5;
/// So many seconds less than what is shown are no jump back in the song.
const BEHIND: f64 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MediaKey {
    PlayPause,
    Next,
    Previous,
    VolumeUp,
    VolumeDown,
    Mute,
}

/// The buttons of the music player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Control {
    Previous,
    Next,
    Play,
    Quieter,
    Louder,
    Mute,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    pub title: String,
    pub artist: String,
    /// The app it is playing in.
    pub app: String,
    pub cover: Option<PathBuf>,
    /// Seconds. The length is 0 when the app does not say.
    pub at: f64,
    pub length: f64,
    pub playing: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Player {
    pub song: Option<Song>,
    /// From 0 to 1, and whether it is muted.
    pub volume: Option<(f32, bool)>,
    /// When this was true.
    pub(crate) seen: f64,
}

impl Player {
    /// Seconds into the song, carried on since the app last said.
    pub fn position(&self, now: f64) -> f64 {
        self.song.as_ref().map_or(0.0, |s| {
            let t = s.at + if s.playing { now - self.seen } else { 0.0 };
            if s.length > 0.0 { t.clamp(0.0, s.length) } else { t.max(0.0) }
        })
    }
}

/// What the PC can be told to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Power {
    Sleep,
    Restart,
    ShutDown,
    SignOut,
}

impl Power {
    pub fn name(self) -> &'static str {
        match self {
            Power::Sleep => "Sleep",
            Power::Restart => "Restart",
            Power::ShutDown => "Shut Down",
            Power::SignOut => "Sign Out",
        }
    }
}

/// Something shown in place of the rows of a section, or of the whole Guide.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Inner {
    Friends,
    /// The power menu.
    Power,
    /// The same, asking whether to really do this, which closes everything that is open.
    Sure(Power),
    /// Asking whether to really sign out of the profile.
    SignOut,
    /// Asking whether to really close the game in `Guide::what`.
    Close,
    /// A game asks who is playing.
    Join,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    Home,
    /// Back to the running game, wherever its window went.
    Resume,
    /// Close a game or app that is open.
    Close(Open),
    Launch(Ref),
    Friends,
    Friend(usize),
    Nothing,
    /// Choose who is playing.
    SignIn,
    CreateProfile,
    SignOut,
    /// It is this one of the people who plays, someone new, or nobody.
    Join(usize),
    JoinNew,
    JoinNot,
    /// The settings section of the dashboard.
    Settings,
    SoundSet,
    /// The power options.
    Power,
    /// Leave the dashboard, and have the Guide button still work.
    Leave,
    PadOff,
    /// Ask first, if there is something to lose.
    Turn(Power),
    Do(Power),
    /// Back to what was shown before.
    Back,
    /// Something the dashboard's tiles can do too.
    Tile(TileAction),
}

/// Its texts are in the language that is chosen already.
pub struct Row {
    pub label: String,
    pub value: String,
    /// As in `scene::ImageRef`.
    pub icon: String,
    pub cmd: Cmd,
}

#[derive(Clone)]
pub struct Guide {
    /// Shown in its own window because something else is in front of the launcher.
    pub over_game: bool,
    /// The controller that opened it, and has it to itself. Nothing if that was the keyboard.
    pub by: Option<u8>,
    pub page: usize,
    pub sel: [usize; PAGES],
    /// Shown in place of the page's rows, and the row that is selected in there.
    pub inner: Option<Inner>,
    /// The game that may be closed.
    what: Option<Open>,
    /// Only the question was asked for, so there is no Guide to go back to.
    alone: bool,
    at: usize,
    /// The first row in view.
    pub top: usize,
    pub control: Control,
    pub opened: f64,
    pub closing: Option<f64>,
    /// When it last came back while it was closing, and for how long it had been closing then.
    pub(crate) turned: (f64, f64),
    /// Hand the screen back to whatever was in front before.
    pub(crate) back_to_game: bool,
    pub shift: Tween,
    pub nudge: Tween,
}

impl Guide {
    fn new(over_game: bool, by: Option<u8>, now: f64) -> Self {
        Self {
            over_game,
            by,
            page: HOME,
            sel: [0; PAGES],
            inner: None,
            what: None,
            alone: false,
            at: 0,
            top: 0,
            control: Control::Play,
            opened: now,
            closing: None,
            turned: (now, 0.0),
            back_to_game: false,
            shift: Tween::fixed(0.0),
            nudge: Tween::fixed(0.0),
        }
    }

    /// For how long it has been closing. If it was called back meanwhile, that runs backwards from there.
    pub fn gone_for(&self, now: f64) -> f64 {
        self.closing.map_or_else(|| (self.turned.1 - (now - self.turned.0)).max(0.0), |c| now - c)
    }

    /// The power menu is there, and nothing of the Guide.
    pub fn is_power(&self) -> bool {
        matches!(self.inner, Some(Inner::Power | Inner::Sure(_)))
    }

    /// A window of its own is there in place of the Guide: the power menu, or a question.
    pub fn is_window(&self) -> bool {
        self.is_power() || self.warns() || self.inner == Some(Inner::Join)
    }

    /// It asks about something that may be lost.
    pub fn warns(&self) -> bool {
        matches!(self.inner, Some(Inner::SignOut | Inner::Close))
    }

    pub fn row(&self) -> usize {
        if self.inner.is_some() { self.at } else { self.sel[self.page] }
    }
}

fn plain(label: &str, icon: &str, cmd: Cmd) -> Row {
    Row { label: crate::lang::tr(label).into_owned(), value: String::new(), icon: format!("icon:{icon}"), cmd }
}

fn sure_rows(p: Power) -> Vec<Row> {
    vec![plain(p.name(), "power", Cmd::Do(p)), plain("Cancel", "close", Cmd::Back)]
}

impl State {
    pub fn guide_title(&self, page: usize) -> &'static str {
        ["Games & Apps", "Profile", "Home", "Music", "Settings"][page]
    }

    pub fn guide_rows(&self) -> Vec<Row> {
        self.guide.as_ref().map_or(vec![], |g| match g.inner {
            Some(Inner::Friends) => self.friend_rows(),
            Some(Inner::Join) => self.join_rows(),
            Some(Inner::Power) => self.power_rows(),
            Some(Inner::Sure(p)) => sure_rows(p),
            Some(Inner::Close) => {
                let Some(o) = &g.what else { return vec![] };
                vec![Row { label: t!("Close {}", o.title), ..plain("", "close", Cmd::Close(o.clone())) }, plain("Cancel", "close", Cmd::Back)]
            }
            Some(Inner::SignOut) => vec![plain("Yes", "swap", Cmd::SignOut), plain("No", "close", Cmd::Back)],
            None => self.rows_of(g.page, g.over_game),
        })
    }

    /// What stands above the rows.
    pub fn guide_heading(&self) -> &'static str {
        match self.guide.as_ref().map(|g| (g.inner, g.page)) {
            Some((Some(Inner::Friends), _)) => "Friends",
            Some((Some(Inner::Join), _)) => "Sign In",
            Some((Some(Inner::Power), _)) => "Power",
            Some((Some(Inner::Sure(p)), _)) => p.name(),
            Some((Some(Inner::SignOut), _)) => "Sign Out",
            Some((Some(Inner::Close), _)) => "Close Game",
            Some((None, page)) => self.guide_title(page),
            None => "",
        }
    }

    /// What the power menu says about the row that is selected, or before it does something.
    pub fn power_note(&self) -> String {
        match self.guide.as_ref().map(|g| (g.inner, &g.what)) {
            Some((Some(Inner::Join), _)) => t!("Xenia did not take the answer. It has a window of its own open in the game: choose there who is playing."),
            Some((Some(Inner::Close), Some(o))) => t!("Are you sure you would like to close {}? Any unsaved progress will be lost.", o.title),
            Some((Some(Inner::SignOut), _)) => match self.xbox.running.as_ref().filter(|_| self.plays()).or(self.ps2.running.as_ref().filter(|_| self.plays_ps2())).or(self.ps3.running.as_ref().filter(|_| self.plays_ps3())) {
                Some((_, title)) => t!("Are you sure you want to sign out? {} will be closed, and any unsaved progress will be lost.", title),
                None => t!("Are you sure you want to sign out? Games that are open stay open."),
            },
            _ => crate::lang::tr(self.power_help()).into_owned(),
        }
    }

    fn power_help(&self) -> &'static str {
        let Some(g) = &self.guide else { return "" };
        if let Some(Inner::Sure(_)) = g.inner {
            return "Everything that is open will be closed. Save what you want to keep first.";
        }
        match self.guide_rows().get(g.row()).map(|r| &r.cmd) {
            Some(Cmd::Leave) => "Puts the dashboard away. The Guide button still works, and Home in the Guide brings the dashboard back.",
            Some(Cmd::PadOff) => "Turns off the wireless controller you are using.",
            Some(Cmd::Turn(Power::Sleep)) => "Puts the PC to sleep. What is open stays open.",
            Some(Cmd::Turn(Power::Restart)) => "Restarts the PC.",
            Some(Cmd::Turn(Power::ShutDown)) => "Turns off the PC.",
            Some(Cmd::Turn(Power::SignOut)) => "Signs you out of Windows.",
            Some(Cmd::Tile(_)) => "Turns the launcher off. The Guide button does nothing until it is started again.",
            _ => "",
        }
    }

    fn power_rows(&self) -> Vec<Row> {
        let row = |label: &str, icon, cmd| plain(label, icon, cmd);
        let mut v = vec![];
        if !self.away {
            v.push(row("Exit Dashboard", "exit", Cmd::Leave));
        }
        v.extend([
            row("Turn Off Controller", "pad", Cmd::PadOff),
            row(Power::Sleep.name(), "moon", Cmd::Turn(Power::Sleep)),
            row(Power::Restart.name(), "refresh", Cmd::Turn(Power::Restart)),
            row(Power::ShutDown.name(), "power", Cmd::Turn(Power::ShutDown)),
            row(Power::SignOut.name(), "person", Cmd::Turn(Power::SignOut)),
            row("Turn Off Launcher", "close", Cmd::Tile(TileAction::Exit)),
        ]);
        v
    }

    fn sign_in_row(&self) -> Row {
        let n = self.people.list.len();
        let label = if n > 1 { t!("Sign In ({} profiles)", n) } else { crate::lang::tr("Sign In").into_owned() };
        Row { label, value: String::new(), icon: "icon:person".into(), cmd: Cmd::SignIn }
    }

    /// Every row of every page, for preparing the letters.
    pub fn rows_everywhere(&self) -> Vec<Row> {
        (0..PAGES).flat_map(|p| self.rows_of(p, true)).chain(self.power_rows()).collect()
    }

    fn friend_rows(&self) -> Vec<Row> {
        let row = |label: &str, cmd| Row { label: crate::lang::tr(label).into_owned(), value: String::new(), icon: "icon:people".into(), cmd };
        let f = &self.friends;
        if f.online.is_empty() {
            return vec![match f.stage {
                Stage::NoKey | Stage::NotLinked | Stage::Refused => row("Set up friends", Cmd::Tile(TileAction::Friends)),
                Stage::Busy => row("Asking Steam", Cmd::Nothing),
                Stage::Failed(why) => row(why, Cmd::Nothing),
                Stage::Ready => row("No one is online", Cmd::Nothing),
            }];
        }
        let one = |(i, f): (usize, &crate::friends::Friend)| Row {
            label: f.name.clone(),
            value: f.game.clone().unwrap_or_else(|| crate::lang::tr(f.status).into_owned()),
            icon: f.avatar.as_ref().map_or("icon:person".into(), |p| p.to_string_lossy().into_owned()),
            cmd: Cmd::Friend(i),
        };
        f.online.iter().enumerate().map(one).collect()
    }

    fn rows_of(&self, page: usize, over_game: bool) -> Vec<Row> {
        let row = |label: &str, value: String, icon: &str, cmd| Row { label: crate::lang::tr(label).into_owned(), value, icon: format!("icon:{icon}"), cmd };
        let tile = |label: &str, icon, a| row(label, String::new(), icon, Cmd::Tile(a));
        let open = |label: &str, icon, uri: &str| tile(label, icon, TileAction::Open(uri.into()));
        let set = |label: &str, icon, a: TileAction| row(label, crate::lang::tr(self.tile_value(&a).unwrap_or_default()).into_owned(), icon, Cmd::Tile(a));
        let item = |r: Ref| Row {
            label: self.item(r).title.clone(),
            value: if self.open_as(&self.item(r).target).is_some() { t!("Running") } else { String::new() },
            icon: if r.app { "icon:grid" } else { "icon:disc" }.into(),
            cmd: Cmd::Launch(r),
        };
        let games = row("My Games", self.games.len().to_string(), "pad", Cmd::Tile(TileAction::MyGames));
        let pins = row("My Pins", self.book.pins.len().to_string(), "pin", Cmd::Tile(TileAction::MyPins));
        let friends = || {
            let n = self.friends.online.len();
            row("Friends", if self.friends.stage == Stage::Ready { t!("{} online", n) } else { String::new() }, "people", Cmd::Friends)
        };
        let create = || row("Create Profile", String::new(), "plus", Cmd::CreateProfile);
        match page {
            1 if self.signed_out => vec![self.sign_in_row(), create()],
            0 => {
                let mut v = vec![games, row("My Apps", self.apps.len().to_string(), "grid", Cmd::Tile(TileAction::MyApps)), pins];
                v.extend(self.recent.iter().take(3).map(|&r| item(r)));
                v.push(open("Game Store", "bag", "steam://store"));
                v
            }
            1 => vec![
                tile("Switch Profile", "swap", TileAction::Profiles),
                open("My Profile", "person", "steam://url/SteamIDMyProfile"),
                tile("Achievements", "trophy", TileAction::Achievements),
                friends(),
                open("Active Downloads", "down", "steam://open/downloads"),
                open("Screenshots", "film", "steam://open/screenshots"),
                open("Redeem Code", "bag", "steam://open/activateproduct"),
            ],
            HOME => {
                // Back to what is open comes first, so that the Guide button and A are enough for it.
                let (game, front) = (self.open_game(), self.in_front().filter(|o| over_game && o.app));
                let back = match (game, front) {
                    (Some(o), _) => Some(("Return to Game", o.title.clone())),
                    (None, Some(o)) => Some(("Return to App", o.title.clone())),
                    (None, None) => over_game.then(|| ("Return to Game", String::new())),
                };
                let mut v: Vec<Row> = back.into_iter().map(|(label, title)| row(label, title, "resume", Cmd::Resume)).collect();
                v.push(row("Home", String::new(), "screen", Cmd::Home));
                if self.signed_out {
                    v.extend([self.sign_in_row(), create()]);
                }
                if let Some(g) = game {
                    v.push(row("Close Game", g.title.clone(), "close", Cmd::Close(g.clone())));
                }
                if let Some(a) = self.open_app() {
                    v.push(row("Close App", a.title.clone(), "close", Cmd::Close(a.clone())));
                }
                // Signed out, there are no friends or pins, only what was played last.
                if !self.signed_out {
                    v.push(friends());
                }
                // Pinned things first, then whatever was open lately. What has a row at the top is not here again.
                let above = game.or(front).and_then(|o| o.target.as_deref());
                let pinned = self.book.pins.iter().filter(|_| !self.signed_out).filter_map(|t| self.find(t));
                let room = if self.signed_out { 1 } else { ROWS };
                let mut quick: Vec<Ref> = vec![];
                for r in pinned.chain(self.recent.iter().copied()) {
                    if quick.len() < room.min(ROWS.saturating_sub(v.len())) && !quick.contains(&r) && above != Some(self.item(r).target.as_str()) {
                        quick.push(r);
                    }
                }
                v.extend(quick.into_iter().map(item));
                v
            }
            // The player is drawn instead.
            MUSIC => vec![],
            _ => {
                let sounds = self.sound_name();
                let mut v = vec![
                    tile("Personalise", "brush", TileAction::Personalise),
                    tile("Profile", "person", TileAction::Settings(Page::Profile)),
                    set("Sounds", "sound", TileAction::Sounds),
                    row("Sound Style", sounds, "note", Cmd::SoundSet),
                ];
                // Changing this would pull the launcher in front of the game.
                if !over_game {
                    v.push(set("Full Screen", "screen", TileAction::Fullscreen));
                }
                v.extend([row("All Settings", String::new(), "gear", Cmd::Settings), row("Power", String::new(), "power", Cmd::Power)]);
                v
            }
        }
    }

    /// Whether the Guide button opens the Guide now.
    pub(crate) fn can_open_guide(&self, now: f64) -> bool {
        self.guide.is_none() && !self.seen_twice(now)
    }

    fn seen_twice(&self, now: f64) -> bool {
        let (at, by) = self.last_guide;
        now - at < DEBOUNCE && by != self.seats.acting
    }

    /// Open the Guide, or close it if it is open.
    pub fn guide_press(&mut self, over_game: bool, now: f64) {
        if self.seen_twice(now) {
            return;
        }
        self.last_guide = (now, self.seats.acting);
        if self.joining.is_some() && self.guide.as_ref().is_some_and(|g| g.closing.is_none()) {
            // The game waits for an answer, and gets one.
            (self.osk, self.entry) = (None, None);
            return self.join_run(Cmd::JoinNot, now);
        }
        (self.osk, self.entry) = (None, None);
        match &self.guide {
            Some(g) if g.closing.is_some() => self.call_guide_back(over_game, now),
            Some(_) => self.close_guide(true, now),
            None => {
                self.open_guide(over_game, now);
            }
        }
    }

    fn open_guide(&mut self, over_game: bool, now: f64) {
        self.guide = Some(Guide::new(over_game, self.seats.acting, now));
        self.play(Sound::GuideOpen);
        self.fx.push(Effect::GuideShown { over_game });
    }

    /// The button was pressed while it closes. It comes back from where it is, in the window it has, and starts from
    /// the beginning like any other. Not if it makes way for something else: that is what was asked for.
    fn call_guide_back(&mut self, over_game: bool, now: f64) {
        let on = |p: &u8| self.pads.is_none_or(|all| all.get(usize::from(*p) - 1).is_some_and(Option::is_some));
        let Some(g) = self.guide.as_ref().filter(|g| g.over_game == over_game && (g.back_to_game || !over_game)) else { return };
        if self.joining.is_some() || self.interlude.is_some() {
            return;
        }
        let mut new = Guide::new(over_game, self.seats.acting.or(g.by).filter(on), now);
        // The power menu and the questions look different, so after one of those it opens as usual.
        if !g.is_window() {
            // Where it moves faster, or not at all, it was out of sight sooner.
            (new.opened, new.turned) = (g.opened, (now, g.gone_for(now).min(CLOSING / anim::pace())));
        }
        self.guide = Some(new);
        self.play(Sound::GuideOpen);
        self.fx.push(Effect::GuideBack);
    }

    /// Nothing but the question who is playing, over the game, for this controller.
    pub(crate) fn open_joining(&mut self, pad: Option<u8>, now: f64) {
        if let Some(g) = self.guide.as_mut().filter(|g| g.closing.is_none()) {
            // It is there already, for the one before.
            g.by = pad;
            return;
        }
        let acting = std::mem::replace(&mut self.seats.acting, pad);
        self.open_guide(true, now);
        self.seats.acting = acting;
    }

    /// Ask whether to really close a game, in a window like the power menu.
    pub(crate) fn ask_in_window(&mut self, o: Open, now: f64) {
        let alone = self.guide.is_none();
        if alone {
            self.open_guide(false, now);
        }
        // Not by pressing A twice.
        self.guide_inner(Inner::Close, 1, now);
        if let Some(g) = &mut self.guide {
            (g.what, g.alone, g.opened) = (Some(o), alone, now);
        }
    }

    /// The Guide button was held: show the power menu, in place of the Guide if that is open.
    pub fn power_press(&mut self, over_game: bool, now: f64) {
        let opened = self.guide.is_none();
        if opened {
            self.guide_press(over_game, now);
        }
        let Some(g) = self.guide.as_mut().filter(|g| g.closing.is_none()) else { return };
        // Two sources can report the same hold, and a game that asks something comes first.
        if g.is_power() || g.inner == Some(Inner::Join) {
            return;
        }
        if !opened {
            self.play(Sound::GuideOpen);
        }
        self.show_power(now);
    }

    fn show_power(&mut self, now: f64) {
        self.guide_inner(Inner::Power, 0, now);
        if let Some(g) = &mut self.guide {
            g.opened = now;
        }
    }

    pub(crate) fn guide_inner(&mut self, i: Inner, at: usize, now: f64) {
        let Some(g) = &mut self.guide else { return };
        (g.inner, g.at, g.top) = (Some(i), at, keep_in_view(0, at, ROWS));
        g.shift = Tween::new(26.0, 0.0, now, 0.155, Ease::CubicOut);
    }

    /// Back from what is shown in place of the rows.
    fn guide_back(&mut self, now: f64) {
        let Some(g) = &mut self.guide else { return };
        match g.inner {
            Some(Inner::Sure(p)) => {
                self.guide_inner(Inner::Power, 0, now);
                let at = self.power_rows().iter().position(|r| r.cmd == Cmd::Turn(p)).unwrap_or(0);
                self.guide.as_mut().unwrap().at = at;
            }
            Some(Inner::Power) => return self.close_guide(true, now),
            Some(Inner::Close) if g.alone => return self.close_guide(true, now),
            Some(Inner::SignOut) => (g.inner, g.top) = (None, 0),
            _ => (g.inner, g.top) = (None, 0),
        }
        self.play(Sound::Back);
    }

    /// Whether the controller is off now. If not, the Guide stays to say so.
    pub fn pad_off(&mut self, off: bool, now: f64) {
        if off {
            self.close_guide(true, now);
        } else {
            self.say("Only a wireless Xbox controller can be turned off from here", now);
        }
    }

    /// Close it, either to go back to what was there before, or on to something on the dashboard. That is then
    /// the dashboard of whoever has the Guide.
    pub fn close_guide(&mut self, back: bool, now: f64) {
        if !back && self.guide.as_ref().is_some_and(|g| g.closing.is_none()) {
            self.keep_dashboard();
        }
        self.put_guide_away(back, now);
    }

    /// Close it, and leave the dashboard to whoever had it.
    pub fn put_guide_away(&mut self, back_to_game: bool, now: f64) {
        let Some(g) = self.guide.as_mut().filter(|g| g.closing.is_none()) else { return };
        g.closing = Some(now - g.gone_for(now));
        g.back_to_game = back_to_game && g.over_game;
        self.play(Sound::GuideClose);
        // Something else came to the front, or their controller went. Xenia still asks in its own window.
        if self.joining.is_some() && !self.join_busy() {
            self.leave_to_xenia(now);
        }
    }

    pub(crate) fn guide_tick(&mut self, now: f64) {
        if let Some(g) = &self.guide
            && g.closing.is_some_and(|c| now >= c + CLOSING)
        {
            self.fx.push(Effect::GuideGone { back_to_game: g.back_to_game });
            self.guide = None;
            self.step_back();
        }
    }

    /// The Guide's own window is on its way out, and the dashboard is what comes next.
    pub fn uncovers_dashboard(&self) -> bool {
        self.guide.as_ref().is_some_and(|g| g.over_game && g.closing.is_some() && !g.back_to_game)
    }

    pub(crate) fn guide_moving(&self, now: f64) -> bool {
        self.guide.as_ref().is_some_and(|g| g.closing.is_some() || g.gone_for(now) > 0.0 || now < g.opened + OPENING || self.joins() && self.join_times().1.is_some_and(|t| now < t + CLOSING) || !g.shift.done(now) || !g.nudge.done(now))
    }

    /// Which controller the Guide shows: the one used last, or the first there is.
    pub(crate) fn guide_pad(&self) -> Option<u8> {
        self.pad_used.or_else(|| self.pads.and_then(|p| p.iter().position(Option::is_some)).map(|i| i as u8 + 1))
    }
    pub(crate) fn guide_battery(&self) -> Option<Battery> {
        self.pads?.get(self.guide_pad()? as usize - 1).copied().flatten()
    }

    /// The bar of an almost empty battery is on for half a second, and then off for as long.
    pub(crate) fn battery_lit(&self, now: f64) -> bool {
        self.guide.as_ref().is_none_or(|g| ((now - g.opened) / FLASH).floor() as i64 % 2 == 0)
    }
    /// When that changes next, if it is to be seen.
    pub(crate) fn battery_due(&self, now: f64) -> Option<f64> {
        let g = self.guide.as_ref().filter(|g| g.closing.is_none() && !g.is_window())?;
        let empty = matches!(self.guide_battery()?, Battery::Level(0) | Battery::Charging(0));
        empty.then(|| g.opened + (((now - g.opened) / FLASH).floor() + 1.0) * FLASH)
    }

    /// The song's progress moves by itself, slowly.
    pub(crate) fn player_due(&self, now: f64) -> Option<f64> {
        let shown = self.guide.as_ref().is_some_and(|g| g.page == MUSIC && g.closing.is_none());
        if !shown || !self.player.song.as_ref().is_some_and(|s| s.playing) {
            return None;
        }
        // Right when the next second begins, so that all of them are as long.
        let t = self.player.position(now);
        Some(now + (t.floor() + 1.001 - t).min(0.25))
    }

    /// Returns whether it is another song, or plays on or stopped.
    pub fn set_player(&mut self, song: Option<Song>, volume: Option<(f32, bool)>, now: f64) -> bool {
        let same = |s: &Option<Song>| s.as_ref().map(|s| Song { at: 0.0, ..s.clone() });
        let changed = same(&self.player.song) != same(&song);
        let mut song = song;
        // Apps do not always tell the time to the fraction of a second. It does not go back for that.
        if let Some(s) = song.as_mut().filter(|s| !changed && s.playing) {
            let shown = self.player.position(now);
            if (0.0..BEHIND).contains(&(shown - s.at)) {
                s.at = shown;
            }
        }
        self.player = Player { song, volume, seen: now };
        // The tiles do not move under anyone's eyes.
        if self.layout.tabs[self.tab].key != "music" && self.view.done(now) {
            self.arrange_tab("music");
        }
        changed
    }

    pub fn guide_page(&mut self, to: usize, now: f64) {
        let Some(g) = self.guide.as_mut().filter(|g| to < PAGES && (to != g.page || g.inner.is_some())) else { return };
        g.shift = Tween::new(if to >= g.page { 26.0 } else { -26.0 }, 0.0, now, 0.155, Ease::CubicOut);
        (g.page, g.inner, g.top, g.control) = (to, None, 0, Control::Play);
        self.play(Sound::Tab);
    }

    pub fn guide_row(&mut self, to: usize, now: f64) {
        let rows = self.guide_rows().len();
        let Some(g) = self.guide.as_mut().filter(|g| to < rows && to != g.row()) else { return };
        if g.inner.is_some() { g.at = to } else { g.sel[g.page] = to }
        g.top = keep_in_view(g.top, to, ROWS);
        g.nudge = Tween::new(5.0, 0.0, now, 0.105, Ease::CubicOut);
        self.play(Sound::Focus);
    }

    pub fn guide_control(&mut self, c: Control) {
        if let Some(g) = self.guide.as_mut().filter(|g| g.control != c) {
            g.control = c;
            self.play(Sound::Focus);
        }
    }

    /// Moving about the player. Past its left or right end lies the next section.
    fn player_input(&mut self, a: Action, at: Control, now: f64) {
        use Control::*;
        let to = match (a, at) {
            (Action::Left, Next | Play) => Previous,
            (Action::Left, Louder) => Quieter,
            (Action::Left, Mute) => Louder,
            (Action::Left, Previous | Quieter) => return self.guide_page(MUSIC - 1, now),
            (Action::Right, Previous | Play) => Next,
            (Action::Right, Quieter) => Louder,
            (Action::Right, Louder) => Mute,
            (Action::Right, Next | Mute) => return self.guide_page(MUSIC + 1, now),
            (Action::Down, Previous | Next) => Play,
            (Action::Down, Play) => Quieter,
            (Action::Up, Quieter | Louder | Mute) => Play,
            (Action::Up, Play) => Previous,
            (Action::Activate, c) => {
                return self.fx.push(Effect::Media(match c {
                    Previous => MediaKey::Previous,
                    Next => MediaKey::Next,
                    Play => MediaKey::PlayPause,
                    Quieter => MediaKey::VolumeDown,
                    Louder => MediaKey::VolumeUp,
                    Mute => MediaKey::Mute,
                }));
            }
            _ => return,
        };
        self.guide_control(to);
    }

    pub(crate) fn guide_input(&mut self, a: Action, now: f64) {
        let Some(g) = self.guide.as_ref().filter(|g| g.closing.is_none()) else { return };
        if g.inner == Some(Inner::Join) {
            return self.join_input(a, now);
        }
        // A rescan can shorten a page while it is open.
        let (page, control, inner) = (g.page, g.control, g.inner.is_some());
        let window = g.is_window();
        let sel = g.row().min(self.guide_rows().len().saturating_sub(1));
        match a {
            // There are no sections to go to from a window.
            _ if window && !matches!(a, Action::Up | Action::Down | Action::Activate | Action::Back | Action::Options) => {}
            Action::Left | Action::Right | Action::Up | Action::Down | Action::Activate if page == MUSIC && !inner => self.player_input(a, control, now),
            Action::Up => self.guide_row(sel.saturating_sub(1), now),
            Action::Down => self.guide_row(sel + 1, now),
            Action::Back | Action::Left if inner => self.guide_back(now),
            Action::Left | Action::PrevTab => self.guide_page(page.wrapping_sub(1), now),
            Action::Right | Action::NextTab => self.guide_page(page + 1, now),
            Action::Back => self.close_guide(true, now),
            Action::Activate => {
                if let Some(r) = self.guide_rows().into_iter().nth(sel) {
                    self.guide_run(r.cmd, now);
                }
            }
            Action::JumpBack => self.guide_page(0, now),
            Action::JumpNext => self.guide_page(PAGES - 1, now),
            Action::Options => self.close_guide(true, now),
            // X signs out or in, and Y goes home.
            Action::Details if !inner && self.signed_out => self.guide_run(Cmd::SignIn, now),
            Action::Details if !inner => self.guide_run(Cmd::SignOut, now),
            Action::Search if !inner => self.guide_run(Cmd::Home, now),
            Action::Search | Action::Details | Action::Guide | Action::Power | Action::Caps | Action::Symbols => {}
        }
    }

    #[cfg(test)]
    pub(crate) fn guide_launch(&mut self, r: Ref, now: f64) {
        self.guide_run(Cmd::Launch(r), now);
    }

    fn guide_run(&mut self, cmd: Cmd, now: f64) {
        let before = self.fx.len();
        self.guide_do(cmd, now);
        // What was asked for would be behind the launch screen, which takes every button for itself.
        // It stays for minutes if what was started is never recognised.
        if self.fx[before..].contains(&Effect::ShowLauncher) {
            self.leave_starting(now);
        }
    }

    fn guide_do(&mut self, cmd: Cmd, now: f64) {
        self.play(Sound::Select);
        match cmd {
            Cmd::Nothing => {}
            Cmd::Resume => match self.open_game().cloned() {
                Some(g) => {
                    self.put_guide_away(false, now);
                    self.enter(g, now);
                }
                // Its window was not found, so go back to what was in front.
                None => self.close_guide(true, now),
            },
            Cmd::Close(o) if !o.app && self.guide.as_ref().is_some_and(|g| g.inner != Some(Inner::Close)) => self.ask_close(o, now),
            Cmd::Close(o) => {
                self.close_guide(false, now);
                self.fx.push(Effect::ShowLauncher);
                // It may have closed, or have another window, since this was asked.
                if let Some(o) = self.live.open.iter().find(|x| x.is(&o.title, o.target.as_deref()) && !x.windows.is_empty()).cloned() {
                    self.close_now(o, now);
                }
            }
            Cmd::Friends => {
                self.guide_inner(Inner::Friends, 0, now);
                self.look_for_friends(now);
            }
            Cmd::Friend(n) => {
                self.close_guide(false, now);
                self.chat(n);
            }
            Cmd::Launch(r) => {
                self.close_guide(false, now);
                let before = self.fx.len();
                self.live.starting = None;
                self.launch(r, now);
                // It asks or says something first, which can only be seen on the dashboard.
                let opens = self.fx[before..].iter().any(|e| matches!(e, Effect::Open { .. } | Effect::Enter { .. }));
                if !opens && self.live.starting.is_none() {
                    self.fx.push(Effect::ShowLauncher);
                }
            }
            Cmd::SoundSet => self.change_item(Item::SoundSet, true, now),
            Cmd::Power => self.show_power(now),
            Cmd::Back => self.guide_back(now),
            // Asked first, with No selected.
            Cmd::SignOut if self.guide.as_ref().is_some_and(|g| g.inner != Some(Inner::SignOut)) => self.guide_inner(Inner::SignOut, 1, now),
            Cmd::SignOut => {
                self.put_guide_away(false, now);
                self.sign_out(now);
            }
            Cmd::SignIn | Cmd::CreateProfile => {
                self.close_guide(false, now);
                self.fx.push(Effect::ShowLauncher);
                self.leave_screens(now);
                self.open_people(now);
                if cmd == Cmd::CreateProfile {
                    self.create_person(now);
                }
            }
            Cmd::PadOff => self.fx.push(Effect::PadOff),
            Cmd::Join(_) | Cmd::JoinNew | Cmd::JoinNot => self.join_run(cmd, now),
            // Nothing is lost by sleeping. For the others, Cancel is the one that is selected.
            Cmd::Turn(p) if p != Power::Sleep => self.guide_inner(Inner::Sure(p), 1, now),
            Cmd::Turn(p) | Cmd::Do(p) => {
                self.close_guide(true, now);
                self.fx.push(Effect::Power(p));
            }
            Cmd::Leave => {
                self.stop_following();
                self.close_guide(true, now);
                // Nothing is drawn once the dashboard is gone, so there is no time to close slowly.
                let over = self.guide.as_ref().is_some_and(|g| g.over_game);
                if !over {
                    self.guide = None;
                    self.fx.push(Effect::GuideGone { back_to_game: false });
                    self.step_back();
                }
                self.go(crate::interlude::Kind::Leaving, !over, now);
            }
            Cmd::Home | Cmd::Settings => {
                self.close_guide(false, now);
                self.fx.push(Effect::ShowLauncher);
                self.leave_screens(now);
                let key = if cmd == Cmd::Home { "home" } else { "settings" };
                if let Some(i) = self.layout.tabs.iter().position(|t| t.key == key) {
                    self.go_tab(i, now);
                }
            }
            Cmd::Tile(a) => {
                use TileAction as T;
                if matches!(a, T::MyGames | T::MyApps | T::MyPins | T::Friends | T::Achievements | T::Profiles | T::Personalise | T::Settings(_)) {
                    self.leave_screens(now);
                    self.fx.push(Effect::ShowLauncher);
                }
                // Settings are worth changing several at a time; everything else leaves the Guide.
                if !matches!(a, T::Fullscreen | T::Accent | T::Sounds | T::Startup | T::Boot) {
                    self.close_guide(false, now);
                }
                self.run(a, now);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Layout, Settings, Wake, What};

    fn open(over: bool) -> State {
        let mut s = State::new(Layout::built_in(), Settings::default(), 0.0);
        s.guide_press(over, 5.0);
        s.take_effects();
        s
    }
    fn select(s: &mut State, label: &str, now: f64) {
        let i = s.guide_rows().iter().position(|r| r.label == label).unwrap_or_else(|| panic!("no row {label}"));
        s.guide_row(i, now);
        s.input(Action::Activate, now);
    }

    fn is_open(s: &State) -> bool {
        s.guide.as_ref().is_some_and(|g| g.closing.is_none())
    }

    #[test]
    fn one_press_seen_twice_counts_once() {
        let mut s = open(false);
        s.seats.acting = Some(1);
        s.guide_press(false, 5.02);
        assert!(is_open(&s), "the keyboard was first");
        s.guide_press(false, 6.0);
        s.seats.acting = None;
        s.guide_press(false, 6.02);
        assert!(!is_open(&s), "and now the controller");
    }

    #[test]
    fn every_press_counts_however_fast_they_come() {
        for (over, twice) in [(false, false), (true, false), (false, true), (true, true)] {
            for every in [1, 4, 8, 12, 18, 30, 34, 42, 60, 110] {
                let mut s = State::new(Layout::built_in(), Settings::default(), 0.0);
                let (mut frame, mut gone, mut shown, mut left) = (600, 0.0, 0, 0);
                for press in 1..=25 {
                    for by in [Some(1), None].into_iter().take(if twice { 2 } else { 1 }) {
                        s.seats.acting = by;
                        s.guide_press(over, frame as f64 / 120.0 + if by.is_none() { 0.003 } else { 0.0 });
                    }
                    s.seats.acting = None;
                    assert_eq!(is_open(&s), press % 2 == 1, "press {press}, one every {every} frames, over a game: {over}");
                    for _ in 0..every {
                        frame += 1;
                        let now = frame as f64 / 120.0;
                        s.tick(now);
                        let g = s.guide.as_ref().map(|g| g.gone_for(now));
                        // Nothing jumps, except that a new one starts anew.
                        assert!(g.is_none_or(|g| g == 0.0 || (g - gone).abs() < 1.1 / 120.0), "{gone} and then {g:?}");
                        gone = g.unwrap_or(0.0);
                        let fx = s.take_effects();
                        shown += fx.iter().filter(|e| matches!(e, Effect::GuideShown { over_game } if *over_game == over)).count();
                        left += fx.iter().filter(|e| matches!(e, Effect::GuideGone { back_to_game } if *back_to_game == over)).count();
                    }
                }
                assert_eq!(shown, left + 1, "a window for each that was not there any more");
                // It closes in 34 frames, and is called back before that.
                assert_eq!(shown, if every <= 30 { 1 } else { 13 }, "one every {every} frames");
                s.tick(frame as f64 / 120.0 + 1.0);
                assert!(is_open(&s) && s.wake(frame as f64 / 120.0 + 1.0) != Wake::Now, "and then it rests");
            }
        }
    }

    #[test]
    fn called_back_it_starts_from_the_beginning() {
        for over in [false, true] {
            let mut s = open(over);
            s.guide_page(PAGES - 1, 6.0);
            s.input(Action::Down, 6.1);
            s.guide_press(over, 7.0);
            s.guide_press(over, 7.1);
            let g = s.guide.as_ref().unwrap();
            assert_eq!((g.page, g.row(), g.closing), (HOME, 0, None));
            assert!((g.gone_for(7.1) - 0.1).abs() < 1e-9 && g.gone_for(7.2) < 1e-9, "from where it was");
            // So does the power menu, which the button puts away like the Guide.
            s.power_press(over, 8.0);
            assert!(s.guide.as_ref().unwrap().is_power());
            s.guide_press(over, 9.0);
            s.guide_press(over, 9.1);
            let g = s.guide.as_ref().unwrap();
            assert!(!g.is_power() && is_open(&s) && g.opened == 9.1 && g.gone_for(9.1) == 0.0);
        }
    }

    #[test]
    fn it_does_not_come_back_in_the_way_of_something_else() {
        // Another program came to the front, or something on the dashboard was chosen.
        let mut s = open(true);
        s.put_guide_away(false, 6.0);
        s.guide_press(true, 6.1);
        assert!(!is_open(&s));
        s.tick(7.0);
        s.guide_press(true, 7.1);
        assert!(is_open(&s), "but it can be opened again");
        // The dashboard is not what is in front any more.
        let mut s = open(false);
        s.put_guide_away(false, 6.0);
        s.guide_press(true, 6.1);
        assert!(!is_open(&s));
        // Nobody could close it with a controller that is not there any more.
        let mut s = State::new(Layout::built_in(), Settings::default(), 0.0);
        s.set_pads(crate::pad::first([Some(Battery::Unknown)]), 4.0);
        assert!(s.pad_acts(1, Action::Guide, 5.0));
        s.guide_press(true, 5.0);
        s.seats.acting = None;
        s.set_pads(Default::default(), 6.0);
        assert!(!is_open(&s));
        s.guide_press(true, 6.1);
        assert!(is_open(&s) && s.guide.as_ref().unwrap().by.is_none());
    }

    #[test]
    fn takes_input_from_the_dashboard_and_gives_it_back() {
        let mut s = open(false);
        let (tab, tile) = (s.tab, s.focus[s.tab]);
        for a in [Action::Down, Action::Right, Action::NextTab, Action::NextTab, Action::Up] {
            s.input(a, 6.0);
        }
        assert_eq!((s.tab, s.focus[s.tab]), (tab, tile));
        assert_eq!(s.guide.as_ref().unwrap().page, PAGES - 1, "stops at the last page");
        s.input(Action::Back, 7.0);
        s.tick(8.0);
        assert!(s.guide.is_none());
        s.input(Action::Down, 9.0);
        assert_ne!(s.focus[s.tab], tile);
    }

    #[test]
    fn back_returns_to_the_game_but_home_does_not() {
        let mut s = open(true);
        s.input(Action::Back, 6.0);
        s.tick(7.0);
        assert!(s.take_effects().contains(&Effect::GuideGone { back_to_game: true }));

        let mut s = open(true);
        select(&mut s, "Home", 6.0);
        s.tick(7.0);
        let fx = s.take_effects();
        assert!(fx.contains(&Effect::ShowLauncher) && fx.contains(&Effect::GuideGone { back_to_game: false }));
    }

    #[test]
    fn my_games_opens_in_the_launcher() {
        let mut s = open(true);
        s.input(Action::PrevTab, 6.0);
        s.input(Action::PrevTab, 6.1);
        select(&mut s, "My Games", 6.2);
        assert!(s.shelf().is_some());
        assert!(s.take_effects().contains(&Effect::ShowLauncher));
    }

    #[test]
    fn settings_stay_open_and_the_volume_can_be_pressed_again() {
        let mut s = open(false);
        s.guide_page(4, 6.0);
        select(&mut s, "Sounds", 6.1);
        assert!(!s.settings.sounds && s.guide.as_ref().unwrap().closing.is_none());
        s.guide_page(MUSIC, 6.2);
        for a in [Action::Down, Action::Right, Action::Activate, Action::Activate] {
            s.input(a, 6.3);
        }
        assert_eq!(s.take_effects().iter().filter(|e| **e == Effect::Media(MediaKey::VolumeUp)).count(), 2);
    }

    #[test]
    fn the_player_leads_on_to_the_sections_beside_it() {
        let mut s = open(false);
        let page = |s: &State| s.guide.as_ref().unwrap().page;
        for (a, n) in [(Action::Left, 2), (Action::Right, 2)] {
            s.guide_page(MUSIC, 6.0);
            for _ in 0..n {
                s.input(a, 6.1);
            }
            assert_eq!(page(&s), if a == Action::Left { MUSIC - 1 } else { MUSIC + 1 });
        }
    }

    #[test]
    fn the_song_moves_on_by_itself() {
        let mut s = open(false);
        s.guide_page(MUSIC, 6.0);
        let song = |playing| Some(Song { at: 10.0, length: 60.0, playing, ..Default::default() });
        s.set_player(song(true), None, 7.0);
        assert_eq!(s.player.position(9.0), 12.0);
        assert_eq!(s.player.position(900.0), 60.0);
        assert_eq!(s.wake(8.0), Wake::At(8.25));
        // It is drawn again right when a second is over, and not before.
        assert!(matches!(s.wake(8.9), Wake::At(t) if t > 9.0 && t < 9.01));
        s.set_player(song(false), None, 9.0);
        assert_eq!((s.player.position(20.0), s.wake(20.0)), (10.0, Wake::Never));
    }

    #[test]
    fn the_seconds_of_a_song_never_go_back_and_forth() {
        let mut s = open(false);
        let song = |at| Some(Song { at, length: 60.0, playing: true, ..Default::default() });
        // Told twice a second by an app that leaves out the fractions, or is a little late.
        let mut shown = vec![];
        for i in 0..200 {
            let t = i as f64 / 10.0;
            if i % 5 == 0 {
                s.set_player(song((t + 10.4).floor()), None, 7.0 + t);
            }
            shown.push(s.player.position(7.0 + t));
        }
        assert!(shown.windows(2).all(|w| (w[1] - w[0] - 0.1).abs() < 0.71 && w[1] >= w[0]), "{shown:?}");
        let seconds: Vec<_> = shown[20..].iter().map(|t| *t as u64).collect();
        let long: Vec<_> = seconds.chunk_by(|a, b| a == b).map(<[_]>::len).collect();
        assert!(long[1..long.len() - 1].iter().all(|n| *n == 10), "all are as long: {seconds:?}");
        // Somebody went back or ahead in it.
        s.set_player(song(5.0), None, 30.0);
        assert_eq!(s.player.position(30.0), 5.0);
        s.set_player(song(50.0), None, 31.0);
        assert_eq!(s.player.position(31.0), 50.0);
    }

    #[test]
    fn return_to_game_finds_the_game_even_from_the_dashboard() {
        let mut s = open(false);
        assert!(!s.guide_rows().iter().any(|r| r.label == "Return to Game"));
        let game = Open { title: "Portal 2".into(), windows: vec![5], ..Default::default() };
        s.live.open = vec![Open { title: "Paint".into(), app: true, windows: vec![4], ..Default::default() }, game.clone()];
        select(&mut s, "Return to Game", 6.0);
        s.tick(7.0);
        let fx = s.take_effects();
        assert!(fx.contains(&Effect::Enter { window: 5, hide: true }) && fx.contains(&Effect::GuideGone { back_to_game: false }));
        let waits: Vec<_> = fx.iter().filter(|e| e.gives_way()).collect();
        assert_eq!(waits, [&Effect::Enter { window: 5, hide: true }], "the game does not get the button that led to it");
        // Its window is unknown: whatever was in front comes back.
        let mut s = open(true);
        select(&mut s, "Return to Game", 6.0);
        s.tick(7.0);
        assert!(s.take_effects().contains(&Effect::GuideGone { back_to_game: true }));
        assert!(Effect::GuideGone { back_to_game: true }.gives_way());
    }

    #[test]
    fn what_is_open_comes_first_and_only_once() {
        let titles = |s: &State| s.guide_rows().into_iter().map(|r| r.label).collect::<Vec<_>>();
        for over in [false, true] {
            let mut s = busy(over, false, false);
            let (game, app) = ("G002", "Paint");
            assert_eq!(titles(&s)[0], "Return to Game");
            assert!(!titles(&s).contains(&game.into()), "it has a row already: {:?}", titles(&s));
            s.take_effects();
            s.input(Action::Activate, 6.0);
            assert!(s.take_effects().contains(&Effect::Enter { window: 5, hide: true }), "the Guide button and A go back to the game");
            // Over an app, that is what comes first. An app behind something else can still be gone to.
            let mut s = busy(over, false, false);
            s.live.open.remove(0);
            s.live.front = over.then_some(6);
            assert_eq!(titles(&s)[0], if over { "Return to App" } else { "Home" });
            assert_eq!(titles(&s).contains(&app.into()), !over, "{:?}", titles(&s));
        }
    }

    #[test]
    fn what_is_open_can_be_closed_from_the_guide() {
        let mut s = open(true);
        s.live.open = vec![Open { title: "Netflix".into(), app: true, windows: vec![4], ..Default::default() }, Open { title: "Portal 2".into(), windows: vec![5], ..Default::default() }];
        let names = |s: &State| s.guide_rows().iter().map(|r| format!("{} {}", r.label, r.value).trim().to_string()).take(4).collect::<Vec<_>>();
        assert_eq!(names(&s), ["Return to Game Portal 2", "Home", "Close Game Portal 2", "Friends"], "an app that was not opened from here is left alone");
        s.live.front = Some(4);
        assert_eq!(names(&s)[3], "Close App Netflix");
        select(&mut s, "Close App", 6.0);
        s.tick(7.0);
        assert!(s.take_effects().contains(&Effect::Close(vec![4])));
        let mut s = open(true);
        s.live.open = vec![Open { title: "Portal 2".into(), windows: vec![5], ..Default::default() }];
        select(&mut s, "Close Game", 6.0);
        let g = s.guide.as_ref().unwrap();
        assert!(g.is_window() && g.warns() && s.question.is_none(), "a game is asked about first, in a window like the power menu");
        assert_eq!((s.guide_heading(), s.power_note().as_str()), ("Close Game", "Are you sure you would like to close Portal 2? Any unsaved progress will be lost."));
        assert_eq!(labels(&s), ["Close Portal 2", "Cancel"]);
        s.input(Action::Activate, 7.0);
        assert!(s.guide.as_ref().unwrap().inner.is_none(), "back to the Guide");
        select(&mut s, "Close Game", 7.5);
        assert!(!s.take_effects().contains(&Effect::Close(vec![5])));
        s.input(Action::Up, 8.0);
        s.input(Action::Activate, 8.0);
        let fx = s.take_effects();
        assert!(fx.contains(&Effect::ShowLauncher) && fx.contains(&Effect::Close(vec![5])), "{fx:?}");
        // It has another window by the time the answer comes, or none any more.
        for (now_open, closes) in [(vec![8], Some(Effect::Close(vec![8]))), (vec![], None)] {
            let mut s = open(true);
            let portal = |windows| Open { title: "Portal 2".into(), windows, ..Default::default() };
            s.live.open = vec![portal(vec![5])];
            select(&mut s, "Close Game", 6.0);
            s.set_open(if now_open.is_empty() { vec![] } else { vec![portal(now_open)] }, None, false, 7.0);
            s.take_effects();
            s.input(Action::Up, 8.0);
            s.input(Action::Activate, 8.0);
            assert_eq!(s.take_effects().into_iter().find(|e| matches!(e, Effect::Close(_))), closes);
        }
    }

    #[test]
    fn friends_open_inside_the_guide() {
        let mut s = open(true);
        let f = |i: usize| crate::friends::Friend { id: i.to_string(), name: format!("F{i:02}"), status: "Online", ..Default::default() };
        s.friends_reply(crate::friends::Reply::Online { friends: (0..12).map(f).collect(), total: 12 }, 5.5);
        select(&mut s, "Friends", 6.0);
        for _ in 0..9 {
            s.input(Action::Down, 6.5);
        }
        assert_eq!(s.guide.as_ref().unwrap().top, 3, "scrolls to keep the row in view");
        s.input(Action::Activate, 7.0);
        assert!(s.take_effects().iter().any(|e| matches!(e, Effect::Open { target, .. } if target.ends_with("/9"))));
        let mut s = open(true);
        select(&mut s, "Friends", 6.0);
        assert_eq!(s.guide_rows()[0].label, "Set up friends");
        s.input(Action::Back, 7.0);
        assert!(s.guide.as_ref().is_some_and(|g| g.inner.is_none() && g.closing.is_none()), "back to the section first");
    }

    fn labels(s: &State) -> Vec<String> {
        s.guide_rows().into_iter().map(|r| r.label).collect()
    }

    #[test]
    fn holding_the_button_shows_the_power_options() {
        let mut s = State::new(Layout::built_in(), Settings::default(), 0.0);
        s.power_press(true, 5.0);
        assert!(s.take_effects().contains(&Effect::GuideShown { over_game: true }));
        assert_eq!(labels(&s), ["Exit Dashboard", "Turn Off Controller", "Sleep", "Restart", "Shut Down", "Sign Out", "Turn Off Launcher"]);
        assert!(s.guide_rows().iter().all(|r| crate::images::has_icon(&r.icon["icon:".len()..])));
        s.input(Action::Down, 5.5);
        s.power_press(true, 5.6);
        assert_eq!(s.guide.as_ref().unwrap().row(), 1, "reported twice, shown once");
        s.input(Action::Back, 6.0);
        s.tick(7.0);
        assert!(s.guide.is_none() && s.take_effects().contains(&Effect::GuideGone { back_to_game: true }));

        // It takes the place of a Guide that is open, whichever section that shows.
        for page in 0..PAGES {
            let mut s = open(false);
            s.guide_page(page, 6.0);
            s.power_press(false, 6.1);
            for a in [Action::Down, Action::Left, Action::Right, Action::PrevTab, Action::NextTab, Action::JumpBack, Action::JumpNext] {
                s.input(a, 6.2);
            }
            assert!(s.guide.as_ref().is_some_and(|g| g.is_power() && g.row() == 1), "there is no way from it into the sections");
            s.input(Action::Back, 6.3);
            assert!(s.guide.as_ref().unwrap().closing.is_some(), "and the Guide does not come back");
        }
        let mut s = open(false);
        s.guide_page(PAGES - 1, 6.2);
        select(&mut s, "Power", 6.3);
        assert!(s.guide.as_ref().unwrap().is_power());
        // A tap puts it away.
        s.guide_press(false, 6.4);
        assert!(s.guide.as_ref().unwrap().closing.is_some());
    }

    #[test]
    fn the_pc_is_only_turned_off_after_asking() {
        for (label, p) in [("Restart", Power::Restart), ("Shut Down", Power::ShutDown), ("Sign Out", Power::SignOut)] {
            let mut s = open(true);
            s.power_press(true, 6.0);
            select(&mut s, label, 6.1);
            // Pressing the same button once more changes nothing.
            s.input(Action::Activate, 6.2);
            assert!(!s.take_effects().iter().any(|e| matches!(e, Effect::Power(_))));
            assert_eq!(s.guide_rows()[s.guide.as_ref().unwrap().row()].label, label, "back at the same row");
            s.input(Action::Activate, 6.3);
            s.input(Action::Up, 6.4);
            s.input(Action::Activate, 6.5);
            assert!(s.take_effects().contains(&Effect::Power(p)));
        }
        let mut s = open(true);
        s.power_press(true, 6.0);
        select(&mut s, "Sleep", 6.1);
        assert!(s.take_effects().contains(&Effect::Power(Power::Sleep)));
    }

    #[test]
    fn an_almost_empty_battery_flashes_while_the_guide_is_open() {
        for over in [false, true] {
            let mut s = open(over);
            let at = s.guide.as_ref().unwrap().opened;
            s.pads = Some(crate::pad::first([Some(Battery::Level(1)), Some(Battery::Level(0))]));
            assert_eq!(s.battery_due(at + 2.1), None, "only the first one is low, and that is shown");
            s.pad_used = Some(2);
            assert_eq!([2.1, 2.6, 3.1].map(|t| s.battery_lit(at + t)), [true, false, true]);
            assert!(matches!(s.wake(at + 2.1), crate::state::Wake::At(t) if (t - at - 2.5).abs() < 1e-6), "drawn again only when it changes");
            s.guide_press(over, at + 3.0);
            assert_eq!(s.battery_due(at + 3.1), None, "it closes");
        }
    }

    #[test]
    fn the_dashboard_can_be_left_and_called_back() {
        let mut s = open(false);
        s.power_press(false, 6.0);
        select(&mut s, "Exit Dashboard", 6.1);
        s.tick(8.0);
        let fx = s.take_effects();
        let at = |e| fx.iter().position(|f| *f == e).unwrap();
        assert!(at(Effect::GuideGone { back_to_game: false }) < at(Effect::Leave) && s.guide.is_none(), "all done before nothing is drawn any more");
        assert!(!fx.contains(&Effect::Exit));
        s.away = true;
        s.guide_press(true, 9.0);
        assert!(labels(&s).contains(&"Home".into()));
        s.power_press(true, 9.1);
        assert!(!labels(&s).contains(&"Exit Dashboard".into()), "it is not there to be left");

        // Over a game, the Guide closes as usual and the game gets the screen back.
        let mut s = open(true);
        s.power_press(true, 6.0);
        select(&mut s, "Exit Dashboard", 6.1);
        assert!(s.take_effects().contains(&Effect::Leave) && s.guide.is_some());
        s.tick(7.0);
        assert!(s.take_effects().contains(&Effect::GuideGone { back_to_game: true }));
    }

    #[test]
    fn the_guide_stays_if_the_controller_does() {
        let mut s = open(true);
        s.power_press(true, 6.0);
        select(&mut s, "Turn Off Controller", 6.1);
        assert!(s.take_effects().contains(&Effect::PadOff));
        s.pad_off(false, 8.0);
        assert!(s.toast.is_some() && s.guide.as_ref().unwrap().closing.is_none());
        s.pad_off(true, 9.0);
        assert!(s.guide.as_ref().unwrap().closing.is_some());
    }

    #[test]
    fn x_signs_out_after_asking_and_then_signs_in() {
        let mut s = open(true);
        s.input(Action::Details, 6.0);
        assert_eq!(s.guide_heading(), "Sign Out");
        assert_eq!(s.guide_rows()[s.guide.as_ref().unwrap().row()].label, "No");
        s.input(Action::Activate, 6.1);
        assert!(!s.signed_out && s.guide.as_ref().unwrap().inner.is_none(), "No goes back");
        s.input(Action::Details, 6.2);
        select(&mut s, "Yes", 6.3);
        assert!(s.signed_out && s.take_effects().contains(&Effect::ShowLauncher), "to the home screen");
        s.tick(6.35);
        s.tick(7.0);
        s.guide_press(false, 7.0);
        let rows: Vec<String> = s.guide_rows().into_iter().map(|r| r.label).collect();
        assert!(["Sign In", "Create Profile"].iter().all(|l| rows.iter().any(|r| r == l)) && !rows.iter().any(|r| r == "Friends"), "{rows:?}");
        s.input(Action::Details, 7.4);
        assert!(s.take_effects().contains(&Effect::ShowLauncher));
        assert!(matches!(s.screens.last(), Some(crate::shelf::Screen::People(_))));
        // Choosing whoever was here before signs in again.
        s.tick(8.0);
        s.input(Action::Activate, 8.0);
        assert!(s.take_effects().contains(&Effect::Switch(String::new())));
        s.become_person(String::new(), Settings::default(), Default::default(), 8.1);
        assert!(!s.signed_out && s.screens.is_empty());
    }

    #[test]
    fn rests_when_nothing_moves() {
        let mut s = open(true);
        assert_eq!(s.wake(5.1), Wake::Now);
        s.tick(7.0);
        assert_eq!(s.wake(7.0), Wake::Never);
    }

    #[test]
    fn every_page_fits_and_has_real_icons() {
        for (over, signed_out) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut s = open(over);
            s.signed_out = signed_out;
            s.set_games(
                (0..9)
                    .map(|i| crate::library::Game { title: format!("G{i}"), target: format!("x{i}"), last_played: i, ..Default::default() })
                    .collect(),
            );
            s.live.open = vec![Open { title: "G1".into(), windows: vec![1], ..Default::default() }, Open { title: "A".into(), app: true, windows: vec![2], ..Default::default() }];
            s.live.front = Some(2);
            for p in (0..PAGES).filter(|&p| p != MUSIC) {
                s.guide_page(p, 6.0);
                let rows = s.guide_rows();
                assert!((1..=ROWS).contains(&rows.len()), "page {p} has {} rows", rows.len());
                for r in rows {
                    assert!(crate::images::has_icon(&r.icon["icon:".len()..]), "{} has no icon {}", r.label, r.icon);
                }
            }
        }
    }

    /// What the screen on top is.
    fn on_top(s: &State) -> &'static str {
        use crate::shelf::{Screen, Which};
        match s.screens.last() {
            None if s.question.is_some() => "question",
            None => "",
            Some(Screen::Shelf(x)) => match x.which {
                Which::Games => "games",
                Which::Apps => "apps",
                Which::Pins => "pins",
            },
            Some(Screen::People(_)) => "people",
            Some(Screen::AllAchievements(_)) => "achievements",
            Some(Screen::Friends(_)) => "friends",
            Some(Screen::Chooser(crate::lists::Purpose::Steam { .. }, _)) => "accounts",
            Some(Screen::Settings(Page::Personalise, _)) => "personalise",
            Some(Screen::Settings(Page::Profile, _)) => "profile",
            Some(_) => "another",
        }
    }

    /// A game and an app are open, and the Guide is over the game or the dashboard.
    fn busy(over: bool, signed_out: bool, linked: bool) -> State {
        let mut s = State::new(Layout::built_in(), Settings::default(), 0.0);
        s.set_games(crate::state::tests::games(4));
        s.set_apps(vec![crate::state::tests::app("Paint", 9)]);
        s.book.pins = vec!["Paint.exe".into()];
        s.history_changed();
        if linked {
            s.steam_found(vec![crate::accounts::Account { id: 77, profile: crate::state::Profile { name: "Ada".into(), picture: None } }], Some(77));
        }
        s.signed_out = signed_out;
        s.live.open = vec![
            Open { title: "G002".into(), target: Some("steam://rungameid/2".into()), windows: vec![5], ..Default::default() },
            Open { title: "Paint".into(), target: Some("Paint.exe".into()), app: true, windows: vec![6], ..Default::default() },
        ];
        s.guide_press(over, 5.0);
        s.live.front = over.then_some(5);
        s.take_effects();
        s
    }

    /// What a button of the Guide does: whether the Guide stays, whether the dashboard comes to the
    /// front, what is on the dashboard then, and what else has to happen.
    struct Does {
        stays: bool,
        front: bool,
        screen: &'static str,
        also: Vec<Effect>,
        /// Whatever was in front comes back.
        back: bool,
    }

    fn does(label: &str, s: &State) -> Does {
        let shows = |screen| Does { stays: false, front: true, screen, also: vec![], back: false };
        let stays = |also| Does { stays: true, front: false, screen: "", also, back: false };
        let gone = |also| Does { stays: false, front: false, screen: "", also, back: false };
        let steam = |uri: &str| gone(vec![Effect::Open { target: format!("steam://{uri}"), args: String::new(), what: What::Link }]);
        let linked = s.steam_id().is_some();
        match label {
            "Home" | "All Settings" => shows(""),
            "Return to Game" => gone(vec![Effect::Enter { window: 5, hide: true }]),
            "Return to App" => Does { back: true, ..gone(vec![]) },
            "Close Game" | "Friends" | "Sound Style" | "Power" => stays(vec![]),
            "Close App" => Does { also: vec![Effect::Close(vec![6])], ..shows("") },
            "My Games" => shows("games"),
            "My Apps" => shows("apps"),
            "My Pins" => shows("pins"),
            "Game Store" => steam("store"),
            "Switch Profile" => shows("people"),
            "Sign In" | "Create Profile" => shows("people"),
            "My Profile" if linked => steam("url/SteamIDPage/77"),
            "My Profile" => shows("accounts"),
            "Achievements" => shows("achievements"),
            "Active Downloads" => steam("open/downloads"),
            "Screenshots" => steam("open/screenshots"),
            "Redeem Code" => steam("open/activateproduct"),
            "Personalise" => shows("personalise"),
            "Profile" if s.signed_out => shows("people"),
            "Profile" => shows("profile"),
            "Sounds" => stays(vec![Effect::SaveSettings]),
            "Full Screen" => stays(vec![Effect::Fullscreen(!s.settings.fullscreen), Effect::SaveSettings]),
            // Those that are open are gone to, and the others started.
            "Paint" => gone(vec![Effect::Enter { window: 6, hide: false }]),
            "G002" if s.live.open.len() == 2 => gone(vec![Effect::Enter { window: 5, hide: true }]),
            g if g.starts_with('G') => gone(vec![Effect::Open { target: format!("steam://rungameid/{}", &g[3..]), args: String::new(), what: What::Game }]),
            other => panic!("nobody has said what {other} does"),
        }
    }

    #[test]
    fn every_button_of_every_section_does_what_it_says() {
        let mut pressed = std::collections::BTreeSet::new();
        for case in 0..32 {
            let [over, signed_out, linked, starting, app] = [1, 2, 4, 8, 16].map(|b| case & b != 0);
            let fresh = || {
                let mut s = busy(over, signed_out, linked);
                if app {
                    // No game is open, and the Guide may be over the app.
                    s.live.open.remove(0);
                    s.live.front = over.then_some(6);
                }
                if starting {
                    // What was started last was never recognised, so its launch screen is still there.
                    s.settings.launch_screen = true;
                    s.begin("Mystery", "mystery", false, 5.0);
                    s.take_effects();
                }
                s
            };
            for page in (0..PAGES).filter(|&p| p != MUSIC) {
                let labels_of = |s: &mut State| {
                    s.guide_page(page, 5.5);
                    labels(s)
                };
                for label in labels_of(&mut fresh()) {
                    let what = format!("{label} (over something: {over}, that is an app: {app}, signed out: {signed_out}, Steam: {linked}, starting: {starting})");
                    let mut s = fresh();
                    labels_of(&mut s);
                    s.take_effects();
                    let want = does(&label, &s);
                    select(&mut s, &label, 6.0);
                    let g = s.guide.as_ref();
                    assert_eq!(g.is_some_and(|g| g.closing.is_none()), want.stays, "{what}: whether the Guide stays");
                    let fx = s.take_effects();
                    assert_eq!(fx.contains(&Effect::ShowLauncher), want.front, "{what}: whether the dashboard comes to the front");
                    assert_eq!(on_top(&s), want.screen, "{what}");
                    for e in &want.also {
                        assert!(fx.contains(e), "{what}: {e:?} is not in {fx:?}");
                    }
                    assert!(!fx.iter().any(|e| matches!(e, Effect::Exit | Effect::Leave | Effect::Power(_) | Effect::End(_))), "{what}: {fx:?}");
                    // Once the Guide is gone, what was asked for is there to be used.
                    s.tick(7.0);
                    let fx = s.take_effects();
                    if want.stays {
                        assert!(s.guide.is_some(), "{what}");
                    } else {
                        assert!(fx.contains(&Effect::GuideGone { back_to_game: want.back }) && s.guide.is_none(), "{what}: {fx:?}");
                    }
                    if want.front {
                        assert!(s.live.starting.is_none(), "{what}: the launch screen is in the way");
                        let before = s.screens.len();
                        s.input(Action::Down, 7.1);
                        s.input(Action::Back, 7.2);
                        assert!(before == 0 || s.screens.len() < before || s.osk.is_none(), "{what}: B does nothing there");
                    }
                    pressed.insert(label);
                }
            }
        }
        // So that none is left out because its section did not show it.
        let all = [
            "Achievements", "Active Downloads", "All Settings", "Close App", "Close Game", "Create Profile", "Friends", "Full Screen", "G000", "G001", "G002", "G003", "Game Store", "Home", "My Apps",
            "My Games", "My Pins", "My Profile", "Paint", "Personalise", "Power", "Profile", "Redeem Code", "Return to App", "Return to Game", "Screenshots", "Sign In", "Sound Style", "Sounds", "Switch Profile",
        ];
        assert_eq!(pressed.iter().map(String::as_str).collect::<Vec<_>>(), all);
    }

    #[test]
    fn every_button_of_the_player_does_what_it_says() {
        use Control::*;
        let all = [(Previous, MediaKey::Previous), (Play, MediaKey::PlayPause), (Next, MediaKey::Next), (Quieter, MediaKey::VolumeDown), (Louder, MediaKey::VolumeUp), (Mute, MediaKey::Mute)];
        for over in [false, true] {
            for (c, key) in all {
                let mut s = open(over);
                s.guide_page(MUSIC, 6.0);
                s.guide_control(c);
                s.input(Action::Activate, 6.1);
                assert!(s.take_effects().contains(&Effect::Media(key)), "{c:?}");
                let g = s.guide.as_ref().unwrap();
                assert!(g.closing.is_none() && g.control == c, "it can be pressed again");
            }
            // Each can be got to with the controller alone.
            for (c, _) in all {
                let mut s = open(over);
                s.guide_page(MUSIC, 6.0);
                let way: &[Action] = match c {
                    Play => &[],
                    Previous => &[Action::Left],
                    Next => &[Action::Right],
                    Quieter => &[Action::Down],
                    Louder => &[Action::Down, Action::Right],
                    Mute => &[Action::Down, Action::Right, Action::Right],
                };
                way.iter().for_each(|&a| s.input(a, 6.1));
                assert_eq!(s.guide.as_ref().unwrap().control, c);
            }
        }
    }

    #[test]
    fn every_button_of_the_power_menu_does_what_it_says() {
        for over in [false, true] {
            for held in [false, true] {
                let menu = || {
                    let mut s = busy(over, false, true);
                    if held {
                        s.power_press(over, 6.0);
                    } else {
                        s.guide_page(PAGES - 1, 6.0);
                        select(&mut s, "Power", 6.0);
                    }
                    s.take_effects();
                    s
                };
                // What each does, and whether it asks first.
                let all = [
                    ("Exit Dashboard", Effect::Leave, false),
                    ("Turn Off Controller", Effect::PadOff, false),
                    ("Sleep", Effect::Power(Power::Sleep), false),
                    ("Restart", Effect::Power(Power::Restart), true),
                    ("Shut Down", Effect::Power(Power::ShutDown), true),
                    ("Sign Out", Effect::Power(Power::SignOut), true),
                    ("Turn Off Launcher", Effect::Exit, false),
                ];
                assert_eq!(labels(&menu()), all.each_ref().map(|a| a.0));
                for (label, effect, asks) in all {
                    let mut s = menu();
                    select(&mut s, label, 6.1);
                    let mut fx = s.take_effects();
                    if asks {
                        assert!(!fx.contains(&effect), "{label} asks first");
                        assert_eq!((s.guide_heading(), labels(&s)), (label, vec![label.to_string(), "Cancel".into()]));
                        select(&mut s, "Cancel", 6.2);
                        assert_eq!(s.guide_rows()[s.guide.as_ref().unwrap().row()].label, label, "back where it was");
                        select(&mut s, label, 6.3);
                        assert!(!s.take_effects().contains(&effect));
                        select(&mut s, label, 6.4);
                        fx = s.take_effects();
                    }
                    s.tick(9.0);
                    fx.extend(s.take_effects());
                    assert!(fx.contains(&effect), "{label}: {fx:?}");
                    let others = fx.iter().filter(|e| matches!(e, Effect::Leave | Effect::PadOff | Effect::Power(_) | Effect::Exit)).count();
                    assert_eq!(others, 1, "{label} does only that: {fx:?}");
                }
            }
        }
    }

    #[test]
    fn every_button_of_the_controller_works_in_every_section() {
        let state = |s: &State| s.guide.as_ref().filter(|g| g.closing.is_none()).map(|g| (g.page, g.row(), g.inner.is_some()));
        for over in [false, true] {
            for page in 0..PAGES {
                let at = |a| {
                    let mut s = busy(over, false, true);
                    s.guide_page(page, 6.0);
                    s.take_effects();
                    s.input(a, 6.1);
                    s
                };
                for (a, to) in [(Action::PrevTab, page.saturating_sub(1)), (Action::NextTab, (page + 1).min(PAGES - 1)), (Action::JumpBack, 0), (Action::JumpNext, PAGES - 1)] {
                    assert_eq!(state(&at(a)), Some((to, 0, false)), "{a:?} on page {page}");
                }
                if page != MUSIC {
                    assert_eq!(state(&at(Action::Down)), Some((page, 1, false)));
                    assert_eq!(state(&at(Action::Up)), Some((page, 0, false)));
                    assert_eq!(state(&at(Action::Left)), Some((page.saturating_sub(1), 0, false)));
                    assert_eq!(state(&at(Action::Right)), Some(((page + 1).min(PAGES - 1), 0, false)));
                }
                for a in [Action::Back, Action::Options] {
                    let mut s = at(a);
                    s.tick(7.0);
                    assert!(s.take_effects().contains(&Effect::GuideGone { back_to_game: over }), "{a:?} goes back to the game");
                }
                let s = at(Action::Details);
                assert_eq!((s.guide_heading(), labels(&s)), ("Sign Out", vec!["Yes".into(), "No".into()]));
                let mut s = at(Action::Search);
                assert!(state(&s).is_none() && s.take_effects().contains(&Effect::ShowLauncher), "Y goes home");
            }
        }
    }

    #[test]
    fn every_friend_can_be_talked_to() {
        for over in [false, true] {
            let mut s = busy(over, false, true);
            select(&mut s, "Friends", 6.0);
            let one = |i: usize| crate::friends::Friend { id: i.to_string(), name: format!("Friend {i}"), status: "Online", ..Default::default() };
            s.friends_reply(crate::friends::Reply::Online { friends: (0..3).map(one).collect(), total: 3 }, 6.1);
            assert_eq!(labels(&s), ["Friend 0", "Friend 1", "Friend 2"]);
            select(&mut s, "Friend 1", 6.2);
            assert!(s.take_effects().contains(&Effect::Open { target: "steam://friends/message/1".into(), args: String::new(), what: What::Link }));
            assert!(s.guide.as_ref().unwrap().closing.is_some());
            // Without an account there is a way to set it up, on the dashboard.
            let mut s = busy(over, false, false);
            select(&mut s, "Friends", 6.0);
            select(&mut s, "Set up friends", 6.1);
            assert!(s.take_effects().contains(&Effect::ShowLauncher) && on_top(&s) == "friends");
        }
    }

    #[test]
    fn a_game_that_asks_something_first_brings_the_dashboard() {
        let xbox = |s: &mut State| {
            let mut g = crate::state::tests::games(4);
            g.push(crate::library::Game { title: "Crackdown".into(), target: "xbox:4D5307DC".into(), last_played: 99, source: crate::library::Source::Xbox, place: Some("a.iso".into()), ..Default::default() });
            s.set_games(g);
        };
        let mut s = busy(true, false, true);
        xbox(&mut s);
        select(&mut s, "Crackdown", 6.0);
        assert!(s.take_effects().contains(&Effect::ShowLauncher), "there is no Xenia yet, which is asked about on the dashboard");
        s.xbox_event(crate::xbox::work::Event::Own(crate::emu::own::Event::Sought(None)), 6.01);
        assert!(s.question.is_some(), "also while the Guide is still closing");
        // Another one is open.
        let mut s = busy(true, false, true);
        xbox(&mut s);
        s.begin("Halo 3", "xbox:4D5307E6", false, 5.0);
        s.take_effects();
        s.xbox.running = Some(("xbox:4D5307E6".into(), "Halo 3".into()));
        select(&mut s, "Crackdown", 6.0);
        s.tick(7.0);
        assert!(s.question.is_some() && s.take_effects().contains(&Effect::ShowLauncher));
        assert!(s.live.starting.is_none(), "the launch screen of the other one is not over the question");
        // Nothing to ask: whatever is in front stays there until the game is.
        let mut s = busy(true, false, true);
        select(&mut s, "G003", 6.0);
        assert!(!s.take_effects().contains(&Effect::ShowLauncher));
        assert!(s.live.starting.is_some());
    }
}
