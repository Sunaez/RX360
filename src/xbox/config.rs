//! What Xenia is told to do for a game: the user's choices for all games, then what the wiki says about
//! the game, then the user's choices for that game. The later wins.
//!
//! All of it goes on Xenia's command line, and nothing into its files. That comes before everything in
//! them, and is the only way that works for all settings: Xenia reads the file of a game when the game
//! is loaded, and by then has already set up memory, sound and graphics with the settings of before.
//! It also leaves the settings of a Xenia that the user has set up alone.
//!
//! An option that a Xenia does not have would keep it from starting at all, so each is looked for first.
use super::wiki::{Frames, Page};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
}

impl Value {
    /// A value without quotes around it.
    pub fn plain(s: &str) -> Self {
        match s {
            "true" => Self::Bool(true),
            "false" => Self::Bool(false),
            _ => s.parse().map(Self::Int).or_else(|_| s.parse().map(Self::Float)).ok().filter(|_| s.starts_with(|c: char| c.is_ascii_digit() || c == '-')).unwrap_or_else(|| Self::Text(s.into())),
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Bool(v) => v.fmt(f),
            Self::Int(v) => v.fmt(f),
            // Always with a point, so that it can be told from a whole number.
            Self::Float(v) => write!(f, "{v:?}"),
            Self::Text(v) => v.fmt(f),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Bool,
    Int,
    Float,
    Text,
}
use Kind::{Bool, Float, Int, Text};

/// The settings of Xenia that RX360 knows what to do with, from its source.
#[rustfmt::skip]
const ALL: [(&str, Kind); 72] = [
    ("allow_game_relative_writes", Bool), ("anisotropic_override", Int), ("apu", Text), ("async_shader_compilation", Bool),
    ("break_on_unimplemented_instructions", Bool), ("cl", Text), ("clear_memory_page_state", Bool), ("content_root", Text), ("controller_hotkeys", Bool),
    ("d3d12_allow_variable_refresh_rate_and_tearing", Bool), ("d3d12_submit_on_primary_buffer_end", Bool), ("delay_via_maybeyield", Bool),
    ("depth_bias_shader_offset", Bool), ("depth_float24_convert_in_pixel_shader", Bool), ("disable_context_promotion", Bool), ("disassemble_functions", Bool),
    ("draw_resolution_scale_threshold", Int), ("draw_resolution_scale_x", Int), ("draw_resolution_scale_y", Int), ("emit_source_annotations", Bool),
    ("enable_host_guest_stack_synchronization", Bool), ("framerate_limit", Int), ("fullscreen", Bool), ("gamma_render_target_as_unorm16", Bool),
    ("gpu", Text), ("gpu_allow_invalid_fetch_constants", Bool), ("gpu_allow_invalid_upload_range", Bool), ("guide_button", Bool),
    ("ignore_offset_for_ranged_allocations", Bool), ("ignore_thread_affinities", Bool), ("launch_module", Text), ("license_mask", Int), ("log_file", Text),
    ("logged_profile_slot_0_xuid", Text), ("logged_profile_slot_1_xuid", Text), ("logged_profile_slot_2_xuid", Text), ("logged_profile_slot_3_xuid", Text),
    ("hid", Text), ("mount_cache", Bool), ("mount_scratch", Bool), ("mulsc_round_toward_zero", Bool), ("occlusion_query", Text),
    ("occlusion_query_viz", Bool), ("postprocess_antialiasing", Text), ("postprocess_scaling_and_sharpening", Text), ("protect_zero", Bool),
    ("readback_memexport", Bool), ("readback_resolve", Text), ("render_target_path_d3d12", Text), ("render_target_path_vulkan", Text), ("scribble_heap", Bool), ("show_achievement_notification", Bool),
    ("scribble_heap_value", Int), ("snorm16_render_target_full_range", Bool), ("storage_root", Text), ("texture_cache_memory_limit_soft_lifetime", Int),
    ("texture_point_snap", Bool), ("time_scalar", Float), ("use_dedicated_xma_thread", Bool), ("use_fuzzy_alpha_epsilon", Bool), ("vsync", Bool),
    ("vulkan_allow_present_mode_fifo_relaxed", Bool), ("vulkan_allow_present_mode_immediate", Bool), ("window_offset_in_edram", Bool),
    ("xenos_sample_positions", Bool), ("xma_decoder", Text), ("discord", Bool), ("portable", Bool), ("flush_log", Bool),
    ("log_level", Int), ("log_mask", Int), ("log_to_stdout", Bool),
];

/// Why a setting cannot be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Misfit {
    /// This Xenia does not have it, or RX360 does not know it.
    Unknown,
    /// Its value is a word where there should be a number, for example.
    Value,
    /// Not something a page on a website may decide.
    Private,
}

/// What stays between the user and RX360, whatever a page says: where things are kept, who is playing,
/// which buttons do what, and whether something counts as bought.
const PRIVATE: [&str; 18] = [
    "content_root", "storage_root", "log_file", "flush_log", "portable", PLAYERS[0], PLAYERS[1], PLAYERS[2], PLAYERS[3], "hid", "fullscreen", "guide_button", "controller_hotkeys", "discord",
    "license_mask", "log_level", "log_mask", "log_to_stdout",
];

/// Who is signed in, for each of the controllers.
pub const PLAYERS: [&str; crate::seats::SLOTS] = ["logged_profile_slot_0_xuid", "logged_profile_slot_1_xuid", "logged_profile_slot_2_xuid", "logged_profile_slot_3_xuid"];

impl fmt::Display for Misfit {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Self::Unknown => "not in this Xenia",
            Self::Value => "not a value for it",
            Self::Private => "not up to a page",
        })
    }
}

