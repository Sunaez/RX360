//! Finds installed Steam games from local files only. No network access.
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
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
    /// Unix seconds; 0 when never played.
    #[serde(default)]
    pub last_played: u64,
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
                args: String::new(),
                cover: artwork(&cache, &id, "library_600x900.jpg").or_else(|| artwork(&cache, &id, "library_capsule.jpg")),
                wide: artwork(&cache, &id, "library_hero.jpg").or_else(|| artwork(&cache, &id, "header.jpg")).or_else(|| artwork(&cache, &id, "library_header.jpg")),
                last_played: value(&text, "LastPlayed").and_then(|s| s.parse().ok()).unwrap_or(0),
                title,
            });
        }
    }
    games
}

/// Steam games plus the user's own `games.json`, sorted by title.
pub fn load(data_dir: &Path) -> Vec<Game> {
    let mut games = crate::platform::steam_dir().map(|d| scan_steam(&d)).unwrap_or_default();
    if let Ok(text) = fs::read_to_string(data_dir.join("games.json")) {
        match serde_json::from_str::<Vec<Game>>(&text) {
            Ok(extra) => games.extend(extra),
            Err(e) => eprintln!("games.json ignored: {e}"),
        }
    }
    sort(&mut games);
    games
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
    fn scans_two_libraries_and_every_art_layout() {
        let base = std::env::temp_dir().join(format!("metro360-test-{}", std::process::id()));
        let (steam, second) = (base.join("steam"), base.join("second"));
        let cache = steam.join("appcache/librarycache");
        for d in [steam.join("steamapps"), second.join("steamapps"), cache.join("20"), cache.join("30/abc")] {
            fs::create_dir_all(d).unwrap();
        }
        let app = |root: &Path, id: u32, name: &str, flags: u32| {
            fs::write(
                root.join(format!("steamapps/appmanifest_{id}.acf")),
                format!("\"AppState\"\n{{\n\"appid\" \"{id}\"\n\"name\" \"{name}\"\n\"StateFlags\" \"{flags}\"\n\"LastPlayed\" \"{}\"\n}}", id * 10),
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
    }
}
