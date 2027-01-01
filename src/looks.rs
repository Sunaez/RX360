//! What the dashboard can look like: backgrounds, colours, patterns, and whole themes, including the user's own.
use crate::state::{Settings, TileStyle};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub type Rgb = [u8; 3];

pub const ACCENTS: [(&str, Rgb); 24] = [
    ("Green", [2, 141, 2]),
    ("Lime", [92, 140, 10]),
    ("Mint", [16, 138, 102]),
    ("Teal", [0, 128, 128]),
    ("Sky", [24, 128, 196]),
    ("Blue", [0, 114, 198]),
    ("Navy", [22, 44, 110]),
    ("Indigo", [66, 60, 170]),
    ("Purple", [104, 33, 122]),
    ("Violet", [140, 60, 190]),
    ("Magenta", [184, 20, 136]),
    ("Pink", [200, 40, 120]),
    ("Rose", [206, 62, 92]),
    ("Red", [178, 29, 34]),
    ("Crimson", [134, 10, 38]),
    ("Orange", [210, 95, 10]),
    ("Amber", [186, 108, 0]),
    ("Gold", [176, 132, 16]),
    ("Olive", [100, 104, 30]),
    ("Brown", [110, 70, 40]),
    ("Steel", [74, 104, 130]),
    ("Silver", [118, 126, 132]),
    ("Graphite", [70, 76, 80]),
    ("Black", [24, 26, 28]),
];

/// Background colours from the top, a little below the middle, and the bottom.
pub const THEMES: [(&str, [Rgb; 3]); 36] = [
    ("Silver", [[60, 65, 67], [102, 107, 109], [199, 201, 200]]),
    ("Slate", [[30, 38, 46], [66, 80, 92], [150, 166, 176]]),
    ("Storm", [[16, 20, 28], [50, 60, 78], [122, 134, 152]]),
    ("Midnight", [[10, 12, 16], [22, 26, 34], [48, 56, 70]]),
    ("Carbon", [[18, 18, 20], [38, 39, 42], [74, 76, 80]]),
    ("Black", [[0, 0, 0], [8, 8, 8], [22, 22, 22]]),
    ("Aero", [[4, 32, 58], [8, 104, 132], [104, 184, 110]]),
    ("Meadow", [[18, 92, 176], [116, 186, 224], [74, 150, 38]]),
    ("Sky", [[14, 78, 160], [62, 146, 212], [134, 190, 226]]),
    ("Aqua", [[0, 52, 100], [0, 128, 178], [78, 184, 196]]),
    ("Dew", [[6, 56, 54], [20, 138, 112], [126, 196, 148]]),
    ("Spring", [[34, 84, 10], [104, 158, 26], [158, 192, 78]]),
    ("Emerald", [[4, 20, 6], [14, 74, 16], [120, 190, 60]]),
    ("Forest", [[10, 34, 20], [24, 70, 42], [118, 160, 112]]),
    ("Moss", [[26, 30, 14], [72, 82, 34], [164, 170, 96]]),
    ("Aurora", [[6, 22, 38], [10, 92, 98], [112, 214, 148]]),
    ("Lagoon", [[4, 40, 44], [8, 104, 110], [130, 208, 196]]),
    ("Ice", [[16, 36, 56], [52, 110, 150], [170, 216, 236]]),
    ("Arctic", [[28, 58, 84], [86, 136, 168], [206, 226, 236]]),
    ("Ocean", [[6, 28, 54], [14, 62, 104], [84, 146, 186]]),
    ("Royal", [[10, 12, 52], [32, 44, 132], [118, 140, 222]]),
    ("Violet", [[28, 14, 48], [70, 36, 104], [160, 120, 190]]),
    ("Neon", [[10, 4, 30], [64, 12, 112], [222, 40, 168]]),
    ("Twilight", [[8, 10, 34], [44, 38, 92], [196, 120, 150]]),
    ("Dusk", [[24, 28, 52], [92, 60, 98], [226, 150, 120]]),
    ("Lavender", [[48, 36, 92], [112, 96, 172], [176, 154, 212]]),
    ("Peony", [[88, 20, 60], [194, 74, 122], [232, 158, 182]]),
    ("Sakura", [[66, 28, 50], [158, 74, 110], [244, 178, 196]]),
    ("Wine", [[32, 4, 16], [92, 14, 42], [184, 84, 102]]),
    ("Ember", [[42, 10, 12], [104, 28, 24], [206, 112, 62]]),
    ("Sunset", [[48, 16, 62], [178, 54, 76], [250, 164, 84]]),
    ("Daybreak", [[36, 84, 150], [150, 152, 184], [234, 160, 94]]),
    ("Sunflower", [[112, 58, 6], [204, 130, 18], [228, 176, 66]]),
    ("Copper", [[38, 20, 12], [122, 64, 34], [216, 146, 92]]),
    ("Coffee", [[26, 16, 10], [74, 48, 32], [176, 138, 100]]),
    ("Sand", [[70, 54, 34], [150, 118, 76], [226, 202, 158]]),
];

