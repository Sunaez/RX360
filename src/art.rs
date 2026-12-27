//! Downloads artwork that is not already on this PC, from Steam's public store. No account or key.
//! Steam games are looked up by number. Other games are looked up by title, and only the same title,
//! give or take an edition such as "Remastered", is used, because a wrong cover is worse than none.
use crate::library::Game;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

const MAX_BYTES: u64 = 12 << 20;
/// Leave a game alone for a week after finding nothing.
const RETRY: Duration = Duration::from_secs(7 * 86_400);
/// How many games one store request asks about.
const BATCH: usize = 50;

pub struct Found {
    pub target: String,
    pub cover: Option<PathBuf>,
    pub wide: Option<PathBuf>,
}

/// Where to look. Tests point this at a local server.
#[derive(Clone)]
pub struct Sites {
    pub api: String,
    pub store: String,
    pub assets: String,
    pub cdn: String,
}

impl Default for Sites {
    fn default() -> Self {
        Self {
            api: "https://api.steampowered.com".into(),
            store: "https://store.steampowered.com".into(),
            assets: "https://shared.steamstatic.com/store_item_assets".into(),
            cdn: "https://cdn.cloudflare.steamstatic.com".into(),
        }
    }
}

fn steam_id(target: &str) -> Option<u32> {
    target.strip_prefix("steam://rungameid/")?.parse().ok()
}

/// File name for a game's artwork. A person can read it, and so replace the picture.
fn stem(g: &Game) -> String {
    if let Some(id) = steam_id(&g.target) {
        return format!("steam-{id}");
    }
    let slug: String = plain(&g.title).chars().map(|c| if c == ' ' { '-' } else { c }).take(60).collect();
    let hash = g.title.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    format!("{slug}-{:08x}", hash as u32)
}

/// Lower case letters and digits only, single spaces, no trademark signs.
fn plain(title: &str) -> String {
    let s: String = title
        .chars()
        .filter(|c| !matches!(c, '™' | '®' | '©' | '\'' | '’'))
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .flat_map(char::to_lowercase)
        .collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Shops rename games when a new edition comes out. Expects a title that went through `plain`.
fn without_edition(title: &str) -> &str {
    const ENDINGS: [&str; 12] = [
        " remastered",
        " enhanced",
        " enhanced edition",
        " definitive edition",
        " the definitive edition",
        " complete edition",
        " ultimate edition",
        " special edition",
        " anniversary edition",
        " goty edition",
        " game of the year edition",
        " directors cut",
    ];
    // The longest ending that fits, so "the definitive edition" goes as a whole.
    ENDINGS.iter().filter_map(|e| title.strip_suffix(e)).min_by_key(|t| t.len()).unwrap_or(title)
}

fn saved(dir: &Path, stem: &str, kind: &str) -> Option<PathBuf> {
    ["jpg", "png"].iter().map(|e| dir.join(format!("{stem}-{kind}.{e}"))).find(|p| p.is_file())
}

/// Fill in artwork saved earlier. Returns the games that still lack some.
pub fn use_saved(dir: &Path, games: &mut [Game]) -> Vec<Game> {
    let mut missing = vec![];
    for g in games {
        let s = stem(g);
        g.cover = g.cover.take().or_else(|| saved(dir, &s, "cover"));
        g.wide = g.wide.take().or_else(|| saved(dir, &s, "wide"));
        if g.cover.is_none() || g.wide.is_none() {
            missing.push(g.clone());
        }
    }
    missing
}

/// Forget which games had no artwork, so the next search asks again.
pub fn retry_all(dir: &Path) {
    for p in fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
        if p.extension().is_some_and(|e| e == "none") {
            let _ = fs::remove_file(p);
        }
    }
}

enum Fail {
    /// The site answered, and has no such thing.
    Missing,
    /// Offline or a server problem; worth another go next time.
    Trouble,
}

struct Client {
    http: ureq::Agent,
    sites: Sites,
}

