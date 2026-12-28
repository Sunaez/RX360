//! Gets the pages of the wiki for the games that are here, and keeps them, so that starting a game never
//! waits for the network.
use super::{
    names::Known,
    wiki::{self, Page, Sure},
};
use crate::{library::unix_now, note};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

const FRESH: u64 = 7 * 86_400;
const MOST: u64 = 4 << 20;
/// The first page of the wiki, with the list of all games.
const HOME: &str = "Home";

/// What is asked for a game: its target, its ID or 0, and all its names, the best first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wanted {
    pub target: String,
    pub id: u32,
    pub names: Vec<String>,
}

impl Wanted {
    pub fn new(target: &str, id: u32, known: Option<&Known>, other: &[&str]) -> Self {
        let mut names: Vec<String> = known.iter().map(|k| k.title.clone()).chain(other.iter().map(|o| o.to_string())).filter(|n| !n.is_empty()).collect();
        let mut seen = std::collections::HashSet::new();
        names.retain(|n| seen.insert(n.to_lowercase()));
        Self { target: target.into(), id, names }
    }
}

/// What came of looking for a game's page.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Found {
    /// In Unix seconds.
    at: u64,
    /// The name of the page, and what the game is called there. Empty if it has none.
    page: String,
    title: String,
    sure: bool,
}

pub struct Pages {
    dir: PathBuf,
    all: BTreeMap<String, Found>,
}

/// A page of a game, ready to be used.
#[derive(Clone, Debug, PartialEq)]
pub struct Read {
    pub page: Arc<Page>,
    /// What the game is called there, if that says more than what it is called here.
    pub title: Option<String>,
    /// Where a person can read it.
    pub address: String,
}

/// The name of a page as a file. Only what is safe in one, in every system.
fn file(page: &str) -> String {
    let plain: String = page.chars().map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_') { c } else { '_' }).take(100).collect();
    let sum = page.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    format!("{plain}-{:06x}.md", sum & 0xFF_FFFF)
}