macro_rules! choices {
    ($(#[$m:meta])* $name:ident { $first:ident = $first_name:literal, $($v:ident = $n:literal),* $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { #[default] $first, $($v),* }
        impl $name {
            pub const ALL: &[Self] = &[Self::$first, $(Self::$v),*];
            // The date is shown as an example instead.
            #[allow(dead_code)]
            pub fn name(self) -> &'static str {
                match self { Self::$first => $first_name, $(Self::$v => $n),* }
            }
        }
    };
}
choices!(
    /// Drawn over the colours of the background by the graphics card.
    Pattern { None = "None", Dots = "Dots", Stripes = "Stripes", Squares = "Squares", Rings = "Rings", Waves = "Waves", Hexagons = "Hexagons", Bubbles = "Bubbles", Bokeh = "Soft lights", Ribbons = "Light ribbons", Hills = "Hills and clouds", Flowers = "Flowers", Leaves = "Leaves" }
);
choices!(Corners { Square = "Square", Soft = "Soft", Round = "Round" });
choices!(
    /// How the tile or cover that is selected stands out.
    Selected { Grow = "Grows", Frame = "Frame", Both = "Grows, with a frame" }
);
choices!(Names { Always = "Always", Selected = "When selected", Never = "Never" });
choices!(
    /// Whose names the buttons at the bottom go by.
    Buttons { Xbox = "Xbox", Playstation = "PlayStation", Nintendo = "Nintendo" }
);
choices!(
    /// Light or dark, as Windows shows apps, or always one of them.
    GuideColours { System = "As in Windows", Light = "Light", Dark = "Dark" }
);
choices!(
    /// Games go on listening to the controllers behind the Guide and the dashboard, unless they stand still.
    Pause { Xbox = "Xbox 360 games", All = "All games", Off = "Off" }
);
choices!(Motion { Full = "Full", Fast = "Fast", Off = "Off" });
choices!(DateStyle { Short = "Short", Long = "Long", Numbers = "Numbers", Off = "Off" });
choices!(
    /// Where websites open. One in a window of its own can be closed without touching other tabs.
    Sites { Window = "In their own window", Browser = "In a browser tab" }
);

impl Pattern {
    /// How strongly it covers the background, at the top and at the bottom.
    pub fn strength(self) -> (f32, f32) {
        match self {
            // These have light and shade of their own.
            Pattern::Bubbles => (0.30, 0.46),
            Pattern::Bokeh => (0.26, 0.40),
            Pattern::Ribbons | Pattern::Hills => (0.50, 0.42),
            Pattern::Flowers => (0.16, 0.42),
            Pattern::Leaves => (0.14, 0.36),
            _ => (0.05, 0.13),
        }
    }
}

impl Corners {
    pub fn radius(self) -> f64 {
        match self {
            Corners::Square => 0.0,
            Corners::Soft => 8.0,
            Corners::Round => 20.0,
        }
    }
}

/// A whole theme. The user's own are files with these in them, and may leave any of them out.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub name: String,
    pub background: String,
    pub own_background: Rgb,
    pub pattern: Pattern,
    pub accent: Rgb,
    pub tile_style: TileStyle,
    pub corners: Corners,
    /// Of the tiles, in percent.
    pub opacity: u8,
    pub gap: u8,
    pub selected: Selected,
    pub brand_colours: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            name: "Original".into(),
            background: "silver".into(),
            own_background: [34, 72, 112],
            pattern: Pattern::None,
            accent: ACCENTS[0].1,
            tile_style: TileStyle::Gradient,
            corners: Corners::Square,
            opacity: 100,
            gap: 0,
            selected: Selected::Both,
            brand_colours: true,
        }
    }
}

