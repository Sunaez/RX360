//! RPCS3 itself: which one is used, and going back to the one before.
//!
//! It comes from RPCS3's own page on GitHub. RX360 gets it after a yes, into `builds` in the folder `rpcs3` in the data folder,
//! or the user does, and it stays where they put it. Sony's file, saved games and settings are in that folder too, so that
//! no other version can touch them.
use super::{codes, config, lists::Sites, sony};
use crate::{
    emu::{
        files::{copy_all, drop_old_backups, new_backup},
        get,
        own::{self, Program},
    },
    note,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

pub const RPCS3: Program = Program {
    name: "RPCS3",
    file: PROGRAM,
    page: "https://github.com/RPCS3/rpcs3-binaries-win/releases/latest",
    area: "rpcs3.get",
    good: is_rpcs3,
    on_github: get::Program { name: "RPCS3", repo: "RPCS3/rpcs3-binaries-win", area: "rpcs3.get", file: |tag| format!("rpcs3-{tag}_win64_msvc.7z"), newest: "latest" },
};
const PROGRAM: &str = "rpcs3.exe";
/// The lists of its people are got again after so many seconds.
pub const WEEK: u64 = 7 * 86_400;
/// Where its files are to come from, and nowhere else.
const FROM: &str = "https://github.com/RPCS3/";
/// How many copies of the saved games are kept.
const BACKUPS: usize = 3;

/// `ps3.json`: what goes for this PC, whoever is playing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// The folders with games in them.
    pub folders: Vec<PathBuf>,
    /// An RPCS3 that the user has set up, and that keeps its own settings and saved games.
    pub own: Option<PathBuf>,
    /// The one in use, and the one before it: where it is, or the name of its folder in `builds`.
    pub build: Option<String>,
    pub before: Option<String>,
    /// When its people's lists were last got, in Unix seconds.
    pub checked: u64,
    pub every: config::Every,
    /// The choices for single games, by their target.
    pub games: BTreeMap<String, config::Own>,
    /// Those the user wants to try although they are known not to work.
    pub tried: BTreeSet<String>,
}

impl Default for Kept {
    fn default() -> Self {
        Self {
            folders: vec![],
            own: None,
            build: None,
            before: None,
            checked: 0,
            every: Default::default(),
            games: BTreeMap::new(),
            tried: BTreeSet::new(),
        }
    }
}

pub const KEPT: &str = "ps3.json";

/// The folders for RPCS3, in the data folder `dir`.
pub fn root(dir: &Path) -> PathBuf {
    dir.join("rpcs3")
}
pub fn data(dir: &Path) -> PathBuf {
    root(dir).join("data")
}
/// Things that can be worked out again at any time.
pub fn cache(dir: &Path) -> PathBuf {
    root(dir).join("cache")
}
pub fn lists(dir: &Path) -> PathBuf {
    root(dir).join("lists")
}
/// Where RPCS3 looks for codes: its own list, and what the user has added.
pub fn patches(dir: &Path) -> PathBuf {
    data(dir).join("patches")
}
/// The number of someone. The first profile has no name of its own.
pub fn number(who: &str) -> u32 {
    who.parse().ok().filter(|n| (1..=99_999_999).contains(n)).unwrap_or(1)
}
fn homes(dir: &Path) -> PathBuf {
    data(dir).join("dev_hdd0/home")
}
/// What someone has on the disk of the console.
pub fn home(dir: &Path, who: &str) -> PathBuf {
    homes(dir).join(format!("{:08}", number(who)))
}
/// Their saved games, each in a folder of its own.
pub fn saves(dir: &Path, who: &str) -> PathBuf {
    home(dir, who).join("savedata")
}
/// Where RPCS3 writes down the trophies of someone. In one of the user's own, the first profile is its first person.
pub fn trophies(dir: &Path, kept: &Kept, who: &str) -> PathBuf {
    match find(dir, kept) {
        Some(Here { exe, ours: false }) => {
            let at = exe.parent().unwrap_or(Path::new("")).to_path_buf();
            let apart = at.join("portable");
            (if apart.is_dir() { apart } else { at }).join("dev_hdd0/home").join(format!("{:08}", number(who)))
        }
        _ => home(dir, who),
    }
    .join("trophy")
}
/// Where the updates of a game are.
pub fn updates(dir: &Path, serial: &str) -> PathBuf {
    data(dir).join("dev_hdd0/game").join(serial)
}
pub fn builds(dir: &Path) -> PathBuf {
    root(dir).join("builds")
}
fn backups(dir: &Path) -> PathBuf {
    root(dir).join("backups")
}

