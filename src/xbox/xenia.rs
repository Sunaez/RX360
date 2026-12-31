//! Xenia itself: getting it, keeping it up to date, going back a version, and finding out what the one
//! that is here can do.
//!
//! Everything is in the folder `xenia` in the data folder. Each version has a folder of its own in
//! `builds`, and the saved games, profiles and settings are apart from that in `data`, so that no
//! update can touch them. It all comes from Xenia Canary's own page on GitHub, is checked, and is
//! unpacked by RX360 itself: no other program is run for it, and nothing at all happens before the user
//! has said yes once.
use super::{config::Known, profile::Xuid};
use crate::note;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Component, Path, PathBuf},
    time::UNIX_EPOCH,
};

const REPO: &str = "xenia-canary/xenia-canary";
const FILE: &str = "xenia_canary_windows.7z";
const PROGRAM: &str = "xenia_canary.exe";
/// Look for a newer one this often, in seconds.
pub const DAY: u64 = 86_400;
/// The download is about 4 MB, and what is in it about 20.
const MOST_DOWNLOAD: u64 = 300 << 20;
const MOST_UNPACKED: u64 = 1 << 30;
/// How many copies of the profiles are kept.
const BACKUPS: usize = 3;
/// A Xenia with fewer of the settings RX360 knows is something else, or has changed too much.
const ENOUGH: usize = 20;

/// Where to get it. Tests point this at a server of their own.
#[derive(Clone, Debug)]
pub struct Sites {
    pub api: String,
    pub web: String,
}

impl Default for Sites {
    fn default() -> Self {
        Self { api: "https://api.github.com".into(), web: "https://github.com".into() }
    }
}

/// `xbox.json`: what goes for this PC, whoever is playing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// The folders with games in them.
    pub folders: Vec<PathBuf>,
    /// A Xenia the user has set up themselves, instead of the one RX360 looks after.
    pub own: Option<PathBuf>,
    /// The version in use, and the one before it.
    pub build: Option<String>,
    pub before: Option<String>,
    /// The user went back from this one, so it is not put in again.
    pub skip: Option<String>,
    pub auto_update: bool,
    /// When a newer one was last looked for, in Unix seconds.
    pub checked: u64,
    pub every: super::config::Every,
    /// The choices for single games, by their target.
    pub games: BTreeMap<String, super::config::Own>,
}

impl Default for Kept {
    fn default() -> Self {
        Self { folders: vec![], own: None, build: None, before: None, skip: None, auto_update: true, checked: 0, every: Default::default(), games: BTreeMap::new() }
    }
}

pub const KEPT: &str = "xbox.json";

impl Kept {
    /// A damaged file is put aside, and said to be so.
    pub fn read(dir: &Path, problems: &mut Vec<crate::library::Problem>) -> Self {
        crate::library::read_kept(&dir.join(KEPT))
            .unwrap_or_else(|p| {
                note!(Error, "xbox", "the choices for Xbox 360 games cannot be read"; why = p.words());
                problems.push(p);
                None
            })
            .unwrap_or_default()
    }
}

/// The folders of RX360's own Xenia, in the data folder `dir`.
pub fn root(dir: &Path) -> PathBuf {
    dir.join("xenia")
}
pub fn data(dir: &Path) -> PathBuf {
    root(dir).join("data")
}
/// Things that can be fetched or worked out again at any time.
pub fn cache(dir: &Path) -> PathBuf {
    root(dir).join("cache")
}
fn builds(dir: &Path) -> PathBuf {
    root(dir).join("builds")
}
fn backups(dir: &Path) -> PathBuf {
    root(dir).join("backups")
}

/// A Xenia that can be used.
#[derive(Clone, Debug, PartialEq)]
pub struct Here {
    pub exe: PathBuf,
    /// Its settings, and what it keeps for the console.
    pub storage: PathBuf,
    /// Its profiles and saved games.
    pub content: PathBuf,
    /// The one RX360 looks after.
    pub ours: bool,
}

