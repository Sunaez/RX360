//! PCSX2 itself: getting it, keeping it up to date, and going back a version.
//!
//! Everything is in the folder `pcsx2` in the data folder. Each version has a folder of its own in `builds`. The BIOS,
//! memory cards and settings are apart from that in `data`, so that no update can touch them. It all comes from
//! PCSX2's own page on GitHub, is checked, and is unpacked by RX360 itself. Nothing at all happens before the user has
//! said yes once. A PCSX2 that the user has set up themselves is never changed.
use super::{bios, config};
use crate::{
    emu::get::{Program, Release, copy_all, drop_old_backups, new_backup, plain, unpack},
    note,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

pub const PCSX2: Program = Program { name: "PCSX2", repo: "PCSX2/pcsx2", area: "pcsx2.update", file: |tag| format!("pcsx2-{tag}-windows-x64-Qt.7z"), newest: "latest" };
const PROGRAM: &str = "pcsx2-qt.exe";
/// Look for a newer one this often, in seconds.
pub const DAY: u64 = 86_400;
/// How many copies of the memory cards are kept.
const BACKUPS: usize = 3;

/// `ps2.json`: what goes for this PC, whoever is playing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// The folders with games in them.
    pub folders: Vec<PathBuf>,
    /// A PCSX2 the user has set up themselves, instead of the one RX360 looks after.
    pub own: Option<PathBuf>,
    /// The version in use, and the one before it.
    pub build: Option<String>,
    pub before: Option<String>,
    /// The user went back from this one, so it is not put in again.
    pub skip: Option<String>,
    pub auto_update: bool,
    /// When a newer one was last looked for, in Unix seconds.
    pub checked: u64,
    /// The saved games of another PCSX2 on this PC were copied once, and belong to someone.
    pub taken: bool,
    pub every: config::Every,
    /// The choices for single games, by their target.
    pub games: BTreeMap<String, config::Own>,
}

impl Default for Kept {
    fn default() -> Self {
        Self { folders: vec![], own: None, build: None, before: None, skip: None, auto_update: true, checked: 0, taken: false, every: Default::default(), games: BTreeMap::new() }
    }
}

pub const KEPT: &str = "ps2.json";

/// The folders of RX360's own PCSX2, in the data folder `dir`.
pub fn root(dir: &Path) -> PathBuf {
    dir.join("pcsx2")
}
pub fn data(dir: &Path) -> PathBuf {
    root(dir).join("data")
}
/// Things that can be worked out again at any time.
pub fn cache(dir: &Path) -> PathBuf {
    root(dir).join("cache")
}
/// Codes that the user has added.
pub fn codes(dir: &Path) -> PathBuf {
    root(dir).join("codes")
}
pub fn bioses(dir: &Path) -> PathBuf {
    data(dir).join("bios")
}
/// The name of the folder with the memory cards of someone. The first profile has no number.
pub fn whose(who: &str) -> &str {
    if who.is_empty() { "1" } else { who }
}
/// The memory cards of someone.
pub fn cards(dir: &Path, who: &str) -> PathBuf {
    data(dir).join("memcards").join(whose(who))
}
fn builds(dir: &Path) -> PathBuf {
    root(dir).join("builds")
}
fn backups(dir: &Path) -> PathBuf {
    root(dir).join("backups")
}

/// A PCSX2 that can be used.
#[derive(Clone, Debug, PartialEq)]
pub struct Here {
    pub exe: PathBuf,
    /// The one RX360 looks after.
    pub ours: bool,
}

impl Here {
    /// Lists that come with it.
    pub fn resources(&self) -> PathBuf {
        self.exe.with_file_name("resources")
    }
}

/// The PCSX2 to use, if there is one.
pub fn find(dir: &Path, kept: &Kept) -> Option<Here> {
    if let Some(exe) = kept.own.as_ref().filter(|p| p.is_file()) {
        return Some(Here { exe: exe.clone(), ours: false });
    }
    let exe = builds(dir).join(kept.build.as_ref()?).join(PROGRAM);
    exe.is_file().then_some(Here { exe, ours: true })
}