/// An RPCS3 that can be used.
#[derive(Clone, Debug, PartialEq)]
pub struct Here {
    pub exe: PathBuf,
    /// RX360 keeps its settings and saved games.
    pub ours: bool,
}

/// The RPCS3 to use, if there is one.
pub fn find(dir: &Path, kept: &Kept) -> Option<Here> {
    if let Some(exe) = kept.own.as_ref().filter(|p| p.is_file()) {
        return Some(Here { exe: exe.clone(), ours: false });
    }
    let exe = own::place(&builds(dir), kept.build.as_ref()?, PROGRAM);
    exe.is_file().then_some(Here { exe, ours: true })
}

/// What RPCS3 is told beforehand, so that it keeps its things where RX360 wants them. The end counts.
pub fn place(dir: &Path) -> Vec<(&'static str, String)> {
    vec![("RPCS3_CONFIG_DIR", format!("{}{}", data(dir).to_string_lossy(), std::path::MAIN_SEPARATOR))]
}

/// Words of settings that RX360 uses. An RPCS3 without them is something else, or has changed too much.
const SETTINGS: [&str; 8] =
    ["RPCS3_CONFIG_DIR", "no-gui", "installfw", "user-id", "infoBoxEnabledWelcome", "Exit RPCS3 when process finishes", "Pause emulation on RPCS3 focus loss", "Resolution Scale"];

fn fits(program: &[u8]) -> bool {
    let has = |what: &[u8]| {
        let mut at = 0;
        while let Some(i) = program[at..].iter().position(|b| *b == what[0]) {
            at += i;
            if program[at..].starts_with(what) {
                return true;
            }
            at += 1;
        }
        false
    };
    program.starts_with(b"MZ") && SETTINGS.iter().all(|s| has(s.as_bytes()))
}

/// Whether a program the user points at is an RPCS3 that can be used.
pub fn is_rpcs3(exe: &Path) -> bool {
    fs::metadata(exe).is_ok_and(|m| m.is_file() && m.len() < 500 << 20) && fs::read(exe).is_ok_and(|b| fits(&b))
}

/// A folder that makes it keep everything in there, whatever it is told.
fn apart(exe: &Path) -> Option<PathBuf> {
    exe.parent().map(|p| p.join("portable")).filter(|p| p.is_dir())
}

/// Whether someone has played with this one on its own.
pub fn has_own(exe: &Path) -> bool {
    apart(exe).or_else(|| exe.parent().map(Path::to_path_buf)).is_some_and(|p| !saves_in(&p).is_empty())
}

/// Use this program from now on, with the settings and saved games that RX360 keeps. Says what its `build` is.
pub fn take(dir: &Path, exe: &Path) -> Result<String, String> {
    if apart(exe).is_some() {
        return Err(crate::t!("The folder portable beside it keeps it to its own settings."));
    }
    back_up(dir, "before another version")?;
    own::build(&builds(dir), exe)
}

/// What the newest version is, from RPCS3's own answer.
fn release(json: &str) -> Result<get::Release, String> {
    let v: Value = serde_json::from_str(json).map_err(|_| "that is no answer")?;
    let b = &v["latest_build"];
    let w = &b["windows"];
    let url = w["download"].as_str().filter(|u| u.starts_with(FROM) || cfg!(test)).ok_or("it has nothing for Windows")?;
    let tag = b["version"].as_str().filter(|t| get::plain(t)).ok_or("it has no usable name")?;
    let sum = w["checksum"].as_str().filter(|s| s.len() == 64).ok_or("it has no checksum")?;
    Ok(get::Release { tag: tag.into(), url: url.into(), size: w["size"].as_u64(), sum: Some(sum.to_lowercase()) })
}

/// Ask what the newest version is. It wants to know what would be updated, and gets nothing true but "Windows".
pub fn latest(sites: &Sites) -> Result<get::Release, String> {
    let url = format!("{}/?api=v3&c=00000000&os_type=windows&os_arch=x64&os_version=10.0.19045", sites.update);
    let mut r = crate::art::agent(20).get(&url).call().map_err(|e| e.to_string())?;
    release(&r.body_mut().with_config().limit(1 << 20).read_to_string().map_err(|e| e.to_string())?)
}