/// How many settings there are to look for, which changes when RX360 learns of another one.
pub const KNOWN: usize = ALL.len();

#[cfg(test)]
pub fn names() -> impl Iterator<Item = &'static str> {
    ALL.iter().map(|a| a.0)
}

/// The settings that one Xenia has.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Known(BTreeSet<String>);

impl Known {
    /// All that RX360 knows, for tests and pictures of the menus.
    pub fn built_in() -> Self {
        Self(ALL.iter().map(|a| a.0.to_string()).collect())
    }

    /// Look for them in the program itself: the name of every option is a text in there, with a zero on
    /// both sides. Names of eight letters are not, as those fit into a single instruction.
    pub fn of(program: &[u8]) -> Self {
        let names: BTreeMap<&[u8], &str> = ALL.iter().map(|a| (a.0.as_bytes(), a.0)).collect();
        // `cl`, `gpu` and `apu` are the only ones that could be there for another reason, and all Xenias have them.
        let texts = program.split(|b| *b == 0).filter_map(|s| names.get(s));
        // "Put these eight bytes into a register", for any register.
        let inside = program.windows(10).filter(|w| matches!(w[0], 0x48 | 0x49) && matches!(w[1], 0xB8..=0xBF)).filter_map(|w| names.get(&w[2..]));
        Self(texts.chain(inside).map(|s| s.to_string()).collect())
    }

