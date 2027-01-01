//! What a PS3 game is played with. What the user chose for it comes first, then what they chose for all games, then what
//! RPCS3's own list says the game needs. RX360 writes RPCS3's settings anew before each start, so nothing is left over
//! from the game before.
use super::codes::{Codes, Hit};
use crate::{
    ps2::config::Screen,
    xbox::config::{Choice, Quality, Vsync},
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, fmt::Write};

/// How RPCS3 talks to the graphics card.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Graphics {
    Vulkan,
    OpenGl,
    #[default]
    #[serde(other)]
    Automatic,
}

impl Choice for Graphics {
    const ALL: &'static [Self] = &[Self::Automatic, Self::Vulkan, Self::OpenGl];
    fn name(self) -> &'static str {
        match self {
            Self::Automatic => "Automatic",
            Self::Vulkan => "Vulkan",
            Self::OpenGl => "OpenGL",
        }
    }
}

/// What the user wants for all games.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Every {
    /// Use what RPCS3's people know about each game.
    pub optimised: bool,
    /// Use the code for 60 pictures a second, if there is one.
    pub faster: bool,
    pub quality: Quality,
    pub sharper: bool,
    pub vsync: Vsync,
    pub graphics: Graphics,
}

impl Default for Every {
    fn default() -> Self {
        Self { optimised: true, faster: false, quality: Quality::default(), sharper: false, vsync: Vsync::default(), graphics: Graphics::default() }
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
    pub quality: Option<Quality>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sharper: Option<bool>,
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
    /// Those of a PlayStation. True for a DualSense, which the PS5 has, and false for a DualShock 4.
    pub sony: Vec<bool>,
}

/// What a game is started with.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// The number of the one who plays, and their name.
    pub who: u32,
    pub name: String,
    /// What the list says about the game, as YAML.
    pub list: String,
    /// The codes that are on. `capped` holds the game at 60 pictures a second, which is as many as most codes can take.
    pub codes: Vec<Hit>,
    pub capped: bool,
    pub beat: Option<u32>,
    /// How many times the detail of the console, in a hundred.
    pub detail: u32,
    pub sharper: bool,
    pub vsync: Vsync,
    pub graphics: Graphics,
    pub safer: bool,
    pub pads: Pads,
    pub mute: bool,
    /// The language of RX360, which many games have as well.
    pub language: String,
}

/// The pictures of a PS3 have so many rows.
const ROWS: u32 = 720;

pub fn plan(every: &Every, own: &Own, codes: &Codes, list: &str, screen: Screen, pads: Pads) -> Plan {
    let mut p = Plan { who: 1, safer: own.safer, pads, mute: screen.mute, detail: 100, ..Default::default() };
    if own.optimised.unwrap_or(every.optimised) {
        p.list = list.into();
    }
    if own.safer {
        return p;
    }
    let mut on = vec![];
    if let Some((c, _)) = codes.faster().filter(|_| own.faster.unwrap_or(every.faster)) {
        on.push(c);
        p.capped = true;
    }
    for c in codes.all.iter().filter(|c| own.codes.contains(&c.name)) {
        if !on.iter().any(|o| o.name == c.name || !c.group.is_empty() && o.group == c.group) {
            on.push(c);
        }
    }
    p.beat = on.iter().filter_map(|c| c.beat()).max();
    p.codes = on.iter().flat_map(|c| c.hits.clone()).collect();
    // As many as the screen can show, in steps of a half.
    let fits = if screen.small { 100 } else { (screen.rows * 100 / ROWS / 50 * 50).clamp(100, 300) };
    p.detail = match own.quality.unwrap_or(every.quality) {
        Quality::Automatic => fits,
        Quality::Performance => 100,
        Quality::High => fits + 50,
        Quality::Highest => fits + 150,
    };
    p.sharper = own.sharper.unwrap_or(every.sharper);
    p.vsync = own.vsync.unwrap_or(every.vsync);
    p.graphics = own.graphics.unwrap_or(every.graphics);
    p
}