/// What another PCSX2 on this PC keeps: its BIOS and memory cards. It is where its installer puts that.
pub fn other() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from)?;
    ["Documents", r"OneDrive\Documents"].iter().map(|d| home.join(d).join("PCSX2")).find(|p| p.join("inis/PCSX2.ini").is_file())
}

/// The memory cards in there.
pub fn other_cards(other: &Path) -> Vec<PathBuf> {
    super::card::of(&other.join("memcards"), &fs::read_to_string(other.join("inis/PCSX2.ini")).unwrap_or_default())
}

/// Where a BIOS could be, and how many folders deep to look.
pub fn places(dir: &Path, kept: &Kept, games: &[PathBuf]) -> Vec<(PathBuf, usize)> {
    let mut all = vec![(bioses(dir), 0)];
    all.extend(other().map(|o| (o.join("bios"), 1)));
    all.extend(kept.own.as_ref().and_then(|e| e.parent()).map(|p| (p.join("bios"), 1)));
    all.extend(games.iter().map(|g| (g.clone(), 2)));
    if let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        all.extend([("Downloads", 2), ("Desktop", 1), ("Documents", 1)].map(|(n, deep)| (home.join(n), deep)));
    }
    all.retain(|p| p.0.is_dir());
    all
}

/// Names of settings that RX360 writes. A PCSX2 without them is something else, or has changed too much.
const SETTINGS: [&str; 8] = ["SetupWizardIncomplete", "ConfirmShutdown", "PauseOnFocusLoss", "EnableWideScreenPatches", "EECycleRate", "upscale_multiplier", "MultitapPort1", "OsdMessagesPos"];

fn fits(program: &[u8]) -> bool {
    program.starts_with(b"MZ") && SETTINGS.iter().all(|s| memory_find(program, s.as_bytes()))
}

fn memory_find(all: &[u8], what: &[u8]) -> bool {
    let first = what[0];
    let mut at = 0;
    while let Some(i) = all[at..].iter().position(|b| *b == first) {
        at += i;
        if all[at..].starts_with(what) {
            return true;
        }
        at += 1;
    }
    false
}

/// Whether a program the user points at is a PCSX2 that can be used.
pub fn is_pcsx2(exe: &Path) -> bool {
    fs::metadata(exe).is_ok_and(|m| m.is_file() && m.len() < 500 << 20) && fs::read(exe).is_ok_and(|b| fits(&b))
}

/// Put a version in its folder, once it is certain that it is a PCSX2 that can be used.
pub fn install(dir: &Path, tag: &str, archive: &[u8]) -> Result<(), String> {
    if !plain(tag) {
        return Err("not a version".into());
    }
    let (new, at) = (builds(dir).join(format!("{tag}.new")), builds(dir).join(tag));
    let done = || {
        let words = |e: std::io::Error| e.to_string();
        let _ = fs::remove_dir_all(&new);
        fs::create_dir_all(&new).map_err(words)?;
        let files = unpack(archive, &new)?;
        // Windows' own protection may have taken it away already.
        let program = fs::read(new.join(PROGRAM)).map_err(|e| format!("{PROGRAM}: {e}"))?;
        if !fits(&program) {
            note!(Error, "pcsx2.update", "what was downloaded is no PCSX2 that RX360 can use"; version = tag, files = files, bytes = program.len());
            return Err(crate::t!("This version of PCSX2 is too different."));
        }
        // Every version keeps its things in the same place, apart from itself.
        fs::write(new.join("portable.txt"), "../../data").map_err(words)?;
        if at.exists() {
            fs::remove_dir_all(&at).map_err(words)?;
        }
        fs::rename(&new, &at).map_err(words)?;
        note!(Info, "pcsx2.update", "unpacked PCSX2"; version = tag, files = files, bytes = program.len());
        Ok(())
    };
    done().inspect_err(|_| drop(fs::remove_dir_all(&new)))
}

