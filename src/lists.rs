//! Screens made of rows: choosing an app, friends, settings. Also questions and text boxes.
use crate::{
    anim::{Ease, Tween},
    audio::Sound,
    library::{Game, Source, Swap},
    looks,
    osk::Osk,
    play::Open,
    shelf::{Screen, Which, keep_in_view},
    state::{Action, Effect, Ref, State, What, YOUTUBE},
    t,
};

/// Rows on screen in a plain list.
pub const ROWS: usize = 10;
/// Friends side by side, and rows of them on screen.
pub const FRIENDS: (usize, usize) = (3, 5);

#[derive(Clone)]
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
    /// The lists that belong to Xbox 360 games.
    XboxFolders,
    XboxProfile,
    Country,
    GameLanguage,
    /// Those of PS2 games.
    Ps2Folders,
    Ps2Codes,
    Ps3Folders,
    Ps3Codes,
    /// The Steam account of the one using the dashboard, or of someone new.
    Steam { new: bool },
}

impl Purpose {
    /// It is about Xbox 360 games, and not about apps.
    pub fn is_xbox(&self) -> bool {
        matches!(self, Self::XboxFolders | Self::XboxProfile | Self::Country | Self::GameLanguage)
    }

    pub fn is_ps2(&self) -> bool {
        matches!(self, Self::Ps2Folders | Self::Ps2Codes)
    }

    pub fn is_ps3(&self) -> bool {
        matches!(self, Self::Ps3Folders | Self::Ps3Codes)
    }
}

/// What a file is wanted for.
#[derive(Clone, Debug, PartialEq)]
pub enum File {
    Program(Purpose),
    Background,
    GamerPicture,
    /// A folder with Xbox 360 games in it, and a Xenia of the user's own.
    XboxFolder,
    Xenia,
    /// The same for PS2 games, and the files that go with them.
    Ps2Folder,
    Pcsx2,
    Bios,
    Ps2Card,
    Ps2Codes,
    /// And for PS3 games.
    Ps3Folder,
    Rpcs3,
    /// The console's own software.
    Sony,
    Ps3Saves,
    Ps3Update,
    Ps3Codes,
    /// Someone's profile, as `pack.rs` writes it.
    Profile,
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
    /// Colours, as six digits.
    Accent,
    Background,
    /// Names for a theme and for a new profile.
    Theme,
    Person,
    /// The same, in the middle of a game that asks who is playing.
    Player,
    /// What to look for on a shelf.
    Find(Which),
    /// The gamertag in Xbox 360 games.
    XboxName,
}

/// A text box with the on-screen keyboard under it.
#[derive(Clone)]
pub struct Entry {
    pub what: EntryFor,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Nothing,
    /// VacuumTube's own page.
    TubePage,
    TubeSite,
    GetTube,
    OpenYoutube,
    SkipUpdate,
    GetLiner,
    LinerPage,
    /// Of RX360 itself.
    UpdateNow,
    UpdatePage,
    UpdateSkip,
    Uninstall,
    ShowProgram,
    Remove { app: bool, target: String },
    /// Whether this copy of the program is to start with Windows.
    StartHere(bool),
    GoTo(Open),
    Close(Open),
    End(Open),
    StopWaiting,
    RemovePerson(String),
    /// Use the saved games in this file instead of those that are here.
    Import(Box<crate::pack::Pack>),
    ClearRecent,
    /// Of the program that plays the games of this console.
    Emulator(crate::emu::own::Console, crate::emu::own::Way),
    Xbox(crate::xbox::menu::Say),
    Ps2(crate::ps2::menu::Say),
    Ps3(crate::ps3::menu::Say),
}

#[derive(Clone)]
pub struct Question {
    pub title: String,
    pub text: String,
    pub answers: Vec<(&'static str, Answer)>,
    pub sel: usize,
    pub opened: f64,
}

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
    XboxFolders,
    /// One of a list that belongs to Xbox 360 games.
    Xbox(usize),
    Ps2Folders,
    Ps2(usize),
    Ps3Folders,
    Ps3(usize),
    /// A Steam account, or none.
    Steam(Option<u64>),
}

