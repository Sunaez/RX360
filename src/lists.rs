//! Screens made of rows: choosing an app, friends, personalising. Also questions and text boxes.
use crate::{
    anim::{Ease, Tween},
    audio::Sound,
    library::{Game, Source, Swap},
    osk::Osk,
    shelf::{Screen, Which, keep_in_view},
    state::{ACCENTS, Action, Effect, Ref, State, THEMES, TileStyle, YOUTUBE},
};
use std::path::PathBuf;

/// Rows on screen in a plain list.
pub const ROWS: usize = 10;
/// Friends side by side, and rows of them on screen.
pub const FRIENDS: (usize, usize) = (3, 5);

pub struct List {
    pub sel: usize,
    /// In rows.
    pub scroll: Tween,
    pub opened: f64,
}

/// What the app that gets chosen is for.
#[derive(Clone, Debug, PartialEq)]
pub enum Purpose {
    AddGame,
    AddApp,
    /// The tile with this id.
    Replace(String),
}

/// What a file is wanted for.
#[derive(Clone, Debug, PartialEq)]
pub enum File {
    Program(Purpose),
    Background,
    GamerPicture,
}

/// Whose key is on the clipboard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Keys {
    SteamGridDb,
    Steam,
}

#[derive(Clone, Debug, PartialEq)]
pub enum EntryFor {
    Rename { app: bool, target: String },
    Gamertag,
}

/// A text box with the on-screen keyboard under it.
pub struct Entry {
    pub what: EntryFor,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Nothing,
    Update,
    OpenYoutube,
    SkipUpdate,
    Remove { app: bool, target: String },
}

pub struct Question {
    pub title: String,
    pub text: String,
    pub answers: Vec<(&'static str, Answer)>,
    pub sel: usize,
    pub opened: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    Background,
    Picture,
    Dim,
    Accent,
    Style,
    Brands,
    Clock,
    Gamertag,
    GamerPicture,
    Reset,
}

pub const LOOKS: [Look; 10] =
    [Look::Background, Look::Picture, Look::Dim, Look::Accent, Look::Style, Look::Brands, Look::Clock, Look::Gamertag, Look::GamerPicture, Look::Reset];

const STYLES: [(&str, TileStyle); 3] = [("Gradient", TileStyle::Gradient), ("Flat", TileStyle::Flat), ("Glass", TileStyle::Glass)];

pub struct Choice {
    pub label: String,
    pub note: &'static str,
    pub icon: Option<String>,
    pub what: Pick,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    Browse,
    PutBack,
    App(Ref),
}

fn step<T: PartialEq>(all: &[T], now: &T, forward: bool) -> usize {
    let n = all.len();
    let i = all.iter().position(|x| x == now).unwrap_or(0);
    if forward { (i + 1) % n } else { (i + n - 1) % n }
}

/// A target in lower case, for telling whether two are the same program.
fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

impl State {
    fn list(&mut self) -> Option<&mut List> {
        match self.screens.last_mut()? {
            Screen::Chooser(_, l) | Screen::Friends(l) | Screen::Personalise(l) => Some(l),
            _ => None,
        }
    }

    pub(crate) fn open_chooser(&mut self, p: Purpose, now: f64) {
        self.push_screen(Screen::Chooser(p, List { sel: 0, scroll: Tween::fixed(0.0), opened: now }), now);
    }

    pub(crate) fn open_personalise(&mut self, now: f64) {
        self.push_screen(Screen::Personalise(List { sel: 0, scroll: Tween::fixed(0.0), opened: now }), now);
    }

    pub(crate) fn open_friends(&mut self, now: f64) {
        self.push_screen(Screen::Friends(List { sel: 0, scroll: Tween::fixed(0.0), opened: now }), now);
        self.look_for_friends(now);
    }

    /// The label of a tile as the layout has it, whatever is in its place now.
    pub fn tile_label(&self, id: &str) -> &str {
        self.layout.tabs.iter().flat_map(|t| &t.tiles).find(|t| t.id == id).map_or("", |t| &t.label)
    }

