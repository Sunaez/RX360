//! A game's achievements in the style of the Xbox 360. What is unlocked comes from Steam, with the user's
//! own key, and so do the names, descriptions and pictures.
use crate::{
    anim::Tween,
    audio::Sound,
    friends::KEY_PAGE,
    library::Game,
    lists::{Keys, List},
    shelf::{Screen, keep_in_view},
    state::{Action, Effect, State, What},
};
use std::{collections::HashMap, path::PathBuf};

/// Rows on screen, in a list.
pub const ROWS: usize = 6;
/// Side by side, and rows of them on screen, as pictures.
pub const GRID: (usize, usize) = (10, 4);
/// How long the progress in all games is good for.
const AGAIN: f64 = 60.0;

/// How many are unlocked, and of how many. Nothing for a game that has no achievements.
pub type Progress = Option<(u32, u32)>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Achievement {
    /// Steam's own short name for it.
    pub id: String,
    pub name: String,
    pub about: String,
    /// Not to be told before it is unlocked.
    pub secret: bool,
    /// When it was unlocked, in seconds since 1970.
    pub unlocked: Option<u64>,
    /// What Steam calls its picture: the colour one if unlocked, else the grey one if there is one.
    pub picture: String,
    pub icon: Option<PathBuf>,
    /// How many of all who play the game have it, in tenths of a percent.
    pub players: Option<u16>,
}

