//! Everything the dashboard knows and how input changes it. No window, GPU or OS calls.
//! The screens that open over the dashboard are in `shelf.rs` and `lists.rs`.
use crate::{
    anim::{Ease, Tween},
    audio::{Sound, SoundSet},
    friends::Friends,
    guide::{Control, Guide, MediaKey, Player, Power},
    library::{Book, Game, Problem, Source, Swap, unix_now},
    lists::{Answer, Entry, Keys, Question},
    looks::{ACCENTS, Buttons, Corners, DateStyle, GuideColours, Look, Motion, Names, Pattern, Pause, Selected, Sites},
    osk::Osk,
    notice::Notice,
    pad::{Battery, Pads},
    people::People,
    picker::{Ask, Picker},
    play::Play,
    settings::Page,
    shelf::{Screen, Show, Which},
    t,
    tube::Tube,
};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::PathBuf};

pub const SLIDE: f64 = 0.420;
/// A slide that starts before the last one has finished has no slow start.
const HURRIED: f64 = 0.260;
pub const TEXT_MAX: usize = 120;
/// The target of the YouTube app, which this launcher installs and starts itself.
pub const YOUTUBE: &str = "rx360:youtube";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Left,
    Right,
    Up,
    Down,
    Activate,
    Back,
    /// Y
    Search,
    PrevTab,
    NextTab,
    /// X
    Details,
    /// Start
    Options,
    /// Triggers
    JumpBack,
    JumpNext,
    /// Stick clicks. The left one goes to the row of tabs; both work the on-screen keyboard.
    Caps,
    Symbols,
    /// Handled by the window code, which knows whether a game is in front.
    Guide,
    /// The Guide button was held. Also handled there.
    Power,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TileAction {
    Open(String),
    /// The n-th most recently opened game or app.
    Recent(usize),
    RecentGame(usize),
    RecentApp(usize),
    /// The n-th friend who is online.
    Friend(usize),
    MyGames,
    MyApps,
    MyPins,
    AddGame,
    AddApp,
    Friends,
    Achievements,
    /// Who is using the dashboard.
    Profiles,
    Youtube,
    /// The music player, which this launcher can install.
    Liner,
    Browser,
    Personalise,
    /// One of the menus of the settings.
    Settings(Page),
    Startup,
    Boot,
    Fullscreen,
    Accent,
    Sounds,
    Rescan,
    Artwork,
    DataFolder,
    Minimise,
    About,
    Exit,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Tile {
    pub id: String,
    pub label: String,
    pub rect: [f64; 4],
    #[serde(default)]
    pub icon: Option<String>,
    /// A brand from `brands.rs`, shown in its own colour.
    #[serde(default)]
    pub logo: Option<String>,
    pub action: TileAction,
}

impl Tile {
    pub fn centre(&self) -> (f64, f64) {
        let [x, y, w, h] = self.rect;
        (x + w / 2.0, y + h / 2.0)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Tab {
    pub key: String,
    pub title: String,
    pub tiles: Vec<Tile>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Layout {
    pub tabs: Vec<Tab>,
}

impl Layout {
    pub fn parse(json: &str) -> Result<Self, String> {
        let mut v: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
        // Layouts made before 0.5 may still have the web search tile.
        if let Some(tabs) = v["tabs"].as_array_mut() {
            for t in tabs.iter_mut() {
                if let Some(tiles) = t["tiles"].as_array_mut() {
                    let before = tiles.len();
                    tiles.retain(|t| t["action"] != "search");
                    if tiles.is_empty() && before > 0 {
                        t["gone"] = true.into();
                    }
                }
            }
            tabs.retain(|t| t["gone"] != true);
        }
        let l: Layout = serde_json::from_value(v).map_err(|e| e.to_string())?;
        if l.tabs.is_empty() || l.tabs.iter().any(|t| t.tiles.is_empty()) {
            return Err("every tab needs at least one tile".into());
        }
        Ok(l)
    }
    pub fn built_in() -> Self {
        Self::parse(include_str!("../assets/layout.json")).expect("built-in layout is valid")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sort {
    Title,
    TitleBack,
    Recent,
    /// In the order they were pinned.
    Added,
}

/// How My Games, My Apps and My Pins are laid out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum View {
    Row,
    Grid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TileStyle {
    Gradient,
    Flat,
    Glass,
    Gloss,
}

/// Where the window was, in the pixels of the whole desktop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub maximised: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub fullscreen: bool,
    pub sounds: bool,
    pub sound_set: SoundSet,
    /// In percent.
    pub sound_volume: u8,
    /// A folder in `sounds`, when the sounds are the user's own.
    pub sound_pack: String,
    pub minimise_on_launch: bool,
    /// Fill the screen with the game while it starts.
    pub launch_screen: bool,
    /// Come back when a game or app that was started from here ends.
    pub come_back: bool,
    pub sites: Sites,
    /// Look online for artwork that is not on this PC.
    pub download_artwork: bool,
    pub sort_games: Sort,
    pub sort_apps: Sort,
    pub sort_pins: Sort,
    pub view_games: View,
    pub view_apps: View,
    pub view_pins: View,
    /// A game's achievements as pictures, or as a list.
    pub achievements_grid: bool,
    /// The user's own key for steamgriddb.com. Empty until they add one. Neither key is written with
    /// the settings: see `keys.rs`.
    #[serde(skip_serializing)]
    pub steamgriddb_key: String,
    /// The user's own Steam Web API key, for the friends list.
    #[serde(skip_serializing)]
    pub steam_key: String,
    /// Wait in the background from the moment Windows starts, ready for the Guide.
    pub startup: bool,
    /// Open the dashboard when Windows starts.
    pub boot: bool,
    /// Where this program was when Windows was last told to start it.
    pub startup_exe: String,
    /// The scheduled task of versions before 0.6.2 is gone.
    pub startup_listed: bool,
    /// A version of VacuumTube the user does not want to be asked about.
    pub tube_skip: String,
    /// Ask GitHub for a newer RX360 when the dashboard is opened.
    pub check_updates: bool,
    /// A version of RX360 the user does not want to be asked about.
    pub update_skip: String,
    pub accent: [u8; 3],
    pub gamertag: String,
    /// One of `THEMES`, or "own", "picture" or "game". Empty: the user's picture if there is one.
    pub background: String,
    pub own_background: [u8; 3],
    pub pattern: Pattern,
    /// How much darker a picture in the background is made, in percent.
    pub background_dim: u8,
    pub tile_style: TileStyle,
    pub corners: Corners,
    /// Of the tiles, in percent.
    pub opacity: u8,
    /// Extra room around the tiles.
    pub gap: u8,
    pub selected: Selected,
    /// Settings of versions before 0.9.1 do not have this, and the frame was not on by itself then.
    #[serde(default)]
    pub framed: bool,
    pub names: Names,
    /// Brand tiles in their own colour rather than the tile colour.
    pub brand_colours: bool,
    pub guide_colours: GuideColours,
    pub buttons: Buttons,
    /// The section to start in, by its key.
    pub start_section: String,
    pub show_clock: bool,
    pub clock_24: bool,
    pub date: DateStyle,
    /// One of `lang::LANGUAGES`, or a file in `languages`. Empty: the language of Windows.
    pub language: String,
    /// In percent.
    pub text_size: u8,
    pub high_contrast: bool,
    pub motion: Motion,
    /// Tell of controllers and achievements, also over a game.
    pub notices: bool,
    /// The name of the screen to be on. Empty: the main one.
    pub screen: String,
    pub place: Option<Place>,
    /// Which games stand still while the Guide or the dashboard is being used.
    pub pause: Pause,
}

impl Settings {
    /// The frame came with 0.9.1. Until then everyone had what the program came with, unless they chose another.
    pub fn with_frame(mut self) -> Self {
        if !std::mem::replace(&mut self.framed, true) && self.selected == Selected::Grow {
            self.selected = Selected::Both;
        }
        self
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            fullscreen: true,
            sounds: true,
            sound_set: SoundSet::Rx360,
            sound_volume: 100,
            sound_pack: String::new(),
            minimise_on_launch: true,
            launch_screen: true,
            come_back: true,
            sites: Sites::Window,
            download_artwork: true,
            sort_games: Sort::Title,
            sort_apps: Sort::Title,
            sort_pins: Sort::Added,
            view_games: View::Row,
            view_apps: View::Row,
            view_pins: View::Row,
            achievements_grid: true,
            steamgriddb_key: String::new(),
            steam_key: String::new(),
            startup: false,
            boot: false,
            startup_exe: String::new(),
            startup_listed: false,
            tube_skip: String::new(),
            check_updates: true,
            update_skip: String::new(),
            accent: ACCENTS[0].1,
            gamertag: String::new(),
            background: String::new(),
            own_background: [34, 72, 112],
            pattern: Pattern::None,
            background_dim: 20,
            tile_style: TileStyle::Gradient,
            corners: Corners::Square,
            opacity: 100,
            gap: 0,
            selected: Selected::Both,
            framed: true,
            names: Names::Always,
            brand_colours: true,
            guide_colours: GuideColours::System,
            buttons: Buttons::Xbox,
            start_section: String::new(),
            show_clock: true,
            clock_24: false,
            date: DateStyle::Short,
            language: String::new(),
            text_size: 100,
            high_contrast: false,
            motion: Motion::Full,
            notices: true,
            screen: String::new(),
            place: None,
            pause: Pause::Xbox,
        }
    }
}

/// What is being opened, which decides whether and how it is followed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    Game,
    App,
    Site,
    /// A page of Steam, a folder: nothing to come back from.
    Link,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Play(Sound),
    /// The sounds to use have changed.
    Sounds,
    /// Play all of them.
    Listen,
    /// Open one of the folders for things of the user's own, with a note in it.
    Folder(Own),
    /// The clock, the date, the language, the size of letters or the pace has changed.
    Style,
    /// Go back to the picture of the user's Steam account.
    SteamPicture,
    /// Read the pictures of whoever is using the dashboard again.
    Pictures,
    /// Look again at who has used Steam on this PC.
    FindSteam,
    /// Find the gamer pictures of these Steam games, and the user's own folders.
    GamerFolders(Vec<(u32, String)>),
    /// Fetch gamer pictures from these addresses.
    GamerPictures(Vec<String>),
    UseGamer(PathBuf),
    Open { target: String, args: String, what: What },
    /// Bring a window to the front, and perhaps get out of its way.
    Enter { window: isize, hide: bool },
    Hide,
    /// Ask these windows to close, as the button in their corner does.
    Close(Vec<isize>),
    /// End the programs of these windows, whatever they were doing.
    End(Vec<isize>),
    /// Keep the look under a name.
    SaveLook(Box<Look>),
    /// Someone else is going to use the dashboard.
    Switch(String),
    /// The dashboard is again that of whoever had it before somebody else opened their Guide.
    SteppedBack,
    AddPerson(Box<crate::accounts::Newcomer>),
    /// The same with only a name, for a game that asks who is playing. The dashboard stays whose it is.
    AddPlayer(String),
    /// The dashboard goes to this one, as their controller did.
    Come(String),
    RemovePerson(String),
    SavePeople,
    /// Go to the screen that is set, and look which screens there are.
    Screen,
    Screens,
    SaveSettings,
    SaveBook,
    Fullscreen(bool),
    Rescan,
    GetArtwork,
    /// Write the profile that is in use to a file.
    Export,
    /// Put in the saved games of a profile from a file, and add who they belong to if that is someone new.
    Import { pack: Box<crate::pack::Pack>, new: bool },
    /// Ask Steam for this game's achievements.
    Achievements(u32),
    /// Ask Steam how far along these games are.
    AllAchievements(Vec<u32>),
    /// Read the achievements of an Xbox 360 game, from the folder of the profile.
    XboxAchievements(PathBuf, u32),
    /// Read the trophies of a PS3 game.
    Ps3Trophies(crate::ps3::trophies::Wanted),
    /// Read how far along these are.
    LocalProgress(crate::achievements::Local),
    /// Ask SteamGridDB; the answers carry the same number.
    Grid(u64, Ask),
    /// Find a large picture to go behind the details of this one.
    Hero(Box<Game>),
    /// Read a key from the clipboard.
    PasteKey(Keys),
    /// Ask Steam who is online.
    Friends,
    DataFolder,
    /// Something for Xbox 360 games that takes a while.
    Xbox(crate::xbox::work::Ask),
    Ps2(crate::ps2::work::Ask),
    Ps3(crate::ps3::work::Ask),
    /// Stay in front of this game while it runs on behind the dashboard, or stop doing that.
    Cover(Option<isize>),
    LogFolder,
    /// Put what helps to find a mistake into one file.
    Report,
    /// Show a file in its folder.
    ShowFile(PathBuf),
    /// Let the user pick a file with the system's own window.
    Choose(crate::lists::File),
    AddOwn { app: bool, game: Box<Game> },
    RenameOwn { app: bool, target: String, old: String, title: String },
    RemoveOwn { app: bool, target: String },
    /// Tell Windows whether to start this program.
    Startup,
    Browser,
    /// Look for VacuumTube on this PC.
    TubeLook,
    /// Get it or a newer one, and install it.
    GetTube { update: bool },
    /// Get Liner and install it.
    GetLiner,
    /// Look again which apps there are.
    FindApps,
    UpdateCheck,
    UpdateDownload(String),
    UpdateInstall(PathBuf),
    /// The Guide opened: give it a window of its own if a game is in front.
    GuideShown { over_game: bool },
    /// It was closing, and is not any more.
    GuideBack,
    GuideGone { back_to_game: bool },
    ShowLauncher,
    Media(MediaKey),
    /// Put the PC to sleep, or the like.
    Power(Power),
    /// Turn off the controller that was used last.
    PadOff,
    /// Put the dashboard out of sight, and wait for the Guide button.
    Leave,
    Exit,
}

impl Effect {
    /// Whether another program comes to the front with this. It would take a button that is still down for a press.
    pub fn gives_way(&self) -> bool {
        matches!(self, Self::Enter { .. } | Self::Open { .. } | Self::Hide | Self::Leave | Self::GuideGone { back_to_game: true })
    }
}

/// Folders for things of the user's own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Own {
    Sounds,
    Themes,
    Languages,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    pub name: String,
    pub picture: Option<PathBuf>,
}

/// When the next frame is needed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wake {
    Now,
    At(f64),
    Never,
}

/// A place in `games` or `apps`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Ref {
    pub app: bool,
    pub i: usize,
}

