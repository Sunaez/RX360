//! The settings that suit each game, from the wiki of A1eNaz,
//! https://github.com/A1eNaz/Xenia-Game-Settings/wiki. RX360 does not contain them: each PC reads the
//! pages of the games it has, and says where they come from.
//!
//! The pages are written for people, who pick what they need. So not all of it is used by itself, only
//! what makes a game work or look right. What is a matter of taste is left to the user.
use super::config::Value;
use std::collections::BTreeMap;

pub const SITE: &str = "https://raw.githubusercontent.com/wiki/A1eNaz/Xenia-Game-Settings";
/// The part of a page that is read. Its table about playing online looks just the same.
const SECTION: &str = "Recommended Settings";

/// One setting on a page, the way it is written there.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub key: String,
    pub value: Value,
    /// "fast" or "strict"
    pub other: Option<Value>,
}

/// Settings that belong together, and what they are for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group {
    pub lines: Vec<Line>,
    pub why: String,
}

/// Why something on a page is not used by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Left {
    /// It changes how fast the game runs, which some games are not made for. See `Page::frames`.
    Frames,
    /// It picks one of the games on a disc, or a part of it.
    Choice,
    /// It is for playing online, which this Xenia does not do.
    Online,
    /// Whoever wrote it was not sure.
    Unsure,
    /// It slows the game down a lot.
    Heavy,
    /// It makes the game look worse, or is for the user to decide.
    Taste,
    /// It is there instead of something else on the page.
    Instead,
    /// It is for another Xenia.
    Other,
    /// There is something to be filled in.
    Blank,
    /// It is about keys that would get in the way here.
    Keys,
}

/// How fast a game may run, where the page has something to say about it.
#[derive(Clone, Debug, PartialEq)]
pub struct Frames {
    /// Up to so many a second. `None` is as many as the PC can.
    pub most: Option<u32>,
    pub lines: Vec<Line>,
    pub why: String,
}

/// What RX360 makes of a page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    /// What to use, in the order of the page.
    pub good: Vec<Group>,
    pub frames: Vec<Frames>,
    pub left: Vec<(Left, Group)>,
    /// The titles its patches are for, so most likely what it is about.
    pub ids: Vec<u32>,
}

fn setting(line: &str) -> Option<Line> {
    let (key, rest) = line.split_once('=')?;
    let key = key.trim();
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return None;
    }
    let rest = rest.trim().trim_end_matches("<br>").trim();
    let (value, rest) = one(rest)?;
    let other = rest.trim_start().strip_prefix("or ").and_then(|r| one(r.trim_start())).map(|o| o.0);
    Some(Line { key: key.into(), value, other })
}

/// The first value of a text, and what comes after it.
fn one(s: &str) -> Option<(Value, &str)> {
    if let Some(s) = s.strip_prefix('"') {
        let (v, rest) = s.split_once('"')?;
        return Some((Value::Text(v.into()), rest));
    }
    let (v, rest) = s.split_at(s.find(char::is_whitespace).unwrap_or(s.len()));
    (!v.is_empty()).then(|| (Value::plain(v), rest))
}

/// The settings on a page, in the groups they are in there.
fn groups(page: &str) -> Vec<Group> {
    let mut lines = page.lines().skip_while(|l| !(l.starts_with('#') && l.contains(SECTION)));
    lines.next();
    let (mut all, mut cur) = (vec![], Group::default());
    for l in lines.take_while(|l| !l.starts_with('#')) {
        let l = l.trim();
        match setting(l) {
            Some(s) => {
                // Two groups with no space between them.
                if !cur.why.is_empty() {
                    all.push(std::mem::take(&mut cur));
                }
                cur.lines.push(s);
            }
            None if l.is_empty() => {
                // Some leave a space between the settings and what they are for.
                if !cur.why.is_empty() {
                    all.push(std::mem::take(&mut cur));
                }
            }
            None if cur.lines.is_empty() => {}
            None => {
                let l = l.trim_end_matches("<br>").trim();
                let l = l.strip_prefix('(').and_then(|l| l.strip_suffix(')')).unwrap_or(l);
                if !cur.why.is_empty() {
                    cur.why.push(' ');
                }
                cur.why.push_str(l);
            }
        }
    }
    all.push(cur);
    all.retain(|g| !g.lines.is_empty());
    all
}

