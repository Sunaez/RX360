//! Several people on one PC, each with pins, history and a look of their own. The first of them has
//! what was there all along; the others get folders of their own beside it.
use crate::{
    anim::Tween,
    audio::Sound,
    library::{Book, Problem},
    lists::{Answer, EntryFor, List, Question},
    looks::ACCENTS,
    shelf::Screen,
    state::{Action, Effect, Settings, State},
    t,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Person {
    /// The name of their folder. Empty for the first one.
    pub id: String,
    pub name: String,
    /// Has no Steam picture standing in for one of their own.
    pub plain: bool,
    /// Who they are in Xbox 360 games.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xbox: Option<crate::xbox::work::Id>,
    #[serde(skip)]
    pub picture: Option<PathBuf>,
}

/// `profiles.json`
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct People {
    pub current: String,
    /// Auto Sign-In: who is signed in when the dashboard starts, without being asked. Only one can be,
    /// as on the console. With nobody, and more than one to choose from, it asks.
    pub auto: Option<String>,
    pub list: Vec<Person>,
}

impl Default for People {
    fn default() -> Self {
        Self { current: String::new(), auto: None, list: vec![Person::default()] }
    }
}

impl People {
    /// Whether to ask who it is, so that it does not open as whoever had it last.
    pub fn should_ask(&self) -> bool {
        self.auto.is_none() && self.list.len() > 1
    }
}

/// What can be chosen at the very first start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Welcome {
    /// The name and picture of the Steam account on this PC.
    Steam,
    /// The name Windows has, and no picture.
    Default,
    Create,
}

/// Side by side, and rows of them on screen.
pub const CARDS: (usize, usize) = (6, 2);
/// The last place is for adding one.
pub const MOST: usize = CARDS.0 * CARDS.1 - 1;

/// Where the things of one person are.
pub fn home(dir: &Path, id: &str) -> PathBuf {
    if id.is_empty() { dir.into() } else { dir.join("profiles").join(id) }
}

/// A file that may not be there. What is wrong with a damaged one is added to `problems`.
fn read<T: serde::de::DeserializeOwned>(p: &Path, problems: &mut Vec<Problem>) -> Option<T> {
    crate::library::read_kept(p).unwrap_or_else(|e| {
        problems.push(e);
        None
    })
}

pub fn load(dir: &Path, problems: &mut Vec<Problem>) -> People {
    let mut p: People = read(&dir.join("profiles.json"), problems).unwrap_or_default();
    // The names of folders, so nothing that leads somewhere else.
    let safe = |id: &str| id.len() < 12 && id.bytes().all(|b| b.is_ascii_digit());
    p.list.retain(|x| x.id.is_empty() || safe(&x.id) && home(dir, &x.id).is_dir());
    let mut seen = std::collections::HashSet::new();
    p.list.retain(|x| seen.insert(x.id.clone()));
    if !p.list.iter().any(|x| x.id.is_empty()) {
        p.list.insert(0, Person::default());
    }
    p.list.truncate(MOST);
    if !p.list.iter().any(|x| x.id == p.current) {
        p.current.clear();
    }
    p.auto = p.auto.filter(|a| p.list.iter().any(|x| x.id == *a));
    if let Some(a) = &p.auto {
        p.current = a.clone();
    }
    p
}

/// What belongs to the PC rather than to a person.
fn shared(from: &Settings, to: Settings) -> Settings {
    let f = from.clone();
    Settings {
        fullscreen: f.fullscreen,
        download_artwork: f.download_artwork,
        steamgriddb_key: f.steamgriddb_key,
        steam_key: f.steam_key,
        startup: f.startup,
        boot: f.boot,
        startup_exe: f.startup_exe,
        startup_listed: f.startup_listed,
        tube_skip: f.tube_skip,
        check_updates: f.check_updates,
        update_skip: f.update_skip,
        screen: f.screen,
        place: f.place,
        ..to
    }
}

/// Without what belongs to the PC, keys among it.
pub fn personal(s: &Settings) -> Settings {
    shared(&Settings::default(), s.clone())
}

/// Nothing if this is the first start.
pub fn settings(dir: &Path, id: &str, problems: &mut Vec<Problem>) -> Option<Settings> {
    let first: Option<Settings> = read(&dir.join("settings.json"), problems);
    if id.is_empty() {
        return first;
    }
    Some(shared(&first.unwrap_or_default(), read(&home(dir, id).join("settings.json"), problems).unwrap_or_default()))
}