/// What the pointer is over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Tab(usize),
    Tile(usize),
    Cover(usize),
    /// A button above the covers.
    Drop(usize),
    MenuRow(usize),
    /// A row of whichever list is open.
    Row(usize),
    GuidePage(usize),
    GuideRow(usize),
    Control(Control),
    Key(usize, usize),
    Pick(usize),
}

/// How to come into a tab.
#[derive(Clone, Copy)]
enum Enter {
    /// At the left or right side, near this height.
    Left(f64),
    Right(f64),
    Usual,
}

#[derive(Clone)]
pub struct State {
    pub layout: Layout,
    /// Where the layout has its tiles. Some change places, see `arrange`.
    made: Vec<Vec<[f64; 4]>>,
    pub settings: Settings,
    pub book: Book,
    pub games: Vec<Game>,
    pub apps: Vec<Game>,
    /// Most recently opened first.
    pub recent: Vec<Ref>,
    pub scanning: bool,
    pub scanning_apps: bool,
    pub tab: usize,
    pub focus: Vec<usize>,
    /// Where the eye is while moving about, so that going right and then left again comes back
    /// to the same tile.
    anchor: (f64, f64),
    /// The row of tabs has the focus instead of a tile.
    pub bar: bool,
    pub bar_glow: Tween,
    /// Which tab is in view; between two while sliding.
    pub view: Tween,
    /// Tile scales that are not at rest.
    scales: HashMap<(usize, usize), Tween>,
    /// Screens over the dashboard, the one in front last.
    pub screens: Vec<Screen>,
    /// The last screen closed, while it fades.
    pub leaving: Option<Screen>,
    pub screens_anim: Tween,
    pub shows: HashMap<Which, Show>,
    /// What is looked for on each shelf.
    pub finds: HashMap<Which, String>,
    /// The selected game or app on each shelf, to find it again when the lists change.
    pub(crate) kept: HashMap<Which, String>,
    pub toast: Option<Notice>,
    /// To be shown after that.
    pub waiting: std::collections::VecDeque<Notice>,
    /// Whether anyone could see news. The window code knows.
    pub noticed: bool,
    /// News has a window of its own over a game, so the dashboard does not show it as well.
    pub apart: bool,
    pub entrance: Tween,
    pub guide: Option<Guide>,
    pub osk: Option<Osk>,
    pub picker: Option<Picker>,
    pub entry: Option<Entry>,
    pub question: Option<Question>,
    /// Waiting for the question that is open to be answered.
    warnings: std::collections::VecDeque<Problem>,
    pub(crate) last_ticket: u64,
    pub pads: Option<Pads>,
    pub friends: Friends,
    pub achievements: crate::achievements::Achievements,
    pub tube: Tube,
    pub liner: crate::liner::Liner,
    /// The app the user went to get somewhere else. Until it is there, it is looked for when they are back.
    pub looking: Option<String>,
    pub update: crate::update::Update,
    pub player: Player,
    /// The Steam account of whoever uses this PC.
    pub profile: Option<Profile>,
    pub gamer: crate::gamer::Gamer,
    /// What is open, and what is being opened or closed.
    pub live: Play,
    pub xbox: crate::xbox::menu::Xbox,
    pub ps2: crate::ps2::menu::Ps2,
    pub ps3: crate::ps3::menu::Ps3,
    pub people: People,
    /// What is shown over everything for a moment.
    pub interlude: Option<crate::interlude::Interlude>,
    /// The screen with the profiles is the one of the very first start.
    pub welcome: bool,
    /// Nobody is playing, until someone is chosen.
    pub signed_out: bool,
    /// Those who have used Steam on this PC, and which of them it is signed in to.
    pub accounts: Vec<crate::accounts::Account>,
    pub steam_now: Option<u64>,
    /// Goes up when someone else, or another Steam account, is there.
    pub turn: u64,
    pub(crate) last_turn: u64,
    /// The dashboard of whoever had it, while somebody else has their Guide over it.
    pub behind: Option<Box<State>>,
    /// A game that is running asks who is playing.
    pub joining: Option<crate::joining::Joining>,
    /// The last time that was so, for as long as it is still going away.
    pub(crate) joined_last: Option<crate::joining::Joining>,
    /// The same, until the game is in front: how many players, and the controller that was used last.
    pub(crate) asked: Option<(usize, Option<u8>)>,
    /// When somebody last said that nobody signs in.
    pub(crate) join_cancelled: f64,
    /// Until then, that is about a window of Xenia that the player answers in it.
    pub(crate) left_to_xenia: f64,
    /// The profile that is being made.
    pub newcomer: Option<crate::accounts::Newcomer>,
    /// The number, from 1 to 8, of the controller that did something last.
    pub pad_used: Option<u8>,
    /// They are not ones that Windows gives a number, such as those of a PlayStation.
    pub pads_elsewhere: bool,
    /// Who has signed in on which controller.
    pub seats: crate::seats::Seats,
    /// The screens of this PC: the name Windows has for each, and one for people.
    pub monitors: Vec<(String, String)>,
    /// The user's own languages, themes and folders of sounds.
    pub languages: Vec<String>,
    pub looks: Vec<Look>,
    pub sound_packs: Vec<String>,
    /// Sounds that other programs have put on this PC.
    pub found_sounds: Vec<SoundSet>,
    /// The F3 frame rate display.
    pub meter: Option<String>,
    /// When the button for the Guide was pressed last, and on which controller. Nothing is the keyboard.
    pub(crate) last_guide: (f64, Option<u8>),
    /// These are kept up to date by the window code. The last is everything the window
    /// shows, in design coordinates; it is larger than 1280x720 unless the window is 16:9.
    pub clock: String,
    pub date: String,
    /// Whether Windows shows apps in dark colours.
    pub dark: bool,
    /// Waiting in the background, without even a place on the taskbar.
    pub away: bool,
    pub window: [f64; 4],
    pub(crate) fx: Vec<Effect>,
}

impl State {
    pub fn new(layout: Layout, settings: Settings, now: f64) -> Self {
        let section = |k: &str| layout.tabs.iter().position(|t| t.key == k);
        let tab = section(&settings.start_section).or_else(|| section("home")).unwrap_or(0);
        let focus: Vec<usize> = layout.tabs.iter().map(default_focus).collect();
        let anchor = anchor_of(&layout.tabs[tab].tiles[focus[tab]]);
        let mut s = Self {
            made: layout.tabs.iter().map(|t| t.tiles.iter().map(|t| t.rect).collect()).collect(),
            layout,
            settings,
            book: Book::default(),
            games: vec![],
            apps: vec![],
            recent: vec![],
            scanning: true,
            scanning_apps: true,
            tab,
            focus,
            anchor,
            bar: false,
            bar_glow: Tween::fixed(0.0),
            view: Tween::fixed(tab as f64),
            scales: HashMap::new(),
            screens: vec![],
            leaving: None,
            screens_anim: Tween::fixed(0.0),
            shows: HashMap::new(),
            finds: HashMap::new(),
            kept: HashMap::new(),
            toast: None,
            waiting: Default::default(),
            noticed: true,
            apart: false,
            entrance: Tween::new(0.0, 1.0, now, 0.470, Ease::CubicOut),
            guide: None,
            osk: None,
            picker: None,
            entry: None,
            question: None,
            warnings: Default::default(),
            last_ticket: 0,
            pads: None,
            friends: Friends::default(),
            achievements: Default::default(),
            tube: Tube::default(),
            liner: Default::default(),
            looking: None,
            update: Default::default(),
            player: Player::default(),
            profile: None,
            gamer: Default::default(),
            live: Play::default(),
            xbox: Default::default(),
            ps2: Default::default(),
            ps3: Default::default(),
            people: People::default(),
            interlude: None,
            welcome: false,
            signed_out: false,
            accounts: vec![],
            steam_now: None,
            turn: 0,
            last_turn: 0,
            behind: None,
            joining: None,
            joined_last: None,
            asked: None,
            join_cancelled: f64::MIN,
            left_to_xenia: 0.0,
            newcomer: None,
            pad_used: None,
            pads_elsewhere: false,
            seats: Default::default(),
            monitors: vec![],
            languages: vec![],
            looks: vec![],
            sound_packs: vec![],
            found_sounds: vec![],
            meter: None,
            last_guide: (-1.0, None),
            clock: String::new(),
            date: String::new(),
            dark: false,
            away: false,
            window: [0.0, 0.0, 1280.0, 720.0],
            fx: vec![],
        };
        // The dashboard's own apps can be pinned and found before the PC has been searched.
        s.set_apps(vec![]);
        s.scanning_apps = true;
        s.play(Sound::Start);
        s.start_over(now);
        s
    }

