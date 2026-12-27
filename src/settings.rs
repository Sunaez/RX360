//! The menus behind the tiles of the settings section: what is in each, and what it does.
use crate::{
    anim::Tween,
    audio::{Sound, SoundSet},
    friends::Stage,
    library::Game,
    lists::{EntryFor, File, Keys, List, Purpose},
    shelf::{Screen, Show, Which},
    state::{ACCENTS, Effect, Settings, State, THEMES, TileAction, TileStyle},
};
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Page {
    Personalise,
    Profile,
    Sound,
    Display,
    Library,
    Startup,
    System,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item {
    Background,
    Picture,
    Dim,
    Accent,
    Style,
    Brands,
    Reset,
    Gamertag,
    GamerPicture,
    UseSteam,
    SteamProfile,
    Friends,
    Sounds,
    SoundSet,
    Volume,
    Listen,
    OwnSounds,
    Fullscreen,
    Hide,
    Clock,
    Clock24,
    Meter,
    Artwork,
    GridKey,
    AddGame,
    AddApp,
    Hidden,
    Rescan,
    Startup,
    Boot,
    DataFolder,
    Website,
    About,
    Exit,
}

impl Page {
    #[cfg(test)]
    pub const ALL: [Page; 7] = [Page::Personalise, Page::Profile, Page::Sound, Page::Display, Page::Library, Page::Startup, Page::System];

    pub fn title(self) -> &'static str {
        match self {
            Page::Personalise => "personalise",
            Page::Profile => "profile",
            Page::Sound => "sounds",
            Page::Display => "display",
            Page::Library => "games & apps",
            Page::Startup => "start-up",
            Page::System => "system",
        }
    }

    pub fn items(self) -> &'static [Item] {
        use Item::*;
        match self {
            Page::Personalise => &[Background, Picture, Dim, Accent, Style, Brands, Reset],
            Page::Profile => &[GamerPicture, Gamertag, UseSteam, SteamProfile, Friends],
            Page::Sound => &[SoundSet, Volume, Sounds, Listen, OwnSounds],
            Page::Display => &[Fullscreen, Hide, Clock, Clock24, Meter],
            Page::Library => &[Artwork, GridKey, AddGame, AddApp, Hidden, Rescan],
            Page::Startup => &[Startup, Boot],
            Page::System => &[DataFolder, Website, About, Exit],
        }
    }
}

pub struct Shown {
    pub label: &'static str,
    pub value: String,
    pub help: &'static str,
    /// Left and right go through its values.
    pub steps: bool,
    pub icon: &'static str,
}

const STYLES: [(&str, TileStyle); 3] = [("Gradient", TileStyle::Gradient), ("Flat", TileStyle::Flat), ("Glass", TileStyle::Glass)];
const VOLUMES: [u8; 5] = [20, 40, 60, 80, 100];
const WEBSITE: &str = "https://github.com/Sunaez/RX360";

fn step<T: PartialEq>(all: &[T], now: &T, forward: bool) -> usize {
    let n = all.len();
    let i = all.iter().position(|x| x == now).unwrap_or(0);
    if forward { (i + 1) % n } else { (i + n - 1) % n }
}

impl State {
    pub(crate) fn open_page(&mut self, p: Page, now: f64) {
        self.push_screen(Screen::Settings(p, List { sel: 0, scroll: Tween::fixed(0.0), opened: now }), now);
    }

    /// Every background to choose from: its key in the settings, and its name.
    fn backgrounds() -> Vec<(String, &'static str)> {
        let own = [("picture".to_string(), "My picture"), ("game".to_string(), "Last game played")];
        THEMES.iter().map(|t| (t.0.to_lowercase(), t.0)).chain(own).collect()
    }

