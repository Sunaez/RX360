//! Choosing a gamer picture: folders of pictures from Xbox, from games and from the user, and a
//! picture of the user's own at the end. None of them come with the launcher. They are fetched from
//! their makers when a folder is looked at, and kept.
use crate::{
    anim::Tween,
    audio::Sound,
    library::Source,
    lists::{File, List},
    shelf::Screen,
    state::{Effect, State},
};
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

/// Folders side by side and rows of them on screen, and the same for the pictures in one.
const FOLDERS: (usize, usize) = (8, 3);
const PICTURES: (usize, usize) = (10, 4);
/// Pictures shown on a folder.
pub const ON_FOLDER: usize = 4;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Folder {
    pub name: String,
    /// Addresses, or files on this PC.
    pub pics: Vec<String>,
}

#[derive(Clone, Default)]
pub struct Gamer {
    pub folders: Vec<Folder>,
    /// The games that are on this PC, by their plain names.
    mine: HashSet<String>,
    /// Where the pictures that were fetched are.
    files: HashMap<String, PathBuf>,
    asked: HashSet<String>,
    /// Pictures that are still on their way.
    waiting: usize,
    listed: bool,
}

#[derive(Debug)]
pub enum Reply {
    /// Folders that are not built in.
    Folders(Vec<Folder>),
    Picture(String, Option<PathBuf>),
}

/// What one square of the screen is.
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Steam(PathBuf),
    Folder(usize),
    Picture(String),
    Custom,
}

pub fn shape(folder: Option<usize>) -> (usize, usize) {
    if folder.is_some() { PICTURES } else { FOLDERS }
}