impl Kept {
    /// A damaged file is put aside, and said to be so.
    pub fn read(dir: &Path, problems: &mut Vec<crate::library::Problem>) -> Self {
        crate::library::read_kept(&dir.join(KEPT))
            .unwrap_or_else(|p| {
                note!(Error, "ps2", "the choices for PS2 games cannot be read"; why = p.words());
                problems.push(p);
                None
            })
            .unwrap_or_default()
    }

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
            note!(Info, "pcsx2.update", "removed an old version"; version = name, worked = r.is_ok());
        }
    }
}

/// Copy everyone's memory cards, and keep the last few of these copies.
pub fn back_up(dir: &Path, why: &str) -> Result<Option<PathBuf>, String> {
    let from = data(dir).join("memcards");
    if !from.exists() {
        return Ok(None);
    }
    let all = backups(dir);
    let at = new_backup(&all);
    match copy_all(&from, &at) {
        Ok((files, bytes)) => {
            drop_old_backups(&all, BACKUPS);
            note!(Info, "pcsx2.backup", "copied the memory cards"; why = why, files = files, bytes = bytes, to = at.display());
            Ok(Some(at))
        }
        Err(e) => {
            let _ = fs::remove_dir_all(&at);
            note!(Error, "pcsx2.backup", "the memory cards could not be copied"; why = why, error = e);
            Err(e.to_string())
        }
    }
}

/// Write down what the game is played with, and put its codes where PCSX2 looks for them.
pub fn write(dir: &Path, plan: &config::Plan, codes: Option<(&super::disc::Disc, &str)>) -> Result<(), String> {
    let data = data(dir);
    let go = || {
        super::card::ready(&cards(dir, &plan.who))?;
        fs::create_dir_all(data.join("sstates").join(whose(&plan.who)))?;
        fs::create_dir_all(data.join("inis"))?;
        // Only what was added by the user has to be written. PCSX2 has the others with it.
        let _ = fs::remove_dir_all(data.join("patches"));
        fs::create_dir_all(data.join("patches"))?;
        if let Some((d, text)) = codes {
            fs::write(data.join("patches").join(super::codes::file(d)), text)?;
        }
        fs::write(data.join("inis/PCSX2.ini"), config::ini(plan))
    };
    go().map_err(|e: std::io::Error| e.to_string())
}

/// The regions of the BIOS files that are here.
pub fn regions(dir: &Path) -> Vec<bios::Region> {
    bios::here(&bioses(dir))
}

