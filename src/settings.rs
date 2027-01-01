//! The menus behind the tiles of the settings section: what is in each, and what it does.
use crate::{
    anim::Tween,
    audio::{Sound, SoundSet},
    friends::Stage,
    library::Game,
    lists::{Answer, EntryFor, File, Keys, List, Purpose, Question},
    looks::{self, ACCENTS, Buttons, Corners, DateStyle, GuideColours, Look, Motion, Names, Pattern, Pause, Selected, Sites, THEMES},
    shelf::{Screen, Show, Which},
    state::{Effect, Own, Settings, State, TileAction, TileStyle},
    t,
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
    Language,
    Access,
    Library,
    Launching,
    Startup,
    System,
    Xbox,
    Ps2,
    Ps3,
    /// What there is to open in Steam. Its tile is with the apps.
    Steam,
    /// The choices for one Xbox 360 game, and a profile to fill in. They have no tile.
    XboxGame,
    Ps2Game,
    Ps3Game,
    XboxProfile,
    /// Someone new.
    NewPerson,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item {
    Theme,
    SaveTheme,
    Background,
    OwnBackground,
    Picture,
    Pattern,
    Dim,
    Accent,
    OwnAccent,
    Style,
    Opacity,
    Corners,
    Gap,
    Selected,
    Names,
    Brands,
    GuideColours,
    ThemeFolder,
    Reset,
    People,
    AutoSignIn,
    Gamertag,
    GamerPicture,
    UseSteam,
    SteamProfile,
    SteamAccount,
    Friends,
    NewName,
    NewSteam,
    NewDone,
    Sounds,
    SoundSet,
    Volume,
    Listen,
    OwnSounds,
    Fullscreen,
    Screen,
    Clock,
    Date,
    Buttons,
    StartIn,
    Meter,
    Language,
    TextSize,
    Contrast,
    Motion,
    Notices,
    AddLanguage,
    LaunchScreen,
    Hide,
    Pause,
    ComeBack,
    Sites,
    ClearRecent,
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
    Update,
    AutoUpdate,
    Uninstall,
    LogFolder,
    Export,
    Import,
    Report,
    XboxGames,
    Ps2Games,
    Ps3Games,
    Xbox(crate::xbox::menu::Row),
    Ps2(crate::ps2::menu::Row),
    Ps3(crate::ps3::menu::Row),
    /// One of the places in Steam.
    Steam(usize),
}

/// The places in Steam: icon, name, what is there, and its address.
const STEAM: [[&str; 4]; 6] = [
    ["resume", "Open Steam", "Steam itself, with your whole library.", "steam://open/main"],
    ["bag", "Game Store", "Look for new games, and what is cheaper now.", "steam://store"],
    ["down", "Downloads", "What Steam is installing and updating now.", "steam://open/downloads"],
    ["film", "Screenshots", "The screenshots you took in games with Steam.", "steam://open/screenshots"],
    ["info", "Gaming News", "What is new in the games you have.", "steam://open/news"],
    ["gear", "Steam Settings", "The settings of Steam itself, such as where games are installed.", "steam://open/settings"],
];

impl Page {
    #[cfg(test)]
    pub const ALL: [Page; 14] = [
        Page::Personalise, Page::Profile, Page::Sound, Page::Display, Page::Language, Page::Library, Page::Xbox, Page::Ps2, Page::Ps3, Page::Launching, Page::Startup, Page::Access,
        Page::System, Page::Steam,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Page::Personalise => "personalise",
            Page::Profile => "profile",
            Page::Sound => "sounds",
            Page::Display => "display",
            Page::Language => "language",
            Page::Access => "accessibility",
            Page::Library => "games & apps",
            Page::Launching => "launching",
            Page::Startup => "start-up",
            Page::System => "system",
            Page::Xbox => "xbox 360 games",
            Page::Ps2 => "ps2 games",
            Page::Ps3 => "ps3 games",
            Page::Steam => "steam",
            Page::XboxGame | Page::Ps2Game | Page::Ps3Game => "",
            Page::XboxProfile => "xbox 360 profile",
            Page::NewPerson => "new profile",
        }
    }

    pub fn items(self) -> &'static [Item] {
        use Item::*;
        match self {
            Page::Personalise => &[
                Theme, Background, Pattern, Accent, Style, Corners, Opacity, Gap, Selected, Names, Brands, GuideColours, Picture, Dim, OwnBackground, OwnAccent, SaveTheme,
                ThemeFolder, Reset,
            ],
            Page::Profile => &[GamerPicture, Gamertag, SteamAccount, UseSteam, SteamProfile, Friends, People, AutoSignIn, Export, Import],
            Page::Sound => &[SoundSet, Volume, Sounds, Listen, OwnSounds],
            Page::Display => &[Fullscreen, Screen, Clock, Date, Buttons, StartIn, Notices, Meter],
            Page::Language => &[Language, AddLanguage],
            Page::Access => &[TextSize, Contrast, Motion],
            Page::Library => &[Artwork, GridKey, AddGame, AddApp, XboxGames, Ps2Games, Ps3Games, Hidden, ClearRecent, Rescan],
            Page::Launching => &[LaunchScreen, Hide, Pause, ComeBack, Sites],
            Page::Startup => &[Startup, Boot],
            Page::System => &[DataFolder, Website, About, Update, AutoUpdate, LogFolder, Report, Uninstall],
            Page::Steam => &[Steam(0), Steam(1), Steam(2), Steam(3), Steam(4), Steam(5)],
            Page::Xbox => crate::xbox::menu::ALL_GAMES,
            Page::XboxGame => crate::xbox::menu::ONE_GAME,
            Page::Ps2 => crate::ps2::menu::ALL_GAMES,
            Page::Ps2Game => crate::ps2::menu::ONE_GAME,
            Page::Ps3 => crate::ps3::menu::ALL_GAMES,
            Page::Ps3Game => crate::ps3::menu::ONE_GAME,
            Page::XboxProfile => crate::xbox::menu::FORM,
            Page::NewPerson => crate::accounts::FORM,
        }
    }
}