fn encode(page: &str) -> String {
    page.bytes().map(|b| if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// `None` if there is no such page.
fn get(site: &str, page: &str) -> Result<Option<String>, String> {
    match crate::art::agent(20).get(format!("{site}/{}.md", encode(page))).call() {
        Ok(mut r) => r.body_mut().with_config().limit(MOST).read_to_vec().map(|b| Some(String::from_utf8_lossy(&b).into_owned())).map_err(|e| e.to_string()),
        Err(ureq::Error::StatusCode(404)) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

impl Pages {
    /// What was kept in `cache`.
    pub fn open(cache: &Path) -> Self {
        let dir = cache.join("wiki");
        let all = fs::read(dir.join("pages.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { dir, all }
    }

    /// The page of a game, if it was found before. No network access.
    pub fn read(&self, target: &str) -> Option<Read> {
        let f = self.all.get(target).filter(|f| !f.page.is_empty())?;
        let text = fs::read_to_string(self.dir.join(file(&f.page))).ok()?;
        let title = (!f.sure).then(|| f.title.clone());
        Some(Read { page: Arc::new(wiki::read(&text)), title, address: format!("https://github.com/A1eNaz/Xenia-Game-Settings/wiki/{}", encode(&f.page)) })
    }

    fn keep(&self, page: &str, text: &str) -> Result<(), String> {
        let to = self.dir.join(file(page));
        let new = to.with_extension("new");
        fs::write(&new, text).and_then(|()| fs::rename(&new, &to)).map_err(|e| e.to_string())
    }

    /// Get the pages of these games, except for those looked for lately. Returns the targets
    /// something has changed for.
    pub fn update(&mut self, site: &str, games: &[Wanted]) -> Vec<String> {
        let now = unix_now();
        let old: Vec<&Wanted> = games.iter().filter(|g| self.all.get(&g.target).is_none_or(|f| now > f.at + FRESH)).collect();
        if old.is_empty() {
            return vec![];
        }
        if let Err(e) = fs::create_dir_all(&self.dir) {
            note!(Warn, "xbox.wiki", "the folder for pages cannot be made"; error = e);
            return vec![];
        }
        let home = match get(site, HOME) {
            Ok(Some(t)) => t,
            r => {
                // What is here still works, and so does everything without it.
                note!(Warn, "xbox.wiki", "the list of games could not be fetched"; error = r.err().unwrap_or("there is none".into()));
                return vec![];
            }
        };
        let index = wiki::index(&home);
        note!(Info, "xbox.wiki", "got the list of games"; listed = index.len(), looking_for = old.len());
        let mut changed = vec![];
        for g in old {
            let names: Vec<&str> = g.names.iter().map(String::as_str).collect();
            let name = names.first().copied().unwrap_or_default();
            let Some((one, sure)) = wiki::find(&index, &names) else {
                note!(Info, "xbox.wiki", "a game has no page"; game = g.target, name = name);
                if self.all.insert(g.target.clone(), Found { at: now, ..Default::default() }).is_some_and(|f| !f.page.is_empty()) {
                    changed.push(g.target.clone());
                }
                continue;
            };
            let mut text = Ok(None);
            let mut place = String::new();
            for p in wiki::places(&one.0, &one.1) {
                text = get(site, &p);
                place = p;
                if !matches!(text, Ok(None)) {
                    break;
                }
            }
            let text = match text {
                Ok(Some(t)) => t,
                r => {
                    note!(Warn, "xbox.wiki", "a page could not be fetched"; game = g.target, page = one.1, error = r.err().unwrap_or("it is not there".into()));
                    continue;
                }
            };
            let page = wiki::read(&text);
            // A short name could be short for something else. The page often says which game it means.
            if sure == Sure::Short && !page.ids.is_empty() && g.id != 0 && !page.ids.contains(&g.id) {
                note!(Info, "xbox.wiki", "a page is about another game"; game = g.target, name = name, page = one.1);
                self.all.insert(g.target.clone(), Found { at: now, ..Default::default() });
                continue;
            }
            if let Err(e) = self.keep(&place, &text) {
                note!(Warn, "xbox.wiki", "a page could not be kept"; page = place, error = e);
                continue;
            }
            let left = page.left.iter().map(|l| format!("{:?}", l.0)).collect::<Vec<_>>().join(",");
            note!(Info, "xbox.wiki", "got the page of a game"; game = g.target, name = name, page = place, sure = sure == Sure::Same, used = page.good.len(), frame_rates = page.frames.len(), left_out = left);
            self.all.insert(g.target.clone(), Found { at: now, page: place, title: one.0.clone(), sure: sure == Sure::Same });
            changed.push(g.target.clone());
        }
        if let Err(e) = crate::library::save(&self.dir.join("pages.json"), &self.all) {
            note!(Warn, "xbox.wiki", "the list of pages could not be kept"; error = e);
        }
        changed
    }

    /// Look for all of them again next time.
    pub fn forget(cache: &Path) {
        let mut p = Self::open(cache);
        p.all.values_mut().for_each(|f| f.at = 0);
        let _ = crate::library::save(&p.dir.join("pages.json"), &p.all);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{log::tests::said, xbox::{names, tests::{dir, server}}};

    const LIST: &str = "## ![](https://x/y.png) [Some Game 3](https://github.com/A1eNaz/Xenia-Game-Settings/wiki/Some-Game-3)\n\
                        ## ![](https://x/y.png) [Never Read](https://github.com/A1eNaz/Xenia-Game-Settings/wiki/NEVER%20Read)\n\
                        ## ![](https://x/y.png) [Great Big Thing 2](https://github.com/A1eNaz/Xenia-Game-Settings/wiki/Great-Big-Thing-2)\n\
                        ## ![](https://x/y.png) [Lost](https://github.com/A1eNaz/Xenia-Game-Settings/wiki/Lost)\n";

    fn site() -> (String, Arc<std::sync::Mutex<Vec<String>>>) {
        server(|p| {
            Some(match p {
                "/Home.md" => LIST.as_bytes().to_vec(),
                "/Some-Game-3.md" | "/Great-Big-Thing-2.md" => wiki::tests::PAGE.as_bytes().to_vec(),
                "/Never-Read.md" => b"### Recommended Settings\nvsync = false\n(Fixes it.)\n".to_vec(),
                _ => return None,
            })
        })
    }
    fn want(target: &str, id: u32, names: &[&str]) -> Wanted {
        Wanted::new(target, id, None, names)
    }

    #[test]
    fn pages_are_fetched_once_and_read_from_then_on() {
        let (d, (site, asked)) = (dir("pages"), site());
        let games = [want("xenia:4D5307E6", 0x4D53_07E6, &["SOME GAME III"]), want("xenia:1", 1, &["Never Read"]), want("xenia:2", 2, &["Unheard Of"]), want("xenia:3", 3, &["Lost"])];
        let mut p = Pages::open(&d);
        assert!(p.read("xenia:4D5307E6").is_none());
        assert_eq!(p.update(&site, &games), ["xenia:4D5307E6", "xenia:1"]);
        assert_eq!(asked.lock().unwrap()[..], ["/Home.md", "/Some-Game-3.md", "/NEVER-Read.md", "/Never-Read.md", "/Lost.md"]);
        let r = p.read("xenia:4D5307E6").unwrap();
        assert_eq!((r.page.good.len(), r.title, r.address.as_str()), (6, None, "https://github.com/A1eNaz/Xenia-Game-Settings/wiki/Some-Game-3"));
        assert!(p.read("xenia:2").is_none());
        let lines = said();
        assert!(lines.iter().any(|l| l.contains(r#""a game has no page" game=xenia:2 name="Unheard Of""#)), "{lines:#?}");
        assert!(lines.iter().any(|l| l.contains(r#""a page could not be fetched" game=xenia:3 page=Lost error="it is not there""#)));
        assert!(lines.iter().any(|l| l.contains(r#"page=Some-Game-3 sure=true used=6 frame_rates=2 left_out=Instead,Keys,Online"#)));

        // Kept for a week, all but the one that did not work.
        let mut p = Pages::open(&d);
        assert!(p.read("xenia:1").is_some());
        asked.lock().unwrap().clear();
        assert!(p.update(&site, &games).is_empty());
        assert_eq!(asked.lock().unwrap()[..], ["/Home.md", "/Lost.md"]);
        Pages::forget(&d);
        assert_eq!(Pages::open(&d).update(&site, &games).len(), 2);
    }

    #[test]
    fn a_short_name_has_to_be_of_the_same_game() {
        let (d, (site, _)) = (dir("pages-short"), site());
        let mut p = Pages::open(&d);
        // The page is about 4D5307E6 and 4D53880C.
        assert_eq!(p.update(&site, &[want("a", 0x4D53_880C, &["GBT 2"]), want("b", 0x1234_5678, &["GBT 2"]), want("c", 0, &["Great Big Thing II"])]), ["a", "c"]);
        assert_eq!(p.read("a").unwrap().title.as_deref(), Some("Great Big Thing 2"), "a better name than the short one");
        assert!(p.read("b").is_none() && p.read("c").unwrap().title.is_none());
        assert!(said().iter().any(|l| l.contains("a page is about another game")));
    }

    #[test]
    fn without_a_network_what_is_here_stays() {
        let (d, (good, _)) = (dir("pages-off"), site());
        let games = [want("xenia:1", 1, &["Never Read"])];
        Pages::open(&d).update(&good, &games);
        Pages::forget(&d);
        let mut p = Pages::open(&d);
        assert!(p.update("http://127.0.0.1:9", &games).is_empty());
        assert!(p.read("xenia:1").is_some());
        assert!(said().iter().any(|l| l.starts_with("WARN  xbox.wiki") && l.contains("the list of games could not be fetched")));
    }

    #[test]
    fn names_of_pages_become_safe_files() {
        assert_ne!(file("a:b"), file("a?b"));
        assert!(file("../../x").chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.')) && !file("..").starts_with('.'));
        assert_eq!(encode("The-Amazing-Spider‐Man's"), "The-Amazing-Spider%E2%80%90Man%27s");
        let known = names::tests::names();
        let w = Wanted::new("t", 1, known.get(0x4D53_07E6).map(|k| &**k), &["some game 3", "", "Halo3_NTSC"]);
        assert_eq!(w.names, ["Some Game 3", "Halo3_NTSC"]);
    }
}
