//! One file with what helps to find a mistake: the version, the settings, and the ends of the logs. The
//! user can read it before they send it to anyone, and it leaves this PC in no other way.
use crate::{log, xbox::work};
use serde_json::Value;
use std::{
    fmt::Write,
    fs,
    path::{Path, PathBuf},
};

/// How many lines of each log.
const LINES: usize = 500;

/// Settings that say who someone is, or let others in as them.
const PRIVATE: [&str; 5] = ["steam_key", "steamgriddb_key", "gamertag", "name", "xuid"];

/// Take out what is nobody's business, however deep it is.
fn strip(v: &mut Value) {
    match v {
        Value::Object(o) => {
            for (k, v) in o.iter_mut() {
                if PRIVATE.contains(&k.as_str()) && v.as_str().is_some_and(|s| !s.is_empty()) {
                    *v = "<left out>".into();
                } else {
                    strip(v);
                }
            }
        }
        Value::Array(a) => a.iter_mut().for_each(strip),
        _ => {}
    }
}

/// `text` without these names, whatever the case.
fn without(text: &str, names: &[String]) -> String {
    // A very short one would be a part of every other word.
    let mut names: Vec<&String> = names.iter().filter(|n| n.chars().count() > 2).collect();
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    names.iter().fold(text.into(), |t: String, n| log::replace(&t, n, "<name>"))
}

/// `text` without the numbers of Xbox 360 profiles: sixteen digits that start as those made on a PC do, or
/// as those of Xbox Live. Longer numbers, and other addresses in Xenia's log, stay.
fn without_profiles(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(|c: char| c.is_ascii_hexdigit()) {
        let (before, from) = rest.split_at(at);
        let (run, after) = from.split_at(from.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(from.len()));
        out += before;
        out += if run.len() == 16 && (run[..3].eq_ignore_ascii_case("E03") || run.starts_with("0009")) { "<profile>" } else { run };
        rest = after;
    }
    out + rest
}

fn tail(file: &Path) -> Vec<String> {
    let text = fs::read(file).unwrap_or_default();
    let all: Vec<String> = String::from_utf8_lossy(&text).lines().map(String::from).collect();
    all[all.len().saturating_sub(LINES)..].to_vec()
}

/// Write the report, and say where it is. `facts` are about this PC, and `names` are the people who use it.
pub fn write(dir: &Path, facts: &[(&str, String)], names: &[String]) -> Result<PathBuf, String> {
    let mut out = format!("A report from RX360 {}, made {}\n", env!("CARGO_PKG_VERSION"), log::stamp(log::millis()));
    out += "Read it before you send it to anyone. Keys, names and profile numbers are left out.\n\n";
    for (name, value) in facts {
        let _ = writeln!(out, "{name:<12} {value}");
    }
    for name in ["settings.json", crate::xbox::xenia::KEPT, crate::ps2::pcsx2::KEPT, crate::ps3::rpcs3::KEPT] {
        let _ = writeln!(out, "\n===== {name} =====");
        match fs::read_to_string(dir.join(name)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
            Some(mut v) => {
                strip(&mut v);
                let _ = writeln!(out, "{}", serde_json::to_string_pretty(&v).unwrap_or_default());
            }
            None => out += "There is none, or it cannot be read.\n",
        }
    }
    for (name, lines) in [("rx360.log", log::last(dir, LINES)), ("xenia.log", tail(&work::log_file(dir))), ("pcsx2.log", tail(&crate::ps2::work::log_file(dir))), ("RPCS3.log", tail(&crate::ps3::work::log_file(dir)))] {
        let _ = writeln!(out, "\n===== the end of {name}: {} lines =====", lines.len());
        for l in lines {
            out += &l;
            out.push('\n');
        }
    }
    let out = without_profiles(&without(&log::clean(&out), names)).replace("\r\n", "\n").replace('\n', "\r\n");
    let folder = log::folder(dir);
    let file = folder.join("report.txt");
    fs::create_dir_all(&folder).and_then(|()| fs::write(&file, out)).map_err(|e| e.to_string())?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_has_what_helps_and_nothing_private() {
        let d = std::env::temp_dir().join(format!("rx360-report-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("logs")).unwrap();
        fs::create_dir_all(d.join("xenia")).unwrap();
        fs::write(d.join("settings.json"), r#"{"steam_key":"0123456789ABCDEF","steamgriddb_key":"","gamertag":"Marlowe","motion":"off"}"#).unwrap();
        fs::write(d.join("xbox.json"), r#"{"folders":["C:\\Games"],"every":{"optimised":true},"games":{"xenia:4D5307E6":{"safer":true}}}"#).unwrap();
        let long: String = (0..2000).map(|i| format!("line {i}\r\n")).collect();
        fs::write(d.join("logs/rx360.log"), long + "2026-12-28T22:31:52.123Z WARN  xbox.play  \"x\"\r\n").unwrap();
        fs::write(d.join("xenia/xenia.log"), "i> 00000001 Logged in marlowe, E03000001234ABCD\nd> 82000000E03000001234ABCD\ni> content/e03000001234abcd/x 0009000001234567\n!> 00000002 Broken\n").unwrap();
        let p = write(&d, &[("windows", "11 (26100)".into())], &["Marlowe".into(), "Al".into(), String::new()]).unwrap();
        let t = fs::read_to_string(&p).unwrap();
        for want in ["windows      11 (26100)", r#""motion": "off""#, "xenia:4D5307E6", "WARN  xbox.play", "!> 00000002 Broken", "Logged in <name>, <profile>", "82000000E03000001234ABCD", "content/<profile>/x <profile>", "line 1999", r#""steamgriddb_key": """#] {
            assert!(t.contains(want), "{want}: {t}");
        }
        for never in ["0123456789ABCDEF", "Marlowe", "marlowe", "line 1000\r"] {
            assert!(!t.contains(never), "{never}");
        }
        // Without any files there is still a report.
        let _ = fs::remove_dir_all(&d);
        assert!(fs::read_to_string(write(&d, &[], &[]).unwrap()).unwrap().contains("There is none"));
        let _ = fs::remove_dir_all(&d);
    }
}