/// The value is in the language that is chosen already, unlike the rest.
pub struct Shown {
    pub label: &'static str,
    pub value: String,
    pub help: &'static str,
    /// Left and right go through its values.
    pub steps: bool,
    pub icon: &'static str,
}

const STYLES: [(&str, TileStyle); 4] = [("Gradient", TileStyle::Gradient), ("Flat", TileStyle::Flat), ("Glossy", TileStyle::Gloss), ("Glass", TileStyle::Glass)];
const VOLUMES: [u8; 5] = [20, 40, 60, 80, 100];
const OPACITIES: [u8; 5] = [100, 85, 70, 55, 40];
const GAPS: [(&str, u8); 4] = [("No gap", 0), ("Small", 3), ("Medium", 6), ("Large", 8)];
pub const TEXT_SIZES: [u8; 4] = [100, 110, 120, 130];
/// What the clock looks like: an example, whether it shows, and whether it goes up to 24.
const CLOCKS: [(&str, bool, bool); 3] = [("8:45 PM", true, false), ("20:45", true, true), ("Off", false, false)];
use crate::update::Stage as Updating;
const WEBSITE: &str = "https://github.com/Sunaez/RX360";

fn step<T: PartialEq>(all: &[T], now: &T, forward: bool) -> usize {
    let n = all.len();
    let i = all.iter().position(|x| x == now).unwrap_or(0);
    if forward { (i + 1) % n } else { (i + n - 1) % n }
}

impl State {
    pub(crate) fn open_page(&mut self, p: Page, now: f64) {
        if p == Page::Profile && self.must_sign_in(now) {
            return;
        }
        if p == Page::Display {
            self.fx.push(Effect::Screens);
        }
        self.push_screen(Screen::Settings(p, List { sel: 0, scroll: Tween::fixed(0.0), opened: now }), now);
    }

    /// Every background to choose from: its key in the settings, and its name.
    fn backgrounds() -> Vec<(String, &'static str)> {
        let own = [("own".to_string(), "My colour"), ("picture".to_string(), "My picture"), ("game".to_string(), "Last game played")];
        THEMES.iter().map(|t| (t.0.to_lowercase(), t.0)).chain(own).collect()
    }

    /// Every theme: those that come with the launcher, then the user's own.
    fn themes(&self) -> Vec<Look> {
        looks::built_in().into_iter().chain(self.looks.iter().cloned()).collect()
    }

    /// Every set of sounds there is to choose from, with the folder if it is one of the user's.
    fn sound_choices(&self) -> Vec<(SoundSet, String)> {
        let there = |s: &SoundSet| !SoundSet::ELSEWHERE.contains(s) || self.found_sounds.contains(s);
        let packs = self.sound_packs.iter().map(|p| (SoundSet::Own, p.clone()));
        SoundSet::ALL.into_iter().filter(there).map(|s| (s, String::new())).chain(packs).collect()
    }

    pub fn sound_name(&self) -> String {
        match (self.settings.sound_set, self.settings.sound_pack.as_str()) {
            (SoundSet::Own, p) if !p.is_empty() => p.into(),
            (s, _) => crate::lang::tr(s.name()).into_owned(),
        }
    }

    fn languages(&self) -> Vec<String> {
        [String::new()].into_iter().chain(crate::lang::LANGUAGES.iter().map(|l| l.0.to_string())).chain(self.languages.iter().cloned()).collect()
    }