/// A target in lower case, for telling whether two are the same program.
/// Whether a program is part of a game that was found in a store.
fn in_folder(game: &Game, g: &Game) -> bool {
    let (Some(folder), Some(program)) = (&game.place, &g.place) else { return false };
    game.source.by_folder() && crate::recall::belongs(&program.to_string_lossy(), &folder.to_string_lossy(), true)
}

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

impl State {
    fn list(&mut self) -> Option<&mut List> {
        match self.screens.last_mut()? {
            Screen::Chooser(_, l) | Screen::Friends(l) | Screen::Achievements(l) | Screen::AllAchievements(l) | Screen::Settings(_, l) | Screen::Gamer(_, l) | Screen::People(l) => Some(l),
            _ => None,
        }
    }

    pub(crate) fn open_chooser(&mut self, p: Purpose, now: f64) {
        self.push_screen(Screen::Chooser(p, List { sel: 0, scroll: Tween::fixed(0.0), opened: now }), now);
    }

    pub(crate) fn open_friends(&mut self, now: f64) {
        self.push_screen(Screen::Friends(List { sel: 0, scroll: Tween::fixed(0.0), opened: now }), now);
        self.look_for_friends(now);
    }

    /// The label of a tile as the layout has it, whatever is in its place now.
    pub fn tile_label(&self, id: &str) -> &str {
        let label = self.layout.tabs.iter().flat_map(|t| &t.tiles).find(|t| t.id == id).map_or("", |t| &t.label);
        if label.is_empty() { "Recent Apps" } else { label }
    }

    pub fn choices(&self, p: &Purpose) -> Vec<Choice> {
        if p.is_xbox() {
            return self.xbox_choices(p);
        }
        if p.is_ps2() {
            return self.ps2_choices(p);
        }
        if p.is_ps3() {
            return self.ps3_choices(p);
        }
        if let Purpose::Steam { new } = p {
            return self.account_choices(*new);
        }
        let mut v = vec![Choice { label: t!("Browse for a program"), note: "", icon: Some("icon:folder".into()), what: Pick::Browse }];
        if *p == Purpose::AddGame {
            v.push(Choice { label: t!("Xbox 360 games"), note: "A folder with games", icon: Some("icon:play".into()), what: Pick::XboxFolders });
            v.push(Choice { label: t!("PS2 games"), note: "A folder with games", icon: Some("icon:play".into()), what: Pick::Ps2Folders });
            v.push(Choice { label: t!("PS3 games"), note: "A folder with games", icon: Some("icon:play".into()), what: Pick::Ps3Folders });
        }
        if let Purpose::Replace(id) = p
            && self.book.tiles.contains_key(id)
        {
            v.insert(0, Choice { label: t!("Put {} back", crate::lang::tr(self.tile_label(id))), note: "", icon: Some("icon:refresh".into()), what: Pick::PutBack });
        }
        // Websites and what is already in the list make no sense as a game or app to add.
        let fits = |g: &Game| match p {
            Purpose::AddGame => matches!(g.source, Source::Desktop | Source::Store) && !self.games.iter().any(|h| same(&h.target, &g.target) || in_folder(h, g)),
            Purpose::Replace(_) => true,
            _ => false,
        };
        v.extend(self.apps.iter().enumerate().filter(|(_, g)| fits(g) && !self.is_hidden(g)).map(|(i, g)| Choice {
            label: g.title.clone(),
            note: crate::shelf::source_name(g),
            icon: g.icon.as_ref().map(|p| p.to_string_lossy().into_owned()),
            what: Pick::App(Ref { app: true, i }),
        }));
        v
    }

    /// How many are side by side, and how many rows of them are on screen.
    fn list_shape(&self) -> (usize, usize) {
        match self.screens.last() {
            Some(Screen::Friends(_)) => FRIENDS,
            Some(Screen::Achievements(_)) if self.settings.achievements_grid => crate::achievements::GRID,
            Some(Screen::Achievements(_) | Screen::AllAchievements(_)) => (1, crate::achievements::ROWS),
            Some(Screen::People(_)) => crate::people::CARDS,
            Some(Screen::Gamer(at, _)) => crate::gamer::shape(*at),
            _ => (1, ROWS),
        }
    }

