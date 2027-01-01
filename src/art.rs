//! Downloads artwork that is not already on this PC, from Steam's public store, which needs no account
//! or key, and from SteamGridDB, which needs the user's own key.
//! Steam games are looked up by number. Other games are looked up by title, and only the same title,
//! give or take an edition such as "Remastered", is used, because a wrong cover is worse than none.
use crate::{
    achievements, friends,
    gamer::Folder,
    library::{Game, Info, Source},
    note,
    picker::{Ask, Kind, Match, Pic, Reply},
    state::Profile,
};
use serde_json::{Value, json};
use sha2::Digest;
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

/// The checksums of the pictures that x360db has where it has none: the box, and the background.
const NO_BOX: [&str; 2] = ["d0e91a0dc9b8c45aa0dba5f130da50286127ee02c06c4ae6e7bf957895ec98be", "cf85823563d0a25a3423904a1215e09e54dc91292f7082b339cb677f356bc75e"];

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
    pub grid: String,
    pub community: String,
    /// x360db, with the boxes of Xbox 360 games.
    pub xbox: String,
    /// The boxes of PS2 games, by their numbers.
    pub ps2: String,
    /// The boxes of PS3 games.
    pub ps3: String,
}

impl Default for Sites {
    fn default() -> Self {
        Self {
            api: "https://api.steampowered.com".into(),
            store: "https://store.steampowered.com".into(),
            assets: "https://shared.steamstatic.com/store_item_assets".into(),
            cdn: "https://cdn.cloudflare.steamstatic.com".into(),
            grid: "https://www.steamgriddb.com/api/v2".into(),
            community: "https://steamcommunity.com".into(),
            xbox: crate::xbox::names::SITE.into(),
            ps2: "https://raw.githubusercontent.com/xlenore/ps2-covers/main/covers/default".into(),
            ps3: "https://art.gametdb.com/ps3/cover".into(),
        }
    }
}

fn steam_id(target: &str) -> Option<u32> {
    target.strip_prefix("steam://rungameid/")?.parse().ok()
}

/// Where the box of a PS3 game could be. The third letter of its number tells where it was sold.
fn ps3_boxes(site: &str, serial: &str) -> Vec<String> {
    let own = match serial.as_bytes().get(2) {
        Some(b'E') => "EN",
        Some(b'J') => "JA",
        _ => "US",
    };
    [own, "US", "EN", "JA"].iter().enumerate().filter(|(i, c)| *i == 0 || **c != own).map(|(_, c)| format!("{site}/{c}/{serial}.jpg")).collect()
}

/// File name for a game's artwork. A person can read it, and so replace the picture.
fn stem(g: &Game) -> String {
    if let Some(id) = steam_id(&g.target) {
        return format!("steam-{id}");
    }
    // All discs of a game are in one box.
    if let Some(id) = crate::xbox::library::id_of(&g.target) {
        return format!("xbox-{id:08X}");
    }
    if let Some(s) = crate::ps2::library::serial_of(&g.target) {
        return format!("ps2-{s}");
    }
    if let Some(s) = crate::ps3::library::serial_of(&g.target) {
        return format!("ps3-{s}");
    }
    let slug: String = plain(&g.title).chars().map(|c| if c == ' ' { '-' } else { c }).take(60).collect();
    let hash = g.title.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    format!("{slug}-{:08x}", hash as u32)
}

/// Lower case letters and digits only, single spaces, no trademark signs.
pub(crate) fn plain(title: &str) -> String {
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

fn name_of(kind: Kind) -> &'static str {
    match kind {
        Kind::Cover => "cover",
        Kind::Wide => "wide",
        Kind::Hero => "hero",
    }
}

fn picked_prefix(stem: &str, kind: Kind) -> String {
    format!("{stem}-picked-{}-", name_of(kind))
}

/// Small versions shown while choosing are only kept until the next start.
pub fn clear_previews(dir: &Path) {
    let _ = fs::remove_dir_all(dir.join("previews"));
}

/// Artwork is saved by title, so it has to be renamed along with its game.
pub fn rename(dir: &Path, target: &str, old: &str, new: &str) {
    let name = |t: &str| stem(&Game { title: t.into(), target: target.into(), ..Default::default() });
    let (old, new) = (name(old), name(new));
    for f in fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()) {
        if let Some(rest) = f.strip_prefix(&old).filter(|r| r.starts_with('-') && old != new) {
            let _ = fs::rename(dir.join(&f), dir.join(format!("{new}{rest}")));
        }
    }
}

/// Fill in artwork saved earlier. Returns the games that still lack some.
pub fn use_saved(dir: &Path, games: &mut [Game]) -> Vec<Game> {
    let mut missing = vec![];
    let files: Vec<String> = fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).collect();
    for g in games {
        let s = stem(g);
        // What the user picked beats everything else.
        let picked = |k| files.iter().find(|f| f.starts_with(&picked_prefix(&s, k)) && !f.ends_with(".part")).map(|f| dir.join(f));
        g.cover = picked(Kind::Cover).or(g.cover.take());
        g.wide = picked(Kind::Wide).or(g.wide.take());
        g.hero = picked(Kind::Hero).or(g.hero.take()).or_else(|| saved(dir, &s, "hero"));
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
    /// SteamGridDB does not know the key.
    Key,
}

/// How this program goes online: with Windows' own certificates and proxy settings.
pub fn agent(seconds: u64) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(seconds)))
        .timeout_connect(Some(Duration::from_secs(20)))
        .user_agent("RX360")
        .tls_config(tls)
        .build()
        .into()
}

struct Client {
    http: ureq::Agent,
    sites: Sites,
    key: String,
}

impl Client {
    fn new(sites: Sites, key: &str) -> Self {
        Self { http: agent(20), sites, key: key.into() }
    }

    fn get(&self, url: &str, query: &[(&str, &str)]) -> Result<Vec<u8>, Fail> {
        let mut r = self.http.get(url).query_pairs(query.iter().copied());
        // The key goes to SteamGridDB itself and nowhere else.
        if url.starts_with(&self.sites.grid) {
            r = r.header("Authorization", format!("Bearer {}", self.key));
        }
        let r = r.call();
        let mut r = r.map_err(|e| match e {
            ureq::Error::StatusCode(401) => Fail::Key,
            ureq::Error::StatusCode(400 | 403 | 404 | 410) => Fail::Missing,
            e => {
                note!(Warn, "art", "a picture or answer did not come"; site = url.split('/').nth(2).unwrap_or(""), error = e);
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
        Ok(self.items(ids)?.iter().filter_map(|i| self.urls(i)).collect())
    }

    fn items(&self, ids: &[u32]) -> Result<Vec<Value>, Fail> {
        let ask = json!({
            "ids": ids.iter().map(|i| json!({ "appid": i })).collect::<Vec<_>>(),
            "context": { "language": "english", "country_code": "US" },
            "data_request": { "include_assets": true, "include_basic_info": true, "include_release": true, "include_tag_count": 15 },
        });
        let v = self.json(&format!("{}/IStoreBrowseService/GetItems/v1/", self.sites.api), &[("input_json", &ask.to_string())])?;
        Ok(v["response"]["store_items"].as_array().cloned().unwrap_or_default())
    }

    fn urls(&self, item: &Value) -> Option<(u32, Urls)> {
        let a = &item["assets"];
        let format = a["asset_url_format"].as_str()?;
        let url = |k: &str| Some(format!("{}/{}", self.sites.assets, format.replace("${FILENAME}", a[k].as_str().filter(|s| !s.is_empty())?)));
        let all = |keys: &[&str]| keys.iter().filter_map(|k| url(k)).collect();
        Some((item["appid"].as_u64()? as u32, Urls { cover: all(&["library_capsule_2x", "library_capsule"]), wide: all(&["main_capsule_2x", "main_capsule", "header"]), hero: all(&["library_hero"]) }))
    }

    /// The addresses every older game uses.
    fn guessed(&self, id: u32) -> Urls {
        let at = |f: &str| format!("{}/steam/apps/{id}/{f}", self.sites.cdn);
        Urls { cover: vec![at("library_600x900_2x.jpg"), at("library_600x900.jpg")], wide: vec![at("capsule_616x353.jpg"), at("header.jpg")], hero: vec![at("library_hero.jpg")] }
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
        self.save_from(urls, to, 100)
    }

    /// The same, for pictures at least this wide and high.
    fn save_from(&self, urls: &[String], to: &Path, least: u32) -> Result<PathBuf, Fail> {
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
                    if size.is_none_or(|(w, h)| w < least || h < least) {
                        continue;
                    }
                    let path = to.with_extension(ext);
                    let tmp = to.with_extension("part");
                    if fs::write(&tmp, &b).and_then(|_| fs::rename(&tmp, &path)).is_ok() {
                        return Ok(path);
                    }
                    return Err(Fail::Trouble);
                }
                Err(Fail::Missing) => {}
                Err(_) => worst = Fail::Trouble,
            }
        }
        Err(worst)
    }