/// The Xenia to use, if there is one.
pub fn find(dir: &Path, kept: &Kept) -> Option<Here> {
    if let Some(exe) = kept.own.as_ref().filter(|p| p.is_file()) {
        return Some(of_the_user(exe, documents().as_deref()));
    }
    let exe = builds(dir).join(kept.build.as_ref()?).join(PROGRAM);
    exe.is_file().then(|| Here { exe, storage: data(dir), content: data(dir).join("content"), ours: true })
}

fn documents() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("Documents"))
}

/// Where Xenia writes its own settings down.
const CONFIG: &str = "xenia-canary.config.toml";

impl Here {
    /// Who was signed in as the second, third and fourth player when Xenia was closed. They are again the
    /// next time.
    pub fn others(&self) -> [Option<super::profile::Xuid>; 3] {
        let file = fs::read_to_string(self.storage.join(CONFIG)).unwrap_or_default();
        [1, 2, 3].map(|slot| match super::config::in_file(&file, &format!("logged_profile_slot_{slot}_xuid")) {
            Some(super::config::Value::Text(t)) => super::profile::Xuid::parse(&t),
            _ => None,
        })
    }
}

/// Where a Xenia that the user has set up keeps its things. That is beside it, unless its settings say
/// otherwise; older ones used the documents folder.
fn of_the_user(exe: &Path, documents: Option<&Path>) -> Here {
    let beside = exe.parent().unwrap_or(Path::new("")).to_path_buf();
    let used = |d: &Path| d.join(CONFIG).is_file() || d.join("content").is_dir() || d.join("portable.txt").is_file();
    let mut storage = documents.map(|d| d.join("Xenia")).filter(|d| used(d) && !used(&beside)).unwrap_or(beside);
    let said = |storage: &Path, key: &str| match super::config::in_file(&fs::read_to_string(storage.join(CONFIG)).unwrap_or_default(), key) {
        Some(super::config::Value::Text(t)) if !t.is_empty() => Some(storage.join(t)),
        _ => None,
    };
    if let Some(s) = said(&storage, "storage_root") {
        storage = s;
    }
    let content = said(&storage, "content_root").unwrap_or_else(|| storage.join("content"));
    Here { exe: exe.into(), storage, content, ours: false }
}

/// A version that can be got.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    /// Its name, which is part of a commit's number, so there is no telling which of two is newer.
    pub tag: String,
    url: String,
    size: Option<u64>,
    /// The SHA-256 GitHub has for the file.
    sum: Option<String>,
}