    pub fn take_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.fx)
    }

    pub(crate) fn play(&mut self, s: Sound) {
        if self.settings.sounds {
            self.fx.push(Effect::Play(s));
        }
    }

    pub fn gamertag(&self) -> String {
        match &self.profile {
            _ if !self.settings.gamertag.is_empty() => self.settings.gamertag.clone(),
            Some(p) if !p.name.is_empty() => p.name.clone(),
            _ => crate::platform::user_name(),
        }
    }

    pub fn item(&self, r: Ref) -> &Game {
        if r.app { &self.apps[r.i] } else { &self.games[r.i] }
    }

    pub fn find(&self, target: &str) -> Option<Ref> {
        let at = |app: bool, v: &[Game]| v.iter().position(|g| g.target == target).map(|i| Ref { app, i });
        at(false, &self.games).or_else(|| at(true, &self.apps))
    }

    pub fn is_hidden(&self, g: &Game) -> bool {
        self.book.hidden.contains(&g.target)
    }

    pub fn set_games(&mut self, mut games: Vec<Game>) {
        crate::library::sort(&mut games);
        games.iter_mut().for_each(|g| g.played = g.last_played);
        self.with_opened(&mut games);
        self.games = games;
        self.scanning = false;
        self.refresh();
        self.leave_empty_tiles();
    }

    /// The apps on this PC, joined by the dashboard's own.
    pub fn set_apps(&mut self, mut apps: Vec<Game>) {
        self.looking.take_if(|n| apps.iter().any(|a| a.title.eq_ignore_ascii_case(n)));
        self.liner_listed(&apps);
        apps.extend(self.liner.unlisted(&apps));
        let mut names: std::collections::HashSet<String> = apps.iter().map(|a| a.title.to_lowercase()).collect();
        let mut web = vec![];
        for t in self.layout.tabs.iter().flat_map(|t| &t.tiles) {
            let target = match &t.action {
                TileAction::Open(u) if u.starts_with("http") => u.as_str(),
                TileAction::Youtube => YOUTUBE,
                _ => continue,
            };
            // An installed app is better than the website of the same name.
            if names.insert(t.label.to_lowercase()) || target == YOUTUBE {
                let icon = t.logo.as_ref().map(|l| PathBuf::from(format!("logo:{l}")));
                web.push(Game { title: t.label.clone(), target: target.into(), icon, source: Source::Web, ..Default::default() });
            }
        }
        apps.extend(web);
        crate::library::sort(&mut apps);
        apps.iter_mut().for_each(|g| g.played = g.last_played);
        self.with_opened(&mut apps);
        self.apps = apps;
        self.scanning_apps = false;
        self.refresh();
        self.leave_empty_tiles();
    }

    /// The user gets this app somewhere else, so it may be there when they are back.
    pub(crate) fn look_for(&mut self, app: &str) {
        self.looking = Some(app.into());
    }

    fn with_opened(&self, v: &mut [Game]) {
        // What Steam knows is about the PC, so it only counts for whoever had it first.
        let first = self.people.current.is_empty() && !self.signed_out;
        for g in v {
            let cleared = self.book.cleared.get(&g.target).copied().unwrap_or(0);
            let steam = if first && g.played > cleared { g.played } else { 0 };
            g.last_played = steam.max(self.book.opened.get(&g.target).copied().unwrap_or(0));
        }
    }

    /// Work out again when everything was opened last.
    pub(crate) fn history_changed(&mut self) {
        let (mut games, mut apps) = (std::mem::take(&mut self.games), std::mem::take(&mut self.apps));
        self.with_opened(&mut games);
        self.with_opened(&mut apps);
        (self.games, self.apps) = (games, apps);
        self.refresh();
    }

    /// Take something out of what was opened recently, until it is opened again.
    pub(crate) fn forget(&mut self, target: &str) {
        self.book.opened.remove(target);
        self.book.cleared.insert(target.into(), unix_now());
        self.fx.push(Effect::SaveBook);
        self.history_changed();
    }

    pub(crate) fn forget_all(&mut self) {
        let t = unix_now();
        let old: Vec<String> = self.games.iter().chain(&self.apps).filter(|g| g.last_played > 0).map(|g| g.target.clone()).collect();
        self.book.opened.clear();
        self.book.cleared.extend(old.into_iter().map(|g| (g, t)));
        self.fx.push(Effect::SaveBook);
        self.history_changed();
    }

    /// Bring everything that is worked out from the lists up to date.
    pub(crate) fn refresh(&mut self) {
        let games = (0..self.games.len()).map(|i| Ref { app: false, i });
        // Apps never opened are not worth a tile on Home; games are, as a suggestion.
        let apps = (0..self.apps.len()).map(|i| Ref { app: true, i }).filter(|r| self.apps[r.i].last_played > 0);
        let cleared = |g: &Game| g.last_played == 0 && self.book.cleared.contains_key(&g.target);
        let mut v: Vec<Ref> = games.chain(apps).filter(|&r| !self.is_hidden(self.item(r)) && !cleared(self.item(r))).collect();
        v.sort_by_key(|&r| std::cmp::Reverse(self.item(r).last_played));
        self.recent = v;
        // It would still be drawn while it fades, with places that no longer mean the same.
        if matches!(self.leaving, Some(Screen::Shelf(_))) {
            self.leaving = None;
        }
        self.refresh_shelves();
    }

    /// Artwork has arrived for a game.
    pub fn set_art(&mut self, target: &str, cover: Option<PathBuf>, wide: Option<PathBuf>) {
        for g in self.games.iter_mut().filter(|g| g.target == target) {
            g.cover = g.cover.take().or(cover.clone());
            g.wide = g.wide.take().or(wide.clone());
        }
    }

    pub fn set_hero(&mut self, target: &str, hero: PathBuf) {
        for g in self.games.iter_mut().chain(&mut self.apps).filter(|g| g.target == target) {
            g.hero = Some(hero.clone());
        }
    }

    pub fn set_info(&mut self, found: Vec<(String, std::sync::Arc<crate::library::Info>)>) {
        for (t, i) in found {
            self.games.iter_mut().filter(|g| g.target == t).for_each(|g| g.info = Some(i.clone()));
        }
        self.refresh_shelves();
    }

    pub fn set_icon(&mut self, target: &str, icon: PathBuf) {
        for g in self.games.iter_mut().chain(&mut self.apps).filter(|g| g.target == target) {
            g.icon = Some(icon.clone());
        }
    }

    pub fn set_pads(&mut self, pads: Pads, now: f64) {
        // One that is gone is not the one in use.
        if let Some(i) = self.pad_used.map(|n| n as usize - 1).filter(|&i| i < pads.len() && pads[i].is_none())
            && self.pads.is_some_and(|old| old[i].is_some())
        {
            self.pad_used = None;
        }
        // Controllers that were there from the start need no announcement.
        if let Some(old) = self.pads.replace(pads) {
            let back = self.pads_changed(&old, &pads, now);
            for (i, (a, b)) in old.into_iter().zip(pads).enumerate() {
                match (a, b) {
                    (None, Some(_)) if back.as_ref().is_some_and(|b| b.0 == i) => {}
                    (None, Some(_)) => self.announce(Notice::pad(i + 1, t!("Controller {} connected", i + 1)), now),
                    (Some(_), None) => self.announce(Notice::pad(i + 1, t!("Controller {} disconnected", i + 1)), now),
                    (Some(a), Some(b)) if a != b && matches!(b, Battery::Level(0 | 1)) => {
                        self.announce(Notice::pad(i + 1, t!("Controller {} battery is low", i + 1)), now)
                    }
                    _ => {}
                }
            }
            // Who it is says more than that it is there. Without notifications it is still told on the dashboard.
            match back {
                Some((i, words)) if self.settings.notices => self.announce(Notice::pad(i + 1, words), now),
                Some((_, words)) => self.say(words, now),
                None => {}
            }
        }
    }

    pub fn recent_of(&self, app: bool, n: usize) -> Option<Ref> {
        self.recent.iter().filter(|r| r.app == app).nth(n).copied()
    }

    /// What the tiles on Home show: first what is in use, and then what was opened lately.
    fn home_item(&self, n: usize) -> Option<Ref> {
        let active = self.active();
        active.into_iter().chain(self.recent.iter().copied().filter(|r| Some(*r) != active)).nth(n)
    }

    /// What was opened last of the apps that do not have a tile of their own in Apps.
    fn recent_app(&self, n: usize) -> Option<Ref> {
        let apps = || self.layout.tabs.iter().filter(|t| t.key == "apps").flat_map(|t| &t.tiles);
        // A tile with another app in its place shows none of them, so the ones after it move up.
        let n = n.saturating_sub(apps().filter(|t| matches!(t.action, TileAction::RecentApp(m) if m < n) && self.swapped(t).is_some()).count());
        let own: Vec<Ref> = apps().filter(|t| self.swapped(t).is_some() || !matches!(t.action, TileAction::RecentApp(_))).filter_map(|t| self.tile_item(t)).collect();
        self.recent.iter().copied().filter(|r| r.app && !own.contains(r)).nth(n)
    }

    /// What a tile offers instead while there are not enough games or apps to fill it: its name, its icon, and what it does.
    pub fn offer(&self, t: &Tile) -> Option<(&'static str, &'static str, TileAction)> {
        let place = |a: &TileAction| match a {
            TileAction::Recent(n) | TileAction::RecentGame(n) | TileAction::RecentApp(n) => Some(*n),
            _ => None,
        };
        let n = place(&t.action)?;
        // They may be found any moment.
        if self.scanning || self.scanning_apps || self.swapped(t).is_some() || self.tile_item(t).is_some() {
            return None;
        }
        let add = if matches!(t.action, TileAction::RecentApp(_)) { ("Add an App", "plus", TileAction::AddApp) } else { ("Add a Game", "plus", TileAction::AddGame) };
        let all = [
            add,
            ("Games & Apps", "folder", TileAction::Settings(Page::Library)),
            ("Game Store", "bag", TileAction::Open("steam://store".into())),
            ("Look Again", "refresh", TileAction::Rescan),
            ("Achievements", "trophy", TileAction::Achievements),
            ("Personalise", "brush", TileAction::Personalise),
        ];
        let tab = self.layout.tabs.iter().find(|x| x.tiles.iter().any(|x| x.id == t.id))?;
        // The empty ones before this one have the first offers.
        let same = |x: &&Tile| std::mem::discriminant(&x.action) == std::mem::discriminant(&t.action) && place(&x.action).is_some_and(|m| m < n);
        let before = tab.tiles.iter().filter(same).filter(|x| self.swapped(x).is_none() && self.tile_item(x).is_none()).count();
        all.into_iter().filter(|o| !tab.tiles.iter().any(|x| x.action == o.2)).nth(before)
    }

    /// Put the service that was used last on the large tile of Video and of Music, and the one from there in its place.
    /// Everything else stays where it is. Only to be called while nobody is looking at those.
    pub fn arrange(&mut self) {
        self.keep_changed_tiles();
        self.arrange_tab("media");
        self.arrange_tab("music");
    }

    pub(crate) fn arrange_tab(&mut self, key: &str) {
        let Some(i) = self.layout.tabs.iter().position(|t| t.key == key) else { return };
        let tab = &self.layout.tabs[i];
        let mut to = self.made[i].clone();
        let last = self.book.large.get(key).and_then(|id| tab.tiles.iter().position(|t| t.id == *id));
        let plays = key == "music" && self.song_now().is_some_and(|s| s.playing);
        let song = plays.then(|| self.playing_tile(i).unwrap_or_else(|| self.host(i, last.unwrap_or_else(|| largest(&self.made[i])))));
        if let Some(n) = song.or(last) {
            to.swap(n, largest(&self.made[i]));
        }
        let before = self.focused_tile().rect;
        self.layout.tabs[i].tiles.iter_mut().zip(to).for_each(|(t, r)| t.rect = r);
        if self.focused_tile().rect != before {
            self.anchor = anchor_of(self.focused_tile());
        }
    }

    /// Apps that were put in place of a tile that is no longer there get one of the others.
    fn keep_changed_tiles(&mut self) {
        let Some(tab) = self.layout.tabs.iter().find(|t| t.key == "apps") else { return };
        for old in ["apps.store", "apps.downloads", "apps.screens", "apps.news", "apps.settings", "music.tidal", "music.bandcamp"] {
            if self.layout.tabs.iter().flat_map(|t| &t.tiles).any(|t| t.id == old) || !self.book.tiles.contains_key(old) {
                continue;
            }
            let free = tab.tiles.iter().find(|t| matches!(t.action, TileAction::RecentApp(1..)) && !self.book.tiles.contains_key(&t.id));
            if let Some(t) = free {
                let app = self.book.tiles.remove(old).unwrap();
                self.book.tiles.insert(t.id.clone(), app);
            }
        }
    }

    /// Remember which service was used, for `arrange`.
    fn note_service(&mut self, tab: usize, tile: usize) {
        let tab = &self.layout.tabs[tab];
        let (key, id) = (&tab.key, &tab.tiles[tile].id);
        if matches!(key.as_str(), "media" | "music") && self.book.large.get(key) != Some(id) {
            self.book.large.insert(key.clone(), id.clone());
            self.fx.push(Effect::SaveBook);
        }
    }

    /// A game or app was used that was not opened from its tile.
    pub(crate) fn note_used(&mut self, target: &str) {
        for i in 0..self.layout.tabs.len() {
            if matches!(self.layout.tabs[i].key.as_str(), "media" | "music")
                && let Some(n) = self.layout.tabs[i].tiles.iter().position(|t| self.tile_item(t).is_some_and(|r| self.item(r).target == target))
            {
                self.note_service(i, n);
            }
        }
    }

    /// The song that is playing, or was paused.
    fn song_now(&self) -> Option<&crate::guide::Song> {
        self.player.song.as_ref().filter(|s| !s.title.is_empty())
    }

    /// The tile of the service whose song it is, if it has one in this section.
    fn playing_tile(&self, tab: usize) -> Option<usize> {
        let tab = Some(&self.layout.tabs[tab]).filter(|t| t.key == "music")?;
        let app = &self.song_now()?.app;
        tab.tiles.iter().position(|t| match (self.tile_item(t), self.swapped(t)) {
            (Some(r), _) => self.has_song(self.item(r)),
            (None, Some(w)) => same_name(&w.label, app),
            _ => same_name(&t.label, app),
        })
    }

    /// Whether the song that is playing, or was paused, is from this app or website.
    pub fn has_song(&self, g: &Game) -> bool {
        let Some(song) = self.song_now() else { return false };
        same_name(&g.title, &song.app) || g.source == Source::Web && self.site_of(song).is_some_and(|t| t == g.target)
    }

    /// The website a song is from. A browser does not say that, but the titles of its windows may. If they do not, it is
    /// the only one that is open.
    fn site_of(&self, song: &crate::guide::Song) -> Option<&str> {
        if !crate::recall::is_browser(&song.app) {
            return None;
        }
        let sites = || self.live.open.iter().filter(|o| o.app).filter_map(|o| Some((o.target.as_deref().filter(|t| t.starts_with("http"))?, &o.windows)));
        // "One - YouTube Music", or only the name of the song, as on Spotify
        let named = |t: &str| self.layout.tabs.iter().filter(|x| x.key == "music").flat_map(|x| &x.tiles).find_map(|x| match &x.action {
            TileAction::Open(url) if says(t, &x.label) => Some(url.as_str()),
            _ => None,
        });
        let titles = || self.live.titles.iter().filter(|(_, t)| says(t, &song.title));
        if titles().next().is_some() {
            return titles().find_map(|(w, t)| sites().find(|s| s.1.contains(w)).map(|s| s.0).or_else(|| named(t)));
        }
        Some(sites().next()?.0).filter(|_| sites().count() == 1)
    }

    /// Where in Music a song goes if it is from something without a tile: the one that is `large`. While that is the offer to
    /// get Liner it is YouTube Music, as Liner could not be got otherwise.
    fn host(&self, tab: usize, large: usize) -> usize {
        let tiles = &self.layout.tabs[tab].tiles;
        let offer = |t: &Tile| t.action == TileAction::Liner && self.tile_item(t).is_none() && self.swapped(t).is_none();
        if !offer(&tiles[large]) {
            return large;
        }
        let other = |id: Option<&str>| tiles.iter().position(|t| !offer(t) && id.is_none_or(|id| t.id == id));
        other(Some("music.ytmusic")).or_else(|| other(None)).unwrap_or(large)
    }

    /// The song a tile shows. It is on the service whose song it is, also while it is paused. While anything else plays,
    /// such as a browser, it is on the large tile.
    pub fn song_on(&self, t: &Tile) -> Option<&crate::guide::Song> {
        let song = self.song_now()?;
        let i = self.layout.tabs.iter().position(|x| x.key == "music" && x.tiles.iter().any(|x| x.id == t.id))?;
        let tiles = &self.layout.tabs[i].tiles;
        let n = self.playing_tile(i).or_else(|| song.playing.then(|| self.host(i, largest(&tiles.iter().map(|t| t.rect).collect::<Vec<_>>()))))?;
        (tiles[n].id == t.id).then_some(song)
    }

    /// The song a tile shows though something else plays it, such as a browser, which does not say for which service.
    /// If the website of the tile is open, it is most likely that one.
    pub fn song_of_others(&self, t: &Tile) -> Option<&crate::guide::Song> {
        let song = self.song_on(t)?;
        let tab = self.layout.tabs.iter().position(|x| x.key == "music")?;
        let open = self.tile_item(t).is_some_and(|r| self.open_as(&self.item(r).target).is_some());
        let likely = open && crate::recall::is_browser(&song.app) && !self.live.titles.iter().any(|(_, t)| says(t, &song.title));
        (!likely && self.playing_tile(tab).is_none()).then_some(song)
    }

    /// Whether what is playing can be seen on the dashboard, or is one step away. Otherwise it is enough to know it soon.
    pub fn wants_song(&self) -> bool {
        if let Some(s) = self.screens.last() {
            // Its buttons are there.
            return matches!(s, Screen::Details(d) if d.music);
        }
        self.layout.tabs.iter().position(|t| t.key == "music").is_some_and(|i| i.abs_diff(self.tab) <= 1)
    }

    /// The game or app a tile stands for.
    pub fn tile_item(&self, t: &Tile) -> Option<Ref> {
        if let Some(w) = self.book.tiles.get(&t.id) {
            return self.find(&w.target);
        }
        match &t.action {
            TileAction::Recent(n) => self.home_item(*n),
            TileAction::RecentGame(n) => self.recent_of(false, *n),
            TileAction::RecentApp(n) => self.recent_app(*n),
            TileAction::Youtube => self.find(YOUTUBE),
            TileAction::Liner => self.liner_app(),
            // The app itself, if it is installed, rather than its website.
            TileAction::Open(u) => self.find(u).or_else(|| {
                let same = |g: &Game| u.starts_with("http") && g.title.eq_ignore_ascii_case(&t.label);
                self.apps.iter().position(same).map(|i| Ref { app: true, i })
            }),
            _ => None,
        }
    }

    pub fn swapped(&self, t: &Tile) -> Option<&Swap> {
        self.book.tiles.get(&t.id)
    }

    /// Whether another app can take this tile's place.
    pub fn can_swap(&self, tab: usize, t: &Tile) -> bool {
        matches!(self.layout.tabs[tab].key.as_str(), "media" | "music" | "apps") && matches!(t.action, TileAction::Open(_) | TileAction::Youtube | TileAction::Liner | TileAction::Browser | TileAction::RecentApp(1..))
    }

    /// Tiles for friends are only there while there is a friend to show.
    pub fn shown(&self, t: &Tile) -> bool {
        !matches!(t.action, TileAction::Friend(n) if n >= self.friends.online.len())
    }

    /// True while letters should go to a text box.
    pub fn typing(&self) -> bool {
        (self.guide.is_none() || self.join_typing()) && self.osk.is_some()
    }

    pub fn focused_tile(&self) -> &Tile {
        &self.layout.tabs[self.tab].tiles[self.focus[self.tab]]
    }

    pub fn type_char(&mut self, c: char) {
        if let Some(q) = self.text()
            && !c.is_control()
            && q.chars().count() < TEXT_MAX
        {
            q.push(c);
        }
    }

    pub fn delete_char(&mut self) {
        self.text().map(String::pop);
    }

    /// The box that letters go to.
    fn text(&mut self) -> Option<&mut String> {
        match (&mut self.entry, &mut self.picker) {
            (Some(e), _) => Some(&mut e.text),
            (None, Some(p)) => Some(&mut p.query),
            _ => None,
        }
    }

    fn scale_to(&mut self, k: (usize, usize), to: f64, now: f64) {
        let (dur, ease) = if to > 1.0 { (0.160, Ease::CubicOut) } else { (0.120, Ease::SineOut) };
        let t = self.scales.get(&k).copied().unwrap_or(Tween::fixed(1.0)).retarget(to, now, dur, ease);
        self.scales.insert(k, t);
    }

    pub fn scale(&self, tab: usize, tile: usize, now: f64) -> f64 {
        self.scales.get(&(tab, tile)).map_or(1.0, |t| t.at(now))
    }

    pub fn set_focus(&mut self, tile: usize, now: f64) {
        self.leave_bar(now);
        let old = self.focus[self.tab];
        if old != tile {
            self.scale_to((self.tab, old), 1.0, now);
            self.scale_to((self.tab, tile), 1.07, now);
            self.focus[self.tab] = tile;
            self.anchor = anchor_of(self.focused_tile());
            self.play(Sound::Focus);
        }
    }

    pub fn go_tab(&mut self, to: usize, now: f64) {
        self.enter_tab(to, Enter::Usual, now);
    }

    fn enter_tab(&mut self, to: usize, how: Enter, now: f64) {
        if to == self.tab || to >= self.layout.tabs.len() {
            return;
        }
        self.scale_to((self.tab, self.focus[self.tab]), 1.0, now);
        self.view = if self.view.done(now) {
            Tween::new(self.tab as f64, to as f64, now, SLIDE, Ease::QuartInOut)
        } else {
            self.view.retarget(to as f64, now, HURRIED, Ease::CubicOut)
        };
        self.tab = to;
        let tab = &self.layout.tabs[to];
        self.focus[to] = match how {
            Enter::Usual => self.start_focus(to),
            Enter::Left(y) => self.edge(tab, true, y),
            Enter::Right(y) => self.edge(tab, false, y),
        };
        let mut at = anchor_of(self.focused_tile());
        if let Enter::Left(y) | Enter::Right(y) = how {
            let [_, top, _, h] = self.focused_tile().rect;
            at.1 = y.clamp(top, top + h);
        }
        self.anchor = at;
        if !self.bar {
            self.scale_to((to, self.focus[to]), 1.07, now);
        }
        self.play(Sound::Tab);
    }

    /// Where the focus starts in a tab: on what was played last if that is there, so that A plays on.
    fn start_focus(&self, tab: usize) -> usize {
        // The same goes for the service that was used last.
        let used = self.playing_tile(tab).or_else(|| {
            let id = self.book.large.get(&self.layout.tabs[tab].key)?;
            self.layout.tabs[tab].tiles.iter().position(|t| t.id == *id)
        });
        if let Some(n) = used {
            return n;
        }
        let tab = &self.layout.tabs[tab];
        tab.tiles.iter().position(|t| shows_last(t) && (self.scanning || self.tile_item(t).is_some())).unwrap_or_else(|| default_focus(tab))
    }

    /// Every tab as it is when it is entered for the first time.
    pub(crate) fn start_over(&mut self, now: f64) {
        self.scale_to((self.tab, self.focus[self.tab]), 1.0, now);
        for i in 0..self.layout.tabs.len() {
            self.focus[i] = self.start_focus(i);
        }
        self.anchor = anchor_of(self.focused_tile());
        if !self.bar {
            self.scale_to((self.tab, self.focus[self.tab]), 1.07, now);
        }
    }

    /// Nothing was ever played, so nothing can be done on the tile that shows what was played last.
    fn leave_empty_tiles(&mut self) {
        if self.scanning || self.scanning_apps {
            return;
        }
        for i in 0..self.layout.tabs.len() {
            let (was, t) = (self.focus[i], &self.layout.tabs[i].tiles[self.focus[i]]);
            if !shows_last(t) || self.tile_item(t).is_some() {
                continue;
            }
            self.focus[i] = self.start_focus(i);
            if i == self.tab {
                self.scales.insert((i, was), Tween::fixed(1.0));
                if !self.bar {
                    self.scales.insert((i, self.focus[i]), Tween::fixed(1.07));
                }
                self.anchor = anchor_of(self.focused_tile());
            }
        }
    }

    /// The tile at one side of a tab that is nearest to a height.
    fn edge(&self, tab: &Tab, left: bool, y: f64) -> usize {
        let side = |t: &Tile| if left { t.rect[0] } else { -(t.rect[0] + t.rect[2]) };
        let all = || tab.tiles.iter().enumerate().filter(|(_, t)| self.shown(t));
        let end = all().map(|(_, t)| side(t)).fold(f64::MAX, f64::min);
        let miss = |t: &Tile| (t.rect[1] - y).max(y - t.rect[1] - t.rect[3]).max(0.0);
        all().filter(|(_, t)| side(t) < end + 8.0).min_by(|a, b| miss(a.1).total_cmp(&miss(b.1))).map_or(0, |(i, _)| i)
    }

    /// Going right comes in on the left of the next tab, and going left on the right of the previous one.
    fn step_tab(&mut self, d: isize, now: f64) {
        if let Some(to) = self.tab.checked_add_signed(d) {
            let y = self.anchor.1;
            self.enter_tab(to, if d > 0 { Enter::Left(y) } else { Enter::Right(y) }, now);
        }
    }

    fn enter_bar(&mut self, now: f64) {
        if !self.bar {
            self.bar = true;
            self.bar_glow = self.bar_glow.retarget(1.0, now, 0.140, Ease::CubicOut);
            self.scale_to((self.tab, self.focus[self.tab]), 1.0, now);
            self.play(Sound::Focus);
        }
    }

    fn leave_bar(&mut self, now: f64) {
        if self.bar {
            self.bar = false;
            self.bar_glow = self.bar_glow.retarget(0.0, now, 0.140, Ease::SineOut);
            self.scale_to((self.tab, self.focus[self.tab]), 1.07, now);
        }
    }

    fn on_bar(&mut self, a: Action, now: f64) {
        let last = self.layout.tabs.len() - 1;
        let to = match a {
            Action::Left | Action::PrevTab => self.tab.saturating_sub(1),
            Action::Right | Action::NextTab => (self.tab + 1).min(last),
            Action::JumpBack => 0,
            Action::JumpNext => last,
            Action::Down | Action::Activate | Action::Back | Action::Caps => {
                self.leave_bar(now);
                return self.play(Sound::Focus);
            }
            Action::Up | Action::Details | Action::Symbols | Action::Guide | Action::Power => return,
            Action::Search | Action::Options => return self.dash_button(a, now),
        };
        // Down from here starts at the top left.
        self.enter_tab(to, Enter::Left(0.0), now);
    }

    pub(crate) fn remember(&mut self, target: &str) {
        let t = unix_now();
        self.book.opened.insert(target.into(), t);
        self.book.cleared.remove(target);
        for g in self.games.iter_mut().chain(&mut self.apps).filter(|g| g.target == target) {
            g.last_played = t;
        }
        self.fx.push(Effect::SaveBook);
        // The screens stay as they are until they are opened again.
        let screens = std::mem::take(&mut self.screens);
        self.refresh();
        self.screens = screens;
    }

    pub fn input(&mut self, a: Action, now: f64) {
        self.tick(now);
        if self.guide.is_some() {
            return self.guide_input(a, now);
        }
        if self.interlude.is_some() {
            return self.interlude_input(a, now);
        }
        if self.live.starting.is_some() {
            return self.starting_input(a, now);
        }
        if self.question.is_some() {
            return self.question_input(a, now);
        }
        if self.osk.is_some() {
            return self.osk_input(a, now);
        }
        if self.picker.is_some() {
            return self.picker_input(a, now);
        }
        if !self.screens.is_empty() {
            return self.screen_input(a, now);
        }
        if self.bar {
            return self.on_bar(a, now);
        }
        match a {
            Action::PrevTab => self.step_tab(-1, now),
            Action::NextTab => self.step_tab(1, now),
            Action::Left | Action::Right | Action::Up | Action::Down => {
                let tiles = &self.layout.tabs[self.tab].tiles;
                match neighbour(tiles, self.focus[self.tab], a, self.anchor, |t| self.shown(t)) {
                    Some(i) => {
                        let at = self.anchor;
                        self.set_focus(i, now);
                        // Keep the row while going sideways, and the column while going up or down.
                        let [x, y, w, h] = self.focused_tile().rect;
                        match a {
                            Action::Left | Action::Right => self.anchor.1 = at.1.clamp(y, y + h),
                            _ => self.anchor.0 = at.0.clamp(x, x + w),
                        }
                    }
                    None if a == Action::Left => self.step_tab(-1, now),
                    None if a == Action::Right => self.step_tab(1, now),
                    None if a == Action::Up => self.enter_bar(now),
                    None => {}
                }
            }
            Action::Back => {
                if let Some(i) = self.layout.tabs.iter().position(|t| t.key == "home").filter(|&i| i != self.tab) {
                    self.go_tab(i, now);
                }
            }
            Action::Activate => self.activate(now),
            Action::Caps => self.enter_bar(now),
            _ => self.dash_button(a, now),
        }
    }

    /// Buttons that do the same on a tile and on the row of tabs.
    fn dash_button(&mut self, a: Action, now: f64) {
        match a {
            Action::Details => {
                let t = self.focused_tile();
                let (id, item, swap) = (t.id.clone(), self.tile_item(t), self.can_swap(self.tab, t));
                match item {
                    Some(r) => {
                        self.play(Sound::Select);
                        self.open_details(r, swap.then_some(id), now);
                    }
                    None if swap => {
                        self.play(Sound::Select);
                        self.open_chooser(crate::lists::Purpose::Replace(id), now);
                    }
                    None => {}
                }
            }
            Action::Search => {
                self.play(Sound::Select);
                self.open_shelf(Which::Games, now);
            }
            Action::Options => {
                self.guide_press(false, now);
                self.guide_page(crate::guide::PAGES - 1, now);
            }
            Action::JumpBack => self.go_tab(0, now),
            Action::JumpNext => self.go_tab(self.layout.tabs.len() - 1, now),
            _ => {}
        }
    }

    pub(crate) fn activate(&mut self, now: f64) {
        self.play(Sound::Select);
        if let Some(song) = self.song_of_others(self.focused_tile()) {
            // To what plays it, or at least to its buttons.
            return match self.live.open.iter().find(|o| o.title == song.app && !o.windows.is_empty()).cloned() {
                Some(o) => self.enter(o, now),
                None => {
                    self.guide_press(false, now);
                    self.guide_page(crate::guide::MUSIC, now);
                }
            };
        }
        self.note_service(self.tab, self.focus[self.tab]);
        let t = self.focused_tile();
        if let Some((.., a)) = self.offer(t) {
            return self.run(a, now);
        }
        if let Some(w) = self.swapped(t).cloned() {
            return match self.find(&w.target) {
                Some(r) => self.launch(r, now),
                None => self.fx.push(Effect::Open { target: w.target, args: w.args, what: What::Link }),
            };
        }
        match (&t.action, self.tile_item(t)) {
            (TileAction::Open(_), Some(r)) => self.launch(r, now),
            (a, _) => self.run(a.clone(), now),
        }
    }

    fn launch_recent(&mut self, r: Option<Ref>, now: f64) {
        match r {
            Some(r) => self.launch(r, now),
            None => self.say(if self.scanning { "Still looking for games" } else { "Nothing here yet" }, now),
        }
    }

    /// Change a setting and say what it is now.
    fn flip(&mut self, get: impl Fn(&mut Settings) -> &mut bool, on: &str, off: &str, now: f64) {
        let v = get(&mut self.settings);
        *v = !*v;
        let on = if *v { on } else { off };
        self.say(on, now);
        self.fx.push(Effect::SaveSettings);
    }

    pub(crate) fn run(&mut self, action: TileAction, now: f64) {
        match action {
            TileAction::Open(target) if target == crate::accounts::MY_PAGE => match self.steam_id() {
                Some(id) => self.fx.push(Effect::Open { target: format!("steam://url/SteamIDPage/{id}"), args: String::new(), what: What::Link }),
                None => {
                    // The Guide may be over something else.
                    self.fx.push(Effect::ShowLauncher);
                    self.open_accounts(false, now);
                }
            },
            TileAction::Open(target) => self.fx.push(Effect::Open { target, args: String::new(), what: What::Link }),
            TileAction::MyGames => self.open_shelf(Which::Games, now),
            TileAction::MyApps => self.open_shelf(Which::Apps, now),
            TileAction::MyPins => self.open_shelf(Which::Pins, now),
            TileAction::AddGame => self.open_chooser(crate::lists::Purpose::AddGame, now),
            TileAction::AddApp => self.open_chooser(crate::lists::Purpose::AddApp, now),
            TileAction::Recent(n) => self.launch_recent(self.home_item(n), now),
            TileAction::RecentGame(n) => self.launch_recent(self.recent_of(false, n), now),
            TileAction::RecentApp(n) => self.launch_recent(self.recent_app(n), now),
            TileAction::Friends => self.open_friends(now),
            TileAction::Achievements => self.open_all_achievements(now),
            TileAction::Friend(n) => self.chat(n),
            TileAction::Profiles => self.open_people(now),
            TileAction::Youtube => self.youtube(now),
            TileAction::Liner => self.liner(now),
            TileAction::Browser => self.fx.push(Effect::Browser),
            TileAction::Personalise => self.open_page(Page::Personalise, now),
            TileAction::Settings(p) => self.open_page(p, now),
            TileAction::Startup | TileAction::Boot => {
                if action == TileAction::Startup {
                    self.flip(|s| &mut s.startup, "The Guide will be ready when Windows starts", "Will not wait in the background", now);
                } else {
                    self.flip(|s| &mut s.boot, "The dashboard will open when you sign in", "Will not open when you sign in", now);
                }
                self.fx.push(Effect::Startup);
            }
            TileAction::Fullscreen => {
                self.settings.fullscreen = !self.settings.fullscreen;
                self.fx.push(Effect::Fullscreen(self.settings.fullscreen));
                self.fx.push(Effect::SaveSettings);
            }
            TileAction::Accent => {
                let i = self.accent_index().map_or(0, |i| (i + 1) % ACCENTS.len());
                self.settings.accent = ACCENTS[i].1;
                self.say(t!("Tile colour: {}", crate::lang::tr(ACCENTS[i].0)), now);
                self.fx.push(Effect::SaveSettings);
            }
            TileAction::Sounds => self.flip(|s| &mut s.sounds, "Sounds on", "Sounds off", now),
            TileAction::Minimise => self.flip(|s| &mut s.minimise_on_launch, "Hides when a game starts", "Stays open when a game starts", now),
            TileAction::Rescan => {
                (self.scanning, self.scanning_apps) = (true, true);
                self.say("Looking for games and apps", now);
                self.fx.push(Effect::Rescan);
            }
            TileAction::Artwork => {
                self.flip(|s| &mut s.download_artwork, "Looking for artwork", "Artwork downloads off", now);
                if self.settings.download_artwork {
                    self.fx.push(Effect::GetArtwork);
                }
            }
            TileAction::DataFolder => self.fx.push(Effect::DataFolder),
            TileAction::About => self.say(concat!("RX360 ", env!("CARGO_PKG_VERSION"), ", after DashX360 by zivvoz"), now),
            TileAction::Exit => {
                // Over a game there is nothing to be seen going.
                let over = self.guide.as_ref().is_some_and(|g| g.over_game);
                if !over {
                    self.guide = None;
                }
                self.go(crate::interlude::Kind::Exiting, !over, now);
            }
        }
    }

    pub fn accent_index(&self) -> Option<usize> {
        ACCENTS.iter().position(|a| a.1 == self.settings.accent)
    }

    /// What a settings tile is set to.
    pub fn tile_value(&self, a: &TileAction) -> Option<&'static str> {
        let s = &self.settings;
        let on = match a {
            TileAction::Fullscreen => s.fullscreen,
            TileAction::Sounds => s.sounds,
            TileAction::Minimise => s.minimise_on_launch,
            TileAction::Artwork => s.download_artwork,
            TileAction::Startup => s.startup,
            TileAction::Boot => s.boot,
            TileAction::Accent => return Some(self.accent_index().map_or("Custom", |i| ACCENTS[i].0)),
            _ => return None,
        };
        Some(if on { "On" } else { "Off" })
    }

    /// Say that something is wrong with a file, in a box that stays until it is answered. Several
    /// take their turn. The box opens with the next frame, by when the language has been chosen.
    pub fn warn(&mut self, problem: Problem) {
        let open = self.question.as_ref().is_some_and(|q| q.text == problem.words());
        if !open && !self.warnings.contains(&problem) {
            self.warnings.push_back(problem);
        }
    }

    pub(crate) fn next_warning(&mut self, now: f64) {
        if self.question.is_none()
            && let Some(p) = self.warnings.pop_front()
        {
            self.question = Some(Question { title: t!("File problem"), text: p.words(), answers: vec![("OK", Answer::Nothing)], sel: 0, opened: now });
        }
    }

    /// Windows was told to start another copy of this program. Nothing about that changes unless the user says so.
    pub fn ask_startup(&mut self, now: f64) {
        self.question = Some(Question {
            title: t!("Start this copy with Windows?"),
            text: t!("You had RX360 start with Windows, but this copy is new or was moved. If you say yes, it is listed under Startup apps in Task Manager."),
            answers: vec![("Yes, start this copy", Answer::StartHere(true)), ("No, do not start with Windows", Answer::StartHere(false)), ("Ask me next time", Answer::Nothing)],
            sel: 2,
            opened: now,
        });
    }

    /// Whether pasting would hand over a key that is being asked for.
    pub fn wants_key(&self) -> bool {
        use crate::{friends::Stage as F, picker::Stage as P};
        self.guide.is_none()
            && self.osk.is_none()
            && match (&self.picker, self.screens.last()) {
                (Some(p), _) => matches!(p.stage, P::NeedKey { .. }),
                (None, Some(Screen::Friends(_))) => matches!(self.friends.stage, F::NoKey | F::Refused),
                (None, Some(Screen::Achievements(_))) => self.achievements.stage == crate::achievements::Stage::NoKey,
                (None, Some(Screen::AllAchievements(_))) => self.achievements.games_stage == crate::achievements::Stage::NoKey,
                _ => false,
            }
    }

    /// What turning the mouse wheel does here.
    pub fn wheel(&self, up: bool) -> Option<Action> {
        if self.live.starting.is_some() && self.guide.is_none() {
            return None;
        }
        let covers = matches!(self.screens.last(), Some(Screen::Shelf(s)) if s.menu.is_none() && !s.grid) && self.picker.is_none();
        let any = self.guide.is_some() || self.question.is_some() || self.picker.is_some() || !self.screens.is_empty();
        if !any || self.typing() {
            return None;
        }
        Some(match (covers && self.guide.is_none() && self.question.is_none(), up) {
            (true, true) => Action::Left,
            (true, false) => Action::Right,
            (false, true) => Action::Up,
            (false, false) => Action::Down,
        })
    }

    /// The pointer moved onto something.
    pub fn point(&mut self, h: Hit, now: f64) {
        match h {
            Hit::Tile(i) => self.set_focus(i, now),
            Hit::GuideRow(i) => self.guide_row(i, now),
            Hit::Control(c) => self.guide_control(c),
            Hit::Key(r, c) => self.osk_point(r, c),
            Hit::Pick(i) => self.picker_select(i, false, now),
            Hit::Cover(_) | Hit::Drop(_) | Hit::MenuRow(_) | Hit::Row(_) => self.point_screen(h, now),
            Hit::Tab(_) | Hit::GuidePage(_) => {}
        }
    }

    pub fn click(&mut self, h: Hit, now: f64) {
        match h {
            Hit::Tab(i) => self.go_tab(i, now),
            Hit::GuidePage(p) => self.guide_page(p, now),
            _ => {
                self.point(h, now);
                self.input(Action::Activate, now);
            }
        }
    }

    /// Somebody else opens their Guide. The dashboard stays the way it is, behind it.
    pub fn step_aside(&mut self) {
        (self.osk, self.entry) = (None, None);
        let mut b = self.clone();
        b.fx.clear();
        self.behind = Some(Box::new(b));
    }

    /// Whoever has the Guide goes on to something on the dashboard, which is theirs from now on.
    pub(crate) fn keep_dashboard(&mut self) {
        if self.behind.take().is_some() {
            self.fx.push(Effect::Pictures);
        }
    }

    /// The Guide that somebody else had is closed, so the dashboard is as it was before. What happened to
    /// the PC in the meantime stays.
    pub(crate) fn step_back(&mut self) {
        let Some(b) = self.behind.take() else { return };
        self.note_name();
        let b = *b;
        // Their large tiles are not those of whoever had the Guide.
        self.layout = b.layout;
        self.settings = crate::people::shared(&self.settings, b.settings);
        (self.book, self.signed_out, self.people.current, self.seats.guest) = (b.book, b.signed_out, b.people.current, b.seats.guest);
        (self.tab, self.focus, self.anchor, self.bar, self.bar_glow, self.view, self.scales) = (b.tab, b.focus, b.anchor, b.bar, b.bar_glow, b.view, b.scales);
        (self.screens, self.leaving, self.screens_anim, self.entrance) = (b.screens, b.leaving, b.screens_anim, b.entrance);
        (self.shows, self.finds, self.kept) = (b.shows, b.finds, b.kept);
        (self.friends, self.achievements, self.turn, self.profile) = (b.friends, b.achievements, b.turn, b.profile);
        (self.gamer, self.picker, self.newcomer) = (b.gamer, b.picker, b.newcomer);
        // Something may have been asked since.
        self.question = self.question.take().or(b.question);
        self.history_changed();
        self.fx.push(Effect::SteppedBack);
        self.fx.extend(b.fx);
    }

    /// Finish anything whose time is up.
    pub fn tick(&mut self, now: f64) {
        if let Some(b) = &mut self.behind {
            (b.live, b.window, b.toast) = (self.live.clone(), self.window, None);
            b.clock.clone_from(&self.clock);
        }
        self.guide_tick(now);
        self.interlude_tick(now);
        self.friends_tick(now);
        self.play_tick(now);
        self.next_warning(now);
        self.scales.retain(|_, t| !(t.done(now) && t.to == 1.0));
        self.shelf_tick(now);
        if self.screens_anim.done(now) && self.leaving.is_some() {
            self.leaving = None;
        }
        self.notices_tick(now);
    }

    pub fn wake(&self, now: f64) -> Wake {
        let moving = !self.view.done(now)
            || self.meter.is_some()
            || self.guide_moving(now)
            || !self.entrance.done(now)
            || self.interlude.is_some()
            || !self.bar_glow.done(now)
            || !self.screens_anim.done(now)
            || self.screens_moving(now)
            || self.picker.as_ref().is_some_and(|p| !p.scroll.done(now) || now < p.opened + 0.2)
            || self.osk.as_ref().is_some_and(|o| now < o.opened + 0.2)
            || self.question.as_ref().is_some_and(|q| now < q.opened + 0.2)
            || self.scales.values().any(|t| !t.done(now));
        if moving {
            return Wake::Now;
        }
        let toast = match self.notice_wake(now) {
            Wake::At(t) => Some(t),
            Wake::Now => return Wake::Now,
            Wake::Never => None,
        };
        let next = [toast, self.friends_due(), self.player_due(now), self.starting_wake(now), self.battery_due(now)].into_iter().flatten().fold(f64::MAX, f64::min);
        if next == f64::MAX { Wake::Never } else { Wake::At(next) }
    }
}