    pub fn choices(&self, p: &Purpose) -> Vec<Choice> {
        let mut v = vec![Choice { label: "Browse for a program".into(), note: "", icon: Some("icon:folder".into()), what: Pick::Browse }];
        if let Purpose::Replace(id) = p
            && self.book.tiles.contains_key(id)
        {
            v.insert(0, Choice { label: format!("Put {} back", self.tile_label(id)), note: "", icon: Some("icon:refresh".into()), what: Pick::PutBack });
        }
        // Websites and what is already in the list make no sense as a game or app to add.
        let fits = |g: &Game| match p {
            Purpose::AddGame => matches!(g.source, Source::Desktop | Source::Store) && !self.games.iter().any(|h| same(&h.target, &g.target)),
            Purpose::AddApp => false,
            Purpose::Replace(_) => true,
        };
        v.extend(self.apps.iter().enumerate().filter(|(_, g)| fits(g) && !self.is_hidden(g)).map(|(i, g)| Choice {
            label: g.title.clone(),
            note: crate::shelf::source_name(g),
            icon: g.icon.as_ref().map(|p| p.to_string_lossy().into_owned()),
            what: Pick::App(Ref { app: true, i }),
        }));
        v
    }

    fn list_len(&self) -> usize {
        match self.screens.last() {
            Some(Screen::Chooser(p, _)) => self.choices(p).len(),
            Some(Screen::Friends(_)) => self.friends.online.len(),
            Some(Screen::Personalise(_)) => LOOKS.len(),
            _ => 0,
        }
    }

    pub(crate) fn list_select(&mut self, i: usize, scroll: bool, now: f64) {
        let len = self.list_len();
        let (cols, rows) = if matches!(self.screens.last(), Some(Screen::Friends(_))) { FRIENDS } else { (1, ROWS) };
        let Some(l) = self.list().filter(|l| i < len && i != l.sel) else { return };
        l.sel = i;
        if scroll {
            let to = keep_in_view(l.scroll.to as usize, i / cols, rows) as f64;
            if to != l.scroll.to {
                l.scroll = l.scroll.retarget(to, now, 0.160, Ease::CubicOut);
            }
        }
        self.play(Sound::Focus);
    }

    pub(crate) fn list_input(&mut self, a: Action, now: f64) {
        let len = self.list_len();
        let Some(sel) = self.list().map(|l| l.sel) else { return };
        let friends = matches!(self.screens.last(), Some(Screen::Friends(_)));
        let looks = matches!(self.screens.last(), Some(Screen::Personalise(_)));
        let cols = if friends { FRIENDS.0 } else { 1 };
        let last = len.saturating_sub(1);
        match a {
            Action::Up if sel >= cols => self.list_select(sel - cols, true, now),
            // From above a short last row, go to its end.
            Action::Down if sel / cols < last / cols => self.list_select((sel + cols).min(last), true, now),
            Action::Left if friends => self.list_select(sel.saturating_sub(1), true, now),
            Action::Right if friends => self.list_select(sel + 1, true, now),
            Action::Left | Action::Right if looks => self.change_look(LOOKS[sel], a == Action::Right, now),
            Action::PrevTab => self.list_select(sel.saturating_sub(cols * 5), true, now),
            Action::NextTab => self.list_select((sel + cols * 5).min(last), true, now),
            Action::JumpBack => self.list_select(0, true, now),
            Action::JumpNext => self.list_select(last, true, now),
            Action::Back => {
                self.play(Sound::Back);
                self.pop_screen(now);
            }
            Action::Activate if looks => self.use_look(LOOKS[sel], now),
            Action::Activate if !friends => self.choose(sel, now),
            _ if friends => self.friends_input(a, sel, now),
            _ => {}
        }
    }