/// It becomes the name of a folder.
fn plain(tag: &str) -> bool {
    !tag.is_empty() && tag.len() < 80 && !tag.starts_with('.') && !tag.ends_with('.') && tag.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// A release, from GitHub's description of it.
fn release(json: &str) -> Result<Release, &'static str> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| "that is no description of a release")?;
    let tag = v["tag_name"].as_str().filter(|t| plain(t)).ok_or("it has no usable name")?;
    let file = v["assets"].as_array().into_iter().flatten().find(|a| a["name"] == FILE).ok_or("it has nothing for Windows")?;
    let url = file["browser_download_url"].as_str().ok_or("it has no address")?;
    let sum = file["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).filter(|d| d.len() == 64);
    Ok(Release { tag: tag.into(), url: url.into(), size: file["size"].as_u64(), sum: sum.map(str::to_lowercase) })
}

/// What the newest version is.
pub fn latest(sites: &Sites) -> Result<Release, String> {
    let ask = || {
        let mut r = crate::art::agent(20).get(format!("{}/repos/{REPO}/releases/latest", sites.api)).header("Accept", "application/vnd.github+json").call().map_err(|e| e.to_string())?;
        let json = r.body_mut().with_config().limit(4 << 20).read_to_string().map_err(|e| e.to_string())?;
        release(&json).map_err(String::from)
    };
    let e = match ask() {
        Ok(r) => return Ok(r),
        Err(e) => e,
    };
    // GitHub only answers so many questions an hour from one address. Its web page knows as well.
    note!(Info, "xenia.update", "GitHub did not answer, so its page is asked"; error = e);
    let r = crate::art::agent(20)
        .get(format!("{}/{REPO}/releases/latest/download/{FILE}", sites.web))
        .config()
        .max_redirects(0)
        .max_redirects_will_error(false)
        .build()
        .call()
        .map_err(|e| e.to_string())?;
    let to = r.headers().get("location").and_then(|l| l.to_str().ok()).unwrap_or_default();
    let tag = to.split_once("/releases/download/").and_then(|(_, r)| r.split_once('/')).map(|r| r.0).filter(|t| plain(t)).ok_or("GitHub does not say which version is the newest")?;
    Ok(Release { tag: tag.into(), url: format!("{}/{REPO}/releases/download/{tag}/{FILE}", sites.web), size: None, sum: None })
}

/// Get the file of a release, and make sure that it is the right one. `progress` hears how many of how
/// many bytes are there.
pub fn download(r: &Release, progress: impl Fn(u64, u64)) -> Result<Vec<u8>, String> {
    let mut answer = crate::art::agent(1800).get(&r.url).call().map_err(|e| e.to_string())?;
    let size = r.size.or_else(|| answer.headers().get("content-length")?.to_str().ok()?.parse().ok()).unwrap_or(0);
    let mut from = answer.body_mut().with_config().limit(MOST_DOWNLOAD).reader();
    let (mut all, mut some) = (Vec::with_capacity(size.min(64 << 20) as usize), vec![0; 128 << 10]);
    loop {
        match from.read(&mut some).map_err(|e| e.to_string())? {
            0 => break,
            n => all.extend_from_slice(&some[..n]),
        }
        progress(all.len() as u64, size);
    }
    let sum = Sha256::digest(&all).iter().map(|b| format!("{b:02x}")).collect::<String>();
    if r.size.is_some_and(|s| s != all.len() as u64) || r.sum.as_ref().is_some_and(|s| *s != sum) {
        note!(Error, "xenia.update", "the download is not the file that was published"; version = r.tag, bytes = all.len(), expected = r.size.unwrap_or(0), sha256 = sum, published = r.sum.as_deref().unwrap_or("not given"));
        return Err(crate::t!("The download is damaged."));
    }
    note!(Info, "xenia.update", "downloaded Xenia"; version = r.tag, bytes = all.len(), sha256 = sum, compared = r.sum.is_some());
    Ok(all)
}

/// Unpack an archive into a new folder.
fn unpack(archive: &[u8], to: &Path) -> Result<usize, String> {
    let mut a = sevenz_rust2::ArchiveReader::new(std::io::Cursor::new(archive), sevenz_rust2::Password::empty()).map_err(|e| e.to_string())?;
    let (mut files, mut room, mut bad) = (0, MOST_UNPACKED, None);
    a.for_each_entries(|e, from| {
        let name = e.name().replace('\\', "/");
        // Only ever into the folder itself.
        let inside = !name.is_empty() && !name.contains(':') && Path::new(&name).components().all(|c| matches!(c, Component::Normal(_)));
        if !inside {
            bad = Some(format!("{name:?} does not belong in it"));
            return Ok(false);
        }
        let at = to.join(&name);
        if e.is_directory() {
            fs::create_dir_all(&at)?;
            return Ok(true);
        }
        if let Some(p) = at.parent() {
            fs::create_dir_all(p)?;
        }
        let n = std::io::copy(&mut from.take(room + 1), &mut fs::File::create(&at)?)?;
        if n > room {
            bad = Some("there is too much in it".into());
            return Ok(false);
        }
        (files, room) = (files + 1, room - n);
        Ok(true)
    })
    .map_err(|e| e.to_string())?;
    bad.map_or(Ok(files), Err)
}

/// Put a version in its folder, once it is certain that it is a Xenia that can be used.
pub fn install(dir: &Path, tag: &str, archive: &[u8]) -> Result<(), String> {
    if !plain(tag) {
        return Err("not a version".into());
    }
    let (new, at) = (builds(dir).join(format!("{tag}.new")), builds(dir).join(tag));
    let done = || {
        let _ = fs::remove_dir_all(&new);
        fs::create_dir_all(&new).map_err(|e| e.to_string())?;
        let files = unpack(archive, &new)?;
        // Windows' own protection may have taken it away already.
        let program = fs::read(new.join(PROGRAM)).map_err(|e| format!("{PROGRAM}: {e}"))?;
        let known = Known::of(&program);
        if !program.starts_with(b"MZ") || known.len() < ENOUGH {
            note!(Error, "xenia.update", "what was downloaded is no Xenia that RX360 can use"; version = tag, files = files, bytes = program.len(), settings = known.len());
            return Err(crate::t!("This version of Xenia is too different."));
        }
        if at.exists() {
            fs::remove_dir_all(&at).map_err(|e| e.to_string())?;
        }
        fs::rename(&new, &at).map_err(|e| e.to_string())?;
        note!(Info, "xenia.update", "unpacked Xenia"; version = tag, files = files, bytes = program.len(), settings = known.len());
        Ok(())
    };
    done().inspect_err(|_| drop(fs::remove_dir_all(&new)))
}

impl Kept {
    /// Use a version that was just installed.
    pub fn switch(&mut self, tag: &str) {
        if self.build.as_deref() != Some(tag) {
            self.before = self.build.replace(tag.into());
        }
        self.skip = None;
    }

    /// Whether there is a version to go back to.
    pub fn can_go_back(&self, dir: &Path) -> bool {
        self.own.is_none() && self.before.as_ref().is_some_and(|b| builds(dir).join(b).join(PROGRAM).is_file())
    }

    /// The one before, instead of the one in use. Doing it again undoes it.
    pub fn go_back(&mut self) {
        if self.before.is_some() {
            std::mem::swap(&mut self.build, &mut self.before);
            self.skip = self.before.clone();
        }
    }

    /// Whether this version should be got: not if it is here, or was not wanted.
    pub fn wants(&self, r: &Release) -> bool {
        self.build.as_ref() != Some(&r.tag) && self.skip.as_ref() != Some(&r.tag)
    }
}

/// Remove the versions that are not used any more, and what is left of a download that was cut short.
pub fn tidy(dir: &Path, kept: &Kept) {
    for p in fs::read_dir(builds(dir)).into_iter().flatten().flatten().map(|e| e.path()) {
        let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if kept.build.as_ref() != Some(&name) && kept.before.as_ref() != Some(&name) {
            let r = fs::remove_dir_all(&p);
            note!(Info, "xenia.update", "removed an old version"; version = name, worked = r.is_ok());
        }
    }
}

fn copy_all(from: &Path, to: &Path) -> std::io::Result<(usize, u64)> {
    fs::create_dir_all(to)?;
    let mut sum = (0, 0);
    for e in fs::read_dir(from)? {
        let e = e?;
        let (kind, at) = (e.file_type()?, to.join(e.file_name()));
        if kind.is_dir() {
            let (n, b) = copy_all(&e.path(), &at)?;
            sum = (sum.0 + n, sum.1 + b);
        } else if kind.is_file() {
            sum = (sum.0 + 1, sum.1 + fs::copy(e.path(), &at)?);
        }
    }
    Ok(sum)
}

/// Copy the profiles, and all that was saved with them, and keep the last few of these copies.
pub fn back_up(dir: &Path, content: &Path, why: &str) -> Result<Option<PathBuf>, String> {
    // Whoever asks is about to change them, so not being able to look must stop that.
    let look = || -> std::io::Result<Vec<PathBuf>> {
        let all = match fs::read_dir(content) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
            r => r?,
        };
        let mut people = vec![];
        for e in all {
            let p = e?.path();
            if p.file_name().and_then(|n| n.to_str()).and_then(Xuid::parse).is_some() && fs::metadata(&p)?.is_dir() {
                people.push(p);
            }
        }
        Ok(people)
    };
    let people = look().map_err(|e| {
        note!(Error, "xenia.backup", "the profiles could not be looked at"; why = why, folder = content.display(), error = e);
        e.to_string()
    })?;
    if people.is_empty() {
        return Ok(None);
    }
    let all = backups(dir);
    // Year, month, day and so on in one number, so that their names are in the order of time.
    let now: u64 = crate::log::stamp(crate::log::millis()).chars().filter(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0);
    let last = fs::read_dir(&all).into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.parse::<u64>().ok()).max().unwrap_or(0);
    let at = all.join(now.max(last + 1).to_string());
    let mut sum = (0, 0);
    for p in &people {
        match copy_all(p, &at.join(p.file_name().unwrap_or_default())) {
            Ok((n, b)) => sum = (sum.0 + n, sum.1 + b),
            Err(e) => {
                let _ = fs::remove_dir_all(&at);
                note!(Error, "xenia.backup", "the profiles could not be copied"; why = why, error = e);
                return Err(e.to_string());
            }
        }
    }
    let mut old: Vec<PathBuf> = fs::read_dir(&all).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir() && p.file_name().is_some_and(|n| n.to_str().is_some_and(|n| n.parse::<u64>().is_ok()))).collect();
    old.sort();
    let extra = old.len().saturating_sub(BACKUPS);
    old.iter().take(extra).for_each(|p| drop(fs::remove_dir_all(p)));
    note!(Info, "xenia.backup", "copied the profiles"; why = why, profiles = people.len(), files = sum.0, bytes = sum.1, to = at.display());
    Ok(Some(at))
}