    pub fn has(&self, key: &str) -> bool {
        self.0.contains(key)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// The value the way Xenia wants it.
    pub fn fit(&self, key: &str, value: &Value) -> Result<Value, Misfit> {
        let kind = ALL.iter().find(|a| a.0 == key && self.has(key)).ok_or(Misfit::Unknown)?.1;
        Ok(match (kind, value) {
            (Bool, Value::Bool(_)) | (Int, Value::Int(_)) | (Float, Value::Float(_)) | (Text, Value::Text(_)) => value.clone(),
            (Float, Value::Int(v)) => Value::Float(*v as f64),
            (Text, v) => Value::Text(v.to_string()),
            // Some write "true" or "2".
            (_, Value::Text(t)) if !matches!(Value::plain(t), Value::Text(_)) => return self.fit(key, &Value::plain(t)),
            _ => return Err(Misfit::Value),
        })
    }
}

/// How games look. "Automatic" leaves it to Xenia.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    #[default]
    Automatic,
    Performance,
    High,
    Highest,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sharpening {
    #[default]
    Automatic,
    Off,
    Sharpen,
    Upscale,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Graphics {
    #[default]
    Automatic,
    DirectX,
    Vulkan,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Vsync {
    #[default]
    Automatic,
    On,
    Off,
}

/// Anything with a few values to go through in a menu.
pub trait Choice: Copy + PartialEq + 'static {
    const ALL: &'static [Self];
    fn name(self) -> &'static str;

    fn next(self, back: bool) -> Self {
        let (i, n) = (Self::ALL.iter().position(|a| *a == self).unwrap_or(0), Self::ALL.len());
        Self::ALL[if back { (i + n - 1) % n } else { (i + 1) % n }]
    }
}

impl Choice for Quality {
    const ALL: &'static [Self] = &[Self::Automatic, Self::Performance, Self::High, Self::Highest];
    fn name(self) -> &'static str {
        match self {
            Self::Automatic => "Automatic",
            Self::Performance => "Performance",
            Self::High => "High",
            Self::Highest => "Highest",
        }
    }
}

impl Choice for Sharpening {
    const ALL: &'static [Self] = &[Self::Automatic, Self::Off, Self::Sharpen, Self::Upscale];
    fn name(self) -> &'static str {
        match self {
            Self::Automatic => "Automatic",
            Self::Off => "Off",
            Self::Sharpen => "Sharpen",
            Self::Upscale => "Upscale",
        }
    }
}

impl Choice for Graphics {
    const ALL: &'static [Self] = &[Self::Automatic, Self::DirectX, Self::Vulkan];
    fn name(self) -> &'static str {
        match self {
            Self::Automatic => "Automatic",
            Self::DirectX => "DirectX 12",
            Self::Vulkan => "Vulkan",
        }
    }
}

impl Choice for Vsync {
    const ALL: &'static [Self] = &[Self::Automatic, Self::On, Self::Off];
    fn name(self) -> &'static str {
        match self {
            Self::Automatic => "Automatic",
            Self::On => "On",
            Self::Off => "Off",
        }
    }
}

type Pairs = Vec<(&'static str, Value)>;

fn text(s: &str) -> Value {
    Value::Text(s.into())
}

impl Quality {
    fn pairs(self) -> Pairs {
        let scale = |n| vec![("draw_resolution_scale_x", Value::Int(n)), ("draw_resolution_scale_y", Value::Int(n))];
        match self {
            Self::Automatic => vec![],
            // Also without what makes some pictures right at a high price, if a game is set to it.
            Self::Performance => [scale(1), vec![("readback_resolve", text("none")), ("occlusion_query", text("fast"))]].concat(),
            Self::High => scale(2),
            Self::Highest => scale(3),
        }
    }
}

impl Sharpening {
    fn pairs(self) -> Pairs {
        let of = |s| vec![("postprocess_scaling_and_sharpening", text(s))];
        match self {
            Self::Automatic => vec![],
            Self::Off => of("bilinear"),
            Self::Sharpen => of("cas"),
            Self::Upscale => of("fsr"),
        }
    }
}

impl Graphics {
    fn pairs(self) -> Pairs {
        match self {
            Self::Automatic => vec![],
            Self::DirectX => vec![("gpu", text("d3d12"))],
            Self::Vulkan => vec![("gpu", text("vulkan"))],
        }
    }
}

impl Vsync {
    /// Not Xenia's own `vsync`: that is the clock the game itself runs by, and many run too fast without.
    fn pairs(self) -> Pairs {
        let tear = match self {
            Self::Automatic => return vec![],
            Self::On => Value::Bool(false),
            Self::Off => Value::Bool(true),
        };
        ["d3d12_allow_variable_refresh_rate_and_tearing", "vulkan_allow_present_mode_immediate", "vulkan_allow_present_mode_fifo_relaxed"].map(|k| (k, tear.clone())).into()
    }
}

/// What the user wants for all games.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Every {
    /// Use what the wiki says.
    pub optimised: bool,
    pub quality: Quality,
    pub sharpening: Sharpening,
    pub vsync: Vsync,
    pub graphics: Graphics,
}