    /// A picture of an Xbox 360 game. Those without one of their own have a green one with "Xbox LIVE" on it.
    fn of_xbox(&self, id: u32, name: &str, to: &Path) -> Result<PathBuf, Fail> {
        let p = self.save(&[format!("{}/titles/{id:08X}/artwork/{name}.jpg", self.sites.xbox)], to)?;
        let sum = fs::read(&p).map(|b| sha2::Sha256::digest(b).iter().map(|b| format!("{b:02x}")).collect::<String>()).unwrap_or_default();
        if NO_BOX.contains(&&*sum) {
            let _ = fs::remove_file(p);
            return Err(Fail::Missing);
        }
        Ok(p)
    }

    fn matches(&self, title: &str) -> Result<Vec<Match>, Fail> {
        let v = match self.json(&format!("{}/search/autocomplete/{}", self.sites.grid, path_part(title)), &[]) {
            Err(Fail::Missing) => return Ok(vec![]),
            v => v?,
        };
        let year = |i: &Value| i["release_date"].as_i64().map(|t| 1970 + t.div_euclid(31_556_952));
        let item = |i: &Value| {
            let name = i["name"].as_str()?;
            Some(Match { id: i["id"].as_u64()?, name: year(i).map_or(name.into(), |y| format!("{name} ({y})")) })
        };
        Ok(v["data"].as_array().into_iter().flatten().filter_map(item).collect())
    }

    /// The one game this certainly is, or else the candidates.
    fn identify(&self, g: &Game) -> Result<Result<Match, Vec<Match>>, Fail> {
        if let Some(id) = steam_id(&g.target) {
            match self.json(&format!("{}/games/steam/{id}", self.sites.grid), &[]) {
                Ok(v) => {
                    if let Some(id) = v["data"]["id"].as_u64() {
                        return Ok(Ok(Match { id, name: v["data"]["name"].as_str().unwrap_or(&g.title).into() }));
                    }
                }
                Err(Fail::Missing) => {}
                Err(e) => return Err(e),
            }
        }
        let all = self.matches(&g.title)?;
        let want = plain(&g.title);
        // Without the year that `matches` adds.
        let name = |m: &Match| plain(m.name.rsplit_once(" (").map_or(&*m.name, |n| n.0));
        let same: Vec<&Match> = all.iter().filter(|m| name(m) == want).collect();
        // Two games can share a name, such as a remake. Then let the user say which.
        Ok(match same[..] {
            [one] => Ok(one.clone()),
            _ => Err(all),
        })
    }

    fn pictures(&self, m: &Match, kind: Kind) -> Result<Vec<Pic>, Fail> {
        let (what, sizes) = match kind {
            Kind::Cover => ("grids", "600x900,342x482,660x930"),
            Kind::Wide => ("grids", "920x430,460x215"),
            Kind::Hero => ("heroes", "1920x620,3840x1240,1600x650"),
        };
        let ask = [("dimensions", sizes), ("types", "static"), ("mimes", "image/png,image/jpeg"), ("nsfw", "false"), ("humor", "false"), ("epilepsy", "false")];
        let v = match self.json(&format!("{}/{what}/game/{}", self.sites.grid, m.id), &ask) {
            Err(Fail::Missing) => return Ok(vec![]),
            v => v?,
        };
        let item = |i: &Value| {
            let text = |k: &str| i[k].as_str().map(String::from);
            Some(Pic { id: i["id"].as_u64()?, url: text("url")?, thumb_url: text("thumb")?, thumb: None })
        };
        Ok(v["data"].as_array().into_iter().flatten().filter_map(item).take(42).collect())
    }

    /// SteamGridDB's top picture, if there is no doubt about the game.
    fn best(&self, g: &Game, kind: Kind) -> Result<Pic, Fail> {
        let m = self.identify(g)?.map_err(|_| Fail::Missing)?;
        self.pictures(&m, kind)?.into_iter().next().ok_or(Fail::Missing)
    }

    fn answer(&self, dir: &Path, ask: Ask) -> Result<Reply, Fail> {
        Ok(match ask {
            Ask::Search(q) => Reply::Matches(self.matches(&q)?),
            Ask::Pictures(m, kind) => {
                let v = self.pictures(&m, kind)?;
                if v.is_empty() {
                    return Ok(Reply::Failed("No pictures of this kind for that game. Press Y to search again."));
                }
                Reply::Pictures(m, v)
            }
            Ask::Game(g, kind) => match self.identify(&g)? {
                Ok(m) => self.answer(dir, Ask::Pictures(m, kind))?,
                Err(all) => Reply::Matches(all),
            },
            Ask::Save(g, pic, kind) => {
                let prefix = picked_prefix(&stem(&g), kind);
                let path = self.save(&[pic.url], &dir.join(format!("{prefix}{}.x", pic.id)))?;
                // One choice per game and kind.
                for old in fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
                    if old != path && old.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(&prefix)) {
                        let _ = fs::remove_file(old);
                    }
                }
                Reply::Saved(path)
            }
        })
    }

    fn fetch(&self, dir: &Path, g: &Game, listed: &HashMap<u32, Urls>) -> Option<Found> {
        let s = stem(g);
        let none = dir.join(format!("{s}.none"));
        let looked = fs::metadata(&none).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        if looked.is_some_and(|t| t < RETRY) {
            return None;
        }
        let mut trouble = false;
        let mut found = Found { target: g.target.clone(), cover: None, wide: None };
        // The box it was sold in comes first. Its pictures are for the details, and the wide tiles.
        if g.x360db != 0 {
            for (have, got, kind, name) in [(&g.cover, &mut found.cover, "cover", "boxart"), (&g.wide, &mut found.wide, "wide", "background")] {
                if have.is_none() {
                    let r = self.of_xbox(g.x360db, name, &dir.join(format!("{s}-{kind}.x")));
                    trouble |= matches!(r, Err(Fail::Trouble));
                    *got = r.ok();
                }
            }
        }
        if let Some(serial) = crate::ps2::library::serial_of(&g.target).filter(|_| g.cover.is_none()) {
            let r = self.save(&[format!("{}/{serial}.jpg", self.sites.ps2)], &dir.join(format!("{s}-cover.x")));
            trouble |= matches!(r, Err(Fail::Trouble));
            found.cover = r.ok();
        }
        if let Some(serial) = crate::ps3::library::serial_of(&g.target).filter(|_| g.cover.is_none()) {
            let r = self.save(&ps3_boxes(&self.sites.ps3, serial), &dir.join(format!("{s}-cover.x")));
            trouble |= matches!(r, Err(Fail::Trouble));
            found.cover = r.ok();
        }
        let lacks = g.cover.is_none() && found.cover.is_none() || g.wide.is_none() && found.wide.is_none();
        let id = match steam_id(&g.target) {
            None if lacks => self.find(&g.title),
            None => Err(Fail::Missing),
            Some(id) => Ok(id),
        };
        trouble |= matches!(id, Err(Fail::Trouble | Fail::Key));
        if let Ok(id) = id {
            let mut urls = match listed.get(&id) {
                Some(u) => u.clone(),
                None => self.listed(&[id]).ok().and_then(|mut m| m.remove(&id)).unwrap_or_default(),
            };
            let old = self.guessed(id);
            urls.cover.extend(old.cover);
            urls.wide.extend(old.wide);
            let mut save = |have: &Option<PathBuf>, got: Option<PathBuf>, urls: &[String], kind: &str| {
                if have.is_some() || got.is_some() {
                    return got;
                }
                // Names can contain dots, and `with_extension` would cut there.
                let r = self.save(urls, &dir.join(format!("{s}-{kind}.x")));
                trouble |= matches!(r, Err(Fail::Trouble));
                r.ok()
            };
            found.cover = save(&g.cover, found.cover, &urls.cover, "cover");
            found.wide = save(&g.wide, found.wide, &urls.wide, "wide");
        }
        if !self.key.is_empty() {
            for (have, got, kind) in [(&g.cover, &mut found.cover, Kind::Cover), (&g.wide, &mut found.wide, Kind::Wide)] {
                if have.is_none() && got.is_none() {
                    let r = self.best(g, kind).and_then(|p| self.save(&[p.url], &dir.join(format!("{s}-{}.x", name_of(kind)))));
                    trouble |= matches!(r, Err(Fail::Trouble | Fail::Key));
                    *got = r.ok();
                }
            }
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
    hero: Vec<String>,
}

fn path_part(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Answer a question from the artwork picker, then send small versions of the pictures as they arrive.
/// `send` returns false to stop.
pub fn ask(sites: Sites, key: &str, dir: &Path, ask: Ask, send: impl Fn(Reply) -> bool + Sync) {
    let client = Client::new(sites, key);
    let previews = dir.join("previews");
    if fs::create_dir_all(&previews).is_err() {
        send(Reply::Failed("The artwork folder cannot be written to."));
        return;
    }
    let reply = client.answer(dir, ask).unwrap_or_else(|e| match e {
        Fail::Key => Reply::BadKey,
        Fail::Missing => Reply::Failed("That picture is no longer available. Press Y to search again."),
        Fail::Trouble => Reply::Failed("SteamGridDB cannot be reached. Press Y to try again."),
    });
    let pics = if let Reply::Pictures(_, v) = &reply { v.clone() } else { vec![] };
    if !send(reply) {
        return;
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| {
                while let Some(p) = pics.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let to = previews.join(format!("{}.x", p.id));
                    let have = ["jpg", "png"].iter().map(|e| to.with_extension(e)).find(|p| p.is_file());
                    // The full picture, if the small one is of a kind this program cannot read.
                    if let Some(path) = have.or_else(|| client.save(&[p.thumb_url.clone(), p.url.clone()], &to).ok())
                        && !send(Reply::Thumb(p.id, path))
                    {
                        return;
                    }
                }
            });
        }
    });
}

