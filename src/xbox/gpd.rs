//! What a game wrote down about its achievements. Xenia keeps one file per game in the profile, as the
//! console did: `<title ID>.gpd`, a small database with the achievements and their pictures. It is only
//! read here. The gamerscore is what the games gave, and never made up.
use crate::{
    achievements::{Achievement, Of, Progress, Reply, order},
    note,
};
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

/// The start of the file, an entry in its list, and one in the list of gaps after that.
const HEAD: usize = 24;
const ENTRY: usize = 18;
const GAP: usize = 8;
/// What comes before the words of an achievement.
const FACTS: usize = 28;
/// The kinds of entries that matter here.
const ACHIEVEMENT: u16 = 1;
const IMAGE: u16 = 2;
/// Told of before it is unlocked.
const SHOWN: u32 = 0x8;
/// Unlocked, without and with Xbox Live.
const UNLOCKED: u32 = 0x3_0000;
/// No real one comes near this.
const LARGEST: u64 = 32 << 20;
/// From 1601, where the console's clock starts, to 1970.
const SINCE_1601: u64 = 11_644_473_600;

pub const NOT_YET: &str = "Play this game first. Its achievements are listed after that.";
pub const DAMAGED: &str = "The file with this game's achievements cannot be read.";
const NONE: &str = "This game has no achievements.";

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(b.get(at..at.checked_add(8)?)?.try_into().ok()?))
}

/// Every entry as its kind, its number and what is in it. Nothing if this is no such file. Entries that
/// lead out of the file are left out.
fn entries(b: &[u8]) -> Option<Vec<(u16, u64, &[u8])>> {
    if b.get(..4)? != b"XDBF" {
        return None;
    }
    let n = |at| Some(u32_at(b, at)? as usize);
    let (room, used, gaps) = (n(8)?, n(12)?, n(16)?);
    let data = HEAD.checked_add(room.checked_mul(ENTRY)?)?.checked_add(gaps.checked_mul(GAP)?)?;
    if used > room || data > b.len() {
        return None;
    }
    let one = |i: usize| {
        let at = HEAD + i * ENTRY;
        let kind = u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?);
        let from = data.checked_add(u32_at(b, at + 10)? as usize)?;
        Some((kind, u64_at(b, at + 2)?, b.get(from..from.checked_add(u32_at(b, at + 14)? as usize)?)?))
    };
    Some((0..used).filter_map(one).collect())
}

/// The next words, up to a zero, and what is after them.
fn text(b: &[u8]) -> (String, &[u8]) {
    let all: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
    let n = all.iter().position(|c| *c == 0).unwrap_or(all.len());
    (String::from_utf16_lossy(&all[..n]).trim().to_string(), b.get((n + 1) * 2..).unwrap_or_default())
}

fn achievement(id: u64, b: &[u8]) -> Option<(Achievement, u32)> {
    let (image, score, flags, when) = (u32_at(b, 8)?, u32_at(b, 12)?, u32_at(b, 16)?, u64_at(b, 20)?);
    let (name, rest) = text(b.get(FACTS..)?);
    let (about, rest) = text(rest);
    let (before, _) = text(rest);
    let got = flags & UNLOCKED != 0;
    let (first, second) = if got { (about, before) } else { (before, about) };
    let one = Achievement {
        id: id.to_string(),
        name,
        about: if first.is_empty() { second } else { first },
        secret: flags & SHOWN == 0,
        unlocked: got.then(|| (when / 10_000_000).saturating_sub(SINCE_1601)),
        score: Some(score),
        ..Default::default()
    };
    Some((one, image))
}

/// The achievements in a file, each with the number of its picture, in the order of the game.
fn read(b: &[u8]) -> Option<Vec<(Achievement, u32)>> {
    // The console also wrote what it still had to tell Xbox Live, under numbers that are larger.
    let mut all: Vec<_> = entries(b)?.into_iter().filter(|e| e.0 == ACHIEVEMENT && e.1 <= u32::MAX as u64).collect();
    all.sort_by_key(|e| e.1);
    Some(all.into_iter().filter_map(|(_, id, b)| achievement(id, b)).collect())
}

fn file(folder: &Path, id: u32) -> PathBuf {
    folder.join(format!("{id:08X}.gpd"))
}

/// The file of a game, or nothing if it was not played yet.
fn load(folder: &Path, id: u32) -> Result<Option<Vec<u8>>, String> {
    let f = file(folder, id);
    match fs::metadata(&f) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
        Ok(m) if m.len() > LARGEST => return Err(format!("it has {} bytes", m.len())),
        Ok(_) => {}
    }
    fs::read(&f).map(Some).map_err(|e| e.to_string())
}