impl Achievement {
    /// Fewer than one player in ten has it.
    pub fn rare(&self) -> bool {
        self.players.is_some_and(|p| p < 100)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    NoKey,
    Busy,
    Ready,
    Failed(&'static str),
}

#[derive(Default)]
pub struct Achievements {
    pub app: u32,
    pub title: String,
    pub list: Vec<Achievement>,
    pub stage: Stage,
    /// What is known of each Steam game, by its number.
    pub games: HashMap<u32, Progress>,
    pub games_stage: Stage,
    asked: Option<f64>,
}

#[derive(Debug)]
pub enum Reply {
    List { app: u32, list: Vec<Achievement> },
    /// The picture with this name is here. Several achievements can have the same.
    Icon(u32, String, PathBuf),
    Failed(u32, &'static str),
    Progress(u32, Progress),
    /// Every game has been asked about, and what went wrong if none could be.
    AllGames(Option<&'static str>),
}

/// The newest unlocked first, then the locked ones from what most players have to what fewest have.
pub fn order(v: &mut [Achievement]) {
    v.sort_by_key(|a| std::cmp::Reverse((a.unlocked, a.players)));
}

impl State {
    pub(crate) fn open_achievements(&mut self, app: u32, title: String, now: f64) {
        let a = &mut self.achievements;
        (a.app, a.title, a.stage) = (app, title, Stage::Busy);
        a.list.clear();
        self.push_screen(Screen::Achievements(List { sel: 0, scroll: Tween::fixed(0.0), opened: now }), now);
        self.look_for_achievements();
    }

    pub(crate) fn look_for_achievements(&mut self) {
        if self.settings.steam_key.is_empty() {
            self.achievements.stage = Stage::NoKey;
            return;
        }
        self.achievements.stage = Stage::Busy;
        self.fx.push(Effect::Achievements(self.achievements.app));
    }

    /// All Steam games, with how far along each is.
    pub(crate) fn open_all_achievements(&mut self, now: f64) {
        self.push_screen(Screen::AllAchievements(List { sel: 0, scroll: Tween::fixed(0.0), opened: now }), now);
        self.look_for_all_achievements(now);
    }

    pub(crate) fn look_for_all_achievements(&mut self, now: f64) {
        // Also those without any the last time, as a game can get achievements later.
        let apps: Vec<u32> = self.steam_games().into_iter().map(|g| g.0).collect();
        let a = &mut self.achievements;
        if self.settings.steam_key.is_empty() {
            a.games_stage = Stage::NoKey;
        } else if apps.is_empty() {
            a.games_stage = Stage::Failed("No Steam games found on this PC.");
        } else if a.games_stage != Stage::Ready || a.asked.is_none_or(|t| now >= t + AGAIN) {
            (a.games_stage, a.asked) = (Stage::Busy, Some(now));
            self.fx.push(Effect::AllAchievements(apps));
        }
    }

    /// The Steam games that have achievements, or may have, by when they were played.
    pub fn achievement_games(&self) -> Vec<(u32, &Game)> {
        let mut v = self.steam_games();
        v.retain(|(app, _)| self.achievements.games.get(app) != Some(&None));
        v
    }

    fn steam_games(&self) -> Vec<(u32, &Game)> {
        let app = |g: &Game| g.target.strip_prefix("steam://rungameid/")?.parse().ok();
        let mut v: Vec<(u32, &Game)> = self.games.iter().filter(|g| !self.is_hidden(g)).filter_map(|g| Some((app(g)?, g))).collect();
        v.sort_by_key(|(_, g)| std::cmp::Reverse(g.last_played));
        v
    }

    fn know_progress(&mut self, app: u32, p: Progress) {
        let on = |s: &Self| match s.screens.iter().find_map(|x| if let Screen::AllAchievements(l) = x { Some(l.sel) } else { None }) {
            Some(i) => s.achievement_games().get(i).map(|g| g.0),
            None => None,
        };
        let before = on(self);
        self.achievements.games.insert(app, p);
        // A game without achievements leaves the list. Stay on the same one, or near it.
        let list: Vec<u32> = self.achievement_games().into_iter().map(|g| g.0).collect();
        if let Some(l) = self.screens.iter_mut().find_map(|x| if let Screen::AllAchievements(l) = x { Some(l) } else { None }) {
            l.sel = list.iter().position(|a| Some(*a) == before).unwrap_or(l.sel).min(list.len().saturating_sub(1));
            let top = keep_in_view(l.scroll.to as usize, l.sel, ROWS).min(list.len().saturating_sub(ROWS));
            if top as f64 != l.scroll.to {
                l.scroll = Tween::fixed(top as f64);
            }
        }
    }

    pub fn achievements_reply(&mut self, r: Reply, now: f64) {
        let r = match r {
            Reply::Progress(app, p) => return self.know_progress(app, p),
            Reply::AllGames(why) => {
                let known = !self.achievements.games.is_empty();
                self.achievements.games_stage = match why {
                    Some(why) if !known => Stage::Failed(why),
                    _ => Stage::Ready,
                };
                // What was found another day is better than nothing, but say that it is old.
                if let Some(why) = why.filter(|_| known) {
                    self.achievements.asked = None;
                    self.say(why, now);
                }
                return;
            }
            r => r,
        };
        if let Reply::List { app, list } = &r {
            self.know_progress(*app, Some((list.iter().filter(|a| a.unlocked.is_some()).count() as u32, list.len() as u32)));
        }
        let a = &mut self.achievements;
        match r {
            Reply::List { app, mut list } if app == a.app => {
                order(&mut list);
                (a.list, a.stage) = (list, Stage::Ready);
            }
            Reply::Icon(app, picture, path) if app == a.app => {
                a.list.iter_mut().filter(|one| one.picture == picture).for_each(|one| one.icon = Some(path.clone()));
            }
            Reply::Failed(app, why) if app == a.app => a.stage = Stage::Failed(why),
            // For a game that is no longer being looked at.
            _ => {}
        }
    }

    pub(crate) fn achievements_input(&mut self, a: Action, sel: usize, now: f64) {
        let all = matches!(self.screens.last(), Some(Screen::AllAchievements(_)));
        let stage = if all { self.achievements.games_stage } else { self.achievements.stage };
        let url = match a {
            Action::Activate if stage == Stage::NoKey => KEY_PAGE.into(),
            Action::Details if stage == Stage::NoKey => {
                self.fx.push(Effect::PasteKey(Keys::Steam));
                return self.play(Sound::Select);
            }
            Action::Details if matches!(stage, Stage::Failed(_)) => {
                if all { self.look_for_all_achievements(now) } else { self.look_for_achievements() }
                return self.play(Sound::Select);
            }
            Action::Activate if all => {
                let Some((app, title)) = self.achievement_games().get(sel).map(|(app, g)| (*app, g.title.clone())) else { return };
                self.open_achievements(app, title, now);
                return self.play(Sound::Select);
            }
            _ if all => return,
            Action::Details if stage == Stage::Ready => {
                self.settings.achievements_grid = !self.settings.achievements_grid;
                self.fx.push(Effect::SaveSettings);
                let (cols, rows) = if self.settings.achievements_grid { GRID } else { (1, ROWS) };
                if let Some(Screen::Achievements(l)) = self.screens.last_mut() {
                    l.scroll = Tween::fixed(keep_in_view(0, l.sel / cols, rows) as f64);
                }
                return self.play(Sound::Select);
            }
            Action::Search => format!("steam://url/SteamIDAchievementsPage/{}", self.achievements.app),
            _ => return,
        };
        self.fx.push(Effect::Open { target: url, args: String::new(), what: What::Link });
        self.play(Sound::Select);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Layout, Settings};

    fn one(name: &str, unlocked: Option<u64>) -> Achievement {
        Achievement { id: name.into(), name: name.into(), unlocked, ..Default::default() }
    }

    #[test]
    fn locked_ones_go_from_common_to_rare() {
        let has = |name: &str, unlocked, players| Achievement { players, ..one(name, unlocked) };
        let mut v = [has("unknown", None, None), has("rare", None, Some(13)), has("had", Some(5), Some(1)), has("common", None, Some(739)), has("no date", Some(0), Some(900)), has("some", None, Some(100))];
        order(&mut v);
        assert_eq!(v.each_ref().map(|a| &*a.name), ["had", "no date", "common", "some", "rare", "unknown"]);
        assert_eq!(v.map(|a| a.rare()), [true, false, false, false, true, false]);
    }

    #[test]
    fn the_screen_asks_for_a_key_then_shows_the_newest_first() {
        let mut s = State::new(Layout::built_in(), Settings::default(), 0.0);
        s.open_achievements(620, "Portal 2".into(), 1.0);
        assert_eq!(s.achievements.stage, Stage::NoKey);
        assert!(s.wants_key());
        s.take_effects();
        s.use_key(Keys::Steam, Some("0123456789ABCDEF0123456789ABCDEF".into()), 2.0);
        assert!(s.take_effects().contains(&Effect::Achievements(620)));
        // A late answer about another game is dropped.
        s.achievements_reply(Reply::Failed(400, "late"), 2.5);
        assert_eq!(s.achievements.stage, Stage::Busy);
        let list = vec![one("locked", None), one("old", Some(1)), one("new", Some(2))];
        s.achievements_reply(Reply::List { app: 620, list }, 2.5);
        assert_eq!(s.achievements.list.iter().map(|a| &*a.name).collect::<Vec<_>>(), ["new", "old", "locked"]);
        // One picture for two of them, and one from the game before.
        s.achievements.list.iter_mut().take(2).for_each(|a| a.picture = "p.jpg".into());
        s.achievements_reply(Reply::Icon(400, "p.jpg".into(), "wrong.jpg".into()), 2.5);
        s.achievements_reply(Reply::Icon(620, "p.jpg".into(), "p.jpg".into()), 2.5);
        assert_eq!(s.achievements.list.iter().map(|a| a.icon.is_some()).collect::<Vec<_>>(), [true, true, false]);
        s.input(Action::Search, 3.0);
        assert!(s.take_effects().iter().any(|e| matches!(e, Effect::Open { target, .. } if target.ends_with("/620"))));
    }
    fn library() -> State {
        let mut s = State::new(Layout::built_in(), Settings { steam_key: "k".into(), ..Default::default() }, 0.0);
        let game = |i: u64, t: String| Game { title: format!("G{i}"), target: t, last_played: i, ..Default::default() };
        s.set_games((1..=9).map(|i| game(i, format!("steam://rungameid/{i}"))).chain([game(10, "mine.exe".into())]).collect());
        s
    }

    #[test]
    fn all_games_are_a_list_that_leads_to_each() {
        let mut s = library();
        s.open_all_achievements(1.0);
        assert!(s.take_effects().contains(&Effect::AllAchievements((1..=9).rev().collect())), "only Steam's, the last played first");
        s.input(Action::Down, 2.0);
        // The first has none, so it goes away, and the one that was chosen stays so.
        s.achievements_reply(Reply::Progress(9, None), 2.1);
        s.achievements_reply(Reply::Progress(8, Some((2, 5))), 2.2);
        s.achievements_reply(Reply::AllGames(None), 2.3);
        assert_eq!(s.achievement_games().iter().map(|g| g.0).collect::<Vec<_>>(), (1..=8).rev().collect::<Vec<_>>());
        s.input(Action::Activate, 3.0);
        assert!(s.take_effects().contains(&Effect::Achievements(8)));
        s.achievements_reply(Reply::List { app: 8, list: vec![one("a", Some(1))] }, 3.1);
        assert_eq!(s.achievements.games[&8], Some((1, 1)), "what is seen there is newer");
        s.input(Action::Back, 4.0);
        assert!(matches!(s.screens.last(), Some(Screen::AllAchievements(l)) if l.sel == 0));
        // Not again so soon, and what is known stays when Steam cannot be reached.
        s.look_for_all_achievements(5.0);
        assert!(!s.take_effects().iter().any(|e| matches!(e, Effect::AllAchievements(_))));
        s.look_for_all_achievements(70.0);
        assert!(s.take_effects().contains(&Effect::AllAchievements((1..=9).rev().collect())), "one without achievements may have got some");
        s.achievements_reply(Reply::AllGames(Some("down")), 71.0);
        assert_eq!(s.achievements.games_stage, Stage::Ready);
    }

    #[test]
    fn pictures_or_a_list_is_remembered() {
        let mut s = library();
        s.open_achievements(1, "G1".into(), 1.0);
        s.achievements_reply(Reply::List { app: 1, list: (0..60).map(|i| one(&i.to_string(), None)).collect() }, 1.1);
        let sel = |s: &State| if let Some(Screen::Achievements(l)) = s.screens.last() { (l.sel, l.scroll.to) } else { panic!() };
        (0..5).for_each(|i| s.input(Action::Down, 2.0 + i as f64));
        s.input(Action::Right, 8.0);
        assert_eq!(sel(&s), (51, 2.0));
        s.input(Action::Details, 9.0);
        assert!(!s.settings.achievements_grid && s.take_effects().contains(&Effect::SaveSettings));
        assert_eq!(sel(&s), (51, 46.0), "the same one, still in view");
        s.input(Action::Up, 10.0);
        assert_eq!(sel(&s).0, 50);
    }
}
