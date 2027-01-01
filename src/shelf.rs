//! My Games, My Apps and My Pins: a row of covers with menus above it, and the details of one of them.
use crate::{
    anim::{Ease, Tween},
    audio::Sound,
    library::{Game, Source},
    lists::{EntryFor, List, Purpose},
    picker::Kind,
    settings::Page,
    state::{Action, Effect, Hit, Ref, Sort, State, View, What, YOUTUBE},
    t,
};
use std::{cmp::Reverse, collections::HashMap};

pub const STRIP_X: f64 = 75.0;
const STRIP_W: f64 = 1280.0 - 2.0 * STRIP_X;
/// A cover in a row: where the row is, how big one is, and the space between two.
const COVER: ([f64; 3], f64) = ([174.0, 188.0, 306.0], 8.0);
/// The same in a grid.
const CELL: ([f64; 3], f64) = ([166.0, (STRIP_W - 80.0) / 9.0, 184.0], 10.0);
/// Covers side by side in a grid.
pub const COLUMNS: usize = 9;
/// How much of a grid is seen at once. Under it is the name of the selected one.
pub const GRID_H: f64 = 430.0;
/// Rows of an open menu that fit on the screen.
pub const MENU_ROWS: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Which {
    Games,
    Apps,
    Pins,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Show {
    #[default]
    All,
    From(Source),
    Genre(String),
    Pinned,
    Games,
    Apps,
    Hidden,
}

#[derive(Clone)]
pub struct Shelf {
    pub which: Which,
    pub grid: bool,
    /// What is on it, in order.
    pub view: Vec<Ref>,
    pub sel: usize,
    pub scroll: Tween,
    /// Cover scales that are not at rest.
    pub scales: HashMap<usize, Tween>,
    /// The button above the covers that has the focus.
    pub bar: Option<usize>,
    pub menu: Option<Menu>,
    pub opened: f64,
}

#[derive(Clone)]
pub struct Menu {
    pub of: Drop,
    pub sel: usize,
    /// First row shown, when there are more than fit.
    pub top: usize,
    pub opened: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drop {
    Sort,
    Show,
    View,
    Add,
    /// Look for something by its name.
    Find,
}

#[derive(Clone)]
pub struct Details {
    pub target: String,
    /// The dashboard tile this was opened from, if another app can take its place.
    pub tile: Option<String>,
    /// It was playing when this was opened, so the buttons for that are here.
    pub music: bool,
    pub sel: usize,
    pub opened: f64,
}

/// Where the Microsoft Store has the apps of websites that the dashboard opens otherwise.
const IN_STORE: [(&str, &str); 2] = [("https://open.spotify.com", "9NCBCSZSJRSB"), ("https://music.apple.com", "9PFHDD62MXS1")];

#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    Launch,
    /// Close it, or open it once more, while it is open.
    Close,
    Again,
    /// Take it out of what was opened recently.
    Forget,
    Pin,
    Artwork,
    Open(&'static str),
    Achievements,
    /// The choices for an Xbox 360 game.
    XboxSettings,
    Ps2Settings,
    Ps3Settings,
    Update,
    Media(crate::guide::MediaKey),
    /// Its page in the Microsoft Store.
    GetApp(&'static str),
    Rename,
    ShowFile,
    Hide,
    Remove,
    Swap,
    SwapBack,
}

#[derive(Clone)]
pub enum Screen {
    Shelf(Shelf),
    Details(Details),
    Chooser(Purpose, List),
    Friends(List),
    /// One Steam game's.
    Achievements(List),
    /// All Steam games, with the progress in each.
    AllAchievements(List),
    Settings(Page, List),
    /// All the folders of gamer pictures, or one of them.
    Gamer(Option<usize>, List),
    /// Who is using the dashboard.
    People(List),
}

/// How far along a list to start so that a row stays in view.
pub fn keep_in_view(top: usize, sel: usize, rows: usize) -> usize {
    top.min(sel).max((sel + 1).saturating_sub(rows))
}

impl Shelf {
    /// Where a cover is before any scrolling.
    pub fn place(&self, i: usize) -> [f64; 4] {
        if self.grid {
            let ([y, w, h], gap) = CELL;
            [STRIP_X + (i % COLUMNS) as f64 * (w + gap), y + (i / COLUMNS) as f64 * (h + gap), w, h]
        } else {
            let ([y, w, h], gap) = COVER;
            [STRIP_X + i as f64 * (w + gap), y, w, h]
        }
    }

    /// Where it is now.
    pub fn at(&self, i: usize, now: f64) -> [f64; 4] {
        let ([x, y, w, h], by) = (self.place(i), self.scroll.at(now));
        if self.grid { [x, y - by, w, h] } else { [x - by, y, w, h] }
    }

    /// The covers between two distances from where the shelf starts, along the way it scrolls.
    pub fn between(&self, from: f64, to: f64) -> std::ops::Range<usize> {
        let ([_, w, h], gap) = if self.grid { CELL } else { COVER };
        let (step, n) = if self.grid { (h + gap, COLUMNS) } else { (w + gap, 1) };
        let line = |d: f64| (d / step).max(0.0);
        let end = (line(to).ceil() as usize * n).min(self.view.len());
        (line(from).floor() as usize * n).min(end)..end
    }

    /// Keep the selected cover near the middle.
    fn scroll_for(&self, i: usize) -> f64 {
        let last = self.place(self.view.len().saturating_sub(1));
        let ([x, y, w, h], first) = (self.place(i), self.place(0));
        let (at, size, end, seen) = if self.grid { (y - first[1], h, last[1] - first[1], GRID_H) } else { (x - first[0], w, last[0] - first[0], STRIP_W) };
        (at - (seen - size) / 2.0).clamp(0.0, (end + size - seen).max(0.0))
    }

    fn raise(&mut self, i: usize, to: f64, now: f64) {
        let from = self.scales.get(&i).copied().unwrap_or(Tween::fixed(1.0));
        self.scales.insert(i, from.retarget(to, now, 0.150, Ease::CubicOut));
    }

    pub fn drops(&self) -> &'static [Drop] {
        if self.which == Which::Pins { &[Drop::Sort, Drop::Show, Drop::View, Drop::Find] } else { &[Drop::Sort, Drop::Show, Drop::View, Drop::Add, Drop::Find] }
    }
}

impl State {
    pub fn shelf(&self) -> Option<&Shelf> {
        self.screens.iter().rev().find_map(|s| if let Screen::Shelf(s) = s { Some(s) } else { None })
    }

    fn shelf_mut(&mut self) -> Option<&mut Shelf> {
        self.screens.iter_mut().rev().find_map(|s| if let Screen::Shelf(s) = s { Some(s) } else { None })
    }

    /// Put a screen in front of everything else.
    pub(crate) fn push_screen(&mut self, s: Screen, now: f64) {
        if self.screens.is_empty() {
            self.screens_anim = self.screens_anim.retarget(1.0, now, 0.230, Ease::CubicOut);
        }
        self.leaving = None;
        self.screens.push(s);
    }

    pub(crate) fn pop_screen(&mut self, now: f64) {
        let old = self.screens.pop();
        if self.screens.is_empty() {
            self.leaving = old;
            self.screens_anim = self.screens_anim.retarget(0.0, now, 0.160, Ease::SineOut);
        }
    }

    /// Back to the dashboard, however many screens are open.
    pub(crate) fn leave_screens(&mut self, now: f64) {
        (self.picker, self.entry, self.osk, self.question) = (None, None, None, None);
        self.screens.truncate(1);
        self.pop_screen(now);
    }

    /// A shelf as it looks when it opens.
    pub(crate) fn a_shelf(&self, which: Which, now: f64) -> Shelf {
        let view = self.view_of(which);
        // Where it was left last time.
        let sel = self.kept.get(&which).and_then(|k| view.iter().position(|&r| self.item(r).target == *k)).unwrap_or(0);
        let grid = self.layout_of(which) == View::Grid;
        let mut s = Shelf { which, grid, view, sel, scroll: Tween::fixed(0.0), scales: HashMap::new(), bar: None, menu: None, opened: now };
        if s.view.is_empty() {
            s.bar = self.way_out(&s);
        } else {
            s.scales.insert(sel, Tween::fixed(1.07));
            s.scroll = Tween::fixed(s.scroll_for(sel));
        }
        s
    }

    pub(crate) fn open_shelf(&mut self, which: Which, now: f64) {
        self.leave_screens(now);
        self.finds.remove(&which);
        if which == Which::Games {
            self.look_for_shelf_achievements(now);
        }
        self.push_screen(Screen::Shelf(self.a_shelf(which, now)), now);
    }

    /// The button that helps when there is nothing on a shelf: the one that changes what is looked for or
    /// shown, or else the one that adds something.
    fn way_out(&self, s: &Shelf) -> Option<usize> {
        let of = if self.finds.contains_key(&s.which) {
            Drop::Find
        } else if self.show_of(s.which) != Show::All || s.which == Which::Pins {
            Drop::Show
        } else {
            Drop::Add
        };
        s.drops().iter().position(|d| *d == of)
    }

    /// Only show what has all of these words in its name. Without any, everything is back.
    pub(crate) fn find_on_shelf(&mut self, which: Which, text: &str, now: f64) {
        let words = crate::art::plain(text);
        if words.is_empty() {
            // The one that was found stays selected.
            if let Some(r) = self.shelf().and_then(|s| s.view.get(s.sel).copied()) {
                self.kept.insert(which, self.item(r).target.clone());
            }
            self.finds.remove(&which);
        } else {
            self.finds.insert(which, text.trim().into());
            self.kept.remove(&which);
            self.shelf_mut().into_iter().for_each(|s| s.sel = 0);
        }
        self.refresh_shelves();
        // On to what was found.
        if self.shelf().is_some_and(|s| !s.view.is_empty() && s.bar.is_some()) {
            let sel = self.shelf().map_or(0, |s| s.sel);
            self.select_cover(sel, true, now);
        }
    }

    pub fn sort_of(&self, w: Which) -> Sort {
        match w {
            Which::Games => self.settings.sort_games,
            Which::Apps => self.settings.sort_apps,
            Which::Pins => self.settings.sort_pins,
        }
    }

    pub fn layout_of(&self, w: Which) -> View {
        match w {
            Which::Games => self.settings.view_games,
            Which::Apps => self.settings.view_apps,
            Which::Pins => self.settings.view_pins,
        }
    }

    pub fn show_of(&self, w: Which) -> Show {
        self.shows.get(&w).cloned().unwrap_or_default()
    }

    fn matches(&self, r: Ref, show: &Show) -> bool {
        let g = self.item(r);
        if *show == Show::Hidden {
            return self.is_hidden(g);
        }
        !self.is_hidden(g)
            && match show {
                Show::All | Show::Hidden => true,
                Show::From(s) => g.source == *s,
                Show::Genre(n) => g.info.as_ref().is_some_and(|i| i.genres.contains(n)),
                Show::Pinned => self.book.pins.contains(&g.target),
                Show::Games => !r.app,
                Show::Apps => r.app,
            }
    }

    fn all_of(&self, w: Which) -> Vec<Ref> {
        match w {
            Which::Games => (0..self.games.len()).map(|i| Ref { app: false, i }).collect(),
            Which::Apps => (0..self.apps.len()).map(|i| Ref { app: true, i }).collect(),
            Which::Pins => self.book.pins.iter().filter_map(|t| self.find(t)).collect(),
        }
    }

    /// The lists are kept from A to Z, so only the other orders need sorting.
    fn view_of(&self, w: Which) -> Vec<Ref> {
        let show = self.show_of(w);
        let mut v = self.all_of(w);
        v.retain(|&r| self.matches(r, &show));
        if let Some(find) = self.finds.get(&w) {
            let words = crate::art::plain(find);
            v.retain(|&r| {
                let title = crate::art::plain(&self.item(r).title);
                words.split(' ').all(|w| title.contains(w))
            });
        }
        match (self.sort_of(w), w) {
            (Sort::Recent, _) => v.sort_by_key(|&r| Reverse(self.item(r).last_played)),
            (Sort::Title, Which::Pins) => v.sort_by_cached_key(|&r| self.item(r).title.to_lowercase()),
            (Sort::TitleBack, _) => v.reverse(),
            _ => {}
        }
        v
    }

    /// Something in the lists changed: rebuild what is on the shelves, and stay on the same cover.
    pub(crate) fn refresh_shelves(&mut self) {
        for n in 0..self.screens.len() {
            let Screen::Shelf(s) = &self.screens[n] else { continue };
            let which = s.which;
            let (view, grid) = (self.view_of(which), self.layout_of(which) == View::Grid);
            let Screen::Shelf(s) = &mut self.screens[n] else { continue };
            s.grid = grid;
            // The places in the old view may no longer mean the same, so go by what was noted.
            let keep = self.kept.get(&which).and_then(|k| view.iter().position(|&r| (if r.app { &self.apps[r.i] } else { &self.games[r.i] }).target == *k));
            s.sel = keep.unwrap_or(s.sel.min(view.len().saturating_sub(1)));
            // The first games are here: go to them, as when the shelf opens with them on it.
            if s.view.is_empty() && !view.is_empty() && s.menu.is_none() {
                s.bar = None;
            }
            s.view = view;
            s.scales.clear();
            let Screen::Shelf(s) = &self.screens[n] else { continue };
            let bar = if s.view.is_empty() { s.bar.or(self.way_out(s)) } else { s.bar };
            let Screen::Shelf(s) = &mut self.screens[n] else { continue };
            s.bar = bar;
            if s.view.is_empty() {
                s.menu = None;
            } else if s.bar.is_none() {
                s.scales.insert(s.sel, Tween::fixed(1.07));
            }
            s.scroll = Tween::fixed(s.scroll_for(s.sel));
        }
    }

    pub fn select_cover(&mut self, i: usize, scroll: bool, now: f64) {
        let Some(s) = self.shelf_mut() else { return };
        let from_bar = s.bar.is_some();
        if i >= s.view.len() || (i == s.sel && !from_bar) {
            return;
        }
        s.bar = None;
        let old = s.sel;
        if old != i {
            s.raise(old, 1.0, now);
        }
        s.raise(i, 1.07, now);
        s.sel = i;
        if scroll {
            s.scroll = s.scroll.retarget(s.scroll_for(i), now, 0.230, Ease::CubicOut);
        }
        let (r, w) = (s.view[i], s.which);
        self.kept.insert(w, self.item(r).target.clone());
        self.play(Sound::Focus);
    }

    fn select_drop(&mut self, i: usize, now: f64) {
        let Some(s) = self.shelf_mut() else { return };
        if i < s.drops().len() && s.bar != Some(i) {
            if s.bar.is_none() && !s.view.is_empty() {
                let sel = s.sel;
                s.raise(sel, 1.0, now);
            }
            s.bar = Some(i);
            self.play(Sound::Focus);
        }
    }

    /// The next or previous first letter, or fifteen along when sorted by date.
    fn jump(&self, forward: bool) -> usize {
        let Some(s) = self.shelf() else { return 0 };
        let last = s.view.len().saturating_sub(1);
        if !matches!(self.sort_of(s.which), Sort::Title | Sort::TitleBack) {
            return if forward { (s.sel + 15).min(last) } else { s.sel.saturating_sub(15) };
        }
        let letter = |i: usize| self.item(s.view[i]).title.chars().next().map(|c| if c.is_alphabetic() { c.to_lowercase().next() } else { None });
        let Some(here) = (s.sel < s.view.len()).then(|| letter(s.sel)) else { return 0 };
        if forward {
            return (s.sel..=last).find(|&i| letter(i) != here).unwrap_or(last);
        }
        // Back to the start of this letter, or of the one before if already there.
        let start = |i: usize| (0..=i).rev().take_while(|&j| letter(j) == letter(i)).last().unwrap_or(i);
        let first = start(s.sel);
        if first < s.sel || first == 0 { first } else { start(first - 1) }
    }

    pub fn drop_label(&self, w: Which, d: Drop) -> (&'static str, String) {
        match d {
            Drop::Find => ("Search", self.finds.get(&w).cloned().unwrap_or_default()),
            Drop::Add => ("", if w == Which::Games { t!("Add a game") } else { t!("Add an app") }),
            _ => {
                let rows = self.menu_rows(w, d);
                (if d == Drop::Sort { "Sort by" } else if d == Drop::Show { "Show me" } else { "View" }, rows.into_iter().find(|r| r.2).map_or(String::new(), |r| r.0))
            }
        }
    }

    /// Label, count, and whether it is the current choice.
    pub fn menu_rows(&self, w: Which, d: Drop) -> Vec<(String, String, bool)> {
        if d == Drop::Sort {
            let now = self.sort_of(w);
            return sorts(w).iter().map(|&(n, s)| (crate::lang::tr(n).into_owned(), String::new(), s == now)).collect();
        }
        if d == Drop::View {
            let now = self.layout_of(w);
            return VIEWS.iter().map(|&(n, v)| (crate::lang::tr(n).into_owned(), String::new(), v == now)).collect();
        }
        let (now, all) = (self.show_of(w), self.all_of(w));
        self.show_choices(w, &all).into_iter().map(|(n, s)| (n, all.iter().filter(|&&r| self.matches(r, &s)).count().to_string(), s == now)).collect()
    }

    fn show_choices(&self, w: Which, all: &[Ref]) -> Vec<(String, Show)> {
        let any = |s: &Show| all.iter().any(|&r| self.matches(r, s));
        let row = |n: &str, s: Show| (crate::lang::tr(n).into_owned(), s);
        let mut v = match w {
            Which::Games => vec![row("All games", Show::All), row("Steam", Show::From(Source::Steam)), row("Epic Games", Show::From(Source::Epic)), row("GOG", Show::From(Source::Gog)), row("EA app", Show::From(Source::Ea)), row("Xbox 360", Show::From(Source::Xbox)), row("PS2", Show::From(Source::Ps2)), row("PS3", Show::From(Source::Ps3)), row("Added by me", Show::From(Source::Own)), row("My pins", Show::Pinned)],
            Which::Apps => vec![
                row("All apps", Show::All),
                row("On this PC", Show::From(Source::Desktop)),
                row("Microsoft Store", Show::From(Source::Store)),
                row("Websites", Show::From(Source::Web)),
                row("Added by me", Show::From(Source::Own)),
                row("My pins", Show::Pinned),
            ],
            Which::Pins => vec![row("Games and apps", Show::All), row("Games", Show::Games), row("Apps", Show::Apps)],
        };
        let mut genres: Vec<&String> = all.iter().filter_map(|&r| self.item(r).info.as_ref()).flat_map(|i| &i.genres).collect();
        genres.sort();
        genres.dedup();
        if w == Which::Games {
            v.extend(genres.into_iter().map(|g| (g.clone(), Show::Genre(g.clone()))));
        }
        v.push(row("Hidden", Show::Hidden));
        let now = self.show_of(w);
        // Steam stays even when there is nothing from it, so it is clear where games are looked for.
        v.retain(|(_, s)| matches!(s, Show::All | Show::From(Source::Steam)) || *s == now || any(s));
        v
    }

    fn open_menu(&mut self, at: usize, now: f64) {
        let Some(s) = self.shelf() else { return };
        let (w, of) = (s.which, s.drops()[at]);
        self.play(Sound::Select);
        if of == Drop::Add {
            return self.open_chooser(if w == Which::Games { Purpose::AddGame } else { Purpose::AddApp }, now);
        }
        if of == Drop::Find {
            let text = self.finds.get(&w).cloned().unwrap_or_default();
            return self.open_entry(EntryFor::Find(w), text, now);
        }
        let sel = self.menu_rows(w, of).iter().position(|r| r.2).unwrap_or(0);
        let menu = Menu { of, sel, top: keep_in_view(0, sel, MENU_ROWS), opened: now };
        self.shelf_mut().unwrap().menu = Some(menu);
    }

    fn menu_input(&mut self, a: Action) {
        let Some(Shelf { which, menu: Some(m), .. }) = self.shelf() else { return };
        let (which, of, sel) = (*which, m.of, m.sel);
        let len = self.menu_rows(which, of).len();
        match a {
            Action::Up => self.menu_select(sel.saturating_sub(1)),
            Action::Down => self.menu_select((sel + 1).min(len - 1)),
            Action::PrevTab | Action::JumpBack => self.menu_select(sel.saturating_sub(6)),
            Action::NextTab | Action::JumpNext => self.menu_select((sel + 6).min(len - 1)),
            Action::Activate if of == Drop::View => {
                let set = match which {
                    Which::Games => &mut self.settings.view_games,
                    Which::Apps => &mut self.settings.view_apps,
                    Which::Pins => &mut self.settings.view_pins,
                };
                *set = VIEWS[sel].1;
                self.play(Sound::Select);
                self.fx.push(Effect::SaveSettings);
                self.shelf_mut().unwrap().menu = None;
                self.refresh_shelves();
            }
            Action::Activate => {
                if of == Drop::Sort {
                    let to = sorts(which)[sel].1;
                    let set = match which {
                        Which::Games => &mut self.settings.sort_games,
                        Which::Apps => &mut self.settings.sort_apps,
                        Which::Pins => &mut self.settings.sort_pins,
                    };
                    *set = to;
                    self.fx.push(Effect::SaveSettings);
                } else {
                    let all = self.all_of(which);
                    if let Some((_, s)) = self.show_choices(which, &all).into_iter().nth(sel) {
                        self.shows.insert(which, s);
                    }
                }
                self.play(Sound::Select);
                self.kept.remove(&which);
                // The new order is worth seeing from its start.
                if let Some(s) = self.shelf_mut() {
                    (s.menu, s.sel) = (None, 0);
                }
                self.refresh_shelves();
            }
            Action::Back | Action::Left | Action::Right => {
                self.play(Sound::Back);
                self.shelf_mut().unwrap().menu = None;
            }
            _ => {}
        }
    }

    fn menu_select(&mut self, i: usize) {
        if let Some(m) = self.shelf_mut().and_then(|s| s.menu.as_mut()).filter(|m| m.sel != i) {
            m.sel = i;
            m.top = keep_in_view(m.top, i, MENU_ROWS);
            self.play(Sound::Focus);
        }
    }

    fn shelf_input(&mut self, a: Action, now: f64) {
        let Some(s) = self.shelf() else { return };
        if s.menu.is_some() {
            return self.menu_input(a);
        }
        let (sel, last, empty) = (s.sel, s.view.len().saturating_sub(1), s.view.is_empty());
        if a == Action::Back && self.finds.contains_key(&s.which) {
            let w = s.which;
            self.play(Sound::Back);
            return self.find_on_shelf(w, "", now);
        }
        if a == Action::Options {
            if let Some(at) = s.drops().iter().position(|d| *d == Drop::Find) {
                self.open_menu(at, now);
            }
            return;
        }
        if a == Action::Back {
            // Hidden things are looked at once in a while; next time it is the usual ones again.
            let w = s.which;
            if self.show_of(w) == Show::Hidden {
                self.shows.remove(&w);
            }
            self.play(Sound::Back);
            return self.pop_screen(now);
        }
        if let Some(b) = s.bar {
            match a {
                Action::Left => self.select_drop(b.saturating_sub(1), now),
                Action::Right => self.select_drop(b + 1, now),
                // The search box is above the others.
                Action::Up => self.select_drop(s.drops().len() - 1, now),
                Action::Down if !empty => self.select_cover(sel, true, now),
                Action::Activate => self.open_menu(b, now),
                _ => {}
            }
            return;
        }
        let r = s.view.get(sel).copied();
        let grid = s.grid;
        // A few along a row, or the rows that are seen at once.
        let far = if grid { 2 * COLUMNS } else { 5 };
        match a {
            Action::Up if grid && sel >= COLUMNS => self.select_cover(sel - COLUMNS, true, now),
            // From above a short last row, go to its end.
            Action::Down if grid && sel / COLUMNS < last / COLUMNS => self.select_cover((sel + COLUMNS).min(last), true, now),
            Action::Left => self.select_cover(sel.saturating_sub(1), true, now),
            Action::Right => self.select_cover((sel + 1).min(last), true, now),
            Action::Up | Action::Caps => self.select_drop(0, now),
            Action::JumpBack | Action::JumpNext => {
                let to = self.jump(a == Action::JumpNext);
                self.select_cover(to, true, now);
            }
            Action::PrevTab => self.select_cover(sel.saturating_sub(far), true, now),
            Action::NextTab => self.select_cover((sel + far).min(last), true, now),
            Action::Activate | Action::Details | Action::Search => {
                let Some(r) = r else { return };
                self.play(Sound::Select);
                match a {
                    Action::Activate => self.launch(r, now),
                    Action::Details => self.open_details(r, None, now),
                    _ => self.open_picker(r, Kind::Cover, now),
                }
            }
            _ => {}
        }
    }

    pub(crate) fn open_details(&mut self, r: Ref, tile: Option<String>, now: f64) {
        let g = self.item(r);
        let d = Details { target: g.target.clone(), tile, music: self.has_song(g), sel: 0, opened: now };
        if g.hero.is_none() && self.settings.download_artwork && !r.app {
            self.fx.push(Effect::Hero(Box::new(g.clone())));
        }
        self.push_screen(Screen::Details(d), now);
    }

    /// What can be done with a game or app: label, icon, action.
    pub fn details_rows(&self, d: &Details) -> Vec<(String, &'static str, Do)> {
        let Some(r) = self.find(&d.target) else { return vec![] };
        let g = self.item(r);
        let row = |n: &str, i, a| (crate::lang::tr(n).into_owned(), i, a);
        let either = |app: &'static str, game: &'static str| if r.app { app } else { game };
        let mut v = vec![row(either("Open", "Play Now"), "resume", Do::Launch)];
        if g.target == YOUTUBE {
            if self.tube.installed.is_none() && crate::tube::CAN_INSTALL {
                v[0] = row("Get VacuumTube", "down", Do::Launch);
            } else if let Some(n) = self.tube.update() {
                v.push(row(&t!("Get version {}", n), "refresh", Do::Update));
            }
        }
        if self.open_as(&g.target).is_some_and(|o| !o.windows.is_empty()) {
            v[0] = row(either("Switch to It", "Resume"), "resume", Do::Launch);
            v.insert(1, row(either("Close App", "Close Game"), "close", Do::Close));
            if r.app {
                v.insert(2, row("Open a New Window", "plus", Do::Again));
            }
        }
        if d.music {
            use crate::guide::MediaKey::*;
            let on = self.player.song.as_ref().is_some_and(|s| s.playing);
            let rows = [if on { ("Pause", "pause", PlayPause) } else { ("Resume", "resume", PlayPause) }, ("Next Song", "next", Next), ("Previous Song", "previous", Previous)];
            v.splice(1..1, rows.map(|(n, i, k)| row(n, i, Do::Media(k))));
        }
        if let Some((_, id)) = IN_STORE.iter().find(|a| cfg!(any(windows, test)) && g.target == a.0) {
            v.push(row("Get the App", "down", Do::GetApp(id)));
        }
        let pinned = self.book.pins.contains(&g.target);
        v.push(row(if pinned { either("Unpin App", "Unpin Game") } else { either("Pin App", "Pin Game") }, "pin", Do::Pin));
        if d.tile.is_some() {
            v.push(row("Use Another App Here", "swap", Do::Swap));
        }
        if let Some(t) = d.tile.as_ref().filter(|t| self.book.tiles.contains_key(*t)) {
            v.push(row(&t!("Put {} Back", crate::lang::tr(self.tile_label(t))), "refresh", Do::SwapBack));
        }
        v.push(row("Change Artwork", "brush", Do::Artwork));
        if g.source == Source::Steam {
            v.push(row("Store Page", "bag", Do::Open("steam://store/")));
            v.push(row("Achievements", "trophy", Do::Achievements));
            v.push(row("Steam Properties", "gear", Do::Open("steam://gameproperties/")));
        }
        if g.source == Source::Xbox {
            if crate::xbox::library::id_of(&g.target).is_some() {
                v.push(row("Achievements", "trophy", Do::Achievements));
            }
            v.push(row("Xbox 360 Settings", "gear", Do::XboxSettings));
        }
        if g.source == Source::Ps2 {
            v.push(row("PS2 Settings", "gear", Do::Ps2Settings));
        }
        if g.source == Source::Ps3 {
            v.push(row("Achievements", "trophy", Do::Achievements));
            v.push(row("PS3 Settings", "gear", Do::Ps3Settings));
        }
        if g.source == Source::Own {
            v.push(row("Rename", "pencil", Do::Rename));
        }
        if g.place.is_some() {
            v.push(row("Show in Folder", "folder", Do::ShowFile));
        }
        if g.last_played > 0 {
            v.push(row("Remove from Recent", "clock", Do::Forget));
        }
        v.push(row(if self.is_hidden(g) { either("Unhide App", "Unhide Game") } else { either("Hide App", "Hide Game") }, "hide", Do::Hide));
        if g.source == Source::Own {
            v.push(row("Remove", "bin", Do::Remove));
        }
        v
    }

    fn details_input(&mut self, a: Action, now: f64) {
        let Some(Screen::Details(d)) = self.screens.last() else { return };
        let (sel, target, tile) = (d.sel, d.target.clone(), d.tile.clone());
        let mut rows = self.details_rows(d);
        let Some(r) = self.find(&target) else { return self.pop_screen(now) };
        let last = rows.len() - 1;
        match a {
            Action::Up => self.details_select(sel.saturating_sub(1)),
            Action::Down => self.details_select((sel + 1).min(last)),
            Action::JumpBack | Action::PrevTab => self.details_select(0),
            Action::JumpNext | Action::NextTab => self.details_select(last),
            Action::Back | Action::Details => {
                self.play(Sound::Back);
                self.pop_screen(now);
            }
            Action::Search => {
                self.play(Sound::Select);
                self.open_picker(r, Kind::Cover, now);
            }
            Action::Activate => {
                self.play(Sound::Select);
                let g = self.item(r).clone();
                match rows.swap_remove(sel.min(last)).2 {
                    Do::Launch => self.launch(r, now),
                    Do::Again => self.start(r, now),
                    Do::Close => {
                        if let Some(o) = self.open_as(&target).cloned() {
                            self.ask_close(o, now);
                        }
                    }
                    Do::Forget => {
                        self.forget(&target);
                        self.say(t!("{} is no longer under recent", g.title), now);
                    }
                    Do::Update => self.youtube_page(now),
                    Do::Media(k) => self.fx.push(Effect::Media(k)),
                    Do::GetApp(id) => {
                        self.fx.push(Effect::Open { target: format!("ms-windows-store://pdp/?ProductId={id}"), args: String::new(), what: What::Link });
                        self.look_for(&g.title);
                        self.say(t!("Press {} again after installing", g.title), now);
                    }
                    Do::Pin => {
                        let on = toggle(&mut self.book.pins, &target);
                        self.say(if on { t!("{} is in My Pins", g.title) } else { t!("{} is no longer pinned", g.title) }, now);
                        self.book_changed();
                    }
                    Do::Hide => {
                        let on = toggle(&mut self.book.hidden, &target);
                        self.say(match (on, r.app) {
                            (true, true) => "Hidden. Find it under Show me > Hidden in My Apps",
                            (true, false) => "Hidden. Find it under Show me > Hidden in My Games",
                            (false, true) => "Back in My Apps",
                            (false, false) => "Back in My Games",
                        }, now);
                        self.book_changed();
                    }
                    Do::Artwork => self.open_picker(r, Kind::Cover, now),
                    Do::Open(url) => {
                        let id = target.rsplit('/').next().unwrap_or_default();
                        self.fx.push(Effect::Open { target: format!("{url}{id}"), args: String::new(), what: What::Link });
                    }
                    Do::Achievements => {
                        if let Some(of) = crate::achievements::Of::target(&target) {
                            self.open_achievements(of, g.title, now);
                        }
                    }
                    Do::XboxSettings => self.open_xbox_game(target, now),
                    Do::Ps2Settings => self.open_ps2_game(target, now),
                    Do::Ps3Settings => self.open_ps3_game(target, now),
                    Do::Rename => self.open_entry(EntryFor::Rename { app: r.app, target }, g.title, now),
                    Do::ShowFile => self.fx.extend(g.place.map(Effect::ShowFile)),
                    Do::Remove => self.ask_remove(r, now),
                    Do::Swap => {
                        if let Some(t) = tile {
                            self.open_chooser(Purpose::Replace(t), now);
                        }
                    }
                    Do::SwapBack => {
                        if let Some(t) = tile {
                            self.book.tiles.remove(&t);
                            self.book_changed();
                            self.pop_screen(now);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    pub(crate) fn book_changed(&mut self) {
        self.fx.push(Effect::SaveBook);
        self.refresh();
    }

    fn details_select(&mut self, i: usize) {
        if let Some(Screen::Details(d)) = self.screens.last_mut()
            && d.sel != i
        {
            d.sel = i;
            self.play(Sound::Focus);
        }
    }

    pub(crate) fn screen_input(&mut self, a: Action, now: f64) {
        match self.screens.last() {
            Some(Screen::Shelf(_)) => self.shelf_input(a, now),
            Some(Screen::Details(_)) => self.details_input(a, now),
            Some(_) => self.list_input(a, now),
            None => {}
        }
    }

    pub(crate) fn point_screen(&mut self, h: Hit, now: f64) {
        match h {
            Hit::Cover(i) => self.select_cover(i, false, now),
            Hit::Drop(i) => self.select_drop(i, now),
            Hit::MenuRow(i) => self.menu_select(i),
            Hit::Row(i) if self.question.is_some() => self.question_select(i),
            Hit::Row(i) if matches!(self.screens.last(), Some(Screen::Details(_))) => self.details_select(i),
            Hit::Row(i) => self.list_select(i, false, now),
            _ => {}
        }
    }

    pub(crate) fn shelf_tick(&mut self, now: f64) {
        for s in &mut self.screens {
            if let Screen::Shelf(s) = s {
                s.scales.retain(|_, t| !(t.done(now) && t.to == 1.0));
            }
        }
    }

    pub(crate) fn screens_moving(&self, now: f64) -> bool {
        self.screens.last().is_some_and(|s| match s {
            Screen::Shelf(s) => {
                now < s.opened + 0.2 || !s.scroll.done(now) || s.scales.values().any(|t| !t.done(now)) || s.menu.as_ref().is_some_and(|m| now < m.opened + 0.2)
            }
            Screen::Details(d) => now < d.opened + 0.3,
            Screen::Chooser(_, l) | Screen::Friends(l) | Screen::Achievements(l) | Screen::AllAchievements(l) | Screen::Settings(_, l) | Screen::Gamer(_, l) | Screen::People(l) => now < l.opened + 0.2 || !l.scroll.done(now),
        })
    }
}

const VIEWS: [(&str, View); 2] = [("Row", View::Row), ("Grid", View::Grid)];

fn sorts(w: Which) -> &'static [(&'static str, Sort)] {
    match w {
        Which::Pins => &[("Order pinned", Sort::Added), ("A to Z", Sort::Title), ("Recently opened", Sort::Recent)],
        Which::Games => &[("A to Z", Sort::Title), ("Z to A", Sort::TitleBack), ("Recently played", Sort::Recent)],
        Which::Apps => &[("A to Z", Sort::Title), ("Z to A", Sort::TitleBack), ("Recently opened", Sort::Recent)],
    }
}

/// Returns true if it is in the list afterwards.
fn toggle(v: &mut Vec<String>, t: &str) -> bool {
    let before = v.len();
    v.retain(|x| x != t);
    if v.len() < before {
        return false;
    }
    v.push(t.into());
    true
}

/// Where it comes from, for its details.
pub fn source_name(g: &Game) -> &'static str {
    match g.source {
        _ if g.target == YOUTUBE => "VacuumTube",
        Source::Steam => "Steam",
        Source::Store => "Microsoft Store",
        Source::Web => "Website",
        Source::Xbox => "Xbox 360",
        Source::Ps2 => "PS2",
        Source::Ps3 => "PS3",
        Source::Epic => "Epic Games",
        Source::Gog => "GOG",
        Source::Ea => "EA app",
        Source::Own | Source::Desktop => "PC",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::{app, games, opened, state};
    use std::sync::Arc;

    fn titles(s: &State) -> Vec<String> {
        s.shelf().unwrap().view.iter().map(|&r| s.item(r).title.clone()).collect()
    }
    fn title(s: &State) -> String {
        let v = s.shelf().unwrap();
        s.item(v.view[v.sel]).title.clone()
    }
    /// Open one of the menus and choose a row by its label.
    fn choose(s: &mut State, drop: usize, label: &str, now: f64) {
        s.input(Action::Caps, now);
        for _ in 0..drop {
            s.input(Action::Right, now);
        }
        s.input(Action::Activate, now);
        let (w, m) = (s.shelf().unwrap().which, s.shelf().unwrap().menu.as_ref().expect("an open menu").of);
        let i = s.menu_rows(w, m).iter().position(|r| r.0 == label).unwrap_or_else(|| panic!("no {label}"));
        for _ in 0..20 {
            s.input(Action::Up, now);
        }
        for _ in 0..i {
            s.input(Action::Down, now);
        }
        s.input(Action::Activate, now);
        s.input(Action::Down, now);
    }
    /// Choose an action in the details.
    fn press(s: &mut State, label: &str, now: f64) {
        let Some(Screen::Details(d)) = s.screens.last() else { panic!("no details") };
        let i = s.details_rows(d).iter().position(|r| r.0 == label).unwrap_or_else(|| panic!("no {label}"));
        s.input(Action::JumpBack, now);
        for _ in 0..i {
            s.input(Action::Down, now);
        }
        s.input(Action::Activate, now);
    }
    fn mixed() -> State {
        let mut s = state();
        let mut g = games(7);
        for (i, (g, t)) in g.iter_mut().zip(["Alpha", "Ant", "Bee", "2048", "Cat", "7 Days", "Cow"]).enumerate() {
            g.title = t.into();
            g.info = Some(Arc::new(crate::library::Info { genres: vec![["Racing", "Puzzle"][i % 2].into()], ..Default::default() }));
        }
        g[5].source = Source::Own;
        s.set_games(g);
        s
    }

    #[test]
    fn sorting_is_a_menu_and_is_remembered() {
        let mut s = mixed();
        s.input(Action::Search, 1.0); // Y
        assert_eq!(titles(&s), ["2048", "7 Days", "Alpha", "Ant", "Bee", "Cat", "Cow"]);
        choose(&mut s, 0, "Recently played", 2.0);
        assert_eq!(titles(&s), ["Cow", "7 Days", "Cat", "2048", "Bee", "Ant", "Alpha"]);
        assert!(s.take_effects().contains(&Effect::SaveSettings));
        choose(&mut s, 0, "Z to A", 3.0);
        assert_eq!((titles(&s)[0].as_str(), title(&s).as_str()), ("Cow", "Cow"));
        s.input(Action::Back, 4.0);
        s.input(Action::Search, 5.0);
        assert_eq!(titles(&s)[0], "Cow");
    }

    #[test]
    fn shows_one_genre_or_place() {
        let mut s = mixed();
        s.input(Action::Search, 1.0);
        let labels: Vec<String> = s.menu_rows(Which::Games, Drop::Show).into_iter().map(|r| format!("{} {}", r.0, r.1)).collect();
        assert_eq!(labels, ["All games 7", "Steam 6", "Added by me 1", "Puzzle 3", "Racing 4"]);
        choose(&mut s, 1, "Puzzle", 2.0);
        assert_eq!(titles(&s), ["2048", "7 Days", "Ant"]);
        choose(&mut s, 1, "Steam", 3.0);
        assert_eq!(titles(&s).len(), 6);
        assert_eq!(s.drop_label(Which::Games, Drop::Show), ("Show me", "Steam".into()));
    }

    #[test]
    fn triggers_jump_by_letter() {
        let mut s = mixed();
        s.input(Action::Search, 1.0);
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
    }

    #[test]
    fn details_can_play_pin_and_hide() {
        let mut s = state();
        s.set_games(games(5));
        s.input(Action::Search, 1.0);
        s.input(Action::Right, 1.0);
        s.take_effects();
        s.input(Action::Details, 2.0); // X
        assert!(s.take_effects().iter().any(|e| matches!(e, Effect::Hero(g) if g.title == "G001")), "looks for a background");
        press(&mut s, "Play Now", 2.5);
        assert_eq!(opened(&mut s), ["steam://rungameid/1"]);
        press(&mut s, "Pin Game", 3.0);
        assert_eq!(s.book.pins, ["steam://rungameid/1"]);
        assert!(s.take_effects().contains(&Effect::SaveBook));
        press(&mut s, "Store Page", 3.5);
        assert_eq!(opened(&mut s), ["steam://store/1"]);
        press(&mut s, "Hide Game", 4.0);
        s.input(Action::Back, 5.0);
        assert_eq!(titles(&s), ["G000", "G002", "G003", "G004"]);
        choose(&mut s, 1, "Hidden", 6.0);
        assert_eq!(titles(&s), ["G001"]);
        s.input(Action::Details, 7.0);
        press(&mut s, "Unhide Game", 7.0);
        press(&mut s, "Unpin Game", 8.0);
        assert!(s.book.hidden.is_empty() && s.book.pins.is_empty());
    }

    #[test]
    fn pins_hold_games_and_apps_in_their_order() {
        let mut s = state();
        s.set_games(games(3));
        s.set_apps(vec![app("Paint", 0)]);
        for (tile, n) in [("home.games", 2), ("apps.mine", 0)] {
            let t = s.layout.tabs.iter().position(|t| t.tiles.iter().any(|t| t.id == tile)).unwrap();
            s.go_tab(t, 1.0);
            s.set_focus(0, 1.0);
            s.input(Action::Activate, 2.0);
            if n == 0 {
                let i = titles(&s).iter().position(|t| t == "Paint").unwrap();
                s.select_cover(i, true, 2.0);
            } else {
                s.select_cover(n, true, 2.0);
            }
            s.input(Action::Details, 3.0);
            press(&mut s, if n == 0 { "Pin App" } else { "Pin Game" }, 3.0);
            s.input(Action::Back, 4.0);
            s.input(Action::Back, 4.0);
            assert!(s.screens.is_empty());
        }
        s.go_tab(0, 5.0);
        s.set_focus(1, 5.0);
        s.input(Action::Activate, 6.0);
        assert_eq!(titles(&s), ["G002", "Paint"]);
        s.input(Action::Right, 7.0);
        s.input(Action::Activate, 7.0);
        assert!(opened(&mut s).contains(&"Paint.exe".to_string()));
        // What is gone from the PC is not shown, but comes back with it.
        s.set_games(vec![]);
        assert_eq!(titles(&s), ["Paint"]);
        s.set_games(games(3));
        assert_eq!(titles(&s), ["G002", "Paint"]);
    }

    #[test]
    fn a_rescan_keeps_the_selected_game() {
        let mut s = state();
        s.set_games(games(10));
        s.input(Action::Search, 1.0);
        s.select_cover(7, true, 2.0);
        s.set_games(games(10).split_off(3));
        assert_eq!(title(&s), "G007");
        let v = s.shelf().unwrap();
        assert_eq!(v.scales.get(&v.sel).map(|t| t.to), Some(1.07), "and shows it");
    }

    #[test]
    fn an_empty_shelf_leads_to_adding_a_game() {
        let mut s = state();
        s.set_games(vec![]);
        s.input(Action::Search, 1.0);
        for a in [Action::Down, Action::Details, Action::NextTab, Action::Search, Action::Left, Action::Right] {
            s.input(a, 2.0);
        }
        s.input(Action::Activate, 3.0);
        assert!(matches!(s.screens.last(), Some(Screen::Chooser(Purpose::AddGame, _))));
        // Once games are found, they are what is selected.
        s.input(Action::Back, 4.0);
        s.set_games(games(3));
        assert!(s.shelf().unwrap().bar.is_none() && title(&s) == "G000");
    }

    #[test]
    fn games_can_be_looked_for_by_name() {
        let mut s = mixed();
        s.input(Action::Search, 1.0);
        let find = |s: &mut State, text: &str| {
            s.input(Action::Options, 2.0); // Start
            assert!(s.typing());
            while s.entry.as_ref().is_some_and(|e| !e.text.is_empty()) {
                s.delete_char();
            }
            text.chars().for_each(|c| s.type_char(c));
            s.submit_text(2.0);
        };
        find(&mut s, " A ");
        assert_eq!(titles(&s), ["7 Days", "Alpha", "Ant", "Cat"], "whatever has it in its name");
        assert!(s.shelf().unwrap().bar.is_none() && title(&s) == "7 Days");
        find(&mut s, "days 7");
        assert_eq!(titles(&s), ["7 Days"], "in any order");
        s.input(Action::Back, 3.0);
        assert!(titles(&s).len() == 7 && title(&s) == "7 Days", "B shows everything again, and stays on what was found");
        find(&mut s, "zzz");
        let v = s.shelf().unwrap();
        assert!(v.view.is_empty() && v.bar.map(|b| v.drops()[b]) == Some(Drop::Find), "to try something else");
        find(&mut s, "");
        assert!(titles(&s).len() == 7 && s.shelf().unwrap().bar.is_none());
        find(&mut s, "cow");
        s.input(Action::Up, 4.0);
        s.input(Action::Up, 4.0);
        assert_eq!(s.shelf().unwrap().bar, Some(4), "the search box is above the other buttons");
        s.input(Action::Back, 5.0);
        s.input(Action::Back, 5.0);
        assert!(s.screens.is_empty());
        find_is_gone_when_opened_again(&mut s);
    }
    fn find_is_gone_when_opened_again(s: &mut State) {
        s.finds.insert(Which::Games, "cow".into());
        s.input(Action::Search, 6.0);
        assert_eq!(titles(s).len(), 7);
    }

    #[test]
    fn games_from_other_stores_have_a_place_of_their_own() {
        let mut s = mixed();
        let mut g = s.games.clone();
        (g[0].source, g[2].source) = (Source::Epic, Source::Gog);
        s.set_games(g);
        s.input(Action::Search, 1.0);
        let labels: Vec<String> = s.menu_rows(Which::Games, Drop::Show).into_iter().map(|r| r.0).collect();
        assert_eq!(labels[..5], ["All games", "Steam", "Epic Games", "GOG", "Added by me"], "and only those that have games");
        choose(&mut s, 1, "GOG", 2.0);
        assert_eq!(titles(&s).len(), 1);
    }

    #[test]
    fn a_grid_moves_in_rows_and_is_remembered() {
        let mut s = state();
        s.set_games(games(40));
        s.input(Action::Search, 1.0);
        s.select_cover(3, true, 1.0);
        choose(&mut s, 2, "Grid", 2.0);
        assert!(s.take_effects().contains(&Effect::SaveSettings));
        // `choose` ends with a press of Down, back onto the cover that was selected.
        assert_eq!((title(&s).as_str(), s.shelf().unwrap().grid), ("G003", true));
        s.input(Action::Down, 3.0);
        assert_eq!(title(&s), "G012");
        s.input(Action::NextTab, 4.0);
        assert_eq!(title(&s), "G030");
        s.input(Action::Down, 5.0);
        assert_eq!(title(&s), "G039", "the last row is short");
        s.input(Action::Down, 5.0);
        assert_eq!(title(&s), "G039");
        s.input(Action::Left, 6.0);
        s.input(Action::Right, 6.0);
        s.input(Action::JumpBack, 7.0);
        s.select_cover(8, true, 8.0);
        s.input(Action::Right, 9.0);
        assert_eq!(title(&s), "G009", "on to the next row");
        s.input(Action::Up, 10.0);
        assert!(title(&s) == "G000" && s.shelf().unwrap().bar.is_none());
        s.input(Action::Up, 11.0);
        assert_eq!(s.shelf().unwrap().bar, Some(0));
        s.input(Action::Back, 12.0);
        s.input(Action::Search, 13.0);
        assert!(s.shelf().unwrap().grid);
        choose(&mut s, 2, "Row", 14.0);
        assert!(!s.shelf().unwrap().grid && s.layout_of(Which::Apps) == View::Row);
    }

    /// Whatever is selected is on the screen, whole, once the scrolling is over.
    #[test]
    fn the_selected_cover_is_always_in_view() {
        for grid in [View::Row, View::Grid] {
            let mut s = state();
            s.settings.view_games = grid;
            s.set_games(games(77));
            s.input(Action::Search, 1.0);
            for i in (0..77).chain((0..77).rev()) {
                s.select_cover(i, true, 2.0);
                let v = s.shelf().unwrap();
                let [x, y, w, h] = v.at(v.sel, 9.0);
                assert!(x >= STRIP_X - 0.01 && x + w <= 1280.0 - STRIP_X + 0.01 && y >= 166.0 - 0.01 && y + h <= 166.0 + GRID_H + 0.01, "{grid:?} {i}");
                let to = v.scroll.at(9.0);
                assert!(v.between(to, to + if v.grid { GRID_H } else { STRIP_W }).contains(&v.sel));
            }
        }
    }
}
