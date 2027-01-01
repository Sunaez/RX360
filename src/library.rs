//! The games on this PC: Steam's from its own files, and the user's. No network access.
use crate::state::Profile;
use crate::t;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    Steam,
    /// Added by the user, in `games.json` or `apps.json`.
    #[default]
    Own,
    /// Installed on this PC.
    Desktop,
    /// From the Microsoft Store.
    Store,
    /// A website with a tile on the dashboard.
    Web,
    /// An Xbox 360 game, for Xenia.
    Xbox,
    /// A PS2 game, for PCSX2.
    Ps2,
    /// A PS3 game, for RPCS3.
    Ps3,
    Epic,
    Gog,
    /// From the EA app.
    Ea,
}

impl Source {
    /// A file that another program plays. Programs that happen to be beside it are not it.
    pub fn emulated(self) -> bool {
        matches!(self, Self::Xbox | Self::Ps2 | Self::Ps3)
    }

    /// Whether all that is known of where a game is, is its folder.
    pub fn by_folder(self) -> bool {
        matches!(self, Self::Steam | Self::Epic | Self::Gog | Self::Ea)
    }
}

/// What Steam's store says about a game.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Info {
    pub genres: Vec<String>,
    pub by: String,
    pub year: Option<i64>,
    pub about: String,
}

/// A game or an app.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Game {
    pub title: String,
    /// URI (steam://...) or a path to an executable.
    pub target: String,
    #[serde(default)]
    pub args: String,
    #[serde(default)]
    pub cover: Option<PathBuf>,
    #[serde(default)]
    pub wide: Option<PathBuf>,
    /// The picture behind the details screen.
    #[serde(default)]
    pub hero: Option<PathBuf>,
    /// A file, or `logo:name`.
    #[serde(default)]
    pub icon: Option<PathBuf>,
    /// Unix seconds; 0 when never opened, or no longer to be remembered.
    #[serde(default)]
    pub last_played: u64,
    /// The same, as Steam has it.
    #[serde(skip)]
    pub played: u64,
    #[serde(skip)]
    pub source: Source,
    /// The program itself, or the folder it is in for games from Steam and other stores.
    #[serde(skip)]
    pub place: Option<PathBuf>,
    /// For those from other stores the program as well, if known.
    #[serde(skip)]
    pub program: Option<PathBuf>,
    #[serde(skip)]
    pub info: Option<Arc<Info>>,
    /// For Xbox 360 games, the number their pictures are kept under online.
    #[serde(skip)]
    pub x360db: u32,
}

/// Another app in place of a tile's own.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Swap {
    pub label: String,
    pub target: String,
    pub args: String,
    pub icon: Option<PathBuf>,
}

/// `library.json`: what the user did with games and apps, by target.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Book {
    pub pins: Vec<String>,
    pub hidden: Vec<String>,
    /// When each was last opened from here, in Unix seconds.
    pub opened: BTreeMap<String, u64>,
    /// When each was taken out of what was opened recently.
    pub cleared: BTreeMap<String, u64>,
    /// Tiles showing another app, by tile id.
    pub tiles: BTreeMap<String, Swap>,
    /// The tile that was used last in the sections where that one is large, by section.
    pub large: BTreeMap<String, String>,
}

pub fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Quoted tokens on one VDF line, with \\ and \" unescaped.
fn tokens(line: &str) -> Vec<String> {
    let (mut out, mut cur) = (vec![], None::<String>);
    let mut it = line.chars();
    while let Some(c) = it.next() {
        match (&mut cur, c) {
            (Some(s), '\\') => s.extend(it.next()),
            (Some(_), '"') => out.extend(cur.take()),
            (Some(s), c) => s.push(c),
            (None, '"') => cur = Some(String::new()),
            _ => {}
        }
    }
    out
}

fn value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let mut t = tokens(l).into_iter();
        (t.next()?.eq_ignore_ascii_case(key)).then(|| t.next()).flatten()
    })
}

/// The account that used Steam last, from `loginusers.vdf`.
pub fn last_user(text: &str) -> Option<u64> {
    let (mut id, mut first) = (None, None);
    for l in text.lines() {
        match &tokens(l)[..] {
            [one] => id = one.parse().ok().or(id),
            [k, v] if k.eq_ignore_ascii_case("MostRecent") && v == "1" => return id,
            _ => {}
        }
        first = first.or(id);
    }
    first
}