/// Look for everything `games` lacks, reporting each success. Returns when done.
/// `send` returns false to stop.
pub fn download(sites: Sites, key: &str, dir: &Path, games: Vec<Game>, send: impl Fn(Found) -> bool + Sync) {
    if games.is_empty() || fs::create_dir_all(dir).is_err() {
        return;
    }
    let client = Client::new(sites, key);
    // The discs of one game share their pictures, so those are only fetched once.
    let mut same: HashMap<String, Vec<String>> = HashMap::new();
    let mut games = games;
    games.retain(|g| {
        let all = same.entry(stem(g)).or_default();
        all.push(g.target.clone());
        all.len() == 1
    });
    let all_of = |f: Found| {
        let v = same.values().find(|v| v[0] == f.target).cloned().unwrap_or_default();
        v.into_iter().all(|target| send(Found { target, cover: f.cover.clone(), wide: f.wide.clone() }))
    };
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
                        && !all_of(f)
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

/// A large picture to go behind a game's details. Returns nothing when there is none.
pub fn hero(sites: Sites, key: &str, dir: &Path, g: &Game) -> Option<PathBuf> {
    fs::create_dir_all(dir).ok()?;
    let c = Client::new(sites, key);
    let to = dir.join(format!("{}-hero.x", stem(g)));
    if g.x360db != 0 && let Ok(p) = c.of_xbox(g.x360db, "background", &to) {
        return Some(p);
    }
    if let Ok(id) = steam_id(&g.target).map_or_else(|| c.find(&g.title), Ok) {
        let mut urls = c.listed(&[id]).ok().and_then(|mut m| m.remove(&id)).unwrap_or_default().hero;
        urls.extend(c.guessed(id).hero);
        if let Ok(p) = c.save(&urls, &to) {
            return Some(p);
        }
    }
    if key.is_empty() {
        return None;
    }
    c.save(&[c.best(g, Kind::Hero).ok()?.url], &to).ok()
}

/// Steam's own words for kinds of games, among the many others players use.
const GENRES: [(u64, &str); 22] = [
    (19, "Action"),
    (21, "Adventure"),
    (122, "RPG"),
    (9, "Strategy"),
    (599, "Simulation"),
    (699, "Racing"),
    (701, "Sports"),
    (597, "Casual"),
    (1664, "Puzzle"),
    (1774, "Shooter"),
    (1663, "Shooter"),
    (1625, "Platformer"),
    (1743, "Fighting"),
    (1667, "Horror"),
    (1662, "Survival"),
    (1695, "Open World"),
    (128, "Online Multiplayer"),
    (1716, "Roguelike"),
    (1687, "Stealth"),
    (1666, "Card Game"),
    (1621, "Music"),
    (3799, "Visual Novel"),
];

fn info_of(item: &Value) -> Info {
    let mut genres: Vec<String> = vec![];
    for t in item["tagids"].as_array().into_iter().flatten().filter_map(Value::as_u64) {
        if let Some((_, n)) = GENRES.iter().find(|g| g.0 == t).filter(|g| !genres.iter().any(|h| h == g.1)) {
            genres.push(n.to_string());
        }
    }
    let b = &item["basic_info"];
    let by: Vec<&str> = b["developers"].as_array().into_iter().flatten().filter_map(|d| d["name"].as_str()).take(2).collect();
    let date = [&item["release"]["original_release_date"], &item["release"]["steam_release_date"]].into_iter().find_map(|d| d.as_i64().filter(|t| *t > 0));
    Info { genres, by: by.join(", "), year: date.map(|t| 1970 + t.div_euclid(31_556_952)), about: b["short_description"].as_str().unwrap_or_default().trim().into() }
}

/// What was learned about games before, by the same names as their artwork.
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Known {
    /// When this was asked, in Unix seconds.
    at: u64,
    info: Info,
}

fn known(dir: &Path) -> HashMap<String, Known> {
    fs::read(dir.join("info.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Add what is already known, such as the kind of game.
pub fn use_info(dir: &Path, games: &mut [Game]) {
    let mut all = known(dir);
    // What is known of Xbox 360 games comes with them.
    for g in games.iter_mut().filter(|g| g.source != Source::Xbox) {
        g.info = all.remove(&stem(g)).filter(|k| k.info != Info::default()).map(|k| Arc::new(k.info));
    }
}

/// Ask Steam's store about games nothing is known of, or not lately.
pub fn learn(sites: Sites, dir: &Path, games: &[Game], send: impl Fn(Vec<(String, Arc<Info>)>) -> bool) {
    const FRESH: u64 = 60 * 86_400;
    let (mut all, now) = (known(dir), crate::library::unix_now());
    let old: Vec<&Game> = games.iter().filter(|g| g.source != Source::Xbox && all.get(&stem(g)).is_none_or(|k| now > k.at + FRESH)).collect();
    if old.is_empty() || fs::create_dir_all(dir).is_err() {
        return;
    }
    let c = Client::new(sites, "");
    let mut ids: Vec<(u32, &Game)> = vec![];
    for g in old {
        match steam_id(&g.target).map_or_else(|| c.find(&g.title), Ok) {
            Ok(id) => ids.push((id, g)),
            // Not on Steam. Remember that too, so as not to ask every time.
            Err(Fail::Missing) => drop(all.insert(stem(g), Known { at: now, ..Default::default() })),
            Err(_) => {}
        }
    }
    for some in ids.chunks(BATCH) {
        let Ok(items) = c.items(&some.iter().map(|i| i.0).collect::<Vec<_>>()) else { continue };
        let mut found = vec![];
        for (id, g) in some {
            let info = items.iter().find(|i| i["appid"].as_u64() == Some(*id as u64)).map(info_of).unwrap_or_default();
            if info != Info::default() {
                found.push((g.target.clone(), Arc::new(info.clone())));
            }
            all.insert(stem(g), Known { at: now, info });
        }
        if !send(found) {
            break;
        }
    }
    if let Err(e) = crate::library::save(&dir.join("info.json"), &all) {
        note!(Warn, "art", "what is known of games was not saved"; error = e);
    }
}

/// What is between two marks in a page.
fn between<'a>(text: &'a str, from: &str, to: &str) -> Option<&'a str> {
    let rest = &text[text.find(from)? + from.len()..];
    Some(&rest[..rest.find(to)?])
}

/// The name and picture that the user's Steam profile shows to everyone. Whatever is not on this PC
/// already is asked for.
pub fn profile(sites: Sites, user: u64, have: Profile, dir: &Path) -> Profile {
    if !have.name.is_empty() && have.picture.is_some() {
        return have;
    }
    let c = Client::new(sites, "");
    let Ok(page) = c.get(&format!("{}/profiles/{user}/", c.sites.community), &[("xml", "1")]) else { return have };
    let page = String::from_utf8_lossy(&page);
    let text = |tag: &str| {
        let t = between(&page, &format!("<{tag}>"), &format!("</{tag}>"))?;
        Some(between(t, "<![CDATA[", "]]>").unwrap_or(t).trim().to_string()).filter(|t| !t.is_empty())
    };
    let name = if have.name.is_empty() { text("steamID").unwrap_or_default() } else { have.name };
    let picture = have.picture.or_else(|| {
        let from = text("avatarFull")?;
        fs::create_dir_all(dir).ok()?;
        saved_as(dir, &from).or_else(|| c.save_from(std::slice::from_ref(&from), &dir.join(short(&from)), 32).ok())
    });
    Profile { name, picture }
}

/// A file name for what is at an address.
fn short(address: &str) -> String {
    use sha2::{Digest, Sha256};
    let hash: String = Sha256::digest(address).iter().take(10).map(|b| format!("{b:02x}")).collect();
    format!("{hash}.x")
}

fn saved_as(dir: &Path, address: &str) -> Option<PathBuf> {
    ["png", "jpg"].iter().map(|e| dir.join(short(address)).with_extension(e)).find(|p| p.is_file())
}

/// The profile pictures Steam has for these games. Moving ones are shown as they stand still.
pub fn gamer_folders(sites: Sites, games: &[(u32, String)]) -> Vec<Folder> {
    /// What Steam calls profile pictures in its list of things for profiles.
    const AVATARS: &str = "15";
    let c = Client::new(sites, "");
    let mut out: Vec<Folder> = vec![];
    for some in games.chunks(BATCH) {
        let mut cursor = String::new();
        // Steam answers in pages. No game has more than a few.
        for _ in 0..8 {
            let ids: Vec<(String, String)> = some.iter().enumerate().map(|(i, g)| (format!("appids[{i}]"), g.0.to_string())).collect();
            let mut ask: Vec<(&str, &str)> = ids.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
            ask.extend([("community_item_classes[0]", AVATARS), ("count", "1000")]);
            if !cursor.is_empty() {
                ask.push(("cursor", &cursor));
            }
            let Ok(v) = c.json(&format!("{}/ILoyaltyRewardsService/QueryRewardItems/v1/", c.sites.api), &ask) else { break };
            let found = v["response"]["definitions"].as_array().cloned().unwrap_or_default();
            for d in &found {
                let (Some(id), Some(file)) = (d["appid"].as_u64(), d["community_item_data"]["item_image_large"].as_str()) else { continue };
                let Some(g) = some.iter().find(|g| g.0 as u64 == id) else { continue };
                // The name goes into an address, so nothing but a plain file name will do.
                if !file.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.') {
                    continue;
                }
                let pic = format!("{}/steamcommunity/public/images/items/{id}/{file}", c.sites.cdn);
                match out.iter_mut().find(|f| f.name == g.1) {
                    Some(f) if f.pics.contains(&pic) => {}
                    Some(f) => f.pics.push(pic),
                    None => out.push(Folder { name: g.1.clone(), pics: vec![pic] }),
                }
            }
            match v["response"]["next_cursor"].as_str() {
                Some(n) if found.len() >= 1000 && n != cursor => cursor = n.into(),
                _ => break,
            }
        }
    }
    out
}

/// Fetch gamer pictures, a few at a time, in the order they are shown.
pub fn gamer_pictures(dir: &Path, want: Vec<String>, send: impl Fn(String, Option<PathBuf>) -> bool + Sync) {
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    let c = Client::new(Sites::default(), "");
    let jobs = Mutex::new(want.into_iter());
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| {
                loop {
                    let Some(u) = jobs.lock().unwrap().next() else { return };
                    let file = saved_as(dir, &u).or_else(|| c.save_from(std::slice::from_ref(&u), &dir.join(short(&u)), 16).ok());
                    if !send(u, file) {
                        return;
                    }
                }
            });
        }
    });
}