    /// Every section to start in: its key in the settings, and its title.
    fn sections(&self) -> Vec<(String, String)> {
        self.layout.tabs.iter().map(|t| (t.key.clone(), t.title.clone())).collect()
    }

    /// Tell the drawing code that letters, words or the pace are different now.
    fn restyled(&mut self) {
        self.fx.push(Effect::Style);
    }

    /// How a row of a settings menu looks now.
    pub fn show_item(&self, i: Item) -> Shown {
        let s = &self.settings;
        let tr = |s: &str| crate::lang::tr(s).into_owned();
        let on = |b: bool| tr(if b { "On" } else { "Off" });
        let key = |k: &str| tr(if k.is_empty() { "Not set" } else { "Added" });
        let none = String::new;
        let (icon, label, value, help) = match i {
            Item::Background => {
                let name = Self::backgrounds().into_iter().find(|b| b.0 == s.background).map_or(THEMES[0].0, |b| b.1);
                ("brush", "Background", tr(name), "")
            }
            Item::Theme => {
                let now = Look::of(s);
                let name = self.themes().into_iter().find(|l| l.same(&now)).map_or_else(|| tr("Custom"), |l| tr(&l.name));
                ("brush", "Theme", name, "")
            }
            Item::SaveTheme => ("plus", "Save as my theme", none(), ""),
            Item::OwnBackground => ("pencil", "Background of any colour", looks::to_hex(s.own_background), ""),
            Item::OwnAccent => ("pencil", "Tiles of any colour", looks::to_hex(s.accent), ""),
            Item::Pattern => ("grid", "Pattern", tr(s.pattern.name()), ""),
            Item::Opacity => ("screen", "Solid tiles", format!("{}%", s.opacity), ""),
            Item::Corners => ("screen", "Corners", tr(s.corners.name()), ""),
            Item::Gap => ("grid", "Space between tiles", tr(GAPS.iter().rev().find(|g| g.1 <= s.gap).unwrap_or(&GAPS[0]).0), ""),
            Item::Selected => ("resume", "What is selected", tr(s.selected.name()), ""),
            Item::Names => ("pencil", "Names on tiles", tr(s.names.name()), ""),
            Item::GuideColours => ("person", "Colours of the Guide", tr(s.guide_colours.name()), ""),
            Item::ThemeFolder => ("folder", "Open the themes folder", none(), ""),
            Item::People => ("people", "Switch profile", self.people.list.len().to_string(), "Everyone can have pins, a history, a theme and a picture of their own. Games and apps are shared."),
            Item::AutoSignIn => ("person", "Auto Sign-In", on(self.people.auto.as_ref() == Some(&self.people.current)), "Signs you in without asking when RX360 starts. Only one profile on this PC can have it."),
            Item::Export => ("down", "Save my profile to a file", none(), "For another PC, or to be safe: your look, pins, history and pictures, and your saved games of the Xbox 360 and the PS2. Your keys stay here."),
            Item::Import => ("folder", "Add a profile from a file", none(), "Adds someone who was saved to a file on another PC, with their saved games. Nothing here is replaced without asking you."),
            Item::Picture => ("folder", "Choose my picture", none(), ""),
            Item::Dim => ("brush", "Darken pictures", format!("{}%", s.background_dim), ""),
            Item::Accent => ("grid", "Tile colour", tr(self.accent_index().map_or("Custom", |i| ACCENTS[i].0)), ""),
            Item::Style => ("grid", "Tile style", tr(STYLES.iter().find(|x| x.1 == s.tile_style).unwrap().0), ""),
            Item::Brands => ("brush", "Apps in their own colours", on(s.brand_colours), ""),
            Item::Reset => ("refresh", "Back to the original look", none(), ""),
            Item::Gamertag => ("pencil", "Name", self.gamertag(), "Your name on Steam, unless you type another one here. Leave it empty to go back to Steam's."),
            Item::GamerPicture => ("person", "Gamer picture", none(), "Choose from Xbox 360 and Xbox One pictures, those of games, or a picture of your own."),
            Item::UseSteam => ("refresh", "Use my Steam name and picture", none(), "Goes back to the name and picture of your Steam account. A picture you chose before is kept in the data folder."),
            Item::SteamProfile => ("globe", "Open my Steam profile", none(), "Change your name and picture on Steam itself. They show up here the next time you sign in to Steam."),
            Item::SteamAccount => ("globe", "Steam account", self.account_name(self.steam_id()), "Whose friends, achievements, name and picture you see. Everyone here can have their own. Games start with the account that Steam itself is signed in to."),
            Item::NewName => ("pencil", "Name", self.newcomer.as_ref().map_or(String::new(), |n| n.name.clone()), "What you are called here. You get an Xbox 360 profile with the same name, as far as the console allows: letters, numbers and spaces, up to 15 of them."),
            Item::NewSteam => ("globe", "Steam account", self.account_name(self.newcomer.as_ref().and_then(|n| n.steam)), "Shows your own friends and achievements. You can link or unlink it later under Settings > Profile."),
            Item::NewDone => ("person", "Create Profile", none(), "Makes your profile, and the one for Xbox 360 games with it. Both are only on this PC, and need no password."),
            Item::Friends => {
                let value = match self.friends.stage {
                    Stage::Ready => t!("{} online", self.friends.online.len()),
                    Stage::NoKey | Stage::NotLinked | Stage::Refused => tr("Not set up"),
                    _ => none(),
                };
                ("people", "Steam friends", value, "See which of your friends are online, and what they are playing.")
            }
            Item::Sounds => ("sound", "Sounds", on(s.sounds), "The sounds this launcher makes. Games and music are not affected."),
            Item::SoundSet => ("note", "Style", self.sound_name(), s.sound_set.about()),
            Item::Volume => ("sound", "Volume", format!("{}%", s.sound_volume), "How loud the launcher's own sounds are."),
            Item::Listen => ("resume", "Listen to them all", none(), "Plays every sound of this style, one after another."),
            Item::OwnSounds => ("folder", "Add my own sounds", none(), "Opens a folder for WAV, MP3 or OGG files. The note inside says what to call them. Each folder you make in it becomes a style."),
            Item::Fullscreen => ("screen", "Full screen", on(s.fullscreen), "Fill the whole screen, or show the dashboard in a window."),
            Item::Hide => ("down", "Hide when a game starts", on(s.minimise_on_launch), "Gets out of the way of the game. The Guide button still works."),
            Item::Notices => ("chat", "Notifications", on(s.notices), "Tells you about controllers, and achievements in Xbox 360 and PS3 games, also over games."),
            Item::Pause => (
                "pause",
                "Pause behind the Guide",
                tr(s.pause.name()),
                "Games stand still while you use the Guide or the dashboard, as they would go on listening to the controllers. An online game may drop the connection, so those are only included if you choose all games.",
            ),
            Item::Clock => {
                let name = CLOCKS.iter().find(|c| (c.1, c.1 && c.2) == (s.show_clock, s.show_clock && s.clock_24)).unwrap().0;
                ("clock", "Clock", tr(name), "The time on the dashboard and in the Guide, in 12 or 24 hours.")
            }
            Item::Date => {
                let example = crate::lang::date(crate::platform::local_time(), s.date, crate::platform::date_order());
                ("clock", "Date", if example.is_empty() { tr("Off") } else { example }, "Next to the clock, in the order Windows has it.")
            }
            Item::Screen => {
                let name = self.monitors.iter().find(|m| m.0 == s.screen).map_or_else(|| tr("Main screen"), |m| m.1.clone());
                ("screen", "Screen", name, "Which screen the dashboard is on. If that one is not connected, it uses the main screen.")
            }
            Item::Buttons => ("pad", "Button names", tr(s.buttons.name()), "What the buttons are called at the bottom of the screen. What they do stays the same."),
            Item::StartIn => {
                let name = self.sections().into_iter().find(|t| t.0 == s.start_section || s.start_section.is_empty() && t.0 == "home").map_or_else(|| tr("home"), |t| tr(&t.1));
                ("play", "Start in", name, "The section you see first when the dashboard opens.")
            }
            Item::Language => ("globe", "Language", crate::lang::name(&s.language), "The words of the launcher itself. Names of games and what Steam says about them stay as they are."),
            Item::TextSize => ("pencil", "Text size", format!("{}%", s.text_size), "Makes all letters larger. Where there is no room, long texts are cut off."),
            Item::Contrast => ("screen", "High contrast", on(s.high_contrast), "White on black, with a thick yellow frame around what is selected. Your theme comes back when you turn it off."),
            Item::Motion => ("resume", "Animations", tr(s.motion.name()), "Fast takes half the time. Off shows everything at once, without movement."),
            Item::AddLanguage => ("folder", "Add a language", none(), "Opens a folder with every text of the launcher in it, and a note on how to translate them."),
            Item::LaunchScreen => ("screen", "Launch screen", on(s.launch_screen), "Fills the screen with the game while it starts. B goes back to the dashboard."),
            Item::ComeBack => ("refresh", "Come back afterwards", on(s.come_back), "Shows the dashboard again when a game or app you opened from here ends, unless you are using something else."),
            Item::Sites => ("globe", "Websites", tr(s.sites.name()), "A website in its own window can be closed from the Guide. One in a tab opens next to your others."),
            Item::ClearRecent => ("clock", "Clear history", none(), "Empties what was opened recently. Games, apps and pins stay, and so does the time Steam counts."),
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
            Item::Update => {
                let new = self.update.latest.as_deref().unwrap_or_default();
                let (label, value) = match self.update.stage {
                    Updating::Newer => ("Update RX360", t!("Version {}", new)),
                    Updating::Ready(_) => ("Install the update", t!("Version {}", new)),
                    Updating::Unknown => ("Check for updates", none()),
                    Updating::Checking => ("Check for updates", tr("Checking")),
                    Updating::UpToDate => ("Check for updates", tr("Up to date")),
                    Updating::Downloading => ("Update RX360", tr("Downloading")),
                    Updating::Installing => ("Update RX360", tr("Installing")),
                    Updating::Failed => ("Check for updates", tr("Did not work")),
                };
                ("refresh", label, value, "Looks on GitHub for a newer version of RX360, and can install it for you.")
            }
            Item::AutoUpdate => ("globe", "Check automatically", on(s.check_updates), "Looks for a newer RX360 when the dashboard is opened. Nothing is installed without asking you."),
            Item::Uninstall => ("close", "Uninstall RX360", none(), "Removes RX360 from this PC. Your settings, pins and pictures are kept."),
            Item::LogFolder => ("folder", "Open the log folder", none(), "RX360 writes down what it does and what goes wrong. The newest file is rx360.log."),
            Item::Report => ("info", "Make a report", none(), "Puts the end of the logs and your settings into one file, to go with a question or a problem on GitHub. Your keys and names are left out."),
            Item::XboxGames => ("pad", "Xbox 360 games", self.xbox.kept.folders.len().to_string(), "Folders with games, your profile in them, and how they look. They are played with Xenia."),
            Item::Ps2Games => ("pad", "PS2 games", self.ps2.kept.folders.len().to_string(), "Folders with games, the one file they need, and how they look. They are played with PCSX2."),
            Item::Ps3Games => ("pad", "PS3 games", self.ps3.kept.folders.len().to_string(), "Folders with games, the one file they need, and how they look. They are played with RPCS3."),
            Item::Xbox(r) => return self.show_xbox(r),
            Item::Ps2(r) => return self.show_ps2(r),
            Item::Ps3(r) => return self.show_ps3(r),
            Item::Steam(n) => {
                let [icon, label, help, _] = STEAM[n];
                (icon, label, none(), help)
            }
        };
        use Item::*;
        let steps = matches!(
            i,
            Theme | Background | Pattern | Dim | Accent | Style | Opacity | Corners | Gap | Selected | Names | Brands | GuideColours | AutoSignIn | Sounds | SoundSet | Volume
                | Fullscreen | Screen | Clock | Date | Buttons | StartIn | Meter | Language | TextSize | Contrast | Motion | Notices | LaunchScreen | Hide | Pause | ComeBack | Sites | Artwork
                | Startup | Boot | AutoUpdate
        );
        Shown { label, value, help, steps, icon }
    }