    /// How a row of a settings menu looks now.
    pub fn show_item(&self, i: Item) -> Shown {
        let s = &self.settings;
        let on = |b: bool| if b { "On" } else { "Off" }.to_string();
        let key = |k: &str| if k.is_empty() { "Not set" } else { "Added" }.to_string();
        let none = String::new;
        let (icon, label, value, help) = match i {
            Item::Background => {
                let name = Self::backgrounds().into_iter().find(|b| b.0 == s.background).map_or(THEMES[0].0, |b| b.1);
                ("brush", "Background", name.into(), "")
            }
            Item::Picture => ("folder", "Choose my picture", none(), ""),
            Item::Dim => ("brush", "Darken pictures", format!("{}%", s.background_dim), ""),
            Item::Accent => ("grid", "Tile colour", self.accent_index().map_or("Custom", |i| ACCENTS[i].0).into(), ""),
            Item::Style => ("grid", "Tile style", STYLES.iter().find(|x| x.1 == s.tile_style).unwrap().0.into(), ""),
            Item::Brands => ("brush", "Apps in their own colours", on(s.brand_colours), ""),
            Item::Reset => ("refresh", "Back to the original look", none(), ""),
            Item::Gamertag => ("pencil", "Name", self.gamertag(), "Your name on Steam, unless you type another one here. Leave it empty to go back to Steam's."),
            Item::GamerPicture => ("person", "Gamer picture", none(), "Choose from Xbox 360 and Xbox One pictures, those of games, or a picture of your own."),
            Item::UseSteam => ("refresh", "Use my Steam name and picture", none(), "Goes back to the name and picture of your Steam account. A picture you chose before is kept in the data folder."),
            Item::SteamProfile => ("globe", "Open my Steam profile", none(), "Change your name and picture on Steam itself. They show up here the next time you sign in to Steam."),
            Item::Friends => {
                let value = match self.friends.stage {
                    Stage::Ready => format!("{} online", self.friends.online.len()),
                    Stage::NoKey | Stage::Refused => "Not set up".into(),
                    _ => none(),
                };
                ("people", "Steam friends", value, "See which of your friends are online, and what they are playing.")
            }
            Item::Sounds => ("sound", "Sounds", on(s.sounds), "The sounds this launcher makes. Games and music are not affected."),
            Item::SoundSet => ("note", "Style", s.sound_set.name().into(), s.sound_set.about()),
            Item::Volume => ("sound", "Volume", format!("{}%", s.sound_volume), "How loud the launcher's own sounds are."),
            Item::Listen => ("resume", "Listen to them all", none(), "Plays every sound of this style, one after another."),
            Item::OwnSounds => ("folder", "Add my own sounds", none(), "Opens a folder for WAV, MP3 or OGG files. The note inside says what to call them. Then choose the style My own."),
            Item::Fullscreen => ("screen", "Full screen", on(s.fullscreen), "Fill the whole screen, or show the dashboard in a window."),
            Item::Hide => ("down", "Hide when a game starts", on(s.minimise_on_launch), "Gets out of the way of the game. The Guide button still works."),
            Item::Clock => ("clock", "Clock", on(s.show_clock), "Show the time on the dashboard."),
            Item::Clock24 => ("clock", "24-hour clock", on(s.clock_24), "20:45 instead of 8:45 PM."),
            Item::Meter => ("info", "Frame rate counter", on(self.meter.is_some()), "Shows how smoothly the dashboard runs on this screen. F3 does the same."),
            Item::Artwork => ("film", "Download artwork", on(s.download_artwork), "Looks online for covers and pictures that are not on this PC."),
            Item::GridKey => ("brush", "SteamGridDB key", key(&s.steamgriddb_key), "Lets you search SteamGridDB for artwork. Copy your key from its website, then press A here."),
            Item::AddGame => ("plus", "Add a game", none(), "Any program or shortcut on this PC can be a game."),
            Item::AddApp => ("plus", "Add an app", none(), "For apps that Windows does not list."),
            Item::Hidden => ("hide", "Hidden games and apps", self.book.hidden.len().to_string(), "Shows what you have hidden, so that you can bring it back."),
            Item::Rescan => ("refresh", "Look for games and apps again", none(), "After installing something, or to fetch artwork that is missing."),
            Item::Startup => ("clock", "Start with Windows", on(s.startup), "Waits in the background from the moment you sign in, so that the Guide button works right away."),
            Item::Boot => ("play", "Open the dashboard at start-up", on(s.boot), "Opens the dashboard a few seconds after you sign in to Windows."),
            Item::DataFolder => ("folder", "Open the data folder", none(), "Settings, artwork and pictures of your own are kept there."),
            Item::Website => ("globe", "RX360 on GitHub", none(), "New versions, help and the source code."),
            Item::About => ("info", "Version", env!("CARGO_PKG_VERSION").into(), "RX360, after DashX360 by zivvoz."),
            Item::Exit => ("power", "Exit", none(), "Turns the launcher off. The Guide button does nothing until it is started again."),
        };
        use Item::*;
        let steps = matches!(
            i,
            Background | Dim | Accent | Style | Brands | Sounds | SoundSet | Volume | Fullscreen | Hide | Clock | Clock24 | Meter | Artwork | Startup | Boot
        );
        Shown { label, value, help, steps, icon }
    }

