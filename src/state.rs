//! Everything the dashboard knows and how input changes it. No window, GPU or OS calls.
use crate::{
    anim::{Ease, Tween},
    audio::Sound,
    guide::{Guide, MediaKey},
    library::Game,
    osk::Osk,
    pad::{Battery, Pads},
    picker::{Ask, Picker},
};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::PathBuf};

pub const SLIDE: f64 = 0.420;
pub const TOAST: f64 = 2.8;
pub const FADE: f64 = 0.28;
pub const COVER_W: f64 = 188.0;
pub const COVER_GAP: f64 = 8.0;
pub const STRIP_X: f64 = 75.0;
pub const SEARCH_MAX: usize = 120;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Left,
    Right,
    Up,
    Down,
    Activate,
    Back,
    Search,
    PrevTab,
    NextTab,
    /// X
    Details,
    /// Start
    Options,
    /// Triggers
    JumpBack,
    JumpNext,
    /// Stick clicks, for the on-screen keyboard
    Caps,
    Symbols,
    /// Handled by the window code, which knows whether a game is in front.
    Guide,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TileAction {
    Open(String),
    RecentGame(usize),
    MyGames,
    Search,
    Fullscreen,
    Accent,
    Sounds,
    Rescan,
    Artwork,
    DataFolder,
    Minimise,
    About,
    Exit,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Tile {
    pub id: String,
    pub label: String,
    pub rect: [f64; 4],
    #[serde(default)]
    pub icon: Option<String>,
    /// Show the n-th most recently played game on this tile.
    #[serde(default)]
    pub game: Option<usize>,
    pub action: TileAction,
}

impl Tile {
    pub fn centre(&self) -> (f64, f64) {
        let [x, y, w, h] = self.rect;
        (x + w / 2.0, y + h / 2.0)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Tab {
    pub key: String,
    pub title: String,
    pub tiles: Vec<Tile>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Layout {
    pub tabs: Vec<Tab>,
}

impl Layout {
    pub fn parse(json: &str) -> Result<Self, String> {
        let l: Layout = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if l.tabs.is_empty() || l.tabs.iter().any(|t| t.tiles.is_empty()) {
            return Err("every tab needs at least one tile".into());
        }
        Ok(l)
    }
    pub fn built_in() -> Self {
        Self::parse(include_str!("../assets/layout.json")).expect("built-in layout is valid")
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub fullscreen: bool,
    pub sounds: bool,
    pub minimise_on_launch: bool,
    /// Look online for artwork that is not on this PC.
    pub download_artwork: bool,
    /// My Games shows the most recently played first instead of A to Z.
    pub recent_first: bool,
    /// The user's own key for steamgriddb.com. Empty until they add one.
    pub steamgriddb_key: String,
    pub accent: [u8; 3],
    pub gamertag: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self { fullscreen: true, sounds: true, minimise_on_launch: true, download_artwork: true, recent_first: false, steamgriddb_key: String::new(), accent: ACCENTS[0].1, gamertag: String::new() }
    }
}

pub const ACCENTS: [(&str, [u8; 3]); 6] = [
    ("Green", [2, 141, 2]),
    ("Blue", [0, 114, 198]),
    ("Purple", [104, 33, 122]),
    ("Red", [178, 29, 34]),
    ("Orange", [210, 95, 10]),
    ("Graphite", [70, 76, 80]),
];

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Play(Sound),
    Open { target: String, args: String, game: bool },
    SaveSettings,
    Fullscreen(bool),
    Rescan,
    GetArtwork,
    /// Ask SteamGridDB; the answers carry the same number.
    Grid(u64, Ask),
    /// Read a SteamGridDB key from the clipboard.
    PasteKey,
    DataFolder,
    /// The Guide opened: give it a window of its own if a game is in front.
    GuideShown { over_game: bool },
    GuideGone { back_to_game: bool },
    ShowLauncher,
    Media(MediaKey),
    Exit,
}

#[derive(Clone, Copy, Debug)]
pub struct Slide {
    pub from: usize,
    pub to: usize,
    pub start: f64,
}

/// When the next frame is needed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wake {
    Now,
    At(f64),
    Never,
}

pub struct State {
    pub layout: Layout,
    pub settings: Settings,
    pub games: Vec<Game>,
    /// Indices into `games`, most recently played first.
    pub recent: Vec<usize>,
    pub scanning: bool,
    pub tab: usize,
    pub focus: Vec<usize>,
    pub slide: Option<Slide>,
    queued: Option<isize>,
    /// Tile scales that are not at rest.
    scales: HashMap<(usize, usize), Tween>,
    pub games_open: bool,
    pub games_anim: Tween,
    pub sel: usize,
    pub scroll: Tween,
    pub cover_scales: HashMap<usize, Tween>,
    pub query: String,
    pub toast: Option<(String, f64)>,
    pub entrance: Tween,
    pub guide: Option<Guide>,
    pub osk: Option<Osk>,
    pub picker: Option<Picker>,
    pub(crate) last_ticket: u64,
    pub pads: Option<Pads>,
    /// The F3 frame rate display.
    pub meter: Option<String>,
    pub(crate) last_guide: f64,
    /// Shown in the Guide; kept up to date by the window code.
    pub clock: String,
    pub(crate) fx: Vec<Effect>,
}

impl State {
    pub fn new(layout: Layout, settings: Settings, now: f64) -> Self {
        let tab = layout.tabs.iter().position(|t| t.key == "home").unwrap_or(0);
        let focus = layout.tabs.iter().map(default_focus).collect();
        let mut s = Self {
            layout,
            settings,
            games: vec![],
            recent: vec![],
            scanning: true,
            tab,
            focus,
            slide: None,
            queued: None,
            scales: HashMap::new(),
            games_open: false,
            games_anim: Tween::fixed(0.0),
            sel: 0,
            scroll: Tween::fixed(0.0),
            cover_scales: HashMap::new(),
            query: String::new(),
            toast: None,
            entrance: Tween::new(0.0, 1.0, now, 0.470, Ease::CubicOut),
            guide: None,
            osk: None,
            picker: None,
            last_ticket: 0,
            pads: None,
            meter: None,
            last_guide: -1.0,
            clock: String::new(),
            fx: vec![],
        };
        s.play(Sound::Start);
        s.scale_to((tab, s.focus[tab]), 1.07, now);
        s
    }

    pub fn take_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.fx)
    }

    pub(crate) fn play(&mut self, s: Sound) {
        if self.settings.sounds {
            self.fx.push(Effect::Play(s));
        }
    }

    pub fn gamertag(&self) -> String {
        if self.settings.gamertag.is_empty() { crate::platform::user_name() } else { self.settings.gamertag.clone() }
    }

    pub fn say(&mut self, msg: impl Into<String>, now: f64) {
        self.toast = Some((msg.into(), now));
    }

    pub fn set_games(&mut self, mut games: Vec<Game>) {
        let keep = self.games.get(self.sel).map(|g| g.target.clone());
        crate::library::sort(&mut games);
        if self.settings.recent_first {
            games.sort_by_key(|g| std::cmp::Reverse(g.last_played));
        }
        self.recent = (0..games.len()).collect();
        self.recent.sort_by_key(|&i| std::cmp::Reverse(games[i].last_played));
        self.sel = keep.and_then(|k| games.iter().position(|g| g.target == k)).unwrap_or(0);
        self.games = games;
        self.scanning = false;
        self.cover_scales.clear();
        if self.games_open {
            // Still show which one is selected.
            self.cover_scales.insert(self.sel, Tween::fixed(1.07));
        }
        self.scroll = Tween::fixed(self.scroll_for(self.sel));
    }

    /// Artwork has arrived for a game.
    pub fn set_art(&mut self, target: &str, cover: Option<PathBuf>, wide: Option<PathBuf>) {
        for g in self.games.iter_mut().filter(|g| g.target == target) {
            g.cover = g.cover.take().or(cover.clone());
            g.wide = g.wide.take().or(wide.clone());
        }
    }

    pub fn set_pads(&mut self, pads: Pads, now: f64) {
        // Controllers that were there from the start need no announcement.
        if let Some(old) = self.pads.replace(pads) {
            for (i, (a, b)) in old.into_iter().zip(pads).enumerate() {
                match (a, b) {
                    (None, Some(_)) => self.say(format!("Controller {} connected", i + 1), now),
                    (Some(_), None) => self.say(format!("Controller {} disconnected", i + 1), now),
                    (Some(a), Some(b)) if a != b && matches!(b, Battery::Level(0 | 1)) => {
                        self.say(format!("Controller {} battery is low", i + 1), now)
                    }
                    _ => {}
                }
            }
        }
    }

    pub fn recent_game(&self, n: usize) -> Option<&Game> {
        self.recent.get(n).map(|&i| &self.games[i])
    }

    /// True while letters should go to the search box.
    pub fn typing(&self) -> bool {
        if self.picker.is_some() {
            return self.guide.is_none() && self.osk.is_some();
        }
        self.guide.is_none() && !self.games_open && self.focused_tile().action == TileAction::Search
    }

    pub fn focused_tile(&self) -> &Tile {
        &self.layout.tabs[self.tab].tiles[self.focus[self.tab]]
    }

    pub fn type_char(&mut self, c: char) {
        let q = self.text();
        if !c.is_control() && q.chars().count() < SEARCH_MAX {
            q.push(c);
        }
    }

    pub fn delete_char(&mut self) {
        self.text().pop();
    }

    /// The box that letters go to.
    fn text(&mut self) -> &mut String {
        match &mut self.picker {
            Some(p) => &mut p.query,
            None => &mut self.query,
        }
    }

    fn scale_to(&mut self, k: (usize, usize), to: f64, now: f64) {
        let (dur, ease) = if to > 1.0 { (0.160, Ease::CubicOut) } else { (0.120, Ease::SineOut) };
        let t = self.scales.get(&k).copied().unwrap_or(Tween::fixed(1.0)).retarget(to, now, dur, ease);
        self.scales.insert(k, t);
    }

    pub fn scale(&self, tab: usize, tile: usize, now: f64) -> f64 {
        self.scales.get(&(tab, tile)).map_or(1.0, |t| t.at(now))
    }

    pub fn set_focus(&mut self, tile: usize, now: f64) {
        let old = self.focus[self.tab];
        if old != tile {
            self.scale_to((self.tab, old), 1.0, now);
            self.scale_to((self.tab, tile), 1.07, now);
            self.focus[self.tab] = tile;
            self.play(Sound::Focus);
        }
    }

    pub fn go_tab(&mut self, to: usize, now: f64) {
        if to == self.tab || to >= self.layout.tabs.len() || self.slide.is_some() {
            return;
        }
        self.scale_to((self.tab, self.focus[self.tab]), 1.0, now);
        self.slide = Some(Slide { from: self.tab, to, start: now });
        self.tab = to;
        self.scale_to((to, self.focus[to]), 1.07, now);
        self.play(Sound::Tab);
    }

    fn step_tab(&mut self, d: isize, now: f64) {
        if let Some(to) = self.tab.checked_add_signed(d) {
            self.go_tab(to, now);
        }
    }

    pub fn scroll_max(&self) -> f64 {
        (self.games.len() as f64 * (COVER_W + COVER_GAP) - COVER_GAP - (1280.0 - 2.0 * STRIP_X)).max(0.0)
    }

    /// Keep the selected cover near the middle of the screen.
    fn scroll_for(&self, i: usize) -> f64 {
        let x = i as f64 * (COVER_W + COVER_GAP);
        (x - (1280.0 - 2.0 * STRIP_X - COVER_W) / 2.0).clamp(0.0, self.scroll_max())
    }

    pub fn select_game(&mut self, i: usize, scroll: bool, now: f64) {
        if i == self.sel || i >= self.games.len() {
            return;
        }
        for (k, to) in [(self.sel, 1.0), (i, 1.07)] {
            let from = self.cover_scales.get(&k).copied().unwrap_or(Tween::fixed(1.0));
            self.cover_scales.insert(k, from.retarget(to, now, 0.150, Ease::CubicOut));
        }
        self.sel = i;
        if scroll {
            self.scroll = self.scroll.retarget(self.scroll_for(i), now, 0.230, Ease::CubicOut);
        }
        self.play(Sound::Focus);
    }

    fn launch(&mut self, i: usize, now: f64) {
        let g = &self.games[i];
        self.fx.push(Effect::Open { target: g.target.clone(), args: g.args.clone(), game: true });
        let msg = format!("Starting {}", g.title);
        self.say(msg, now);
    }

    fn open_games(&mut self, now: f64) {
        self.games_open = true;
        self.games_anim = self.games_anim.retarget(1.0, now, 0.230, Ease::CubicOut);
        self.scroll = Tween::fixed(self.scroll_for(self.sel));
        self.cover_scales = HashMap::from([(self.sel, Tween::fixed(1.07))]);
    }

    pub(crate) fn leave_games(&mut self, now: f64) {
        if self.games_open {
            self.games_open = false;
            self.picker = None;
            self.games_anim = self.games_anim.retarget(0.0, now, 0.160, Ease::SineOut);
        }
    }

    /// The next or previous first letter, or fifteen games along when sorted by date.
    fn jump(&self, forward: bool) -> usize {
        let last = self.games.len().saturating_sub(1);
        if self.settings.recent_first {
            return if forward { (self.sel + 15).min(last) } else { self.sel.saturating_sub(15) };
        }
        let letter = |i: usize| self.games[i].title.chars().next().map(|c| if c.is_alphabetic() { c.to_lowercase().next() } else { None });
        let Some(here) = (self.sel < self.games.len()).then(|| letter(self.sel)) else { return 0 };
        if forward {
            return (self.sel..=last).find(|&i| letter(i) != here).unwrap_or(last);
        }
        // Back to the start of this letter, or of the one before if already there.
        let start = |i: usize| (0..=i).rev().take_while(|&j| letter(j) == letter(i)).last().unwrap_or(i);
        let s = start(self.sel);
        if s < self.sel || s == 0 { s } else { start(s - 1) }
    }

    fn on_games(&mut self, a: Action, now: f64) {
        let last = self.games.len().saturating_sub(1);
        match a {
            Action::Left => self.select_game(self.sel.saturating_sub(1), true, now),
            Action::Right => self.select_game((self.sel + 1).min(last), true, now),
            Action::JumpBack | Action::JumpNext => {
                let to = self.jump(a == Action::JumpNext);
                self.select_game(to, true, now);
            }
            Action::Details => {
                self.settings.recent_first = !self.settings.recent_first;
                // A copy, so that the selected game can still be found in the old order.
                self.set_games(self.games.clone());
                self.play(Sound::Tab);
                self.fx.push(Effect::SaveSettings);
            }
            Action::Search => self.open_picker(now),
            Action::PrevTab => self.select_game(self.sel.saturating_sub(5), true, now),
            Action::NextTab => self.select_game((self.sel + 5).min(last), true, now),
            Action::Activate if !self.games.is_empty() => {
                self.play(Sound::Select);
                self.launch(self.sel, now);
            }
            Action::Back => {
                self.play(Sound::Back);
                self.leave_games(now);
            }
            _ => {}
        }
    }

    pub fn input(&mut self, a: Action, now: f64) {
        self.tick(now);
        if self.guide.is_some() {
            return self.guide_input(a, now);
        }
        if self.osk.is_some() {
            return self.osk_input(a, now);
        }
        if self.picker.is_some() {
            return self.picker_input(a, now);
        }
        if self.games_open {
            return self.on_games(a, now);
        }
        if self.slide.is_some() {
            // One slot, newest press wins. Replayed when the slide ends.
            match a {
                Action::Left | Action::PrevTab => self.queued = Some(-1),
                Action::Right | Action::NextTab => self.queued = Some(1),
                _ => {}
            }
            return;
        }
        match a {
            Action::PrevTab => self.step_tab(-1, now),
            Action::NextTab => self.step_tab(1, now),
            Action::Left | Action::Right | Action::Up | Action::Down => {
                match neighbour(&self.layout.tabs[self.tab].tiles, self.focus[self.tab], a) {
                    Some(i) => self.set_focus(i, now),
                    None if a == Action::Left => self.step_tab(-1, now),
                    None if a == Action::Right => self.step_tab(1, now),
                    None => {}
                }
            }
            Action::Search => {
                if let Some(i) = self.layout.tabs.iter().position(|t| t.tiles.iter().any(|t| t.action == TileAction::Search)) {
                    self.go_tab(i, now);
                }
            }
            Action::Back => {
                if let Some(i) = self.layout.tabs.iter().position(|t| t.key == "home").filter(|&i| i != self.tab) {
                    self.go_tab(i, now);
                }
            }
            Action::Activate => self.activate(now),
            Action::Details => {
                self.play(Sound::Select);
                self.open_games(now);
            }
            Action::Options => {
                self.guide_press(false, now);
                self.guide_page(crate::guide::PAGES - 1, now);
            }
            Action::JumpBack => self.go_tab(0, now),
            Action::JumpNext => self.go_tab(self.layout.tabs.len() - 1, now),
            Action::Guide | Action::Caps | Action::Symbols => {}
        }
    }

    pub(crate) fn activate(&mut self, now: f64) {
        self.play(Sound::Select);
        self.run(self.focused_tile().action.clone(), now);
    }

    pub(crate) fn run(&mut self, action: TileAction, now: f64) {
        match action {
            TileAction::Open(target) => self.fx.push(Effect::Open { target, args: String::new(), game: false }),
            TileAction::MyGames => self.open_games(now),
            TileAction::RecentGame(n) => match self.recent.get(n) {
                Some(&i) => self.launch(i, now),
                None => self.say(if self.scanning { "Still looking for games" } else { "No game here yet" }, now),
            },
            TileAction::Search => {
                let q = self.query.trim();
                if q.is_empty() {
                    self.say("Type something to search for", now);
                } else {
                    let target = format!("https://www.bing.com/search?q={}", encode(q));
                    self.fx.push(Effect::Open { target, args: String::new(), game: false });
                    self.query.clear();
                }
            }
            TileAction::Fullscreen => {
                self.settings.fullscreen = !self.settings.fullscreen;
                self.fx.push(Effect::Fullscreen(self.settings.fullscreen));
                self.fx.push(Effect::SaveSettings);
            }
            TileAction::Accent => {
                let i = ACCENTS.iter().position(|a| a.1 == self.settings.accent).map_or(0, |i| (i + 1) % ACCENTS.len());
                self.settings.accent = ACCENTS[i].1;
                self.say(format!("Tile colour: {}", ACCENTS[i].0), now);
                self.fx.push(Effect::SaveSettings);
            }
            TileAction::Sounds => {
                self.settings.sounds = !self.settings.sounds;
                self.say(if self.settings.sounds { "Sounds on" } else { "Sounds off" }, now);
                self.fx.push(Effect::SaveSettings);
            }
            TileAction::Minimise => {
                self.settings.minimise_on_launch = !self.settings.minimise_on_launch;
                let on = self.settings.minimise_on_launch;
                self.say(if on { "Hides when a game starts" } else { "Stays open when a game starts" }, now);
                self.fx.push(Effect::SaveSettings);
            }
            TileAction::Rescan => {
                self.scanning = true;
                self.say("Looking for games", now);
                self.fx.push(Effect::Rescan);
            }
            TileAction::Artwork => {
                self.settings.download_artwork = !self.settings.download_artwork;
                let on = self.settings.download_artwork;
                self.say(if on { "Looking for artwork" } else { "Artwork downloads off" }, now);
                self.fx.push(Effect::SaveSettings);
                if on {
                    self.fx.push(Effect::GetArtwork);
                }
            }
            TileAction::DataFolder => self.fx.push(Effect::DataFolder),
            TileAction::About => self.say(concat!("Metro360 ", env!("CARGO_PKG_VERSION"), ", after DashX360 by zivvoz"), now),
            TileAction::Exit => self.fx.push(Effect::Exit),
        }
    }

    /// Finish anything whose time is up.
    pub fn tick(&mut self, now: f64) {
        self.guide_tick(now);
        if self.slide.is_some_and(|s| now >= s.start + SLIDE) {
            self.slide = None;
            if let Some(d) = self.queued.take() {
                self.step_tab(d, now);
            }
        }
        self.scales.retain(|_, t| !(t.done(now) && t.to == 1.0));
        self.cover_scales.retain(|_, t| !(t.done(now) && t.to == 1.0));
        if self.toast.as_ref().is_some_and(|t| now >= t.1 + TOAST) {
            self.toast = None;
        }
    }

    pub fn wake(&self, now: f64) -> Wake {
        let moving = self.slide.is_some()
            || self.meter.is_some()
            || self.guide_moving(now)
            || !self.entrance.done(now)
            || !self.games_anim.done(now)
            || !self.scroll.done(now)
            || self.picker.as_ref().is_some_and(|p| !p.scroll.done(now) || now < p.opened + 0.2)
            || self.scales.values().chain(self.cover_scales.values()).any(|t| !t.done(now));
        if moving {
            return Wake::Now;
        }
        match &self.toast {
            Some((_, t)) if now >= t + FADE && now < t + TOAST - FADE => Wake::At(t + TOAST - FADE),
            Some(_) => Wake::Now,
            None => Wake::Never,
        }
    }
}

