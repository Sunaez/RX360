//! The PS3 games of this PC, the way the launcher lists games. A game is a folder, copied file by file from its disc, or
//! a copy of the whole disc in one file.
use super::{
    codes::{self, Codes},
    disc::{self, Disc, Found},
    lists, rpcs3,
};
use crate::{
    library::{Game, Source},
    note,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

/// Every target of a game that is played with RPCS3 starts with this.
pub const PREFIX: &str = "rpcs3:";
const DEEP: usize = 6;
const MANY: usize = 20_000;

/// The number of a game in a target.
pub fn serial_of(target: &str) -> Option<&str> {
    target.strip_prefix(PREFIX).filter(|s| disc::is_serial(s))
}

/// Something that was found in the folders.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub path: PathBuf,
    size: u64,
    time: u64,
    /// Nothing for what is no PS3 game.
    #[serde(default)]
    serial: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    locked: bool,
    /// Its sets of trophies. Nothing if an older version has found it, which did not look for them.
    #[serde(default)]
    sets: Option<Vec<String>>,
}

/// More about a game than every game has.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct More {
    /// With the version it has on this PC, updates included.
    pub disc: Disc,
    pub codes: Codes,
    /// How well it runs. See `lists::words`.
    pub runs: u8,
    /// The newest version of it there is, if that is known.
    pub newest: String,
    /// The settings it needs.
    pub config: String,
    /// There is no key for this copy.
    pub locked: bool,
    /// Its sets of trophies, by their names.
    pub sets: Vec<String>,
}

