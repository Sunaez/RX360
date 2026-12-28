//! What Xbox 360 games are called, and who made them, from x360db:
//! https://github.com/xenia-manager/x360db. Each PC gets the list for itself when it has such games;
//! RX360 does not contain it.
use crate::{library::Info, note};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    sync::Arc,
    time::{Duration, SystemTime},
};

pub const SITE: &str = "https://raw.githubusercontent.com/xenia-manager/x360db/main";
const FILE: &str = "names.json";
/// It hardly changes: there are no new games.
const FRESH: Duration = Duration::from_secs(60 * 86_400);
/// The list is about 2 MB. Much more than that would be something else.
const MOST: u64 = 30 << 20;

/// A game of the list, as it is written there. Not all have everything.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Row {
    id: String,
    alternative_id: Option<Vec<String>>,
    title: String,
    genre: Option<Vec<String>>,
    developer: Option<String>,
    release_date: Option<String>,
}

#[derive(Debug, PartialEq)]
pub struct Known {
    pub title: String,
    /// All the title IDs it goes by, its main one first. That is where its pictures are.
    pub ids: Vec<u32>,
    pub info: Arc<Info>,
}

#[derive(Debug, Default)]
pub struct Names(BTreeMap<u32, Arc<Known>>);

fn id(s: &str) -> Option<u32> {
    (s.len() == 8).then(|| u32::from_str_radix(s, 16).ok()).flatten().filter(|i| *i != 0)
}

impl Names {
    pub fn read(json: &[u8]) -> Result<Self, String> {
        let rows: Vec<Row> = serde_json::from_slice(json).map_err(|e| e.to_string())?;
        let mut all = BTreeMap::new();
        for r in rows {
            let title = r.title.split_whitespace().collect::<Vec<_>>().join(" ");
            let ids: Vec<u32> = std::iter::once(&r.id).chain(r.alternative_id.iter().flatten()).filter_map(|i| id(i)).collect();
            if title.is_empty() || ids.is_empty() {
                continue;
            }
            // "2007-09-25", or only a part of it.
            let year = r.release_date.as_deref().and_then(|d| d.split(|c: char| !c.is_ascii_digit()).find(|p| p.len() == 4)?.parse().ok());
            let by = r.developer.unwrap_or_default().trim().to_string();
            let info = Arc::new(Info { genres: r.genre.into_iter().flatten().map(|g| g.trim().to_string()).filter(|g| !g.is_empty()).collect(), by, year, about: String::new() });
            let known = Arc::new(Known { title, ids: ids.clone(), info });
            for (n, i) in ids.into_iter().enumerate() {
                // Its own ID says more than being mentioned as that of another.
                if n == 0 {
                    all.insert(i, known.clone());
                } else {
                    all.entry(i).or_insert_with(|| known.clone());
                }
            }
        }
        if all.is_empty() { Err("there is nothing in it".into()) } else { Ok(Self(all)) }
    }

    pub fn get(&self, id: u32) -> Option<&Arc<Known>> {
        self.0.get(&id)
    }

    /// The game with this name, if there is just one: for files that do not say what they are.
    pub fn by_name(&self, name: &str) -> Option<&Arc<Known>> {
        let want = super::wiki::tight(&super::wiki::words(name));
        let mut hits = self.0.values().filter(|k| !want.is_empty() && super::wiki::tight(&super::wiki::words(&k.title)) == want);
        let first = hits.next()?;
        hits.all(|h| h.ids == first.ids).then_some(first)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }
}

/// The list as it was kept, and whether it is time for a new one.
pub fn kept(cache: &Path) -> (Names, bool) {
    let file = cache.join(FILE);
    let Ok(b) = fs::read(&file) else { return (Names::default(), true) };
    let age = fs::metadata(&file).and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok());
    match Names::read(&b) {
        Ok(n) => (n, age.is_some_and(|a| a > FRESH)),
        Err(e) => {
            note!(Warn, "xbox.names", "the kept list of names is damaged, so it is fetched again"; error = e);
            (Names::default(), true)
        }
    }
}

