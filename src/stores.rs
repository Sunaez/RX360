//! Games from Epic, GOG and the EA app, found by what those programs write down about them. No network access.
use crate::library::{Game, Source};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Every game of theirs that is installed.
pub fn scan() -> Vec<Game> {
    let mut v = here();
    // Epic also has games from EA, which come with the same files as those from EA itself.
    let mut seen: Vec<PathBuf> = vec![];
    v.retain(|g| {
        let Some(place) = g.place.as_ref().map(|p| fs::canonicalize(p).unwrap_or_else(|_| p.clone())) else { return false };
        let new = !seen.contains(&place);
        seen.push(place);
        new
    });
    v
}

#[cfg(not(windows))]
fn here() -> Vec<Game> {
    vec![]
}

#[cfg(windows)]
fn here() -> Vec<Game> {
    use windows_registry::LOCAL_MACHINE;
    // Programs of 32 bits, which these are, have a place of their own.
    let both = |path: &str| [format!(r"SOFTWARE\WOW6432Node\{path}"), format!(r"SOFTWARE\{path}")];
    let folder = |name: &str| std::env::var_os(name).map(PathBuf::from);

    let data = both(r"Epic Games\EpicGamesLauncher").iter().find_map(|k| LOCAL_MACHINE.open(k).and_then(|k| k.get_string("AppDataPath")).ok());
    let data = data.map(PathBuf::from).filter(|p| p.is_dir()).or_else(|| Some(folder("ProgramData")?.join(r"Epic\EpicGamesLauncher\Data")));
    let mut v = data.map(|d| epic(&d.join("Manifests"))).unwrap_or_default();

    for path in both(r"GOG.com\Games") {
        let Ok(all) = LOCAL_MACHINE.open(path) else { continue };
        for id in all.keys().into_iter().flatten() {
            let Ok(k) = all.open(&id) else { continue };
            v.extend(gog(|name| k.get_string(name).unwrap_or_default()));
        }
    }

    // Where programs that can be uninstalled are, and next to those from EA.
    let mut places: Vec<PathBuf> = vec![];
    for path in both(r"Microsoft\Windows\CurrentVersion\Uninstall") {
        let Ok(all) = LOCAL_MACHINE.open(path) else { continue };
        let of = |id: String| all.open(id).and_then(|k| k.get_string("InstallLocation")).ok();
        places.extend(all.keys().into_iter().flatten().filter_map(of).map(|p| PathBuf::from(p.trim_matches('"'))).filter(|p| p.join(EA_FILE).is_file()));
    }
    let mut around: Vec<PathBuf> = places.iter().filter_map(|p| p.parent()).map(PathBuf::from).collect();
    around.extend(["ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(|n| folder(n)).flat_map(|p| [p.join("EA Games"), p.join("Origin Games")]));
    around.sort();
    around.dedup();
    places.extend(around.iter().filter_map(|p| fs::read_dir(p).ok()).flatten().flatten().map(|e| e.path()));
    v.extend(places.iter().filter_map(|p| ea(p)));
    v
}

/// What may be part of an address that a store's program is given.
fn plain(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

/// Epic keeps a file about each game in one folder.
fn epic(dir: &Path) -> Vec<Game> {
    let files = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path());
    files.filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("item"))).filter_map(|p| epic_game(&fs::read(p).ok()?)).collect()
}

fn epic_game(file: &[u8]) -> Option<Game> {
    let text = String::from_utf8_lossy(file);
    let v: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let get = |k: &str| v[k].as_str().unwrap_or_default();
    let (app, main) = (get("AppName"), get("MainGameAppName"));
    // The Unreal Engine and what belongs to it come from Epic too, and so do extras for games.
    let is_game = v["AppCategories"].as_array().is_none_or(|c| c.is_empty() || c.iter().any(|c| c == "games"));
    if !is_game || !(main.is_empty() || main == app) || v["bIsIncompleteInstall"].as_bool() == Some(true) {
        return None;
    }
    let (title, place) = (get("DisplayName").trim(), PathBuf::from(get("InstallLocation")));
    let ids: Vec<&str> = [get("CatalogNamespace"), get("CatalogItemId"), app].into_iter().filter(|i| !i.is_empty()).collect();
    if title.is_empty() || !plain(app) || !ids.iter().all(|i| plain(i)) || !place.is_dir() {
        return None;
    }
    // The same as in the shortcuts that Epic makes.
    let id = if ids.len() == 3 { ids.join("%3A") } else { app.into() };
    Some(Game {
        title: title.into(),
        target: format!("com.epicgames.launcher://apps/{id}?action=launch&silent=true"),
        source: Source::Epic,
        program: Some(place.join(get("LaunchExecutable"))).filter(|p| p.is_file()),
        place: Some(place),
        ..Default::default()
    })
}