/// The name and picture of an account, as Steam keeps them on this PC.
pub fn steam_profile(steam: &Path, user: u64) -> Profile {
    let (id, mut here) = (user.to_string(), false);
    let mut name = String::new();
    for l in fs::read_to_string(steam.join("config/loginusers.vdf")).unwrap_or_default().lines() {
        match &tokens(l)[..] {
            [one] => here = *one == id,
            [k, v] if here && k.eq_ignore_ascii_case("PersonaName") => name = v.clone(),
            _ => {}
        }
    }
    let picture = Some(steam.join(format!("config/avatarcache/{id}.png"))).filter(|p| p.is_file());
    Profile { name, picture }
}

/// Everyone who has signed in to Steam on this PC and is still on its list.
pub fn steam_accounts(steam: &Path) -> Vec<crate::accounts::Account> {
    let text = fs::read_to_string(steam.join("config/loginusers.vdf")).unwrap_or_default();
    let ids = text.lines().filter_map(|l| if let [one] = &tokens(l)[..] { one.parse().ok() } else { None });
    ids.filter(|id| *id != 0).map(|id| crate::accounts::Account { id, profile: steam_profile(steam, id) }).collect()
}

fn library_roots(steam: &Path) -> Vec<PathBuf> {
    let mut roots = vec![steam.to_path_buf()];
    if let Ok(text) = fs::read_to_string(steam.join("steamapps/libraryfolders.vdf")) {
        for l in text.lines() {
            let t = tokens(l);
            if t.len() == 2 && t[0].eq_ignore_ascii_case("path") {
                roots.push(PathBuf::from(&t[1]));
            }
        }
    }
    // The main folder is normally listed again, often with different case or slashes.
    let mut seen = vec![];
    roots.retain(|r| match fs::canonicalize(r) {
        Ok(c) if !seen.contains(&c) => {
            seen.push(c);
            true
        }
        _ => false,
    });
    roots
}

/// Steam has used flat, per-app and hashed per-app layouts for its artwork cache.
fn artwork(cache: &Path, id: &str, name: &str) -> Option<PathBuf> {
    let flat = cache.join(format!("{id}_{name}"));
    if flat.is_file() {
        return Some(flat);
    }
    let dir = cache.join(id);
    let direct = dir.join(name);
    if direct.is_file() {
        return Some(direct);
    }
    fs::read_dir(dir).ok()?.flatten().map(|e| e.path().join(name)).find(|p| p.is_file())
}

fn is_tool(name: &str) -> bool {
    name.starts_with("Proton ")
        || name.starts_with("Steam Linux Runtime")
        || name == "Steamworks Common Redistributables"
        || name == "SteamVR"
}

pub fn scan_steam(steam: &Path) -> Vec<Game> {
    let cache = steam.join("appcache/librarycache");
    let mut games = vec![];
    for root in library_roots(steam) {
        let Ok(dir) = fs::read_dir(root.join("steamapps")) else { continue };
        for path in dir.flatten().map(|e| e.path()) {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !(name.starts_with("appmanifest_") && name.ends_with(".acf")) {
                continue;
            }
            let Ok(bytes) = fs::read(&path) else { continue };
            let text = String::from_utf8_lossy(&bytes);
            let (Some(id), Some(title)) = (value(&text, "appid"), value(&text, "name")) else { continue };
            let installed = value(&text, "StateFlags").and_then(|s| s.parse::<u32>().ok()).is_none_or(|f| f & 4 != 0);
            if !installed || title.is_empty() || is_tool(&title) || !id.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            games.push(Game {
                target: format!("steam://rungameid/{id}"),
                cover: artwork(&cache, &id, "library_600x900.jpg").or_else(|| artwork(&cache, &id, "library_capsule.jpg")),
                wide: artwork(&cache, &id, "library_hero.jpg").or_else(|| artwork(&cache, &id, "header.jpg")).or_else(|| artwork(&cache, &id, "library_header.jpg")),
                hero: artwork(&cache, &id, "library_hero.jpg"),
                last_played: value(&text, "LastPlayed").and_then(|s| s.parse().ok()).unwrap_or(0),
                source: Source::Steam,
                place: value(&text, "installdir").map(|d| root.join("steamapps/common").join(d)),
                title,
                ..Default::default()
            });
        }
    }
    games
}

