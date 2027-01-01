//! What a game is played with. What the user chose for it comes first, then what they chose for all games. RX360 writes
//! PCSX2's settings anew before each start, so nothing is left over from the game before.
use crate::xbox::config::{Choice, Quality, Sharpening, Vsync};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, fmt::Write};

/// How PCSX2 talks to the graphics card.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Graphics {
    Dx12,
    Dx11,
    Vulkan,
    #[default]
    #[serde(other)]
    Automatic,
}

impl Choice for Graphics {
    const ALL: &'static [Self] = &[Self::Automatic, Self::Dx12, Self::Dx11, Self::Vulkan];
    fn name(self) -> &'static str {
        match self {
            Self::Automatic => "Automatic",
            Self::Dx12 => "DirectX 12",
            Self::Dx11 => "DirectX 11",
            Self::Vulkan => "Vulkan",
        }
    }
}

/// What the user wants for all games.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Every {
    /// Use what PCSX2 knows about each game.
    pub optimised: bool,
    /// Use the code for 60 pictures a second, if there is one.
    pub faster: bool,
    pub wide: bool,
    pub quality: Quality,
    pub sharpening: Sharpening,
    pub vsync: Vsync,
    pub graphics: Graphics,
}

impl Default for Every {
    fn default() -> Self {
        Self { optimised: true, faster: false, wide: false, quality: Quality::default(), sharpening: Sharpening::default(), vsync: Vsync::default(), graphics: Graphics::default() }
    }
}

/// What the user wants for one game. What is `None` is the same as for all games.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Own {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub optimised: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub faster: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wide: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<Quality>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sharpening: Option<Sharpening>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vsync: Option<Vsync>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub graphics: Option<Graphics>,
    /// The other codes that are on, by their names.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub codes: BTreeSet<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub safer: bool,
}

impl Own {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// The controllers that are on when a game starts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pads {
    /// The numbers Windows has for Xbox controllers and those that say they are one.
    pub xinput: Vec<u8>,
    /// How many others there are, such as those of a PlayStation.
    pub others: u8,
}

/// The picture and the sound of this PC.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Screen {
    /// How many rows of points it has.
    pub rows: u32,
    /// The graphics are a part of the processor, and so not fast.
    pub small: bool,
    /// There is nothing to play sound with.
    pub mute: bool,
}

/// What a game is started with.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub bios: String,
    /// Whose memory cards it has.
    pub who: String,
    pub optimised: bool,
    pub wide: bool,
    /// The names of codes, and how much faster the PS2 has to be for them.
    pub codes: Vec<String>,
    pub speed: u8,
    /// How many times the detail of the console.
    pub detail: u32,
    pub sharpening: Sharpening,
    pub vsync: Vsync,
    pub graphics: Graphics,
    pub safer: bool,
    pub pads: Pads,
    pub mute: bool,
}

/// The pictures of a PS2 have about so many rows.
const ROWS: u32 = 448;

pub fn plan(every: &Every, own: &Own, codes: &super::codes::Codes, screen: Screen, pads: Pads) -> Plan {
    let mut p = Plan { optimised: own.optimised.unwrap_or(every.optimised), safer: own.safer, pads, mute: screen.mute, detail: 1, ..Default::default() };
    if own.safer {
        return p;
    }
    let mut on = vec![];
    if own.faster.unwrap_or(every.faster) {
        on.extend(codes.faster().map(|f| f.0));
    }
    on.extend(codes.all.iter().filter(|c| own.codes.contains(&c.name) && !on.iter().any(|o| o.name == c.name)).collect::<Vec<_>>());
    p.speed = on.iter().map(|c| c.speed()).max().unwrap_or(0);
    p.codes = on.iter().map(|c| c.name.clone()).collect();
    p.wide = own.wide.unwrap_or(every.wide) && codes.wide;
    // As many as the screen can show.
    let fits = if screen.small { 2 } else { screen.rows.div_ceil(ROWS).clamp(3, 6) };
    p.detail = match own.quality.unwrap_or(every.quality) {
        Quality::Automatic => fits,
        Quality::Performance => 1,
        Quality::High => fits + 1,
        Quality::Highest => fits + 2,
    };
    p.sharpening = own.sharpening.unwrap_or(every.sharpening);
    p.vsync = own.vsync.unwrap_or(every.vsync);
    p.graphics = own.graphics.unwrap_or(every.graphics);
    p
}