    /// Left or right on a row.
    pub(crate) fn change_item(&mut self, i: Item, forward: bool, now: f64) {
        let s = &mut self.settings;
        match i {
            Item::Background => {
                let all = Self::backgrounds();
                let keys: Vec<&String> = all.iter().map(|b| &b.0).collect();
                s.background = keys[step(&keys, &&s.background, forward)].clone();
            }
            Item::Dim => {
                let all = [0, 20, 40, 60, 80];
                s.background_dim = all[step(&all, &s.background_dim, forward)];
            }
            Item::Accent => {
                let all = ACCENTS.map(|a| a.1);
                s.accent = all[step(&all, &s.accent, forward)];
            }
            Item::Style => {
                let all = STYLES.map(|x| x.1);
                s.tile_style = all[step(&all, &s.tile_style, forward)];
            }
            Item::Brands => s.brand_colours = !s.brand_colours,
            Item::Clock => s.show_clock = !s.show_clock,
            Item::Clock24 => {
                s.clock_24 = !s.clock_24;
                self.fx.push(Effect::Clock);
            }
            Item::Hide => s.minimise_on_launch = !s.minimise_on_launch,
            Item::Sounds => s.sounds = !s.sounds,
            Item::SoundSet => {
                s.sound_set = SoundSet::ALL[step(&SoundSet::ALL, &s.sound_set, forward)];
                s.sounds = true;
                self.fx.extend([Effect::Sounds, Effect::SaveSettings]);
                // The one that says most about a set.
                return self.play(Sound::Select);
            }
            Item::Volume => {
                let at = VOLUMES.iter().position(|v| *v >= s.sound_volume).unwrap_or(VOLUMES.len() - 1);
                s.sound_volume = VOLUMES[if forward { (at + 1).min(VOLUMES.len() - 1) } else { at.saturating_sub(1) }];
                self.fx.push(Effect::Sounds);
            }
            Item::Meter => self.meter = if self.meter.is_some() { None } else { Some("Measuring".into()) },
            Item::Fullscreen => return self.run(TileAction::Fullscreen, now),
            Item::Artwork => return self.run(TileAction::Artwork, now),
            Item::Startup => return self.run(TileAction::Startup, now),
            Item::Boot => return self.run(TileAction::Boot, now),
            _ => return,
        }
        self.play(Sound::Focus);
        self.fx.push(Effect::SaveSettings);
    }