/// The themes that come with the launcher.
pub fn built_in() -> Vec<Look> {
    use {Corners::*, Pattern as P, TileStyle::*};
    let look = |name: &str, background: &str, accent: &str, tile_style, corners, gap, pattern| Look {
        name: name.into(),
        background: background.to_lowercase(),
        accent: ACCENTS.iter().find(|a| a.0 == accent).expect("a known colour").1,
        tile_style,
        corners,
        gap,
        pattern,
        ..Default::default()
    };
    let one_colour = |l: Look| Look { brand_colours: false, ..l };
    vec![
        Look::default(),
        look("Metro", "Silver", "Green", Flat, Square, 3, P::None),
        look("Metro Aero", "Sky", "Blue", Gloss, Square, 3, P::Ribbons),
        look("Frutiger Aero", "Meadow", "Lime", Gloss, Round, 6, P::Hills),
        look("Aero Glass", "Aero", "Teal", Glass, Round, 0, P::Ribbons),
        look("Aqua", "Aqua", "Sky", Gloss, Round, 6, P::Bubbles),
        look("Dewdrops", "Dew", "Mint", Glass, Round, 0, P::Bubbles),
        look("City Lights", "Twilight", "Purple", Gloss, Soft, 3, P::Bokeh),
        look("Daybreak", "Daybreak", "Orange", Glass, Round, 0, P::Bokeh),
        look("Fresh Leaves", "Spring", "Green", Gloss, Round, 6, P::Leaves),
        look("Wildflowers", "Meadow", "Violet", Gloss, Soft, 6, P::Flowers),
        look("Peony Garden", "Peony", "Rose", Gloss, Round, 6, P::Flowers),
        look("Lavender Fields", "Lavender", "Violet", Gradient, Soft, 3, P::Hills),
        look("Sunflower", "Sunflower", "Amber", Gradient, Round, 6, P::Flowers),
        look("Rainforest", "Forest", "Mint", Glass, Round, 0, P::Leaves),
        look("First Generation", "Emerald", "Lime", Gradient, Soft, 3, P::Rings),
        one_colour(look("Blackout", "Black", "Green", Flat, Square, 0, P::None)),
        look("Next Generation", "Carbon", "Green", Gradient, Soft, 6, P::None),
        look("Liquid Glass", "Ocean", "Blue", Glass, Round, 0, P::None),
        look("Northern Lights", "Aurora", "Mint", Glass, Round, 0, P::Waves),
        look("Vapour", "Neon", "Magenta", Glass, Round, 0, P::Squares),
        look("Deep Sea", "Lagoon", "Navy", Gradient, Soft, 3, P::Waves),
        look("Arctic", "Arctic", "Sky", Flat, Soft, 3, P::Hexagons),
        look("Royal", "Royal", "Indigo", Gradient, Square, 0, P::Dots),
        look("Racing", "Carbon", "Red", Flat, Square, 3, P::Stripes),
        one_colour(look("Trophy", "Black", "Gold", Gradient, Soft, 3, P::Hexagons)),
        look("Sunset Drive", "Sunset", "Purple", Gradient, Round, 6, P::Stripes),
        look("Cherry Blossom", "Sakura", "Rose", Flat, Round, 6, P::Dots),
        look("Arcade", "Midnight", "Orange", Flat, Square, 6, P::Squares),
        look("Woodland", "Forest", "Olive", Gradient, Soft, 3, P::None),
        one_colour(look("Coffee House", "Coffee", "Brown", Flat, Soft, 6, P::None)),
        look("Desert", "Sand", "Amber", Gradient, Square, 3, P::Waves),
        look("Red Velvet", "Wine", "Crimson", Gradient, Round, 3, P::None),
        one_colour(look("Graphite", "Storm", "Graphite", Flat, Soft, 3, P::Dots)),
        look("Candy", "Twilight", "Pink", Gradient, Round, 6, P::Dots),
    ]
}

