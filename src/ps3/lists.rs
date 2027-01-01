//! What RPCS3's people know about each game: which settings it needs, how well it runs, and the codes for it. These lists
//! are on their own site. RX360 gets them along with RPCS3, and again once a week.
use crate::note;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{collections::HashMap, fs, path::Path};

/// Where the lists are. Tests point this at a server of their own.
#[derive(Clone, Debug)]
pub struct Sites {
    pub update: String,
    pub site: String,
    pub config: String,
}

impl Default for Sites {
    fn default() -> Self {
        Self { update: "https://update.rpcs3.net".into(), site: "https://rpcs3.net".into(), config: "https://api.rpcs3.net".into() }
    }
}

pub const CONFIGS: &str = "configs.json";
pub const RUNS: &str = "runs.json";
/// RPCS3 looks for this name, in a folder of its own.
pub const CODES: &str = "patch.yml";
const MOST: u64 = 64 << 20;

fn get(url: &str) -> Result<String, String> {
    let mut r = crate::art::agent(60).get(url).call().map_err(|e| e.to_string())?;
    r.body_mut().with_config().limit(MOST).read_to_string().map_err(|e| e.to_string())
}

/// Write a file so that there is either the old one or the new one.
fn put(to: &Path, text: &str) -> Result<(), String> {
    let new = to.with_extension("new");
    fs::create_dir_all(to.parent().unwrap_or(to)).and_then(|()| fs::write(&new, text)).and_then(|()| fs::rename(&new, to)).map_err(|e| e.to_string())
}

/// The codes, if they are as they were published.
fn codes(json: &str) -> Result<String, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let text = v["patch"].as_str().filter(|t| t.contains("Version:")).ok_or("there are no codes in it")?;
    let sum = Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect::<String>();
    if !v["sha256"].as_str().is_some_and(|s| s.eq_ignore_ascii_case(&sum)) {
        return Err("it is not the one that was published".into());
    }
    Ok(text.into())
}

/// How well each game runs, and which version of it is the newest: only what is needed of a long list.
fn runs(json: &str) -> Result<String, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let all = v["results"].as_object().filter(|r| !r.is_empty()).ok_or("there are no games in it")?;
    let short: HashMap<&String, (u8, &str)> = all.iter().map(|(k, g)| (k, (number(g["status"].as_str().unwrap_or_default()), g["update"].as_str().unwrap_or_default()))).collect();
    serde_json::to_string(&short).map_err(|e| e.to_string())
}

fn number(status: &str) -> u8 {
    match status {
        "Playable" => 4,
        "Ingame" => 3,
        "Intro" => 2,
        "Loadable" | "Nothing" => 1,
        _ => 0,
    }
}

/// How well a game runs, in words. Nothing if nobody has said.
pub fn words(runs: u8) -> Option<&'static str> {
    Some(match runs {
        4 => "Can be played to the end",
        3 => "Starts, but not to the end",
        2 => "Only shows its beginning",
        1 => "Does not work yet",
        _ => return None,
    })
}

/// Get all three. What cannot be got stays as it was. Says whether all are new.
pub fn refresh(sites: &Sites, lists: &Path, patches: &Path) -> bool {
    let one = |name: &str, url: String, to: &Path, make: fn(&str) -> Result<String, String>| {
        let r = get(&url).and_then(|t| make(&t)).and_then(|t| put(to, &t).map(|()| t.len()));
        match &r {
            Ok(n) => note!(Info, "rpcs3.lists", "got a list"; name = name, bytes = n),
            Err(e) => note!(Warn, "rpcs3.lists", "a list was not got"; name = name, error = e),
        }
        r.is_ok()
    };
    let same = |t: &str| serde_json::from_str::<Value>(t).ok().filter(|v| v["games"].is_object()).map(|_| t.to_string()).ok_or_else(|| "there are no games in it".to_string());
    let a = one(CODES, format!("{}/compatibility?patch&api=v1&v=1.2", sites.site), &patches.join(CODES), codes);
    let b = one(CONFIGS, format!("{}/config/?api=v1", sites.config), &lists.join(CONFIGS), same);
    let c = one(RUNS, format!("{}/compatibility?api=v1&export", sites.site), &lists.join(RUNS), runs);
    a && b && c
}

/// What the lists have about one game.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Known {
    /// Its settings, as YAML.
    pub config: String,
    pub runs: u8,
    /// The newest version of it.
    pub newest: String,
}

pub fn known(lists: &Path, wanted: &[&str]) -> HashMap<String, Known> {
    let open = |n: &str| fs::read_to_string(lists.join(n)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).unwrap_or_default();
    let (configs, runs) = (open(CONFIGS), open(RUNS));
    let of = |s: &str| {
        let r = &runs[s];
        Known { config: configs["games"][s]["config"].as_str().unwrap_or_default().into(), runs: r[0].as_u64().unwrap_or(0) as u8, newest: r[1].as_str().unwrap_or_default().into() }
    };
    wanted.iter().map(|s| (s.to_string(), of(s))).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::xbox::tests::{dir, server};

    pub(crate) fn answer(path: &str) -> Option<Vec<u8>> {
        let list = crate::ps3::codes::tests::LIST;
        let sum = Sha256::digest(list.as_bytes()).iter().map(|b| format!("{b:02X}")).collect::<String>();
        let v = match path {
            "/compatibility?patch&api=v1&v=1.2" => serde_json::json!({ "return_code": 0, "version": "1.2", "sha256": sum, "patch": list }),
            "/config/?api=v1" => serde_json::json!({ "games": { "BLUS30443": { "config": "Video:\n  Write Color Buffers: true\n" } } }),
            "/compatibility?api=v1&export" => serde_json::json!({ "return_code": 0, "results": { "BLUS30443": { "status": "Playable", "update": "01.02" }, "BCES00569": { "status": "Intro" } } }),
            _ => return None,
        };
        Some(v.to_string().into_bytes())
    }

    #[test]
    fn the_lists_are_got_and_kept() {
        let (d, p) = (dir("ps3-lists"), dir("ps3-lists-codes"));
        let (base, _) = server(answer);
        assert!(refresh(&Sites { update: base.clone(), site: base.clone(), config: base }, &d, &p));
        assert!(fs::read_to_string(p.join(CODES)).unwrap().starts_with("Version: 1.2"));
        let k = known(&d, &["BLUS30443", "BCES00569", "BLUS00000"]);
        assert_eq!(k["BLUS30443"], Known { config: "Video:\n  Write Color Buffers: true\n".into(), runs: 4, newest: "01.02".into() });
        assert_eq!((k["BCES00569"].runs, k["BLUS00000"].runs), (2, 0));
        // Without a network, or with something else in its place, what is there stays.
        let (odd, _) = server(|_| Some(b"<html>sign in to this network</html>".to_vec()));
        assert!(!refresh(&Sites { update: odd.clone(), site: odd.clone(), config: odd }, &d, &p));
        assert_eq!(known(&d, &["BLUS30443"])["BLUS30443"].runs, 4);
        assert!(codes(r#"{"sha256":"00","patch":"Version: 1.2"}"#).is_err());
    }

    #[test]
    #[ignore = "needs the network"]
    fn the_real_lists_can_be_got() {
        let (d, p) = (dir("ps3-real-lists"), dir("ps3-real-codes"));
        assert!(refresh(&Sites::default(), &d, &p));
        println!("{:?}", known(&d, &["BLUS30443"]));
    }
}
