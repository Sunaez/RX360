//! A game's achievements in the style of the Xbox 360. What is unlocked comes from Steam, with the user's
//! own key, and so do the names, descriptions and pictures.
use crate::{
    anim::Tween,
    audio::Sound,
    friends::KEY_PAGE,
    lists::{Keys, List},
    shelf::Screen,
    state::{Action, Effect, State, What},
};
use std::path::PathBuf;

/// Rows on screen.
pub const ROWS: usize = 6;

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
}

#[derive(Debug)]
pub enum Reply {
    List { app: u32, list: Vec<Achievement> },
    /// The picture with this name is here. Several achievements can have the same.
    Icon(u32, String, PathBuf),
    Failed(u32, &'static str),
}

/// The newest unlocked first, then the locked ones from what most players have to what fewest have.
pub fn order(v: &mut [Achievement]) {
    v.sort_by_key(|a| std::cmp::Reverse((a.unlocked, a.players)));
}

impl State {
    pub(crate) fn open_achievements(&mut self, app: u32, title: String, now: f64) {
        self.achievements = Achievements { app, title, ..Default::default() };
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

    pub fn achievements_reply(&mut self, r: Reply) {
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

    pub(crate) fn achievements_input(&mut self, a: Action) {
        let url = match a {
            Action::Activate if self.achievements.stage == Stage::NoKey => KEY_PAGE.into(),
            Action::Details if self.achievements.stage == Stage::NoKey => {
                self.fx.push(Effect::PasteKey(Keys::Steam));
                return self.play(Sound::Select);
            }
            Action::Details if matches!(self.achievements.stage, Stage::Failed(_)) => {
                self.look_for_achievements();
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
        s.achievements_reply(Reply::Failed(400, "late"));
        assert_eq!(s.achievements.stage, Stage::Busy);
        let list = vec![one("locked", None), one("old", Some(1)), one("new", Some(2))];
        s.achievements_reply(Reply::List { app: 620, list });
        assert_eq!(s.achievements.list.iter().map(|a| &*a.name).collect::<Vec<_>>(), ["new", "old", "locked"]);
        // One picture for two of them, and one from the game before.
        s.achievements.list.iter_mut().take(2).for_each(|a| a.picture = "p.jpg".into());
        s.achievements_reply(Reply::Icon(400, "p.jpg".into(), "wrong.jpg".into()));
        s.achievements_reply(Reply::Icon(620, "p.jpg".into(), "p.jpg".into()));
        assert_eq!(s.achievements.list.iter().map(|a| a.icon.is_some()).collect::<Vec<_>>(), [true, true, false]);
        s.input(Action::Search, 3.0);
        assert!(s.take_effects().iter().any(|e| matches!(e, Effect::Open { target, .. } if target.ends_with("/620"))));
    }
}
