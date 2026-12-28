//! A game's achievements in the style of the Xbox 360. What is unlocked comes from Steam, with the user's
//! own key. What each is worth comes from the same game's Xbox list, never from Steam or a guess.
use crate::{
    anim::Tween,
    audio::Sound,
    friends::KEY_PAGE,
    lists::{Keys, List},
    shelf::Screen,
    state::{Action, Effect, State, What},
};
use std::{collections::HashMap, path::PathBuf};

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
    /// The colour picture if unlocked, else the grey one.
    pub picture: String,
    pub icon: Option<PathBuf>,
    /// Gamerscore, if the Xbox list has this achievement.
    pub score: Option<u32>,
}

/// One entry of a game's Xbox list.
#[derive(Clone, Debug, PartialEq)]
pub struct XboxEntry {
    pub name: String,
    pub about: String,
    pub score: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Score {
    pub earned: u32,
    pub total: u32,
    /// Entries of the Xbox list that no Steam achievement goes with.
    pub unmatched: usize,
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
    /// Nothing when there is no Xbox list to go by.
    pub score: Option<Score>,
    pub stage: Stage,
}

#[derive(Debug)]
pub enum Reply {
    List { app: u32, list: Vec<Achievement>, xbox: Option<Vec<XboxEntry>> },
    Icon(u32, String, PathBuf),
    Failed(u32, &'static str),
}

/// A name or description with only what two stores are likely to agree on.
fn plain(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Give each achievement the gamerscore of the Xbox entry with the same name, or else the same
/// description. Each entry is given once. Whatever matches nothing gets none.
pub fn award(list: &mut [Achievement], xbox: &[XboxEntry]) -> Option<Score> {
    let mut taken = vec![false; xbox.len()];
    list.iter_mut().for_each(|a| a.score = None);
    for by_name in [true, false] {
        let key = |name: &str, about: &str| plain(if by_name { name } else { about });
        let mut entries: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, x) in xbox.iter().enumerate().filter(|(i, _)| !taken[*i]) {
            entries.entry(key(&x.name, &x.about)).or_default().push(i);
        }
        entries.remove("");
        for a in list.iter_mut().filter(|a| a.score.is_none()) {
            let k = key(&a.name, &a.about);
            // Two that read the same cannot be told apart, so neither is guessed at.
            if let Some(&[i]) = entries.get(&k).map(Vec::as_slice)
                && !taken[i]
            {
                (a.score, taken[i]) = (Some(xbox[i].score), true);
            }
        }
    }
    (taken.contains(&true)).then(|| Score {
        earned: list.iter().filter(|a| a.unlocked.is_some()).filter_map(|a| a.score).sum(),
        total: xbox.iter().map(|x| x.score).sum(),
        unmatched: taken.iter().filter(|t| !**t).count(),
    })
}

/// The newest unlocked first, then the locked ones as Steam lists them.
pub fn order(v: &mut [Achievement]) {
    v.sort_by_key(|a| std::cmp::Reverse((a.unlocked.is_some(), a.unlocked)));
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
            Reply::List { app, mut list, xbox } if app == a.app => {
                order(&mut list);
                a.score = xbox.and_then(|x| award(&mut list, &x));
                (a.list, a.stage) = (list, Stage::Ready);
            }
            Reply::Icon(app, id, path) if app == a.app => {
                if let Some(one) = a.list.iter_mut().find(|one| one.id == id) {
                    one.icon = Some(path);
                }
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

    fn one(name: &str, about: &str, unlocked: Option<u64>) -> Achievement {
        Achievement { id: name.into(), name: name.into(), about: about.into(), unlocked, ..Default::default() }
    }

    fn entry(name: &str, about: &str, score: u32) -> XboxEntry {
        XboxEntry { name: name.into(), about: about.into(), score }
    }

    #[test]
    fn gamerscore_comes_only_from_matching_xbox_entries() {
        let mut v = [one("Lab Rat", "Escape.", Some(5)), one("Renamed", "Break the camera!", Some(6)), one("Heartbreaker", "", None), one("PC Only", "Use a mouse.", Some(7))];
        let xbox = [entry("LAB RAT", "Other words", 10), entry("Rename", "Break the camera.", 15), entry("Heartbreaker", "", 50), entry("Kinect", "Wave.", 25)];
        assert_eq!(award(&mut v, &xbox), Some(Score { earned: 25, total: 100, unmatched: 1 }));
        assert_eq!(v.map(|a| a.score), [Some(10), Some(15), Some(50), None]);
    }

    #[test]
    fn no_xbox_list_or_no_match_means_no_gamerscore() {
        let mut v = [one("A", "", Some(1))];
        assert_eq!(award(&mut v, &[]), None);
        assert_eq!(award(&mut v, &[entry("Different", "", 10)]), None);
        // Nothing to tell these apart by.
        assert_eq!(award(&mut v, &[entry("A", "x", 10), entry("A", "y", 20)]), None);
        assert_eq!(v[0].score, None);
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
        let list = vec![one("locked", "", None), one("old", "", Some(1)), one("new", "", Some(2))];
        s.achievements_reply(Reply::List { app: 620, list, xbox: None });
        assert_eq!(s.achievements.list.iter().map(|a| &*a.name).collect::<Vec<_>>(), ["new", "old", "locked"]);
        assert_eq!(s.achievements.score, None);
        s.input(Action::Search, 3.0);
        assert!(s.take_effects().iter().any(|e| matches!(e, Effect::Open { target, .. } if target.ends_with("/620"))));
    }
}