/// Settings as RPCS3 keeps them: words below words.
#[derive(Default)]
struct Tree(Vec<(Vec<String>, What)>);

enum What {
    One(String),
    Many(Vec<String>),
}

impl Tree {
    fn set(&mut self, path: &[&str], v: impl Into<String>) {
        self.put(path.iter().map(|p| p.to_string()).collect(), What::One(v.into()));
    }

    fn put(&mut self, path: Vec<String>, v: What) {
        match self.0.iter_mut().find(|e| e.0 == path) {
            Some(e) => e.1 = v,
            None => self.0.push((path, v)),
        }
    }

    /// Take in what the list has for a game.
    fn take(&mut self, yaml: &str) {
        let mut now: Vec<(usize, String)> = vec![];
        for l in yaml.lines().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#')) {
            let (deep, l) = (l.len() - l.trim_start().len(), l.trim());
            if let Some(v) = l.strip_prefix("- ") {
                let path: Vec<String> = now.iter().map(|n| n.1.clone()).collect();
                match self.0.iter_mut().find(|e| e.0 == path) {
                    Some((_, What::Many(all))) => all.push(v.trim().into()),
                    _ => self.put(path, What::Many(vec![v.trim().into()])),
                }
                continue;
            }
            now.retain(|n| n.0 < deep);
            if let Some(k) = l.strip_suffix(':') {
                now.push((deep, k.trim_matches('"').into()));
            } else if let Some((k, v)) = l.split_once(": ") {
                let path = now.iter().map(|n| n.1.clone()).chain([k.trim_matches('"').to_string()]).collect();
                self.put(path, What::One(v.trim().trim_matches('"').into()));
            }
        }
    }

    fn text(&self) -> String {
        let mut s = String::new();
        self.below(&mut s, &[]);
        s
    }

    fn below(&self, s: &mut String, at: &[String]) {
        let mut done: Vec<&str> = vec![];
        let pad = "  ".repeat(at.len());
        for (path, v) in self.0.iter().filter(|e| e.0.len() > at.len() && e.0.starts_with(at)) {
            let k = path[at.len()].as_str();
            if done.contains(&k) {
                continue;
            }
            done.push(k);
            if path.len() > at.len() + 1 {
                let _ = writeln!(s, "{pad}{k}:");
                self.below(s, &path[..=at.len()]);
                continue;
            }
            match v {
                // Some words, such as Off, mean something else without quotes.
                What::One(v) => _ = writeln!(s, "{pad}{k}: {}", serde_json::to_string(v).unwrap_or_default()),
                What::Many(all) => {
                    let _ = writeln!(s, "{pad}{k}:");
                    all.iter().for_each(|v| _ = writeln!(s, "{pad}  - {v}"));
                }
            }
        }
    }
}

fn language(code: &str) -> &'static str {
    match code {
        "es" => "Spanish",
        "fr" => "French",
        "de" => "German",
        "it" => "Italian",
        "pt" => "Portuguese (Brazil)",
        _ => "English (US)",
    }
}