/// What is wrong with one of the files. It is only put into words when it is shown: that happens on
/// the thread that knows the language, after one has been chosen.
#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    /// Its name, and why.
    Unreadable(String, String),
    /// Its name, and the name it is now kept under.
    Damaged(String, String),
    /// Its name, and the line.
    Mistake(String, usize),
    Layout(String),
}

impl Problem {
    pub fn words(&self) -> String {
        match self {
            Self::Unreadable(name, why) => t!("{} could not be read: {}", name, why),
            Self::Damaged(name, aside) => t!("{} is damaged, so RX360 started without it. The old file is kept as {}.", name, aside),
            Self::Mistake(name, line) => t!("{} has a mistake on line {}, so what you added to it is not shown. Correct it, then choose Rescan Games.", name, line),
            Self::Layout(why) => format!("layout.json ignored: {why}"),
        }
    }
}

/// Games from Steam and other stores plus the user's own `games.json`, sorted by title, and what is wrong
/// with that file.
pub fn load(data_dir: &Path) -> (Vec<Game>, Option<Problem>) {
    let mut games = crate::platform::steam_dir().map(|d| scan_steam(&d)).unwrap_or_default();
    let mut others = crate::stores::scan();
    let problem = own(&data_dir.join("games.json"))
        .map(|v| {
            others.retain(|g| !v.iter().any(|own| is_same(own, g)));
            games.extend(v);
        })
        .err();
    games.append(&mut others);
    sort(&mut games);
    (games, problem)
}

/// Whether what the user added is a game that has also been found in a store. Theirs is the one to keep: it
/// has the name and the pictures that they chose.
fn is_same(own: &Game, found: &Game) -> bool {
    let (Some(mine), Some(folder)) = (&own.place, &found.place) else { return own.target == found.target };
    let name = |g: &Game| crate::art::plain(&g.title);
    found.program.as_ref() == Some(mine) || name(own) == name(found) && crate::recall::belongs(&mine.to_string_lossy(), &folder.to_string_lossy(), true)
}

/// Text as an editor on Windows may have saved it, with or without the mark at its start.
fn parse<T: serde::de::DeserializeOwned>(text: &str) -> serde_json::Result<T> {
    serde_json::from_str(text.trim_start_matches('\u{feff}'))
}

fn name_of(file: &Path) -> String {
    file.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// One of the launcher's own files, or nothing if there is none yet. A damaged one is moved out of
/// the way, so that the next save does not write over what a person could still rescue.
pub fn read_kept<T: serde::de::DeserializeOwned>(file: &Path) -> Result<Option<T>, Problem> {
    let text = match fs::read(file) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Problem::Unreadable(name_of(file), e.to_string())),
    };
    match parse(&text) {
        Ok(v) => Ok(Some(v)),
        Err(e) => {
            let stem = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            // An older one that was set aside is kept too.
            let aside = (1..)
                .map(|n| file.with_file_name(if n == 1 { format!("{stem}-damaged.json") } else { format!("{stem}-damaged-{n}.json") }))
                .find(|p| !p.exists())
                .unwrap();
            Err(match fs::rename(file, &aside) {
                Ok(()) => Problem::Damaged(name_of(file), name_of(&aside)),
                Err(_) => Problem::Unreadable(name_of(file), e.to_string()),
            })
        }
    }
}

/// The user's own list, `games.json` or `apps.json`. One with a mistake in it stays where it is,
/// to be put right.
pub fn own(file: &Path) -> Result<Vec<Game>, Problem> {
    let text = match fs::read(file) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(Problem::Unreadable(name_of(file), e.to_string())),
    };
    let mut v: Vec<Game> = parse(&text).map_err(|e| Problem::Mistake(name_of(file), e.line()))?;
    for g in &mut v {
        g.place = Some(PathBuf::from(&g.target)).filter(|p| p.is_file());
    }
    Ok(v)
}

