//! The PS2 games of this PC, the way the launcher lists games.
use super::{
    codes::{self, Archive, Codes},
    disc::{self, Disc},
    names,
    pcsx2::{self, Here},
};
use crate::{
    library::{Game, Source},
    note,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

/// Every target of a game that is played with PCSX2 starts with this.
pub const PREFIX: &str = "pcsx2:";
/// How many folders deep games are looked for, and after how many files it is enough.
const DEEP: usize = 6;
const MANY: usize = 20_000;

/// The number of a disc in a target.
pub fn serial_of(target: &str) -> Option<&str> {
    target.strip_prefix(PREFIX).filter(|s| disc::is_serial(s) && !s.starts_with("file-"))
}

/// A game that was found in the folders.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub path: PathBuf,
    /// To see whether the file has changed since.
    size: u64,
    time: u64,
    /// Nothing for a file that only PCSX2 can read, and for one that is no game.
    #[serde(default)]
    serial: String,
    #[serde(default)]
    crc: u32,
    /// It was looked at, and is no PS2 game. That is kept so that it is not read each time.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    not: bool,
}

impl Entry {
    pub fn disc(&self) -> Option<Disc> {
        (!self.serial.is_empty()).then(|| Disc { serial: self.serial.clone(), crc: self.crc })
    }
}

/// More about a game than every game has.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct More {
    pub disc: Disc,
    pub codes: Codes,
    /// How well it runs. See `names::words`.
    pub runs: u8,
}

fn target(e: &Entry) -> String {
    if !e.serial.is_empty() {
        return format!("{PREFIX}{}", e.serial);
    }
    // Its size too, as other games may have the same name. Not its folder, so that it can be moved.
    let name = e.path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let h = name.bytes().chain(e.size.to_le_bytes()).fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    format!("{PREFIX}file-{:08x}", (h ^ (h >> 32)) as u32)
}

/// The copy to play when a game is there twice: what was not packed again is read fastest.
fn rank(p: &Path) -> usize {
    match ending(p).as_str() {
        "iso" => 0,
        "chd" => 1,
        "bin" | "img" | "mdf" => 2,
        _ => 3,
    }
}

fn ending(p: &Path) -> String {
    p.extension().unwrap_or_default().to_string_lossy().to_lowercase()
}

/// The games that these files are, and what there is to know about them. `here` has the lists for that.
pub fn games(dir: &Path, here: Option<&Here>, found: &[Entry]) -> (Vec<Game>, HashMap<String, More>) {
    let mut best: Vec<(String, &Entry)> = vec![];
    for e in found.iter().filter(|e| !e.not) {
        let t = target(e);
        match best.iter_mut().find(|b| b.0 == t) {
            Some(b) => {
                let (keep, drop) = if rank(&e.path) < rank(&b.1.path) { (e, b.1) } else { (b.1, e) };
                note!(Debug, "ps2.games", "a game is there twice"; game = t, used = keep.path.display(), not_used = drop.path.display());
                b.1 = keep;
            }
            None => best.push((t, e)),
        }
    }
    if best.is_empty() {
        return Default::default();
    }
    let list = here.map(|h| fs::read_to_string(h.resources().join("GameIndex.yaml")).unwrap_or_default()).unwrap_or_default();
    let known = names::of(&list, &best.iter().map(|b| &*b.1.serial).collect());
    let archive = here.map(|h| Archive::open(&h.resources().join("patches.zip"))).unwrap_or_default();
    let (mut games, mut more) = (vec![], HashMap::new());
    for (target, e) in best {
        let stem = e.path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        // "x.iso.gz" has two endings.
        let (file, disc) = names::plain(stem.strip_suffix(".iso").unwrap_or(&stem));
        let k = known.get(&e.serial).filter(|k| !k.title.is_empty());
        let disc = k.map_or(0, |k| k.disc).max(disc);
        let title = k.map_or(file, |k| k.title.clone());
        let title = if disc > 1 { crate::t!("{} (Disc {})", title, disc) } else { title };
        if let Some(d) = e.disc() {
            let codes = codes::read(&codes::text(&archive, &pcsx2::codes(dir), &d));
            more.insert(target.clone(), More { disc: d, codes, runs: k.map_or(0, |k| k.runs) });
        }
        games.push(Game { title, target, source: Source::Ps2, place: Some(e.path.clone()), ..Default::default() });
    }
    (games, more)
}