/// Everything RPCS3 0.0.44 has to know, as its file of settings. What is not in here has RPCS3's own value.
pub fn yaml(p: &Plan) -> String {
    let mut t = Tree::default();
    let is = |b: bool| b.to_string();
    // Without a second set of pictures to work out first, which takes minutes and is rarely seen.
    t.set(&["Video", "Shader Mode"], "Async Recompiler (multi-threaded)");
    t.take(&p.list);
    if p.graphics != Graphics::Automatic {
        t.set(&["Video", "Renderer"], p.graphics.name());
    }
    // Only a window can have the Guide in front of it.
    t.set(&["Video", "Vulkan", "Exclusive Fullscreen Mode"], "Disable");
    // A game that is too much for its own resolution is better off with the list's.
    t.set(&["Video", "Resolution Scale"], p.detail.to_string());
    if p.detail > 100 {
        t.set(&["Video", "Anisotropic Filter Override"], "16");
    }
    if p.sharper {
        t.set(&["Video", "Output Scaling Mode"], "FidelityFX Super Resolution");
        t.set(&["Video", "FidelityFX CAS Sharpening Intensity"], "50");
    }
    match p.vsync {
        Vsync::Automatic => {}
        Vsync::On => t.set(&["Video", "VSync Mode"], "Full"),
        Vsync::Off => t.set(&["Video", "VSync Mode"], "Disabled"),
    }
    if p.capped {
        t.set(&["Video", "Frame limit"], "60");
    }
    if let Some(n) = p.beat {
        t.set(&["Video", "Vblank Rate"], n.to_string());
    }
    if p.safer {
        for (path, v) in [
            (["Core", "SPU Block Size"], "Safe"),
            (["Core", "SPU XFloat Accuracy"], "Accurate"),
            (["Core", "Accurate SPU DMA"], "true"),
            (["Core", "Accurate RSX reservation access"], "true"),
            (["Video", "Write Color Buffers"], "true"),
            (["Video", "Read Color Buffers"], "true"),
            (["Video", "Strict Rendering Mode"], "true"),
            (["Video", "Multithreaded RSX"], "false"),
            (["Video", "Relaxed ZCULL Sync"], "false"),
        ] {
            t.set(&path, v);
        }
    }
    if p.mute {
        t.set(&["Audio", "Renderer"], "Null");
    }
    t.set(&["System", "Language"], language(&p.language));
    // It ends with its game, waits while the Guide is open, and writes nothing of its own over the picture.
    for (k, v) in [
        ("Automatically start games after boot", true),
        ("Exit RPCS3 when process finishes", true),
        ("Pause emulation on RPCS3 focus loss", true),
        ("Start games in fullscreen mode", true),
        ("Prevent display sleep while running games", true),
        ("Show trophy popups", false),
        ("Show RPCN popups", false),
        ("Show shader compilation hint", false),
        ("Show PPU compilation hint", false),
        ("Show autosave/autoload hint", false),
        ("Show pressure intensity toggle hint", false),
        ("Show analog limiter toggle hint", false),
        ("Show mouse and keyboard toggle hint", false),
        ("Show fatal error hints", false),
        ("Show capture hints", false),
        ("Play music during boot sequence", false),
        ("Silence All Logs", false),
    ] {
        t.set(&["Miscellaneous", k], is(v));
    }
    // A door for people who make games. Windows would ask whether to open it.
    t.set(&["Miscellaneous", "GDB Server"], "");
    t.text()
}

/// What RPCS3 keeps about its own windows: none, and no question.
pub const WINDOWS: &str = "[main_window]
infoBoxEnabledWelcome=false
infoBoxEnabledInstallPKG=false
infoBoxEnabledInstallPUP=false
confirmationBoxExitGame=false
confirmationBoxBootGame=false
confirmationObsoleteCfg=false
confirmationSameButtons=false
confirmationRestart=false

[Meta]
checkUpdateStart=false
useRichPresence=false
attachCommandLine=false

[GSFrame]
disableMouse=true
disableKbHotkeys=true
showMouseInFullscreen=false
";