/// Get the list, and keep it if it is one.
pub fn fetch(site: &str, cache: &Path) -> Option<Names> {
    let get = || {
        let mut r = crate::art::agent(60).get(format!("{site}/games.json")).call().map_err(|e| e.to_string())?;
        let b = r.body_mut().with_config().limit(MOST).read_to_vec().map_err(|e| e.to_string())?;
        let names = Names::read(&b)?;
        let new = cache.join("names.new");
        fs::create_dir_all(cache).and_then(|()| fs::write(&new, &b)).and_then(|()| fs::rename(&new, cache.join(FILE))).map_err(|e| e.to_string())?;
        Ok::<_, String>(names)
    };
    match get() {
        Ok(n) => {
            note!(Info, "xbox.names", "got the list of names"; games = n.len());
            Some(n)
        }
        Err(e) => {
            note!(Warn, "xbox.names", "the list of names could not be fetched"; site = site, error = e);
            None
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{log::tests::said, xbox::tests::{dir, server}};

    pub(crate) const LIST: &str = r#"[
        {"id": "4D5307E6", "alternative_id": ["4D53082A", "bad"], "title": " Some  Game 3", "genre": ["Shooter", ""], "developer": " Someone ", "release_date": "2007-09-25"},
        {"id": "4D53082A", "title": "Its Beta"},
        {"id": "415607E6", "alternative_id": null, "title": "Never Read"},
        {"id": "11111111", "title": "Twins"}, {"id": "22222222", "title": "Twins!"},
        {"id": "00000000", "title": "Nothing"}, {"id": "33333333", "title": "  "}
    ]"#;

    pub(crate) fn names() -> Names {
        Names::read(LIST.as_bytes()).unwrap()
    }

    #[test]
    fn games_are_known_by_all_their_ids() {
        let n = names();
        let k = n.get(0x4D53_07E6).unwrap();
        assert_eq!((k.title.as_str(), &k.ids[..]), ("Some Game 3", &[0x4D53_07E6, 0x4D53_082A][..]));
        assert_eq!(*k.info, Info { genres: vec!["Shooter".into()], by: "Someone".into(), year: Some(2007), about: String::new() });
        assert_eq!(n.get(0x4D53_082A).unwrap().title, "Its Beta", "a game of its own comes before a mention");
        assert!(n.get(0).is_none() && n.get(0x3333_3333).is_none());
        assert_eq!(n.by_name("some game III").unwrap().ids[0], 0x4D53_07E6);
        assert!(n.by_name("twins").is_none(), "it could be either");
        assert!(n.by_name("").is_none() && n.by_name("Some Game").is_none());
    }

    #[test]
    fn what_is_no_list_is_not_kept() {
        for bad in ["", "404: Not Found", "{}", "[]", "[1]"] {
            assert!(Names::read(bad.as_bytes()).is_err(), "{bad}");
        }
        let (d, (site, asked)) = (dir("names-bad"), server(|p| (p == "/games.json").then(|| b"<html>".to_vec())));
        assert!(fetch(&site, &d).is_none() && kept(&d).0.len() == 0);
        assert!(said().iter().any(|l| l.starts_with("WARN  xbox.names") && l.contains("could not be fetched")));
        assert_eq!(asked.lock().unwrap().len(), 1);
    }

    #[test]
    fn the_list_is_fetched_once_and_then_kept() {
        let (d, (site, _)) = (dir("names"), server(|p| (p == "/games.json").then(|| LIST.as_bytes().to_vec())));
        assert!(kept(&d).1, "there is none yet");
        assert_eq!(fetch(&site, &d).unwrap().len(), 5);
        let (n, old) = kept(&d);
        assert_eq!((n.len(), old), (5, false));
        fs::write(d.join(FILE), "{").unwrap();
        assert!(kept(&d).1);
        assert!(said().iter().any(|l| l.contains("the kept list of names is damaged")));
    }

    /// Reads the real list: RX360_X360DB=file cargo test whole_x360db -- --ignored --nocapture
    #[test]
    #[ignore]
    fn the_whole_x360db_makes_sense() {
        let n = Names::read(&fs::read(std::env::var("RX360_X360DB").expect("RX360_X360DB")).unwrap()).unwrap();
        let of = |i| n.get(i).map(|k| k.title.as_str());
        println!("{} ids; {:?} {:?}", n.len(), of(0x4D53_07E6), n.get(0x4D53_07E6));
        assert!(n.len() > 5000 && of(0x4D53_07E6) == Some("Halo 3"));
    }
}
