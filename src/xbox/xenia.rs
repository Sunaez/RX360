//! Xenia itself: which one is used, going back to the one before, and finding out what the one that is here can do.
//!
//! It comes from Xenia Canary's own page on GitHub. RX360 gets it after a yes, into `builds` in the folder `xenia` in the data
//! folder, or the user does, and it stays where they put it. Its settings, and the saved games and profiles, are in that
//! folder too, so that no other version can touch them.
use super::{config::Known, profile::Xuid};
use crate::{
    emu::{
        files::{copy_all, drop_old_backups, new_backup},
        get,
        own::{self, Program},
    },
    note,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

pub const XENIA: Program = Program {
    name: "Xenia",
    file: PROGRAM,
    page: "https://github.com/xenia-canary/xenia-canary/releases/latest",
    area: "xenia.get",
    good: is_xenia,
    on_github: get::Program { name: "Xenia", repo: "xenia-canary/xenia-canary", area: "xenia.get", file: |_| "xenia_canary_windows.7z".into(), newest: "latest/download/xenia_canary_windows.7z" },
};
const PROGRAM: &str = "xenia_canary.exe";
/// How many copies of the profiles are kept.
const BACKUPS: usize = 3;
/// A Xenia with fewer of the settings RX360 knows is something else, or has changed too much.
const ENOUGH: usize = 20;

/// `xbox.json`: what goes for this PC, whoever is playing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// The folders with games in them.
    pub folders: Vec<PathBuf>,
    /// A Xenia that the user has set up, and that keeps its own settings and saved games.
    pub own: Option<PathBuf>,
    /// The one in use, and the one before it: where it is, or the name of its folder in `builds`.
    pub build: Option<String>,
    pub before: Option<String>,
    /// Ask in the way of the Guide who is playing when a game wants to know, and not in Xenia's window.
    pub ask: bool,
    pub every: super::config::Every,
    /// The choices for single games, by their target.
    pub games: BTreeMap<String, super::config::Own>,
}

impl Default for Kept {
    fn default() -> Self {
        Self { folders: vec![], own: None, build: None, before: None, ask: true, every: Default::default(), games: BTreeMap::new() }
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

/// The folders for Xenia, in the data folder `dir`.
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
pub fn builds(dir: &Path) -> PathBuf {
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
    /// RX360 keeps its settings and saved games.
    pub ours: bool,
}

/// The Xenia to use, if there is one.
pub fn find(dir: &Path, kept: &Kept) -> Option<Here> {
    if let Some(exe) = kept.own.as_ref().filter(|p| p.is_file()) {
        return Some(of_the_user(exe, documents().as_deref()));
    }
    let exe = own::place(&builds(dir), kept.build.as_ref()?, PROGRAM);
    exe.is_file().then(|| Here { exe, storage: data(dir), content: data(dir).join("content"), ours: true })
}

fn documents() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("Documents"))
}

/// Where Xenia writes its own settings down.
const CONFIG: &str = "xenia-canary.config.toml";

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

/// Use this program from now on, with the settings and saved games that RX360 keeps. Says what its `build` is.
pub fn take(dir: &Path, exe: &Path) -> Result<String, String> {
    // Nothing of it is touched, but another Xenia could change it in a way that the one before cannot read.
    back_up(dir, &data(dir).join("content"), "before-another-version")?;
    own::build(&builds(dir), exe)
}

/// Whether someone has played with this one on its own.
pub fn has_own(exe: &Path) -> bool {
    !super::profile::list(&of_the_user(exe, documents().as_deref()).content).is_empty()
}

impl Kept {
    /// Use another one from now on.
    pub fn switch(&mut self, tag: &str) {
        if self.build.as_deref() != Some(tag) {
            self.before = self.build.replace(tag.into());
        }
    }

    /// Whether there is a version to go back to.
    pub fn can_go_back(&self, dir: &Path) -> bool {
        self.own.is_none() && self.before.as_ref().is_some_and(|b| own::place(&builds(dir), b, PROGRAM).is_file())
    }

    /// The one before, instead of the one in use. Doing it again undoes it.
    pub fn go_back(&mut self) {
        if self.before.is_some() {
            std::mem::swap(&mut self.build, &mut self.before);
        }
    }
}

/// Remove the versions in `builds` that are not used any more.
pub fn tidy(dir: &Path, kept: &Kept) {
    for p in fs::read_dir(builds(dir)).into_iter().flatten().flatten().map(|e| e.path()) {
        let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if kept.build.as_ref() != Some(&name) && kept.before.as_ref() != Some(&name) {
            let r = fs::remove_dir_all(&p);
            note!(Info, "xenia.get", "removed an old version"; version = name, worked = r.is_ok());
        }
    }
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
    let at = new_backup(&all);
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
    drop_old_backups(&all, BACKUPS);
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
    /// How many settings were looked for, as an older RX360 did not know of all of them.
    #[serde(default)]
    of: usize,
}