/// The letters and numbers of a name, for telling whether two are the same game.
fn plain(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// The folders this version knows of.
fn built_in() -> Vec<Folder> {
    #[derive(Deserialize)]
    struct Known {
        name: String,
        /// The address, with `*` where the name of a picture goes.
        at: String,
        pics: Vec<String>,
    }
    let all: Vec<Known> = serde_json::from_str(include_str!("../assets/gamerpics.json")).expect("gamerpics.json");
    all.into_iter().map(|k| Folder { pics: k.pics.iter().map(|p| k.at.replace('*', p)).collect(), name: k.name }).collect()
}

/// The user's own folders: `gamerpics\<name>\` with pictures in them.
pub fn own_folders(dir: &Path) -> Vec<Folder> {
    let list = |d: &Path| {
        let mut v: Vec<PathBuf> = std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect();
        v.sort();
        v
    };
    let picture = |p: &PathBuf| p.extension().is_some_and(|e| ["png", "jpg", "jpeg", "bmp", "webp"].iter().any(|x| e.eq_ignore_ascii_case(x)));
    let one = |d: PathBuf| {
        let pics: Vec<String> = list(&d).iter().filter(|p| picture(p)).map(|p| p.to_string_lossy().into_owned()).collect();
        (!pics.is_empty()).then(|| Folder { name: d.file_name().unwrap_or_default().to_string_lossy().into_owned(), pics })
    };
    list(dir).into_iter().filter(|p| p.is_dir()).filter_map(one).collect()
}

impl Gamer {
    /// The file of a picture, if it is here.
    pub fn file(&self, pic: &str) -> Option<PathBuf> {
        if pic.starts_with("http") { self.files.get(pic).cloned() } else { Some(pic.into()) }
    }

    /// Add folders. The pictures of a game that is there already go into the same one.
    fn add(&mut self, more: Vec<Folder>) {
        for f in more {
            match self.folders.iter_mut().find(|g| plain(&g.name) == plain(&f.name)) {
                Some(g) => g.pics.extend(f.pics),
                None => self.folders.push(f),
            }
        }
        // The consoles' own come first, then what belongs to the user, then all other games.
        let mine = &self.mine;
        self.folders.sort_by_cached_key(|f| {
            let own = mine.contains(&plain(&f.name)) || f.pics.iter().any(|p| !p.starts_with("http"));
            (if f.name.starts_with("Xbox ") { 0 } else if own { 1 } else { 2 }, plain(&f.name))
        });
    }
}

impl State {
    pub(crate) fn open_gamer(&mut self, now: f64) {
        self.gamer.mine = self.games.iter().map(|g| plain(&g.title)).collect();
        let known = if self.gamer.folders.is_empty() { built_in() } else { vec![] };
        self.gamer.add(known);
        if !std::mem::replace(&mut self.gamer.listed, true) {
            let id = |t: &str| t.strip_prefix("steam://rungameid/").and_then(|n| n.parse().ok());
            let games = self.games.iter().filter(|g| g.source == Source::Steam).filter_map(|g| Some((id(&g.target)?, g.title.clone()))).collect();
            self.fx.push(Effect::GamerFolders(games));
        }
        // What went wrong last time may work now.
        let g = &mut self.gamer;
        g.asked.retain(|p| g.files.contains_key(p) || g.waiting > 0);
        self.push_screen(Screen::Gamer(None, List { sel: 0, scroll: Tween::fixed(0.0), opened: now }), now);
        self.want_pictures();
    }

    /// Ask for the pictures on this screen, and on the next, that are not here yet.
    pub(crate) fn want_pictures(&mut self) {
        let Some(Screen::Gamer(at, l)) = self.screens.last() else { return };
        let (cols, rows) = shape(*at);
        let first = l.scroll.to as usize * cols;
        let near = self.gamer_cells(*at).into_iter().skip(first).take(2 * rows * cols);
        let g = &self.gamer;
        let on_screen: Vec<String> = near
            .flat_map(|c| match c {
                Cell::Picture(p) => vec![p],
                Cell::Folder(n) => g.folders[n].pics.iter().take(ON_FOLDER).cloned().collect(),
                _ => vec![],
            })
            .collect();
        let g = &mut self.gamer;
        let want: Vec<String> = on_screen.into_iter().filter(|p| g.file(p).is_none() && g.asked.insert(p.clone())).collect();
        if !want.is_empty() {
            g.waiting += want.len();
            self.fx.push(Effect::GamerPictures(want));
        }
    }

    pub fn gamer_reply(&mut self, r: Reply, now: f64) {
        match r {
            Reply::Folders(more) => {
                // Folders may get another number, but whoever is looking at one stays there.
                let (open, sel) = if let Some(Screen::Gamer(at, l)) = self.screens.last() { (*at, l.sel) } else { (None, 0) };
                let on = self.gamer_cells(open).into_iter().nth(sel);
                let name = |n: usize| self.gamer.folders[n].name.clone();
                let (inside, beside) = (open.map(name), if let Some(Cell::Folder(n)) = on { Some(name(n)) } else { None });
                self.gamer.add(more);
                let find = |name: String| self.gamer.folders.iter().position(|f| f.name == name);
                let open = inside.and_then(find);
                let on = beside.and_then(find).map(Cell::Folder).or(on);
                let sel = self.gamer_cells(open).into_iter().position(|c| Some(c) == on).unwrap_or(0);
                let (cols, rows) = shape(open);
                if let Some(Screen::Gamer(at, l)) = self.screens.last_mut() {
                    (*at, l.sel) = (open, sel);
                    l.scroll = Tween::fixed(crate::shelf::keep_in_view(l.scroll.to as usize, sel / cols, rows) as f64);
                }
                self.want_pictures();
            }
            Reply::Picture(address, file) => {
                let g = &mut self.gamer;
                g.waiting = g.waiting.saturating_sub(1);
                if let Some(p) = file {
                    g.files.insert(address, p);
                } else if g.waiting == 0 && g.files.is_empty() && matches!(self.screens.last(), Some(Screen::Gamer(..))) {
                    self.say("The pictures could not be fetched. Is this PC online?", now);
                }
            }
        }
    }

    pub fn gamer_cells(&self, at: Option<usize>) -> Vec<Cell> {
        let mut v: Vec<Cell> = match at {
            Some(n) => self.gamer.folders.get(n).into_iter().flat_map(|f| f.pics.iter().cloned().map(Cell::Picture)).collect(),
            None => {
                let steam = self.profile.as_ref().and_then(|p| p.picture.clone()).map(Cell::Steam);
                steam.into_iter().chain((0..self.gamer.folders.len()).map(Cell::Folder)).collect()
            }
        };
        v.push(Cell::Custom);
        v
    }

    pub(crate) fn use_cell(&mut self, sel: usize, now: f64) {
        let Some(Screen::Gamer(at, _)) = self.screens.last() else { return };
        let Some(c) = self.gamer_cells(*at).into_iter().nth(sel) else { return };
        self.play(Sound::Select);
        match c {
            Cell::Folder(n) => {
                if let Some(Screen::Gamer(at, l)) = self.screens.last_mut() {
                    *at = Some(n);
                    *l = List { sel: 0, scroll: Tween::fixed(0.0), opened: now };
                }
                self.want_pictures();
            }
            Cell::Picture(p) => match self.gamer.file(&p) {
                Some(p) => self.fx.push(Effect::UseGamer(p)),
                None if self.gamer.waiting > 0 => self.say("That one is still on its way", now),
                None => self.say("That one could not be fetched", now),
            },
            Cell::Steam(_) => {
                self.wants_steam();
                self.fx.push(Effect::SteamPicture);
                self.pop_screen(now);
            }
            Cell::Custom => self.fx.push(Effect::Choose(File::GamerPicture)),
        }
    }

    /// The picture that was chosen is in use: show it where it was asked for.
    pub fn gamer_done(&mut self, now: f64) {
        if matches!(self.screens.last(), Some(Screen::Gamer(..))) {
            self.pop_screen(now);
        }
        self.say("That is your gamer picture now", now);
    }

    /// From a folder back to all of them. Returns false if it was not in one.
    pub(crate) fn leave_folder(&mut self, now: f64) -> bool {
        let first = self.profile.as_ref().is_some_and(|p| p.picture.is_some()) as usize;
        let Some(Screen::Gamer(at @ Some(_), l)) = self.screens.last_mut() else { return false };
        let sel = at.take().unwrap_or(0) + first;
        let top = crate::shelf::keep_in_view(0, sel / FOLDERS.0, FOLDERS.1);
        *l = List { sel, scroll: Tween::fixed(top as f64), opened: now };
        self.want_pictures();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Action, Profile, tests::{games, state}};

    fn folder(name: &str, n: usize) -> Folder {
        Folder { name: name.into(), pics: (0..n).map(|i| format!("https://x/{name}/{i}")).collect() }
    }
    fn opened() -> State {
        let mut s = state();
        s.gamer.folders = vec![folder("Xbox 360", 30), folder("Halo", 6)];
        s.set_games(games(3));
        s.open_gamer(1.0);
        s
    }

    #[test]
    fn a_picture_is_two_presses_away_and_a_custom_one_is_last() {
        let mut s = opened();
        let fx = s.take_effects();
        assert!(fx.iter().any(|e| matches!(e, Effect::GamerFolders(g) if g.len() == 3 && g[0] == (0, "G000".into()))));
        assert!(fx.iter().any(|e| matches!(e, Effect::GamerPictures(p) if p.len() == 2 * ON_FOLDER)), "only what is on the folders");
        assert_eq!(s.gamer_cells(None).last(), Some(&Cell::Custom));
        s.input(Action::Activate, 2.0);
        assert!(s.take_effects().iter().any(|e| matches!(e, Effect::GamerPictures(p) if p.len() == 26)), "the rest of the folder");
        assert_eq!(s.gamer_cells(Some(0)).last(), Some(&Cell::Custom));
        s.input(Action::Right, 3.0);
        s.input(Action::Activate, 3.0);
        assert!(s.toast.is_some() && s.screens.len() == 1, "not here yet");
        s.gamer_reply(Reply::Picture("https://x/Xbox 360/1".into(), Some("1.png".into())), 4.0);
        s.input(Action::Activate, 5.0);
        assert!(s.take_effects().contains(&Effect::UseGamer("1.png".into())));
        s.gamer_done(5.5);
        assert!(s.screens.is_empty());
        s.open_gamer(6.0);
        s.input(Action::JumpNext, 7.0);
        s.input(Action::Activate, 7.0);
        assert!(s.take_effects().contains(&Effect::Choose(File::GamerPicture)));
    }

    #[test]
    fn back_returns_to_the_folder_that_was_open() {
        let mut s = opened();
        s.gamer.folders[0].pics = (0..300).map(|i| format!("https://x/{i}")).collect();
        s.take_effects();
        s.input(Action::Activate, 1.5);
        let asked = |s: &mut State| s.take_effects().iter().map(|e| if let Effect::GamerPictures(p) = e { p.len() } else { 0 }).sum::<usize>();
        assert_eq!(asked(&mut s), 80, "a large folder is not fetched all at once");
        s.input(Action::NextTab, 1.6);
        assert!((10..=80).contains(&asked(&mut s)), "but in time for what comes next");
        s.input(Action::Back, 1.7);
        s.profile = Some(Profile { name: "Me".into(), picture: Some("me.png".into()) });
        s.input(Action::Right, 2.0);
        s.input(Action::Right, 2.0);
        s.input(Action::Activate, 2.0);
        let Some(Screen::Gamer(Some(1), _)) = s.screens.last() else { panic!("not in Halo") };
        s.input(Action::Back, 3.0);
        assert!(matches!(s.screens.last(), Some(Screen::Gamer(None, l)) if l.sel == 2));
        s.input(Action::JumpBack, 4.0);
        s.input(Action::Activate, 4.0);
        assert!(s.take_effects().contains(&Effect::SteamPicture));
    }

    #[test]
    fn folders_that_arrive_later_find_their_place() {
        let mut s = opened();
        s.input(Action::JumpNext, 2.0);
        s.gamer_reply(Reply::Folders(vec![folder("Zelda", 1), folder("halo", 2), folder("Ant", 1), folder("Xbox One", 1)]), 3.0);
        let names: Vec<&str> = s.gamer.folders.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Xbox 360", "Xbox One", "Ant", "Halo", "Zelda"]);
        let mut mine = folder("Yours", 1);
        mine.pics = vec!["C:/yours/1.png".into()];
        s.gamer_reply(Reply::Folders(vec![folder("G-001™", 1), mine]), 3.5);
        let names: Vec<&str> = s.gamer.folders.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Xbox 360", "Xbox One", "G-001™", "Yours", "Ant", "Halo", "Zelda"], "what is on this PC comes first");
        s.gamer.folders.retain(|f| !["G-001™", "Yours"].contains(&f.name.as_str()));
        assert_eq!(s.gamer.folders[3].pics.len(), 8, "one folder per game");
        assert!(matches!(s.screens.last(), Some(Screen::Gamer(None, l)) if l.sel == 7), "still on Custom image");
        // Nothing could be fetched at all.
        for _ in 0..40 {
            s.gamer_reply(Reply::Picture("https://x/1".into(), None), 4.0);
        }
        assert!(s.toast.is_some());
        s.input(Action::Back, 5.0);
        s.take_effects();
        s.open_gamer(6.0);
        let fx = s.take_effects();
        assert!(fx.iter().any(|e| matches!(e, Effect::GamerPictures(_))) && !fx.iter().any(|e| matches!(e, Effect::GamerFolders(_))), "tried again");
    }

    #[test]
    fn late_folders_do_not_move_whoever_is_looking() {
        let mut s = opened();
        s.input(Action::Right, 2.0);
        s.gamer_reply(Reply::Folders(vec![folder("Ant", 1)]), 2.1);
        let Some(Screen::Gamer(None, l)) = s.screens.last() else { panic!() };
        assert_eq!((l.sel, s.gamer.folders[l.sel].name.as_str()), (2, "Halo"), "still on the same folder");
        s.input(Action::Activate, 2.2);
        s.input(Action::Right, 2.3);
        s.gamer_reply(Reply::Folders(vec![folder("Bee", 1), folder("HALO", 2)]), 2.4);
        let Some(Screen::Gamer(Some(n), l)) = s.screens.last() else { panic!("thrown out of the folder") };
        assert_eq!((s.gamer.folders[*n].name.as_str(), l.sel), ("Halo", 1));
    }

    #[test]
    fn the_built_in_folders_make_sense() {
        let mut g = Gamer::default();
        g.add(built_in());
        let all = g.folders;
        let first: Vec<&str> = all.iter().take(3).map(|f| f.name.as_str()).collect();
        assert_eq!(first, ["Xbox 360", "Xbox One", "Xbox Series X|S"]);
        assert!(all.len() > 200 && ["Halo 3", "Gears of War 2", "Castle Crashers"].iter().all(|n| all.iter().any(|f| f.name == *n)));
        for f in &all {
            assert!(!f.pics.is_empty() && f.pics.iter().all(|p| p.starts_with("http") && !p.contains('*')), "{}", f.name);
            let mut p = f.pics.clone();
            p.sort();
            p.dedup();
            assert_eq!(p.len(), f.pics.len(), "{} has one twice", f.name);
        }
    }

    #[test]
    fn the_users_own_folders_are_there_too() {
        let d = std::env::temp_dir().join(format!("rx360-gamer-{}", std::process::id()));
        for f in ["Mine/b.png", "Mine/a.JPG", "Mine/notes.txt", "Empty/x.txt", "loose.png"] {
            let p = d.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "").unwrap();
        }
        let all = own_folders(&d);
        assert_eq!((all.len(), all[0].name.as_str(), all[0].pics.len()), (1, "Mine", 2));
        let mut s = opened();
        s.gamer_reply(Reply::Folders(all), 2.0);
        let mine = s.gamer.folders.iter().find(|f| f.name == "Mine").unwrap();
        assert!(s.gamer.file(&mine.pics[0]).is_some(), "nothing to fetch");
        std::fs::remove_dir_all(d).unwrap();
    }
}