/// What is on a PS3 controller, on an Xbox controller, and on the newer ones of a PlayStation.
const KEYS: [(&str, &str, &str); 25] = [
    ("Left Stick Left", "LS X-", "LS X-"),
    ("Left Stick Down", "LS Y-", "LS Y-"),
    ("Left Stick Right", "LS X+", "LS X+"),
    ("Left Stick Up", "LS Y+", "LS Y+"),
    ("Right Stick Left", "RS X-", "RS X-"),
    ("Right Stick Down", "RS Y-", "RS Y-"),
    ("Right Stick Right", "RS X+", "RS X+"),
    ("Right Stick Up", "RS Y+", "RS Y+"),
    ("Start", "Start", "Options"),
    ("Select", "Back", "Share"),
    // That one is for RX360's Guide.
    ("PS Button", "", ""),
    ("Square", "X", "Square"),
    ("Cross", "A", "Cross"),
    ("Circle", "B", "Circle"),
    ("Triangle", "Y", "Triangle"),
    ("Left", "Left", "Left"),
    ("Down", "Down", "Down"),
    ("Right", "Right", "Right"),
    ("Up", "Up", "Up"),
    ("R1", "RB", "R1"),
    ("R2", "RT", "R2"),
    ("R3", "RS", "R3"),
    ("L1", "LB", "L1"),
    ("L2", "LT", "L2"),
    ("L3", "LS", "L3"),
];
/// How many can play on a PS3.
const PLAYERS: usize = 7;