/// What is on a PS2 controller, on an Xbox controller, on those that SDL reads, and on a keyboard.
const KEYS: [(&str, &str, &str, &str); 26] = [
    ("Up", "DPadUp", "DPadUp", "Up"),
    ("Right", "DPadRight", "DPadRight", "Right"),
    ("Down", "DPadDown", "DPadDown", "Down"),
    ("Left", "DPadLeft", "DPadLeft", "Left"),
    ("Triangle", "Y", "FaceNorth", "I"),
    ("Circle", "B", "FaceEast", "L"),
    ("Cross", "A", "FaceSouth", "K"),
    ("Square", "X", "FaceWest", "J"),
    ("Select", "Back", "Back", "Backspace"),
    ("Start", "Start", "Start", "Return"),
    ("L1", "LeftShoulder", "LeftShoulder", "Q"),
    ("L2", "+LeftTrigger", "+LeftTrigger", "1"),
    ("R1", "RightShoulder", "RightShoulder", "E"),
    ("R2", "+RightTrigger", "+RightTrigger", "3"),
    ("L3", "LeftStick", "LeftStick", "2"),
    ("R3", "RightStick", "RightStick", "4"),
    ("LUp", "-LeftY", "-LeftY", "W"),
    ("LRight", "+LeftX", "+LeftX", "D"),
    ("LDown", "+LeftY", "+LeftY", "S"),
    ("LLeft", "-LeftX", "-LeftX", "A"),
    ("RUp", "-RightY", "-RightY", "T"),
    ("RRight", "+RightX", "+RightX", "H"),
    ("RDown", "+RightY", "+RightY", "G"),
    ("RLeft", "-RightX", "-RightX", "F"),
    ("LargeMotor", "LargeMotor", "LargeMotor", ""),
    ("SmallMotor", "SmallMotor", "SmallMotor", ""),
];