/// How many are unlocked in each of these games. `folder` is the one of the profile.
pub fn progress(folder: &Path, games: &[u32]) -> Vec<(u32, Progress)> {
    let one = |id: u32| -> Progress {
        let b = load(folder, id).and_then(|b| b.map(|b| read(&b).ok_or("it is not a file of this kind".to_string())).transpose());
        match b {
            Ok(b) => b.filter(|v| !v.is_empty()).map(|v| (v.iter().filter(|a| a.0.unlocked.is_some()).count() as u32, v.len() as u32)),
            Err(why) => {
                note!(Warn, "xbox.achievements", "the achievements of a game cannot be read"; game = format!("{id:08X}"), why = why);
                None
            }
        }
    };
    let all: Vec<_> = games.iter().map(|id| (*id, one(*id))).collect();
    note!(Debug, "xbox.achievements", "looked at all games"; games = all.len(), with = all.iter().filter(|a| a.1.is_some()).count());
    all
}

/// The achievements of one game. Their pictures are put into `pictures`. Xenia only has those of unlocked ones.
pub fn achievements(folder: &Path, id: u32, pictures: &Path) -> Reply {
    let (of, game) = (Of::Xbox(id), format!("{id:08X}"));
    let b = match load(folder, id) {
        Ok(Some(b)) => b,
        Ok(None) => {
            note!(Info, "xbox.achievements", "the game has not been played yet"; game = game);
            return Reply::Failed(of, NOT_YET);
        }
        Err(why) => {
            note!(Warn, "xbox.achievements", "the achievements of a game cannot be read"; game = game, why = why);
            return Reply::Failed(of, DAMAGED);
        }
    };
    let (Some(all), Some(found)) = (entries(&b), read(&b)) else {
        note!(Warn, "xbox.achievements", "the achievements of a game cannot be read"; game = game, why = "it is not a file of this kind", bytes = b.len());
        return Reply::Failed(of, DAMAGED);
    };
    if found.is_empty() {
        note!(Info, "xbox.achievements", "the game has no achievements"; game = game);
        return Reply::Failed(of, NONE);
    }
    let _ = fs::create_dir_all(pictures);
    let picture = |n: u32| {
        let png = all.iter().find(|e| e.0 == IMAGE && e.1 == n as u64)?.2;
        let to = pictures.join(format!("xbox-{game}-{n:X}.png"));
        let have = fs::metadata(&to).is_ok_and(|m| m.len() == png.len() as u64);
        (png.starts_with(b"\x89PNG") && (have || fs::write(&to, png).is_ok())).then_some(to)
    };
    let mut list: Vec<Achievement> = found.into_iter().map(|(a, n)| Achievement { icon: picture(n), ..a }).collect();
    order(&mut list);
    let got = list.iter().filter(|a| a.unlocked.is_some());
    note!(Info, "xbox.achievements", "read the achievements"; game = game, all = list.len(), unlocked = got.count(), pictures = list.iter().filter(|a| a.icon.is_some()).count());
    Reply::List { of, list }
}

/// Follows the file of a game while it is played, to find what is unlocked in the meantime. Xenia writes
/// it at that moment, and lets others read it whenever they want.
pub struct Watch {
    folder: PathBuf,
    id: u32,
    /// What is unlocked already. Nothing if that could not be read yet.
    known: Option<BTreeSet<String>>,
    /// When the file was written that was read last, and how long it was.
    seen: Option<(SystemTime, u64)>,
}

impl Watch {
    /// Call this before the game starts. What is unlocked by then is not new.
    pub fn new(folder: &Path, id: u32) -> Self {
        let mut w = Self { folder: folder.into(), id, known: None, seen: None };
        if matches!(load(folder, id), Ok(None)) {
            w.known = Some(BTreeSet::new());
        }
        w.look();
        w
    }

    /// For somebody who was not there when the game started. All they have is new.
    pub fn from_nothing(folder: &Path, id: u32) -> Self {
        Self { folder: folder.into(), id, known: Some(BTreeSet::new()), seen: None }
    }