/// Change the user's own list. Anything else they wrote in it stays, and a file with a mistake
/// in it is left alone rather than replaced.
fn edit(file: &Path, f: impl FnOnce(&mut Vec<Value>)) -> Result<(), String> {
    let mut list = match fs::read_to_string(file) {
        Ok(t) => parse::<Vec<Value>>(&t).map_err(|e| format!("{} has a mistake in it: {e}", file.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
        Err(e) => return Err(e.to_string()),
    };
    f(&mut list);
    save(file, &list)
}

/// Written beside the old file and swapped in, so a crash cannot leave half a file. It is on the disk
/// itself before that, or else a power cut could leave an empty one.
pub fn save(file: &Path, what: &impl Serialize) -> Result<(), String> {
    let tmp = file.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(what).map_err(|e| e.to_string())?;
    let write = || {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(json.as_bytes())?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, file)
    };
    write().map_err(|e| e.to_string())
}

pub fn add_own(file: &Path, g: &Game) -> Result<(), String> {
    let mut v = json!({ "title": g.title, "target": g.target });
    if !g.args.is_empty() {
        v["args"] = json!(g.args);
    }
    if let Some(i) = &g.icon {
        v["icon"] = json!(i);
    }
    edit(file, |l| {
        l.retain(|o| o["target"] != v["target"]);
        l.push(v);
    })
}

pub fn rename_own(file: &Path, target: &str, title: &str) -> Result<(), String> {
    edit(file, |l| l.iter_mut().filter(|o| o["target"] == target).for_each(|o| o["title"] = json!(title)))
}

pub fn remove_own(file: &Path, target: &str) -> Result<(), String> {
    edit(file, |l| l.retain(|o| o["target"] != target))
}

pub fn sort(games: &mut [Game]) {
    games.sort_by_cached_key(|g| g.title.to_lowercase());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unescapes_vdf() {
        assert_eq!(tokens(r#"  "path"   "D:\\Games\\Steam" "#), ["path", r"D:\Games\Steam"]);
        assert_eq!(tokens(r#""name" "The \"Best\" Game""#), ["name", r#"The "Best" Game"#]);
    }

    #[test]
    fn finds_who_used_steam_last() {
        let user = |id: u64, recent: u8| format!("\t\"{id}\"\n\t{{\n\t\t\"AccountName\"\t\"x\"\n\t\t\"MostRecent\"\t\"{recent}\"\n\t}}\n");
        let all = |r: [u8; 2]| format!("\"users\"\n{{\n{}{}}}", user(76561197960265729, r[0]), user(76561197960265730, r[1]));
        assert_eq!(last_user(&all([0, 1])), Some(76561197960265730));
        assert_eq!(last_user(&all([0, 0])), Some(76561197960265729));
    }

    #[test]
    fn reads_the_name_and_picture_of_the_right_account() {
        let d = std::env::temp_dir().join(format!("rx360-profile-{}", std::process::id()));
        fs::create_dir_all(d.join("config/avatarcache")).unwrap();
        let one = |id: u64, name: &str| format!("\t\"{id}\"\n\t{{\n\t\t\"AccountName\"\t\"login{id}\"\n\t\t\"PersonaName\"\t\t\"{name}\"\n\t}}\n");
        fs::write(d.join("config/loginusers.vdf"), format!("\"users\"\n{{\n{}{}}}\n", one(76561197960265729, "Other"), one(76561197960265730, r#"Zoë \"Z\""#))).unwrap();
        fs::write(d.join("config/avatarcache/76561197960265730.png"), "").unwrap();
        let p = steam_profile(&d, 76561197960265730);
        assert_eq!((p.name.as_str(), p.picture.is_some()), ("Zoë \"Z\"", true));
        assert_eq!(steam_profile(&d, 76561197960265729).picture, None);
        assert_eq!(steam_profile(&d, 5), Profile::default());
        assert_eq!(steam_accounts(&d).iter().map(|a| (a.id, a.profile.name.as_str())).collect::<Vec<_>>(), [(76561197960265729, "Other"), (76561197960265730, "Zoë \"Z\"")]);
        assert!(steam_accounts(&d.join("none")).is_empty());
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn scans_two_libraries_and_every_art_layout() {
        let base = std::env::temp_dir().join(format!("rx360-test-{}", std::process::id()));
        let (steam, second) = (base.join("steam"), base.join("second"));
        let cache = steam.join("appcache/librarycache");
        for d in [steam.join("steamapps"), second.join("steamapps"), cache.join("20"), cache.join("30/abc")] {
            fs::create_dir_all(d).unwrap();
        }
        let app = |root: &Path, id: u32, name: &str, flags: u32| {
            fs::write(
                root.join(format!("steamapps/appmanifest_{id}.acf")),
                format!("\"AppState\"\n{{\n\"appid\" \"{id}\"\n\"name\" \"{name}\"\n\"StateFlags\" \"{flags}\"\n\"LastPlayed\" \"{}\"\n\"installdir\" \"{name} Folder\"\n}}", id * 10),
            )
            .unwrap()
        };
        app(&steam, 10, "Flat", 4);
        app(&steam, 20, "Direct", 6);
        app(&second, 30, "Hashed", 4);
        app(&second, 40, "Not installed", 2);
        app(&second, 50, "Proton 9.0", 4);
        for f in ["10_library_600x900.jpg", "20/library_600x900.jpg", "30/abc/library_600x900.jpg"] {
            fs::write(cache.join(f), b"x").unwrap();
        }
        // Lists the main folder again, as real Steam does.
        let esc = |p: &Path| p.display().to_string().replace('\\', "\\\\");
        fs::write(steam.join("steamapps/libraryfolders.vdf"), format!("\"path\" \"{}\"\n\"path\" \"{}\"", esc(&steam), esc(&second))).unwrap();

        let mut g = scan_steam(&steam);
        sort(&mut g);
        fs::remove_dir_all(&base).unwrap();
        assert_eq!(g.iter().map(|g| g.title.as_str()).collect::<Vec<_>>(), ["Direct", "Flat", "Hashed"]);
        assert!(g.iter().all(|g| g.cover.is_some()));
        assert_eq!(g[2].target, "steam://rungameid/30");
        assert_eq!(g[2].last_played, 300);
        assert!(g[2].place.as_ref().unwrap().ends_with("second/steamapps/common/Hashed Folder"));
    }

    #[test]
    fn changes_to_the_own_list_keep_what_else_is_in_it() {
        let dir = std::env::temp_dir().join(format!("rx360-own-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let f = dir.join("games.json");
        let game = |t: &str| Game { title: t.into(), target: format!("/{t}"), ..Default::default() };
        add_own(&f, &game("One")).unwrap();
        fs::write(&f, r#"[{ "title": "One", "target": "/One", "note": "mine" }]"#).unwrap();
        add_own(&f, &game("Two")).unwrap();
        add_own(&f, &game("Two")).unwrap();
        rename_own(&f, "/One", "First").unwrap();
        assert_eq!(own(&f).unwrap().iter().map(|g| &*g.title).collect::<Vec<_>>(), ["First", "Two"]);
        assert!(fs::read_to_string(&f).unwrap().contains("mine"));
        remove_own(&f, "/Two").unwrap();
        assert_eq!(own(&f).unwrap().len(), 1);
        fs::write(&f, "[ oops").unwrap();
        assert!(add_own(&f, &game("Three")).is_err());
        assert_eq!(fs::read_to_string(&f).unwrap(), "[ oops", "the user's file is not lost");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_damaged_file_is_set_aside_and_said() {
        let d = std::env::temp_dir().join(format!("rx360-damaged-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let f = d.join("settings.json");
        assert_eq!(read_kept::<Value>(&f), Ok(None));
        fs::write(&f, "\u{feff}{\"a\": 1}").unwrap();
        assert_eq!(read_kept::<Value>(&f), Ok(Some(json!({ "a": 1 }))), "saved by Notepad");
        for (bad, aside) in [("{one", "settings-damaged.json"), ("{two", "settings-damaged-2.json")] {
            fs::write(&f, bad).unwrap();
            let said = read_kept::<Value>(&f).unwrap_err().words();
            assert!(said.contains(aside), "{said}");
            assert!(!f.exists());
            assert_eq!(fs::read_to_string(d.join(aside)).unwrap(), bad);
        }
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_mistake_in_the_own_list_is_said_and_the_file_stays() {
        let d = std::env::temp_dir().join(format!("rx360-own-mistake-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let f = d.join("games.json");
        let bad = "[\n{ \"title\": \"A\", \"target\": \"C:\\Games\\a.exe\" }]";
        fs::write(&f, bad).unwrap();
        let said = own(&f).unwrap_err().words();
        assert!(said.starts_with("games.json has a mistake on line 2"), "{said}");
        assert_eq!(fs::read_to_string(&f).unwrap(), bad);
        fs::remove_dir_all(d).unwrap();
    }
}