    fn list_len(&self) -> usize {
        match self.screens.last() {
            Some(Screen::Chooser(p, _)) => self.choices(p).len(),
            Some(Screen::Friends(_)) => self.friends.online.len(),
            Some(Screen::Achievements(_)) => self.achievements.list.len(),
            Some(Screen::AllAchievements(_)) if self.achievements.all_stage() == crate::achievements::Stage::NoKey => 0,
            Some(Screen::AllAchievements(_)) => self.achievement_games().len(),
            Some(Screen::People(_)) => self.people_cards(),
            Some(Screen::Settings(p, _)) => p.items().len(),
            Some(Screen::Gamer(at, _)) => self.gamer_cells(*at).len(),
            _ => 0,
        }
    }

    pub(crate) fn list_select(&mut self, i: usize, scroll: bool, now: f64) {
        let len = self.list_len();
        let (cols, rows) = self.list_shape();
        let Some(l) = self.list().filter(|l| i < len && i != l.sel) else { return };
        l.sel = i;
        if scroll {
            let to = keep_in_view(l.scroll.to as usize, i / cols, rows) as f64;
            if to != l.scroll.to {
                l.scroll = l.scroll.retarget(to, now, 0.160, Ease::CubicOut);
            }
        }
        self.play(Sound::Focus);
        self.want_pictures();
    }

    pub(crate) fn list_input(&mut self, a: Action, now: f64) {
        let len = self.list_len();
        let Some(sel) = self.list().map(|l| l.sel) else { return };
        let friends = matches!(self.screens.last(), Some(Screen::Friends(_)));
        let item = if let Some(Screen::Settings(p, _)) = self.screens.last() { p.items().get(sel).copied() } else { None };
        let gamer = matches!(self.screens.last(), Some(Screen::Gamer(..)));
        let people = matches!(self.screens.last(), Some(Screen::People(_)));
        let achievements = matches!(self.screens.last(), Some(Screen::Achievements(_) | Screen::AllAchievements(_)));
        let (cols, rows) = self.list_shape();
        let far = if cols > 1 { cols * rows } else { 5 };
        let last = len.saturating_sub(1);
        match a {
            Action::Up if sel >= cols => self.list_select(sel - cols, true, now),
            // From above a short last row, go to its end.
            Action::Down if sel / cols < last / cols => self.list_select((sel + cols).min(last), true, now),
            Action::Left if cols > 1 => self.list_select(sel.saturating_sub(1), true, now),
            Action::Right if cols > 1 => self.list_select(sel + 1, true, now),
            Action::Left | Action::Right if item.is_some_and(|i| self.show_item(i).steps) => self.change_item(item.unwrap(), a == Action::Right, now),
            Action::PrevTab => self.list_select(sel.saturating_sub(far), true, now),
            Action::NextTab => self.list_select((sel + far).min(last), true, now),
            Action::JumpBack => self.list_select(0, true, now),
            Action::JumpNext => self.list_select(last, true, now),
            Action::Back => {
                self.play(Sound::Back);
                if !self.leave_folder(now) {
                    let skipped = people && std::mem::take(&mut self.welcome);
                    self.pop_screen(now);
                    if skipped {
                        // As before there was anything to choose.
                        self.steam_found(vec![], self.steam_now);
                        self.fx.push(Effect::Pictures);
                    }
                }
            }
            Action::Activate if gamer => self.use_cell(sel, now),
            Action::Activate | Action::Details if people => self.people_input(a, sel, now),
            Action::Activate if !friends && !achievements => match item {
                Some(i) => self.use_item(i, now),
                None => self.choose(sel, now),
            },
            _ if friends => self.friends_input(a, sel, now),
            _ if achievements => self.achievements_input(a, sel, now),
            _ => {}
        }
    }