const DOWN: &str = "Steam cannot be reached. Press X to try again.";

/// Why Steam would not say what the user has unlocked. It says the same when the key is wrong. Something that is
/// private to nobody tells which it is.
fn refused(c: &Client, key: &str, app: &str) -> &'static str {
    match c.json(&format!("{}/ISteamUserStats/GetSchemaForGame/v2/", c.sites.api), &[("key", key), ("appid", app)]) {
        Ok(_) => "Steam keeps your game details private. Change that in Steam, under Profile > Privacy.",
        Err(Fail::Trouble) => DOWN,
        Err(_) => "Steam did not give this game's achievements. Check your key under Friends.",
    }
}

/// Ask Steam how many achievements of each of these games the user has. What it said last time comes first.
pub fn all_achievements(sites: Sites, key: &str, user: Option<u64>, apps: Vec<u32>, dir: &Path, send: impl Fn(achievements::Reply) -> bool + Sync) {
    use achievements::{Of, Progress, Reply as R};
    let Some(user) = user else {
        send(R::AllGames(Some("Open Steam on this PC and sign in first.")));
        return;
    };
    let file = dir.join(format!("progress-{user}.json"));
    let mut known: HashMap<u32, Progress> = fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    for app in &apps {
        if let Some(p) = known.get(app)
            && !send(R::Progress(Of::Steam(*app), *p))
        {
            return;
        }
    }
    let c = Client::new(sites, "");
    let one = |app: &str| -> Result<Progress, Fail> {
        let asked = c.json(&format!("{}/ISteamUserStats/GetPlayerAchievements/v0001/", c.sites.api), &[("key", key), ("appid", app), ("steamid", &user.to_string())]);
        match asked {
            Ok(v) => {
                let all = v["playerstats"]["achievements"].as_array().map_or(&[][..], Vec::as_slice);
                let got = all.iter().filter(|a| a["achieved"].as_u64() == Some(1)).count();
                Ok((!all.is_empty()).then_some((got as u32, all.len() as u32)))
            }
            Err(Fail::Trouble) => Err(Fail::Trouble),
            // Steam also refuses when there are none to tell about.
            Err(e) => {
                let all = c.json(&format!("{}/IPlayerService/GetGameAchievements/v1/", c.sites.api), &[("appid", app)])?;
                if all["response"]["achievements"].as_array().is_some_and(|a| !a.is_empty()) { Err(e) } else { Ok(None) }
            }
        }
    };
    let (jobs, found, failed) = (Mutex::new(apps.iter()), Mutex::new(vec![]), Mutex::new(None));
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| {
                loop {
                    let Some(&app) = jobs.lock().unwrap().next() else { return };
                    match one(&app.to_string()) {
                        Ok(p) => {
                            found.lock().unwrap().push((app, p));
                            if !send(R::Progress(Of::Steam(app), p)) {
                                return;
                            }
                        }
                        Err(e) => *failed.lock().unwrap() = Some((app, e)),
                    }
                }
            });
        }
    });
    let found = found.into_inner().unwrap();
    // One game can be private by itself. Only when no game with achievements was told of is something wrong.
    let told = found.iter().any(|f| f.1.is_some());
    let why = failed.into_inner().unwrap().filter(|_| !told).map(|(app, e)| if matches!(e, Fail::Trouble) { DOWN } else { refused(&c, key, &app.to_string()) });
    known.extend(found);
    if fs::create_dir_all(dir).is_ok() {
        let _ = crate::library::save(&file, &known);
    }
    send(R::AllGames(why));
}

