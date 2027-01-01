//! A game's achievements in the style of the Xbox 360. What is unlocked comes from Steam, with the user's
//! own key, and so do the names, descriptions and pictures. Those of Xbox 360 games, and the trophies of PS3
//! games, are in files that the games write, and need no key.
use crate::{
    anim::Tween,
    audio::Sound,
    friends::KEY_PAGE,
    library::Game,
    lists::{Keys, List},
    shelf::{Screen, keep_in_view},
    state::{Action, Effect, State, What},
};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

/// Rows on screen, in a list.
pub const ROWS: usize = 6;
/// Side by side, and rows of them on screen, as pictures.
pub const GRID: (usize, usize) = (10, 4);
/// How long the progress in all games is good for: where it is all there is to see, and where it is one thing of many.
const AGAIN: f64 = 60.0;
const AGAIN_ON_SHELF: f64 = 1800.0;

/// The game that achievements belong to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Of {
    /// By its number on Steam.
    Steam(u32),
    /// By its title ID. All discs of a game have the same.
    Xbox(u32),
    /// By its serial number, such as BLUS30443.
    Ps3([u8; 9]),
}

impl Default for Of {
    fn default() -> Self {
        Self::Steam(0)
    }
}

impl Of {
    /// Nothing for a game that is from neither, or that does not say what it is.
    pub fn target(t: &str) -> Option<Self> {
        match t.strip_prefix("steam://rungameid/") {
            Some(n) => n.parse().ok().map(Self::Steam),
            None => crate::xbox::library::id_of(t).map(Self::Xbox).or_else(|| crate::ps3::library::serial_of(t)?.as_bytes().try_into().ok().map(Self::Ps3)),
        }
    }
}

/// What kind of trophy it is on the PS3.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Grade {
    Bronze,
    Silver,
    Gold,
    /// For having all the others.
    Platinum,
}

impl Grade {
    /// As the PS3 lists them.
    pub const ALL: [Self; 4] = [Self::Platinum, Self::Gold, Self::Silver, Self::Bronze];

    pub fn name(self) -> &'static str {
        match self {
            Self::Bronze => "Bronze",
            Self::Silver => "Silver",
            Self::Gold => "Gold",
            Self::Platinum => "Platinum",
        }
    }
}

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
    /// What it is worth on the Xbox 360.
    pub score: Option<u32>,
    /// What kind of trophy it is on the PS3.
    pub grade: Option<Grade>,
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

#[derive(Clone, Default)]
pub struct Achievements {
    pub of: Of,
    pub title: String,
    pub list: Vec<Achievement>,
    pub stage: Stage,
    /// What is known of each game.
    pub games: HashMap<Of, Progress>,
    pub games_stage: Stage,
    asked: Option<f64>,
    /// The user wants to know how to add Steam's games to those of the consoles.
    about_steam: bool,
}

impl Achievements {
    /// What to show for all games: those of the consoles are there without Steam.
    pub fn all_stage(&self) -> Stage {
        let local = self.games.iter().any(|(of, p)| !matches!(of, Of::Steam(_)) && p.is_some());
        match self.games_stage {
            Stage::NoKey | Stage::Failed(_) if local && !self.about_steam => Stage::Ready,
            s => s,
        }
    }

    /// Whether Steam's games are missing from the list only because there is no key.
    pub fn without_steam(&self) -> bool {
        self.games_stage == Stage::NoKey && self.all_stage() == Stage::Ready
    }

    /// The gamerscore of the one game: what the user has, and what there is.
    pub fn score(&self) -> Option<(u32, u32)> {
        let sum = |got: bool| self.list.iter().filter(|a| !got || a.unlocked.is_some()).filter_map(|a| a.score).fold(0, u32::saturating_add);
        matches!(self.of, Of::Xbox(_)).then(|| (sum(true), sum(false)))
    }
}

/// The games of consoles whose files are to be read, to see how far along each is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Local {
    /// The folder of the profile, and the title IDs.
    pub xbox: Option<(PathBuf, Vec<u32>)>,
    /// Who is playing, and each game with its sets of trophies.
    pub ps3: Option<(String, Vec<(Of, Vec<String>)>)>,
}