/// Who has which controller. Nothing if there is none, and RPCS3 then uses the keyboard.
pub fn pads(p: &Pads) -> Option<String> {
    let mut all: Vec<(&str, String, bool)> = p.xinput.iter().map(|n| ("XInput", format!("XInput Pad #{}", n + 1), false)).collect();
    if all.is_empty() {
        let (mut old, mut new) = (0, 0);
        for five in &p.sony {
            let (n, handler, name) = if *five { (&mut new, "DualSense", "DualSense") } else { (&mut old, "DualShock 4", "DS4") };
            *n += 1;
            all.push((handler, format!("{name} Pad #{n}"), true));
        }
    }
    if all.is_empty() {
        return None;
    }
    let mut s = String::new();
    for (i, (handler, device, sony)) in all.iter().take(PLAYERS).enumerate() {
        let _ = writeln!(s, "Player {} Input:\n  Handler: {handler}\n  Device: \"{device}\"\n  Config:", i + 1);
        for (k, xbox, ps) in KEYS {
            let _ = writeln!(s, "    {k}: \"{}\"", if *sony { ps } else { xbox });
        }
        let (stick, trigger) = if *sony { ([40, 40], 0) } else { ([7849, 8689], 30) };
        let _ = writeln!(s, "    Left Stick Deadzone: {}\n    Right Stick Deadzone: {}\n    Left Trigger Threshold: {trigger}\n    Right Trigger Threshold: {trigger}", stick[0], stick[1]);
    }
    for i in all.len()..PLAYERS {
        let _ = writeln!(s, "Player {} Input:\n  Handler: \"Null\"\n  Device: \"Null\"", i + 1);
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ps3::codes::tests::sample;

    fn screen(rows: u32, small: bool) -> Screen {
        Screen { rows, small, mute: false }
    }
    fn has(s: &str, path: &[&str], v: &str) -> bool {
        let mut t = Tree::default();
        t.take(s);
        t.0.iter().any(|e| e.0 == path && matches!(&e.1, What::One(x) if x == v))
    }

    #[test]
    fn the_users_choices_come_first_then_the_list() {
        let c = sample("BLUS30443", "01.02");
        let list = "Core:\n  Libraries Control:\n    - libvdec.sprx:lle\n    - libaudio.sprx:lle\nVideo:\n  Frame limit: 30\n  Vulkan:\n    Asynchronous Texture Streaming: true\n  Shader Mode: Legacy Recompiler (single-threaded)\n";
        let p = plan(&Every::default(), &Own::default(), &c, list, screen(1080, false), Pads::default());
        assert!(p.codes.is_empty() && !p.capped && p.detail == 150);
        let s = yaml(&p);
        assert!(s.contains("  Libraries Control:\n    - libvdec.sprx:lle\n    - libaudio.sprx:lle\n"), "{s}");
        assert!(has(&s, &["Video", "Frame limit"], "30") && has(&s, &["Video", "Vulkan", "Asynchronous Texture Streaming"], "true") && has(&s, &["Video", "Vulkan", "Exclusive Fullscreen Mode"], "Disable"));
        assert!(has(&s, &["Video", "Shader Mode"], "Legacy Recompiler (single-threaded)") && s.matches("Video:").count() == 1 && s.matches("Vulkan:").count() == 1);
        let every = Every { faster: true, ..Default::default() };
        let own = Own { vsync: Some(Vsync::On), graphics: Some(Graphics::OpenGl), codes: ["No Blur: \"soft\"".to_string()].into(), ..Default::default() };
        let p = plan(&every, &own, &c, list, screen(2160, false), Pads::default());
        assert_eq!((p.codes.len(), p.capped, p.beat, p.detail), (2, true, Some(120), 300));
        let s = yaml(&p);
        assert!(has(&s, &["Video", "Frame limit"], "60") && has(&s, &["Video", "Vblank Rate"], "120") && has(&s, &["Video", "VSync Mode"], "Full") && has(&s, &["Video", "Renderer"], "OpenGL"));
    }

    #[test]
    fn detail_fits_the_screen() {
        let of = |q, rows, small| plan(&Every { quality: q, ..Default::default() }, &Own::default(), &Codes::default(), "", screen(rows, small), Pads::default()).detail;
        assert_eq!([of(Quality::Automatic, 720, false), of(Quality::Automatic, 1440, false), of(Quality::Automatic, 4320, false), of(Quality::Automatic, 2160, true)], [100, 200, 300, 100]);
        assert_eq!([of(Quality::Performance, 2160, false), of(Quality::High, 1080, false), of(Quality::Highest, 2160, false)], [100, 200, 450]);
    }

    #[test]
    fn safer_settings_leave_everything_extra_out() {
        let own = Own { safer: true, faster: Some(true), quality: Some(Quality::Highest), ..Default::default() };
        let p = plan(&Every::default(), &own, &sample("BLUS30443", "01.02"), "Video:\n  Write Color Buffers: false\n", screen(2160, false), Pads::default());
        let s = yaml(&p);
        assert!(p.codes.is_empty() && p.detail == 100 && has(&s, &["Video", "Write Color Buffers"], "true") && has(&s, &["Core", "SPU Block Size"], "Safe"));
    }

    #[test]
    fn nothing_opens_and_nothing_asks() {
        let s = yaml(&Plan { mute: true, language: "de".into(), ..Default::default() });
        for (k, v) in [("Exit RPCS3 when process finishes", "true"), ("Pause emulation on RPCS3 focus loss", "true"), ("GDB Server", "")] {
            assert!(has(&s, &["Miscellaneous", k], v), "{k}");
        }
        assert!(has(&s, &["Audio", "Renderer"], "Null") && has(&s, &["System", "Language"], "German"));
        assert!(WINDOWS.contains("infoBoxEnabledWelcome=false"));
    }

    #[test]
    fn everyone_has_a_controller() {
        let s = pads(&Pads { xinput: vec![0, 2], sony: vec![true] }).unwrap();
        assert!(s.contains("Player 2 Input:\n  Handler: XInput\n  Device: \"XInput Pad #3\"") && s.contains("    PS Button: \"\"\n") && s.contains("Player 3 Input:\n  Handler: \"Null\""));
        let s = pads(&Pads { xinput: vec![], sony: vec![true, false, true] }).unwrap();
        assert!(s.contains("Device: \"DualSense Pad #2\"") && s.contains("Device: \"DS4 Pad #1\"") && s.contains("    Start: \"Options\""));
        assert_eq!(pads(&Pads::default()), None);
    }

    #[test]
    fn choices_are_kept() {
        let own = Own { graphics: Some(Graphics::OpenGl), codes: ["A".to_string()].into(), ..Default::default() };
        let s = serde_json::to_string(&own).unwrap();
        assert_eq!(s, r#"{"graphics":"opengl","codes":["A"]}"#);
        assert_eq!(serde_json::from_str::<Own>(&s).unwrap(), own);
    }
}