/// Without the signs that no one looks for.
fn plain(title: &str) -> String {
    title.replace(['™', '®', '©'], "").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The pictures of a game, which are in it, kept where they can be shown.
fn picture(cache: &Path, e: &Entry, name: &str) -> Option<PathBuf> {
    let to = cache.join("pictures").join(format!("{}-{}", e.serial, name.to_lowercase()));
    if !to.is_file() {
        let b = disc::picture(&e.path, name)?;
        fs::create_dir_all(to.parent()?).and_then(|()| fs::write(&to, b)).ok()?;
    }
    Some(to)
}

/// The games that these are, and what there is to know about them.
pub fn games(dir: &Path, found: &[Entry]) -> (Vec<Game>, HashMap<String, More>) {
    let mut best: Vec<&Entry> = vec![];
    let shut = |e: &Entry| e.locked && !disc::has_key(&e.path);
    for e in found.iter().filter(|e| !e.serial.is_empty()) {
        match best.iter_mut().find(|b| b.serial == e.serial) {
            Some(b) => {
                let (keep, drop) = if shut(b) && !shut(e) { (e, *b) } else { (*b, e) };
                note!(Debug, "ps3.games", "a game is there twice"; game = e.serial, used = keep.path.display(), not_used = drop.path.display());
                *b = keep;
            }
            None => best.push(e),
        }
    }
    if best.is_empty() {
        return Default::default();
    }
    let wanted: Vec<&str> = best.iter().map(|b| &*b.serial).collect();
    let mut known = lists::known(&rpcs3::lists(dir), &wanted);
    let some: HashSet<&str> = wanted.iter().copied().collect();
    let list = fs::read_to_string(rpcs3::patches(dir).join(lists::CODES)).unwrap_or_default();
    let mut all = codes::read(&list, &some);
    let (mut games, mut more) = (vec![], HashMap::new());
    for e in best {
        let target = format!("{PREFIX}{}", e.serial);
        let version = disc::version_in(&rpcs3::updates(dir, &e.serial)).filter(|v| *v > e.version).unwrap_or_else(|| e.version.clone());
        let mut entries = all.remove(&e.serial).unwrap_or_default();
        // Files of the user's own are only there for a few games.
        if let Ok(own) = fs::read_to_string(rpcs3::patches(dir).join(codes::file(&e.serial))) {
            entries.extend(codes::read(&own, &[&*e.serial].into()).remove(&e.serial).unwrap_or_default());
        }
        let k = known.remove(&e.serial).unwrap_or_default();
        let codes = Codes::of(&entries, &version);
        let mut sets = e.sets.clone().unwrap_or_default();
        sets.extend(disc::sets_in(&rpcs3::updates(dir, &e.serial)));
        sets.retain(|s| super::trophies::is_set(s));
        sets.sort();
        sets.dedup();
        let m = More { disc: Disc { serial: e.serial.clone(), version }, codes, runs: k.runs, newest: k.newest, config: k.config, locked: shut(e), sets };
        let title = if e.title.is_empty() { plain(&e.path.file_stem().unwrap_or_default().to_string_lossy()) } else { plain(&e.title) };
        let cache = rpcs3::cache(dir);
        let (hero, icon) = (picture(&cache, e, "PIC1.PNG"), picture(&cache, e, "ICON0.PNG"));
        games.push(Game { title, target: target.clone(), source: Source::Ps3, place: Some(e.path.clone()), hero, icon, ..Default::default() });
        more.insert(target, m);
    }
    (games, more)
}

/// All games in the folders. What has not changed since `before` is not read again, so that disks may stay asleep.
pub fn scan(folders: &[PathBuf], before: &[Entry]) -> Vec<Entry> {
    let clock = std::time::Instant::now();
    let known: HashMap<&Path, &Entry> = before.iter().map(|e| (e.path.as_path(), e)).collect();
    let (mut all, mut files, mut fresh): (Vec<Entry>, _, _) = (vec![], 0, 0);
    let mut look = |path: PathBuf, sign: &Path, read: &dyn Fn(&Path) -> std::io::Result<Option<Found>>| {
        let Ok(m) = fs::metadata(sign) else { return };
        let time = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        if let Some(e) = known.get(path.as_path()).filter(|e| (e.size, e.time) == (m.len(), time) && (e.serial.is_empty() || e.sets.is_some())) {
            return all.push((*e).clone());
        }
        fresh += 1;
        let mut e = Entry { path, size: m.len(), time, ..Default::default() };
        match read(&e.path) {
            Ok(Some(f)) => {
                note!(Debug, "ps3.scan", "a game"; game = f.disc.serial, version = f.disc.version, locked = f.locked, place = e.path.display());
                e.sets = Some(disc::sets(&e.path));
                (e.serial, e.version, e.title, e.locked) = (f.disc.serial, f.disc.version, f.title, f.locked);
            }
            Ok(None) => {}
            // It may be on its way still. It is looked at again once it has changed.
            Err(why) => note!(Warn, "ps3.scan", "this cannot be read"; place = e.path.display(), why = why),
        }
        all.push(e);
    };
    let mut todo: Vec<(PathBuf, usize)> = folders.iter().rev().map(|f| (f.clone(), 0)).collect();
    while let Some((dir, deep)) = todo.pop() {
        let sign = disc::sign(&dir);
        // Everything inside belongs to this one game.
        if sign.is_file() {
            files += 1;
            look(dir, &sign, &disc::folder);
            continue;
        }
        let list = match fs::read_dir(&dir) {
            Ok(l) => l,
            Err(e) => {
                note!(Warn, "ps3.scan", "a folder cannot be read"; folder = dir.display(), error = e);
                continue;
            }
        };
        let mut list: Vec<(PathBuf, bool)> = list.flatten().filter_map(|e| Some((e.path(), e.file_type().ok()?.is_dir()))).collect();
        list.sort();
        let hidden = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().starts_with(['.', '$']);
        if deep < DEEP {
            todo.extend(list.iter().rev().filter(|(p, d)| *d && !hidden(p)).map(|(p, _)| (p.clone(), deep + 1)));
        }
        for (p, _) in list.into_iter().filter(|(p, d)| !d && !hidden(p) && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("iso"))) {
            files += 1;
            look(p.clone(), &p, &disc::iso);
        }
        if files > MANY {
            note!(Warn, "ps3.scan", "stopped looking, because there are too many files"; files = files);
            break;
        }
    }
    note!(Info, "ps3.scan", "looked for games"; folders = folders.len(), files = files, read = fresh, found = all.iter().filter(|e| !e.serial.is_empty()).count(), ms = clock.elapsed().as_millis());
    all
}

