//! Choosing a game's artwork from SteamGridDB: search, pick the right game, pick a picture.
//! Pure state; `art.rs` does the asking.
use crate::{
    anim::{Ease, Tween},
    audio::Sound,
    library::Game,
    osk::Osk,
    lists::Keys,
    state::{Action, Effect, Ref, State, What},
};
use std::path::PathBuf;

pub const KEY_PAGE: &str = "https://www.steamgriddb.com/profile/preferences/api";
/// Rows of the list of games.
pub const LIST: usize = 9;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Cover,
    Wide,
    /// Behind the details screen.
    Hero,
}

impl Kind {
    /// Pictures side by side, rows on screen, and the size of one picture.
    pub fn grid(self) -> (usize, usize, f64, f64) {
        match self {
            Kind::Cover => (7, 2, 146.0, 219.0),
            Kind::Wide => (4, 3, 268.0, 125.0),
            Kind::Hero => (3, 3, 362.0, 125.0),
        }
    }
    /// The one that X goes to.
    pub fn next(self) -> Self {
        match self {
            Kind::Cover => Kind::Wide,
            Kind::Wide => Kind::Hero,
            Kind::Hero => Kind::Cover,
        }
    }
    pub fn row_height(self) -> f64 {
        self.grid().3 + 16.0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Match {
    pub id: u64,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pic {
    pub id: u64,
    pub url: String,
    pub thumb_url: String,
    /// The small version, once it has been downloaded.
    pub thumb: Option<PathBuf>,
}

/// What to ask SteamGridDB.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Find this game, and go straight to its pictures when there is no doubt which it is.
    Game(Game, Kind),
    Search(String),
    Pictures(Match, Kind),
    Save(Game, Pic, Kind),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    Matches(Vec<Match>),
    Pictures(Match, Vec<Pic>),
    Thumb(u64, PathBuf),
    Saved(PathBuf),
    BadKey,
    Failed(&'static str),
}

#[derive(Clone)]
pub enum Stage {
    /// There is no key yet, or it was refused.
    NeedKey { refused: bool },
    Busy(&'static str),
    Matches(Vec<Match>),
    Pictures(Match, Vec<Pic>),
    Failed(&'static str),
}

#[derive(Clone)]
pub struct Picker {
    pub game: Game,
    pub kind: Kind,
    pub query: String,
    pub stage: Stage,
    pub sel: usize,
    pub scroll: Tween,
    pub opened: f64,
    /// Answers to an older question carry an older number and are ignored.
    ticket: u64,
    /// The list to go back to from a game's pictures.
    back: Option<(Vec<Match>, usize)>,
}

impl Picker {
    pub fn len(&self) -> usize {
        match &self.stage {
            Stage::Matches(m) => m.len(),
            Stage::Pictures(_, p) => p.len(),
            _ => 0,
        }
    }
}

impl State {
    pub(crate) fn open_picker(&mut self, r: Ref, kind: Kind, now: f64) {
        let g = self.item(r);
        self.picker = Some(Picker {
            game: g.clone(),
            kind,
            query: g.title.clone(),
            stage: Stage::Busy(""),
            sel: 0,
            scroll: Tween::fixed(0.0),
            opened: now,
            ticket: 0,
            back: None,
        });
        self.find_game();
    }

    fn find_game(&mut self) {
        let Some(p) = &self.picker else { return };
        self.ask(Ask::Game(p.game.clone(), p.kind), "Searching SteamGridDB");
    }

    fn ask(&mut self, a: Ask, busy: &'static str) {
        let no_key = self.settings.steamgriddb_key.is_empty();
        self.last_ticket += 1;
        let Some(p) = &mut self.picker else { return };
        p.ticket = self.last_ticket;
        if no_key {
            p.stage = Stage::NeedKey { refused: false };
            return;
        }
        p.stage = Stage::Busy(busy);
        self.fx.push(Effect::Grid(p.ticket, a));
    }

    /// The window code read this from the clipboard.
    pub fn use_key(&mut self, whose: Keys, text: Option<String>, now: f64) {
        let key = text.unwrap_or_default().trim().to_string();
        if !(20..=80).contains(&key.len()) || !key.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return self.say("The clipboard does not hold a key", now);
        }
        self.fx.push(Effect::SaveSettings);
        match whose {
            Keys::SteamGridDb => {
                self.settings.steamgriddb_key = key;
                self.find_game();
            }
            Keys::Steam => {
                self.settings.steam_key = key;
                (self.friends.asked, self.friends.stage) = (None, crate::friends::Stage::Busy);
                self.look_for_friends(now);
                if matches!(self.screens.last(), Some(crate::shelf::Screen::Achievements(_))) {
                    self.look_for_achievements();
                }
                if self.screens.iter().any(|s| matches!(s, crate::shelf::Screen::AllAchievements(_))) {
                    self.look_for_all_achievements(now);
                }
            }
        }
    }

    /// Search for what is in the box.
    pub(crate) fn picker_search(&mut self, now: f64) {
        let Some(p) = &mut self.picker else { return };
        let q = p.query.trim().to_string();
        if q.is_empty() {
            return self.say("Type the name of a game", now);
        }
        p.back = None;
        self.play(Sound::Select);
        self.ask(Ask::Search(q), "Searching SteamGridDB");
    }

    pub fn grid_reply(&mut self, ticket: u64, r: Reply, now: f64) {
        let Some(p) = self.picker.as_mut().filter(|p| p.ticket == ticket) else { return };
        match r {
            Reply::Thumb(id, path) => {
                if let Stage::Pictures(_, pics) = &mut p.stage
                    && let Some(pic) = pics.iter_mut().find(|p| p.id == id)
                {
                    pic.thumb = Some(path);
                }
                return;
            }
            Reply::Matches(m) if m.is_empty() => p.stage = Stage::Failed("No game with that name. Press Y to try another."),
            Reply::Matches(m) => p.stage = Stage::Matches(m),
            Reply::Pictures(m, v) => p.stage = Stage::Pictures(m, v),
            Reply::BadKey => {
                self.settings.steamgriddb_key.clear();
                self.fx.push(Effect::SaveSettings);
                p.stage = Stage::NeedKey { refused: true };
            }
            Reply::Failed(why) => p.stage = Stage::Failed(why),
            Reply::Saved(path) => {
                let (target, kind) = (p.game.target.clone(), p.kind);
                for g in self.games.iter_mut().chain(&mut self.apps).filter(|g| g.target == target) {
                    match kind {
                        Kind::Hero => g.hero = Some(path.clone()),
                        Kind::Cover => g.cover = Some(path.clone()),
                        Kind::Wide => g.wide = Some(path.clone()),
                    }
                }
                self.picker = None;
                return self.say(match kind {
                    Kind::Cover => "Cover changed",
                    Kind::Wide => "Tile picture changed",
                    Kind::Hero => "Background changed",
                }, now);
            }
        }
        (p.sel, p.scroll) = (0, Tween::fixed(0.0));
    }

    pub fn picker_select(&mut self, i: usize, scroll: bool, now: f64) {
        let Some(p) = &mut self.picker else { return };
        if i == p.sel || i >= p.len() {
            return;
        }
        p.sel = i;
        if scroll {
            // Whole rows, moving only as far as needed.
            let (row, shown, step) = match p.stage {
                Stage::Pictures(..) => (i / p.kind.grid().0, p.kind.grid().1, p.kind.row_height()),
                _ => (i, LIST, 1.0),
            };
            let top = (p.scroll.to / step).round() as usize;
            let to = top.min(row).max((row + 1).saturating_sub(shown)) as f64 * step;
            if to != p.scroll.to {
                p.scroll = p.scroll.retarget(to, now, 0.180, Ease::CubicOut);
            }
        }
        self.play(Sound::Focus);
    }

    pub(crate) fn picker_input(&mut self, a: Action, now: f64) {
        let Some(p) = &mut self.picker else { return };
        let (sel, len) = (p.sel, p.len());
        let pictures = matches!(p.stage, Stage::Pictures(..));
        let need_key = matches!(p.stage, Stage::NeedKey { .. });
        let cols = if pictures { p.kind.grid().0 } else { 1 };
        let last = len.saturating_sub(1);
        match a {
            Action::Left if pictures => self.picker_select(sel.saturating_sub(1), true, now),
            Action::Right if pictures => self.picker_select(sel + 1, true, now),
            Action::Up if sel >= cols => self.picker_select(sel - cols, true, now),
            // From above a short last row, go to its end.
            Action::Down if sel / cols < last / cols => self.picker_select((sel + cols).min(last), true, now),
            Action::PrevTab => self.picker_select(sel.saturating_sub(cols * 2), true, now),
            Action::NextTab => self.picker_select((sel + cols * 2).min(last), true, now),
            Action::JumpBack => self.picker_select(0, true, now),
            Action::JumpNext => self.picker_select(last, true, now),
            Action::Activate => {
                let ask = match &p.stage {
                    Stage::NeedKey { .. } => {
                        self.play(Sound::Select);
                        return self.fx.push(Effect::Open { target: KEY_PAGE.into(), args: String::new(), what: What::Link });
                    }
                    Stage::Matches(m) => {
                        let Some(it) = m.get(sel).cloned() else { return };
                        p.back = Some((m.clone(), sel));
                        (Ask::Pictures(it, p.kind), "Getting pictures")
                    }
                    Stage::Pictures(_, v) => {
                        let Some(pic) = v.get(sel).cloned() else { return };
                        (Ask::Save(p.game.clone(), pic, p.kind), "Downloading")
                    }
                    _ => return,
                };
                self.play(Sound::Select);
                self.ask(ask.0, ask.1);
            }
            Action::Details if need_key => self.fx.push(Effect::PasteKey(Keys::SteamGridDb)),
            // Another kind of picture, for the same game.
            Action::Details => {
                p.kind = p.kind.next();
                let kind = p.kind;
                let again = match &p.stage {
                    Stage::Pictures(m, _) => Some(m.clone()),
                    _ => None,
                };
                self.play(Sound::Tab);
                if let Some(m) = again {
                    self.ask(Ask::Pictures(m, kind), "Getting pictures");
                }
            }
            Action::Search if !need_key => {
                let q = p.query.clone();
                self.osk = Some(Osk { row: 1, opened: now, ..Default::default() });
                self.picker.as_mut().unwrap().query = q;
                self.play(Sound::Select);
            }
            Action::Back => {
                let list = if pictures { p.back.take() } else { None };
                match list {
                    Some((m, sel)) => {
                        p.stage = Stage::Matches(m);
                        p.scroll = Tween::fixed((sel + 1).saturating_sub(LIST) as f64);
                        p.sel = sel;
                        // Pictures still arriving are no longer wanted.
                        p.ticket = 0;
                    }
                    None => self.picker = None,
                }
                self.play(Sound::Back);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Layout, Settings};

    const KEY: &str = "0123456789abcdef0123456789abcdef";

    fn open(key: &str) -> State {
        let mut s = State::new(Layout::built_in(), Settings { steamgriddb_key: key.into(), ..Default::default() }, 0.0);
        let g = |t: &str| Game { title: t.into(), target: format!("{t}.exe"), cover: Some("old.jpg".into()), ..Default::default() };
        s.set_games(vec![g("Halo 2"), g("Zoo")]);
        s.input(Action::Search, 1.0); // My Games
        s.take_effects();
        s.input(Action::Search, 2.0); // Artwork
        s
    }
    fn asked(s: &mut State) -> (u64, Ask) {
        s.take_effects().into_iter().rev().find_map(|e| if let Effect::Grid(t, a) = e { Some((t, a)) } else { None }).expect("a question")
    }
    fn found(n: u64) -> Match {
        Match { id: n, name: format!("Game {n}") }
    }
    fn pics(n: u64) -> Vec<Pic> {
        (0..n).map(|id| Pic { id, url: format!("u{id}"), thumb_url: String::new(), thumb: None }).collect()
    }

    #[test]
    fn search_pick_a_game_pick_a_cover() {
        let mut s = open(KEY);
        let (t, a) = asked(&mut s);
        assert!(matches!(a, Ask::Game(g, Kind::Cover) if g.title == "Halo 2"));
        s.grid_reply(t, Reply::Matches(vec![found(1), found(2)]), 3.0);
        s.input(Action::Down, 3.0);
        s.input(Action::Activate, 3.0);
        let (t, a) = asked(&mut s);
        assert_eq!(a, Ask::Pictures(found(2), Kind::Cover));
        s.grid_reply(t, Reply::Pictures(found(2), pics(20)), 4.0);
        s.grid_reply(t, Reply::Thumb(8, "t.jpg".into()), 4.0);
        s.input(Action::Down, 4.0);
        s.input(Action::Right, 4.0);
        s.input(Action::Activate, 4.0);
        let (t, a) = asked(&mut s);
        assert!(matches!(a, Ask::Save(g, p, Kind::Cover) if g.title == "Halo 2" && p.id == 8));
        s.grid_reply(t, Reply::Saved("new.png".into()), 5.0);
        assert!(s.picker.is_none() && s.shelf().is_some());
        assert_eq!(s.games[0].cover, Some("new.png".into()), "replaces what was there");
        assert_eq!(s.games[1].cover, Some("old.jpg".into()));
    }

    #[test]
    fn typing_goes_to_the_picker_and_late_answers_are_dropped() {
        let mut s = open(KEY);
        let (old, _) = asked(&mut s);
        s.input(Action::Search, 3.0);
        assert!(s.typing());
        for _ in 0.."Halo 2".len() {
            s.input(Action::Details, 3.0); // X deletes
        }
        "Reach".chars().for_each(|c| s.type_char(c));
        s.input(Action::Options, 3.0); // Start searches
        let (_, a) = asked(&mut s);
        assert_eq!(a, Ask::Search("Reach".into()));
        assert!(s.osk.is_none());
        s.grid_reply(old, Reply::Matches(vec![found(1)]), 4.0);
        assert!(matches!(s.picker.as_ref().unwrap().stage, Stage::Busy(_)));
    }

    #[test]
    fn asks_for_a_key_and_checks_what_is_pasted() {
        let mut s = open("");
        assert!(matches!(s.picker.as_ref().unwrap().stage, Stage::NeedKey { refused: false }));
        assert!(!s.take_effects().iter().any(|e| matches!(e, Effect::Grid(..))));
        s.input(Action::Activate, 3.0);
        assert!(s.take_effects().iter().any(|e| matches!(e, Effect::Open { target, .. } if target == KEY_PAGE)));
        s.input(Action::Details, 3.0);
        assert!(s.take_effects().contains(&Effect::PasteKey(Keys::SteamGridDb)));
        s.use_key(Keys::SteamGridDb, Some("some other text".into()), 4.0);
        assert!(s.settings.steamgriddb_key.is_empty());
        s.use_key(Keys::SteamGridDb, Some(format!(" {KEY}\r\n")), 5.0);
        assert_eq!(s.settings.steamgriddb_key, KEY);
        let (t, _) = asked(&mut s);
        s.grid_reply(t, Reply::BadKey, 6.0);
        assert!(s.settings.steamgriddb_key.is_empty());
        assert!(matches!(s.picker.as_ref().unwrap().stage, Stage::NeedKey { refused: true }));
    }

    #[test]
    fn back_steps_out_one_level_at_a_time() {
        let mut s = open(KEY);
        let (t, _) = asked(&mut s);
        s.grid_reply(t, Reply::Matches((0..20).map(found).collect()), 3.0);
        s.input(Action::JumpNext, 3.0);
        s.input(Action::Activate, 3.0);
        let (t, _) = asked(&mut s);
        s.grid_reply(t, Reply::Pictures(found(19), pics(3)), 4.0);
        s.input(Action::Back, 5.0);
        assert!(matches!(s.picker.as_ref().unwrap().stage, Stage::Matches(_)));
        assert_eq!(s.picker.as_ref().unwrap().sel, 19);
        s.input(Action::Back, 6.0);
        assert!(s.picker.is_none() && s.shelf().is_some());
    }

    #[test]
    fn the_grid_keeps_the_choice_in_view() {
        let mut s = open(KEY);
        let (t, _) = asked(&mut s);
        s.grid_reply(t, Reply::Pictures(found(1), pics(24)), 3.0);
        for i in 0..6 {
            s.input(Action::Down, 4.0 + i as f64);
        }
        let p = s.picker.as_ref().unwrap();
        assert_eq!((p.sel, p.scroll.to), (21, 2.0 * Kind::Cover.row_height()));
        for i in 0..6 {
            s.input(Action::Up, 14.0 + i as f64);
        }
        assert_eq!(s.picker.as_ref().unwrap().scroll.to, 0.0);
        s.input(Action::Details, 30.0);
        assert_eq!(asked(&mut s).1, Ask::Pictures(found(1), Kind::Wide));
    }
}