/// Which settings a program has, as it was worked out before.
#[derive(Serialize, Deserialize)]
struct Looked {
    path: PathBuf,
    size: u64,
    time: u64,
    known: Known,
    /// How many were looked for. A newer RX360 may know more of them.
    #[serde(default)]
    of: usize,
}

/// The settings that the Xenia at `exe` has. Reading it takes a moment, so that is done once.
pub fn known(cache: &Path, exe: &Path) -> Result<Known, String> {
    let file = cache.join("settings.json");
    let m = fs::metadata(exe).map_err(|e| e.to_string())?;
    let time = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    let old: Option<Looked> = fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok());
    if let Some(o) = old.filter(|o| o.path == exe && (o.size, o.time, o.of) == (m.len(), time, super::config::COUNT) && o.known.len() > 0) {
        return Ok(o.known);
    }
    let known = Known::of(&fs::read(exe).map_err(|e| e.to_string())?);
    note!(Info, "xenia.settings", "looked at which settings this Xenia has"; program = exe.display(), bytes = m.len(), settings = known.len());
    let looked = Looked { path: exe.into(), size: m.len(), time, known, of: super::config::COUNT };
    let _ = fs::create_dir_all(cache);
    if let Err(e) = crate::library::save(&file, &looked) {
        note!(Warn, "xenia.settings", "that could not be kept"; error = e);
    }
    Ok(looked.known)
}