    /// Left or right on a row that has values to go through.
    pub(crate) fn change_item(&mut self, i: Item, forward: bool, now: f64) {
        /// The next of a list of choices.
        macro_rules! turn {
            ($field:ident, $of:ident) => {
                self.settings.$field = $of::ALL[step($of::ALL, &self.settings.$field, forward)]
            };
        }
        match i {
            Item::Xbox(r) => return self.change_xbox(r, forward, now),
            Item::Ps2(r) => return self.change_ps2(r, forward, now),
            Item::Ps3(r) => return self.change_ps3(r, forward, now),
            Item::Pattern => turn!(pattern, Pattern),
            Item::AutoUpdate => self.settings.check_updates ^= true,
            Item::Corners => turn!(corners, Corners),
            Item::Selected => turn!(selected, Selected),
            Item::Names => turn!(names, Names),
            Item::GuideColours => turn!(guide_colours, GuideColours),
            Item::Pause => turn!(pause, Pause),
            Item::Buttons => turn!(buttons, Buttons),
            Item::Sites => turn!(sites, Sites),
            Item::Date => {
                turn!(date, DateStyle);
                self.restyled();
            }
            Item::Motion => {
                turn!(motion, Motion);
                self.restyled();
            }
            Item::Theme => {
                let all = self.themes();
                let now = Look::of(&self.settings);
                // From a look that is no theme, the first press goes to the first one.
                let i = all.iter().position(|l| l.same(&now)).map_or(0, |i| if forward { (i + 1) % all.len() } else { (i + all.len() - 1) % all.len() });
                all[i].put_on(&mut self.settings);
            }
            Item::Screen => {
                let all: Vec<String> = [String::new()].into_iter().chain(self.monitors.iter().skip(1).map(|m| m.0.clone())).collect();
                if all.len() < 2 {
                    self.play(Sound::Select);
                    return self.say("Windows only has one screen at the moment", now);
                }
                self.settings.screen = all[step(&all, &self.settings.screen, forward)].clone();
                self.fx.push(Effect::Screen);
            }
            Item::StartIn => {
                let all: Vec<String> = self.sections().into_iter().map(|t| t.0).collect();
                let now = if self.settings.start_section.is_empty() { "home".to_string() } else { self.settings.start_section.clone() };
                self.settings.start_section = all[step(&all, &now, forward)].clone();
            }
            Item::Language => {
                let all = self.languages();
                self.settings.language = all[step(&all, &self.settings.language, forward)].clone();
                self.restyled();
            }
            Item::SoundSet => {
                let all = self.sound_choices();
                let now = (self.settings.sound_set, self.settings.sound_pack.clone());
                (self.settings.sound_set, self.settings.sound_pack) = all[step(&all, &now, forward)].clone();
                self.settings.sounds = true;
                self.fx.extend([Effect::Sounds, Effect::SaveSettings]);
                // The one that says most about a set.
                return self.play(Sound::Select);
            }
            Item::AutoSignIn => {
                let me = Some(self.people.current.clone());
                self.people.auto = if self.people.auto == me { None } else { me };
                self.fx.push(Effect::SavePeople);
            }
            _ => {}
        }
        let s = &mut self.settings;
        match i {
            Item::Opacity => s.opacity = OPACITIES[step(&OPACITIES, &s.opacity, forward)],
            Item::Gap => s.gap = GAPS[step(&GAPS.map(|g| g.1), &s.gap, forward)].1,
            Item::LaunchScreen => s.launch_screen = !s.launch_screen,
            Item::ComeBack => s.come_back = !s.come_back,
            Item::Contrast => s.high_contrast = !s.high_contrast,
            Item::Notices => s.notices = !s.notices,
            Item::TextSize => {
                s.text_size = TEXT_SIZES[step(&TEXT_SIZES, &s.text_size, forward)];
                self.restyled();
            }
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
            Item::Clock => {
                let all = CLOCKS.map(|c| (c.1, c.2));
                let now = (s.show_clock, s.show_clock && s.clock_24);
                let (show, whole) = all[step(&all, &now, forward)];
                s.show_clock = show;
                // The Guide always has a clock, so it stays as it was.
                if show {
                    s.clock_24 = whole;
                }
                self.restyled();
            }
            Item::Hide => s.minimise_on_launch = !s.minimise_on_launch,
            Item::Sounds => s.sounds = !s.sounds,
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
            _ => {}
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
            Item::OwnBackground => self.open_entry(EntryFor::Background, looks::to_hex(self.settings.own_background), now),
            Item::OwnAccent => self.open_entry(EntryFor::Accent, looks::to_hex(self.settings.accent), now),
            Item::SaveTheme => self.open_entry(EntryFor::Theme, String::new(), now),
            Item::ThemeFolder => self.fx.push(Effect::Folder(Own::Themes)),
            Item::AddLanguage => self.fx.push(Effect::Folder(Own::Languages)),
            Item::People => self.open_people(now),
            Item::Export => self.export_person(now),
            Item::Import => self.import_person(now),
            Item::ClearRecent => {
                self.question = Some(Question {
                    title: t!("Clear history?"),
                    text: t!("Nothing will show as opened or played recently until you open it again."),
                    answers: vec![("Clear it", Answer::ClearRecent), ("Keep it", Answer::Nothing)],
                    sel: 1,
                    opened: now,
                });
            }
            Item::GamerPicture => self.open_gamer(now),
            Item::Gamertag => {
                let g = self.gamertag();
                self.open_entry(EntryFor::Gamertag, g, now);
            }
            Item::SteamAccount => self.open_accounts(false, now),
            Item::NewName | Item::NewSteam | Item::NewDone => self.use_new(i, now),
            Item::UseSteam if self.steam_id().is_none() => self.open_accounts(false, now),
            Item::UseSteam => {
                self.wants_steam();
                self.settings.gamertag.clear();
                self.fx.extend([Effect::SaveSettings, Effect::SteamPicture]);
                self.say("Using your Steam name and picture", now);
            }
            Item::SteamProfile => self.run(TileAction::Open(crate::accounts::MY_PAGE.into()), now),
            Item::Friends => self.open_friends(now),
            Item::Listen => self.fx.push(Effect::Listen),
            Item::OwnSounds => self.fx.push(Effect::Folder(Own::Sounds)),
            Item::GridKey => self.fx.push(Effect::PasteKey(Keys::SteamGridDb)),
            Item::AddGame => self.open_chooser(Purpose::AddGame, now),
            Item::AddApp => self.open_chooser(Purpose::AddApp, now),
            Item::Hidden => {
                let hidden = |v: &[Game]| v.iter().any(|g| self.is_hidden(g));
                let which = if !hidden(&self.games) && hidden(&self.apps) { Which::Apps } else { Which::Games };
                self.shows.insert(which, Show::Hidden);
                self.finds.remove(&which);
                let shelf = self.a_shelf(which, now);
                self.push_screen(Screen::Shelf(shelf), now);
            }
            Item::Rescan => self.run(TileAction::Rescan, now),
            Item::DataFolder => self.run(TileAction::DataFolder, now),
            Item::Website => self.run(TileAction::Open(WEBSITE.into()), now),
            Item::About => self.run(TileAction::About, now),
            Item::Steam(n) => self.run(TileAction::Open(STEAM[n][3].into()), now),
            Item::Update => self.update_row(now),
            Item::LogFolder => self.fx.push(Effect::LogFolder),
            Item::Report => self.fx.push(Effect::Report),
            Item::XboxGames => self.open_page(Page::Xbox, now),
            Item::Xbox(r) => self.use_xbox(r, now),
            Item::Ps2Games => self.open_page(Page::Ps2, now),
            Item::Ps2(r) => self.use_ps2(r, now),
            Item::Ps3Games => self.open_page(Page::Ps3, now),
            Item::Ps3(r) => self.use_ps3(r, now),
            Item::Uninstall => {
                let (first, text) = if self.update.installed {
                    (("Open Installed apps", Answer::Uninstall), t!("Windows opens its list of apps. Choose Uninstall next to RX360 there."))
                } else {
                    (("Show the file", Answer::ShowProgram), t!("This copy was not installed. Turn off Start with Windows, close RX360, and delete the file."))
                };
                self.question = Some(Question { title: t!("Uninstall RX360?"), text, answers: vec![first, ("Keep it", Answer::Nothing)], sel: 1, opened: now });
            }
            Item::Reset => {
                let d = Settings::default();
                Look::default().put_on(&mut self.settings);
                (self.settings.background_dim, self.settings.names, self.settings.guide_colours) = (d.background_dim, d.names, d.guide_colours);
                self.say("The original look is back", now);
                self.fx.push(Effect::SaveSettings);
            }
            _ => {}
        }
    }