impl Client {
    fn new(sites: Sites) -> Self {
        let tls = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build();
        let config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(20))).user_agent("Metro360").tls_config(tls).build();
        Self { http: config.into(), sites }
    }

    fn get(&self, url: &str, query: &[(&str, &str)]) -> Result<Vec<u8>, Fail> {
        let r = self.http.get(url).query_pairs(query.iter().copied()).call();
        let mut r = r.map_err(|e| match e {
            ureq::Error::StatusCode(400 | 403 | 404 | 410) => Fail::Missing,
            e => {
                eprintln!("artwork: {e}");
                Fail::Trouble
            }
        })?;
        r.body_mut().with_config().limit(MAX_BYTES).read_to_vec().map_err(|_| Fail::Trouble)
    }

    fn json(&self, url: &str, query: &[(&str, &str)]) -> Result<Value, Fail> {
        serde_json::from_slice(&self.get(url, query)?).map_err(|_| Fail::Trouble)
    }

    /// The store's own list of picture addresses. Newer games have addresses that cannot be guessed.
    fn listed(&self, ids: &[u32]) -> Result<HashMap<u32, Urls>, Fail> {
        let ask = json!({
            "ids": ids.iter().map(|i| json!({ "appid": i })).collect::<Vec<_>>(),
            "context": { "language": "english", "country_code": "US" },
            "data_request": { "include_assets": true },
        });
        let v = self.json(&format!("{}/IStoreBrowseService/GetItems/v1/", self.sites.api), &[("input_json", &ask.to_string())])?;
        Ok(v["response"]["store_items"].as_array().into_iter().flatten().filter_map(|i| self.urls(i)).collect())
    }

    fn urls(&self, item: &Value) -> Option<(u32, Urls)> {
        let a = &item["assets"];
        let format = a["asset_url_format"].as_str()?;
        let url = |k: &str| Some(format!("{}/{}", self.sites.assets, format.replace("${FILENAME}", a[k].as_str().filter(|s| !s.is_empty())?)));
        let all = |keys: &[&str]| keys.iter().filter_map(|k| url(k)).collect();
        Some((item["appid"].as_u64()? as u32, Urls { cover: all(&["library_capsule_2x", "library_capsule"]), wide: all(&["main_capsule_2x", "main_capsule", "header"]) }))
    }

    /// The addresses every older game uses.
    fn guessed(&self, id: u32) -> Urls {
        let at = |f: &str| format!("{}/steam/apps/{id}/{f}", self.sites.cdn);
        Urls { cover: vec![at("library_600x900_2x.jpg"), at("library_600x900.jpg")], wide: vec![at("capsule_616x353.jpg"), at("header.jpg")] }
    }

    fn find(&self, title: &str) -> Result<u32, Fail> {
        let v = self.json(&format!("{}/api/storesearch/", self.sites.store), &[("term", title), ("l", "english"), ("cc", "US")])?;
        let want = plain(title);
        let items = v["items"].as_array().ok_or(Fail::Trouble)?;
        let named = |f: &dyn Fn(&str) -> bool| items.iter().find(|i| i["name"].as_str().is_some_and(|n| f(&plain(n))));
        let hit = named(&|n| n == want).or_else(|| named(&|n| without_edition(n) == without_edition(&want)));
        hit.and_then(|i| i["id"].as_u64()).map(|i| i as u32).ok_or(Fail::Missing)
    }

    /// Save the first address that gives a real picture.
    fn save(&self, urls: &[String], to: &Path) -> Result<PathBuf, Fail> {
        let mut worst = Fail::Missing;
        for u in urls {
            match self.get(u, &[]) {
                Ok(b) => {
                    let ext = match image::guess_format(&b) {
                        Ok(image::ImageFormat::Jpeg) => "jpg",
                        Ok(image::ImageFormat::Png) => "png",
                        _ => continue,
                    };
                    let size = image::ImageReader::new(std::io::Cursor::new(&b)).with_guessed_format().ok().and_then(|r| r.into_dimensions().ok());
                    if size.is_none_or(|(w, h)| w < 100 || h < 100) {
                        continue;
                    }
                    let path = to.with_extension(ext);
                    let tmp = to.with_extension("part");
                    if fs::write(&tmp, &b).and_then(|_| fs::rename(&tmp, &path)).is_ok() {
                        return Ok(path);
                    }
                    return Err(Fail::Trouble);
                }
                Err(Fail::Trouble) => worst = Fail::Trouble,
                Err(Fail::Missing) => {}
            }
        }
        Err(worst)
    }

    fn fetch(&self, dir: &Path, g: &Game, listed: &HashMap<u32, Urls>) -> Option<Found> {
        let s = stem(g);
        let none = dir.join(format!("{s}.none"));
        let looked = fs::metadata(&none).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        if looked.is_some_and(|t| t < RETRY) {
            return None;
        }
        let (id, mut trouble) = match steam_id(&g.target).map_or_else(|| self.find(&g.title), Ok) {
            Ok(id) => (Some(id), false),
            Err(Fail::Missing) => (None, false),
            Err(Fail::Trouble) => (None, true),
        };
        let mut found = Found { target: g.target.clone(), cover: None, wide: None };
        if let Some(id) = id {
            let mut urls = match listed.get(&id) {
                Some(u) => u.clone(),
                None => self.listed(&[id]).ok().and_then(|mut m| m.remove(&id)).unwrap_or_default(),
            };
            let old = self.guessed(id);
            urls.cover.extend(old.cover);
            urls.wide.extend(old.wide);
            let mut save = |have: &Option<PathBuf>, urls: &[String], kind: &str| {
                if have.is_some() {
                    return None;
                }
                // Names can contain dots, and `with_extension` would cut there.
                let r = self.save(urls, &dir.join(format!("{s}-{kind}.x")));
                trouble |= matches!(r, Err(Fail::Trouble));
                r.ok()
            };
            found.cover = save(&g.cover, &urls.cover, "cover");
            found.wide = save(&g.wide, &urls.wide, "wide");
        }
        if !trouble && (g.cover.is_none() && found.cover.is_none() || g.wide.is_none() && found.wide.is_none()) {
            let _ = fs::write(none, "");
        }
        (found.cover.is_some() || found.wide.is_some()).then_some(found)
    }
}

