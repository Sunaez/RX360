//! PCSX2 itself: which one is used, and going back to the one before.
//!
//! RX360 gets it from PCSX2's own page on GitHub after a yes, or the user does. It only ever looks for its settings in its own folder or in the
//! documents, so RX360 plays with a copy of it, in a folder of its own in `pcsx2/builds` in the data folder. The BIOS,
//! memory cards and settings are apart from that in `data`, so that no other version can touch them. The one the user
//! has is never changed.
use super::{bios, config};
use crate::{
    emu::{
        files::{copy_all, drop_old_backups, new_backup},
        get,
        own::{self, Program},
    },
    note,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

pub const PCSX2: Program = Program {
    name: "PCSX2",
    file: PROGRAM,
    page: "https://github.com/PCSX2/pcsx2/releases/latest",
    area: "pcsx2.get",
    good: is_pcsx2,
    on_github: get::Program { name: "PCSX2", repo: "PCSX2/pcsx2", area: "pcsx2.get", file: |tag| format!("pcsx2-{tag}-windows-x64-Qt.7z"), newest: "latest" },
};
const PROGRAM: &str = "pcsx2-qt.exe";
/// How many copies of the memory cards are kept.
const BACKUPS: usize = 3;

/// `ps2.json`: what goes for this PC, whoever is playing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// The folders with games in them.
    pub folders: Vec<PathBuf>,
    /// A PCSX2 that the user has set up, and that keeps its own settings and saved games.
    pub own: Option<PathBuf>,
    /// The one in use, and the one before it: where it is, or the name of its folder in `builds`.
    pub build: Option<String>,
    pub before: Option<String>,
    /// The saved games of another PCSX2 on this PC were copied once, and belong to someone.
    pub taken: bool,
    pub every: config::Every,
    /// The choices for single games, by their target.
    pub games: BTreeMap<String, config::Own>,
}

impl Default for Kept {
    fn default() -> Self {
        Self { folders: vec![], own: None, build: None, before: None, taken: false, every: Default::default(), games: BTreeMap::new() }
    }
}

pub const KEPT: &str = "ps2.json";

/// The folders for PCSX2, in the data folder `dir`.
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
pub fn builds(dir: &Path) -> PathBuf {
    root(dir).join("builds")
}
fn backups(dir: &Path) -> PathBuf {
    root(dir).join("backups")
}

/// A PCSX2 that can be used.
#[derive(Clone, Debug, PartialEq)]
pub struct Here {
    pub exe: PathBuf,
    /// RX360 keeps its settings and saved games.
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
    let exe = own::place(&builds(dir), kept.build.as_ref()?, PROGRAM);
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

/// What PCSX2 writes into its own folder if it is set up to. None of it is a part of the program.
const ITS_OWN: [&str; 17] = [
    "bios", "cache", "cheats", "covers", "debuggersettings", "gamesettings", "inis", "inputprofiles", "logs", "memcards", "patches", "snapshots", "sstates", "textures", "videos", "portable.txt", "portable.ini",
];
/// The program is about 150 MB.
const MOST: u64 = 1 << 30;

/// The files and folders beside the program that belong to it.
fn parts(exe: &Path) -> Result<Vec<PathBuf>, String> {
    let folder = exe.parent().unwrap_or(Path::new(""));
    let all: Vec<PathBuf> = fs::read_dir(folder).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).collect();
    let is = |p: &PathBuf, names: &[&str]| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| names.iter().any(|o| n.eq_ignore_ascii_case(o)));
    let all: Vec<PathBuf> = all.into_iter().filter(|p| !is(p, &ITS_OWN)).collect();
    fn size(p: &Path, left: &mut u64) {
        let Ok(m) = fs::symlink_metadata(p) else { return };
        *left = left.saturating_sub(m.len().max(1));
        if m.is_dir() {
            for e in fs::read_dir(p).into_iter().flatten().flatten() {
                if *left == 0 {
                    return;
                }
                size(&e.path(), left);
            }
        }
    }
    let mut left = MOST;
    all.iter().for_each(|p| size(p, &mut left));
    if left == 0 || !all.iter().any(|p| is(p, &["resources"])) {
        return Err(crate::t!("It needs a folder of its own, with everything that was in the download."));
    }
    Ok(all)
}

/// What the copy of this program is called.
fn name(dir: &Path, exe: &Path) -> Result<String, String> {
    if exe.starts_with(builds(dir)) {
        return own::build(&builds(dir), exe);
    }
    let program = fs::read(exe).map_err(|e| e.to_string())?;
    Ok(format!("{}{}", own::COPY, Sha256::digest(program).iter().take(6).map(|b| format!("{b:02x}")).collect::<String>()))
}

/// Whether someone has played with this one on its own. What is in the documents is copied for whoever plays here first.
pub fn has_own(exe: &Path) -> bool {
    exe.parent().is_some_and(|p| !other_cards(p).is_empty())
}