    /// The file behind the dashboard, if it is a picture, and otherwise the colours.
    pub fn backdrop(&self, own: Option<String>) -> Result<String, [[u8; 3]; 3]> {
        if self.settings.high_contrast {
            return Err([[0; 3]; 3]);
        }
        let s = &self.settings.background;
        let picture = match s.as_str() {
            "" | "picture" => own,
            "game" => self.recent_of(false, 0).and_then(|r| {
                let g = self.item(r);
                g.hero.as_ref().or(g.wide.as_ref()).map(|p: &PathBuf| p.to_string_lossy().into_owned())
            }),
            _ => None,
        };
        if s == "own" {
            return Err(looks::shades(self.settings.own_background));
        }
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
        s.input(Action::Down, 2.0);
        s.input(Action::Right, 2.0);
        assert_eq!(s.backdrop(Some("mine.png".into())), Err(THEMES[1].1));
        s.input(Action::Left, 3.0);
        s.input(Action::Left, 3.0);
        assert_eq!(s.show_item(Item::Background).value, "Last game played");
        let mut g = games(2);
        g[1].wide = Some("wide.jpg".into());
        s.set_games(g);
        assert_eq!(s.backdrop(None), Ok("wide.jpg".into()));
        use Item::*;
        for i in [Theme, Accent, Style, Brands, Dim, Pattern, Corners, Opacity, Gap, Selected, Names, GuideColours] {
            let before = s.show_item(i).value;
            s.change_item(i, true, 4.0);
            assert_ne!(s.show_item(i).value, before);
        }
        s.input(Action::JumpNext, 5.0);
        s.input(Action::Activate, 5.0);
        let d = Settings::default();
        assert_eq!(s.settings, Settings { background: "silver".into(), ..d });
        assert_eq!(s.backdrop(None), Err(THEMES[0].1));
    }