pub fn save_settings(dir: &Path, id: &str, s: &Settings) -> Result<(), String> {
    if !id.is_empty() {
        crate::library::save(&home(dir, id).join("settings.json"), s)?;
        // The first one's own choices are in there too, so a damaged file is not simply replaced.
        let first: Settings = crate::library::read_kept(&dir.join("settings.json")).map_err(|p| p.words())?.unwrap_or_default();
        return crate::library::save(&dir.join("settings.json"), &shared(s, first));
    }
    crate::library::save(&dir.join("settings.json"), s)
}

pub fn book(dir: &Path, id: &str) -> Result<Book, Problem> {
    crate::library::read_kept(&home(dir, id).join("library.json")).map(Option::unwrap_or_default)
}

/// Make a folder for someone new. They start with the look of the launcher, but in the language and
/// with the size of letters that are in use now.
pub fn add(dir: &Path, people: &mut People, name: &str, now: &Settings) -> Result<String, String> {
    let taken = |n: &usize| people.list.iter().any(|p| p.id == n.to_string()) || home(dir, &n.to_string()).exists();
    let n = (2..).find(|n| !taken(n)).unwrap_or(2);
    let id = n.to_string();
    fs::create_dir_all(home(dir, &id).join("tiles")).map_err(|e| e.to_string())?;
    let s = Settings {
        gamertag: name.into(),
        accent: ACCENTS[(n - 1) * 5 % ACCENTS.len()].1,
        background: "silver".into(),
        language: now.language.clone(),
        text_size: now.text_size,
        high_contrast: now.high_contrast,
        motion: now.motion,
        clock_24: now.clock_24,
        buttons: now.buttons,
        ..Default::default()
    };
    crate::library::save(&home(dir, &id).join("settings.json"), &s)?;
    people.list.push(Person { id: id.clone(), name: name.into(), ..Default::default() });
    Ok(id)
}

/// Take someone off the list. Their folder is kept, out of the way.
pub fn remove(dir: &Path, people: &mut People, id: &str) -> Result<(), String> {
    if id.is_empty() {
        return Err("the first profile stays".into());
    }
    let away = dir.join("profiles").join("removed");
    fs::create_dir_all(&away).map_err(|e| e.to_string())?;
    let name = people.list.iter().find(|p| p.id == id).map_or("", |p| &p.name);
    let name = crate::looks::file_name(name);
    let to = (0..).map(|n| away.join(if n == 0 { name.clone() } else { format!("{name} {n}") })).find(|p| !p.exists()).unwrap();
    fs::rename(home(dir, id), to).map_err(|e| e.to_string())?;
    people.list.retain(|p| p.id != id);
    if people.auto.as_deref() == Some(id) {
        people.auto = None;
    }
    if people.current == id {
        people.current.clear();
    }
    Ok(())
}

impl State {
    /// The very first start: choose who is signing in.
    pub fn open_welcome(&mut self, now: f64) {
        self.open_people(now);
        self.welcome = true;
    }

    pub fn welcome_choices(&self) -> Vec<Welcome> {
        let steam = self.profile.is_some().then_some(Welcome::Steam);
        steam.into_iter().chain([Welcome::Default, Welcome::Create]).collect()
    }

    /// How many cards the screen with the profiles has.
    pub(crate) fn people_cards(&self) -> usize {
        if self.welcome { self.welcome_choices().len() } else { (self.people.list.len() + 1).min(MOST) }
    }

    /// Start with this name, or with Steam's if it is empty.
    pub(crate) fn welcome_as(&mut self, name: String, now: f64) {
        self.welcome = false;
        let plain = !name.is_empty();
        self.settings.gamertag = name;
        let id = self.people.current.clone();
        if let Some(p) = self.people.list.iter_mut().find(|p| p.id == id) {
            p.plain = plain;
        }
        self.note_name();
        self.pop_screen(now);
        self.fx.extend([Effect::SaveSettings, Effect::SavePeople, Effect::SteamPicture]);
        self.signing_in(now);
    }

    /// Their Steam picture is wanted after all.
    pub(crate) fn wants_steam(&mut self) {
        let id = self.people.current.clone();
        if let Some(p) = self.people.list.iter_mut().find(|p| p.id == id && p.plain) {
            p.plain = false;
            self.fx.push(Effect::SavePeople);
        }
    }

    pub(crate) fn open_people(&mut self, now: f64) {
        self.welcome = false;
        let sel = self.people.list.iter().position(|p| p.id == self.people.current).unwrap_or(0);
        self.push_screen(Screen::People(List { sel, scroll: Tween::fixed(0.0), opened: now }), now);
    }

    /// Nobody is playing until someone is chosen. What is open stays open.
    pub(crate) fn sign_out(&mut self, now: f64) {
        self.signed_out = true;
        self.leave_screens(now);
        self.say("Signed out", now);
    }

    pub(crate) fn create_person(&mut self, now: f64) {
        if self.people.list.len() < MOST {
            self.open_entry(EntryFor::Person, String::new(), now);
        }
    }