    fn choose(&mut self, sel: usize, now: f64) {
        let Some(Screen::Chooser(p, _)) = self.screens.last() else { return };
        let p = p.clone();
        let Some(c) = self.choices(&p).into_iter().nth(sel) else { return };
        self.play(Sound::Select);
        match c.what {
            Pick::Browse => self.fx.push(Effect::Choose(File::Program(p))),
            Pick::PutBack => {
                if let Purpose::Replace(id) = &p {
                    self.book.tiles.remove(id);
                }
                self.book_changed();
                self.leave_screens(now);
            }
            Pick::App(r) => {
                let g = self.item(r).clone();
                self.chosen(p, g, now);
            }
        }
    }

    /// An app was chosen from the list, or a program was found by browsing.
    pub fn chosen(&mut self, p: Purpose, g: Game, now: f64) {
        match p {
            Purpose::AddGame | Purpose::AddApp => {
                let app = p == Purpose::AddApp;
                let list = if app { &self.apps } else { &self.games };
                if list.iter().any(|h| same(&h.target, &g.target)) {
                    return self.say(format!("{} is already there", g.title), now);
                }
                self.say(format!("{} is in {}", g.title, if app { "My Apps" } else { "My Games" }), now);
                self.fx.push(Effect::AddOwn { app, game: Box::new(g.clone()) });
                // Seen at once; the search that follows fills in its artwork.
                let g = Game { source: Source::Own, last_played: 0, ..g };
                // It is the one selected on the shelf behind, ready to be opened or pinned.
                let which = if app { Which::Apps } else { Which::Games };
                self.kept.insert(which, g.target.clone());
                for v in &mut self.screens {
                    if let Screen::Shelf(v) = v && v.which == which {
                        v.bar = None;
                    }
                }
                if app { self.apps.push(g) } else { self.games.push(g) }
                crate::library::sort(if app { &mut self.apps } else { &mut self.games });
                self.refresh();
                if matches!(self.screens.last(), Some(Screen::Chooser(..))) {
                    self.pop_screen(now);
                }
            }
            Purpose::Replace(id) => {
                let old = self.tile_label(&id).to_string();
                self.say(format!("{} is in place of {old}", g.title), now);
                // Choosing the tile's own app is the same as putting it back.
                let own = self.layout.tabs.iter().flat_map(|t| &t.tiles).any(|t| {
                    t.id == id && (matches!(&t.action, crate::state::TileAction::Open(u) if *u == g.target) || g.target == YOUTUBE && t.action == crate::state::TileAction::Youtube)
                });
                if own {
                    self.book.tiles.remove(&id);
                } else {
                    self.book.tiles.insert(id, Swap { label: g.title, target: g.target, args: g.args, icon: g.icon });
                }
                self.book_changed();
                self.leave_screens(now);
            }
        }
    }

    pub(crate) fn ask_remove(&mut self, r: Ref, now: f64) {
        let g = self.item(r);
        self.question = Some(Question {
            title: format!("Remove {}?", g.title),
            text: "It is only taken off this list. Nothing on your PC is deleted.".into(),
            answers: vec![("Remove", Answer::Remove { app: r.app, target: g.target.clone() }), ("Keep it", Answer::Nothing)],
            sel: 1,
            opened: now,
        });
    }

    pub(crate) fn question_select(&mut self, i: usize) {
        if let Some(q) = &mut self.question
            && i < q.answers.len()
            && i != q.sel
        {
            q.sel = i;
            self.play(Sound::Focus);
        }
    }