fn anchor_of(t: &Tile) -> (f64, f64) {
    let (x, y) = t.centre();
    // Between two tiles under the middle of a wide one, the left one wins.
    (x - 2.0, y)
}

/// The tile next to the current one. Sideways, only tiles on the same rows count, so that the
/// last one of a row leads on to the next tab.
pub fn neighbour(tiles: &[Tile], cur: usize, a: Action, at: (f64, f64), shown: impl Fn(&Tile) -> bool) -> Option<usize> {
    let sideways = match a {
        Action::Left | Action::Right => true,
        Action::Up | Action::Down => false,
        _ => return None,
    };
    let forward = matches!(a, Action::Right | Action::Down);
    let span = |t: &Tile, along: bool| {
        let [x, y, w, h] = t.rect;
        if along == sideways { (x, x + w) } else { (y, y + h) }
    };
    let ((start, end), (lo, hi)) = (span(&tiles[cur], true), span(&tiles[cur], false));
    let eye = if sideways { at.1 } else { at.0 };
    let score = |t: &Tile| {
        let ((s, e), (l, h)) = (span(t, true), span(t, false));
        let gap = if forward { s - end } else { start - e };
        let beside = h.min(hi) - l.max(lo) > 8.0;
        let miss = (l - eye).max(eye - h).max(0.0);
        // Gaps that differ by a few pixels are the same column.
        (gap > -8.0 && (beside || !sideways)).then_some((!beside, (gap / 12.0).round() as i64, miss))
    };
    tiles
        .iter()
        .enumerate()
        .filter(|(i, t)| *i != cur && shown(t))
        .filter_map(|(i, t)| Some((score(t)?, i)))
        .min_by(|a, b| (a.0.0, a.0.1).cmp(&(b.0.0, b.0.1)).then(a.0.2.total_cmp(&b.0.2)))
        .map(|(_, i)| i)
}