    pub fn person_name(&self, i: usize) -> String {
        let p = &self.people.list[i];
        match p {
            _ if p.id == self.people.current => self.gamertag(),
            _ if !p.name.is_empty() => p.name.clone(),
            _ => crate::platform::user_name(),
        }
    }

    /// The name on the list follows the one in the settings.
    pub fn note_name(&mut self) {
        let name = self.gamertag();
        let id = self.people.current.clone();
        if let Some(p) = self.people.list.iter_mut().find(|p| p.id == id && p.name != name) {
            p.name = name;
            if self.people.list.len() > 1 {
                self.fx.push(Effect::SavePeople);
            }
        }
    }

    pub(crate) fn people_input(&mut self, a: Action, sel: usize, now: f64) {
        if self.welcome {
            let Some(&choice) = self.welcome_choices().get(sel).filter(|_| a == Action::Activate) else { return };
            self.play(Sound::Select);
            return match choice {
                Welcome::Steam => self.welcome_as(String::new(), now),
                Welcome::Default => self.welcome_as(crate::platform::user_name(), now),
                Welcome::Create => self.open_entry(EntryFor::Person, String::new(), now),
            };
        }
        match (a, self.people.list.get(sel).cloned()) {
            (Action::Activate, None) => {
                self.play(Sound::Select);
                self.open_entry(EntryFor::Person, String::new(), now);
            }
            (Action::Activate, Some(p)) => {
                self.play(Sound::Select);
                if p.id == self.people.current {
                    if std::mem::take(&mut self.signed_out) {
                        self.signing_in(now);
                    }
                    self.leave_screens(now);
                } else {
                    self.fx.push(Effect::Switch(p.id));
                }
            }
            (Action::Details, Some(p)) if !p.id.is_empty() => {
                self.play(Sound::Select);
                self.question = Some(Question {
                    title: t!("Remove {}?", self.person_name(sel)),
                    text: t!("Their pins, history and theme go to the folder profiles\\removed in the data folder. Games are not touched."),
                    answers: vec![("Remove", Answer::RemovePerson(p.id)), ("Keep it", Answer::Nothing)],
                    sel: 1,
                    opened: now,
                });
            }
            (Action::Details, Some(_)) => self.say("The first profile cannot be removed", now),
            _ => {}
        }
    }

    /// Someone is no longer on the list.
    pub fn people_changed(&mut self) {
        let last = self.people.list.len();
        if let Some(Screen::People(l)) = self.screens.last_mut() {
            l.sel = l.sel.min(last);
        }
    }