    fn choose(&mut self, sel: usize, now: f64) {
        let Some(Screen::Chooser(p, _)) = self.screens.last() else { return };
        let p = p.clone();
        let Some(c) = self.choices(&p).into_iter().nth(sel) else { return };
        self.play(Sound::Select);
        match c.what {
            Pick::Browse if p == Purpose::XboxFolders => self.fx.push(Effect::Choose(File::XboxFolder)),
            Pick::Browse if p == Purpose::Ps2Folders => self.fx.push(Effect::Choose(File::Ps2Folder)),
            Pick::Browse if p == Purpose::Ps2Codes => self.fx.push(Effect::Choose(File::Ps2Codes)),
            Pick::Browse if p == Purpose::Ps3Folders => self.fx.push(Effect::Choose(File::Ps3Folder)),
            Pick::Browse if p == Purpose::Ps3Codes => self.fx.push(Effect::Choose(File::Ps3Codes)),
            Pick::Browse => self.fx.push(Effect::Choose(File::Program(p))),
            Pick::XboxFolders => self.use_xbox(crate::xbox::menu::Row::Folders, now),
            Pick::Xbox(i) => self.chose_xbox(p, i, now),
            Pick::Ps2Folders => self.use_ps2(crate::ps2::menu::Row::Folders, now),
            Pick::Ps2(i) => self.chose_ps2(p, i, now),
            Pick::Ps3Folders => self.use_ps3(crate::ps3::menu::Row::Folders, now),
            Pick::Ps3(i) => self.chose_ps3(p, i, now),
            Pick::Steam(id) => self.chose_account(p == Purpose::Steam { new: true }, id, now),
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
                    return self.say(t!("{} is already there", g.title), now);
                }
                self.say(if app { t!("{} is in My Apps", g.title) } else { t!("{} is in My Games", g.title) }, now);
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
                self.say(t!("{} is in place of {}", g.title, crate::lang::tr(self.tile_label(&id))), now);
                // Choosing the tile's own app is the same as putting it back.
                let own = self.layout.tabs.iter().flat_map(|t| &t.tiles).any(|t| {
                    t.id == id
                        && match &t.action {
                            crate::state::TileAction::Open(u) => *u == g.target,
                            crate::state::TileAction::Youtube => g.target == YOUTUBE,
                            crate::state::TileAction::Liner => g.title == crate::liner::NAME,
                            _ => false,
                        }
                });
                if own {
                    self.book.tiles.remove(&id);
                } else {
                    self.book.tiles.insert(id, Swap { label: g.title, target: g.target, args: g.args, icon: g.icon });
                }
                self.book_changed();
                self.leave_screens(now);
            }
            _ => {}
        }
    }

    pub(crate) fn ask_remove(&mut self, r: Ref, now: f64) {
        let g = self.item(r);
        self.question = Some(Question {
            title: t!("Remove {}?", g.title),
            text: t!("It is only taken off this list. Nothing on your PC is deleted."),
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
        let open = self.question.is_some();
        self.answer_input(a, now);
        // A newer version may have been found while this question was in the way.
        if open && self.question.is_none() {
            self.offer_update(now);
        }
    }

    fn answer_input(&mut self, a: Action, now: f64) {
        let Some(q) = &self.question else { return };
        match a {
            Action::Up | Action::Left => self.question_select(q.sel.saturating_sub(1)),
            Action::Down | Action::Right => self.question_select(q.sel + 1),
            Action::Back => {
                self.question = None;
                self.stop_closing();
                (self.xbox.next, self.ps2.next, self.ps3.next) = (None, None, None);
                self.play(Sound::Back);
            }
            Action::Activate => {
                let what = q.answers[q.sel].1.clone();
                self.question = None;
                self.play(Sound::Select);
                match what {
                    Answer::Nothing => {}
                    Answer::TubePage => self.youtube_page(now),
                    Answer::TubeSite => self.youtube_site(now),
                    Answer::GetTube => self.get_youtube(now),
                    Answer::GetLiner => self.get_liner(),
                    Answer::LinerPage => self.liner_page(now),
                    Answer::UpdateNow => self.download_update(now),
                    Answer::UpdatePage => self.update_page(),
                    Answer::UpdateSkip => self.skip_update(),
                    // Windows' own list, where it is uninstalled.
                    Answer::Uninstall => self.fx.push(Effect::Open { target: "ms-settings:appsfeatures".into(), args: String::new(), what: What::Link }),
                    Answer::ShowProgram => self.fx.push(Effect::ShowFile(std::env::current_exe().unwrap_or_default())),
                    Answer::GoTo(o) => {
                        self.stop_closing();
                        self.enter(o, now);
                    }
                    Answer::Close(o) => self.close_now(o, now),
                    Answer::End(o) => self.end_now(o, now),
                    Answer::StopWaiting => self.stop_closing(),
                    Answer::RemovePerson(id) => self.fx.push(Effect::RemovePerson(id)),
                    Answer::Import(pack) => self.fx.push(Effect::Import { pack, new: false }),
                    Answer::ClearRecent => {
                        self.forget_all();
                        self.say("Nothing is remembered as opened any more", now);
                    }
                    Answer::StartHere(yes) => {
                        if !yes {
                            (self.settings.startup, self.settings.boot) = (false, false);
                            self.fx.push(Effect::SaveSettings);
                        }
                        self.say(if yes { "This copy will start with Windows" } else { "RX360 will not start with Windows" }, now);
                        self.fx.push(Effect::Startup);
                    }
                    Answer::Emulator(c, way) => self.answer_emulator(c, way, now),
                    Answer::Xbox(say) => self.answer_xbox(say, now),
                    Answer::Ps2(say) => self.answer_ps2(say, now),
                    Answer::Ps3(say) => self.answer_ps3(say, now),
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
        self.osk = Some(Osk::new(now));
    }

    pub(crate) fn finish_entry(&mut self, now: f64) {
        let Some(e) = self.entry.take() else { return };
        let text = e.text.trim().to_string();
        self.osk = None;
        self.play(Sound::Select);
        match e.what {
            EntryFor::Gamertag => {
                let before = self.gamertag();
                self.settings.gamertag = text;
                self.fx.push(Effect::SaveSettings);
                self.note_name();
                self.follow_name(&before, now);
            }
            EntryFor::XboxName => self.typed_gamertag(text, now),
            EntryFor::Accent | EntryFor::Background => match looks::from_hex(&text) {
                Some(c) => {
                    if e.what == EntryFor::Accent {
                        // White letters have to stay readable on it.
                        self.settings.accent = looks::under_white(c, 2.8);
                    } else {
                        self.settings.own_background = c;
                        self.settings.background = "own".into();
                    }
                    self.fx.push(Effect::SaveSettings);
                }
                None => self.say("A colour is six digits, such as 1080FF", now),
            },
            EntryFor::Find(which) => self.find_on_shelf(which, &text, now),
            _ if text.is_empty() => self.say("It needs a name", now),
            EntryFor::Theme => {
                let look = looks::Look { name: looks::file_name(&text), ..looks::Look::of(&self.settings) };
                self.fx.push(Effect::SaveLook(Box::new(look)));
            }
            EntryFor::Person => self.named_person(text, now),
            EntryFor::Player => self.fx.push(Effect::AddPlayer(text)),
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
}

#[cfg(test)]
mod startup_tests {
    use super::*;
    use crate::state::tests::state;

    #[test]
    fn what_starts_with_windows_changes_only_when_told_to() {
        let ask = |presses: &[Action]| {
            let mut s = state();
            (s.settings.startup, s.settings.boot) = (true, true);
            s.take_effects();
            s.ask_startup(0.0);
            presses.iter().for_each(|a| s.input(*a, 1.0));
            assert!(s.question.is_none());
            (s.take_effects().contains(&Effect::Startup), s.settings.startup, s.settings.boot)
        };
        assert_eq!(ask(&[Action::Activate]), (false, true, true), "pressing A without looking changes nothing");
        assert_eq!(ask(&[Action::Back]), (false, true, true));
        assert_eq!(ask(&[Action::Up, Action::Activate]), (true, false, false), "no");
        assert_eq!(ask(&[Action::Up, Action::Up, Action::Activate]), (true, true, true), "yes");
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
        go(&mut s, "music.soundcloud", 1.0);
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
        let n = s.details_rows(d).iter().position(|r| r.0 == "Put SoundCloud Back").unwrap();
        for _ in 0..n {
            s.input(Action::Down, 5.0);
        }
        s.input(Action::Activate, 5.0);
        s.input(Action::Activate, 6.0);
        assert_eq!(opened(&mut s), ["https://soundcloud.com"]);
    }

    #[test]
    fn a_replaced_tile_works_even_if_its_app_is_gone() {
        let mut s = state();
        s.set_apps(vec![app("Foobar", 0)]);
        s.chosen(Purpose::Replace("music.soundcloud".into()), app("Foobar", 0), 1.0);
        s.set_apps(vec![]);
        go(&mut s, "music.soundcloud", 2.0);
        s.input(Action::Details, 2.0);
        select(&mut s, "Put SoundCloud back", 3.0);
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
}