/// Whether to leave a group out, going by its words.
fn leave(g: &Group) -> Option<Left> {
    let why = g.why.to_lowercase();
    let says = |words: &[&str]| words.iter().any(|w| why.contains(w));
    let has = |keys: &[&str]| g.lines.iter().any(|l| keys.contains(&l.key.as_str()));
    let only = |keys: &[&str]| g.lines.iter().all(|l| keys.contains(&l.key.as_str()));
    Some(match () {
        _ if has(&["controller_hotkeys", "guide_button"]) => Left::Keys,
        _ if says(&["replace the x"]) => Left::Blank,
        _ if says(&["netplay", "online"]) => Left::Online,
        _ if says(&["at the cost of quality"]) || has(&["draw_resolution_scale_x", "draw_resolution_scale_y"]) => Left::Taste,
        _ if says(&["unlock", "uncap", "fps", "framerate limit"]) || only(&["vsync", "framerate_limit"]) => Left::Frames,
        _ if says(&["launches "]) => Left::Choice,
        _ if says(&["xenia master"]) => Left::Other,
        _ if says(&["alternative"]) => Left::Instead,
        _ if says(&["untested", "not tested", "yet to confirm"]) => Left::Unsure,
        _ if says(&["terrible", "heavy", "could use performance"]) => Left::Heavy,
        _ => return None,
    })
}

fn number(s: &str) -> Option<u32> {
    s.split(|c: char| !c.is_ascii_digit()).find(|n| !n.is_empty())?.parse().ok()
}

/// A way to run faster that the user can choose.
fn frames(g: &Group) -> Option<Frames> {
    let why = g.why.to_lowercase();
    let speed = g.lines.iter().all(|l| matches!(l.key.as_str(), "vsync" | "framerate_limit"));
    if !speed || !["unlock", "caps", "uncap"].iter().any(|w| why.contains(w)) {
        return None;
    }
    let limit = g.lines.iter().find(|l| l.key == "framerate_limit").map(|l| &l.value);
    let free = g.lines.iter().any(|l| l.key == "vsync" && l.value == Value::Bool(false)) && limit.is_none_or(|v| *v == Value::Int(0));
    // "Caps the FPS to 60" goes with a limit of 120: the screen of the console runs twice as fast then,
    // and most games draw a picture every second time.
    let most = if free { None } else { Some(why.split_once("caps").and_then(|w| number(w.1))?) };
    Some(Frames { most, lines: g.lines.clone(), why: g.why.clone() })
}

/// Read a page.
pub fn read(text: &str) -> Page {
    let mut out = Page::default();
    let mut taken: BTreeMap<String, Value> = BTreeMap::new();
    for g in groups(text) {
        if let Some(why) = leave(&g) {
            if let Some(f) = frames(&g).filter(|f| why == Left::Frames && !out.frames.iter().any(|o| o.most == f.most)) {
                out.frames.push(f);
            } else {
                out.left.push((why, g));
            }
            continue;
        }
        // What comes first counts. Settings of one group only make sense together.
        if g.lines.iter().any(|l| taken.get(&l.key).is_some_and(|v| *v != l.value)) {
            out.left.push((Left::Instead, g));
            continue;
        }
        taken.extend(g.lines.iter().map(|l| (l.key.clone(), l.value.clone())));
        out.good.push(g);
    }
    out.frames.sort_by_key(|f| f.most.unwrap_or(u32::MAX));
    for (i, _) in text.match_indices("/patches/") {
        let id = text.get(i + 9..i + 17).and_then(|s| u32::from_str_radix(s, 16).ok());
        out.ids.extend(id.filter(|i| !out.ids.contains(i)));
    }
    out
}