#[derive(Clone, Default)]
struct Urls {
    cover: Vec<String>,
    wide: Vec<String>,
}

/// Look for everything `games` lacks, reporting each success. Returns when done.
/// `send` returns false to stop.
pub fn download(sites: Sites, dir: &Path, games: Vec<Game>, send: impl Fn(Found) -> bool + Sync) {
    if games.is_empty() || fs::create_dir_all(dir).is_err() {
        return;
    }
    let client = Client::new(sites);
    let ids: Vec<u32> = games.iter().filter_map(|g| steam_id(&g.target)).collect();
    let mut listed = HashMap::new();
    for ids in ids.chunks(BATCH) {
        listed.extend(client.listed(ids).unwrap_or_default());
    }
    let (tx, jobs) = mpsc::channel();
    games.into_iter().for_each(|g| drop(tx.send(g)));
    drop(tx);
    let jobs = Arc::new(Mutex::new(jobs));
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                loop {
                    let Ok(g) = jobs.lock().unwrap().recv() else { return };
                    if let Some(f) = client.fetch(dir, &g, &listed)
                        && !send(f)
                    {
                        // Closing: empty the queue so the other threads stop too.
                        while jobs.lock().unwrap().try_recv().is_ok() {}
                        return;
                    }
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};

    /// A pretend Steam: answers from a function and records what was asked.
    fn server(answer: impl Fn(&str) -> Option<Vec<u8>> + Send + 'static) -> (Sites, Arc<Mutex<Vec<String>>>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let log = Arc::new(Mutex::new(vec![]));
        let seen = log.clone();
        std::thread::spawn(move || {
            for c in l.incoming().flatten() {
                let mut r = BufReader::new(c);
                let mut line = String::new();
                r.read_line(&mut line).unwrap();
                let mut h = String::new();
                while r.read_line(&mut h).is_ok_and(|n| n > 2) {
                    h.clear();
                }
                let path = line.split(' ').nth(1).unwrap().to_string();
                let (code, body) = answer(&path).map_or(("404 Not Found", vec![]), |b| ("200 OK", b));
                seen.lock().unwrap().push(path);
                let mut c = r.into_inner();
                let _ = write!(c, "HTTP/1.1 {code}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = c.write_all(&body);
            }
        });
        (Sites { api: format!("{base}/api"), store: format!("{base}/store"), assets: format!("{base}/assets"), cdn: format!("{base}/cdn") }, log)
    }
    fn jpeg() -> Vec<u8> {
        let mut b = std::io::Cursor::new(vec![]);
        image::RgbImage::new(120, 180).write_to(&mut b, image::ImageFormat::Jpeg).unwrap();
        b.into_inner()
    }
    fn game(title: &str, target: &str) -> Game {
        Game { title: title.into(), target: target.into(), args: String::new(), cover: None, wide: None, last_played: 0 }
    }
    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("metro360-art-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }
    fn run(sites: &Sites, dir: &Path, games: &mut [Game]) -> usize {
        let missing = use_saved(dir, games);
        let n = Mutex::new(0);
        download(sites.clone(), dir, missing, |_| {
            *n.lock().unwrap() += 1;
            true
        });
        use_saved(dir, games);
        n.into_inner().unwrap()
    }

    #[test]
    fn finds_steam_games_listed_and_old_style() {
        let pic = jpeg();
        let (sites, log) = server(move |p| {
            if p.starts_with("/api/IStoreBrowseService") {
                let v = json!({"response": {"store_items": [{"appid": 77, "success": 1, "assets": {
                    "asset_url_format": "steam/apps/77/${FILENAME}?t=1", "library_capsule": "abc/library_capsule.jpg", "main_capsule": "def/capsule.jpg"
                }}]}});
                return Some(v.to_string().into_bytes());
            }
            let good = ["/assets/steam/apps/77/abc/library_capsule.jpg?t=1", "/assets/steam/apps/77/def/capsule.jpg?t=1", "/cdn/steam/apps/5/library_600x900.jpg", "/cdn/steam/apps/5/header.jpg"];
            good.contains(&p).then(|| pic.clone())
        });
        let d = dir("steam");
        let mut g = [game("New", "steam://rungameid/77"), game("Old", "steam://rungameid/5")];
        assert_eq!(run(&sites, &d, &mut g), 2);
        assert!(g.iter().all(|g| g.cover.is_some() && g.wide.is_some()), "{g:?}");
        let asked = log.lock().unwrap().len();
        assert_eq!(run(&sites, &d, &mut [game("New", "steam://rungameid/77")]), 0);
        assert_eq!(log.lock().unwrap().len(), asked, "saved artwork needs no network");
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn other_games_need_an_exact_title() {
        let pic = jpeg();
        let (sites, _) = server(move |p| {
            if p.starts_with("/store/api/storesearch") {
                let v = json!({"total": 2, "items": [{"name": "Halo Wars: Soundtrack", "id": 9}, {"name": "HALO™ Wars", "id": 8}]});
                return Some(v.to_string().into_bytes());
            }
            p.starts_with("/cdn/steam/apps/").then(|| pic.clone())
        });
        let d = dir("title");
        let mut g = [game("Halo Wars", r"C:\Games\hw.exe"), game("Halo", r"C:\Games\halo.exe")];
        assert_eq!(run(&sites, &d, &mut g), 1);
        assert!(g[0].cover.is_some() && g[1].cover.is_none());
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn remembers_nothing_found_but_retries_after_trouble() {
        let (sites, log) = server(|_| None);
        let d = dir("none");
        run(&sites, &d, &mut [game("X", "steam://rungameid/1")]);
        let asked = log.lock().unwrap().len();
        run(&sites, &d, &mut [game("X", "steam://rungameid/1")]);
        // The list is asked for again, the pictures are not.
        assert_eq!(log.lock().unwrap().len(), asked + 1);
        retry_all(&d);
        run(&sites, &d, &mut [game("X", "steam://rungameid/1")]);
        assert!(log.lock().unwrap().len() > asked + 2);

        let gone = Sites { api: "http://127.0.0.1:1".into(), store: "http://127.0.0.1:1".into(), assets: "http://127.0.0.1:1".into(), cdn: "http://127.0.0.1:1".into() };
        run(&gone, &d, &mut [game("Y", "steam://rungameid/2")]);
        assert!(!d.join("steam-2.none").exists(), "being offline must not count as no artwork");
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn refuses_things_that_are_not_pictures() {
        let (sites, _) = server(|p| p.starts_with("/cdn").then(|| b"<html>sign in to this wifi</html>".to_vec()));
        let d = dir("html");
        let mut g = [game("X", "steam://rungameid/3")];
        assert_eq!(run(&sites, &d, &mut g), 0);
        assert!(g[0].cover.is_none());
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn editions_count_as_the_same_game_but_sequels_do_not() {
        let same = |a: &str, b: &str| without_edition(&plain(a)) == without_edition(&plain(b));
        assert!(same("The Witcher 3: Wild Hunt", "The Witcher 3: Wild Hunt — Remastered"));
        assert!(same("Grand Theft Auto: Vice City", "Grand Theft Auto: Vice City – The Definitive Edition"));
        assert!(!same("The Witcher 3: Wild Hunt", "The Witcher 3: Wild Hunt — Remastered Soundtrack"));
        assert!(!same("Portal", "Portal 2"));
    }

    #[test]
    fn file_names_are_safe() {
        let s = stem(&game(r"..\Evil: Game / 2.0?", "x.exe"));
        assert!(s.starts_with("evil-game-2-0-") && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'), "{s}");
        assert_ne!(stem(&game("ゲーム", "a")), stem(&game("歌", "a")));
    }

    /// Uses the network: `cargo test real_steam -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_steam() {
        let d = dir("real");
        let mut g = [
            game("Portal 2", "steam://rungameid/620"),
            game("Counter-Strike 2", "steam://rungameid/730"),
            game("ELDEN RING NIGHTREIGN", "steam://rungameid/2622380"),
            game("Hollow Knight: Silksong", "steam://rungameid/1030300"),
            game("Halo Infinite", "halo.exe"),
            game("The Witcher 3: Wild Hunt", "witcher3.exe"),
            game("No Such Game Zzyzx", "x.exe"),
        ];
        run(&Sites::default(), &d, &mut g);
        for g in &g {
            let size = |p: &Option<PathBuf>| p.as_ref().map(|p| image::image_dimensions(p).unwrap());
            println!("{}: cover {:?}, wide {:?}", g.title, size(&g.cover), size(&g.wide));
        }
        println!("{}", d.display());
        assert!(g[..6].iter().all(|g| g.cover.is_some() && g.wide.is_some()));
        assert!(g[6].cover.is_none() && g[6].wide.is_none());
    }
}