/// Whether this is the one that is used already.
pub fn in_use(dir: &Path, kept: &Kept, exe: &Path) -> bool {
    find(dir, kept).is_some() && name(dir, exe).is_ok_and(|n| kept.build.as_ref() == Some(&n))
}

/// Every version keeps its things in the same place, apart from itself.
pub fn settle(folder: &Path) -> std::io::Result<()> {
    fs::write(folder.join("portable.txt"), "../../data")
}

/// Use this program from now on, with the settings and saved games that RX360 keeps. Says what its `build` is.
pub fn take(dir: &Path, exe: &Path) -> Result<String, String> {
    let tag = name(dir, exe)?;
    if exe.starts_with(builds(dir)) {
        return Ok(tag);
    }
    let parts = parts(exe)?;
    back_up(dir, "before-another-version")?;
    let (new, at) = (builds(dir).join(format!("{tag}.new")), builds(dir).join(&tag));
    let done = || {
        let _ = fs::remove_dir_all(&new);
        fs::create_dir_all(&new)?;
        let mut sum = (0, 0);
        for p in &parts {
            let Some(name) = p.file_name() else { continue };
            // However the user's is called.
            let to = if p == exe { new.join(PROGRAM) } else { new.join(name) };
            let (n, b) = if p.is_dir() { copy_all(p, &to)? } else { (1, fs::copy(p, &to)?) };
            sum = (sum.0 + n, sum.1 + b);
        }
        settle(&new)?;
        if at.exists() {
            fs::remove_dir_all(&at)?;
        }
        fs::rename(&new, &at)?;
        note!(Info, "pcsx2.get", "copied PCSX2"; from = exe.display(), files = sum.0, bytes = sum.1);
        Ok(tag.clone())
    };
    done().map_err(|e: std::io::Error| {
        let _ = fs::remove_dir_all(&new);
        e.to_string()
    })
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
            note!(Info, "pcsx2.get", "removed an old version"; version = name, worked = r.is_ok());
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
        emu::own::{Ask, Event, work},
        ps2::{card, disc::Disc},
        xbox::tests::dir,
    };

    /// A program with nothing in it but the names of its settings, and a list of games.
    pub(crate) fn unpacked(at: &Path, version: &str) -> PathBuf {
        fs::create_dir_all(at.join("resources")).unwrap();
        fs::write(at.join("resources/GameIndex.yaml"), "SLUS-20946:\n  name: \"Some Game\"\n  region: \"NTSC-U\"\n").unwrap();
        let exe = at.join("pcsx2-qt.exe");
        fs::write(&exe, format!("MZ{version}\0{}", SETTINGS.join("\0"))).unwrap();
        exe
    }

    #[test]
    fn a_copy_of_the_users_pcsx2_is_played_with() {
        let (d, at) = (dir("pcsx2"), dir("pcsx2-unpacked"));
        let (old, new) = (unpacked(&at.join("2.6"), "2.6"), unpacked(&at.join("2.8"), "2.8"));
        fs::create_dir_all(at.join("2.6/inis")).unwrap();
        fs::write(at.join("2.6/portable.ini"), "").unwrap();
        let take = |exe: &Path, sure| work(&PCSX2, Ask::Take { exe: exe.into(), sure }, |_| false, has_own, |e| take(&d, e));
        let mut kept = Kept::default();
        let Event::Ready(build) = take(&old, false) else { panic!() };
        assert!(build.starts_with(own::COPY) && !in_use(&d, &kept, &old));
        kept.switch(&build);
        let x = find(&d, &kept).unwrap();
        assert!(x.ours && x.exe == builds(&d).join(&build).join(PROGRAM) && x.resources().join("GameIndex.yaml").is_file());
        assert!(in_use(&d, &kept, &old) && !in_use(&d, &kept, &new));
        assert_eq!(fs::read_to_string(x.exe.with_file_name("portable.txt")).unwrap(), "../../data");
        assert!(!x.exe.with_file_name("inis").exists() && !at.join("2.6/portable.txt").exists(), "the user's own is left as it was");
        // The next one, and back again.
        let Event::Ready(next) = take(&new, false) else { panic!() };
        kept.switch(&next);
        tidy(&d, &kept);
        assert!(kept.can_go_back(&d) && find(&d, &kept).unwrap().exe != x.exe);
        kept.go_back();
        assert_eq!(find(&d, &kept).unwrap().exe, x.exe);
        // One with saved games beside it.
        card::put(&{ let c = at.join("c.ps2"); fs::write(&c, card::empty([0; 8])).unwrap(); c }, &at.join("2.6/memcards"), 0).unwrap();
        assert_eq!(take(&old, false), Event::HasOwn(old.clone()));
        // What is no PCSX2, or only a part of it.
        assert!(matches!(take(&x.resources().join("GameIndex.yaml"), false), Event::Not(_)));
        fs::remove_dir_all(at.join("2.8/resources")).unwrap();
        assert!(matches!(take(&new, false), Event::Not(_)));
        assert!(!fs::read_dir(builds(&d)).unwrap().flatten().any(|e| e.path().extension().is_some_and(|e| e == "new")));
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
}