impl Default for Every {
    fn default() -> Self {
        Self { optimised: true, quality: Quality::default(), sharpening: Sharpening::default(), vsync: Vsync::default(), graphics: Graphics::default() }
    }
}

/// What the user wants for one game. What is `None` is the same as for all games.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Own {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub optimised: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<Quality>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sharpening: Option<Sharpening>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vsync: Option<Vsync>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub graphics: Option<Graphics>,
    /// One of the frame rates on its page: up to so many pictures a second, or 0 for as many as the PC can.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frames: Option<u32>,
    /// After it did not work: what is slower or less good, but more likely to run.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub safer: bool,
}

impl Own {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The frame rate that was chosen, if the page still has it.
    pub fn frames_of<'a>(&self, page: Option<&'a Page>) -> Option<&'a Frames> {
        let want = self.frames?;
        page?.frames.iter().find(|f| f.most.unwrap_or(0) == want)
    }
}

/// Where a setting comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum From {
    /// RX360 needs it.
    Need,
    /// The choices for all games.
    Every,
    Wiki,
    /// The choices for this game.
    Game,
    Safer,
}

impl fmt::Display for From {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Self::Need => "rx360",
            Self::Every => "all-games",
            Self::Wiki => "wiki",
            Self::Game => "this-game",
            Self::Safer => "safer",
        })
    }
}

/// What a game is started with.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub set: BTreeMap<String, (Value, From)>,
    pub skipped: Vec<(String, Value, From, Misfit)>,
}

impl Plan {
    fn put(&mut self, known: &Known, from: From, key: &str, value: &Value) {
        let page = matches!(from, From::Wiki | From::Safer | From::Game);
        match if page && PRIVATE.contains(&key) { Err(Misfit::Private) } else { known.fit(key, value) } {
            Ok(v) => {
                self.set.insert(key.into(), (v, from));
            }
            Err(why) => self.skipped.push((key.into(), value.clone(), from, why)),
        }
    }

    /// Something the game cannot be started without. Whether there is such an option.
    pub fn need(&mut self, known: &Known, key: &str, value: Value) -> bool {
        self.put(known, From::Need, key, &value);
        self.set.contains_key(key)
    }

    /// The options, each as one argument.
    pub fn args(&self) -> Vec<String> {
        self.set.iter().map(|(k, (v, _))| format!("--{k}={v}")).collect()
    }

    /// How many settings the wiki decided.
    pub fn from_wiki(&self) -> usize {
        self.set.values().filter(|v| v.1 == From::Wiki).count()
    }
}

/// Put everything together. `page` is what the wiki says about the game, if it has a page and it was read.
pub fn plan(known: &Known, every: &Every, page: Option<&Page>, own: &Own) -> Plan {
    let mut plan = Plan::default();
    let mut all = |from, pairs: Pairs| pairs.iter().for_each(|(k, v)| plan.put(known, from, k, v));
    all(From::Every, [every.quality.pairs(), every.sharpening.pairs(), every.vsync.pairs(), every.graphics.pairs()].concat());
    let used = page.filter(|_| own.optimised.unwrap_or(every.optimised));
    for l in used.iter().flat_map(|p| &p.good).flat_map(|g| &g.lines) {
        plan.put(known, From::Wiki, &l.key, &l.value);
    }
    let mut all = |from, pairs: Pairs| pairs.iter().for_each(|(k, v)| plan.put(known, from, k, v));
    all(From::Game, [own.quality.map_or(vec![], Quality::pairs), own.sharpening.map_or(vec![], Sharpening::pairs), own.vsync.map_or(vec![], Vsync::pairs), own.graphics.map_or(vec![], Graphics::pairs)].concat());
    if own.safer {
        let first = page.iter().flat_map(|p| &p.good).flat_map(|g| &g.lines).filter_map(|l| Some((l.key.clone(), l.other.clone()?)));
        for (k, v) in first.collect::<Vec<_>>() {
            plan.put(known, From::Safer, &k, &v);
        }
        for (k, v) in [Quality::Performance.pairs()[..2].to_vec(), Sharpening::Off.pairs()].concat() {
            plan.put(known, From::Safer, k, &v);
        }
    } else if let Some(f) = own.frames_of(page) {
        for l in &f.lines {
            plan.put(known, From::Game, &l.key, &l.value);
        }
    }
    plan
}