/// Whether a program the user points at is a Xenia that can be used.
pub fn is_xenia(exe: &Path) -> bool {
    // It is about 20 MB. Anything much larger is not worth reading.
    fs::metadata(exe).is_ok_and(|m| m.is_file() && m.len() < 500 << 20) && fs::read(exe).is_ok_and(|b| b.starts_with(b"MZ") && Known::of(&b).len() >= ENOUGH)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{log::tests::said, xbox::{config, profile, tests::{dir, server}}};
    use std::cell::RefCell;

    /// Made with `7z a -mx9`, as Xenia's own are: a program with nothing in it but the names of its
    /// settings, and a licence.
    const ARCHIVE: &[u8] = include_bytes!("../../assets/tests/xenia.7z");

    fn sum(b: &[u8]) -> String {
        Sha256::digest(b).iter().map(|b| format!("{b:02x}")).collect()
    }
    fn describe(base: &str, tag: &str, file: &[u8]) -> String {
        serde_json::json!({ "tag_name": tag, "assets": [
            { "name": "xenia_canary_linux.AppImage", "browser_download_url": "http://x", "size": 1 },
            { "name": FILE, "browser_download_url": format!("{base}/{tag}.7z"), "size": file.len(), "digest": format!("sha256:{}", sum(file)) },
        ]}).to_string()
    }
    fn sites(base: &str) -> Sites {
        Sites { api: format!("{base}/api"), web: format!("{base}/web") }
    }
    /// Its own address is part of what a server says, so it is asked for that first.
    pub(crate) fn github(tag: &'static str, api: bool) -> (Sites, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        let file = ARCHIVE;
        let own = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let base = own.clone();
        let (b, asked) = server(move |p| {
            let base = base.lock().unwrap().clone();
            match p {
                "/api/repos/xenia-canary/xenia-canary/releases/latest" if api => Some(describe(&base, tag, file).into_bytes()),
                "/web/xenia-canary/xenia-canary/releases/latest/download/xenia_canary_windows.7z" => Some(format!("{base}/web/xenia-canary/xenia-canary/releases/download/{tag}/{FILE}").into_bytes()),
                p if p.ends_with(".7z") => Some(file.to_vec()),
                _ => None,
            }
        });
        *own.lock().unwrap() = b.clone();
        (sites(&b), asked)
    }

    #[test]
    fn xenia_is_found_downloaded_checked_and_unpacked() {
        let (d, (s, _)) = (dir("xenia"), github("9f27f98", true));
        let r = latest(&s).unwrap();
        assert_eq!((r.tag.as_str(), r.size, r.sum.is_some()), ("9f27f98", Some(ARCHIVE.len() as u64), true));
        let heard = RefCell::new(vec![]);
        let b = download(&r, |n, of| heard.borrow_mut().push((n, of))).unwrap();
        assert_eq!(heard.borrow().last(), Some(&(ARCHIVE.len() as u64, ARCHIVE.len() as u64)));
        install(&d, &r.tag, &b).unwrap();
        let mut kept = Kept::default();
        assert!(find(&d, &kept).is_none() && kept.wants(&r));
        kept.switch(&r.tag);
        assert!(!kept.wants(&r));
        let here = find(&d, &kept).unwrap();
        assert_eq!((here.storage.clone(), here.content.clone(), here.ours), (d.join("xenia/data"), d.join("xenia/data/content"), true));
        // This sample is from before RX360 knew of achievements and of other players.
        let k = known(&cache(&d), &here.exe).unwrap();
        assert!(k.len() == super::super::config::COUNT - 4 && !k.has("show_achievement_notification") && !k.has("logged_profile_slot_1_xuid"), "{k:?}");
        assert!(is_xenia(&here.exe) && here.exe.with_file_name("LICENSE").is_file());
        assert!(said().iter().any(|l| l.contains(r#""downloaded Xenia" version=9f27f98"#) && l.contains("compared=true")));
    }

    #[test]
    fn when_github_has_had_enough_its_page_still_says_which_is_newest() {
        let (s, asked) = github("02d2cb5", false);
        let r = latest(&s).unwrap();
        assert_eq!((r.tag.as_str(), r.size, r.sum.as_ref()), ("02d2cb5", None, None));
        assert_eq!(download(&r, |_, _| {}).unwrap(), ARCHIVE);
        assert_eq!(asked.lock().unwrap().len(), 3);
        assert!(said().iter().any(|l| l.contains("compared=false")));
        assert!(latest(&Sites { api: "http://127.0.0.1:9".into(), web: "http://127.0.0.1:9".into() }).is_err());
    }

    #[test]
    fn a_damaged_download_goes_no_further() {
        let (s, _) = github("9f27f98", true);
        let mut r = latest(&s).unwrap();
        r.sum = Some("0".repeat(64));
        assert_eq!(download(&r, |_, _| {}).unwrap_err(), "The download is damaged.");
        r.sum = None;
        r.size = Some(5);
        assert!(download(&r, |_, _| {}).is_err());
        assert!(said().iter().any(|l| l.starts_with("ERROR xenia.update") && l.contains("published=\"not given\"")));
        let d = dir("xenia-damaged");
        for bad in [&b"not an archive"[..], &ARCHIVE[..ARCHIVE.len() / 2], &[]] {
            assert!(install(&d, "abc", bad).is_err());
        }
        assert!(install(&d, "../abc", ARCHIVE).is_err());
        assert_eq!(fs::read_dir(builds(&d)).unwrap().count(), 0, "nothing is left behind");
    }

    #[test]
    fn what_github_says_is_not_simply_believed() {
        let r = |json: &str| release(json).map(|r| r.tag);
        assert!(r("<html>").is_err() && r("{}").is_err());
        assert_eq!(r(r#"{"tag_name": "abc", "assets": []}"#), Err("it has nothing for Windows"));
        for tag in ["../..", "a/b", ".hidden", "", "a b", "c:"] {
            assert!(r(&describe("", tag, b"")).is_err(), "{tag}");
        }
        assert_eq!(r(&describe("", "9f27f98_canary_experimental", b"")).unwrap(), "9f27f98_canary_experimental");
    }

    #[test]
    fn an_archive_cannot_reach_outside_its_folder() {
        // With files called `../out.txt` and `a.txt` in it.
        const BAD: &[u8] = include_bytes!("../../assets/tests/outside.7z");
        let d = dir("xenia-outside");
        let to = d.join("in/side");
        fs::create_dir_all(&to).unwrap();
        assert!(unpack(BAD, &to).unwrap_err().contains("does not belong"));
        assert!(!d.join("in/out.txt").exists());
    }

    #[test]
    fn the_version_before_stays_until_there_is_another() {
        let d = dir("xenia-back");
        let mut k = Kept::default();
        for tag in ["a", "b", "c"] {
            install(&d, tag, ARCHIVE).unwrap();
            k.switch(tag);
            tidy(&d, &k);
        }
        let there = || {
            let mut v: Vec<String> = fs::read_dir(builds(&d)).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
            v.sort();
            v
        };
        assert_eq!(there(), ["b", "c"]);
        assert!(k.can_go_back(&d));
        k.go_back();
        assert_eq!((k.build.as_deref(), k.before.as_deref()), (Some("b"), Some("c")));
        let new = |tag: &str| Release { tag: tag.into(), url: String::new(), size: None, sum: None };
        assert!(!k.wants(&new("c")), "the user has just left that one");
        assert!(k.wants(&new("d")));
        k.go_back();
        assert_eq!(k.build.as_deref(), Some("c"));
        fs::remove_dir_all(builds(&d).join("b")).unwrap();
        assert!(!k.can_go_back(&d));
        k.switch("c");
        assert_eq!(k.before.as_deref(), Some("b"), "the same again changes nothing");
    }

    #[test]
    fn the_last_three_copies_of_the_profiles_are_kept() {
        let d = dir("xenia-backup");
        let content = data(&d).join("content");
        assert_eq!(back_up(&d, &content, "test"), Ok(None), "there is nothing to copy");
        fs::write(d.join("odd"), b"no folder").unwrap();
        assert!(back_up(&d, &d.join("odd"), "test").is_err(), "not being able to look is not the same as nothing");
        said();
        let id = profile::create(&content, "Tester", 0).unwrap();
        let save = content.join(id.to_string()).join("4D5307E6/00000001/save/data.bin");
        fs::create_dir_all(save.parent().unwrap()).unwrap();
        fs::create_dir_all(content.join("0000000000000000/4D5307E6")).unwrap();
        let mut at = vec![];
        for n in 0..5u8 {
            fs::write(&save, [n]).unwrap();
            at.push(back_up(&d, &content, "test").unwrap().unwrap());
        }
        assert_eq!(at.iter().map(|p| p.exists()).collect::<Vec<_>>(), [false, false, true, true, true]);
        assert_eq!(fs::read(at[4].join(id.to_string()).join("4D5307E6/00000001/save/data.bin")).unwrap(), [4]);
        assert!(profile::exists(&at[4], id) && !at[4].join("0000000000000000").exists());
        assert!(said().iter().any(|l| l.contains(r#""copied the profiles" why=test profiles=1 files=2"#)));
    }

    #[test]
    fn a_xenia_of_the_user_keeps_its_things_where_it_had_them() {
        let d = dir("xenia-own");
        let (exe, docs) = (d.join("X/xenia_canary.exe"), d.join("Documents"));
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, b"MZ").unwrap();
        assert!(!is_xenia(&exe), "it has none of the settings");
        let kept = Kept { own: Some(exe.clone()), build: Some("abc".into()), ..Default::default() };
        assert_eq!(find(&d, &kept).unwrap().storage, d.join("X"));
        // An old one, that used the documents folder.
        fs::create_dir_all(docs.join("Xenia/content")).unwrap();
        assert_eq!(of_the_user(&exe, Some(&docs)).content, docs.join("Xenia/content"));
        fs::write(d.join("X/portable.txt"), "").unwrap();
        assert_eq!(of_the_user(&exe, Some(&docs)).content, d.join("X/content"));
        fs::write(d.join("X/xenia-canary.config.toml"), format!("[Storage]\ncontent_root = 'games' # x\nstorage_root = '{}'\n", d.join("Else").display())).unwrap();
        fs::create_dir_all(d.join("Else")).unwrap();
        assert_eq!(of_the_user(&exe, None).content, d.join("Else/content"));
        fs::write(d.join("Else/xenia-canary.config.toml"), "content_root = 'games'").unwrap();
        assert_eq!(of_the_user(&exe, None).content, d.join("Else/games"));
        // It is gone, and there is no other.
        fs::remove_file(&exe).unwrap();
        assert!(find(&d, &kept).is_none());
    }

    #[test]
    fn a_program_is_only_looked_through_once() {
        let d = dir("xenia-known");
        let exe = d.join("x.exe");
        fs::write(&exe, b"MZ\0gpu\0vsync\0").unwrap();
        let k = known(&d, &exe).unwrap();
        assert!(k.has("vsync") && !k.has("cl"));
        said();
        assert_eq!(known(&d, &exe).unwrap(), k);
        assert!(said().is_empty());
        fs::write(&exe, b"MZ\0gpu\0vsync\0cl\0").unwrap();
        assert!(known(&d, &exe).unwrap().has("cl"), "it is another one now");
        assert!(known(&d, &d.join("none.exe")).is_err());
    }

    #[test]
    fn choices_survive_a_newer_or_older_rx360() {
        let k: Kept = serde_json::from_str(r#"{"folders": ["D:\\Games"], "games": {"xenia:1": {"quality": "high"}}, "from the future": 1}"#).unwrap();
        assert!(k.auto_update && k.every.optimised && k.folders.len() == 1);
        assert_eq!(k.games["xenia:1"].quality, Some(config::Quality::High));
        assert_eq!(serde_json::from_str::<Kept>(&serde_json::to_string(&k).unwrap()).unwrap(), k);
    }

    /// Gets the real thing: cargo test real_xenia -- --ignored --nocapture
    #[test]
    #[ignore]
    fn the_real_xenia_can_be_got_and_understood() {
        let d = dir("xenia-real");
        let r = latest(&Sites::default()).unwrap();
        println!("{r:?}");
        let b = download(&r, |_, _| {}).unwrap();
        install(&d, &r.tag, &b).unwrap();
        let mut k = Kept::default();
        k.switch(&r.tag);
        let known = known(&cache(&d), &find(&d, &k).unwrap().exe).unwrap();
        let missing: Vec<&str> = config::names().filter(|n| !known.has(n)).collect();
        println!("{} settings, without {missing:?}", known.len());
        assert!(missing.is_empty(), "{missing:?}");
    }
}