/// GOG's games are in the registry, and need no other program. `get` reads one of a game's values.
fn gog(get: impl Fn(&str) -> String) -> Option<Game> {
    let (title, exe, place) = (get("gameName"), PathBuf::from(get("exe").trim_matches('"')), PathBuf::from(get("path").trim_matches('"')));
    // An extra for a game says which one that is.
    if title.trim().is_empty() || !get("dependsOn").trim().is_empty() || !exe.is_file() || !place.is_dir() {
        return None;
    }
    let (mut target, mut args) = (exe.clone(), get("launchParam"));
    // A program is started in its own folder. If this one is to start in another, GOG's shortcut knows.
    let works = PathBuf::from(get("workingDir").trim_matches('"'));
    let link = place.join(format!("Launch {title}.lnk"));
    if works.is_dir() && fs::canonicalize(&works).ok() != exe.parent().and_then(|p| fs::canonicalize(p).ok()) && link.is_file() {
        (target, args) = (link, String::new());
    }
    Some(Game { title: title.trim().into(), target: target.to_string_lossy().into_owned(), args, source: Source::Gog, program: Some(exe), place: Some(place), ..Default::default() })
}

/// What EA puts in the folder of each game.
const EA_FILE: &str = "__Installer/installerdata.xml";

fn ea(place: &Path) -> Option<Game> {
    // The same file comes with EA's games from Steam, which are in the list already.
    if place.iter().any(|p| p.eq_ignore_ascii_case("steamapps")) {
        return None;
    }
    let file = fs::read(place.join(EA_FILE)).ok()?;
    let text = match file.strip_prefix(&[0xFF, 0xFE]) {
        Some(b) => String::from_utf16_lossy(&b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()),
        None => String::from_utf8_lossy(&file).into_owned(),
    };
    let id = tags(&text, "contentID").next()?.1;
    // Older files have the title among other things in each language.
    let old = tags(&text, "localeInfo").filter_map(|(lang, inside)| Some((lang, tags(inside, "title").next()?.1)));
    let titles: Vec<(&str, &str)> = tags(&text, "gameTitle").chain(old).collect();
    let title = words(titles.iter().find(|t| t.0.contains("en_US")).or(titles.first())?.1);
    // [HKEY_LOCAL_MACHINE\SOFTWARE\...\Install Dir]game.exe, once for each way to start it.
    let programs: Vec<PathBuf> = tags(&text, "filePath").map(|f| words(f.1.rsplit(']').next().unwrap_or_default())).map(|p| place.join(p.trim_start_matches(['\\', '/']))).collect();
    let program = programs.iter().find(|p| p.is_file()).cloned();
    // The folder is there from the start of a download, the game itself is not.
    if title.is_empty() || !plain(id) || program.is_none() && !programs.is_empty() {
        return None;
    }
    Some(Game { title, target: format!("origin2://game/launch?offerIds={id}"), source: Source::Ea, program, place: Some(place.into()), ..Default::default() })
}

/// Every `<name ...>text</name>`: what is said in the first tag, and what is between the two.
fn tags<'a>(text: &'a str, name: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> {
    let mut rest = text;
    std::iter::from_fn(move || {
        loop {
            let at = rest.find('<')?;
            rest = &rest[at + 1..];
            let Some(more) = rest.strip_prefix(name).filter(|r| r.starts_with(|c: char| c == '>' || c.is_whitespace())) else { continue };
            let (said, after) = more.split_once('>')?;
            if said.ends_with('/') {
                rest = after;
                continue;
            }
            let end = after.find(&format!("</{name}>"))?;
            rest = &after[end..];
            return Some((said, after[..end].trim()));
        }
    })
}