    /// What was unlocked since the last look, and how far along the game is now.
    pub fn look(&mut self) -> Option<(Vec<Achievement>, (u32, u32))> {
        let m = fs::metadata(file(&self.folder, self.id)).ok()?;
        let seen = Some((m.modified().ok()?, m.len()));
        if seen == self.seen {
            return None;
        }
        // It may be only half written. Then it is looked at again the next time.
        let all = read(&load(&self.folder, self.id).ok()??)?;
        self.seen = seen;
        let total = all.len() as u32;
        let got: Vec<Achievement> = all.into_iter().map(|a| a.0).filter(|a| a.unlocked.is_some()).collect();
        let progress = (got.len() as u32, total);
        let Some(known) = &mut self.known else {
            self.known = Some(got.into_iter().map(|a| a.id).collect());
            return None;
        };
        let new: Vec<Achievement> = got.into_iter().filter(|a| known.insert(a.id.clone())).collect();
        (!new.is_empty()).then_some((new, progress))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{log::tests::said, xbox::tests::dir};

    /// A file as Xenia writes it: with room to spare in both lists, and what is in the entries after them.
    pub(crate) fn gpd(all: &[(u16, u64, Vec<u8>)]) -> Vec<u8> {
        let (room, gaps) = (512u32, 512u32);
        let mut b = b"XDBF\0\x01\0\0".to_vec();
        [room, all.len() as u32, gaps, 1].iter().for_each(|n| b.extend(n.to_be_bytes()));
        let mut at = 0u32;
        for (kind, id, data) in all {
            b.extend(kind.to_be_bytes());
            b.extend(id.to_be_bytes());
            b.extend(at.to_be_bytes());
            b.extend((data.len() as u32).to_be_bytes());
            at += data.len() as u32;
        }
        b.resize(HEAD + room as usize * ENTRY, 0);
        b.extend(at.to_be_bytes());
        b.extend((u32::MAX - at).to_be_bytes());
        b.resize(HEAD + room as usize * ENTRY + gaps as usize * GAP, 0);
        all.iter().for_each(|e| b.extend(&e.2));
        b
    }

    pub(crate) fn one(id: u32, image: u32, score: u32, flags: u32, unix: Option<u64>, words: [&str; 3]) -> (u16, u64, Vec<u8>) {
        let mut b = vec![];
        [0x1C, id, image, score, flags].iter().for_each(|n| b.extend(n.to_be_bytes()));
        b.extend(unix.map_or(0, |t| (t + SINCE_1601) * 10_000_000 + 1).to_be_bytes());
        words.iter().for_each(|w| w.encode_utf16().chain([0]).for_each(|c| b.extend(c.to_be_bytes())));
        (ACHIEVEMENT, id as u64, b)
    }

    pub(crate) fn sample() -> Vec<u8> {
        gpd(&[
            one(1, 11, 10, 0x0002_000B, Some(1_700_000_000), ["Landfall", "Finished the first mission", "Finish the first mission"]),
            one(2, 12, 40, 0x3, None, ["Der Schädel", "Found it", "Find the skull"]),
            one(3, 13, 25, 0xB, None, ["Marathon", "Ran far", "Run far"]),
            one(4, 11, 0, 0x0001_0008, None, ["Online", "", "Only this is written"]),
            (ACHIEVEMENT, 0x1_0000_0000, vec![0; 40]),
            (ACHIEVEMENT, 0x2_0000_0000, vec![0; 16]),
            (IMAGE, 11, b"\x89PNG and so on".to_vec()),
            (IMAGE, 12, b"MZ no picture".to_vec()),
            (5, 0x8000, b"\0H\0a\0l\0o\0\0".to_vec()),
        ])
    }

    #[test]
    fn what_a_game_wrote_down_is_read() {
        let v = read(&sample()).unwrap();
        let facts: Vec<_> = v.iter().map(|(a, n)| (&*a.name, &*a.about, a.secret, a.unlocked, a.score, *n)).collect();
        assert_eq!(facts, [
            ("Landfall", "Finished the first mission", false, Some(1_700_000_000), Some(10), 11),
            ("Der Schädel", "Find the skull", true, None, Some(40), 12),
            ("Marathon", "Run far", false, None, Some(25), 13),
            ("Online", "Only this is written", false, Some(0), Some(0), 11),
        ]);
    }

    #[test]
    fn the_list_has_the_unlocked_first_and_their_pictures() {
        let d = dir("gpd");
        fs::write(d.join("4D5307E6.gpd"), sample()).unwrap();
        said();
        let Reply::List { of, list } = achievements(&d, 0x4D53_07E6, &d.join("art")) else { panic!() };
        assert_eq!(of, Of::Xbox(0x4D53_07E6));
        assert_eq!(list.iter().map(|a| &*a.name).collect::<Vec<_>>(), ["Landfall", "Online", "Der Schädel", "Marathon"]);
        let p = d.join("art/xbox-4D5307E6-B.png");
        assert_eq!(list.iter().map(|a| a.icon.clone()).collect::<Vec<_>>(), [Some(p.clone()), Some(p.clone()), None, None], "what is no picture is not written");
        assert_eq!(fs::read(p).unwrap(), b"\x89PNG and so on");
        assert_eq!(fs::read_dir(d.join("art")).unwrap().count(), 1);
        let log = said().join("\n");
        assert!(log.contains("read the achievements") && log.contains("all=4") && log.contains("unlocked=2") && log.contains("pictures=2"), "{log}");
        assert_eq!(progress(&d, &[0x4D53_07E6, 1]), [(0x4D53_07E6, Some((2, 4))), (1, None)]);
        assert!(said().iter().all(|l| !l.contains("WARN")), "a game that was not played is no mistake");
    }

    #[test]
    fn what_is_unlocked_while_playing_is_told_once() {
        let d = dir("gpd-watch");
        let write = |got: &[u32], len: usize| {
            let all: Vec<_> = (1..=3).map(|i| one(i, i, 10 * i, if got.contains(&i) { 0x2_000B } else { 0xB }, None, [["A", "B", "C"][i as usize - 1], "", ""])).collect();
            let mut b = gpd(&all);
            b.truncate(b.len().min(len));
            fs::write(file(&d, 7), b).unwrap();
        };
        let look = |w: &mut Watch| w.look().map(|(a, p)| (a.iter().map(|a| format!("{} {}", a.name, a.score.unwrap())).collect::<Vec<_>>(), p));
        // A game that was never played has no file, so all there is later is new.
        let mut first = Watch::new(&d, 7);
        assert_eq!(look(&mut first), None);
        write(&[1], usize::MAX);
        assert_eq!(look(&mut first), Some((vec!["A 10".into()], (1, 3))));
        // One that was played before starts from what there is.
        let mut w = Watch::new(&d, 7);
        assert_eq!((look(&mut w), look(&mut w)), (None, None));
        write(&[1, 2], 40);
        assert_eq!(look(&mut w), None, "only half of it is there yet");
        write(&[1, 2, 3], usize::MAX);
        assert_eq!(look(&mut w), Some((vec!["B 20".into(), "C 30".into()], (3, 3))));
        assert_eq!(look(&mut w), None);
        // If it could not be read at first, nobody knows what is new.
        write(&[1], 40);
        let mut late = Watch::new(&d, 7);
        write(&[1, 2], usize::MAX);
        assert_eq!(look(&mut late), None);
        write(&[1, 2, 3], usize::MAX - 1);
        fs::File::options().append(true).open(file(&d, 7)).unwrap().set_len(fs::metadata(file(&d, 7)).unwrap().len() + 1).unwrap();
        assert_eq!(look(&mut late), Some((vec!["C 30".into()], (3, 3))));
    }

    #[test]
    fn why_there_is_nothing_is_told() {
        let d = dir("gpd-none");
        let why = |id| if let Reply::Failed(Of::Xbox(i), why) = achievements(&d, id, &d.join("art")) { assert_eq!(i, id); why } else { panic!() };
        assert_eq!(why(1), NOT_YET);
        fs::write(file(&d, 2), b"something else").unwrap();
        fs::write(file(&d, 3), gpd(&[(5, 0x8000, vec![0, 65])])).unwrap();
        said();
        assert_eq!((why(2), why(3)), (DAMAGED, NONE));
        assert_eq!(progress(&d, &[2, 3]), [(2, None), (3, None)]);
        let log = said();
        assert_eq!(log.iter().filter(|l| l.contains("WARN") && l.contains("game=00000002")).count(), 2, "{log:?}");
        assert!(!d.join("art").exists());
    }

    #[test]
    fn a_damaged_file_does_no_harm() {
        let whole = sample();
        for n in (0..whole.len()).step_by(7) {
            let _ = read(&whole[..n]);
        }
        // Every number in the head and in the list of entries, made as large as it can be.
        for at in (0..HEAD + 9 * ENTRY).step_by(2) {
            for n in [2, 4, 8] {
                let mut b = whole.clone();
                b[at..at + n].fill(0xFF);
                let _ = read(&b);
            }
        }
        let start = whole.len() - 500;
        for at in start..whole.len() {
            let mut b = whole.clone();
            b[at] ^= 0xFF;
            let _ = read(&b);
        }
        assert!(read(&[]).is_none() && read(b"XDBF").is_none());
    }
}