/// The settings that the Xenia at `exe` has. Reading it takes a moment, so that is done once.
pub fn known(cache: &Path, exe: &Path) -> Result<Known, String> {
    let file = cache.join("settings.json");
    let m = fs::metadata(exe).map_err(|e| e.to_string())?;
    let time = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    let old: Option<Looked> = fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok());
    if let Some(o) = old.filter(|o| o.path == exe && (o.size, o.time, o.of) == (m.len(), time, super::config::KNOWN) && o.known.len() > 0) {
        return Ok(o.known);
    }
    let known = Known::of(&fs::read(exe).map_err(|e| e.to_string())?);
    note!(Info, "xenia.settings", "looked at which settings this Xenia has"; program = exe.display(), bytes = m.len(), settings = known.len());
    let looked = Looked { path: exe.into(), size: m.len(), time, known, of: super::config::KNOWN };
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
    use crate::{emu::own::{Ask, Event, work}, log::tests::said, xbox::{config, profile, tests::dir}};

    /// A program with nothing in it but the names of Xenia's settings.
    pub(crate) fn unpacked(at: &Path) -> PathBuf {
        fs::create_dir_all(at).unwrap();
        let exe = at.join(PROGRAM);
        fs::write(&exe, format!("MZ\0{}\0", config::names().collect::<Vec<_>>().join("\0"))).unwrap();
        exe
    }

    #[test]
    fn the_users_xenia_stays_where_it_is_and_rx360_keeps_the_saved_games() {
        let (d, at) = (dir("xenia"), dir("xenia-unpacked"));
        let exe = unpacked(&at);
        let mut kept = Kept::default();
        let take = |exe: &Path, sure| work(&XENIA, Ask::Take { exe: exe.into(), sure }, |_| false, has_own, |e| take(&d, e));
        let Event::Ready(build) = take(&exe, false) else { panic!() };
        assert!(find(&d, &kept).is_none());
        kept.switch(&build);
        let here = find(&d, &kept).unwrap();
        assert_eq!((&here.exe, here.storage.clone(), here.content.clone(), here.ours), (&exe, d.join("xenia/data"), d.join("xenia/data/content"), true));
        assert_eq!(known(&cache(&d), &here.exe).unwrap(), Known::built_in());
        // An older RX360 looked for fewer of them, so what it wrote down is not enough.
        let file = cache(&d).join("settings.json");
        let mut old: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        old.as_object_mut().unwrap().remove("of");
        old["known"] = serde_json::json!(["vsync"]);
        fs::write(&file, old.to_string()).unwrap();
        assert_eq!(known(&cache(&d), &here.exe).unwrap(), Known::built_in());
        // Someone has played with it on its own, which is theirs to decide about.
        profile::create(&at.join("content"), "Tester", 0).unwrap();
        assert_eq!(take(&exe, false), Event::HasOwn(exe.clone()));
        assert!(matches!(take(&exe, true), Event::Ready(_)));
        fs::write(at.join("other.exe"), b"MZ").unwrap();
        assert!(matches!(take(&at.join("other.exe"), true), Event::Not(_)));
        // It is gone, and nothing else with it.
        fs::remove_file(&exe).unwrap();
        assert!(find(&d, &kept).is_none() && !kept.can_go_back(&d));
    }

    #[test]
    fn one_that_an_older_rx360_downloaded_goes_on_working() {
        let d = dir("xenia-old");
        let exe = unpacked(&builds(&d).join("9f27f98"));
        let mut kept: Kept = serde_json::from_str(r#"{"build": "9f27f98", "skip": "abc", "auto_update": true, "checked": 5}"#).unwrap();
        assert_eq!(find(&d, &kept).unwrap().exe, exe);
        assert_eq!(own::shown(kept.build.as_deref()), "9f27f98");
        // Chosen by hand, it is still the same one.
        assert_eq!(take(&d, &exe).unwrap(), "9f27f98");
        // Then the user gets a newer one, and goes back.
        let new = unpacked(&dir("xenia-newer"));
        kept.switch(&take(&d, &new).unwrap());
        tidy(&d, &kept);
        assert!(find(&d, &kept).unwrap().exe == new && kept.can_go_back(&d));
        kept.go_back();
        assert_eq!(find(&d, &kept).unwrap().exe, exe);
    }

    #[test]
    fn the_version_before_stays_until_there_is_another() {
        let d = dir("xenia-back");
        let mut k = Kept::default();
        for tag in ["a", "b", "c"] {
            unpacked(&builds(&d).join(tag));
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
        assert!(k.ask && k.every.optimised && k.folders.len() == 1);
        assert_eq!(k.games["xenia:1"].quality, Some(config::Quality::High));
        assert_eq!(serde_json::from_str::<Kept>(&serde_json::to_string(&k).unwrap()).unwrap(), k);
    }
}