fn decode(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), vec![], 0);
    while i < b.len() {
        match (b[i], s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(c)) => {
                out.push(c);
                i += 3;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Every game on the wiki's first page: its title and the name of its page.
pub fn index(home: &str) -> Vec<(String, String)> {
    let one = |l: &str| {
        let l = l.strip_prefix("## ")?;
        // A picture comes first, in brackets of its own.
        let (_, l) = l.split_once(") [")?;
        let (title, link) = l.split_once("](")?;
        let page = link.split_once("/wiki/")?.1.trim_end().strip_suffix(')')?;
        Some((title.trim().to_string(), decode(page).replace(' ', "-")))
    };
    home.lines().filter_map(one).collect()
}

/// Where a page may be. The web site does not care how a name is written, but the plain files do.
pub fn places(title: &str, page: &str) -> Vec<String> {
    let mut v = vec![page.to_string()];
    let own = title.replace(' ', "-");
    if own != page {
        v.push(own);
    }
    v
}

/// The words of a title: no signs, no accents, and Roman numbers as figures.
pub(super) fn words(title: &str) -> Vec<String> {
    let mut s = String::new();
    for c in title.chars() {
        match c {
            '\'' | '’' | '‘' | '`' | '™' | '®' | '©' | '.' => {}
            '&' => s.push_str(" and "),
            c if c.is_ascii_alphanumeric() => s.push(c.to_ascii_lowercase()),
            c if c.is_alphabetic() => {
                let l = c.to_lowercase().next().unwrap_or(c);
                s.push(match l {
                    'à'..='å' => 'a',
                    'ç' => 'c',
                    'è'..='ë' => 'e',
                    'ì'..='ï' => 'i',
                    'ñ' => 'n',
                    'ò'..='ö' | 'ø' | 'ō' => 'o',
                    'ù'..='ü' | 'ū' => 'u',
                    l => l,
                });
            }
            _ => s.push(' '),
        }
    }
    const ROMAN: [(&str, &str); 10] = [("ii", "2"), ("iii", "3"), ("iv", "4"), ("vi", "6"), ("vii", "7"), ("viii", "8"), ("ix", "9"), ("xi", "11"), ("xii", "12"), ("xiii", "13")];
    s.split_whitespace().map(|w| ROMAN.iter().find(|r| r.0 == w).map_or(w, |r| r.1).to_string()).collect()
}

/// Letters and figures only, without the words that some lists leave out.
pub(super) fn tight(w: &[String]) -> String {
    w.iter().filter(|w| !matches!(w.as_str(), "the" | "a" | "and")).map(String::as_str).collect()
}

/// "GTA 4" is short for "Grand Theft Auto 4".
fn short_for(short: &[String], long: &[String]) -> bool {
    let Some((first, rest)) = short.split_first() else { return long.is_empty() };
    if long.first() == Some(first) && short_for(rest, &long[1..]) {
        return true;
    }
    let n = first.chars().count();
    n >= 2 && long.len() >= n && first.chars().zip(long).all(|(c, w)| w.starts_with(c)) && short_for(rest, &long[n..])
}

/// Words that only say which edition of a game it is.
fn edition(w: &[String]) -> bool {
    const SAY: [&str; 25] = [
        "game", "of", "the", "year", "edition", "goty", "complete", "campaign", "xbox", "360", "full", "version", "xbla", "digital", "deluxe", "ultimate", "special", "limited", "collectors",
        "platinum", "hits", "classics", "disc", "gold", "demo",
    ];
    w.iter().all(|w| SAY.contains(&w.as_str()))
}

/// How a page was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sure {
    /// It has the same name.
    Same,
    /// The name of one is short for that of the other.
    Short,
}

/// The page of a game that goes by any of these names.
pub fn find<'a>(index: &'a [(String, String)], names: &[&str]) -> Option<(&'a (String, String), Sure)> {
    let names: Vec<Vec<String>> = names.iter().map(|n| words(n)).filter(|w| !tight(w).is_empty()).collect();
    let pages: Vec<(Vec<String>, &(String, String))> = index.iter().map(|p| (words(&p.0), p)).collect();
    let by = |same: &dyn Fn(&[String], &[String]) -> bool| {
        let mut hits = pages.iter().filter(|(p, _)| names.iter().any(|n| same(n, p)));
        // If it could be either of two, it is neither.
        let first = hits.next()?;
        hits.all(|h| h.1.1 == first.1.1).then_some(first.1)
    };
    let same = |a: &[String], b: &[String]| tight(a) == tight(b);
    by(&same)
        .or_else(|| {
            by(&|n, p| {
                let (long, short) = if n.len() > p.len() { (n, p) } else { (p, n) };
                (1..=long.len()).any(|k| same(&long[..k], short) && edition(&long[k..]))
            })
        })
        .map(|p| (p, Sure::Same))
        .or_else(|| by(&|n, p| short_for(n, p) || short_for(p, n)).map(|p| (p, Sure::Short)))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The way the pages are written, with other words in it.
    pub(crate) const PAGE: &str = r#"<img align="right" src="https://example.org/x.png"><br>
# Description 📄<br>
**A game = a made-up one.**<br>
# Tools 🔧<br>
`PATCHES`<br>
[Base Version](https://github.com/xenia-canary/game-patches/blob/main/patches/4D5307E6%20-%20Some%20Game.patch.toml)<br>
[Alpha](https://github.com/xenia-canary/game-patches/blob/main/patches/4D53880C%20-%20Some%20Game%20Alpha.patch.toml)<br>
[Another](https://github.com/xenia-canary/game-patches/blob/main/patches/4D5307E6%20-%20Some%20Game%20(TU1).patch.toml)

# Local/Online Multiplayer 🎮
    Split-Screen?             ✅
    systemlink = "yes"

# Known issues ⚠️
None afaik

### Recommended Settings 🔧
    protect_zero = false
    (Stops the game from crashing.)

    occlusion_query = "fast" or "strict"
    (Fixes lens flares.)<br>

    use_dedicated_xma_thread = false
    xma_decoder = "new"
    (Fixes missing audio.)
    use_dedicated_xma_thread = false
    xma_decoder = "old"
    (Fixes other audio.)

    controller_hotkeys = true
    (Turn off Readback_Resolve with A + Guide Button.)

    framerate_limit = 120
    (Caps the FPS to 60.)

    vsync = false
    framerate_limit = 0
    (Unlocks FPS.)

    protect_zero = false
    (Stops the freezing on netplay builds.)

    draw_resolution_scale_threshold = 320 (400 if you use the 720p patch.)
    (Fixes striped lamps.)

    cl = "-dvd -game portal"
    (Boots the game.)

    +g_fov X

    gpu = vulkan
    time_scalar = 1.5
    (Fixes the ground.)

# Something else
    vsync = true
"#;

    fn text(s: &str) -> Value {
        Value::Text(s.into())
    }
    fn page(settings: &str) -> Page {
        read(&format!("### Recommended Settings 🔧\n{settings}"))
    }

    #[test]
    fn a_page_is_read_the_way_a_person_reads_it() {
        let p = read(PAGE);
        let good: Vec<(&str, Value)> = p.good.iter().flat_map(|g| &g.lines).map(|l| (l.key.as_str(), l.value.clone())).collect();
        assert_eq!(good, [
            ("protect_zero", Value::Bool(false)), ("occlusion_query", text("fast")), ("use_dedicated_xma_thread", Value::Bool(false)), ("xma_decoder", text("new")),
            ("draw_resolution_scale_threshold", Value::Int(320)), ("cl", text("-dvd -game portal")), ("gpu", text("vulkan")), ("time_scalar", Value::Float(1.5)),
        ]);
        assert_eq!((p.good[1].lines[0].other.clone(), p.good[1].why.as_str()), (Some(text("strict")), "Fixes lens flares."));
        assert_eq!(p.frames.iter().map(|f| f.most).collect::<Vec<_>>(), [Some(60), None]);
        assert_eq!(p.left.iter().map(|l| l.0).collect::<Vec<_>>(), [Left::Instead, Left::Keys, Left::Online]);
        assert_eq!(p.ids, [0x4D53_07E6, 0x4D53_880C]);
    }

    #[test]
    fn a_page_with_nothing_on_it_is_no_trouble() {
        for t in ["", "no section at all", "### Recommended Settings 🔧", "### Recommended Settings 🔧\nNone afaik", "404: Not Found", "\u{0}\u{1}= =\n=", "### Recommended Settings\n    x =\n    = 5\n    y = \"open"] {
            assert_eq!(read(t), Page::default(), "{t:?}");
        }
    }

    #[test]
    fn matters_of_taste_are_left_to_the_user() {
        for (settings, why, left) in [
            ("vsync = false\nframerate_limit = 0", "Unlocks FPS but speeds up the Cutscenes.", None),
            ("cl = \"+r_vsync 0\"", "Unlocks FPS + Back button changes FOV", Some(Left::Frames)),
            ("framerate_limit = 0", "Only required for Netplay when the game runs in slow motion.", Some(Left::Online)),
            ("framerate_limit = 120", "Fixes the slowmo in online.", Some(Left::Online)),
            ("cl = \"+r_fullbright 1\"", "Better performance at the cost of quality", Some(Left::Taste)),
            ("draw_resolution_scale_x = 2\ndraw_resolution_scale_y = 2", "makes artifacts less noticeable.", Some(Left::Taste)),
            ("launch_module = \"default_mp.xex\"", "Launches the Multiplayer", Some(Left::Choice)),
            ("scribble_heap = true", "Can be used as an alternative for performance.", Some(Left::Instead)),
            ("protect_zero = false", "Makes the game boot for Xenia Master.", Some(Left::Other)),
            ("xma_decoder = \"old\"", "Stops the audio from cutting. Untested", Some(Left::Unsure)),
            ("readback_resolve = \"full\"", "Fixes brightness but performance could be terrible.", Some(Left::Heavy)),
            ("cl = \"+g_fov X\"", "Replace the X with a number(s) to change FOV.", Some(Left::Blank)),
        ] {
            let p = page(&format!("{settings}\n({why})"));
            assert_eq!((p.good.len(), p.left.first().map(|l| l.0), p.frames.len()), (0, left, left.is_none() as usize), "{why}");
        }
        // What fixes something is used, even where it costs a little.
        for why in ["Fixes the textures at the cost of performance.", "Makes the game boot.", "Improves performance.", "Skips intro."] {
            assert_eq!(page(&format!("readback_resolve = \"full\"\n({why})")).good.len(), 1, "{why}");
        }
    }

    #[test]
    fn the_list_of_games_is_read_by_its_links() {
        let home = "### **`2 Games on the list.`**\n## ![](https://x/Pics/A%20(1).png) [Bloody Knights](https://github.com/A1eNaz/Xenia-Game-Settings/wiki/Blood-Knights)\n\
                    ## ![](https://x/y.png) [The Amazing Spider‐Man](https://github.com/A1eNaz/Xenia-Game-Settings/wiki/The-Amazing-Spider%E2%80%90Man)\n\
                    ## ![](https://x/y.png) [Hitman Blood Money](https://github.com/A1eNaz/Xenia-Game-Settings/wiki/HITMAN%20Blood%20Money)\n## Other\n";
        let v = index(home);
        assert_eq!(v, [("Bloody Knights".into(), "Blood-Knights".into()), ("The Amazing Spider‐Man".into(), "The-Amazing-Spider‐Man".into()), ("Hitman Blood Money".into(), "HITMAN-Blood-Money".into())]);
        assert_eq!(places(&v[2].0, &v[2].1), ["HITMAN-Blood-Money", "Hitman-Blood-Money"]);
        assert_eq!(places("Halo 3", "Halo-3"), ["Halo-3"]);
        assert_eq!(decode("100%-x%2"), "100%-x%2");
    }

    #[test]
    fn a_game_finds_its_page_by_name() {
        let index: Vec<(String, String)> = [
            "Halo 3", "Halo 3 ODST", "Grand Theft Auto IV", "Project Gotham Racing 3", "Project Gotham Racing 4", "Armored Core 4", "50 Cent Blood on the Sand", "Batman Arkham Asylum",
            "The Bluecoats North & South", "Viva Pinata Trouble in Paradise", "F.E.A.R. 2 Project Origin", "Call of Duty", "Fable II", "NBA 2K9", "Saw II Flesh & Blood",
        ]
        .map(|t| (t.to_string(), t.replace(' ', "-")))
        .into();
        let of = |n: &str| find(&index, &[n]).map(|p| p.0.0.as_str());
        for (name, page) in [
            ("HALO® 3", "Halo 3"), ("Halo 3: ODST Campaign Edition", "Halo 3 ODST"), ("GTA IV", "Grand Theft Auto IV"), ("PGR 3", "Project Gotham Racing 3"), ("ARMORED CORE4", "Armored Core 4"),
            ("50 Cent BotS", "50 Cent Blood on the Sand"), ("Batman: Arkham Asylum Game of the Year Edition", "Batman Arkham Asylum"), ("Bluecoats: North and South", "The Bluecoats North & South"),
            ("Viva Piñata TIP", "Viva Pinata Trouble in Paradise"), ("Fable 2", "Fable II"), ("SAW II Flesh  Blood", "Saw II Flesh & Blood"),
        ] {
            assert_eq!(of(name), Some(page), "{name}");
        }
        for name in ["Halo", "Halo 4", "Halo Wars", "Call of Duty 2", "Call of Duty Black Ops", "Project Gotham Racing", "PGR", "", "日本", "The", "NBA 2K10"] {
            assert_eq!(of(name), None, "{name}");
        }
        assert_eq!(find(&index, &["Bean", "Halo 3"]).unwrap().0.0, "Halo 3", "any of its names will do");
        assert_eq!((find(&index, &["halo 3"]).unwrap().1, find(&index, &["PGR 4"]).unwrap().1), (Sure::Same, Sure::Short));
    }

    /// Reads a copy of the whole wiki: RX360_WIKI=folder cargo test whole_wiki -- --ignored --nocapture
    #[test]
    #[ignore]
    fn the_whole_wiki_makes_sense() {
        let dir = std::path::PathBuf::from(std::env::var("RX360_WIKI").expect("RX360_WIKI"));
        let list = index(&std::fs::read_to_string(dir.join("Home.md")).unwrap());
        let known = super::super::config::Known::built_in();
        let (mut used, mut left, mut unknown, mut odd) = (BTreeMap::new(), BTreeMap::new(), BTreeMap::new(), vec![]);
        let (mut with, mut frames, mut safer) = (0, 0, 0);
        for (title, page) in &list {
            let Some(text) = places(title, page).iter().find_map(|p| std::fs::read_to_string(dir.join(format!("{p}.md"))).ok()) else { panic!("no page for {title}") };
            let p = read(&text);
            with += !p.good.is_empty() as usize;
            frames += !p.frames.is_empty() as usize;
            safer += p.good.iter().flat_map(|g| &g.lines).any(|l| l.other.is_some()) as usize;
            for l in p.good.iter().flat_map(|g| &g.lines) {
                *used.entry(l.key.clone()).or_insert(0) += 1;
                if known.fit(&l.key, &l.value).is_err() {
                    *unknown.entry(format!("{} = {}", l.key, l.value)).or_insert(0) += 1;
                }
            }
            for (why, g) in &p.left {
                *left.entry(*why).or_insert(0) += 1;
                if matches!(why, Left::Instead | Left::Unsure | Left::Heavy | Left::Taste | Left::Other) {
                    odd.push(format!("{why:?} | {title} | {} | {}", g.lines.iter().map(|l| format!("{}={}", l.key, l.value)).collect::<Vec<_>>().join(", "), g.why));
                }
            }
        }
        println!("{} pages, {with} with settings that are used, {frames} with frame rates, {safer} with something safer\nleft out: {left:?}\nnot in this Xenia: {unknown:#?}\n{}", list.len(), odd.join("\n"));
        assert!(list.len() > 600 && with > 500);
        assert!(!used.contains_key("controller_hotkeys") && !used.contains_key("vsync"));
    }
}