impl Look {
    pub fn of(s: &Settings) -> Self {
        Self {
            name: String::new(),
            background: if s.background.is_empty() { "silver".into() } else { s.background.clone() },
            own_background: s.own_background,
            pattern: s.pattern,
            accent: s.accent,
            tile_style: s.tile_style,
            corners: s.corners,
            opacity: s.opacity,
            gap: s.gap,
            selected: s.selected,
            brand_colours: s.brand_colours,
        }
    }

    pub fn put_on(&self, s: &mut Settings) {
        let l = self.clone();
        (s.background, s.own_background, s.pattern, s.accent, s.tile_style) = (l.background, l.own_background, l.pattern, l.accent, l.tile_style);
        (s.corners, s.opacity, s.gap, s.selected) = (l.corners, l.opacity.clamp(30, 100), l.gap.min(8), l.selected);
        s.brand_colours = l.brand_colours;
    }

    /// Whether two look the same, whatever they are called.
    pub fn same(&self, b: &Self) -> bool {
        let plain = |l: &Self| Self { name: String::new(), own_background: if l.background == "own" { l.own_background } else { [0; 3] }, ..l.clone() };
        plain(self) == plain(b)
    }
}

/// The user's own themes: `themes\*.json`.
pub fn own(dir: &Path) -> Vec<Look> {
    let mut files: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    files.sort();
    let one = |p: std::path::PathBuf| {
        let name = p.file_stem()?.to_string_lossy().into_owned();
        let small = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) && p.metadata().is_ok_and(|m| m.len() < 100_000);
        let mut l: Look = serde_json::from_str(&small.then(|| std::fs::read_to_string(&p).ok()).flatten()?).ok()?;
        l.name = name;
        Some(l)
    };
    files.into_iter().filter_map(one).collect()
}

/// Explains the folder to whoever opens it.
pub fn explain(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(
        dir.join("How to share a theme.txt"),
        "Themes of your own for RX360\r\n\r\nSettings > Personalise > Save as my theme puts a file in this folder.\r\nGive that file to someone else to share it: once it is in this folder on\r\ntheir PC, it is under Settings > Personalise > Theme. The name of the file\r\nis the name of the theme.\r\n\r\nThe files are plain text, and may leave out whatever is to be as usual.\r\nColours are three numbers from 0 to 255: red, green and blue.\r\n",
    )
}

/// Keep a look as a theme.
pub fn save(dir: &Path, l: &Look) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    crate::library::save(&dir.join(format!("{}.json", file_name(&l.name))), l)
}