    pub(crate) fn question_input(&mut self, a: Action, now: f64) {
        let Some(q) = &self.question else { return };
        match a {
            Action::Up | Action::Left => self.question_select(q.sel.saturating_sub(1)),
            Action::Down | Action::Right => self.question_select(q.sel + 1),
            Action::Back => {
                self.question = None;
                self.play(Sound::Back);
            }
            Action::Activate => {
                let what = q.answers[q.sel].1.clone();
                self.question = None;
                self.play(Sound::Select);
                match what {
                    Answer::Nothing => {}
                    Answer::Update => self.install_youtube(now),
                    Answer::OpenYoutube => self.open_youtube(now),
                    Answer::SkipUpdate => {
                        self.settings.tube_skip = self.tube.latest.clone().unwrap_or_default();
                        self.fx.push(Effect::SaveSettings);
                        self.open_youtube(now);
                    }
                    Answer::Remove { app, target } => {
                        let list = if app { &mut self.apps } else { &mut self.games };
                        list.retain(|g| g.target != target || g.source != Source::Own);
                        self.book.pins.retain(|t| *t != target);
                        self.book.hidden.retain(|t| *t != target);
                        self.book_changed();
                        self.fx.push(Effect::RemoveOwn { app, target });
                        if matches!(self.screens.last(), Some(Screen::Details(_))) {
                            self.pop_screen(now);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    pub(crate) fn open_entry(&mut self, what: EntryFor, text: String, now: f64) {
        self.entry = Some(Entry { what, text });
        self.osk = Some(Osk { row: 1, opened: now, ..Default::default() });
    }

    pub(crate) fn finish_entry(&mut self, now: f64) {
        let Some(e) = self.entry.take() else { return };
        let text = e.text.trim().to_string();
        self.osk = None;
        self.play(Sound::Select);
        match e.what {
            EntryFor::Gamertag => {
                self.settings.gamertag = text;
                self.fx.push(Effect::SaveSettings);
            }
            EntryFor::Rename { .. } if text.is_empty() => self.say("It needs a name", now),
            EntryFor::Rename { app, target } => {
                let list = if app { &mut self.apps } else { &mut self.games };
                let mut old = String::new();
                for g in list.iter_mut().filter(|g| g.target == target) {
                    old = std::mem::replace(&mut g.title, text.clone());
                }
                crate::library::sort(list);
                self.refresh();
                self.fx.push(Effect::RenameOwn { app, target, old, title: text });
            }
        }
    }

    /// Every background to choose from: its key in the settings, and its name.
    fn backgrounds() -> Vec<(String, &'static str)> {
        let own = [("picture".to_string(), "My picture"), ("game".to_string(), "Last game played")];
        THEMES.iter().map(|t| (t.0.to_lowercase(), t.0)).chain(own).collect()
    }

    pub fn look(&self, l: Look) -> (&'static str, String) {
        let s = &self.settings;
        let on = |b: bool| if b { "On" } else { "Off" }.to_string();
        match l {
            Look::Background => {
                let name = Self::backgrounds().into_iter().find(|b| b.0 == s.background).map_or(THEMES[0].0, |b| b.1);
                ("Background", name.into())
            }
            Look::Picture => ("Choose my picture", String::new()),
            Look::Dim => ("Darken pictures", format!("{}%", s.background_dim)),
            Look::Accent => ("Tile colour", self.accent_index().map_or("Custom", |i| ACCENTS[i].0).into()),
            Look::Style => ("Tile style", STYLES.iter().find(|x| x.1 == s.tile_style).unwrap().0.into()),
            Look::Brands => ("Apps in their own colours", on(s.brand_colours)),
            Look::Clock => ("Clock", on(s.show_clock)),
            Look::Gamertag => ("Gamertag", self.gamertag()),
            Look::GamerPicture => ("Choose gamer picture", String::new()),
            Look::Reset => ("Back to the original look", String::new()),
        }
    }

    fn change_look(&mut self, l: Look, forward: bool, _now: f64) {
        let s = &mut self.settings;
        match l {
            Look::Background => {
                let all = Self::backgrounds();
                let keys: Vec<&String> = all.iter().map(|b| &b.0).collect();
                s.background = keys[step(&keys, &&s.background, forward)].clone();
            }
            Look::Dim => {
                let all = [0, 20, 40, 60, 80];
                s.background_dim = all[step(&all, &s.background_dim, forward)];
            }
            Look::Accent => {
                let all = ACCENTS.map(|a| a.1);
                s.accent = all[step(&all, &s.accent, forward)];
            }
            Look::Style => {
                let all = STYLES.map(|x| x.1);
                s.tile_style = all[step(&all, &s.tile_style, forward)];
            }
            Look::Brands => s.brand_colours = !s.brand_colours,
            Look::Clock => s.show_clock = !s.show_clock,
            Look::Picture | Look::Gamertag | Look::GamerPicture | Look::Reset => return,
        }
        self.play(Sound::Focus);
        self.fx.push(Effect::SaveSettings);
    }

    fn use_look(&mut self, l: Look, now: f64) {
        match l {
            Look::Picture => {
                self.play(Sound::Select);
                self.fx.push(Effect::Choose(File::Background));
            }
            Look::GamerPicture => {
                self.play(Sound::Select);
                self.fx.push(Effect::Choose(File::GamerPicture));
            }
            Look::Gamertag => {
                self.play(Sound::Select);
                let g = self.gamertag();
                self.open_entry(EntryFor::Gamertag, g, now);
            }
            Look::Reset => {
                self.play(Sound::Select);
                let d = crate::state::Settings::default();
                let s = &mut self.settings;
                (s.background, s.background_dim, s.accent) = (THEMES[0].0.to_lowercase(), d.background_dim, d.accent);
                (s.tile_style, s.brand_colours, s.show_clock) = (d.tile_style, d.brand_colours, d.show_clock);
                self.say("The original look is back", now);
                self.fx.push(Effect::SaveSettings);
            }
            _ => self.change_look(l, true, now),
        }
    }

    /// The file behind the dashboard, if it is a picture, and otherwise the colours.
    pub fn backdrop(&self, own: Option<String>) -> Result<String, [[u8; 3]; 3]> {
        let s = &self.settings.background;
        let picture = match s.as_str() {
            "" | "picture" => own,
            "game" => self.recent_of(false, 0).and_then(|r| {
                let g = self.item(r);
                g.hero.as_ref().or(g.wide.as_ref()).map(|p: &PathBuf| p.to_string_lossy().into_owned())
            }),
            _ => None,
        };
        picture.ok_or_else(|| THEMES.iter().find(|t| t.0.eq_ignore_ascii_case(s)).unwrap_or(&THEMES[0]).1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::{app, games, opened, state};

    fn select(s: &mut State, label: &str, now: f64) {
        let Some(Screen::Chooser(p, _)) = s.screens.last() else { panic!("no list") };
        let i = s.choices(p).iter().position(|c| c.label == label).unwrap_or_else(|| panic!("no {label}"));
        s.list_select(i, true, now);
        s.input(Action::Activate, now);
    }
    /// Focus a tile by its id.
    fn go(s: &mut State, id: &str, now: f64) {
        let t = s.layout.tabs.iter().position(|t| t.tiles.iter().any(|t| t.id == id)).unwrap();
        let n = s.layout.tabs[t].tiles.iter().position(|t| t.id == id).unwrap();
        s.go_tab(t, now);
        s.set_focus(n, now);
    }

    #[test]
    fn a_music_tile_can_be_any_app_and_be_put_back() {
        let mut s = state();
        s.set_apps(vec![app("Foobar", 0)]);
        go(&mut s, "music.tidal", 1.0);
        s.input(Action::Details, 2.0);
        let Some(Screen::Details(d)) = s.screens.last() else { panic!() };
        let n = s.details_rows(d).iter().position(|r| r.0 == "Use Another App Here").unwrap();
        for _ in 0..n {
            s.input(Action::Down, 2.0);
        }
        s.input(Action::Activate, 2.0);
        select(&mut s, "Foobar", 3.0);
        assert!(s.screens.is_empty() && s.take_effects().contains(&Effect::SaveBook));
        s.input(Action::Activate, 4.0);
        assert_eq!(opened(&mut s), ["Foobar.exe"]);
        s.input(Action::Details, 5.0);
        let Some(Screen::Details(d)) = s.screens.last() else { panic!() };
        let n = s.details_rows(d).iter().position(|r| r.0 == "Put Tidal Back").unwrap();
        for _ in 0..n {
            s.input(Action::Down, 5.0);
        }
        s.input(Action::Activate, 5.0);
        s.input(Action::Activate, 6.0);
        assert_eq!(opened(&mut s), ["https://listen.tidal.com"]);
    }

    #[test]
    fn a_replaced_tile_works_even_if_its_app_is_gone() {
        let mut s = state();
        s.set_apps(vec![app("Foobar", 0)]);
        s.chosen(Purpose::Replace("music.tidal".into()), app("Foobar", 0), 1.0);
        s.set_apps(vec![]);
        go(&mut s, "music.tidal", 2.0);
        s.input(Action::Details, 2.0);
        select(&mut s, "Put Tidal back", 3.0);
        assert!(s.book.tiles.is_empty());
    }

    #[test]
    fn a_program_can_be_added_renamed_and_removed() {
        let mut s = state();
        s.set_games(games(1));
        s.input(Action::Search, 1.0);
        s.open_chooser(Purpose::AddGame, 1.0);
        s.take_effects();
        s.input(Action::Activate, 2.0);
        assert!(s.take_effects().contains(&Effect::Choose(File::Program(Purpose::AddGame))));
        let g = Game { source: Source::Own, ..app("doom", 0) };
        s.chosen(Purpose::AddGame, g.clone(), 3.0);
        assert!(s.take_effects().contains(&Effect::AddOwn { app: false, game: Box::new(g.clone()) }));
        assert!(s.shelf().is_some_and(|v| v.view.len() == 2), "back on the shelf, with it there");
        assert!(s.shelf().is_some_and(|v| v.bar.is_none() && s.item(v.view[v.sel]).target == "doom.exe"), "and selected");
        s.chosen(Purpose::AddGame, g, 3.5);
        assert_eq!(s.games.len(), 2, "only once");
        let r = s.find("doom.exe").unwrap();
        s.open_details(r, None, 4.0);
        s.open_entry(EntryFor::Rename { app: false, target: "doom.exe".into() }, "doom".into(), 4.0);
        s.type_char('!');
        s.take_effects();
        s.input(Action::Options, 5.0);
        assert!(s.take_effects().contains(&Effect::RenameOwn { app: false, target: "doom.exe".into(), old: "doom".into(), title: "doom!".into() }));
        s.ask_remove(s.find("doom.exe").unwrap(), 6.0);
        s.input(Action::Activate, 6.0);
        assert_eq!(s.games.len(), 2, "keeping it is the first choice");
        s.ask_remove(s.find("doom.exe").unwrap(), 7.0);
        s.input(Action::Up, 7.0);
        s.input(Action::Activate, 7.0);
        assert!(s.games.len() == 1 && s.take_effects().contains(&Effect::RemoveOwn { app: false, target: "doom.exe".into() }));
        assert!(matches!(s.screens.last(), Some(Screen::Shelf(_))));
    }

    #[test]
    fn the_look_changes_at_once_and_can_be_reset() {
        let mut s = state();
        go(&mut s, "settings.personalise", 1.0);
        s.input(Action::Activate, 1.0);
        assert_eq!(s.backdrop(None), Err(THEMES[0].1));
        assert_eq!(s.backdrop(Some("mine.png".into())), Ok("mine.png".into()), "a picture from before 0.5 still shows");
        s.input(Action::Right, 2.0);
        assert_eq!(s.backdrop(Some("mine.png".into())), Err(THEMES[1].1));
        s.input(Action::Left, 3.0);
        s.input(Action::Left, 3.0);
        assert_eq!(s.look(Look::Background).1, "Last game played");
        let mut g = games(2);
        g[1].wide = Some("wide.jpg".into());
        s.set_games(g);
        assert_eq!(s.backdrop(None), Ok("wide.jpg".into()));
        for l in [Look::Accent, Look::Style, Look::Brands, Look::Clock, Look::Dim] {
            let before = s.look(l).1;
            s.change_look(l, true, 4.0);
            assert_ne!(s.look(l).1, before);
        }
        s.input(Action::JumpNext, 5.0);
        s.input(Action::Activate, 5.0);
        let d = crate::state::Settings::default();
        assert_eq!((s.settings.accent, s.settings.tile_style, s.settings.show_clock, s.settings.brand_colours), (d.accent, d.tile_style, true, true));
        assert_eq!(s.backdrop(None), Err(THEMES[0].1));
    }
}
