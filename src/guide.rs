//! The Guide: five pages of shortcuts over the dashboard or over a running game.
use crate::{
    anim::{Ease, Tween},
    audio::Sound,
    state::{ACCENTS, Action, Effect, State, TileAction},
};

pub const PAGES: usize = 5;
pub const HOME: usize = 2;
/// Until the side pages have faded in.
pub const OPENING: f64 = 0.575;
const CLOSING: f64 = 0.190;
/// One press can arrive twice, from the controller and from the system. Count it once.
const DEBOUNCE: f64 = 0.350;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MediaKey {
    PlayPause,
    Next,
    Previous,
    VolumeUp,
    VolumeDown,
    Mute,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    Home,
    Close,
    Media(MediaKey),
    /// Something the dashboard's tiles can do too.
    Tile(TileAction),
}

pub struct Row {
    pub label: String,
    pub value: String,
    pub icon: &'static str,
    pub cmd: Cmd,
}

pub struct Guide {
    /// Shown in its own window because something else is in front of the launcher.
    pub over_game: bool,
    pub page: usize,
    pub sel: [usize; PAGES],
    pub opened: f64,
    pub closing: Option<f64>,
    /// Hand the screen back to whatever was in front before.
    back_to_game: bool,
    pub shift: Tween,
    pub nudge: Tween,
}

fn on_off(b: bool) -> String {
    if b { "On" } else { "Off" }.into()
}

impl State {
    pub fn guide_title(&self, page: usize) -> String {
        match page {
            0 => "Games & Apps".into(),
            1 => self.gamertag(),
            2 => "Home".into(),
            3 => "Media".into(),
            _ => "Settings".into(),
        }
    }

    pub fn guide_rows(&self) -> Vec<Row> {
        self.guide.as_ref().map_or(vec![], |g| self.rows_of(g.page, g.over_game))
    }

    /// Every row of every page, for preparing the letters.
    pub fn rows_everywhere(&self) -> Vec<Row> {
        (0..PAGES).flat_map(|p| self.rows_of(p, true)).collect()
    }

    fn rows_of(&self, page: usize, over_game: bool) -> Vec<Row> {
        let row = |label: &str, value: String, icon, cmd| Row { label: label.into(), value, icon, cmd };
        let tile = |label: &str, icon, a| row(label, String::new(), icon, Cmd::Tile(a));
        let open = |label: &str, icon, uri: &str| row(label, String::new(), icon, Cmd::Tile(TileAction::Open(uri.into())));
        let games = || row("My Games", self.games.len().to_string(), "pad", Cmd::Tile(TileAction::MyGames));
        let recent = |n: usize| self.recent_game(n).map(|g| row(&g.title, String::new(), "disc", Cmd::Tile(TileAction::RecentGame(n))));
        let media = |label: &str, icon, k| row(label, String::new(), icon, Cmd::Media(k));
        match page {
            0 => [games()].into_iter().chain((0..4).filter_map(recent)).chain([open("Game Store", "bag", "steam://store")]).collect(),
            1 => vec![
                open("My Profile", "person", "steam://url/SteamIDMyProfile"),
                games(),
                open("Active Downloads", "down", "steam://open/downloads"),
                open("Screenshots", "film", "steam://open/screenshots"),
                open("Redeem Code", "bag", "steam://open/activateproduct"),
            ],
            2 => {
                let mut v = vec![row("Home", String::new(), "screen", Cmd::Home)];
                if over_game {
                    v.push(row("Return to Game", String::new(), "play", Cmd::Close));
                }
                v.push(open("Friends", "people", "steam://open/friends"));
                v.push(open("Community", "globe", "steam://url/CommunityHome/"));
                v.extend(recent(0));
                v
            }
            3 => vec![
                media("Play / Pause", "play", MediaKey::PlayPause),
                media("Next Track", "note", MediaKey::Next),
                media("Previous Track", "note", MediaKey::Previous),
                media("Volume Up", "sound", MediaKey::VolumeUp),
                media("Volume Down", "sound", MediaKey::VolumeDown),
                media("Mute", "sound", MediaKey::Mute),
            ],
            _ => {
                let s = &self.settings;
                let accent = ACCENTS.iter().find(|a| a.1 == s.accent).map_or("Custom", |a| a.0);
                let mut v = vec![];
                // Changing this would pull the launcher in front of the game.
                if !over_game {
                    v.push(row("Full Screen", on_off(s.fullscreen), "screen", Cmd::Tile(TileAction::Fullscreen)));
                }
                v.extend([
                    row("Tile Colour", accent.into(), "brush", Cmd::Tile(TileAction::Accent)),
                    row("Sounds", on_off(s.sounds), "note", Cmd::Tile(TileAction::Sounds)),
                    row("Hide On Launch", on_off(s.minimise_on_launch), "down", Cmd::Tile(TileAction::Minimise)),
                    row("Download Artwork", on_off(s.download_artwork), "globe", Cmd::Tile(TileAction::Artwork)),
                    tile("Data Folder", "folder", TileAction::DataFolder),
                    tile("Turn Off Launcher", "power", TileAction::Exit),
                ]);
                v
            }
        }
    }

