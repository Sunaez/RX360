//! Interface sounds. Some sets are made here from tones and noise, a few in the style of a console, so
//! nothing has to be copied from one. Others are official ones: those with a free licence come with the
//! launcher, and those of Steam and Windows are played from where they are on this PC. The user can
//! add files of their own.
use kira::{
    AudioManager, AudioManagerSettings, Frame,
    sound::static_sound::{StaticSoundData, StaticSoundSettings},
};
use serde::{Deserialize, Serialize};
use std::{
    f32::consts::TAU,
    io::Cursor,
    path::{Path, PathBuf},
    sync::mpsc,
    time::Duration,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sound {
    Focus,
    Tab,
    Select,
    Back,
    Start,
    GuideOpen,
    GuideClose,
    /// Something happened, such as an achievement.
    Notice,
}

impl Sound {
    const ALL: [Sound; 8] = [Sound::Start, Sound::Focus, Sound::Tab, Sound::Select, Sound::Back, Sound::GuideOpen, Sound::GuideClose, Sound::Notice];

    /// What the user's own file for it is called.
    fn file(self) -> &'static str {
        match self {
            Sound::Focus => "move",
            Sound::Tab => "section",
            Sound::Select => "select",
            Sound::Back => "back",
            Sound::Start => "start",
            Sound::GuideOpen => "guide-open",
            Sound::GuideClose => "guide-close",
            Sound::Notice => "notification",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundSet {
    #[default]
    Rx360,
    Xbox360,
    Wii,
    Playstation,
    Switch,
    Gamecube,
    EightBit,
    SteamDeck,
    Windows,
    Android,
    Ubuntu,
    Kde,
    Own,
}

impl SoundSet {
    pub const ALL: [SoundSet; 13] = [
        SoundSet::Rx360,
        SoundSet::Xbox360,
        SoundSet::SteamDeck,
        SoundSet::Windows,
        SoundSet::Android,
        SoundSet::Ubuntu,
        SoundSet::Kde,
        SoundSet::Wii,
        SoundSet::Playstation,
        SoundSet::Switch,
        SoundSet::Gamecube,
        SoundSet::EightBit,
        SoundSet::Own,
    ];

    /// These belong to other programs, so they are only there if those are.
    pub const ELSEWHERE: [SoundSet; 2] = [SoundSet::SteamDeck, SoundSet::Windows];

    pub fn name(self) -> &'static str {
        match self {
            SoundSet::Rx360 => "RX360",
            SoundSet::Xbox360 => "Xbox 360 style",
            SoundSet::Wii => "Wii style",
            SoundSet::Playstation => "PlayStation style",
            SoundSet::Switch => "Switch style",
            SoundSet::Gamecube => "GameCube style",
            SoundSet::EightBit => "8-bit",
            SoundSet::SteamDeck => "Steam Deck",
            SoundSet::Windows => "Windows",
            SoundSet::Android => "Android",
            SoundSet::Ubuntu => "Ubuntu",
            SoundSet::Kde => "KDE Ocean",
            SoundSet::Own => "My own",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            SoundSet::Rx360 => "The launcher's own sounds: short and bright.",
            SoundSet::Xbox360 => "Soft, low taps, airy sweeps and a deep swell for the Guide.",
            SoundSet::Wii => "Round, friendly notes in a small room.",
            SoundSet::Playstation => "Dry little ticks and quiet glass, with a slow swell at the start.",
            SoundSet::Switch => "Crisp snaps and short plucked notes.",
            SoundSet::Gamecube => "Playful notes that hop up and down.",
            SoundSet::EightBit => "Beeps from before there were consoles with menus.",
            SoundSet::SteamDeck => "Valve's own sounds for the Steam Deck and Big Picture, played from the Steam folder on this PC.",
            SoundSet::Windows => "Microsoft's own sounds for apps on Windows and Xbox, played from the Windows folder on this PC.",
            SoundSet::Android => "Google's own taps and clicks from Android.",
            SoundSet::Ubuntu => "The official sounds of the Ubuntu desktop, by Mads Rosendahl.",
            SoundSet::Kde => "The official sounds of the KDE Plasma desktop, by Guilherme Marçal Silva.",
            SoundSet::Own => "The files in your sounds folder. Whatever is missing there sounds like RX360.",
        }
    }
}

/// The files of sets that are on this PC already.
fn elsewhere(set: SoundSet, s: Sound) -> Option<&'static str> {
    Some(match (set, s) {
        (SoundSet::SteamDeck, Sound::Focus) => "deck_ui_navigation.wav",
        (SoundSet::SteamDeck, Sound::Tab) => "deck_ui_tab_transition_01.wav",
        (SoundSet::SteamDeck, Sound::Select) => "deck_ui_default_activation.wav",
        (SoundSet::SteamDeck, Sound::Back) => "deck_ui_hide_modal.wav",
        (SoundSet::SteamDeck, Sound::Start) => "steam_os_startup.wav",
        (SoundSet::SteamDeck, Sound::GuideOpen) => "deck_ui_side_menu_fly_in.wav",
        (SoundSet::SteamDeck, Sound::GuideClose) => "deck_ui_side_menu_fly_out.wav",
        (SoundSet::SteamDeck, Sound::Notice) => "deck_ui_toast.wav",
        (SoundSet::Windows, Sound::Focus) => "Focus0_48000Hz.raw",
        (SoundSet::Windows, Sound::Tab) => "MoveNext_48000Hz.raw",
        (SoundSet::Windows, Sound::Select) => "Invoke_48000Hz.raw",
        (SoundSet::Windows, Sound::Back) => "GoBack_48000Hz.raw",
        (SoundSet::Windows, Sound::GuideOpen) => "Show_48000Hz.raw",
        (SoundSet::Windows, Sound::GuideClose) => "Hide_48000Hz.raw",
        _ => return None,
    })
}

/// Whether the main sounds of a set are in this folder.
pub fn is_there(set: SoundSet, dir: &Path) -> bool {
    [Sound::Focus, Sound::Select, Sound::Back].iter().all(|&s| elsewhere(set, s).is_some_and(|f| dir.join(f).is_file()))
}

/// The sets that may be passed on, as their makers published them. See `THIRD-PARTY.md`.
fn bundled(set: SoundSet, s: Sound) -> Option<&'static [u8]> {
    macro_rules! set {
        ($dir:literal, $($v:ident = $f:literal),*) => { match s { $(Sound::$v => include_bytes!(concat!("../assets/sounds/", $dir, "/", $f, ".ogg")) as &[u8],)* #[allow(unreachable_patterns)] _ => return None } };
    }
    Some(match set {
        SoundSet::Android => set!("android", Focus = "move", Tab = "section", Select = "select", Back = "back", GuideOpen = "guide-open", GuideClose = "guide-close"),
        SoundSet::Ubuntu => set!("ubuntu", Focus = "move", Tab = "section", Select = "select", Back = "back", Start = "start", GuideOpen = "guide-open", GuideClose = "guide-close"),
        SoundSet::Kde => set!("kde", Focus = "move", Tab = "section", Select = "select", Back = "back", Start = "start", GuideOpen = "guide-open", GuideClose = "guide-close"),
        _ => return None,
    })
}

pub enum Order {
    Play(Sound),
    /// Which sounds to play from now on, how loud from 0 to 1, and the folder they are in.
    Use(SoundSet, f32, PathBuf),
    /// All of them, one after another.
    Listen,
}

const RATE: u32 = 48_000;

#[derive(Clone, Copy)]
enum Wave {
    Sine,
    /// A mallet on wood: a sine with a brighter start.
    Mallet,
    Triangle,
    Square,
    /// Slightly out of tune with itself, like many strings.
    Strings,
}

/// A sound being put together. Times are in seconds, pitches in Hz.
struct Mix(Vec<f32>);

impl Mix {
    fn new(secs: f32) -> Self {
        Self(vec![0.0; (secs * RATE as f32) as usize])
    }

    fn each(&mut self, at: f32, mut f: impl FnMut(f32) -> f32) {
        for (i, v) in self.0.iter_mut().enumerate().skip((at * RATE as f32) as usize) {
            *v += f(i as f32 / RATE as f32 - at);
        }
    }

    /// A note that starts at `at` and glides from one pitch to another in `glide` seconds.
    #[allow(clippy::too_many_arguments)]
    fn slide(mut self, wave: Wave, at: f32, from: f32, to: f32, glide: f32, attack: f32, decay: f32, loud: f32) -> Self {
        let mut phase = 0.0f32;
        self.each(at, |t| {
            phase += (from * (to / from).powf((t / glide.max(1e-4)).min(1.0))) / RATE as f32;
            let p = phase.fract();
            let v = match wave {
                Wave::Sine => (p * TAU).sin(),
                Wave::Mallet => (p * TAU).sin() + 0.35 * (phase * 4.0 * TAU).sin() * (-t * decay * 4.0).exp(),
                Wave::Triangle => 1.0 - 4.0 * (p - 0.5).abs(),
                Wave::Square => if p < 0.25 { 0.9 } else { -0.3 },
                Wave::Strings => [0.996, 1.0, 1.005].iter().flat_map(|d| (1..6).map(move |h| (phase * d * h as f32 * TAU).sin() / (h * h) as f32)).sum::<f32>() / 3.0,
            };
            v * loud * (t / attack.max(0.001)).min(1.0) * (-(t - attack).max(0.0) * decay).exp()
        });
        self
    }

    fn note(self, wave: Wave, at: f32, hz: f32, decay: f32, loud: f32) -> Self {
        self.slide(wave, at, hz, hz, 1.0, 0.002, decay, loud)
    }

    /// Moving air: noise around one pitch that drifts to another.
    #[allow(clippy::too_many_arguments)]
    fn air(mut self, at: f32, from: f32, to: f32, glide: f32, narrow: f32, attack: f32, decay: f32, loud: f32) -> Self {
        let (mut low, mut band, mut seed) = (0.0f32, 0.0f32, 0x2545_F491u32);
        self.each(at, |t| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let hz = from * (to / from).powf((t / glide.max(1e-4)).min(1.0));
            let f = 2.0 * (std::f32::consts::PI * hz / RATE as f32).sin();
            low += f * band;
            let high = seed as f32 / u32::MAX as f32 * 2.0 - 1.0 - low - band / narrow;
            band += f * high;
            band / narrow.sqrt() * loud * (t / attack.max(0.001)).min(1.0) * (-(t - attack).max(0.0) * decay).exp()
        });
        self
    }

    /// The echo of a small room.
    fn room(mut self, amount: f32) -> Self {
        let dry = self.0.clone();
        for (delay, keep) in [(0.0297, 0.62), (0.0371, 0.59), (0.0411, 0.57), (0.0437, 0.55)] {
            let n = (delay * RATE as f32) as usize;
            let (mut line, mut soft) = (vec![0.0f32; n], 0.0f32);
            for (i, d) in dry.iter().enumerate() {
                let out = line[i % n];
                // Echoes lose their brightness first.
                soft += (out - soft) * 0.45;
                line[i % n] = d + soft * keep;
                self.0[i] += out * amount * 0.25;
            }
        }
        self
    }

    fn done(self, gain: f32) -> StaticSoundData {
        let n = self.0.len();
        let frame = |(i, v): (usize, &f32)| {
            // Short fades at both ends prevent clicks.
            let edge = (i as f32 / 48.0).min((n - i) as f32 / 960.0).min(1.0);
            Frame::from_mono((v * edge * gain).clamp(-1.0, 1.0))
        };
        StaticSoundData { sample_rate: RATE, frames: self.0.iter().enumerate().map(frame).collect(), settings: StaticSoundSettings::new(), slice: None }
    }
}

/// Several notes, one every `gap` seconds.
fn run(m: Mix, wave: Wave, notes: &[f32], gap: f32, decay: f32, loud: f32) -> Mix {
    notes.iter().enumerate().fold(m, |m, (i, hz)| m.note(wave, i as f32 * gap, *hz, decay, loud))
}

fn make(set: SoundSet, s: Sound) -> Mix {
    use Sound::*;
    use Wave::*;
    let new = Mix::new;
    match (set, s) {
        (SoundSet::Xbox360, Focus) => new(0.10).slide(Sine, 0.0, 640.0, 430.0, 0.03, 0.002, 52.0, 0.22).air(0.0, 1900.0, 1200.0, 0.03, 1.5, 0.001, 130.0, 0.10),
        (SoundSet::Xbox360, Tab) => new(0.36).air(0.0, 600.0, 2600.0, 0.16, 2.2, 0.07, 16.0, 0.26).slide(Sine, 0.02, 311.0, 466.0, 0.14, 0.05, 15.0, 0.10),
        (SoundSet::Xbox360, Select) => {
            new(0.34).slide(Sine, 0.0, 494.0, 740.0, 0.045, 0.003, 17.0, 0.22).note(Sine, 0.05, 1480.0, 20.0, 0.05).air(0.0, 900.0, 2800.0, 0.05, 1.8, 0.004, 48.0, 0.10)
        }
        (SoundSet::Xbox360, Back) => new(0.32).slide(Sine, 0.0, 740.0, 392.0, 0.07, 0.003, 17.0, 0.21).air(0.0, 2400.0, 700.0, 0.07, 1.8, 0.004, 40.0, 0.09),
        (SoundSet::Xbox360, Start) => [196.0, 293.7, 392.0, 587.3, 740.0]
            .iter()
            .enumerate()
            .fold(new(2.4).air(0.0, 260.0, 3200.0, 0.55, 1.6, 0.42, 5.0, 0.16), |m, (i, hz)| m.slide(Sine, 0.12 + 0.05 * i as f32, hz * 0.985, *hz, 0.3, 0.22, 2.3, 0.085))
            .room(0.7),
        (SoundSet::Xbox360, GuideOpen) => new(0.75)
            .slide(Sine, 0.0, 98.0, 185.0, 0.12, 0.02, 9.0, 0.30)
            .air(0.0, 420.0, 2600.0, 0.16, 2.0, 0.08, 13.0, 0.18)
            .note(Sine, 0.09, 988.0, 9.0, 0.06)
            .note(Sine, 0.15, 1480.0, 8.0, 0.05)
            .room(0.5),
        (SoundSet::Xbox360, GuideClose) => {
            new(0.60).slide(Sine, 0.0, 185.0, 92.0, 0.14, 0.008, 11.0, 0.28).air(0.0, 2400.0, 380.0, 0.16, 2.0, 0.02, 15.0, 0.16).note(Sine, 0.0, 988.0, 14.0, 0.05).room(0.4)
        }

        // A bubble comes up with the circle, and two soft bells follow while it opens.
        (SoundSet::Xbox360, Notice) => new(1.7)
            .slide(Sine, 0.0, 220.0, 520.0, 0.09, 0.012, 20.0, 0.24)
            .air(0.0, 700.0, 2600.0, 0.12, 2.0, 0.05, 15.0, 0.12)
            .note(Sine, 0.30, 830.6, 5.5, 0.13)
            .note(Sine, 0.30, 1661.2, 9.0, 0.04)
            .note(Sine, 0.44, 1244.5, 4.5, 0.13)
            .note(Sine, 0.44, 2489.0, 9.0, 0.03)
            .room(0.6),

        (SoundSet::Wii, Focus) => new(0.12).note(Mallet, 0.0, 1318.5, 58.0, 0.17).room(0.3),
        (SoundSet::Wii, Tab) => run(new(0.35), Mallet, &[1046.5, 1318.5], 0.055, 30.0, 0.16).room(0.4),
        (SoundSet::Wii, Select) => run(new(0.55), Mallet, &[1318.5, 1760.0], 0.06, 17.0, 0.17).note(Sine, 0.06, 880.0, 12.0, 0.06).room(0.6),
        (SoundSet::Wii, Back) => run(new(0.45), Mallet, &[1046.5, 784.0], 0.06, 19.0, 0.17).room(0.5),
        (SoundSet::Wii, Start) => run(new(2.2), Mallet, &[349.2, 523.3, 659.3, 880.0, 1174.7], 0.11, 3.6, 0.13).note(Sine, 0.0, 174.6, 2.4, 0.10).room(0.9),
        (SoundSet::Wii, GuideOpen) => run(new(0.8), Mallet, &[784.0, 987.8, 1174.7, 1568.0], 0.045, 10.0, 0.13).room(0.7),
        (SoundSet::Wii, GuideClose) => run(new(0.7), Mallet, &[1174.7, 987.8, 784.0], 0.05, 12.0, 0.13).room(0.6),

        (SoundSet::Wii, Notice) => run(new(1.1), Mallet, &[880.0, 1318.5, 1174.7, 1760.0], 0.085, 8.0, 0.14).room(0.7),

        (SoundSet::Playstation, Focus) => new(0.06).slide(Sine, 0.0, 2700.0, 2000.0, 0.01, 0.0005, 190.0, 0.15).air(0.0, 4200.0, 3600.0, 0.01, 2.0, 0.0005, 380.0, 0.12),
        (SoundSet::Playstation, Tab) => new(0.12)
            .slide(Sine, 0.0, 1700.0, 1300.0, 0.02, 0.0005, 95.0, 0.13)
            .slide(Sine, 0.035, 2300.0, 1800.0, 0.015, 0.0005, 140.0, 0.11)
            .air(0.0, 3000.0, 2400.0, 0.02, 2.0, 0.0005, 220.0, 0.09),
        (SoundSet::Playstation, Select) => {
            new(0.8).slide(Sine, 0.0, 1174.7, 1174.7, 1.0, 0.006, 8.0, 0.09).slide(Sine, 0.0, 1760.0, 1760.0, 1.0, 0.010, 9.0, 0.07).note(Sine, 0.0, 2349.0, 24.0, 0.06).room(0.7)
        }
        (SoundSet::Playstation, Back) => new(0.6).slide(Sine, 0.0, 880.0, 880.0, 1.0, 0.006, 12.0, 0.09).slide(Sine, 0.0, 587.3, 587.3, 1.0, 0.008, 11.0, 0.09).room(0.6),
        (SoundSet::Playstation, Start) => [146.8, 220.0, 293.7, 440.0, 587.3, 880.0]
            .iter()
            .enumerate()
            // Every voice begins somewhere else and finds its place in the chord.
            .fold(new(3.2), |m, (i, hz)| m.slide(Strings, 0.0, hz * [0.94, 1.05, 0.96, 1.04, 0.97, 1.03][i], *hz, 1.0, 0.95, 2.2, 0.075))
            .room(0.9),
        (SoundSet::Playstation, GuideOpen) => run(new(0.8), Sine, &[880.0, 1318.5], 0.09, 8.0, 0.11).note(Sine, 0.0, 1760.0, 26.0, 0.05).room(0.7),
        (SoundSet::Playstation, GuideClose) => run(new(0.7), Sine, &[1318.5, 880.0], 0.08, 10.0, 0.10).room(0.6),

        (SoundSet::Playstation, Notice) => run(new(1.4), Sine, &[1174.7, 1174.7, 1760.0], 0.12, 6.0, 0.11).note(Sine, 0.24, 880.0, 5.0, 0.06).room(0.8),

        (SoundSet::Switch, Focus) => new(0.06).air(0.0, 3300.0, 2600.0, 0.01, 3.0, 0.0005, 260.0, 0.50).slide(Triangle, 0.0, 1700.0, 1300.0, 0.01, 0.0005, 180.0, 0.13),
        (SoundSet::Switch, Tab) => new(0.12).air(0.0, 2300.0, 2300.0, 1.0, 3.0, 0.0005, 230.0, 0.45).air(0.045, 3500.0, 3500.0, 1.0, 3.0, 0.0005, 230.0, 0.45),
        (SoundSet::Switch, Select) => {
            new(0.35).air(0.0, 3600.0, 3000.0, 0.01, 3.0, 0.0005, 300.0, 0.32).note(Triangle, 0.0, 784.0, 26.0, 0.14).note(Triangle, 0.035, 1174.7, 20.0, 0.16).room(0.25)
        }
        (SoundSet::Switch, Back) => {
            new(0.30).air(0.0, 2600.0, 2000.0, 0.01, 3.0, 0.0005, 300.0, 0.28).note(Triangle, 0.0, 880.0, 28.0, 0.14).note(Triangle, 0.035, 587.3, 22.0, 0.15).room(0.25)
        }
        (SoundSet::Switch, Start) => new(1.0)
            .air(0.0, 2500.0, 2300.0, 0.01, 4.0, 0.0005, 120.0, 0.55)
            .air(0.13, 3700.0, 3500.0, 0.01, 4.0, 0.0005, 90.0, 0.60)
            .note(Triangle, 0.13, 1174.7, 12.0, 0.10)
            .note(Triangle, 0.13, 1568.0, 10.0, 0.08)
            .room(0.6),
        (SoundSet::Switch, GuideOpen) => {
            run(new(0.5), Triangle, &[587.3, 880.0, 1174.7], 0.035, 17.0, 0.13).air(0.0, 2800.0, 3600.0, 0.05, 3.0, 0.0005, 160.0, 0.35).room(0.3)
        }
        (SoundSet::Switch, GuideClose) => {
            run(new(0.45), Triangle, &[1174.7, 880.0, 587.3], 0.035, 20.0, 0.13).air(0.07, 2600.0, 2200.0, 0.02, 3.0, 0.0005, 200.0, 0.30).room(0.3)
        }

        (SoundSet::Switch, Notice) => run(new(0.8), Triangle, &[1174.7, 1568.0, 1174.7], 0.07, 13.0, 0.14).air(0.0, 3400.0, 3000.0, 0.01, 3.0, 0.0005, 300.0, 0.30).room(0.4),

        (SoundSet::Gamecube, Focus) => new(0.10).slide(Triangle, 0.0, 932.0, 988.0, 0.03, 0.002, 48.0, 0.18),
        (SoundSet::Gamecube, Tab) => run(new(0.25), Triangle, &[784.0, 1046.5], 0.05, 32.0, 0.17),
        (SoundSet::Gamecube, Select) => run(new(0.42), Triangle, &[1046.5, 1396.9, 1760.0], 0.035, 20.0, 0.16).room(0.35),
        (SoundSet::Gamecube, Back) => run(new(0.38), Triangle, &[1174.7, 932.3, 698.5], 0.035, 22.0, 0.16).room(0.35),
        (SoundSet::Gamecube, Start) => {
            run(new(1.9), Mallet, &[466.2, 587.3, 698.5, 587.3, 880.0, 1174.7], 0.095, 9.0, 0.16).note(Triangle, 0.57, 293.7, 3.0, 0.13).note(Triangle, 0.57, 440.0, 3.0, 0.09).room(0.6)
        }
        (SoundSet::Gamecube, GuideOpen) => run(new(0.6), Mallet, &[587.3, 880.0, 698.5, 1174.7], 0.05, 14.0, 0.16).room(0.4),
        (SoundSet::Gamecube, GuideClose) => run(new(0.55), Mallet, &[1174.7, 698.5, 880.0, 587.3], 0.045, 16.0, 0.16).room(0.4),

        (SoundSet::Gamecube, Notice) => run(new(0.9), Mallet, &[698.5, 1174.7, 932.3, 1396.9], 0.07, 11.0, 0.16).room(0.5),

        (SoundSet::EightBit, Focus) => new(0.07).note(Square, 0.0, 880.0, 38.0, 0.15),
        (SoundSet::EightBit, Tab) => new(0.14).slide(Square, 0.0, 440.0, 880.0, 0.09, 0.001, 14.0, 0.13),
        (SoundSet::EightBit, Select) => new(0.24).slide(Square, 0.0, 1046.5, 1046.5, 1.0, 0.001, 30.0, 0.13).note(Square, 0.05, 1568.0, 16.0, 0.13),
        (SoundSet::EightBit, Back) => new(0.20).slide(Square, 0.0, 660.0, 220.0, 0.14, 0.001, 13.0, 0.13),
        (SoundSet::EightBit, Start) => run(new(1.0), Square, &[392.0, 523.3, 659.3, 784.0, 1046.5], 0.085, 14.0, 0.12).note(Square, 0.34, 1046.5, 4.0, 0.08),
        (SoundSet::EightBit, GuideOpen) => run(new(0.4), Square, &[523.3, 659.3, 784.0, 1046.5], 0.045, 24.0, 0.13),
        (SoundSet::EightBit, GuideClose) => run(new(0.4), Square, &[1046.5, 784.0, 659.3, 523.3], 0.045, 24.0, 0.13),

        (SoundSet::EightBit, Notice) => run(new(0.7), Square, &[987.8, 1318.5], 0.08, 10.0, 0.13),

        (_, Focus) => new(0.05).note(Sine, 0.0, 1500.0, 90.0, 0.10),
        (_, Tab) => new(0.22).slide(Sine, 0.0, 380.0, 780.0, 0.22, 0.09, 16.0, 0.12).slide(Sine, 0.0, 1130.0, 1130.0, 1.0, 0.09, 18.0, 0.05),
        (_, Select) => new(0.18).note(Sine, 0.0, 784.0, 30.0, 0.16).note(Sine, 0.045, 1175.0, 26.0, 0.16),
        (_, Back) => new(0.18).note(Sine, 0.0, 740.0, 30.0, 0.16).note(Sine, 0.045, 494.0, 26.0, 0.16),
        (_, Start) => new(1.2).note(Sine, 0.0, 392.0, 4.0, 0.11).note(Sine, 0.09, 587.0, 4.0, 0.11).note(Sine, 0.18, 784.0, 3.5, 0.11),
        (_, GuideOpen) => new(0.3).slide(Sine, 0.0, 160.0, 430.0, 0.3, 0.12, 14.0, 0.09).note(Sine, 0.02, 523.0, 16.0, 0.12).note(Sine, 0.09, 784.0, 13.0, 0.12),
        (_, Notice) => new(1.1).note(Sine, 0.0, 587.0, 12.0, 0.12).note(Sine, 0.10, 880.0, 6.0, 0.13).note(Sine, 0.20, 1175.0, 5.0, 0.12),
        (_, GuideClose) => new(0.3).slide(Sine, 0.0, 340.0, 150.0, 0.3, 0.08, 14.0, 0.09).note(Sine, 0.02, 784.0, 16.0, 0.12).note(Sine, 0.09, 523.0, 13.0, 0.12),
    }
}

/// How loud a set is made. Those from elsewhere differ a lot from each other and from those made here.
const LOUDEST: f32 = 0.30;

fn louder(sound: StaticSoundData, gain: f32) -> StaticSoundData {
    let frames = sound.frames.iter().map(|f| Frame::new(f.left * gain, f.right * gain)).collect();
    StaticSoundData { frames, ..sound }
}

/// The user's file for a sound, if there is one that can be played.
fn own_file(dir: &Path, s: Sound) -> Option<StaticSoundData> {
    let path = ["wav", "mp3", "ogg", "oga"].iter().map(|e| dir.join(format!("{}.{e}", s.file()))).find(|p| p.is_file())?;
    read(&path)
}

fn read(path: &Path) -> Option<StaticSoundData> {
    // Whole songs are not for this: they would fill the memory.
    if path.metadata().ok()?.len() > 6 << 20 {
        return None;
    }
    if path.extension().is_some_and(|e| e == "raw") {
        return raw(&std::fs::read(path).ok()?);
    }
    StaticSoundData::from_file(path).ok()
}

/// Windows keeps these as bare samples: 16 bits, 48000 a second, one channel.
fn raw(b: &[u8]) -> Option<StaticSoundData> {
    let v: Vec<f32> = b.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect();
    if v.len() < 100 {
        return None;
    }
    // If the two channels of a stereo one are the same, every sample is there twice.
    let twice = v.chunks_exact(2).filter(|c| c[0] == c[1]).count() * 2 > v.len() * 9 / 10 && v.iter().any(|s| *s != 0.0);
    let frames = v.iter().step_by(if twice { 2 } else { 1 }).map(|s| Frame::from_mono(*s)).collect();
    Some(StaticSoundData { sample_rate: RATE, frames, settings: StaticSoundSettings::new(), slice: None })
}

fn all(set: SoundSet, volume: f32, dir: &Path) -> Vec<StaticSoundData> {
    let gain = volume.clamp(0.0, 1.0).powf(1.5);
    let found: Vec<Option<StaticSoundData>> = Sound::ALL
        .iter()
        .map(|&s| match set {
            SoundSet::Own => own_file(dir, s),
            _ => elsewhere(set, s).and_then(|f| read(&dir.join(f))).or_else(|| StaticSoundData::from_cursor(Cursor::new(bundled(set, s)?)).ok()),
        })
        .collect();
    // Sets from elsewhere are brought to the loudness of the rest, keeping what is quieter within them.
    let peak = found.iter().flatten().flat_map(|d| d.frames.iter()).fold(0.0f32, |p, f| p.max(f.left.abs()).max(f.right.abs()));
    let even = if set == SoundSet::Own || peak < 0.001 { 1.0 } else { LOUDEST / peak };
    let one = |(&s, d): (&Sound, Option<StaticSoundData>)| d.map_or_else(|| make(set, s).done(gain), |d| louder(d, gain * even));
    Sound::ALL.iter().zip(found).map(one).collect()
}

/// The folders of sounds the user has made or downloaded, by name.
pub fn packs(dir: &Path) -> Vec<String> {
    let has = |d: &Path| Sound::ALL.iter().any(|s| ["wav", "mp3", "ogg", "oga"].iter().any(|e| d.join(format!("{}.{e}", s.file())).is_file()));
    let mut v: Vec<String> =
        std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| has(p)).filter_map(|p| Some(p.file_name()?.to_string_lossy().into_owned())).collect();
    v.sort();
    v
}