    #[test]
    fn the_settings_section_is_three_rows_of_menus() {
        let mut s = state();
        let tab = s.layout.tabs.iter().position(|t| t.key == "settings").unwrap();
        let mut rows: Vec<f64> = s.layout.tabs[tab].tiles.iter().map(|t| t.rect[1]).collect();
        rows.dedup();
        assert_eq!(rows.len(), 3);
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
        assert_eq!(found, Page::ALL[..13], "and each has its own tile");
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
                s.monitors = ["1", "2"].map(|n| (n.into(), n.into())).into();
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
                assert!(did || s.screens.len() > 1 || s.toast.is_some() || s.entry.is_some() || s.question.is_some() || s.interlude.is_some() || s.show_item(i).value != before.value, "{i:?}");
                if before.steps && i != Item::Volume {
                    assert_ne!(s.show_item(i).value, before.value, "{i:?}");
                }
            }
        }
    }

    #[test]
    fn themes_change_everything_at_once_and_can_be_the_users_own() {
        let mut s = state();
        assert_eq!(s.show_item(Item::Theme).value, "Original");
        s.change_item(Item::Theme, true, 1.0);
        assert_eq!((s.show_item(Item::Theme).value.as_str(), s.settings.tile_style), ("Metro", TileStyle::Flat));
        s.change_item(Item::Gap, true, 1.0);
        assert_eq!(s.show_item(Item::Theme).value, "Custom");
        s.looks = vec![Look { name: "Mine".into(), ..Look::of(&s.settings) }];
        assert_eq!(s.show_item(Item::Theme).value, "Mine");
        s.change_item(Item::Theme, true, 1.0);
        assert_eq!(s.show_item(Item::Theme).value, "Original", "round and round");
        // Colours of any kind.
        s.open_page(Page::Personalise, 2.0);
        s.use_item(Item::OwnBackground, 2.0);
        s.entry.as_mut().unwrap().text = "#102030".into();
        s.submit_text(3.0);
        assert_eq!((s.settings.background.as_str(), s.settings.own_background), ("own", [16, 32, 48]));
        s.use_item(Item::OwnAccent, 4.0);
        s.entry.as_mut().unwrap().text = "ffffff".into();
        s.submit_text(5.0);
        assert!(s.settings.accent[0] < 200, "white letters have to show on it");
        s.use_item(Item::SaveTheme, 6.0);
        s.entry.as_mut().unwrap().text = "My: look".into();
        s.submit_text(7.0);
        assert!(s.take_effects().iter().any(|e| matches!(e, Effect::SaveLook(l) if l.name == "My look" && l.background == "own")));
    }

    #[test]
    fn only_sounds_that_are_there_can_be_chosen() {
        let mut s = state();
        let names = |s: &mut State| {
            (0..s.sound_choices().len())
                .map(|_| {
                    s.change_item(Item::SoundSet, true, 1.0);
                    s.show_item(Item::SoundSet).value
                })
                .collect::<Vec<_>>()
        };
        let all = names(&mut s);
        assert!(all.contains(&"Android".into()) && !all.contains(&"Steam Deck".into()));
        (s.found_sounds, s.sound_packs) = (vec![SoundSet::SteamDeck], vec!["Arcade".into()]);
        let all = names(&mut s);
        assert!(all.contains(&"Steam Deck".into()) && all.contains(&"Arcade".into()) && all.contains(&"My own".into()));
        assert_eq!((s.settings.sound_set, s.settings.sound_pack.as_str()), (SoundSet::Rx360, ""));
    }

    #[test]
    fn the_clock_goes_through_its_three_ways() {
        let mut s = state();
        let mut v = vec![s.show_item(Item::Clock).value];
        for _ in 0..3 {
            s.change_item(Item::Clock, true, 1.0);
            v.push(s.show_item(Item::Clock).value);
        }
        assert_eq!(v, ["8:45 PM", "20:45", "Off", "8:45 PM"]);
    }

    #[test]
    fn history_can_be_cleared_without_hiding_anything() {
        let mut s = state();
        s.set_games(games(4));
        let first = s.item(s.recent[0]).target.clone();
        s.forget(&first);
        assert!(!s.recent.iter().any(|&r| s.item(r).target == first) && s.games.len() == 4 && s.book.hidden.is_empty());
        // Steam still knows when it was played, but that does not count.
        s.set_games(games(4));
        assert!(!s.recent.iter().any(|&r| s.item(r).target == first));
        s.remember(&first);
        assert_eq!(s.item(s.recent[0]).target, first, "until it is played again");
        s.open_page(Page::Library, 1.0);
        s.use_item(Item::ClearRecent, 1.0);
        assert!(!s.recent.is_empty(), "it asks first");
        s.input(Action::Up, 2.0);
        s.input(Action::Activate, 2.0);
        assert!(s.games.iter().all(|g| g.last_played == 0));
        let left: Vec<_> = s.recent.iter().map(|&r| s.item(r).title.as_str()).collect();
        assert_eq!(left, ["G000"], "only what was never played is still suggested");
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