/// A name that can be a file's: without anything Windows does not allow in one.
pub fn file_name(name: &str) -> String {
    let n: String = name.chars().filter(|c| !c.is_control() && !r#"\/:*?"<>|"#.contains(*c)).take(60).collect();
    let n = n.trim().trim_end_matches('.').to_string();
    let kept = ["con", "prn", "aux", "nul"].contains(&n.to_lowercase().as_str()) || ["com", "lpt"].iter().any(|k| n.to_lowercase().strip_prefix(k).is_some_and(|r| r.len() == 1));
    if n.is_empty() || kept { format!("My {n}").trim().into() } else { n }
}

/// A colour typed as six digits, as on websites.
pub fn from_hex(s: &str) -> Option<Rgb> {
    let s = s.trim().trim_start_matches('#');
    let n = u32::from_str_radix(s, 16).ok().filter(|_| s.len() == 6 && s.is_ascii())?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

pub fn to_hex([r, g, b]: Rgb) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// A whole background made from one colour.
pub fn shades(c: Rgb) -> [Rgb; 3] {
    let dark = c.map(|v| (v as f32 * 0.42) as u8);
    let light = c.map(|v| (v as f32 + (255.0 - v as f32) * 0.45) as u8);
    [dark, c, light]
}

/// How bright a colour is to the eye, from 0 to 1.
pub fn brightness(c: Rgb) -> f32 {
    let f = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
}

/// The colour, made dark enough for white letters to stand out against it by this much.
pub fn under_white(mut c: Rgb, ratio: f32) -> Rgb {
    while 1.05 / (brightness(c) + 0.05) < ratio {
        c = c.map(|v| (v as f32 * 0.94) as u8);
    }
    c
}

/// How far a colour is on its way to another, from 0 to 1.
pub fn between(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}

/// How well one colour can be told from another: 1 is not at all. Small writing should have 4.5.
pub fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (a, b) = (brightness(a) + 0.05, brightness(b) + 0.05);
    a.max(b) / a.min(b)
}

/// How dark a background has to be made, from 0 to 1, for white writing of this opacity to be easy to read on it.
pub fn shade_under(back: Rgb, alpha: f32) -> f32 {
    let reads = |k: f32| {
        let dark = between(back, [0; 3], k);
        contrast(between(dark, [255; 3], alpha), dark) >= 4.8
    };
    (0..80).map(|k| k as f32 / 100.0).find(|k| reads(*k)).unwrap_or(0.8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn white_writing_can_be_read_on_every_background() {
        let all = THEMES.iter().flat_map(|t| t.1).chain([[0; 3], [255; 3], [255, 255, 0], [0, 255, 0]]);
        for back in all {
            for alpha in [1.0, 0.7] {
                let dark = between(back, [0; 3], shade_under(back, alpha));
                assert!(contrast(between(dark, [255; 3], alpha), dark) >= 4.5, "{back:?} at {alpha}");
            }
        }
        assert_eq!(shade_under([22, 26, 34], 1.0), 0.0, "what is dark already stays as it is");
        assert!((contrast([0; 3], [255; 3]) - 21.0).abs() < 0.01);
    }

    #[test]
    fn themes_are_all_different_and_can_be_read() {
        let all = built_in();
        for (i, a) in all.iter().enumerate() {
            assert!(THEMES.iter().any(|t| t.0.to_lowercase() == a.background), "{}", a.name);
            assert!(!all[..i].iter().any(|b| b.name == a.name || b.same(a)), "{}", a.name);
            assert!(1.05 / (brightness(a.accent) + 0.05) > 2.8, "white letters on {}", a.name);
        }
        for a in ACCENTS {
            assert_eq!(under_white(a.1, 2.8), a.1, "{} is dark enough for white letters", a.0);
        }
    }

    #[test]
    fn every_pattern_and_tile_style_has_a_theme_that_shows_it() {
        let all = built_in();
        for p in Pattern::ALL {
            assert!(all.iter().any(|l| l.pattern == *p), "{}", p.name());
            let (top, bottom) = p.strength();
            assert!(top > 0.0 && bottom > 0.0 && top.max(bottom) <= 0.5, "{} leaves the writing on it readable", p.name());
        }
        for t in [TileStyle::Gradient, TileStyle::Flat, TileStyle::Glass, TileStyle::Gloss] {
            assert!(all.iter().any(|l| l.tile_style == t));
        }
        // The shader knows them by their number.
        assert_eq!(Pattern::ALL.iter().position(|p| *p == Pattern::Bubbles), Some(7));
        assert_eq!(Pattern::ALL.iter().position(|p| *p == Pattern::Leaves), Some(12));
    }

    #[test]
    fn a_look_is_put_on_whole() {
        let mut s = Settings::default();
        for l in built_in() {
            l.put_on(&mut s);
            assert!(Look::of(&s).same(&l), "{}", l.name);
        }
    }

    #[test]
    fn colours_are_typed_like_on_websites() {
        assert_eq!([from_hex("#1080ff"), from_hex(" 1080FF "), from_hex("108"), from_hex("zzzzzz"), from_hex("")], [Some([16, 128, 255]), Some([16, 128, 255]), None, None, None]);
        assert_eq!(to_hex([16, 128, 255]), "#1080FF");
        assert!(1.05 / (brightness(under_white([255, 255, 0], 4.5)) + 0.05) >= 4.5);
    }

    #[test]
    fn a_theme_is_a_file_that_can_be_shared() {
        let dir = std::env::temp_dir().join(format!("rx360-looks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Mine.json"), r#"{"background":"ocean","accent":[1,2,3],"corners":"round"}"#).unwrap();
        std::fs::write(dir.join("Broken.json"), "{").unwrap();
        std::fs::write(dir.join("notes.txt"), "{}").unwrap();
        let v = own(&dir);
        assert_eq!((v.len(), v[0].name.as_str(), v[0].corners, v[0].opacity), (1, "Mine", Corners::Round, 100), "what it leaves out is as usual");
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!([file_name("a/b: c?"), file_name("..\\.."), file_name("con"), file_name("  ")], ["ab c", "My", "My con", "My"]);
    }
}