/// DashX360's rule: ahead of the current tile, lowest `2.4 * cross + main` distance.
pub fn neighbour(tiles: &[Tile], cur: usize, a: Action) -> Option<usize> {
    let (dx, dy) = match a {
        Action::Left => (-1.0, 0.0),
        Action::Right => (1.0, 0.0),
        Action::Up => (0.0, -1.0),
        Action::Down => (0.0, 1.0),
        _ => return None,
    };
    let (cx, cy) = tiles[cur].centre();
    let score = |t: &Tile| {
        let (x, y) = t.centre();
        let (ox, oy) = (x - cx, y - cy);
        let main = ox * dx + oy * dy;
        let cross = (ox * dy + oy * dx).abs();
        (main > 1.0).then_some((cross * 2.4 + main, main))
    };
    tiles
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != cur)
        .filter_map(|(i, t)| Some((score(t)?, i)))
        .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap())
        .map(|(_, i)| i)
}

fn default_focus(tab: &Tab) -> usize {
    // The video tab starts on its left column, the rest near the middle.
    let (left_first, x) = if tab.key == "media" { (true, 120.0) } else { (false, 560.0) };
    let left = tab.tiles.iter().map(|t| t.rect[0]).fold(f64::MAX, f64::min);
    let key = |t: &Tile| {
        let (cx, cy) = t.centre();
        ((left_first && t.rect[0] > left + 1.0) as u8 as f64, (cy - 210.0).abs(), (cx - x).abs())
    };
    (0..tab.tiles.len()).min_by(|&a, &b| key(&tab.tiles[a]).partial_cmp(&key(&tab.tiles[b])).unwrap()).unwrap_or(0)
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            b' ' => "+".into(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> State {
        let mut s = State::new(Layout::built_in(), Settings::default(), 0.0);
        s.take_effects();
        s
    }
    fn games(n: usize) -> Vec<Game> {
        (0..n)
            .map(|i| Game { title: format!("G{i:03}"), target: format!("steam://rungameid/{i}"), args: String::new(), cover: None, wide: None, last_played: i as u64 })
            .collect()
    }
    fn id(s: &State) -> &str {
        &s.focused_tile().id
    }

    #[test]
    fn home_navigation_follows_the_grid() {
        let mut s = state();
        assert_eq!(s.layout.tabs[s.tab].key, "home");
        assert_eq!(id(&s), "home.recent");
        s.input(Action::Up, 1.0);
        assert_eq!(id(&s), "home.games");
        s.input(Action::Right, 2.0);
        assert_eq!(id(&s), "home.feature");
        s.input(Action::Down, 3.0);
        assert_eq!(id(&s), "home.c", "centre is 116.5 away, against 117.5 for home.b");
    }

    #[test]
    fn every_tile_can_be_reached() {
        for tab in Layout::built_in().tabs {
            let mut seen = vec![default_focus(&tab)];
            let mut i = 0;
            while i < seen.len() {
                for a in [Action::Left, Action::Right, Action::Up, Action::Down] {
                    if let Some(n) = neighbour(&tab.tiles, seen[i], a).filter(|n| !seen.contains(n)) {
                        seen.push(n);
                    }
                }
                i += 1;
            }
            assert_eq!(seen.len(), tab.tiles.len(), "unreachable tile on {}", tab.key);
        }
    }

    #[test]
    fn edge_press_changes_tab_and_queue_keeps_the_newest() {
        let mut s = state();
        s.input(Action::Left, 1.0);
        assert_eq!(s.tab, 0, "left of the left column goes to bing");
        s.input(Action::NextTab, 1.1);
        s.input(Action::PrevTab, 1.2);
        s.input(Action::NextTab, 1.3);
        assert_eq!(s.tab, 0, "nothing moves until the slide ends");
        s.tick(1.0 + SLIDE);
        assert_eq!(s.tab, 1);
        s.tick(9.0);
        assert_eq!((s.tab, s.slide.is_none()), (1, true), "only one press was queued");
    }

    #[test]
    fn stops_at_the_last_tab() {
        let mut s = state();
        for i in 0..20 {
            s.input(Action::NextTab, 1.0 + i as f64);
        }
        assert_eq!(s.tab, s.layout.tabs.len() - 1);
        s.tick(99.0);
        assert_eq!(s.wake(99.0), Wake::Never);
    }

    #[test]
    fn goes_idle_when_nothing_moves() {
        let mut s = state();
        assert_eq!(s.wake(0.1), Wake::Now);
        s.tick(1.0);
        assert_eq!(s.wake(1.0), Wake::Never);
        s.say("hi", 1.0);
        assert_eq!(s.wake(2.0), Wake::At(1.0 + TOAST - FADE));
        s.tick(1.0 + TOAST);
        assert_eq!(s.wake(1.0 + TOAST), Wake::Never);
    }

    #[test]
    fn launches_the_right_game() {
        let mut s = state();
        s.set_games(games(30));
        s.input(Action::Activate, 1.0); // "Play Last Game"
        assert!(s.take_effects().contains(&Effect::Open { target: "steam://rungameid/29".into(), args: String::new(), game: true }));
        s.input(Action::Up, 2.0);
        s.input(Action::Activate, 3.0);
        assert!(s.games_open);
        s.input(Action::NextTab, 4.0);
        s.input(Action::Right, 5.0);
        s.take_effects();
        s.input(Action::Activate, 6.0);
        assert!(s.take_effects().contains(&Effect::Open { target: "steam://rungameid/6".into(), args: String::new(), game: true }));
        s.input(Action::Back, 7.0);
        assert!(!s.games_open);
    }

    #[test]
    fn my_games_sorts_and_jumps_by_letter() {
        let mut s = state();
        let mut g = games(7);
        for (g, t) in g.iter_mut().zip(["Alpha", "Ant", "Bee", "2048", "Cat", "7 Days", "Cow"]) {
            g.title = t.into();
        }
        s.set_games(g);
        s.input(Action::Details, 1.0);
        assert!(s.games_open);
        let title = |s: &State| s.games[s.sel].title.clone();
        let mut seen = vec![];
        for i in 0..4 {
            s.input(Action::JumpNext, 2.0 + i as f64);
            seen.push(title(&s));
        }
        assert_eq!(seen, ["Alpha", "Bee", "Cat", "Cow"]);
        for i in 0..4 {
            s.input(Action::JumpBack, 8.0 + i as f64);
            seen.push(title(&s));
        }
        assert_eq!(seen[4..], ["Cat", "Bee", "Alpha", "2048"]);
        s.input(Action::Details, 20.0);
        assert_eq!((s.games[0].title.as_str(), title(&s).as_str()), ("Cow", "2048"), "newest first, same game still selected");
    }

    #[test]
    fn announces_controllers_that_come_and_go() {
        let mut s = state();
        s.set_pads([Some(Battery::Wired), None, None, None], 1.0);
        assert!(s.toast.is_none(), "it was there from the start");
        s.set_pads([Some(Battery::Wired), Some(Battery::Level(3)), None, None], 2.0);
        assert_eq!(s.toast.as_ref().unwrap().0, "Controller 2 connected");
        s.set_pads([None, Some(Battery::Level(3)), None, None], 3.0);
        assert_eq!(s.toast.as_ref().unwrap().0, "Controller 1 disconnected");
        s.set_pads([None, Some(Battery::Level(1)), None, None], 4.0);
        assert_eq!(s.toast.as_ref().unwrap().0, "Controller 2 battery is low");
    }

    #[test]
    fn empty_library_is_safe() {
        let mut s = state();
        s.set_games(vec![]);
        s.input(Action::Up, 1.0);
        s.input(Action::Activate, 2.0);
        for a in [Action::Left, Action::Right, Action::NextTab, Action::Activate, Action::Back] {
            s.input(a, 3.0);
        }
        assert!(!s.games_open);
        s.take_effects();
    }

    #[test]
    fn rescan_keeps_the_selected_game() {
        let mut s = state();
        s.set_games(games(10));
        s.sel = 7;
        s.games_open = true;
        s.set_games(games(10).split_off(3));
        assert_eq!(s.games[s.sel].title, "G007");
        assert_eq!(s.cover_scales.get(&s.sel).map(|t| t.to), Some(1.07), "and shows it");
    }

    #[test]
    fn search_encodes_the_query() {
        let mut s = state();
        s.input(Action::Search, 1.0);
        s.tick(2.0);
        assert!(s.typing());
        "halo & co é".chars().for_each(|c| s.type_char(c));
        s.take_effects();
        s.input(Action::Activate, 3.0);
        assert!(s.take_effects().iter().any(|e| matches!(e, Effect::Open { target, .. } if target.ends_with("?q=halo+%26+co+%C3%A9"))));
    }
}