impl Kept {
    /// A damaged file is put aside, and said to be so.
    pub fn read(dir: &Path, problems: &mut Vec<crate::library::Problem>) -> Self {
        crate::library::read_kept(&dir.join(KEPT))
            .unwrap_or_else(|p| {
                note!(Error, "ps3", "the choices for PS3 games cannot be read"; why = p.words());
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
            note!(Info, "rpcs3.get", "removed an old version"; version = name, worked = r.is_ok());
        }
    }
}

/// Copy everyone's saved games, and keep the last few of these copies.
pub fn back_up(dir: &Path, why: &str) -> Result<Option<PathBuf>, String> {
    let from = homes(dir);
    if !from.exists() {
        return Ok(None);
    }
    let all = backups(dir);
    let at = new_backup(&all);
    match copy_all(&from, &at) {
        Ok((files, bytes)) => {
            drop_old_backups(&all, BACKUPS);
            note!(Info, "rpcs3.backup", "copied the saved games"; why = why, files = files, bytes = bytes, to = at.display());
            Ok(Some(at))
        }
        Err(e) => {
            let _ = fs::remove_dir_all(&at);
            note!(Error, "rpcs3.backup", "the saved games could not be copied"; why = why, error = e);
            Err(e.to_string())
        }
    }
}

/// Saved games in a folder the user chose, whichever it is of those RPCS3 has around each other. The one with most of
/// them is taken if several people have played there.
pub fn saves_in(from: &Path) -> Vec<PathBuf> {
    let of = |p: PathBuf| -> Vec<PathBuf> { fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.join("PARAM.SFO").is_file()).collect() };
    let mut all = vec![of(from.to_path_buf()), of(from.join("savedata"))];
    for h in ["dev_hdd0/home", "home", "."] {
        all.extend(fs::read_dir(from.join(h)).into_iter().flatten().flatten().map(|e| of(e.path().join("savedata"))));
    }
    all.into_iter().max_by_key(Vec::len).unwrap_or_default()
}

/// Bring along saved games from there. Those this one has of the same name are kept in a copy.
pub fn bring(dir: &Path, who: &str, from: &Path) -> Result<usize, String> {
    let all = saves_in(from);
    if all.is_empty() || from.starts_with(homes(dir)) {
        return Ok(0);
    }
    back_up(dir, "before others are brought along")?;
    let to = saves(dir, who);
    for s in &all {
        let Some(name) = s.file_name() else { continue };
        let (new, at) = (to.join(".new"), to.join(name));
        let go = || {
            let _ = fs::remove_dir_all(&new);
            copy_all(s, &new)?;
            if at.exists() {
                fs::remove_dir_all(&at)?;
            }
            fs::rename(&new, &at)
        };
        go().map_err(|e| e.to_string())?;
    }
    note!(Info, "ps3.saves", "brought saved games along"; games = all.len(), to = to.display());
    Ok(all.len())
}

/// Write down what the game is played with.
pub fn write(dir: &Path, plan: &config::Plan) -> Result<(), String> {
    let (data, me) = (data(dir), homes(dir).join(format!("{:08}", plan.who)));
    let go = || {
        for d in ["savedata", "trophy", "exdata"] {
            fs::create_dir_all(me.join(d))?;
        }
        // Games show it, and it must not be longer.
        let name: String = plan.name.chars().filter(|c| c.is_ascii_graphic() || *c == ' ').take(16).collect();
        fs::write(me.join("localusername"), if name.trim().is_empty() { "Player" } else { name.trim() })?;
        let config = data.join("config");
        let pads = config.join("input_configs/global");
        fs::create_dir_all(&pads)?;
        fs::create_dir_all(data.join("GuiConfigs"))?;
        // One that somebody made for a single game would count for more than what is chosen here.
        let _ = fs::remove_dir_all(config.join("custom_configs"));
        match config::pads(&plan.pads) {
            Some(p) => fs::write(pads.join("Default.yml"), p)?,
            None => drop(fs::remove_file(pads.join("Default.yml"))),
        }
        fs::write(config.join("patch_config.yml"), codes::chosen(plan.codes.iter()))?;
        fs::write(data.join("GuiConfigs/CurrentSettings.ini"), config::WINDOWS)?;
        fs::write(config.join("config.yml"), config::yaml(plan))
    };
    go().map_err(|e: std::io::Error| e.to_string())
}