/// Text from such a file, as a person reads it.
fn words(text: &str) -> String {
    let text = text.trim().trim_start_matches("<![CDATA[").trim_end_matches("]]>");
    [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&apos;", "'"), ("&#39;", "'"), ("&amp;", "&")].iter().fold(text.to_string(), |t, (from, to)| t.replace(from, to))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// A folder with these files in it.
    fn folder(name: &str, files: &[&str]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rx360-stores-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for f in files {
            fs::create_dir_all(dir.join(f).parent().unwrap()).unwrap();
            fs::write(dir.join(f), "x").unwrap();
        }
        dir
    }

    /// Run by hand on a PC with these stores: cargo test the_stores_on_this_pc -- --ignored --nocapture
    #[test]
    #[ignore = "lists what is on this PC"]
    fn the_stores_on_this_pc() {
        for g in scan() {
            println!("{:?} | {} | {} | {} | {:?} | {:?}", g.source, g.title, g.target, g.args, g.place, g.program);
        }
    }

    #[test]
    fn epic_games_are_found_and_nothing_else_from_epic() {
        let dir = folder("epic", &["Game/Bin/game.exe"]);
        let game = serde_json::json!({
            "FormatVersion": 0, "bIsIncompleteInstall": false, "AppCategories": ["public", "games", "applications"], "DisplayName": "Hollow Atlas",
            "AppName": "9d2d0eb64d5c44529cece33fe2a46482", "MainGameAppName": "9d2d0eb64d5c44529cece33fe2a46482", "CatalogNamespace": "b1b4e0b67a044575820cb5e63028dcae",
            "CatalogItemId": "e3c1a0", "InstallLocation": dir.join("Game"), "LaunchExecutable": "Bin/game.exe",
        });
        let with = |key: &str, v: serde_json::Value| {
            let mut g = game.clone();
            g[key] = v;
            g.to_string()
        };
        let all = [
            ("a.item", format!("\u{feff}{game}")),
            ("dlc.item", with("MainGameAppName", "Another".into())),
            ("engine.item", with("AppCategories", ["public", "engines"].as_slice().into())),
            ("half.item", with("bIsIncompleteInstall", true.into())),
            ("gone.item", with("InstallLocation", "/nowhere/at/all".into())),
            ("odd.item", with("AppName", "x&action=uninstall".into())),
            ("broken.item", "{".into()),
            ("notes.txt", game.to_string()),
        ];
        for (name, text) in all {
            fs::write(dir.join(name), text).unwrap();
        }
        let found = epic(&dir);
        assert_eq!(found.len(), 1, "{found:?}");
        let g = &found[0];
        assert_eq!((g.title.as_str(), g.source), ("Hollow Atlas", Source::Epic));
        assert_eq!(g.target, "com.epicgames.launcher://apps/b1b4e0b67a044575820cb5e63028dcae%3Ae3c1a0%3A9d2d0eb64d5c44529cece33fe2a46482?action=launch&silent=true");
        assert_eq!((g.place.as_deref(), g.program.is_some()), (Some(dir.join("Game").as_path()), true));
        assert!(epic(Path::new("/nowhere/at/all")).is_empty(), "without Epic there is nothing");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn gog_games_start_without_another_program() {
        let dir = folder("gog", &["bin/game.exe", "Launch Quiet Orbit.lnk"]);
        let at = |p: &str| dir.join(p).to_string_lossy().into_owned();
        let game: HashMap<&str, String> =
            [("gameName", "Quiet Orbit".into()), ("exe", at("bin/game.exe")), ("path", at("")), ("workingDir", at("bin")), ("launchParam", "-windowed".into())].into();
        let with = |k: &'static str, v: &str| {
            let mut g = game.clone();
            g.insert(k, v.into());
            gog(|n| g.get(n).cloned().unwrap_or_default())
        };
        let g = with("gameID", "1").unwrap();
        assert_eq!((g.title.as_str(), g.target, g.args.as_str(), g.source), ("Quiet Orbit", at("bin/game.exe"), "-windowed", Source::Gog));
        let g = with("workingDir", &at("")).unwrap();
        assert_eq!((g.target, g.args.as_str()), (at("Launch Quiet Orbit.lnk"), ""), "it is to start in another folder than its own");
        assert_eq!(with("dependsOn", "1207658924"), None, "an extra");
        assert_eq!(with("exe", &at("gone.exe")), None, "no longer there");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ea_games_are_found_by_the_file_they_come_with() {
        let new = r#"<?xml version="1.0" encoding="utf-8"?><DiPManifest version="4.0"><contentIDs><contentID>1026023</contentID><contentID>1026024</contentID></contentIDs>
            <gameTitles><gameTitle locale="de_DE">Papierflotte</gameTitle><gameTitle locale="en_US">Paper Armada &amp; Friends</gameTitle></gameTitles>
            <runtime><launcher uid="1"><filePath>[HKEY_LOCAL_MACHINE\SOFTWARE\EA Games\Paper\Install Dir]paper.exe</filePath><parameters /></launcher></runtime></DiPManifest>"#;
        let old = r#"<game><metadata><localeInfo locale="en_US"><title>Paper Armada</title></localeInfo></metadata><contentIDs><contentID>71067</contentID></contentIDs></game>"#;
        let dir = folder("ea", &["New/paper.exe", "Half/x", "steamapps/Paper/paper.exe"]);
        for (name, text) in [("New", new), ("Half", new), ("Old", old), ("steamapps/Paper", new)] {
            fs::create_dir_all(dir.join(name).join("__Installer")).unwrap();
            fs::write(dir.join(name).join(EA_FILE), text).unwrap();
        }
        let g = ea(&dir.join("New")).unwrap();
        assert_eq!((g.title.as_str(), g.target.as_str(), g.source), ("Paper Armada & Friends", "origin2://game/launch?offerIds=1026023", Source::Ea));
        assert_eq!(g.program, Some(dir.join("New").join("paper.exe")));
        assert_eq!(ea(&dir.join("Old")).unwrap().title, "Paper Armada");
        assert_eq!(ea(&dir.join("Half")), None, "still being downloaded");
        assert_eq!(ea(&dir.join("steamapps/Paper")), None, "it is Steam's");
        assert_eq!(ea(&dir), None);
        // Some of these files are in the other kind of Unicode.
        let wide: Vec<u8> = [0xFF, 0xFE].into_iter().chain(old.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        fs::write(dir.join("Old").join(EA_FILE), wide).unwrap();
        assert_eq!(ea(&dir.join("Old")).unwrap().target, "origin2://game/launch?offerIds=71067");
        fs::remove_dir_all(dir).unwrap();
    }
}