/// Ask Steam what a game's achievements are and which the user has, then get their pictures.
/// `language` is the code of one of ours.
pub fn achievements(sites: Sites, key: &str, user: Option<u64>, app: u32, language: &str, dir: &Path, send: impl Fn(achievements::Reply) -> bool + Sync) {
    use achievements::{Of, Reply as R};
    let fail = |why| {
        send(R::Failed(Of::Steam(app), why));
    };
    let Some(user) = user else { return fail("Open Steam on this PC and sign in first.") };
    let c = Client::new(sites, "");
    let id = app.to_string();
    let language = match language {
        "es" => "spanish",
        "fr" => "french",
        "de" => "german",
        "it" => "italian",
        "pt" => "brazilian",
        _ => "english",
    };
    // What there is, and how many players have each, is the same for everyone and needs no key.
    let Ok(all) = c.json(&format!("{}/IPlayerService/GetGameAchievements/v1/", c.sites.api), &[("appid", &id), ("language", language)]) else { return fail(DOWN) };
    let Some(all) = all["response"]["achievements"].as_array().filter(|a| !a.is_empty()) else { return fail("This game has no achievements.") };
    let ask = |path: &str, more: &[(&str, &str)]| c.json(&format!("{}/ISteamUserStats/{path}/", c.sites.api), &[&[("key", key), ("appid", &id)], more].concat());
    let mine = match ask("GetPlayerAchievements/v0001", &[("steamid", &user.to_string())]) {
        Ok(v) => v,
        Err(Fail::Trouble) => return fail(DOWN),
        Err(_) => return fail(refused(&c, key, &id)),
    };
    let when: HashMap<&str, u64> = mine["playerstats"]["achievements"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|a| a["achieved"].as_u64() == Some(1))
        .filter_map(|a| Some((a["apiname"].as_str()?, a["unlocktime"].as_u64().unwrap_or(0))))
        .collect();
    let text = |v: &Value, k: &str| v[k].as_str().unwrap_or_default().to_string();
    let mut list: Vec<achievements::Achievement> = all
        .iter()
        .map(|a| {
            let id = text(a, "internal_name");
            let unlocked = when.get(id.as_str()).copied();
            // Steam writes it as text. A number would do as well.
            let players = a["player_percent_unlocked"].as_str().and_then(|p| p.parse().ok()).or(a["player_percent_unlocked"].as_f64());
            achievements::Achievement {
                name: text(a, "localized_name"),
                about: text(a, "localized_desc"),
                secret: a["hidden"].as_bool() == Some(true),
                // Some games have no grey one.
                picture: Some(text(a, "icon_gray")).filter(|p| unlocked.is_none() && !p.is_empty()).unwrap_or_else(|| text(a, "icon")),
                players: players.filter(|p| (0.0..=100.0).contains(p)).map(|p| (p * 10.0).round() as u16),
                unlocked,
                id,
                ..Default::default()
            }
        })
        .collect();
    // The pictures come in the order they are looked at.
    achievements::order(&mut list);
    let mut seen = std::collections::HashSet::new();
    let pictures: Vec<String> = list.iter().map(|a| a.picture.clone()).filter(|p| !p.is_empty() && seen.insert(p.clone())).collect();
    let dir = dir.join(&id);
    if !send(R::List { of: Of::Steam(app), list }) || fs::create_dir_all(&dir).is_err() {
        return;
    }
    // Some are named after the achievement, and the grey one then differs only by its ending.
    let safe = |p: &str| p.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) && !p.starts_with('.');
    let jobs = Mutex::new(pictures.into_iter().filter(|p| safe(p)));
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| {
                loop {
                    let Some(picture) = jobs.lock().unwrap().next() else { return };
                    let to = dir.join(format!("{}.x", picture.rsplit_once('.').map_or(picture.as_str(), |p| p.0).replace('.', "_")));
                    let have = ["jpg", "png"].iter().map(|e| to.with_extension(e)).find(|p| p.is_file());
                    let from = format!("{}/steamcommunity/public/images/apps/{app}/{picture}", c.sites.cdn);
                    // They are 64 pixels wide, and smaller for some old games.
                    if let Some(p) = have.or_else(|| c.save_from(&[from], &to, 16).ok())
                        && !send(R::Icon(Of::Steam(app), picture, p))
                    {
                        return;
                    }
                }
            });
        }
    });
}