    /// A on a row.
    pub(crate) fn use_item(&mut self, i: Item, now: f64) {
        // Louder and louder, then quiet again, for when there is only one button to press.
        if i == Item::Volume && self.settings.sound_volume >= 100 {
            self.settings.sound_volume = VOLUMES[0];
            self.fx.extend([Effect::Sounds, Effect::SaveSettings]);
            return self.play(Sound::Focus);
        }
        if self.show_item(i).steps {
            return self.change_item(i, true, now);
        }
        self.play(Sound::Select);
        match i {
            Item::Picture => self.fx.push(Effect::Choose(File::Background)),
            Item::GamerPicture => self.open_gamer(now),
            Item::Gamertag => {
                let g = self.gamertag();
                self.open_entry(EntryFor::Gamertag, g, now);
            }
            Item::UseSteam => {
                self.settings.gamertag.clear();
                self.fx.extend([Effect::SaveSettings, Effect::SteamPicture]);
                self.say(if self.profile.is_some() { "Using your Steam name and picture" } else { "No Steam account was found on this PC" }, now);
            }
            Item::SteamProfile => self.run(TileAction::Open("steam://url/SteamIDMyProfile".into()), now),
            Item::Friends => self.open_friends(now),
            Item::Listen => self.fx.push(Effect::Listen),
            Item::OwnSounds => self.fx.push(Effect::SoundFolder),
            Item::GridKey => self.fx.push(Effect::PasteKey(Keys::SteamGridDb)),
            Item::AddGame => self.open_chooser(Purpose::AddGame, now),
            Item::AddApp => self.open_chooser(Purpose::AddApp, now),
            Item::Hidden => {
                let hidden = |v: &[Game]| v.iter().any(|g| self.is_hidden(g));
                let which = if !hidden(&self.games) && hidden(&self.apps) { Which::Apps } else { Which::Games };
                self.shows.insert(which, Show::Hidden);
                let shelf = self.a_shelf(which, now);
                self.push_screen(Screen::Shelf(shelf), now);
            }
            Item::Rescan => self.run(TileAction::Rescan, now),
            Item::DataFolder => self.run(TileAction::DataFolder, now),
            Item::Website => self.run(TileAction::Open(WEBSITE.into()), now),
            Item::About => self.run(TileAction::About, now),
            Item::Exit => self.run(TileAction::Exit, now),
            Item::Reset => {
                let d = Settings::default();
                let s = &mut self.settings;
                (s.background, s.background_dim, s.accent) = (THEMES[0].0.to_lowercase(), d.background_dim, d.accent);
                (s.tile_style, s.brand_colours) = (d.tile_style, d.brand_colours);
                self.say("The original look is back", now);
                self.fx.push(Effect::SaveSettings);
            }
            _ => {}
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
    use crate::state::{Action, tests::{games, state}};

    #[test]
    fn the_look_changes_at_once_and_can_be_reset() {
        let mut s = state();
        s.open_page(Page::Personalise, 1.0);
        assert_eq!(s.backdrop(None), Err(THEMES[0].1));
        assert_eq!(s.backdrop(Some("mine.png".into())), Ok("mine.png".into()), "a picture from before 0.5 still shows");
        s.input(Action::Right, 2.0);
        assert_eq!(s.backdrop(Some("mine.png".into())), Err(THEMES[1].1));
        s.input(Action::Left, 3.0);
        s.input(Action::Left, 3.0);
        assert_eq!(s.show_item(Item::Background).value, "Last game played");
        let mut g = games(2);
        g[1].wide = Some("wide.jpg".into());
        s.set_games(g);
        assert_eq!(s.backdrop(None), Ok("wide.jpg".into()));
        for i in [Item::Accent, Item::Style, Item::Brands, Item::Dim] {
            let before = s.show_item(i).value;
            s.change_item(i, true, 4.0);
            assert_ne!(s.show_item(i).value, before);
        }
        s.input(Action::JumpNext, 5.0);
        s.input(Action::Activate, 5.0);
        let d = Settings::default();
        assert_eq!((s.settings.accent, s.settings.tile_style, s.settings.brand_colours), (d.accent, d.tile_style, true));
        assert_eq!(s.backdrop(None), Err(THEMES[0].1));
    }

    #[test]
    fn the_settings_section_is_two_rows_of_menus() {
        let mut s = state();
        let tab = s.layout.tabs.iter().position(|t| t.key == "settings").unwrap();
        let mut rows: Vec<f64> = s.layout.tabs[tab].tiles.iter().map(|t| t.rect[1]).collect();
        rows.dedup();
        assert_eq!(rows.len(), 2);
        let mut found = vec![];
        for n in 0..s.layout.tabs[tab].tiles.len() {
            s.go_tab(tab, 1.0);
            s.set_focus(n, 1.0);
            if s.focused_tile().action == TileAction::Exit {
                continue;
            }
            s.input(Action::Activate, 1.0);
            let Some(Screen::Settings(p, _)) = s.screens.last() else { panic!("{} opens no menu", s.focused_tile().label) };
            found.push(*p);
            s.input(Action::Back, 2.0);
            assert!(s.screens.is_empty());
        }
        assert_eq!(found, Page::ALL, "and each has its own tile");
    }

    /// People made their own from the one that came with 0.5.
    #[test]
    fn layouts_from_before_the_menus_still_work() {
        let old = ["personalise", "fullscreen", "sounds", "minimise", "startup", "boot", "artwork", "rescan", "data_folder", "accent", "about", "exit"];
        let tiles: Vec<String> = old.iter().map(|a| format!(r#"{{"id": "s.{a}", "label": "{a}", "rect": [0, 0, 100, 100], "icon": "gear", "action": "{a}"}}"#)).collect();
        let l = crate::state::Layout::parse(&format!(r#"{{"tabs": [{{"key": "settings", "title": "settings", "tiles": [{}]}}]}}"#, tiles.join(","))).unwrap();
        assert_eq!(l.tabs[0].tiles.len(), old.len());
    }

    /// Everything on every page has a name and an icon, says what it does, and does something.
    #[test]
    fn every_row_does_something() {
        for p in Page::ALL {
            for (n, &i) in p.items().iter().enumerate() {
                let mut s = state();
                s.settings.minimise_on_launch = false;
                s.open_page(p, 1.0);
                for _ in 0..n {
                    s.input(Action::Down, 1.5);
                }
                s.take_effects();
                let before = s.show_item(i);
                assert!(crate::images::has_icon(before.icon) && !before.label.is_empty(), "{i:?}");
                assert!(p == Page::Personalise || before.help.len() > 10, "{i:?} explains itself");
                s.input(Action::Activate, 2.0);
                let did = s.take_effects().iter().any(|e| !matches!(e, Effect::Play(_)));
                assert!(did || s.screens.len() > 1 || s.toast.is_some() || s.entry.is_some() || s.show_item(i).value != before.value, "{i:?}");
                if before.steps && i != Item::Volume {
                    assert_ne!(s.show_item(i).value, before.value, "{i:?}");
                }
            }
        }
    }

    #[test]
    fn the_volume_stops_at_both_ends() {
        let mut s = state();
        for _ in 0..9 {
            s.change_item(Item::Volume, false, 1.0);
        }
        assert_eq!(s.settings.sound_volume, 20);
        for want in [40, 60, 80, 100, 20] {
            s.use_item(Item::Volume, 1.0);
            assert_eq!(s.settings.sound_volume, want);
        }
    }

    #[test]
    fn hidden_games_are_easy_to_find_again() {
        let mut s = state();
        s.set_games(games(4));
        s.book.hidden = vec!["steam://rungameid/2".into()];
        s.refresh();
        s.open_page(Page::Library, 1.0);
        s.use_item(Item::Hidden, 1.0);
        let v = s.shelf().unwrap();
        assert_eq!((v.view.len(), s.item(v.view[0]).title.as_str()), (1, "G002"));
        s.input(Action::Back, 2.0);
        assert!(matches!(s.screens.last(), Some(Screen::Settings(Page::Library, _))));
    }
}