/// Files that can be a game for this console. `None` if only PCSX2 can tell.
fn read(p: &Path) -> Option<std::io::Result<Option<Disc>>> {
    match ending(p).as_str() {
        "iso" | "chd" | "cso" | "zso" | "bin" | "img" | "mdf" => Some(disc::read(p)),
        // Packed as a whole, so its end would have to be unpacked with it.
        "gz" => None,
        _ => Some(Ok(None)),
    }
}

fn likely(p: &Path) -> bool {
    let name = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    !name.starts_with('.') && (["iso", "chd", "cso", "zso", "bin", "img", "mdf"].contains(&ending(p).as_str()) || name.ends_with(".iso.gz"))
}

/// All games in the folders. What has not changed since `before` is not read again, so that disks may stay asleep.
pub fn scan(folders: &[PathBuf], before: &[Entry]) -> Vec<Entry> {
    let clock = std::time::Instant::now();
    let known: HashMap<&Path, &Entry> = before.iter().map(|e| (e.path.as_path(), e)).collect();
    let (mut all, mut files, mut fresh) = (vec![], 0, 0);
    let mut todo: Vec<(PathBuf, usize)> = folders.iter().rev().map(|f| (f.clone(), 0)).collect();
    while let Some((dir, deep)) = todo.pop() {
        let list = match fs::read_dir(&dir) {
            Ok(l) => l,
            Err(e) => {
                note!(Warn, "ps2.scan", "a folder cannot be read"; folder = dir.display(), error = e);
                continue;
            }
        };
        let mut list: Vec<(PathBuf, bool)> = list.flatten().filter_map(|e| Some((e.path(), e.file_type().ok()?.is_dir()))).collect();
        list.sort();
        let hidden = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().starts_with(['.', '$']);
        if deep < DEEP {
            todo.extend(list.iter().rev().filter(|(p, d)| *d && !hidden(p)).map(|(p, _)| (p.clone(), deep + 1)));
        }
        for path in list.into_iter().filter(|(p, d)| !d && likely(p)).map(|(p, _)| p) {
            files += 1;
            let Ok(m) = fs::metadata(&path) else { continue };
            let time = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
            if let Some(e) = known.get(path.as_path()).filter(|e| (e.size, e.time) == (m.len(), time)) {
                all.push((*e).clone());
                continue;
            }
            fresh += 1;
            let mut e = Entry { path, size: m.len(), time, ..Default::default() };
            match read(&e.path) {
                None => {}
                Some(Ok(Some(d))) => {
                    note!(Debug, "ps2.scan", "a game"; disc = d.serial, sum = format_args!("{:08X}", d.crc), file = e.path.display());
                    (e.serial, e.crc) = (d.serial, d.crc);
                }
                Some(Ok(None)) => e.not = true,
                // It may be on its way still. It is looked at again once it has changed.
                Some(Err(why)) => {
                    note!(Warn, "ps2.scan", "a file cannot be read"; file = e.path.display(), why = why);
                    e.not = true;
                }
            }
            all.push(e);
        }
        if files > MANY {
            note!(Warn, "ps2.scan", "stopped looking, because there are too many files"; files = files);
            break;
        }
    }
    note!(Info, "ps2.scan", "looked for games"; folders = folders.len(), files = files, read = fresh, found = all.iter().filter(|e| !e.not).count(), ms = clock.elapsed().as_millis());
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
            note!(Warn, "ps2.scan", "what was found could not be kept"; error = e);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ps2::{codes::tests::sample, disc::tests::iso},
        xbox::tests::dir,
    };

    fn put(p: PathBuf, b: impl AsRef<[u8]>) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, b).unwrap();
    }

    #[test]
    fn games_are_found_and_named() {
        let (d, data) = (dir("ps2-library"), dir("ps2-library-data"));
        let gta = iso("SLUS-20946", &[0xCA, 0x49, 0x9A, 0x39]);
        put(d.join("San Andreas/a.iso"), &gta);
        put(d.join("old/SA (USA).bin"), &gta);
        put(d.join("Homebrew (Disc 2).iso"), iso("SLUS-99999", b"abcd"));
        put(d.join("Packed Game (Europe).iso.gz"), "x");
        put(d.join("Halo 3.iso"), vec![0; 1 << 20]);
        put(d.join("notes.txt"), "x");
        let cache = pcsx2::cache(&data);
        let found = look(&cache, std::slice::from_ref(&d), &[]);
        let (list, more) = games(&data, None, &found);
        let titles = |l: &[Game]| l.iter().map(|g| (g.title.clone(), g.target.split(':').nth(1).unwrap()[..4].to_string())).collect::<Vec<_>>();
        let want = [("Homebrew (Disc 2)", "SLUS"), ("Packed Game", "file"), ("a", "SLUS")].map(|(a, b)| (a.to_string(), b.to_string()));
        assert_eq!({ let mut t = titles(&list); t.sort(); t }, want, "by their files, as long as there is no list");
        assert_eq!(more.len(), 2);
        // With PCSX2 there are names, and codes.
        let exe = data.join("x/pcsx2-qt.exe");
        put(data.join("x/resources/GameIndex.yaml"), "SLUS-20946:\n  name: \"Grand Theft Auto - San Andreas\"\n  compat: 5\n");
        put(data.join("x/resources/patches.zip"), sample());
        let (list, more) = games(&data, Some(&Here { exe, ours: true }), &found);
        let g = list.iter().find(|g| g.target == "pcsx2:SLUS-20946").unwrap();
        assert_eq!((g.title.as_str(), g.source), ("Grand Theft Auto - San Andreas", Source::Ps2));
        assert!(g.place.as_ref().unwrap().ends_with("a.iso"), "the better of the two copies");
        let m = &more["pcsx2:SLUS-20946"];
        assert_eq!((m.disc.crc, m.runs, m.codes.faster().unwrap().1), (0x399A_49CA, 5, 60));
        // The next time nothing is read again, also not what is no game.
        assert_eq!(before(&cache, std::slice::from_ref(&d)), found);
        assert_eq!(found.iter().filter(|e| e.not).count(), 1);
        assert!(before(&cache, &[]).is_empty(), "a folder that is off the list takes its games with it");
    }

    #[test]
    fn packed_games_with_the_same_name_are_told_apart() {
        let (d, data) = (dir("ps2-packed"), dir("ps2-packed-data"));
        put(d.join("One/disc.iso.gz"), "one");
        put(d.join("Two/disc.iso.gz"), "the other");
        put(d.join("Copy/disc.iso.gz"), "one");
        let targets = || games(&data, None, &scan(std::slice::from_ref(&d), &[])).0.into_iter().map(|g| g.target).collect::<Vec<_>>();
        let all = targets();
        assert_eq!(all.len(), 2, "a copy is no game of its own");
        fs::remove_dir_all(d.join("Copy")).unwrap();
        fs::rename(d.join("One"), d.join("Zero")).unwrap();
        assert!(targets().iter().all(|t| all.contains(t)), "it stays the same game in another folder");
    }

    #[test]
    fn a_target_has_the_number_of_the_disc() {
        assert_eq!((serial_of("pcsx2:SLUS-20946"), serial_of("pcsx2:file-00c0ffee"), serial_of("xenia:4D5307E6")), (Some("SLUS-20946"), None, None));
    }
}