/// Where Sony's file could be.
pub fn places(games: &[PathBuf]) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = sony::downloads().into_iter().collect();
    if let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        all.extend(["Desktop", "Documents"].map(|n| home.join(n)));
    }
    for g in games {
        all.push(g.clone());
        all.extend(g.parent().map(Path::to_path_buf));
    }
    all
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        emu::own::{Ask, Event, work},
        xbox::tests::dir,
    };

    /// A program with nothing in it but the names of its settings.
    pub(crate) fn unpacked(at: &Path) -> PathBuf {
        fs::create_dir_all(at).unwrap();
        let exe = at.join(PROGRAM);
        fs::write(&exe, format!("MZ\0{}", SETTINGS.join("\0"))).unwrap();
        exe
    }

    #[test]
    fn the_users_rpcs3_stays_where_it_is() {
        let (d, at) = (dir("rpcs3"), dir("rpcs3-unpacked"));
        let exe = unpacked(&at);
        let take = |sure| work(&RPCS3, Ask::Take { exe: exe.clone(), sure }, |_| false, has_own, |e| take(&d, e));
        let mut kept: Kept = serde_json::from_str(r#"{"build": "0.0.44-20816", "skip": null, "auto_update": false}"#).unwrap();
        assert!(find(&d, &kept).is_none());
        let old = unpacked(&builds(&d).join("0.0.44-20816"));
        assert_eq!(find(&d, &kept), Some(Here { exe: old.clone(), ours: true }), "an older RX360 downloaded it");
        let Event::Ready(build) = take(false) else { panic!() };
        kept.switch(&build);
        tidy(&d, &kept);
        assert_eq!(find(&d, &kept), Some(Here { exe: exe.clone(), ours: true }));
        assert!(kept.can_go_back(&d));
        kept.go_back();
        assert_eq!(find(&d, &kept).unwrap().exe, old);
        // It has saved games of its own.
        let save = at.join("dev_hdd0/home/00000001/savedata/BLUS30443");
        fs::create_dir_all(&save).unwrap();
        fs::write(save.join("PARAM.SFO"), "x").unwrap();
        assert_eq!(take(false), Event::HasOwn(exe.clone()));
        assert!(matches!(take(true), Event::Ready(_)));
        fs::create_dir(at.join("portable")).unwrap();
        assert!(matches!(take(true), Event::Not(_)), "it would not listen");
    }

    #[test]
    fn a_game_has_its_settings_codes_and_home() {
        let d = dir("rpcs3-write");
        let c = codes::tests::sample("BLUS30443", "01.02");
        let plan = config::Plan { who: 2, name: "Someone with a long name ✓".into(), codes: c.all[0].hits.clone(), pads: config::Pads { xinput: vec![0], sony: vec![] }, detail: 100, ..Default::default() };
        write(&d, &plan).unwrap();
        let read = |p: &str| fs::read_to_string(data(&d).join(p)).unwrap();
        assert_eq!(read("dev_hdd0/home/00000002/localusername"), "Someone with a l");
        assert!(read("config/patch_config.yml").contains("Unlock FPS") && read("config/input_configs/global/Default.yml").contains("XInput Pad #1") && read("config/config.yml").contains("Resolution Scale"));
        write(&d, &config::Plan { who: 1, ..Default::default() }).unwrap();
        assert!(read("config/patch_config.yml").is_empty() && !data(&d).join("config/input_configs/global/Default.yml").exists(), "nothing is left of the last game");
        let end = place(&d)[0].1.clone();
        assert!(end.ends_with(std::path::MAIN_SEPARATOR) && home(&d, "").ends_with("00000001") && home(&d, "2").ends_with("00000002"));
    }

    #[test]
    fn saved_games_are_brought_along() {
        let (d, from) = (dir("rpcs3-bring"), dir("rpcs3-bring-from"));
        for (who, n) in [("00000001", 1), ("00000003", 2)] {
            for i in 0..n {
                let s = from.join(format!("dev_hdd0/home/{who}/savedata/BLUS30443-{i}"));
                fs::create_dir_all(&s).unwrap();
                fs::write(s.join("PARAM.SFO"), who).unwrap();
            }
        }
        let old = saves(&d, "2").join("BLUS30443-0");
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("PARAM.SFO"), "mine").unwrap();
        for at in ["", "dev_hdd0", "dev_hdd0/home", "dev_hdd0/home/00000003", "dev_hdd0/home/00000003/savedata"] {
            assert_eq!(saves_in(&from.join(at)).len(), 2, "{at}");
        }
        assert_eq!(bring(&d, "2", &from), Ok(2));
        assert_eq!(fs::read_to_string(old.join("PARAM.SFO")).unwrap(), "00000003");
        let kept = fs::read_dir(backups(&d)).unwrap().flatten().next().unwrap().path();
        assert_eq!(fs::read_to_string(kept.join("00000002/savedata/BLUS30443-0/PARAM.SFO")).unwrap(), "mine");
        assert_eq!(bring(&d, "2", &dir("rpcs3-none")), Ok(0));
    }
}