/// Every folder a game can be in: also those for Xbox 360 games, as many people have all of them in one place.
pub fn folders(mine: &[PathBuf], xbox: &[PathBuf]) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = vec![];
    for f in mine.iter().chain(xbox) {
        if !all.iter().any(|a| f.starts_with(a)) {
            all.retain(|a| !a.starts_with(f));
            all.push(f.clone());
        }
    }
    all
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        emu::get::{self, Sites},
        ps2::{card, disc::Disc},
        xbox::tests::{dir, server},
    };

    /// An archive with a program that has nothing in it but the names of its settings, and a list of games.
    pub(crate) fn archive() -> &'static [u8] {
        include_bytes!("../../assets/tests/pcsx2.7z")
    }

    pub(crate) fn github(tag: &'static str, api: bool) -> Sites {
        let own = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let base = own.clone();
        let (b, _) = server(move |p| {
            let base = base.lock().unwrap().clone();
            let name = (PCSX2.file)(tag);
            match p {
                "/repos/PCSX2/pcsx2/releases/latest" if api => Some(
                    serde_json::json!({ "tag_name": tag, "assets": [
                        { "name": name.replace(".7z", "-symbols.7z"), "browser_download_url": "http://x", "size": 1 },
                        { "name": name, "browser_download_url": format!("{base}/{name}"), "size": archive().len() },
                    ]})
                    .to_string()
                    .into_bytes(),
                ),
                "/PCSX2/pcsx2/releases/latest" => Some(format!("{base}/PCSX2/pcsx2/releases/tag/{tag}").into_bytes()),
                p if p.ends_with(&name) => Some(archive().to_vec()),
                _ => None,
            }
        });
        *own.lock().unwrap() = b.clone();
        Sites { api: b.clone(), web: b }
    }

    #[test]
    fn pcsx2_is_found_downloaded_and_unpacked() {
        let d = dir("pcsx2");
        for api in [true, false] {
            let r = get::latest(&PCSX2, &github("v2.6.3", api)).unwrap();
            assert_eq!(r.tag, "v2.6.3");
            install(&d, &r.tag, &get::download(&PCSX2, &r, |_, _| {}).unwrap()).unwrap();
        }
        let mut kept = Kept::default();
        assert!(find(&d, &kept).is_none());
        kept.switch("v2.6.3");
        let x = find(&d, &kept).unwrap();
        assert!(x.ours && x.exe == d.join("pcsx2/builds/v2.6.3/pcsx2-qt.exe") && x.resources().join("GameIndex.yaml").is_file());
        assert_eq!(fs::read_to_string(x.exe.with_file_name("portable.txt")).unwrap(), "../../data");
        assert!(is_pcsx2(&x.exe) && !is_pcsx2(&x.resources().join("GameIndex.yaml")));
        assert!(install(&d, "v3", include_bytes!("../../assets/tests/xenia.7z")).is_err() && !d.join("pcsx2/builds/v3.new").exists());
        // The next one, and back again.
        install(&d, "v2.8.0", archive()).unwrap();
        kept.switch("v2.8.0");
        tidy(&d, &kept);
        assert!(kept.can_go_back(&d));
        kept.go_back();
        assert_eq!((kept.build.as_deref(), kept.skip.as_deref()), (Some("v2.6.3"), Some("v2.8.0")));
        assert!(!kept.wants(&Release { tag: "v2.8.0".into(), url: String::new(), size: None, sum: None }));
    }

    #[test]
    fn a_game_has_its_settings_codes_and_cards() {
        let d = dir("pcsx2-write");
        let disc = Disc { serial: "SLUS-20946".into(), crc: 1 };
        let plan = config::Plan { who: "2".into(), ..Default::default() };
        write(&d, &plan, Some((&disc, "[A]\n"))).unwrap();
        assert!(d.join("pcsx2/data/patches/SLUS-20946_00000001.pnach").is_file() && d.join("pcsx2/data/inis/PCSX2.ini").is_file());
        assert!(card::is_card(&cards(&d, "2").join("Mcd001.ps2")));
        write(&d, &plan, None).unwrap();
        assert!(!d.join("pcsx2/data/patches/SLUS-20946_00000001.pnach").exists(), "nothing is left of the last game");
        for _ in 0..4 {
            back_up(&d, "test").unwrap();
        }
        let all: Vec<_> = fs::read_dir(backups(&d)).unwrap().flatten().collect();
        assert!(all.len() == 3 && all[0].path().join("2/Mcd001.ps2").is_file());
    }

    #[test]
    fn games_are_looked_for_in_all_folders_once() {
        let f = |v: &[&str]| v.iter().map(PathBuf::from).collect::<Vec<_>>();
        assert_eq!(folders(&f(&["/g/ps2"]), &f(&["/g", "/h"])), f(&["/g", "/h"]));
        assert_eq!(folders(&f(&["/g"]), &f(&["/g/x", "/g"])), f(&["/g"]));
    }

    #[test]
    #[ignore = "needs the network"]
    fn the_real_pcsx2_can_be_got() {
        let d = dir("pcsx2-real");
        let r = get::latest(&PCSX2, &Sites::default()).unwrap();
        install(&d, &r.tag, &get::download(&PCSX2, &r, |_, _| {}).unwrap()).unwrap();
        println!("{r:?}");
    }
}