#[derive(Debug)]
pub enum Reply {
    List { of: Of, list: Vec<Achievement> },
    /// The picture with this name is here. Several achievements can have the same.
    Icon(Of, String, PathBuf),
    Failed(Of, &'static str),
    Progress(Of, Progress),
    /// How far along each game of a console is.
    Local(Vec<(Of, Progress)>),
    /// Every Steam game has been asked about, and what went wrong if none could be.
    AllGames(Option<&'static str>),
}

/// The newest unlocked first, then the locked ones from what most players have to what fewest have.
pub fn order(v: &mut [Achievement]) {
    v.sort_by_key(|a| std::cmp::Reverse((a.unlocked, a.players)));
}

const NOT_LINKED: &str = "Link your Steam account first, under Settings > Profile.";

impl State {
    pub(crate) fn open_achievements(&mut self, of: Of, title: String, now: f64) {
        let a = &mut self.achievements;
        (a.of, a.title, a.stage) = (of, title, Stage::Busy);
        a.list.clear();
        self.push_screen(Screen::Achievements(List { sel: 0, scroll: Tween::fixed(0.0), opened: now }), now);
        self.look_for_achievements();
    }

    pub(crate) fn look_for_achievements(&mut self) {
        if let Of::Xbox(id) = self.achievements.of {
            let records = self.xbox_records();
            self.achievements.stage = if records.is_some() { Stage::Busy } else { Stage::Failed(crate::xbox::gpd::NOT_YET) };
            return self.fx.extend(records.map(|r| Effect::XboxAchievements(r, id)));
        }
        if let Of::Ps3(_) = self.achievements.of {
            self.achievements.stage = Stage::Busy;
            return self.fx.extend(self.ps3_trophies(self.achievements.of));
        }
        let Of::Steam(app) = self.achievements.of else { return };
        if self.steam_id().is_none() {
            self.achievements.stage = Stage::Failed(NOT_LINKED);
            return;
        }
        if self.settings.steam_key.is_empty() {
            self.achievements.stage = Stage::NoKey;
            return;
        }
        self.achievements.stage = Stage::Busy;
        self.fx.push(Effect::Achievements(app));
    }

    /// All games of Steam, the Xbox 360 and the PS3, with how far along each is.
    pub(crate) fn open_all_achievements(&mut self, now: f64) {
        self.push_screen(Screen::AllAchievements(List { sel: 0, scroll: Tween::fixed(0.0), opened: now }), now);
        self.look_for_all_achievements(now);
    }

    /// For the line under the covers in My Games. There it is not worth asking Steam about every game each time.
    pub(crate) fn look_for_shelf_achievements(&mut self, now: f64) {
        if self.achievements.asked.is_none_or(|t| now >= t + AGAIN_ON_SHELF) && !self.games_with_records().is_empty() {
            self.look_for_all_achievements(now);
        }
    }

    pub(crate) fn look_for_all_achievements(&mut self, now: f64) {
        // Also those without any the last time, as a game can get achievements later.
        let all: Vec<Of> = self.games_with_records().into_iter().map(|g| g.0).collect();
        let apps: Vec<u32> = all.iter().filter_map(|of| if let Of::Steam(n) = of { Some(*n) } else { None }).collect();
        let ids: Vec<u32> = all.iter().filter_map(|of| if let Of::Xbox(n) = of { Some(*n) } else { None }).collect();
        // Quick, so it is done every time. It also differs from one profile to the next.
        let xbox = self.xbox_records().filter(|_| !ids.is_empty()).map(|r| (r, ids));
        let local = Local { xbox, ps3: self.ps3_records() };
        let linked = self.steam_id().is_some();
        let a = &mut self.achievements;
        a.about_steam = false;
        // What is left of somebody else goes away.
        a.games.retain(|of, _| match of {
            Of::Steam(_) => true,
            Of::Xbox(_) => local.xbox.is_some(),
            Of::Ps3(_) => local.ps3.is_some(),
        });
        let looking = local != Local::default();
        if looking {
            self.fx.push(Effect::LocalProgress(local));
        }
        if !linked {
            a.games_stage = if looking { Stage::Busy } else { Stage::Failed(NOT_LINKED) };
        } else if self.settings.steam_key.is_empty() {
            a.games_stage = if looking { Stage::Busy } else { Stage::NoKey };
        } else if apps.is_empty() {
            a.games_stage = Stage::Failed("No Steam games found on this PC.");
        } else if !matches!(a.games_stage, Stage::Ready | Stage::Busy) || a.asked.is_none_or(|t| now >= t + AGAIN) {
            (a.games_stage, a.asked) = (Stage::Busy, Some(now));
            self.fx.push(Effect::AllAchievements(apps));
        }
    }

    /// The games that have achievements, or may have, by when they were played.
    pub fn achievement_games(&self) -> Vec<(Of, &Game)> {
        let mut v = self.games_with_records();
        // Nothing can be known of those on Steam without a key.
        v.retain(|(of, _)| !matches!(of, Of::Steam(_)) || !self.settings.steam_key.is_empty() && self.steam_id().is_some());
        v.retain(|(app, _)| self.achievements.games.get(app) != Some(&None));
        v
    }

    pub(crate) fn games_with_records(&self) -> Vec<(Of, &Game)> {
        let mut v: Vec<(Of, &Game)> = self.games.iter().filter(|g| !self.is_hidden(g)).filter_map(|g| Some((Of::target(&g.target)?, g))).collect();
        v.sort_by_key(|(_, g)| std::cmp::Reverse(g.last_played));
        // The discs of a game share theirs.
        let mut seen = HashSet::new();
        v.retain(|(of, _)| seen.insert(*of));
        v
    }

    fn know_progress(&mut self, app: Of, p: Progress) {
        let on = |s: &Self| match s.screens.iter().find_map(|x| if let Screen::AllAchievements(l) = x { Some(l.sel) } else { None }) {
            Some(i) => s.achievement_games().get(i).map(|g| g.0),
            None => None,
        };
        let before = on(self);
        self.achievements.games.insert(app, p);
        // A game without achievements leaves the list. Stay on the same one, or near it.
        let list: Vec<Of> = self.achievement_games().into_iter().map(|g| g.0).collect();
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
            Reply::Local(all) => {
                all.into_iter().for_each(|(of, p)| self.know_progress(of, p));
                if self.steam_id().is_none() {
                    self.achievements.games_stage = Stage::Failed(NOT_LINKED);
                } else if self.settings.steam_key.is_empty() && self.achievements.games_stage == Stage::Busy {
                    self.achievements.games_stage = Stage::NoKey;
                }
                return;
            }
            Reply::AllGames(why) => {
                let known = self.achievements.games.iter().any(|(of, p)| matches!(of, Of::Steam(_)) || p.is_some());
                self.achievements.games_stage = match why {
                    Some(why) if !known => Stage::Failed(why),
                    _ => Stage::Ready,
                };
                // What was found another day is better than nothing, but say that it is old.
                if let Some(why) = why.filter(|_| known) {
                    self.achievements.asked = None;
                    if matches!(self.screens.last(), Some(Screen::AllAchievements(_))) {
                        self.say(why, now);
                    }
                }
                return;
            }
            r => r,
        };
        if let Reply::List { of, list } = &r {
            self.know_progress(*of, Some((list.iter().filter(|a| a.unlocked.is_some()).count() as u32, list.len() as u32)));
        }
        let a = &mut self.achievements;
        match r {
            Reply::List { of, mut list } if of == a.of => {
                order(&mut list);
                (a.list, a.stage) = (list, Stage::Ready);
            }
            Reply::Icon(of, picture, path) if of == a.of => {
                a.list.iter_mut().filter(|one| one.picture == picture).for_each(|one| one.icon = Some(path.clone()));
            }
            Reply::Failed(of, why) if of == a.of => a.stage = Stage::Failed(why),
            // For a game that is no longer being looked at.
            _ => {}
        }
    }

    pub(crate) fn achievements_input(&mut self, a: Action, sel: usize, now: f64) {
        let all = matches!(self.screens.last(), Some(Screen::AllAchievements(_)));
        let stage = if all { self.achievements.all_stage() } else { self.achievements.stage };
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
                let Some((of, title)) = self.achievement_games().get(sel).map(|(of, g)| (*of, g.title.clone())) else { return };
                self.open_achievements(of, title, now);
                return self.play(Sound::Select);
            }
            Action::Details if all && self.achievements.without_steam() => {
                self.achievements.about_steam = true;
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
            Action::Search => match self.achievements.of {
                Of::Steam(app) => format!("steam://url/SteamIDAchievementsPage/{app}"),
                Of::Xbox(_) | Of::Ps3(_) => return,
            },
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
        s.people.list[0].steam = Some(1);
        s.open_achievements(Of::Steam(620), "Portal 2".into(), 1.0);
        assert_eq!(s.achievements.stage, Stage::NoKey);
        assert!(s.wants_key());
        s.take_effects();
        s.use_key(Keys::Steam, Some("0123456789ABCDEF0123456789ABCDEF".into()), 2.0);
        assert!(s.take_effects().contains(&Effect::Achievements(620)));
        // A late answer about another game is dropped.
        s.achievements_reply(Reply::Failed(Of::Steam(400), "late"), 2.5);
        assert_eq!(s.achievements.stage, Stage::Busy);
        let list = vec![one("locked", None), one("old", Some(1)), one("new", Some(2))];
        s.achievements_reply(Reply::List { of: Of::Steam(620), list }, 2.5);
        assert_eq!(s.achievements.list.iter().map(|a| &*a.name).collect::<Vec<_>>(), ["new", "old", "locked"]);
        // One picture for two of them, and one from the game before.
        s.achievements.list.iter_mut().take(2).for_each(|a| a.picture = "p.jpg".into());
        s.achievements_reply(Reply::Icon(Of::Steam(400), "p.jpg".into(), "wrong.jpg".into()), 2.5);
        s.achievements_reply(Reply::Icon(Of::Steam(620), "p.jpg".into(), "p.jpg".into()), 2.5);
        assert_eq!(s.achievements.list.iter().map(|a| a.icon.is_some()).collect::<Vec<_>>(), [true, true, false]);
        s.input(Action::Search, 3.0);
        assert!(s.take_effects().iter().any(|e| matches!(e, Effect::Open { target, .. } if target.ends_with("/620"))));
    }
    fn library() -> State {
        let mut s = State::new(Layout::built_in(), Settings { steam_key: "k".into(), ..Default::default() }, 0.0);
        s.people.list[0].steam = Some(1);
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
        s.achievements_reply(Reply::Progress(Of::Steam(9), None), 2.1);
        s.achievements_reply(Reply::Progress(Of::Steam(8), Some((2, 5))), 2.2);
        s.achievements_reply(Reply::AllGames(None), 2.3);
        assert_eq!(s.achievement_games().iter().map(|g| g.0).collect::<Vec<_>>(), (1..=8).rev().map(Of::Steam).collect::<Vec<_>>());
        s.input(Action::Activate, 3.0);
        assert!(s.take_effects().contains(&Effect::Achievements(8)));
        s.achievements_reply(Reply::List { of: Of::Steam(8), list: vec![one("a", Some(1))] }, 3.1);
        assert_eq!(s.achievements.games[&Of::Steam(8)], Some((1, 1)), "what is seen there is newer");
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
        s.open_achievements(Of::Steam(1), "G1".into(), 1.0);
        s.achievements_reply(Reply::List { of: Of::Steam(1), list: (0..60).map(|i| one(&i.to_string(), None)).collect() }, 1.1);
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

    const HALO: u32 = 0x4D53_07E6;
    const FABLE: u32 = 0x4D53_07F1;

    /// Two games of the Xbox 360, one of them on two discs, and nine of Steam.
    fn both(key: &str) -> State {
        use crate::{library::Source, xbox::menu::tests::ready};
        let mut s = ready();
        s.people.list[0].steam = Some(1);
        s.settings.steam_key = key.into();
        let game = |t: &str, target: &str, last_played| Game { title: t.into(), target: target.into(), last_played, source: if target.starts_with("steam") { Source::Steam } else { Source::Xbox }, ..Default::default() };
        s.set_games(vec![game("Halo 3", "xenia:4D5307E6", 5), game("Fable II", "xenia:4D5307F1", 9), game("Fable II, disc 2", "xenia:4D5307F1:2", 2), game("No ID", "xenia:file-00000001", 1), game("Portal 2", "steam://rungameid/620", 7)]);
        s.take_effects();
        s
    }

    #[test]
    fn games_know_whose_achievements_they_have() {
        assert_eq!(Of::target("steam://rungameid/620"), Some(Of::Steam(620)));
        assert_eq!((Of::target("xenia:4D5307E6"), Of::target("xenia:4D5307E6:2")), (Some(Of::Xbox(HALO)), Some(Of::Xbox(HALO))));
        assert_eq!((Of::target("xenia:file-00000001"), Of::target("D:/a.exe")), (None, None));
    }

    #[test]
    fn xbox_games_are_listed_without_a_key_of_steam() {
        let mut s = both("");
        s.open_all_achievements(1.0);
        let fx = s.take_effects();
        let Some((folder, ids)) = fx.iter().find_map(|e| if let Effect::LocalProgress(l) = e { l.xbox.as_ref() } else { None }) else { panic!("{fx:?}") };
        assert!(folder.ends_with("E030000000000001/FFFE07D1/00010000/E030000000000001"), "{folder:?}");
        assert_eq!(ids, &[FABLE, HALO], "each once, the last played first");
        assert_eq!(s.achievements.all_stage(), Stage::Busy, "not asking for a key while this is not known");
        s.achievements_reply(Reply::Local(vec![(Of::Xbox(FABLE), None), (Of::Xbox(HALO), Some((3, 79)))]), 1.1);
        assert_eq!((s.achievements.all_stage(), s.achievements.without_steam()), (Stage::Ready, true));
        assert_eq!(s.achievement_games().iter().map(|g| g.0).collect::<Vec<_>>(), [Of::Xbox(HALO)], "only what was played, and none of Steam");
        // How to get Steam's is one press away, and so is the way back.
        assert!(s.wants_key(), "Ctrl+V works at once");
        s.input(Action::Details, 2.0);
        assert_eq!(s.achievements.all_stage(), Stage::NoKey);
        s.use_key(Keys::Steam, Some("0123456789ABCDEF0123456789ABCDEF".into()), 3.0);
        assert!(s.take_effects().contains(&Effect::AllAchievements(vec![620])));
        assert_eq!(s.achievement_games().iter().map(|g| g.0).collect::<Vec<_>>(), [Of::Steam(620), Of::Xbox(HALO)], "both, by when they were played");
    }

    #[test]
    fn without_any_the_key_is_asked_for_as_before() {
        let mut s = both("");
        s.open_all_achievements(1.0);
        s.achievements_reply(Reply::Local(vec![(Of::Xbox(FABLE), None), (Of::Xbox(HALO), None)]), 1.1);
        assert_eq!((s.achievements.all_stage(), s.achievements.without_steam()), (Stage::NoKey, false));
        // Someone else, who has no profile in Xbox 360 games, sees nothing of the first.
        s.achievements_reply(Reply::Local(vec![(Of::Xbox(HALO), Some((3, 79)))]), 1.2);
        s.people.list.iter_mut().for_each(|p| p.xbox = None);
        s.take_effects();
        s.look_for_all_achievements(2.0);
        assert!(!s.take_effects().iter().any(|e| matches!(e, Effect::LocalProgress(..))));
        assert_eq!(s.achievements.all_stage(), Stage::NoKey);
    }

    #[test]
    fn trouble_with_steam_does_not_hide_them() {
        let mut s = both("k");
        s.open_all_achievements(1.0);
        s.achievements_reply(Reply::Local(vec![(Of::Xbox(HALO), None)]), 1.1);
        s.achievements_reply(Reply::AllGames(Some("down")), 1.2);
        assert_eq!(s.achievements.all_stage(), Stage::Failed("down"), "there is nothing else to show");
        s.look_for_all_achievements(2.0);
        s.achievements_reply(Reply::Local(vec![(Of::Xbox(HALO), Some((3, 79)))]), 2.1);
        s.achievements_reply(Reply::AllGames(Some("down")), 2.2);
        assert_eq!(s.achievements.all_stage(), Stage::Ready);
    }

    #[test]
    fn one_xbox_game_has_its_gamerscore() {
        let mut s = both("");
        let halo = s.find("xenia:4D5307E6").unwrap();
        s.open_details(halo, None, 1.0);
        let Some(Screen::Details(d)) = s.screens.last() else { panic!() };
        let i = s.details_rows(d).iter().position(|r| matches!(r.2, crate::shelf::Do::Achievements)).unwrap();
        (0..i).for_each(|_| s.input(Action::Down, 1.5));
        s.input(Action::Activate, 2.0);
        let one = |n: &str, unlocked, score| Achievement { score: Some(score), ..one(n, unlocked) };
        assert!(s.take_effects().iter().any(|e| matches!(e, Effect::XboxAchievements(_, HALO))));
        assert_eq!((s.achievements.stage, s.wants_key()), (Stage::Busy, false));
        s.achievements_reply(Reply::List { of: Of::Steam(HALO), list: vec![] }, 2.1);
        assert_eq!(s.achievements.stage, Stage::Busy, "the same number on Steam is another game");
        s.achievements_reply(Reply::List { of: Of::Xbox(HALO), list: vec![one("a", Some(1), 10), one("b", None, 40)] }, 2.2);
        assert_eq!((s.achievements.score(), s.achievements.games[&Of::Xbox(HALO)]), (Some((10, 50)), Some((1, 2))));
        s.input(Action::Search, 3.0);
        assert!(!s.take_effects().iter().any(|e| matches!(e, Effect::Open { .. })), "Steam has no page for it");
        s.people.list.iter_mut().for_each(|p| p.xbox = None);
        s.look_for_achievements();
        assert_eq!(s.achievements.stage, Stage::Failed(crate::xbox::gpd::NOT_YET));
    }
}