/// Explains the folder to whoever opens it.
pub fn explain(dir: &Path) -> std::io::Result<()> {
    let names: String = [
        (Sound::Focus, "moving from tile to tile"),
        (Sound::Tab, "going to another section"),
        (Sound::Select, "pressing A"),
        (Sound::Back, "pressing B"),
        (Sound::Start, "the dashboard opening"),
        (Sound::GuideOpen, "the Guide opening"),
        (Sound::GuideClose, "the Guide closing"),
        (Sound::Notice, "a notification"),
    ]
    .iter()
    .map(|(s, what)| format!("  {:12} {what}\r\n", s.file()))
    .collect();
    let text = format!(
        "Sounds of your own for RX360\r\n\r\nPut WAV, MP3 or OGG files here, up to 6 MB each, with these names\r\n(for example select.wav):\r\n\r\n{names}\r\nThen choose Settings > Sounds > Style > My own. Any that are missing\r\nsound like RX360. After changing a file, choose the style again.\r\n\r\nTo have several sets, give each a folder of its own in here, with files of\r\nthe same names in it. Each folder shows up as a style under its name.\r\n"
    );
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join("How to add sounds.txt"), text)
}

/// Audio opens on its own thread: a slow or missing device must not delay the first frame.
pub fn start(set: SoundSet, volume: f32, dir: PathBuf) -> mpsc::Sender<Order> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut manager = match AudioManager::<kira::DefaultBackend>::new(AudioManagerSettings::default()) {
            Ok(m) => m,
            Err(e) => return crate::note!(Warn, "audio", "there is no sound"; error = e),
        };
        let mut sounds = all(set, volume, &dir);
        let mut next = None;
        while let Some(order) = next.take().or_else(|| rx.recv().ok()) {
            match order {
                Order::Play(s) => {
                    let i = Sound::ALL.iter().position(|x| *x == s).unwrap_or(0);
                    let _ = manager.play(sounds[i].clone());
                }
                Order::Use(set, volume, dir) => sounds = all(set, volume, &dir),
                Order::Listen => {
                    for s in &sounds {
                        let _ = manager.play(s.clone());
                        let wait = s.duration().min(Duration::from_millis(1500)) + Duration::from_millis(250);
                        match rx.recv_timeout(wait) {
                            Ok(o) => {
                                next = Some(o);
                                break;
                            }
                            Err(mpsc::RecvTimeoutError::Timeout) => {}
                            Err(_) => return,
                        }
                    }
                }
            }
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn official_sounds_play_and_are_about_as_loud_as_the_rest() {
        for (set, start) in [(SoundSet::Android, false), (SoundSet::Ubuntu, true), (SoundSet::Kde, true)] {
            for s in Sound::ALL {
                assert_eq!(bundled(set, s).is_some(), s != Sound::Notice && (start || s != Sound::Start), "{set:?} {s:?}");
            }
            let v = all(set, 1.0, Path::new("none"));
            let peak = |d: &StaticSoundData| d.frames.iter().fold(0.0f32, |p, f| p.max(f.left.abs()).max(f.right.abs()));
            for (s, d) in Sound::ALL.iter().zip(&v) {
                assert!(peak(d) > 0.004 && peak(d) <= LOUDEST + 0.45, "{set:?} {s:?} {}", peak(d));
                assert!(matches!(s, Sound::Start | Sound::Notice) || d.duration() < Duration::from_millis(1000), "{set:?} {s:?} takes {:?}", d.duration());
            }
            assert!(v.iter().any(|d| (peak(d) - LOUDEST).abs() < 0.001) || !start);
        }
    }

    #[test]
    fn plays_what_other_programs_have_on_this_pc() {
        let dir = std::env::temp_dir().join(format!("rx360-raw-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!is_there(SoundSet::Windows, &dir));
        let samples: Vec<u8> = (0..4800i32).flat_map(|i| (((i * 700) % 20000 - 10000) as i16).to_le_bytes()).collect();
        for s in Sound::ALL {
            if let Some(f) = elsewhere(SoundSet::Windows, s) {
                std::fs::write(dir.join(f), &samples).unwrap();
            }
        }
        assert!(is_there(SoundSet::Windows, &dir) && !is_there(SoundSet::SteamDeck, &dir));
        let v = all(SoundSet::Windows, 1.0, &dir);
        assert_eq!((v.len(), v[1].duration()), (8, Duration::from_millis(100)));
        // The same with both channels alike is as long, not twice as long.
        let both: Vec<u8> = samples.chunks(2).flat_map(|c| [c, c].concat()).collect();
        assert_eq!(raw(&both).unwrap().frames.len(), 4800);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn every_sound_can_be_heard_and_none_is_too_loud() {
        for set in SoundSet::ALL {
            let mut seen: Vec<Vec<f32>> = vec![];
            for s in Sound::ALL {
                let m = make(set, s);
                assert!(m.0.iter().all(|v| v.is_finite()), "{set:?} {s:?}");
                let peak = m.0.iter().fold(0.0f32, |p, v| p.max(v.abs()));
                assert!((0.05..0.75).contains(&peak), "{set:?} {s:?} peaks at {peak}");
                // It has died down by the end, rather than being cut off.
                let tail = &m.0[m.0.len() - m.0.len() / 20..];
                let end = tail.iter().fold(0.0f32, |p, v| p.max(v.abs()));
                assert!(end < peak * 0.25, "{set:?} {s:?} ends at {end} of {peak}");
                assert!(!seen.contains(&m.0), "{set:?} {s:?} is like another one");
                seen.push(m.0);
            }
        }
    }

    #[test]
    fn plays_the_users_own_files() {
        let dir = std::env::temp_dir().join(format!("rx360-sounds-{}", std::process::id()));
        explain(&dir).unwrap();
        // The smallest useful WAV file: 100 samples of 16 bits.
        let mut wav = b"RIFF\xec\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\xbb\0\0\0\x77\x01\0\x02\0\x10\0data\xc8\0\0\0".to_vec();
        wav.extend([0u8, 0x40].repeat(100));
        std::fs::write(dir.join("select.wav"), wav).unwrap();
        std::fs::write(dir.join("back.wav"), "not a sound").unwrap();
        let own = own_file(&dir, Sound::Select).unwrap();
        assert_eq!((own.frames.len(), (own.frames[50].left * 100.0).round()), (100, 50.0));
        assert!(own_file(&dir, Sound::Back).is_none() && own_file(&dir, Sound::Focus).is_none());
        assert!(packs(&dir).is_empty());
        std::fs::create_dir_all(dir.join("Arcade")).unwrap();
        std::fs::create_dir_all(dir.join("Empty")).unwrap();
        std::fs::copy(dir.join("select.wav"), dir.join("Arcade/move.wav")).unwrap();
        assert_eq!(packs(&dir), ["Arcade"]);
        assert_eq!(all(SoundSet::Own, 1.0, &dir).len(), Sound::ALL.len(), "the rest is filled in");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