/// The large tile with what was played last.
fn shows_last(t: &Tile) -> bool {
    matches!(t.action, TileAction::Recent(0) | TileAction::RecentGame(0))
}

/// The tile at the top left.
/// Whether these are names of the same app, however they are written.
fn same_name(a: &str, b: &str) -> bool {
    let plain = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let a = plain(a);
    !a.is_empty() && a == plain(b)
}

/// Whether the title of a window has this in it.
fn says(title: &str, what: &str) -> bool {
    what.chars().count() > 2 && title.to_lowercase().contains(&what.to_lowercase())
}

/// The first of the largest.
fn largest(rects: &[[f64; 4]]) -> usize {
    let size = |i: usize| rects[i][2] * rects[i][3];
    (0..rects.len()).rev().max_by(|a, b| size(*a).total_cmp(&size(*b))).unwrap_or(0)
}

fn default_focus(tab: &Tab) -> usize {
    let left = tab.tiles.iter().map(|t| t.rect[0]).fold(f64::MAX, f64::min);
    let key = |i: &usize| {
        let [x, y, ..] = tab.tiles[*i].rect;
        if x > left + 8.0 { f64::MAX } else { y }
    };
    (0..tab.tiles.len()).min_by(|a, b| key(a).total_cmp(&key(b))).unwrap_or(0)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::notice::About;

    pub(crate) fn state() -> State {
        let mut s = State::new(Layout::built_in(), Settings::default(), 0.0);
        s.take_effects();
        s
    }
    /// The last one was played most recently.
    pub(crate) fn games(n: usize) -> Vec<Game> {
        let one = |i| Game { title: format!("G{i:03}"), target: format!("steam://rungameid/{i}"), last_played: i as u64, source: Source::Steam, ..Default::default() };
        (0..n).map(one).collect()
    }
    pub(crate) fn app(title: &str, opened: u64) -> Game {
        Game { title: title.into(), target: format!("{title}.exe"), last_played: opened, source: Source::Desktop, ..Default::default() }
    }
    /// What was opened. The launch screen is gone afterwards, as if a while had passed.
    pub(crate) fn opened(s: &mut State) -> Vec<String> {
        s.live.starting = None;
        s.take_effects().into_iter().filter_map(|e| if let Effect::Open { target, .. } = e { Some(target) } else { None }).collect()
    }
    fn id(s: &State) -> &str {
        &s.focused_tile().id
    }
    fn tab_key(s: &State) -> &str {
        &s.layout.tabs[s.tab].key
    }
    fn friends(n: usize) -> crate::friends::Reply {
        let one = |i: usize| crate::friends::Friend { id: i.to_string(), name: format!("F{i}"), status: "Online", ..Default::default() };
        crate::friends::Reply::Online { friends: (0..n).map(one).collect(), total: 50 }
    }

    #[test]
    fn home_navigation_follows_the_grid() {
        let mut s = state();
        s.set_focus(0, 0.5);
        assert_eq!((tab_key(&s), id(&s)), ("home", "home.games"));
        s.input(Action::Down, 1.0);
        assert_eq!(id(&s), "home.pins");
        s.input(Action::Right, 2.0);
        assert_eq!(id(&s), "home.feature");
        s.input(Action::Left, 3.0);
        assert_eq!(id(&s), "home.pins", "back to where it came from");
        s.input(Action::Right, 4.0);
        s.input(Action::Down, 5.0);
        assert_eq!(id(&s), "home.b");
        s.input(Action::Right, 6.0);
        s.input(Action::Right, 7.0);
        assert_eq!(id(&s), "home.f");
    }

    #[test]
    fn the_focus_starts_on_what_was_played_last() {
        // Before the games are known it is there already, so that it does not jump once they are.
        let fresh = || State::new(Layout::built_in(), Settings::default(), 0.0);
        let mut s = fresh();
        assert_eq!(id(&s), "home.feature");
        s.set_games(games(3));
        s.set_apps(vec![]);
        assert_eq!(id(&s), "home.feature");
        s.take_effects();
        s.input(Action::Activate, 1.0);
        let last = s.item(s.recent[0]).target.clone();
        assert_eq!(opened(&mut s), [last], "A plays on");
        let mut s = fresh();
        s.set_games(games(3));
        s.set_apps(vec![]);
        for (tab, tile) in [("games", "games.feature"), ("media", "media.youtube"), ("home", "home.feature")] {
            s.go_tab(s.layout.tabs.iter().position(|t| t.key == tab).unwrap(), 2.0);
            assert_eq!(id(&s), tile);
        }
        // Where someone went, they stay.
        s.set_focus(1, 3.0);
        s.set_games(games(4));
        assert_eq!(id(&s), "home.pins");
        // With nothing to play there is nothing to start on.
        let mut s = fresh();
        s.set_games(vec![]);
        assert_eq!(id(&s), "home.feature", "an app may still be there");
        s.set_apps(vec![]);
        assert_eq!(id(&s), "home.games");
        assert!(s.scale(0, 0, 1.0) > 1.05 && s.scale(0, 3, 1.0) < 1.01, "it also looks selected");
        s.go_tab(3, 4.0);
        assert_eq!(id(&s), "games.mine");
    }

    #[test]
    fn every_section_fills_the_same_box() {
        for t in Layout::built_in().tabs {
            let r = || t.tiles.iter().map(|t| t.rect);
            let (min, max) = (|i: usize| r().map(|r| r[i]).fold(f64::MAX, f64::min), |i: usize| r().map(|r| r[i] + r[i + 2]).fold(0.0, f64::max));
            assert_eq!([min(0), max(0)], crate::scene::HUB, "{}", t.key);
            assert_eq!([min(1), max(1)], [31.0, 428.0], "{}", t.key);
        }
    }

    #[test]
    fn the_end_of_a_section_leads_to_the_start_of_the_next() {
        let mut s = state();
        s.friends_reply(friends(6), 0.5);
        // All the way right along every row of tiles, then all the way back.
        for row in 0..3 {
            let mut t = 1.0;
            s.go_tab(0, t);
            s.set_focus(0, t);
            for _ in 0..row {
                s.input(Action::Down, t);
            }
            let mut tab = 0;
            for _ in 0..60 {
                t += 1.0;
                s.input(Action::Right, t);
                if s.tab != tab {
                    assert_eq!(s.tab, tab + 1);
                    assert!(sides(&s).0, "{} starts at its left", id(&s));
                    tab = s.tab;
                }
            }
            assert_eq!(tab_key(&s), "settings");
            assert!(sides(&s).1, "stops at the right of the last section");
            for _ in 0..60 {
                t += 1.0;
                s.input(Action::Left, t);
                if s.tab != tab {
                    assert_eq!(s.tab, tab - 1);
                    assert!(sides(&s).1, "{} starts at its right", id(&s));
                    tab = s.tab;
                }
            }
            assert_eq!(tab_key(&s), "home");
            assert!(sides(&s).0);
        }
    }

    /// Whether the focus is in the first or last column of its section.
    fn sides(s: &State) -> (bool, bool) {
        let tiles: Vec<&Tile> = s.layout.tabs[s.tab].tiles.iter().filter(|t| s.shown(t)).collect();
        let [x, _, w, _] = s.focused_tile().rect;
        let left = tiles.iter().map(|t| t.rect[0]).fold(f64::MAX, f64::min);
        let right = tiles.iter().map(|t| t.rect[0] + t.rect[2]).fold(0.0, f64::max);
        (x < left + 8.0, x + w > right - 8.0)
    }

    #[test]
    fn going_sideways_keeps_to_the_same_height() {
        let mut s = state();
        s.set_focus(0, 0.5);
        s.input(Action::Down, 1.0);
        s.input(Action::Down, 1.0);
        assert_eq!(id(&s), "home.steam");
        for i in 0..4 {
            s.input(Action::Right, 2.0 + i as f64);
        }
        assert_eq!((tab_key(&s), id(&s)), ("social", "social.community"), "the bottom row leads to the bottom row");
        s.input(Action::Left, 9.0);
        assert_eq!(id(&s), "home.f");
    }

    #[test]
    fn every_tile_can_be_reached() {
        for tab in Layout::built_in().tabs {
            let mut seen = vec![default_focus(&tab)];
            let mut i = 0;
            while i < seen.len() {
                for a in [Action::Left, Action::Right, Action::Up, Action::Down] {
                    let c = tab.tiles[seen[i]].centre();
                    if let Some(n) = neighbour(&tab.tiles, seen[i], a, c, |_| true).filter(|n| !seen.contains(n)) {
                        seen.push(n);
                    }
                }
                i += 1;
            }
            assert_eq!(seen.len(), tab.tiles.len(), "unreachable tile on {}", tab.key);
        }
    }

    #[test]
    fn tiles_do_not_overlap() {
        for tab in Layout::built_in().tabs {
            for (i, a) in tab.tiles.iter().enumerate() {
                for b in &tab.tiles[i + 1..] {
                    let apart = |k: usize| a.rect[k] + a.rect[k + 2] <= b.rect[k] || b.rect[k] + b.rect[k + 2] <= a.rect[k];
                    assert!(apart(0) || apart(1), "{} and {}", a.id, b.id);
                }
            }
        }
    }

    #[test]
    fn the_top_bar_moves_quickly_between_sections() {
        let mut s = state();
        s.input(Action::Caps, 1.0); // the left stick, pressed
        assert!(s.bar);
        // Faster than one slide takes.
        for i in 0..6 {
            s.input(Action::Right, 1.1 + 0.05 * i as f64);
        }
        assert_eq!((tab_key(&s), s.bar), ("settings", true));
        assert_eq!(s.view.to, 6.0);
        s.input(Action::Left, 2.0);
        assert_eq!(tab_key(&s), "apps");
        s.input(Action::Down, 2.1);
        assert_eq!((s.bar, id(&s)), (false, "apps.mine"), "down goes into the section, at its start");
        s.input(Action::Up, 3.0);
        assert!(s.bar, "up from the top row does the same as the stick");
        s.input(Action::Activate, 3.1);
        assert!(!s.bar);
        s.input(Action::Down, 3.2);
        assert_eq!(id(&s), "apps.discord");
    }

    fn at<'a>(s: &'a State, id: &str) -> &'a Tile {
        s.layout.tabs.iter().flat_map(|t| &t.tiles).find(|t| t.id == id).unwrap()
    }

    #[test]
    fn tiles_with_nothing_to_show_offer_something() {
        let mut s = state();
        let offers = |s: &State, tab: &str| -> Vec<String> {
            let t = s.layout.tabs.iter().find(|t| t.key == tab).unwrap();
            t.tiles.iter().filter_map(|t| s.offer(t)).map(|o| o.0.to_string()).collect()
        };
        assert!(offers(&s, "home").is_empty(), "games may be found any moment");
        s.set_games(vec![]);
        s.set_apps(vec![]);
        assert_eq!(offers(&s, "home"), ["Add a Game", "Games & Apps", "Game Store", "Look Again", "Achievements", "Personalise"]);
        assert_eq!(offers(&s, "games"), ["Add a Game", "Games & Apps", "Look Again"], "the store is there already");
        assert_eq!(offers(&s, "apps")[0], "Add an App");
        // Each does what it says.
        s.set_focus(s.layout.tabs[0].tiles.iter().position(|t| t.id == "home.feature").unwrap(), 1.0);
        s.input(Action::Activate, 1.0);
        assert!(matches!(s.screens.last(), Some(Screen::Chooser(crate::lists::Purpose::AddGame, _))));
        s.input(Action::Back, 2.0);
        for (name, does) in [("Game Store", Effect::Open { target: "steam://store".into(), args: String::new(), what: What::Link }), ("Look Again", Effect::Rescan)] {
            s.take_effects();
            s.set_focus(s.layout.tabs[0].tiles.iter().position(|t| s.offer(t).is_some_and(|o| o.0 == name)).unwrap(), 3.0);
            s.input(Action::Activate, 3.0);
            assert!(s.take_effects().contains(&does), "{name}");
            (s.scanning, s.scanning_apps) = (false, false);
        }
        // With two games there are two fewer, in the same order.
        s.set_games(games(2));
        assert_eq!(offers(&s, "home"), ["Add a Game", "Games & Apps", "Game Store", "Look Again"]);
        assert_eq!(offers(&s, "games"), ["Add a Game"]);
    }

    #[test]
    fn the_service_used_last_is_on_the_large_tile() {
        let mut s = state();
        let (big, small) = (at(&s, "media.netflix").rect, at(&s, "media.twitch").rect);
        let tab = s.layout.tabs.iter().position(|t| t.key == "media").unwrap();
        s.go_tab(tab, 1.0);
        s.set_focus(s.layout.tabs[tab].tiles.iter().position(|t| t.id == "media.twitch").unwrap(), 1.0);
        s.take_effects();
        s.input(Action::Activate, 1.0);
        assert!(s.take_effects().contains(&Effect::SaveBook));
        assert_eq!(at(&s, "media.twitch").rect, small, "nothing moves while it is being looked at");
        s.arrange();
        assert_eq!((at(&s, "media.twitch").rect, at(&s, "media.netflix").rect), (big, small), "the two change places");
        assert_eq!(id(&s), "media.twitch", "and it is still the one that is selected");
        // Another one takes its place, and the first goes back to where it was.
        let plex = at(&s, "media.plex").rect;
        s.book.large.insert("media".into(), "media.plex".into());
        s.arrange();
        assert_eq!((at(&s, "media.plex").rect, at(&s, "media.netflix").rect, at(&s, "media.twitch").rect), (big, plex, small));
        s.go_tab(0, 5.0);
        s.go_tab(tab, 9.0);
        assert_eq!(id(&s), "media.plex", "it is also where one starts");
        s.book.large.insert("media".into(), "gone".into());
        s.arrange();
        assert_eq!(at(&s, "media.netflix").rect, big);
        // Somebody else's Guide does not change whose it is.
        s.book.large.insert("media".into(), "media.twitch".into());
        s.arrange();
        s.step_aside();
        s.become_person("2".into(), Settings::default(), Book { large: [("media".to_string(), "media.plex".to_string())].into(), ..Default::default() }, 10.0);
        assert_eq!(at(&s, "media.plex").rect, big);
        s.step_back();
        assert_eq!((at(&s, "media.twitch").rect, at(&s, "media.plex").rect), (big, plex));
        // So it is if the dashboard opens there.
        let mut s = State::new(Layout::built_in(), Settings { start_section: "media".into(), ..Default::default() }, 0.0);
        s.book.large.insert("media".into(), "media.twitch".into());
        s.arrange();
        s.start_over(0.0);
        assert_eq!((id(&s), at(&s, "media.twitch").rect), ("media.twitch", big));
        // An app counts when it was opened in another way, too.
        s.set_apps(vec![app("Spotify", 0)]);
        s.note_used("Spotify.exe");
        assert_eq!(s.book.large["music"], "music.spotify");
    }

    #[test]
    fn a_song_is_on_the_tile_of_who_plays_it() {
        use crate::guide::Song;
        let mut s = state();
        let song = |app: &str, playing| Some(Song { title: "One".into(), app: app.into(), playing, ..Default::default() });
        let shown = |s: &State| -> Vec<String> { s.layout.tabs.iter().flat_map(|t| &t.tiles).filter(|t| s.song_on(t).is_some()).map(|t| t.id.clone()).collect() };
        s.set_apps(vec![app("Liner", 0)]);
        let big = at(&s, "music.liner").rect;
        assert!(s.set_player(song("Apple Music", true), None, 1.0) && !s.set_player(song("Apple Music", true), None, 1.5), "the same song plays on");
        assert_eq!((shown(&s), at(&s, "music.apple").rect), (vec!["music.apple".to_string()], big));
        // Browsers and the like do not say which service it is.
        s.set_player(song("Chrome", true), None, 2.0);
        assert_eq!(shown(&s), ["music.liner"]);
        // While the section is in view it only shows the song, and nothing moves.
        let tab = s.layout.tabs.iter().position(|t| t.key == "music").unwrap();
        s.go_tab(tab, 3.0);
        s.set_player(song("SOUNDCLOUD", true), None, 9.0);
        assert_eq!((shown(&s), at(&s, "music.liner").rect), (vec!["music.soundcloud".to_string()], big));
        s.set_player(song("SOUNDCLOUD", false), None, 10.0);
        assert_eq!(shown(&s), ["music.soundcloud"], "it is paused, and can go on from there");
        s.set_player(song("Chrome", false), None, 10.5);
        assert!(shown(&s).is_empty(), "nobody knows whose it is, so it does not stay in the way");
        assert!(s.wants_song());
        s.go_tab(0, 11.0);
        assert!(!s.wants_song(), "nobody can see it from here");
        // Before Liner is here, its tile stays free, as it could not be got otherwise. The song is large all the same.
        s.set_apps(vec![]);
        s.set_player(song("Chrome", true), None, 12.0);
        assert_eq!((shown(&s), at(&s, "music.ytmusic").rect), (vec!["music.ytmusic".to_string()], big));
        assert_ne!(at(&s, "music.liner").rect, big);
        s.set_player(None, None, 13.0);
        assert_eq!((shown(&s).len(), at(&s, "music.liner").rect), (0, big));
        // It starts while the section is in view.
        s.go_tab(tab, 14.0);
        s.set_player(song("Chrome", true), None, 20.0);
        assert_eq!((shown(&s), at(&s, "music.liner").rect), (vec!["music.ytmusic".to_string()], big));
    }

    #[test]
    fn a_song_in_a_browser_is_of_the_website_that_is_open() {
        use crate::{guide::Song, play::Open};
        let mut s = state();
        s.set_apps(vec![]);
        let site = |url: &str, w: isize| Open { title: url.into(), target: Some(url.into()), app: true, shared: true, windows: vec![w] };
        let tile = |s: &State| s.layout.tabs.iter().flat_map(|t| &t.tiles).find(|t| s.song_on(t).is_some()).map(|t| t.id.clone());
        let play = |s: &mut State, app: &str| _ = s.set_player(Some(Song { title: "One".into(), app: app.into(), playing: true, ..Default::default() }), None, 1.0);
        s.set_open(vec![site("https://music.youtube.com", 6)], None, false, 1.0);
        for browser in ["Google Chrome", "Microsoft Edge", "MSEdge", "Firefox", "Opera GX Browser"] {
            play(&mut s, browser);
            assert_eq!(tile(&s).as_deref(), Some("music.ytmusic"), "{browser}");
        }
        assert_eq!(at(&s, "music.ytmusic").rect, s.made[4][2], "it has the large tile");
        let of = |s: &State| s.layout.tabs.iter().flat_map(|t| &t.tiles).find(|t| s.song_on(t).is_some()).is_some_and(|t| s.song_of_others(t).is_none());
        play(&mut s, "VLC");
        assert!(!of(&s), "that is no browser");
        // With a second one it could be either, unless the title of a window says it.
        let soundcloud = "https://soundcloud.com";
        s.set_open(vec![site(soundcloud, 6), site("https://www.twitch.tv", 7)], None, false, 2.0);
        play(&mut s, "Firefox");
        assert!(!of(&s));
        s.live.titles = vec![(7, "Somebody - Twitch".into()), (6, "Stream ONE by Somebody".into())];
        assert_eq!((tile(&s).as_deref(), of(&s)), (Some("music.soundcloud"), true));
        // It was not opened from here.
        s.set_open(vec![], None, false, 3.0);
        s.live.titles = vec![(9, "News".into()), (8, "One - YouTube Music - Google Chrome".into())];
        assert_eq!((tile(&s).as_deref(), of(&s)), (Some("music.ytmusic"), true));
        // It is in a window that is none of them, so the only website that is open is not it.
        s.set_open(vec![site(soundcloud, 6)], None, false, 4.0);
        s.live.titles = vec![(6, "SoundCloud".into()), (9, "One - YouTube".into())];
        assert!(!of(&s));
    }

    #[test]
    fn what_plays_can_be_paused_from_its_details() {
        use crate::guide::{MediaKey, Song};
        let mut s = state();
        s.set_apps(vec![app("Spotify", 0)]);
        let song = |playing| Some(Song { title: "One".into(), app: "Spotify".into(), playing, ..Default::default() });
        let tab = s.layout.tabs.iter().position(|t| t.key == "music").unwrap();
        let rows = |s: &State| {
            let Some(Screen::Details(d)) = s.screens.last() else { panic!() };
            s.details_rows(d).into_iter().map(|r| r.0).collect::<Vec<_>>()
        };
        let open = |s: &mut State, id: &str| {
            s.screens.clear();
            s.go_tab(tab, 2.0);
            s.set_focus(s.layout.tabs[tab].tiles.iter().position(|t| t.id == id).unwrap(), 2.0);
            s.input(Action::Details, 3.0);
        };
        open(&mut s, "music.spotify");
        assert!(!rows(&s).contains(&"Next Song".into()), "nothing plays");
        s.set_player(song(true), None, 4.0);
        assert!(!rows(&s).contains(&"Next Song".into()), "nothing moves under the finger");
        open(&mut s, "music.spotify");
        assert_eq!(rows(&s)[..4], ["Open", "Pause", "Next Song", "Previous Song"]);
        assert!(s.wants_song());
        s.input(Action::Down, 5.0);
        s.take_effects();
        s.input(Action::Activate, 5.0);
        assert!(s.take_effects().contains(&Effect::Media(MediaKey::PlayPause)) && s.screens.len() == 1);
        s.set_player(song(false), None, 6.0);
        assert_eq!(rows(&s)[1], "Resume");
        // Something else has none of it, but its app can be got.
        open(&mut s, "music.apple");
        assert!(!rows(&s).contains(&"Next Song".into()));
        let n = rows(&s).iter().position(|r| r == "Get the App").unwrap();
        (0..n).for_each(|_| s.input(Action::Down, 7.0));
        s.take_effects();
        s.input(Action::Activate, 8.0);
        assert!(s.take_effects().iter().any(|e| matches!(e, Effect::Open { target, .. } if target.starts_with("ms-windows-store://pdp/?ProductId=9PFH"))));
        // It is looked for until it is there.
        assert_eq!(s.looking.as_deref(), Some("Apple Music"));
        s.set_apps(vec![app("Spotify", 0)]);
        assert!(s.looking.is_some());
        s.set_apps(vec![app("Apple Music", 0)]);
        assert!(s.looking.is_none());
    }

    #[test]
    fn a_song_from_elsewhere_leads_to_what_plays_it() {
        use crate::{guide::Song, play::Open};
        let music = |by: &str| {
            let mut s = state();
            s.set_apps(vec![app("Liner", 0)]);
            let tab = s.layout.tabs.iter().position(|t| t.key == "music").unwrap();
            s.set_player(Some(Song { title: "One".into(), app: by.into(), playing: true, ..Default::default() }), None, 1.0);
            s.go_tab(tab, 2.0);
            s.set_focus(s.layout.tabs[tab].tiles.iter().position(|t| s.song_on(t).is_some()).unwrap(), 2.0);
            s.take_effects();
            s
        };
        let went = |s: &mut State| s.take_effects().into_iter().filter(|e| matches!(e, Effect::Open { .. } | Effect::Enter { .. })).collect::<Vec<_>>();
        let browser = Open { title: "Chrome".into(), target: Some("Chrome.exe".into()), app: true, shared: true, windows: vec![5] };
        // The browser that plays it.
        let mut s = music("Chrome");
        s.set_open(vec![browser.clone()], None, false, 3.0);
        s.input(Action::Activate, 4.0);
        assert_eq!(went(&mut s), [Effect::Enter { window: 5, hide: false }]);
        assert!(!s.book.large.contains_key("music"), "the service of the tile was not used");
        // If its window is not known, the buttons for the song.
        let mut s = music("Chrome");
        s.input(Action::Activate, 4.0);
        assert!(went(&mut s).is_empty());
        assert_eq!(s.guide.as_ref().map(|g| (g.page, g.over_game)), Some((crate::guide::MUSIC, false)));
        // A website is open, so that is it.
        let mut s = music("Chrome");
        let site = "https://music.youtube.com";
        s.set_open(vec![browser, Open { title: "YouTube Music".into(), target: Some(site.into()), app: true, shared: true, windows: vec![6] }], None, false, 3.0);
        let tab = s.tab;
        s.set_focus(s.layout.tabs[tab].tiles.iter().position(|t| s.song_on(t).is_some()).unwrap(), 3.0);
        assert_eq!(id(&s), "music.ytmusic");
        s.input(Action::Activate, 4.0);
        assert_eq!(went(&mut s), [Effect::Enter { window: 6, hide: false }]);
        // A service with a tile of its own opens as ever.
        let mut s = music("Spotify");
        assert!(s.song_of_others(s.focused_tile()).is_none());
        s.input(Action::Activate, 4.0);
        assert_eq!(went(&mut s).len(), 1);
        assert!(s.guide.is_none());
    }

    #[test]
    fn apps_in_place_of_tiles_that_are_gone_are_kept() {
        let mut s = state();
        for (i, id) in ["apps.store", "apps.screens", "apps.settings", "apps.discord"].iter().enumerate() {
            s.book.tiles.insert(id.to_string(), Swap { label: i.to_string(), ..Default::default() });
        }
        s.arrange();
        let now: Vec<(&str, &str)> = s.book.tiles.iter().map(|(id, w)| (id.as_str(), w.label.as_str())).collect();
        assert_eq!(now, [("apps.b", "0"), ("apps.c", "1"), ("apps.d", "2"), ("apps.discord", "3")]);
        // The same for Music, where the service used last may be gone as well.
        let mut s = state();
        for id in ["music.tidal", "music.bandcamp", "music.apple"] {
            s.book.tiles.insert(id.into(), Swap { label: id.into(), ..Default::default() });
        }
        s.book.large.insert("music".into(), "music.tidal".into());
        s.arrange();
        let now: Vec<(&str, &str)> = s.book.tiles.iter().map(|(id, w)| (id.as_str(), w.label.as_str())).collect();
        assert_eq!(now, [("apps.b", "music.tidal"), ("apps.c", "music.bandcamp"), ("music.apple", "music.apple")]);
        assert_eq!(at(&s, "music.liner").rect, [385.0, 31.0, 308.0, 397.0], "Liner has the large tile");
        // Recent ones are not there twice, and can be replaced and put back.
        let mut s = state();
        s.set_apps(vec![app("Discord", 9), app("Paint", 5), app("Notes", 2)]);
        let title = |s: &State, id: &str| s.tile_item(at(s, id)).map(|r| s.item(r).title.clone()).unwrap_or_default();
        assert_eq!(["apps.discord", "apps.recent", "apps.b", "apps.c"].map(|id| title(&s, id)), ["Discord", "Paint", "Notes", ""]);
        let tab = s.layout.tabs.iter().position(|t| t.key == "apps").unwrap();
        assert!(s.can_swap(tab, at(&s, "apps.b")) && !s.can_swap(tab, at(&s, "apps.recent")));
        assert_eq!(s.tile_label("apps.b"), "Recent Apps");
        // With another app in place of one, the next one shows what would have been there.
        s.book.tiles.insert("apps.b".into(), Swap { label: "Other".into(), target: "other.exe".into(), ..Default::default() });
        assert_eq!(["apps.recent", "apps.c", "apps.d"].map(|id| title(&s, id)), ["Paint", "Notes", ""]);
        s.scanning = false;
        assert_eq!(["apps.b", "apps.d", "apps.e"].map(|id| s.offer(at(&s, id)).map(|o| o.0)), [None, Some("Add an App"), Some("Games & Apps")]);
    }

    #[test]
    fn stops_at_the_last_tab_and_rests() {
        let mut s = state();
        for i in 0..20 {
            s.input(Action::NextTab, 1.0 + i as f64);
        }
        assert_eq!(s.tab, s.layout.tabs.len() - 1);
        s.tick(99.0);
        assert_eq!(s.wake(99.0), Wake::Never);
    }

    #[test]
    fn goes_idle_when_nothing_moves() {
        let mut s = state();
        assert_eq!(s.wake(0.1), Wake::Now);
        s.tick(1.0);
        assert_eq!(s.wake(1.0), Wake::Never);
        s.say("hi", 1.0);
        assert!(matches!(s.wake(2.0), Wake::At(t) if t > 3.0 && t < 4.5));
        s.tick(5.0);
        assert_eq!(s.wake(5.0), Wake::Never);
    }

    #[test]
    fn home_shows_games_and_apps_by_when_they_were_opened() {
        let mut s = state();
        s.set_games(games(3));
        s.set_apps(vec![app("Paint", 100), app("Never", 0)]);
        let names = |s: &State| s.recent.iter().map(|&r| s.item(r).title.clone()).collect::<Vec<_>>();
        assert_eq!(names(&s), ["Paint", "G002", "G001", "G000"], "apps never opened are left out");
        s.set_focus(3, 1.0);
        assert_eq!(id(&s), "home.feature");
        s.input(Action::Activate, 1.0);
        assert_eq!(opened(&mut s), ["Paint.exe"]);
        s.set_focus(4, 2.0);
        s.input(Action::Activate, 2.0);
        assert_eq!(opened(&mut s), ["steam://rungameid/2"]);
        // Opening something from here counts, even if Steam or Windows do not say so yet.
        assert_eq!(names(&s)[..2], ["G002", "Paint"]);
        s.set_games(games(3));
        assert_eq!(names(&s)[..2], ["G002", "Paint"], "and still does after a rescan");
    }

    #[test]
    fn a_tile_opens_the_app_when_it_is_installed_and_the_website_otherwise() {
        let mut s = state();
        let press = |s: &mut State, tile: &str| {
            let (t, n) = (0..s.layout.tabs.len()).find_map(|t| s.layout.tabs[t].tiles.iter().position(|x| x.id == tile).map(|n| (t, n))).unwrap();
            s.go_tab(t, 1.0);
            s.set_focus(n, 1.0);
            s.input(Action::Activate, 1.0);
            opened(s)
        };
        assert_eq!(press(&mut s, "music.spotify"), ["https://open.spotify.com"]);
        s.set_apps(vec![app("Spotify", 0)]);
        assert_eq!(press(&mut s, "music.spotify"), ["Spotify.exe"]);
        assert_eq!(press(&mut s, "home.steam"), ["steam://open/main"]);
        assert_eq!(s.apps.iter().filter(|a| a.title == "Spotify").count(), 1, "listed once");
    }

    #[test]
    fn nothing_searches_the_web_any_more() {
        let old = r#"{"tabs":[{"key":"bing","title":"bing","tiles":[{"id":"b","label":"","rect":[0,0,9,9],"action":"search"}]},
            {"key":"home","title":"home","tiles":[{"id":"h","label":"","rect":[0,0,9,9],"action":"my_games"}]}]}"#;
        let l = Layout::parse(old).unwrap();
        assert_eq!(l.tabs.iter().map(|t| t.key.as_str()).collect::<Vec<_>>(), ["home"], "an old layout still works");
        assert!(!include_str!("../assets/layout.json").contains("bing"));
    }

    #[test]
    fn old_settings_are_kept() {
        let s: Settings = serde_json::from_str(r#"{"fullscreen":false,"accent":[1,2,3],"sort_recent":true,"steamgriddb_key":"k"}"#).unwrap();
        assert_eq!((s.fullscreen, s.accent, s.steamgriddb_key.as_str(), s.startup), (false, [1, 2, 3], "k", false));
        // What used to be the usual way to show what is selected becomes the one with a frame, once.
        let read = |t: &str| serde_json::from_str::<Settings>(t).unwrap().with_frame();
        assert_eq!(read(r#"{"selected":"grow"}"#).selected, Selected::Both);
        assert_eq!(read(r#"{"selected":"frame"}"#).selected, Selected::Frame);
        let chosen = serde_json::to_string(&Settings { selected: Selected::Grow, ..Default::default() }).unwrap();
        assert_eq!(read(&chosen).selected, Selected::Grow, "chosen since then");
    }

    #[test]
    fn announces_controllers_that_come_and_go() {
        let mut s = state();
        let pads = |all: &[(usize, Battery)]| {
            let mut p: Pads = Default::default();
            all.iter().for_each(|(n, b)| p[n - 1] = Some(*b));
            p
        };
        let said = |s: &State| s.toast.as_ref().map(|t| (t.title.clone(), t.about));
        s.set_pads(pads(&[(1, Battery::Wired)]), 1.0);
        assert!(s.toast.is_none(), "it was there from the start");
        s.set_pads(pads(&[(1, Battery::Wired), (2, Battery::Level(3))]), 10.0);
        assert_eq!(said(&s), Some(("Controller 2 connected".into(), About::Pad(2))));
        s.set_pads(pads(&[(2, Battery::Level(3))]), 20.0);
        assert_eq!(said(&s), Some(("Controller 1 disconnected".into(), About::Pad(1))));
        s.set_pads(pads(&[(2, Battery::Level(1))]), 30.0);
        assert_eq!(said(&s), Some(("Controller 2 battery is low".into(), About::Pad(2))));
        s.set_pads(pads(&[(2, Battery::Level(1)), (8, Battery::Unknown)]), 40.0);
        assert_eq!(said(&s), Some(("Controller 8 connected".into(), About::Pad(8))), "there can be eight");
    }

    #[test]
    fn friends_can_come_and_go_while_selected() {
        let mut s = state();
        s.friends_reply(friends(3), 0.5);
        s.go_tab(1, 1.0);
        s.input(Action::Right, 2.0);
        s.input(Action::Right, 3.0);
        s.input(Action::Activate, 3.0);
        assert_eq!(opened(&mut s), ["steam://friends/message/1"]);
        s.friends_reply(friends(1), 4.0);
        assert_eq!(id(&s), "social.friends", "the friend left");
        s.input(Action::Right, 5.0);
        s.input(Action::Right, 6.0);
        assert_eq!(tab_key(&s), "media", "empty places are stepped over");
    }

    /// Any button, any time, with nothing or a lot on the PC.
    #[test]
    fn no_sequence_of_buttons_breaks_it() {
        const ALL: [Action; 16] = [
            Action::Left, Action::Right, Action::Up, Action::Down, Action::Activate, Action::Back, Action::Search, Action::PrevTab,
            Action::NextTab, Action::Details, Action::Options, Action::JumpBack, Action::JumpNext, Action::Caps, Action::Symbols, Action::Guide,
        ];
        for seed in 0..60u64 {
            let mut s = state();
            if seed % 3 > 0 {
                s.set_games(games(30));
                s.set_apps(vec![app("Paint", 5), app("Spotify", 0)]);
                s.friends_reply(friends(seed as usize % 9), 0.0);
                s.settings.steamgriddb_key = "k".repeat(32);
            }
            let (mut x, mut t) = (seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1, 1.0);
            for _ in 0..1500 {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                t += (x >> 40 & 255) as f64 / 400.0;
                match ALL[(x >> 20) as usize % ALL.len()] {
                    Action::Guide => s.guide_press(x & 1 == 0, t),
                    a => s.input(a, t),
                }
                match x >> 32 & 63 {
                    0 => s.set_games(games((x >> 50) as usize % 40)),
                    1 => s.friends_reply(friends((x >> 50) as usize % 9), t),
                    2 => s.set_apps(if x & 2 == 0 { vec![app("Paint", 9)] } else { vec![] }),
                    3 => {
                        let some = |i: usize| (format!("steam://rungameid/{i}"), std::sync::Arc::new(crate::library::Info { genres: vec!["Action".into()], ..Default::default() }));
                        s.set_info((0..x as usize % 9).map(some).collect());
                    }
                    _ => {}
                }
                s.take_effects();
                crate::scene::build(&s, &|_| None, t);
                crate::scene::hit(&s, (x >> 10) as f64 % 1280.0, (x >> 24) as f64 % 720.0, t);
            }
        }
    }

    #[test]
    fn warnings_wait_their_turn_and_are_worded_when_shown() {
        let mut s = State::new(Layout::built_in(), Settings::default(), 0.0);
        let one = Problem::Mistake("games.json".into(), 2);
        let two = Problem::Damaged("settings.json".into(), "settings-damaged.json".into());
        s.warn(one.clone());
        s.warn(two.clone());
        s.warn(two.clone());
        assert!(s.question.is_none(), "not before the first frame");
        // As at start-up: the language is chosen after the problems are found.
        crate::lang::choose("de", std::path::Path::new("none"));
        s.tick(100.0);
        let shown = s.question.as_ref().map(|q| q.text.clone()).unwrap();
        assert!(shown.starts_with("games.json hat einen Fehler in Zeile 2"), "{shown}");
        crate::lang::choose("en", std::path::Path::new("none"));
        s.input(Action::Activate, 101.0);
        s.tick(101.0);
        assert_eq!(s.question.as_ref().map(|q| q.text.clone()), Some(two.words()));
        s.input(Action::Back, 102.0);
        s.tick(102.0);
        assert!(s.question.is_none(), "the same one is only said once");
    }
}