    /// The dashboard as someone else has it.
    pub fn become_person(&mut self, id: String, settings: Settings, book: Book, now: f64) {
        self.leave_screens(now);
        self.leaving = None;
        self.signed_out = false;
        (self.settings, self.book, self.people.current) = (settings, book, id);
        self.kept.clear();
        self.shows.clear();
        self.history_changed();
        self.note_name();
        self.signing_in(now);
        let key = if self.settings.start_section.is_empty() { "home" } else { &self.settings.start_section };
        if let Some(i) = self.layout.tabs.iter().position(|t| t.key == key) {
            self.go_tab(i, now);
        }
        self.entrance.start = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::{games, state};

    #[test]
    fn everyone_has_their_own_and_nothing_is_lost() {
        let dir = std::env::temp_dir().join(format!("rx360-people-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        assert!(settings(&dir, "", &mut vec![]).is_none(), "a first start");
        let mut first = Settings { gamertag: "Ann".into(), boot: true, steam_key: "k".into(), text_size: 120, ..Default::default() };
        save_settings(&dir, "", &first).unwrap();
        let before = fs::read(dir.join("settings.json")).unwrap();

        let mut p = load(&dir, &mut vec![]);
        assert_eq!((p.list.len(), p.current.as_str()), (1, ""));
        let id = add(&dir, &mut p, "Ben: 2", &first).unwrap();
        let mut s = settings(&dir, &id, &mut vec![]).unwrap();
        assert_eq!((s.gamertag.as_str(), s.boot, s.steam_key.as_str(), s.text_size), ("Ben: 2", true, "k", 120));
        assert_ne!(s.accent, first.accent);
        assert_eq!(fs::read(dir.join("settings.json")).unwrap(), before, "adding someone changes nothing for the first");
        // What is about the PC changes for everyone, and the rest does not.
        (s.fullscreen, s.accent) = (false, [1, 2, 3]);
        save_settings(&dir, &id, &s).unwrap();
        first.fullscreen = false;
        assert_eq!(settings(&dir, "", &mut vec![]), Some(first));
        assert_eq!(settings(&dir, &id, &mut vec![]), Some(s));

        p.current = id.clone();
        crate::library::save(&dir.join("profiles.json"), &p).unwrap();
        assert_eq!(load(&dir, &mut vec![]).current, id);
        remove(&dir, &mut p, &id).unwrap();
        assert!(p.current.is_empty() && dir.join("profiles/removed/Ben 2/settings.json").is_file());
        assert!(remove(&dir, &mut p, "").is_err());
        fs::write(dir.join("profiles.json"), r#"{"current":"..","list":[{"id":"..","name":"x"},{"id":"9","name":"gone"}]}"#).unwrap();
        assert_eq!(load(&dir, &mut vec![]), People::default(), "a folder is only ever one in profiles");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn auto_sign_in_goes_before_whoever_was_last_and_nobody_is_asked() {
        let dir = std::env::temp_dir().join(format!("rx360-people-auto-{}", std::process::id()));
        fs::create_dir_all(dir.join("profiles/2")).unwrap();
        let mut p = People::default();
        p.list.push(Person { id: "2".into(), ..Default::default() });
        assert!(p.should_ask());
        (p.auto, p.current) = (Some(String::new()), "2".into());
        crate::library::save(&dir.join("profiles.json"), &p).unwrap();
        let p = load(&dir, &mut vec![]);
        assert!(p.current.is_empty() && !p.should_ask());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_first_start_offers_steam_a_default_and_a_new_profile() {
        let mut s = state();
        assert_eq!(s.welcome_choices(), [Welcome::Default, Welcome::Create], "no Steam on this PC");
        s.profile = Some(crate::state::Profile { name: "Ann".into(), picture: None });
        s.open_welcome(1.0);
        s.input(Action::Activate, 2.0);
        assert!(s.screens.is_empty() && !s.people.list[0].plain && s.gamertag() == "Ann");
        assert!(s.take_effects().contains(&Effect::SavePeople), "so it is not asked again");

        s.open_welcome(10.0);
        s.input(Action::Right, 10.0);
        s.input(Action::Activate, 10.0);
        assert!(s.people.list[0].plain && s.gamertag() == crate::platform::user_name());

        s.open_welcome(20.0);
        s.input(Action::Right, 20.0);
        s.input(Action::Right, 20.0);
        s.input(Action::Activate, 20.0);
        "Bo".chars().for_each(|c| s.type_char(c));
        s.finish_entry(21.0);
        assert!(s.people.list.len() == 1 && s.people.list[0].plain && s.gamertag() == "Bo" && s.screens.is_empty());
    }

    #[test]
    fn someone_else_starts_with_a_history_of_their_own() {
        let mut s = state();
        s.set_games(games(4));
        s.people.list.push(Person { id: "2".into(), name: "Ben".into(), ..Default::default() });
        assert_eq!(s.item(s.recent[0]).title, "G003");
        s.open_people(1.0);
        s.input(Action::Right, 1.0);
        s.input(Action::Activate, 2.0);
        assert!(s.take_effects().contains(&Effect::Switch("2".into())));
        let mut book = Book::default();
        book.opened.insert("steam://rungameid/1".into(), 5);
        s.become_person("2".into(), Settings { gamertag: "Ben".into(), ..Default::default() }, book, 3.0);
        assert!(s.screens.is_empty());
        assert_eq!((s.item(s.recent[0]).title.as_str(), s.games[3].last_played), ("G001", 0));
        s.become_person(String::new(), Settings::default(), Book::default(), 4.0);
        assert_eq!((s.item(s.recent[0]).title.as_str(), s.games[3].last_played), ("G003", 3));
    }

    #[test]
    fn damaged_files_are_kept_and_said() {
        let dir = std::env::temp_dir().join(format!("rx360-people-damaged-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("profiles/2")).unwrap();
        fs::write(dir.join("profiles.json"), "{").unwrap();
        fs::write(dir.join("settings.json"), "not this").unwrap();
        let mut problems = vec![];
        assert_eq!(load(&dir, &mut problems), People::default());
        assert!(settings(&dir, "", &mut problems).is_none());
        assert_eq!(problems.len(), 2, "{problems:?}");
        save_settings(&dir, "", &Settings::default()).unwrap();
        assert_eq!(fs::read_to_string(dir.join("settings-damaged.json")).unwrap(), "not this");
        assert_eq!(fs::read_to_string(dir.join("profiles-damaged.json")).unwrap(), "{");

        // Someone else's change does not write over the first one's damaged file either.
        fs::write(dir.join("settings.json"), "nor this").unwrap();
        assert!(save_settings(&dir, "2", &Settings::default()).is_err());
        assert_eq!(fs::read_to_string(dir.join("settings-damaged-2.json")).unwrap(), "nor this");
        fs::remove_dir_all(dir).unwrap();
    }
}