/// Ask Steam who is online, then get their pictures. `send` returns false to stop.
pub fn friends_online(sites: Sites, key: &str, user: Option<u64>, dir: &Path, send: impl Fn(friends::Reply) -> bool) {
    use friends::Reply as R;
    const DOWN: &str = "Steam cannot be reached. It is tried again every minute.";
    let Some(user) = user else {
        send(R::Failed("Open Steam on this PC and sign in first."));
        return;
    };
    let c = Client::new(sites, "");
    let ask = |path: &str, k: &str, v: &str| c.json(&format!("{}/ISteamUser/{path}/", c.sites.api), &[("key", key), (k, v), ("relationship", "friend")]);
    let list = match ask("GetFriendList/v0001", "steamid", &user.to_string()) {
        Ok(v) => v,
        Err(e) => {
            // Steam says 403 for a wrong key, and 401 when the list is private.
            send(match e {
                Fail::Missing => R::BadKey,
                Fail::Key => R::Failed("Steam keeps your friends list private. Change that in Steam, under Profile > Privacy."),
                Fail::Trouble => R::Failed(DOWN),
            });
            return;
        }
    };
    let ids: Vec<&str> = list["friendslist"]["friends"].as_array().into_iter().flatten().filter_map(|f| f["steamid"].as_str()).collect();
    let mut online = vec![];
    for some in ids.chunks(100) {
        match ask("GetPlayerSummaries/v0002", "steamids", &some.join(",")) {
            Ok(v) => online.extend(friends::read(&v)),
            Err(_) => {
                send(R::Failed(DOWN));
                return;
            }
        }
    }
    friends::order(&mut online);
    if !send(R::Online { friends: online.clone(), total: ids.len() }) || fs::create_dir_all(dir).is_err() {
        return;
    }
    for f in online.iter().filter(|f| !f.picture.is_empty()) {
        let name: String = f.picture.rsplit('/').next().unwrap_or_default().chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        let to = dir.join(format!("{name}.x"));
        let have = ["jpg", "png"].iter().map(|e| to.with_extension(e)).find(|p| p.is_file());
        if let Some(p) = have.or_else(|| c.save(&[f.picture.clone()], &to).ok())
            && !send(R::Avatar(f.id.clone(), p))
        {
            return;
        }
    }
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
        (Sites { api: format!("{base}/api"), store: format!("{base}/store"), assets: format!("{base}/assets"), cdn: format!("{base}/cdn"), grid: format!("{base}/grid"), community: format!("{base}/community"), xbox: format!("{base}/xbox"), ps2: format!("{base}/ps2"), ps3: format!("{base}/ps3") }, log)
    }
    fn jpeg() -> Vec<u8> {
        let mut b = std::io::Cursor::new(vec![]);
        image::RgbImage::new(120, 180).write_to(&mut b, image::ImageFormat::Jpeg).unwrap();
        b.into_inner()
    }
    fn game(title: &str, target: &str) -> Game {
        Game { title: title.into(), target: target.into(), ..Default::default() }
    }
    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rx360-art-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }
    fn run(sites: &Sites, dir: &Path, games: &mut [Game]) -> usize {
        let missing = use_saved(dir, games);
        let n = Mutex::new(0);
        download(sites.clone(), "", dir, missing, |_| {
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

        let gone = Sites { api: "http://127.0.0.1:1".into(), store: "http://127.0.0.1:1".into(), assets: "http://127.0.0.1:1".into(), cdn: "http://127.0.0.1:1".into(), grid: "http://127.0.0.1:1".into(), community: "http://127.0.0.1:1".into(), xbox: "http://127.0.0.1:1".into(), ps2: "http://127.0.0.1:1".into(), ps3: "http://127.0.0.1:1".into() };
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

    /// A pretend SteamGridDB that knows "Halo 2" and two games called "Prey".
    fn grid_site() -> (Sites, Arc<Mutex<Vec<String>>>) {
        let pic = jpeg();
        server(move |p| {
            let game = |id: u32, n: &str, t: i64| json!({"id": id, "name": n, "release_date": t, "verified": true});
            let data = match p.split('?').next().unwrap() {
                "/grid/search/autocomplete/Halo%202" => json!([game(7, "Halo 2", 1_099_958_400), game(8, "Halo 2 Anniversary", 1_415_664_000)]),
                "/grid/search/autocomplete/Prey" => json!([game(1, "Prey", 1_152_576_000), game(2, "Prey", 1_493_942_400)]),
                "/grid/games/steam/620" => json!({"id": 9, "name": "Portal 2"}),
                "/grid/grids/game/7" | "/grid/grids/game/9" => json!([{"id": 70, "url": "BASE/cdn/full70", "thumb": "BASE/cdn/thumb70"}, {"id": 71, "url": "BASE/cdn/full71", "thumb": "BASE/cdn/thumb71"}]),
                p if p.starts_with("/cdn/full") || p.starts_with("/cdn/thumb") => return Some(pic.clone()),
                _ => return None,
            };
            Some(json!({"success": true, "data": data}).to_string().into_bytes())
        })
    }
    /// The pretend site cannot know its own address in advance.
    fn local(sites: &Sites, r: Reply) -> Reply {
        let base = sites.cdn.trim_end_matches("/cdn");
        match r {
            Reply::Pictures(m, v) => Reply::Pictures(m, v.into_iter().map(|p| Pic { url: p.url.replace("BASE", base), ..p }).collect()),
            r => r,
        }
    }
    fn first(sites: &Sites, dir: &Path, q: Ask) -> Reply {
        let all = Mutex::new(vec![]);
        ask(sites.clone(), "k", dir, q, |r| {
            all.lock().unwrap().push(r);
            true
        });
        local(sites, all.into_inner().unwrap().remove(0))
    }

    #[test]
    fn steamgriddb_finds_and_saves_what_the_user_picks() {
        let (sites, log) = grid_site();
        let d = dir("grid");
        let g = game("Halo 2", "halo2.exe");
        let Reply::Pictures(m, pics) = first(&sites, &d, Ask::Game(g.clone(), Kind::Cover)) else { panic!("an exact name needs no question") };
        assert_eq!((m.name.as_str(), pics.len()), ("Halo 2 (2004)", 2));
        let asked = log.lock().unwrap().iter().find(|p| p.contains("/grids/")).unwrap().clone();
        assert!(asked.contains("nsfw=false") && asked.contains("600x900"), "{asked}");
        for p in pics {
            assert!(matches!(first(&sites, &d, Ask::Save(g.clone(), p, Kind::Cover)), Reply::Saved(_)));
        }
        // The last choice counts, over a cover from Steam or games.json too.
        let mut games = [Game { cover: Some("steam.jpg".into()), ..g }];
        use_saved(&d, &mut games);
        assert!(games[0].cover.as_ref().unwrap().to_string_lossy().ends_with("-picked-cover-71.jpg"), "{games:?}");
        assert_eq!(fs::read_dir(&d).unwrap().filter(|e| e.as_ref().unwrap().path().is_file()).count(), 1);
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn steamgriddb_asks_when_unsure_and_uses_steam_numbers() {
        let (sites, _) = grid_site();
        let d = dir("grid2");
        let Reply::Matches(m) = first(&sites, &d, Ask::Game(game("Prey", "prey.exe"), Kind::Cover)) else { panic!() };
        assert_eq!(m.iter().map(|m| &*m.name).collect::<Vec<_>>(), ["Prey (2006)", "Prey (2017)"]);
        assert!(matches!(first(&sites, &d, Ask::Game(game("Renamed", "steam://rungameid/620"), Kind::Cover)), Reply::Pictures(m, _) if m.id == 9));
        assert_eq!(first(&sites, &d, Ask::Search("nothing".into())), Reply::Matches(vec![]));
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn the_key_goes_only_to_steamgriddb() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let seen = std::thread::spawn(move || {
            let mut out = vec![];
            for c in l.incoming().flatten().take(2) {
                let (mut r, mut text) = (BufReader::new(c), String::new());
                while r.read_line(&mut text).is_ok_and(|n| n > 2) {}
                let _ = r.into_inner().write_all(b"HTTP/1.1 401 No\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                out.push(text.to_lowercase().contains("bearer secret"));
            }
            out
        });
        let at = |p: &str| format!("{base}/{p}");
        let c = Client::new(Sites { api: at("api"), store: at("store"), assets: at("assets"), cdn: at("cdn"), grid: at("grid"), community: at("community"), xbox: at("xbox"), ps2: at("ps2"), ps3: at("ps3") }, "secret");
        assert!(matches!(c.get(&at("grid/x"), &[]), Err(Fail::Key)));
        let _ = c.get(&at("cdn/x"), &[]);
        assert_eq!(seen.join().unwrap(), [true, false]);
    }

    #[test]
    fn xbox_games_come_in_their_own_box() {
        let pic = jpeg();
        let (sites, log) = server(move |p| match p {
            "/xbox/titles/4D5307E6/artwork/boxart.jpg" | "/xbox/titles/4D5307E6/artwork/background.jpg" | "/xbox/titles/11111111/artwork/boxart.jpg" => Some(pic.clone()),
            "/cdn/steam/apps/5/header.jpg" => Some(pic.clone()),
            _ if p.starts_with("/store/api/storesearch/") && p.contains("Both") => Some(json!({ "items": [{ "id": 5, "name": "Both" }] }).to_string().into_bytes()),
            _ => None,
        });
        let d = dir("xbox");
        let one = |title: &str, target: &str, x360db| Game { x360db, source: Source::Xbox, ..game(title, target) };
        // Two discs of one game, one that is under another number online, and one that Steam knows more of.
        let mut g = [one("Halo 3", "xenia:4D5307E6", 0x4D53_07E6), one("Halo 3 (Disc 2)", "xenia:4D5307E6:2", 0x4D53_07E6), one("Both", "xenia:22222222", 0x1111_1111), one("Nobody Knows", "xenia:file-00c0ffee", 0)];
        assert_eq!(run(&sites, &d, &mut g), 3);
        assert_eq!(g[0].cover.as_ref().unwrap().file_name().unwrap(), "xbox-4D5307E6-cover.jpg");
        assert!(g[0].cover == g[1].cover && g[1].wide.is_some() && g[2].cover.is_some() && g[2].wide.is_some() && g[3].cover.is_none(), "{g:?}");
        let asked = log.lock().unwrap().clone();
        assert_eq!(asked.iter().filter(|a| a.contains("4D5307E6")).count(), 2, "{asked:?}");
        assert!(!asked.iter().any(|a| a.contains("Halo")), "nobody else is asked when all of it is there");
        assert_eq!(hero(sites.clone(), "", &d, &g[0]).unwrap().file_name().unwrap(), "xbox-4D5307E6-hero.jpg");
        // What is known of them does not come from Steam, and is not taken away either.
        g[0].info = Some(Arc::new(Info { by: "Bungie".into(), ..Default::default() }));
        use_info(&d, &mut g);
        assert!(g[0].info.is_some());
        log.lock().unwrap().clear();
        learn(sites, &d, &g, |_| true);
        assert!(log.lock().unwrap().is_empty());
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn file_names_are_safe() {
        let s = stem(&game(r"..\Evil: Game / 2.0?", "x.exe"));
        assert!(s.starts_with("evil-game-2-0-") && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'), "{s}");
        assert_ne!(stem(&game("ゲーム", "a")), stem(&game("歌", "a")));
    }

    /// Uses the network and a key: `STEAMGRIDDB_KEY=... cargo test real_grid -- --ignored --nocapture`.
    #[test]
    fn learns_the_kind_of_game_once() {
        let (sites, log) = server(|p| {
            p.contains("GetItems").then(|| {
                br#"{"response":{"store_items":[{"appid":620,"tagids":[1664,4182,1774,1663,19],"basic_info":{"short_description":" A puzzle. ","developers":[{"name":"Valve"}]},
                    "release":{"steam_release_date":1303146000}}]}}"#
                    .to_vec()
            })
        });
        let d = dir("info");
        let mut g = [game("Portal 2", "steam://rungameid/620"), game("Zzyzx", "z.exe")];
        let ask = |g: &[Game]| {
            let found = Mutex::new(vec![]);
            learn(sites.clone(), &d, g, |f| {
                found.lock().unwrap().extend(f);
                true
            });
            found.into_inner().unwrap()
        };
        let found = ask(&g);
        let want = Info { genres: vec!["Puzzle".into(), "Shooter".into(), "Action".into()], by: "Valve".into(), year: Some(2011), about: "A puzzle.".into() };
        assert_eq!(found, [(g[0].target.clone(), Arc::new(want.clone()))]);
        let n = log.lock().unwrap().len();
        // The second game could not be looked up, which may be trouble at Steam's end. The first is known.
        assert!(ask(&g[..1]).is_empty());
        assert_eq!(log.lock().unwrap().len(), n, "not asked again");
        use_info(&d, &mut g);
        assert_eq!(g[0].info.as_deref(), Some(&want));
        assert!(g[1].info.is_none());
    }

    #[test]
    fn a_background_comes_from_steam_or_else_steamgriddb() {
        let (sites, _) = server(|p| (p.contains("/620/") && p.contains("library_hero")).then(jpeg));
        let d = dir("hero");
        let mut g = [game("Portal 2", "steam://rungameid/620")];
        let p = hero(sites.clone(), "", &d, &g[0]).expect("a picture");
        use_saved(&d, &mut g);
        assert_eq!(g[0].hero, Some(p), "found again at the next start");
        assert_eq!(hero(sites, "", &d, &game("Nothing", "steam://rungameid/1")), None);
    }

    #[test]
    fn a_renamed_game_keeps_its_artwork() {
        let d = dir("rename");
        fs::create_dir_all(&d).unwrap();
        let (old, new) = (game("doom", "doom.exe"), game("DOOM (1993)", "doom.exe"));
        fs::write(d.join(format!("{}7.png", picked_prefix(&stem(&old), Kind::Cover))), b"x").unwrap();
        rename(&d, "doom.exe", "doom", "DOOM (1993)");
        let mut g = [new];
        use_saved(&d, &mut g);
        assert!(g[0].cover.is_some());
    }

    #[test]
    fn the_steam_profile_fills_in_what_is_missing() {
        let base = Arc::new(Mutex::new(String::new()));
        let b = base.clone();
        let (sites, log) = server(move |p| match p {
            "/community/profiles/7/?xml=1" => Some(
                format!("<profile>\n<steamID><![CDATA[Zoë <3]]></steamID>\n<avatarFull>\n<![CDATA[{}/me_full.jpg]]>\n</avatarFull></profile>", b.lock().unwrap()).into_bytes(),
            ),
            "/cdn/me_full.jpg" => Some(jpeg()),
            _ => None,
        });
        *base.lock().unwrap() = sites.cdn.clone();
        let d = dir("profile");
        let p = profile(sites.clone(), 7, Profile::default(), &d);
        assert_eq!(p.name, "Zoë <3");
        assert!(p.picture.as_ref().is_some_and(|p| p.is_file() && p.starts_with(&d)));
        // The name that is on this PC wins, and the picture is not fetched twice.
        let q = profile(sites.clone(), 7, Profile { name: "Here".into(), picture: None }, &d);
        assert_eq!((q.name.as_str(), &q.picture), ("Here", &p.picture));
        assert_eq!(log.lock().unwrap().len(), 3);
        assert_eq!(profile(sites.clone(), 7, q.clone(), &d), q);
        assert_eq!(log.lock().unwrap().len(), 3, "nothing is missing, so nothing is asked");
        assert_eq!(profile(sites, 8, Profile::default(), &d), Profile::default());
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn games_with_profile_pictures_get_a_folder() {
        let (sites, log) = server(|_| {
            let one = |id: u32, f: &str| json!({ "appid": id, "community_item_data": { "item_image_large": f, "item_image_small": "m.gif" } });
            Some(json!({ "response": { "definitions": [one(620, "a.jpg"), one(620, "b.jpg"), one(620, "a.jpg"), one(5, "c.jpg"), one(9, "d.jpg"), one(620, "../../e.jpg")], "next_cursor": "x" } }).to_string().into_bytes())
        });
        let f = gamer_folders(sites.clone(), &[(620, "Portal 2".into()), (5, "Five".into()), (6, "None".into())]);
        assert_eq!(f.iter().map(|f| (f.name.as_str(), f.pics.len())).collect::<Vec<_>>(), [("Portal 2", 2), ("Five", 1)]);
        assert_eq!(f[0].pics[0], format!("{}/steamcommunity/public/images/items/620/a.jpg", sites.cdn));
        assert_eq!(log.lock().unwrap().len(), 1);
    }

    #[test]
    fn achievements_say_how_many_players_have_them() {
        use crate::achievements::{Of, Reply as R};
        let ask = |private: bool, schema: bool| {
            let (sites, log) = server(move |p| {
                if p.contains("GetGameAchievements") {
                    let one = |id: &str, percent: Value| json!({ "internal_name": id, "localized_name": id, "localized_desc": "Tu es.", "icon": format!("{id}.jpg"), "icon_gray": if id == "D" { String::new() } else { format!("{id}_BW.jpg") }, "hidden": id == "B", "player_percent_unlocked": percent });
                    return Some(json!({ "response": { "achievements": [one("A", json!("73.9")), one("B", json!(1.3)), one("../C", json!("odd")), one("D", json!("0.1"))] } }).to_string().into_bytes());
                }
                if p.contains("GetPlayerAchievements") && !private {
                    return Some(br#"{"playerstats":{"achievements":[{"apiname":"A","achieved":1,"unlocktime":9},{"apiname":"B","achieved":0,"unlocktime":0}]}}"#.to_vec());
                }
                if p.contains("GetSchemaForGame") && schema {
                    return Some(b"{}".to_vec());
                }
                let mut small = std::io::Cursor::new(vec![]);
                image::RgbImage::new(32, 32).write_to(&mut small, image::ImageFormat::Jpeg).unwrap();
                p.starts_with("/cdn/").then(|| small.into_inner())
            });
            let (out, d) = (Mutex::new(vec![]), dir(&format!("achievements-{private}-{schema}")));
            achievements(sites, "KEY", Some(7), 620, "de", &d, |r| {
                out.lock().unwrap().push(r);
                true
            });
            let _ = fs::remove_dir_all(d);
            let log = log.lock().unwrap().clone();
            (out.into_inner().unwrap(), log)
        };
        let (r, log) = ask(false, true);
        let R::List { of: Of::Steam(620), list } = &r[0] else { panic!("{r:?}") };
        assert_eq!(list.iter().map(|a| (a.unlocked, a.players, a.secret)).collect::<Vec<_>>(), [(Some(9), Some(739), false), (None, Some(13), true), (None, Some(1), false), (None, None, false)]);
        assert!(log[0].contains("language=german") && !log[0].contains("KEY"), "{}", log[0]);
        assert!(["/apps/620/A.jpg", "/apps/620/B_BW.jpg", "/apps/620/D.jpg"].iter().all(|f| log[2..].iter().any(|l| l.ends_with(f))), "{log:?}");
        assert!(r.len() == 4 && log.len() == 5, "a name that leads elsewhere is not fetched");
        assert!(matches!(ask(true, true).0[..], [R::Failed(Of::Steam(620), why)] if why.contains("private")));
        assert!(matches!(ask(true, false).0[..], [R::Failed(Of::Steam(620), why)] if why.contains("key")));
    }

    #[test]
    fn progress_in_all_games_is_asked_for_and_kept() {
        use crate::achievements::{Of, Reply as R};
        let d = dir("progress");
        let run = |refuse: bool| {
            let (sites, _) = server(move |p| {
                let app = |n: u32| p.contains(&format!("appid={n}&")) || p.ends_with(&format!("appid={n}"));
                if p.contains("GetPlayerAchievements") && !refuse && app(1) {
                    return Some(br#"{"playerstats":{"achievements":[{"apiname":"A","achieved":1},{"apiname":"B","achieved":0},{"apiname":"C","achieved":0}]}}"#.to_vec());
                }
                // The second has none, and the third is private.
                p.contains("GetGameAchievements").then(|| if app(2) { br#"{"response":{}}"#.to_vec() } else { br#"{"response":{"achievements":[{}]}}"#.to_vec() })
            });
            let out = Mutex::new(vec![]);
            all_achievements(sites, "KEY", Some(7), vec![1, 2, 3], &d, |r| {
                out.lock().unwrap().push(r);
                true
            });
            let mut why = None;
            let mut v: Vec<_> = out.into_inner().unwrap().into_iter().filter_map(|r| match r {
                R::Progress(Of::Steam(a), p) => Some((a, p)),
                R::AllGames(w) => { why = Some(w); None }
                r => panic!("{r:?}"),
            }).collect();
            v.sort();
            (v, why.unwrap())
        };
        assert_eq!(run(false), (vec![(1, Some((1, 3))), (2, None)], None));
        // The next time it is there at once, even if Steam then refuses.
        let (v, why) = run(true);
        assert_eq!(v, [(1, Some((1, 3))), (2, None), (2, None)]);
        assert!(why.is_some_and(|w| w.contains("key")));
        fs::remove_dir_all(d).unwrap();
    }

    /// Every picture of some real games. Steam itself is asked, except for what the user has, which takes a key.
    /// With `KEEP` set to a folder, the pictures stay there.
    #[test]
    #[ignore]
    fn real_achievements() {
        use crate::achievements::Reply as R;
        let keep = std::env::var("KEEP").ok().map(PathBuf::from);
        let d = keep.clone().unwrap_or_else(|| dir("realachievements"));
        for app in [620, 730, 440, 105600, 367520, 1245620] {
            let real = Client::new(Sites::default(), "");
            let all = real.json(&format!("{}/IPlayerService/GetGameAchievements/v1/", real.sites.api), &[("appid", &app.to_string()), ("language", "english")]).unwrap_or_default();
            let ids: Vec<_> = all["response"]["achievements"].as_array().unwrap().iter().step_by(2).map(|a| json!({ "apiname": a["internal_name"], "achieved": 1, "unlocktime": 5 })).collect();
            let (fake, _) = server(move |p| Some(if p.contains("GetGameAchievements") { all.to_string() } else { json!({ "playerstats": { "achievements": ids } }).to_string() }.into_bytes()));
            let (out, start) = (Mutex::new(vec![]), std::time::Instant::now());
            achievements(Sites { api: fake.api, ..Sites::default() }, "KEY", Some(7), app, "en", &d, |r| {
                out.lock().unwrap().push(r);
                true
            });
            let out = out.into_inner().unwrap();
            let R::List { list, .. } = &out[0] else { panic!("{:?}", out[0]) };
            let got: HashMap<&str, &PathBuf> = out.iter().filter_map(|r| if let R::Icon(_, picture, p) = r { Some((picture.as_str(), p)) } else { None }).collect();
            println!("{app}: {} pictures for {} achievements in {:.1} s", got.len(), list.len(), start.elapsed().as_secs_f64());
            for a in list {
                let p = got.get(a.picture.as_str()).unwrap_or_else(|| panic!("{app}: no picture for {} from {}", a.name, a.picture));
                assert!(image::open(p).is_ok(), "{p:?}");
            }
        }
        if keep.is_none() {
            fs::remove_dir_all(d).unwrap();
        }
    }

    #[test]
    fn friends_are_asked_for_and_their_pictures_saved() {
        use crate::friends::Reply as R;
        let (sites, log) = server(|p| {
            if p.contains("GetFriendList") {
                return Some(br#"{"friendslist":{"friends":[{"steamid":"1"},{"steamid":"2"},{"steamid":"3"}]}}"#.to_vec());
            }
            if p.contains("GetPlayerSummaries") {
                return Some(
                    br#"{"response":{"players":[{"steamid":"1","personaname":"Zoe","personastate":1,"avatarfull":"BASE/a1.jpg"},
                        {"steamid":"2","personaname":"Off","personastate":0},{"steamid":"3","personaname":"Amy","personastate":3,"gameextrainfo":"Portal 2"}]}}"#
                        .to_vec(),
                );
            }
            None
        });
        let ask = |sites: &Sites, user| {
            let out = Mutex::new(vec![]);
            friends_online(sites.clone(), "KEY", user, &dir("friends"), |r| {
                out.lock().unwrap().push(r);
                true
            });
            out.into_inner().unwrap()
        };
        let r = ask(&sites, Some(76561197960265729));
        let R::Online { friends, total } = &r[0] else { panic!("{r:?}") };
        assert_eq!((friends.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), *total), (vec!["Amy", "Zoe"], 3));
        let log = log.lock().unwrap();
        assert!(log[0].contains("key=KEY") && log[0].contains("steamid=76561197960265729"));
        assert!(log[1].contains("steamids=1%2C2%2C3") || log[1].contains("steamids=1,2,3"), "{}", log[1]);
        assert!(matches!(ask(&sites, None)[0], R::Failed(_)), "nobody has signed in to Steam here");
        // A picture's address comes from Steam, so its name must not lead anywhere else on the disk.
        let (one, _) = server(|_| Some(jpeg()));
        assert!(matches!(ask(&one, Some(1))[..], [R::Failed(_)]), "not an answer at all");
    }

    #[test]
    #[ignore]
    fn real_grid() {
        let key = std::env::var("STEAMGRIDDB_KEY").expect("set STEAMGRIDDB_KEY");
        let d = dir("realgrid");
        let run = |q: Ask| {
            let all = Mutex::new(vec![]);
            ask(Sites::default(), &key, &d, q, |r| {
                all.lock().unwrap().push(r);
                true
            });
            all.into_inner().unwrap()
        };
        for (g, kind) in [
            (game("Portal 2", "steam://rungameid/620"), Kind::Cover),
            (game("Minecraft", "mc.exe"), Kind::Cover),
            (game("Halo 2", "h2.exe"), Kind::Wide),
            (game("Prey", "prey.exe"), Kind::Cover),
        ] {
            let all = run(Ask::Game(g.clone(), kind));
            let thumbs = all.iter().filter(|r| matches!(r, Reply::Thumb(..))).count();
            match &all[0] {
                Reply::Pictures(m, v) => {
                    println!("{}: {} with {} pictures, {thumbs} previews", g.title, m.name, v.len());
                    println!("    {:?}", run(Ask::Save(g, v[0].clone(), kind))[0]);
                }
                r => println!("{}: {r:?}", g.title),
            }
        }
        println!("{:?}", run(Ask::Search("zelda breath".into()))[0]);
        println!("{}", d.display());
    }

    /// Uses the network: `cargo test real_faces -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_faces() {
        let d = dir("faces");
        let games = [(620, "Portal 2".to_string()), (292030, "The Witcher 3".into()), (400, "Portal".into())];
        let f = gamer_folders(Sites::default(), &games);
        println!("{:?}", f.iter().map(|f| (&f.name, f.pics.len())).collect::<Vec<_>>());
        assert!(f.len() >= 2 && f[0].pics.len() >= 4);
        let got = Mutex::new(vec![]);
        gamer_pictures(&d, f[0].pics.clone(), |a, p| {
            println!("{a}: {:?}", p.as_ref().map(|p| image::image_dimensions(p).unwrap()));
            got.lock().unwrap().push(p.is_some());
            true
        });
        assert!(got.into_inner().unwrap().iter().all(|p| *p));
        // Two from each of Microsoft's servers, and a profile that is known to be there.
        let mut s = crate::state::tests::state();
        s.open_gamer(0.0);
        let some: Vec<String> = s.gamer.folders.iter().filter(|f| ["Xbox 360", "Xbox One", "Halo 3", "Rare"].contains(&f.name.as_str())).map(|f| f.pics[0].clone()).collect();
        assert_eq!(some.len(), 4);
        gamer_pictures(&d, some, |a, p| {
            assert!(p.is_some(), "{a}");
            true
        });
        let p = profile(Sites::default(), 76561197960287930, Profile::default(), &d);
        println!("{p:?}");
        assert!(!p.name.is_empty());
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
        learn(Sites::default(), &d, &g, |_| true);
        use_info(&d, &mut g);
        for g in &g[..6] {
            let h = hero(Sites::default(), "", &d, g).map(|p| image::image_dimensions(p).unwrap());
            println!("{}: {:?}, {h:?}", g.title, g.info);
            assert!(h.is_some() && g.info.as_ref().is_some_and(|i| !i.genres.is_empty() && !i.about.is_empty()));
        }
        // Steam's answer to a key that is not one.
        friends_online(Sites::default(), &"0".repeat(32), Some(76561197960435530), &d, |r| {
            println!("{r:?}");
            assert!(matches!(r, friends::Reply::BadKey));
            true
        });
    }
}