const FOUND: &str = "found.json";

/// What was found last time in these folders, for a list that is there at once.
pub fn before(cache: &Path, folders: &[PathBuf]) -> Vec<Entry> {
    let mut all: Vec<Entry> = fs::read(cache.join(FOUND)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    all.retain(|e| folders.iter().any(|f| e.path.starts_with(f)) && (e.serial.is_empty() || disc::is_serial(&e.serial)));
    all
}

/// Look through the folders, and remember what is there.
pub fn look(cache: &Path, folders: &[PathBuf], before: &[Entry]) -> Vec<Entry> {
    let found = scan(folders, before);
    if found != before {
        let kept = fs::create_dir_all(cache).map_err(|e| e.to_string()).and_then(|()| crate::library::save(&cache.join(FOUND), &found));
        if let Err(e) = kept {
            note!(Warn, "ps3.scan", "what was found could not be kept"; error = e);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ps3::disc::tests::{copied, disc as image, words},
        xbox::tests::dir,
    };

    #[test]
    fn games_are_found_whatever_they_are_called() {
        let (d, f) = (dir("ps3-scan"), dir("ps3-scan-games"));
        copied(&f.join("a/b/Tide"), "BLUS30443", "Iron Tide®");
        // A game can have things in it that look like more games.
        copied(&f.join("a/b/Tide/PS3_EXTRA/x"), "BLUS30444", "Not this");
        let locked = image(&[("PS3_DISC.SFB", b".SFB....BCES-00569...."), ("PS3_GAME/", b""), ("PS3_GAME/USRDIR/", b""), ("PS3_GAME/PARAM.SFO", &words("BCES00569", "Wide Roads")), ("PS3_GAME/USRDIR/EBOOT.BIN", b"\x01\x02\x03\x04")]);
        fs::write(f.join("roads.iso"), locked).unwrap();
        fs::write(f.join("other.iso"), "nothing").unwrap();
        fs::write(f.join("a/b/Tide/PS3_GAME/PIC1.PNG"), b"\x89PNG..").unwrap();
        let folders = vec![f.clone()];
        let found = look(&rpcs3::cache(&d), &folders, &[]);
        assert_eq!(before(&rpcs3::cache(&d), &folders), found);
        fs::create_dir_all(rpcs3::patches(&d)).unwrap();
        fs::write(rpcs3::patches(&d).join(lists::CODES), codes::tests::LIST).unwrap();
        let (games, more) = super::games(&d, &found);
        let t: Vec<_> = games.iter().map(|g| (&*g.title, &*g.target)).collect();
        assert_eq!(t, [("Wide Roads", "rpcs3:BCES00569"), ("Iron Tide", "rpcs3:BLUS30443")]);
        assert!(games[1].hero.as_ref().is_some_and(|h| h.is_file()) && games[1].icon.is_none());
        assert!(more["rpcs3:BCES00569"].locked && !more["rpcs3:BLUS30443"].locked);
        assert_eq!(more["rpcs3:BLUS30443"].codes.all.len(), 1);
        // With its key beside it, and with an update, more is possible, without a file having changed.
        fs::write(f.join("roads.dkey"), "00").unwrap();
        let up = rpcs3::updates(&d, "BLUS30443");
        fs::create_dir_all(&up).unwrap();
        fs::write(up.join("PARAM.SFO"), disc::tests::sfo(&[("APP_VER", "01.02")])).unwrap();
        let (_, more) = super::games(&d, &found);
        assert!(!more["rpcs3:BCES00569"].locked && more["rpcs3:BLUS30443"].disc.version == "01.02" && more["rpcs3:BLUS30443"].codes.all.len() == 2);
        assert_eq!((serial_of("rpcs3:BLUS30443"), serial_of("rpcs3:../x")), (Some("BLUS30443"), None));
    }
}