    /// Open the Guide, or close it if it is open.
    pub fn guide_press(&mut self, over_game: bool, now: f64) {
        if now - self.last_guide < DEBOUNCE {
            return;
        }
        self.last_guide = now;
        self.osk = None;
        match &self.guide {
            Some(g) if g.closing.is_some() => {}
            Some(_) => self.close_guide(true, now),
            None => {
                self.guide = Some(Guide {
                    over_game,
                    page: HOME,
                    sel: [0; PAGES],
                    opened: now,
                    closing: None,
                    back_to_game: false,
                    shift: Tween::fixed(0.0),
                    nudge: Tween::fixed(0.0),
                });
                self.play(Sound::GuideOpen);
                self.fx.push(Effect::GuideShown { over_game });
            }
        }
    }

    pub fn close_guide(&mut self, back_to_game: bool, now: f64) {
        let Some(g) = self.guide.as_mut().filter(|g| g.closing.is_none()) else { return };
        g.closing = Some(now);
        g.back_to_game = back_to_game && g.over_game;
        self.play(Sound::GuideClose);
    }

    pub(crate) fn guide_tick(&mut self, now: f64) {
        if let Some(g) = &self.guide
            && g.closing.is_some_and(|c| now >= c + CLOSING)
        {
            self.fx.push(Effect::GuideGone { back_to_game: g.back_to_game });
            self.guide = None;
        }
    }

    pub(crate) fn guide_moving(&self, now: f64) -> bool {
        self.guide.as_ref().is_some_and(|g| g.closing.is_some() || now < g.opened + OPENING || !g.shift.done(now) || !g.nudge.done(now))
    }

    pub fn guide_page(&mut self, to: usize, now: f64) {
        let Some(g) = self.guide.as_mut().filter(|g| to < PAGES && to != g.page) else { return };
        g.shift = Tween::new(if to > g.page { 26.0 } else { -26.0 }, 0.0, now, 0.155, Ease::CubicOut);
        g.page = to;
        self.play(Sound::Tab);
    }

    pub fn guide_row(&mut self, to: usize, now: f64) {
        let rows = self.guide_rows().len();
        let Some(g) = self.guide.as_mut().filter(|g| to < rows && to != g.sel[g.page]) else { return };
        g.sel[g.page] = to;
        g.nudge = Tween::new(5.0, 0.0, now, 0.105, Ease::CubicOut);
        self.play(Sound::Focus);
    }

    pub(crate) fn guide_input(&mut self, a: Action, now: f64) {
        let Some(g) = self.guide.as_ref().filter(|g| g.closing.is_none()) else { return };
        // A rescan can shorten a page while it is open.
        let (page, sel) = (g.page, g.sel[g.page].min(self.guide_rows().len().saturating_sub(1)));
        match a {
            Action::Up => self.guide_row(sel.saturating_sub(1), now),
            Action::Down => self.guide_row(sel + 1, now),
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
            Action::Search | Action::Details | Action::Guide | Action::Caps | Action::Symbols => {}
        }
    }

    fn guide_run(&mut self, cmd: Cmd, now: f64) {
        self.play(Sound::Select);
        match cmd {
            Cmd::Close => self.close_guide(true, now),
            Cmd::Media(k) => self.fx.push(Effect::Media(k)),
            Cmd::Home => {
                self.close_guide(false, now);
                self.fx.push(Effect::ShowLauncher);
                self.leave_games(now);
                if let Some(i) = self.layout.tabs.iter().position(|t| t.key == "home") {
                    self.go_tab(i, now);
                }
            }
            Cmd::Tile(a) => {
                use TileAction as T;
                if a == T::MyGames {
                    self.fx.push(Effect::ShowLauncher);
                }
                // Settings are worth changing several at a time; everything else leaves the Guide.
                if !matches!(a, T::Fullscreen | T::Accent | T::Sounds | T::Minimise | T::Artwork) {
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
    use crate::state::{Layout, Settings, Wake};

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

    #[test]
    fn one_press_seen_twice_counts_once() {
        let mut s = open(false);
        s.guide_press(false, 5.02);
        assert!(s.guide.as_ref().unwrap().closing.is_none());
        s.guide_press(false, 6.0);
        assert!(s.guide.as_ref().unwrap().closing.is_some());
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
        s.input(Action::Up, 9.0);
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
        assert!(s.games_open);
        assert!(s.take_effects().contains(&Effect::ShowLauncher));
    }

    #[test]
    fn settings_stay_open_and_media_keys_repeat() {
        let mut s = open(false);
        s.guide_page(4, 6.0);
        select(&mut s, "Sounds", 6.1);
        assert!(!s.settings.sounds && s.guide.as_ref().unwrap().closing.is_none());
        s.guide_page(3, 6.2);
        select(&mut s, "Volume Up", 6.3);
        s.input(Action::Activate, 6.4);
        assert_eq!(s.take_effects().iter().filter(|e| **e == Effect::Media(MediaKey::VolumeUp)).count(), 2);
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
        for over in [false, true] {
            let mut s = open(over);
            s.set_games(
                (0..9)
                    .map(|i| crate::library::Game { title: format!("G{i}"), target: "x".into(), args: String::new(), cover: None, wide: None, last_played: i })
                    .collect(),
            );
            for p in 0..PAGES {
                s.guide_page(p, 6.0);
                let rows = s.guide_rows();
                assert!((1..=7).contains(&rows.len()), "page {p} has {} rows", rows.len());
                for r in rows {
                    assert!(crate::images::has_icon(r.icon), "{} has no icon {}", r.label, r.icon);
                }
            }
        }
    }
}