/// Everything PCSX2 2.6 has to know, as its file of settings. What is not in here has PCSX2's own value.
pub fn ini(p: &Plan) -> String {
    let mut s = String::new();
    let mut part = |name: &str, all: &[(&str, String)]| {
        let _ = writeln!(s, "[{name}]");
        for (k, v) in all {
            let _ = writeln!(s, "{k} = {v}");
        }
        s.push('\n');
    };
    let is = |b: bool| b.to_string();
    // No window of its own, and no question: RX360 asks what there is to ask.
    part("UI", &[
        ("SettingsVersion", "1".into()),
        ("SetupWizardIncomplete", is(false)),
        // Nobody sees its words but RX360, which knows its messages by these.
        ("Language", "en-US".into()),
        ("ConfirmShutdown", is(false)),
        // The game waits while the Guide is open.
        ("PauseOnFocusLoss", is(true)),
        ("StartFullscreen", is(true)),
        ("HideMouseCursor", is(true)),
    ]);
    part("AutoUpdater", &[("CheckAtStartup", is(false))]);
    part("Logging", &[("EnableFileLogging", is(true))]);
    part("Achievements", &[("Enabled", is(false))]);
    part("Filenames", &[("BIOS", p.bios.clone())]);
    part("Folders", &[("MemoryCards", format!("memcards/{}", super::pcsx2::whose(&p.who))), ("Savestates", format!("sstates/{}", super::pcsx2::whose(&p.who)))]);
    part("MemoryCards", &[("Slot1_Enable", is(true)), ("Slot1_Filename", super::card::NAMES[0].into()), ("Slot2_Enable", is(true)), ("Slot2_Filename", super::card::NAMES[1].into())]);
    part("EmuCore", &[
        ("EnableFastBoot", is(true)),
        ("EnablePatches", is(true)),
        ("EnableGameFixes", is(p.optimised)),
        ("EnableNoInterlacingPatches", is(p.optimised && !p.safer)),
        ("EnableWideScreenPatches", is(p.wide)),
        ("WarnAboutUnsafeSettings", is(false)),
        ("EnableDiscordPresence", is(false)),
    ]);
    let mut speed = vec![("EECycleRate", p.speed.to_string())];
    if p.safer {
        speed.push(("vuThread", is(false)));
    }
    part("EmuCore/Speedhacks", &speed);
    let renderer = match (p.safer, p.graphics) {
        // All of the picture is worked out by the processor. That is slow, but cannot go wrong in a driver.
        (true, _) => "13",
        (_, Graphics::Automatic) => "-1",
        (_, Graphics::Dx12) => "15",
        (_, Graphics::Dx11) => "3",
        (_, Graphics::Vulkan) => "14",
    };
    let sharp = match p.sharpening {
        Sharpening::Sharpen => "1",
        Sharpening::Upscale => "2",
        _ => "0",
    };
    part("EmuCore/GS", &[
        ("Renderer", renderer.into()),
        ("upscale_multiplier", p.detail.to_string()),
        ("CASMode", sharp.into()),
        ("CASSharpness", "50".into()),
        ("VsyncEnable", is(p.vsync != Vsync::Off)),
        // Nothing is written over the game.
        ("OsdMessagesPos", "0".into()),
        ("OsdPerformancePos", "0".into()),
        ("OsdShowIndicators", is(false)),
        ("OsdShowSettings", is(false)),
        ("OsdShowInputs", is(false)),
    ]);
    if p.mute {
        part("SPU2/Output", &[("Backend", "Null".into())]);
    }
    if !p.codes.is_empty() {
        part("Patches", &p.codes.iter().map(|c| ("Enable", c.clone())).collect::<Vec<_>>());
    }
    // Those of a PlayStation and the like are only seen by SDL, which then reads all of them.
    let sdl = p.pads.others > 0;
    let pads: Vec<String> = if sdl {
        (0..p.pads.others as usize + p.pads.xinput.len()).map(|i| format!("SDL-{i}")).collect()
    } else {
        p.pads.xinput.iter().map(|i| format!("XInput-{i}")).collect()
    };
    part("InputSources", &[("Keyboard", is(true)), ("Mouse", is(false)), ("SDL", is(sdl)), ("XInput", is(!sdl))]);
    part("Hotkeys", &[]);
    // With more than two, the box that Sony sold for that is plugged into the first place.
    let many = pads.len() > 2;
    part("Pad", &[("MultitapPort1", is(many)), ("MultitapPort2", is(false))]);
    let places: &[usize] = if many { &[1, 3, 4, 5] } else { &[1, 2] };
    for place in 1..=5 {
        let who = places.iter().position(|x| *x == place);
        let mut keys = vec![];
        if let Some(pad) = who.and_then(|i| pads.get(i)) {
            keys.extend(KEYS.iter().map(|k| (k.0, format!("{pad}/{}", if sdl { k.2 } else { k.1 }))));
        }
        // The first one can use the keyboard as well.
        if place == 1 {
            keys.extend(KEYS.iter().filter(|k| !k.3.is_empty()).map(|k| (k.0, format!("Keyboard/{}", k.3))));
        }
        keys.insert(0, ("Type", if keys.is_empty() { "None".into() } else { "DualShock2".into() }));
        part(&format!("Pad{place}"), &keys);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ps2::codes::{self, Codes};

    fn with(f: impl FnOnce(&mut Own)) -> Plan {
        let codes = codes::read("[Widescreen 16:9]\n[60 FPS]\ndescription=EE Overclock at 180% is needed\n[No Blur]\n");
        let mut own = Own::default();
        f(&mut own);
        plan(&Every::default(), &own, &codes, Screen { rows: 1080, ..Default::default() }, Pads { xinput: vec![0], others: 0 })
    }
    fn lines(p: &Plan) -> Vec<String> {
        ini(p).lines().map(String::from).collect()
    }

    #[test]
    fn a_game_is_as_it_was_but_sharper() {
        let p = with(|_| {});
        assert_eq!((p.codes.len(), p.speed, p.detail, p.wide, p.optimised), (0, 0, 3, false, true));
        let l = lines(&Plan { bios: "bios-america.bin".into(), who: "2".into(), ..p });
        for want in ["BIOS = bios-america.bin", "MemoryCards = memcards/2", "upscale_multiplier = 3", "Renderer = -1", "ConfirmShutdown = false", "PauseOnFocusLoss = true", "Cross = XInput-0/A", "Cross = Keyboard/K", "VsyncEnable = true"] {
            assert!(l.iter().any(|x| x == want), "{want}");
        }
        assert!(!l.iter().any(|x| x == "[Patches]" || x == "[SPU2/Output]"));
        let many = |rows, small| plan(&Every::default(), &Own::default(), &Codes::default(), Screen { rows, small, mute: false }, Pads::default()).detail;
        assert_eq!((many(720, false), many(1440, false), many(2160, false), many(1080, true)), (3, 4, 5, 2));
    }

    #[test]
    fn what_the_user_wants_comes_first() {
        let p = with(|o| {
            (o.faster, o.wide, o.quality, o.graphics, o.vsync) = (Some(true), Some(true), Some(Quality::Highest), Some(Graphics::Dx11), Some(Vsync::Off));
            o.sharpening = Some(Sharpening::Upscale);
            o.codes = ["No Blur".to_string(), "Gone".into(), "60 FPS".into()].into();
        });
        assert_eq!((&p.codes[..], p.speed), (&["60 FPS".to_string(), "No Blur".into()][..], 2));
        let l = lines(&p);
        for want in ["Enable = 60 FPS", "Enable = No Blur", "EECycleRate = 2", "EnableWideScreenPatches = true", "upscale_multiplier = 5", "Renderer = 3", "CASMode = 2", "VsyncEnable = false"] {
            assert!(l.iter().any(|x| x == want), "{want}");
        }
        // Safer leaves all of that out, but remembers it.
        let p = with(|o| (o.faster, o.safer, o.quality) = (Some(true), true, Some(Quality::High)));
        let l = lines(&p);
        assert!(p.codes.is_empty() && p.detail == 1 && l.iter().any(|x| x == "Renderer = 13") && l.iter().any(|x| x == "vuThread = false"));
    }

    #[test]
    fn everyone_has_a_controller() {
        let of = |xinput: &[u8], others| ini(&Plan { pads: Pads { xinput: xinput.into(), others }, ..Default::default() });
        let part = |s: &str, n: u8| s.split(&format!("[Pad{n}]\n")).nth(1).unwrap().split("\n\n").next().unwrap().to_string();
        let s = of(&[0, 2], 0);
        assert!(part(&s, 2).contains("Cross = XInput-2/A") && s.contains("MultitapPort1 = false") && part(&s, 3) == "Type = None");
        let s = of(&[0, 1, 2, 3], 0);
        assert!(s.contains("MultitapPort1 = true") && part(&s, 2) == "Type = None" && part(&s, 3).contains("XInput-1/A") && part(&s, 5).contains("XInput-3/A"));
        let s = of(&[0], 1);
        assert!(s.contains("SDL = true\nXInput = false") && part(&s, 1).contains("Cross = SDL-0/FaceSouth") && part(&s, 2).contains("SDL-1/FaceSouth"));
        let s = of(&[], 0);
        assert!(part(&s, 1).starts_with("Type = DualShock2\nUp = Keyboard/Up") && part(&s, 2) == "Type = None");
    }

    #[test]
    fn choices_are_kept() {
        let own = Own { graphics: Some(Graphics::Dx11), codes: ["A".to_string()].into(), ..Default::default() };
        let s = serde_json::to_string(&own).unwrap();
        assert_eq!(s, r#"{"graphics":"dx11","codes":["A"]}"#);
        assert_eq!(serde_json::from_str::<Own>(&s).unwrap(), own);
        assert_eq!(serde_json::from_str::<Graphics>(r#""metal""#).unwrap(), Graphics::Automatic);
    }
}