/// Whether there is anything safer than what a game is started with now.
pub fn can_be_safer(known: &Known, every: &Every, page: Option<&Page>, own: &Own) -> bool {
    let bare = |o: &Own| {
        let p = plan(known, every, page, o);
        // What is not set is the same as what Xenia does by itself.
        let quiet = |k: &str, v: &Value| matches!((k, v), ("draw_resolution_scale_x" | "draw_resolution_scale_y", Value::Int(1))) || k == "postprocess_scaling_and_sharpening" && *v == text("bilinear");
        p.set.into_iter().filter(|(k, v)| !quiet(k, &v.0)).map(|(k, v)| (k, v.0)).collect::<BTreeMap<_, _>>()
    };
    !own.safer && bare(own) != bare(&Own { safer: true, ..own.clone() })
}

/// Put arguments on one line, the way Windows programs take them apart again.
pub fn line(args: &[String]) -> String {
    let mut out = String::new();
    for a in args {
        if !out.is_empty() {
            out.push(' ');
        }
        if !a.is_empty() && !a.contains([' ', '\t', '"']) {
            out.push_str(a);
            continue;
        }
        out.push('"');
        let mut slashes = 0;
        for c in a.chars() {
            match c {
                '\\' => slashes += 1,
                '"' => {
                    // Those before a quote count double, and the quote needs one of its own.
                    out.push_str(&"\\".repeat(slashes + 1));
                    slashes = 0;
                }
                _ => slashes = 0,
            }
            out.push(c);
        }
        out.push_str(&"\\".repeat(slashes));
        out.push('"');
    }
    out
}

