//! The user's own keys for Steam and SteamGridDB. There is one copy of them for the PC, in `keys.json`,
//! and Windows encrypts it for the user who is signed in: on another PC, or for another user, it is of
//! no use. Versions before kept them as plain text in the settings of every profile.
use crate::{note, platform, state::Settings};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const FILE: &str = "keys.json";
/// What they were called in `settings.json`.
const OLD: [&str; 2] = ["steam_key", "steamgriddb_key"];

/// `keys.json`: what Windows made of each, as hexadecimal digits.
#[derive(Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Locked {
    steam: String,
    steamgriddb: String,
}

fn lock(key: &str) -> Result<String, String> {
    if key.is_empty() {
        return Ok(String::new());
    }
    Ok(platform::protect(key.as_bytes())?.iter().map(|b| format!("{b:02x}")).collect())
}

fn unlock(s: &str) -> Result<String, String> {
    if s.is_empty() {
        return Ok(String::new());
    }
    let bytes: Option<Vec<u8>> = (s.is_ascii() && s.len().is_multiple_of(2)).then(|| (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()).flatten();
    String::from_utf8(platform::unprotect(&bytes.ok_or("not a key")?)?).map_err(|e| e.to_string())
}

fn read(dir: &Path) -> Locked {
    fs::read_to_string(dir.join(FILE)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Put the keys of this PC into the settings. One that cannot be read counts as not there, so the
/// dashboard asks for it again.
pub fn load(dir: &Path, s: &mut Settings) {
    let locked = read(dir);
    for (key, l) in [(&mut s.steam_key, &locked.steam), (&mut s.steamgriddb_key, &locked.steamgriddb)] {
        match unlock(l) {
            Ok(k) if !k.is_empty() => *key = k,
            Ok(_) => {}
            Err(e) => note!(Warn, "keys", "a key cannot be read on this PC"; why = e),
        }
    }
}

pub fn with(dir: &Path, mut s: Settings) -> Settings {
    load(dir, &mut s);
    s
}

pub fn save(dir: &Path, s: &Settings) -> Result<(), String> {
    let old = read(dir);
    let one = |key: &str, old: &str| match unlock(old) {
        // It is different every time it is encrypted, so only do that when there is something new.
        Ok(k) if k == key => Ok(old.to_string()),
        // From another user or PC. It is no trouble, and may be of use there.
        Err(_) if key.is_empty() => Ok(old.to_string()),
        _ => lock(key),
    };
    let new = Locked { steam: one(&s.steam_key, &old.steam)?, steamgriddb: one(&s.steamgriddb_key, &old.steamgriddb)? };
    if new == old { Ok(()) } else { crate::library::save(&dir.join(FILE), &new) }
}

/// All files that may hold settings: of everyone, of those who were removed, and what was set aside.
fn settings_files(dir: &Path) -> Vec<PathBuf> {
    let list = |d: PathBuf| fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    let people = [list(dir.join("profiles")), list(dir.join("profiles/removed"))].concat();
    let mut v: Vec<PathBuf> = people.into_iter().chain([dir.to_path_buf()]).filter(|p| p.is_dir()).flat_map(list).collect();
    v.retain(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("settings") && (n.ends_with(".json") || n.ends_with(".json.tmp"))));
    // The one that says whether this has been done comes last.
    let main = dir.join("settings.json");
    v.sort_by_key(|p| *p == main);
    v
}

/// Move keys that are still plain text to where they belong, and take every copy of them out of the
/// settings. This happens once, at the first start of a version that does it.
pub fn move_old(dir: &Path) -> Result<(), String> {
    let main = dir.join("settings.json");
    let Ok(text) = fs::read_to_string(&main) else { return Ok(()) };
    if !OLD.iter().any(|k| text.contains(k)) {
        return Ok(());
    }
    let mut s = with(dir, Settings::default());
    // If there are some already, an older version was used in between, and what is in the settings is newer.
    for (to, name) in [&mut s.steam_key, &mut s.steamgriddb_key].into_iter().zip(OLD) {
        if let Some(at) = value(&text, name).filter(|r| !r.is_empty()) {
            *to = text[at].into();
        }
    }
    save(dir, &s)?;
    // Only once they are sure to be readable from there.
    let again = with(dir, Settings::default());
    if (&again.steam_key, &again.steamgriddb_key) != (&s.steam_key, &s.steamgriddb_key) {
        return Err("Windows did not give back what it was given".into());
    }
    let mut n = 0;
    for f in settings_files(dir) {
        n += clean(&f)? as usize;
    }
    note!(Info, "keys", "took the keys out of the settings"; files = n);
    Ok(())
}

/// Where the value of one of the old settings is. The file may be too damaged to be read in any other way.
fn value(text: &str, name: &str) -> Option<std::ops::Range<usize>> {
    let after = text.find(&format!("\"{name}\""))? + name.len() + 2;
    let rest = text[after..].trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    let start = text.len() - rest.len();
    Some(start..start + rest.find('"').unwrap_or(rest.len()))
}

/// Whether there was anything to take out.
fn clean(file: &Path) -> Result<bool, String> {
    let Ok(text) = fs::read_to_string(file) else { return Ok(false) };
    if let Ok(Value::Object(mut o)) = serde_json::from_str(text.trim_start_matches('\u{feff}')) {
        let n = o.len();
        OLD.iter().for_each(|k| drop(o.remove(*k)));
        return if o.len() == n { Ok(false) } else { crate::library::save(file, &o).map(|()| true) };
    }
    // Too damaged to be read, but someone may still want the rest of it.
    let mut new = text.clone();
    for name in OLD {
        if let Some(at) = value(&new, name) {
            new.replace_range(at, "");
        }
    }
    if new == text { Ok(false) } else { fs::write(file, new).map(|()| true).map_err(|e| e.to_string()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rx360-keys-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }
    const STEAM: &str = "0123456789ABCDEF0123456789ABCDEF";
    const GRID: &str = "fedcba9876543210fedcba9876543210";

    fn everything(d: &Path) -> String {
        let mut dirs = vec![d.to_path_buf()];
        let mut all = String::new();
        while let Some(d) = dirs.pop() {
            for p in fs::read_dir(d).unwrap().flatten().map(|e| e.path()) {
                if p.is_dir() { dirs.push(p) } else { all += &fs::read_to_string(p).unwrap() }
            }
        }
        all
    }

    #[test]
    fn keys_are_kept_once_and_never_in_plain_text() {
        let d = folder("once");
        let s = Settings { steam_key: STEAM.into(), steamgriddb_key: GRID.into(), ..Default::default() };
        crate::people::save_settings(&d, "", &s).unwrap();
        fs::create_dir_all(d.join("profiles/2")).unwrap();
        crate::people::save_settings(&d, "2", &s).unwrap();
        let all = everything(&d);
        assert!(!all.contains(STEAM) && !all.contains(GRID) && !all.contains("steam_key"), "{all}");
        for id in ["", "2"] {
            let s = crate::people::settings(&d, id, &mut vec![]).unwrap();
            assert_eq!((s.steam_key.as_str(), s.steamgriddb_key.as_str()), (STEAM, GRID));
        }
        // The same again changes nothing, and one that is taken out is gone.
        let before = fs::read(d.join(FILE)).unwrap();
        save(&d, &s).unwrap();
        assert_eq!(fs::read(d.join(FILE)).unwrap(), before);
        save(&d, &Settings { steamgriddb_key: GRID.into(), ..Default::default() }).unwrap();
        let mut now = Settings::default();
        load(&d, &mut now);
        assert_eq!((now.steam_key.as_str(), now.steamgriddb_key.as_str()), ("", GRID));
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn plain_keys_of_older_versions_are_moved_from_everywhere() {
        let d = folder("move");
        for p in ["profiles/2", "profiles/removed/Ben"] {
            fs::create_dir_all(d.join(p)).unwrap();
        }
        let old = |steam: &str| format!(r#"{{"steam_key":"{steam}","steamgriddb_key":"{GRID}","gamertag":"Ann","from_the_future":7}}"#);
        fs::write(d.join("settings.json"), old(STEAM)).unwrap();
        fs::write(d.join("profiles/2/settings.json"), old("an older one")).unwrap();
        fs::write(d.join("profiles/removed/Ben/settings.json"), old(STEAM)).unwrap();
        fs::write(d.join("settings-damaged.json"), &old(STEAM)[..90]).unwrap();
        move_old(&d).unwrap();
        let all = everything(&d);
        for k in [STEAM, GRID, "an older one"] {
            assert!(!all.contains(k), "{k} is still there: {all}");
        }
        assert_eq!(all.matches("from_the_future").count(), 3, "the rest stays: {all}");
        let s = crate::people::settings(&d, "2", &mut vec![]).unwrap();
        assert_eq!((s.steam_key.as_str(), s.steamgriddb_key.as_str(), s.gamertag.as_str()), (STEAM, GRID, "Ann"));

        // A damaged one is not lost either, and stays as it is but for the key.
        fs::write(d.join("settings.json"), format!(r#"{{"steam_key" : "{GRID}", "gamertag"#)).unwrap();
        move_old(&d).unwrap();
        assert_eq!(fs::read_to_string(d.join("settings.json")).unwrap(), r#"{"steam_key" : "", "gamertag"#);
        assert_eq!(with(&d, Settings::default()).steam_key, GRID);

        // Then an older version was used for a while, with a new key.
        fs::write(d.join("settings.json"), r#"{"steam_key":"","steamgriddb_key":"another"}"#).unwrap();
        move_old(&d).unwrap();
        let s = crate::people::settings(&d, "", &mut vec![]).unwrap();
        assert_eq!((s.steam_key.as_str(), s.steamgriddb_key.as_str()), (GRID, "another"));
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_key_from_another_pc_is_asked_for_again_but_not_thrown_away() {
        let d = folder("other");
        fs::write(d.join(FILE), r#"{"steam":"nonsense","steamgriddb":""}"#).unwrap();
        let mut s = Settings::default();
        load(&d, &mut s);
        assert!(s.steam_key.is_empty());
        save(&d, &s).unwrap();
        assert!(fs::read_to_string(d.join(FILE)).unwrap().contains("nonsense"));
        s.steam_key = STEAM.into();
        save(&d, &s).unwrap();
        let mut s = Settings::default();
        load(&d, &mut s);
        assert_eq!(s.steam_key, STEAM);
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn what_is_encrypted_comes_back() {
        for key in [STEAM, "schlüssel"] {
            let locked = lock(key).unwrap();
            assert_eq!((unlock(&locked).unwrap().as_str(), locked.contains(key)), (key, false));
        }
        for bad in ["zz", "123", "é1"] {
            assert!(unlock(bad).is_err(), "{bad}");
        }
    }
}