/// A setting in a configuration file of Xenia, which is TOML. Only what is on one line is understood,
/// and Xenia writes all that matter here like that.
pub fn in_file(file: &str, key: &str) -> Option<Value> {
    file.lines().find_map(|l| {
        let (k, v) = l.trim_start_matches('\u{feff}').split_once('=')?;
        if k.trim() != key {
            return None;
        }
        let v = v.trim_start();
        if v.starts_with("'''") || v.starts_with("\"\"\"") {
            return None;
        }
        if let Some(v) = v.strip_prefix('\'') {
            return Some(text(v.split_once('\'')?.0));
        }
        let Some(v) = v.strip_prefix('"') else {
            return Some(Value::plain(v.split(['#', ' ', '\t']).next()?)).filter(|v| *v != text(""));
        };
        let (mut out, mut chars) = (String::new(), v.chars());
        loop {
            match chars.next()? {
                '"' => return Some(Value::Text(out)),
                '\\' => {
                    let hex = |n: usize, chars: &mut std::str::Chars| char::from_u32(u32::from_str_radix(&chars.by_ref().take(n).collect::<String>(), 16).ok()?);
                    out.push(match chars.next()? {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        'u' => hex(4, &mut chars)?,
                        'U' => hex(8, &mut chars)?,
                        c => c,
                    });
                }
                c => out.push(c),
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xbox::wiki;

    fn show(p: &Plan) -> String {
        p.set.iter().map(|(k, (v, f))| format!("{k}={v}({f})")).collect::<Vec<_>>().join(" ")
    }
    fn page() -> Page {
        wiki::read(wiki::tests::PAGE)
    }

    #[test]
    fn values_are_what_they_look_like() {
        for (s, v) in [("true", Value::Bool(true)), ("-1", Value::Int(-1)), ("120", Value::Int(120)), ("1.5", Value::Float(1.5)), ("vulkan", text("vulkan")), ("nan", text("nan")), ("inf", text("inf")), ("0x10", text("0x10")), ("-", text("-"))] {
            assert_eq!(Value::plain(s), v, "{s}");
            assert_eq!(v.to_string(), s);
        }
        assert_eq!(Value::Float(2.0).to_string(), "2.0");
    }

    #[test]
    fn the_program_says_which_settings_it_has() {
        let k = Known::of(b"MZ\0\0vsync\0GPU\0Enable VSYNC.\0no_protect_zero\0protect_zero_too\0gpu\0\0draw_resolution_scale_x");
        assert_eq!(k.0.iter().map(String::as_str).collect::<Vec<_>>(), ["draw_resolution_scale_x", "gpu", "vsync"]);
        assert_eq!((k.len(), Known::of(b"").len()), (3, 0));
        // As in the real one: the first is there as an instruction, the other only in a sentence.
        let k = Known::of(b"MZ\0H\xC7C \x0F\0\0\0H\xB8log_fileH\x89C\x08@ in portable mode\0");
        assert!(k.has("log_file") && !k.has("portable"));
        assert_eq!(Known::built_in().len(), ALL.len(), "none is there twice");
    }

    #[test]
    fn a_value_has_to_be_of_the_right_kind() {
        let k = Known::built_in();
        assert_eq!(k.fit("vsync", &text("true")), Ok(Value::Bool(true)));
        assert_eq!(k.fit("framerate_limit", &text("60")), Ok(Value::Int(60)));
        assert_eq!(k.fit("time_scalar", &Value::Int(2)), Ok(Value::Float(2.0)));
        assert_eq!(k.fit("cl", &Value::Int(2)), Ok(text("2")));
        assert_eq!(k.fit("vsync", &Value::Int(1)), Err(Misfit::Value));
        assert_eq!(k.fit("framerate_limit", &text("fast")), Err(Misfit::Value));
        assert_eq!(k.fit("internal_display_resolution", &Value::Int(17)), Err(Misfit::Unknown));
        assert_eq!(Known::of(b"gpu\0").fit("vsync", &Value::Bool(true)), Err(Misfit::Unknown), "a Xenia without it");
    }

    #[test]
    fn nothing_is_said_when_nothing_was_chosen() {
        assert_eq!(plan(&Known::built_in(), &Every::default(), None, &Own::default()), Plan::default());
    }

    #[test]
    fn the_optimised_settings_are_on_from_the_start() {
        let p = plan(&Known::built_in(), &Every::default(), Some(&page()), &Own::default());
        assert_eq!(
            show(&p),
            "cl=-dvd -game portal(wiki) draw_resolution_scale_threshold=320(wiki) gpu=vulkan(wiki) occlusion_query=fast(wiki) protect_zero=false(wiki) time_scalar=1.5(wiki) \
             use_dedicated_xma_thread=false(wiki) xma_decoder=new(wiki)"
        );
        assert_eq!((p.from_wiki(), p.skipped.len()), (8, 0));
        let off = Every { optimised: false, ..Every::default() };
        assert_eq!(plan(&Known::built_in(), &off, Some(&page()), &Own::default()), Plan::default());
        assert_eq!(plan(&Known::built_in(), &off, Some(&page()), &Own { optimised: Some(true), ..Own::default() }), p, "only for this game");
        assert_eq!(plan(&Known::built_in(), &Every::default(), Some(&page()), &Own { optimised: Some(false), ..Own::default() }), Plan::default());
    }

    #[test]
    fn the_choice_for_a_game_wins_over_the_wiki_and_the_wiki_over_the_choice_for_all() {
        let every = Every { quality: Quality::Performance, graphics: Graphics::DirectX, sharpening: Sharpening::Upscale, vsync: Vsync::On, ..Every::default() };
        let page = wiki::read("### Recommended Settings\ngpu = \"vulkan\"\nreadback_resolve = \"full\"\n(Fixes all.)\n");
        let p = plan(&Known::built_in(), &every, Some(&page), &Own::default());
        assert_eq!(
            show(&p),
            "d3d12_allow_variable_refresh_rate_and_tearing=false(all-games) draw_resolution_scale_x=1(all-games) draw_resolution_scale_y=1(all-games) gpu=vulkan(wiki) occlusion_query=fast(all-games) \
             postprocess_scaling_and_sharpening=fsr(all-games) readback_resolve=full(wiki) vulkan_allow_present_mode_fifo_relaxed=false(all-games) vulkan_allow_present_mode_immediate=false(all-games)"
        );
        let own = Own { graphics: Some(Graphics::DirectX), quality: Some(Quality::High), ..Own::default() };
        let p = plan(&Known::built_in(), &every, Some(&page), &own);
        assert_eq!(p.set["gpu"], (text("d3d12"), From::Game));
        assert_eq!((&p.set["draw_resolution_scale_x"].0, &p.set["readback_resolve"].0), (&Value::Int(2), &text("full")));
        let fast = plan(&Known::built_in(), &every, Some(&page), &Own { quality: Some(Quality::Performance), ..Own::default() });
        assert_eq!(fast.set["readback_resolve"], (text("none"), From::Game));
    }

    #[test]
    fn what_this_xenia_does_not_have_is_left_out_and_said_so() {
        let known = Known::of(b"\0protect_zero\0gpu\0");
        let p = plan(&known, &Every { quality: Quality::High, ..Every::default() }, Some(&page()), &Own::default());
        assert_eq!(p.args(), ["--gpu=vulkan", "--protect_zero=false"]);
        assert_eq!(p.skipped[0], ("draw_resolution_scale_x".into(), Value::Int(2), From::Every, Misfit::Unknown));
        assert_eq!(p.skipped.len(), 8);
        let mut p = Plan::default();
        assert!(!p.need(&known, "fullscreen", Value::Bool(true)) && p.args().is_empty());
        assert!(p.need(&known, "gpu", text("any")));
    }

    #[test]
    fn a_page_cannot_reach_anything_but_the_game() {
        let all: String = PRIVATE.iter().map(|k| format!("{k} = {}\n(Fixes it.)\n", if known_as(k) == Text { "\"C:/x\"" } else if known_as(k) == Int { "1" } else { "true" })).collect();
        let page = wiki::read(&format!("### Recommended Settings\n{all}gpu = \"vulkan\"\n(Works.)\n"));
        let p = plan(&Known::built_in(), &Every::default(), Some(&page), &Own::default());
        assert_eq!(show(&p), "gpu=vulkan(wiki)");
        assert!(p.skipped.len() >= 8 && p.skipped.iter().all(|s| s.3 == Misfit::Private), "{:?}", p.skipped);
    }
    fn known_as(key: &str) -> Kind {
        ALL.iter().find(|a| a.0 == key).unwrap().1
    }

    #[test]
    fn a_frame_rate_is_only_used_when_it_was_chosen() {
        let with = |frames| plan(&Known::built_in(), &Every::default(), Some(&page()), &Own { frames, ..Own::default() });
        assert!(!with(None).set.contains_key("framerate_limit"));
        assert_eq!(with(Some(60)).set["framerate_limit"], (Value::Int(120), From::Game));
        assert_eq!((&with(Some(0)).set["vsync"].0, &with(Some(0)).set["framerate_limit"].0), (&Value::Bool(false), &Value::Int(0)));
        assert!(!with(Some(90)).set.contains_key("framerate_limit"), "not on the page any more");
    }

    #[test]
    fn safer_settings_are_more_careful_than_anything_else() {
        let (known, every) = (Known::built_in(), Every { quality: Quality::Highest, ..Every::default() });
        let own = Own { quality: Some(Quality::High), frames: Some(0), safer: true, ..Own::default() };
        let p = plan(&known, &every, Some(&page()), &own);
        assert_eq!(p.set["occlusion_query"], (text("strict"), From::Safer), "the second value on the page");
        assert_eq!(p.set["draw_resolution_scale_x"], (Value::Int(1), From::Safer));
        assert!(!p.set.contains_key("vsync"));
        assert!(can_be_safer(&known, &every, Some(&page()), &Own { safer: false, ..own.clone() }));
        assert!(!can_be_safer(&known, &every, Some(&page()), &own), "it is already");
        assert!(!can_be_safer(&known, &Every::default(), None, &Own::default()), "there is nothing to change");
        assert!(can_be_safer(&known, &Every { sharpening: Sharpening::Sharpen, ..Every::default() }, None, &Own::default()));
        assert!(can_be_safer(&known, &Every::default(), Some(&page()), &Own::default()));
    }

    #[test]
    fn choices_go_round_and_are_kept_by_name() {
        assert_eq!((Quality::Highest.next(false), Quality::Automatic.next(true)), (Quality::Automatic, Quality::Highest));
        let own = Own { graphics: Some(Graphics::Vulkan), frames: Some(60), ..Own::default() };
        let s = serde_json::to_string(&own).unwrap();
        assert_eq!(s, r#"{"graphics":"vulkan","frames":60}"#);
        assert_eq!(serde_json::from_str::<Own>(&s).unwrap(), own);
        assert_eq!(serde_json::to_string(&Own::default()).unwrap(), "{}");
        assert!(serde_json::from_str::<Every>("{}").unwrap().optimised);
    }

    #[test]
    fn arguments_come_out_the_way_they_went_in() {
        let v: Vec<String> = ["--cl=+g_fov 90", "--fullscreen=true", r"--storage_root=C:\My Games\", r#"--cl=say "hi" \"#, r"C:\Games\Halo 3.iso", r"D:\a\b.iso", ""].map(Into::into).into();
        assert_eq!(line(&v), r#""--cl=+g_fov 90" --fullscreen=true "--storage_root=C:\My Games\\" "--cl=say \"hi\" \\" "C:\Games\Halo 3.iso" D:\a\b.iso """#);
        assert_eq!(apart(&line(&v)), v);
    }

    /// The way `CommandLineToArgvW` does it, for all but the first.
    pub(crate) fn apart(s: &str) -> Vec<String> {
        let (mut out, mut cur, mut any, mut quoted, mut slashes) = (vec![], String::new(), false, false, 0);
        for c in s.chars().chain([' ']) {
            if c == '\\' {
                (slashes, any) = (slashes + 1, true);
                continue;
            }
            cur.push_str(&"\\".repeat(if c == '"' { slashes / 2 } else { slashes }));
            let odd = std::mem::take(&mut slashes) % 2 == 1;
            match c {
                '"' if odd => cur.push('"'),
                '"' => (quoted, any) = (!quoted, true),
                ' ' if !quoted => {
                    if std::mem::take(&mut any) {
                        out.push(std::mem::take(&mut cur));
                    }
                }
                c => {
                    cur.push(c);
                    any = true;
                }
            }
        }
        out
    }

    #[test]
    fn xenias_own_settings_can_be_read() {
        let f = r#"[Storage]
content_root = ""   # Root path
storage_root = 'D:\Xenia Data' # x
mount_cache = true	# yes
[Profiles]
logged_profile_slot_0_xuid = 'E030000012345678'
a = "C:\\x\u0041\"" # b
b = '''
c = '''
d =
scale=2#x
"#;
        assert_eq!(in_file(f, "content_root"), Some(text("")));
        assert_eq!(in_file(f, "storage_root"), Some(text(r"D:\Xenia Data")));
        assert_eq!(in_file(f, "mount_cache"), Some(Value::Bool(true)));
        assert_eq!(in_file(f, "logged_profile_slot_0_xuid"), Some(text("E030000012345678")));
        assert_eq!(in_file(f, "a"), Some(text("C:\\xA\"")));
        assert_eq!(in_file(f, "scale"), Some(Value::Int(2)));
        for k in ["b", "c", "d", "none", ""] {
            assert_eq!(in_file(f, k), None, "{k}");
        }
    }
}
