//! What PS3 game a folder or a file is. The game says so itself, whatever it is called. Everything here comes from
//! somebody else, so nothing in it is trusted.
use crate::ps2::disc::{Sectors, u32_at};
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

const SECTOR: usize = 2048;
/// No picture of a game is larger.
const MOST_PICTURE: u32 = 16 << 20;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Disc {
    /// Its number, as in RPCS3's lists: BLUS30443.
    pub serial: String,
    /// "01.00", or more once an update was put in.
    pub version: String,
}

/// What was found out about a game.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub disc: Disc,
    pub title: String,
    /// It is as it was on the disc, which only its own key can open.
    pub locked: bool,
}

/// It becomes a part of names of files.
pub fn is_serial(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 9 && b[..4].iter().all(u8::is_ascii_uppercase) && b[4..].iter().all(u8::is_ascii_digit)
}

/// The words in a PARAM.SFO, which every game has.
pub struct Sfo(Vec<(String, String)>);

impl Sfo {
    pub fn read(b: &[u8]) -> Option<Self> {
        if !b.starts_with(b"\0PSF") {
            return None;
        }
        let (keys, data, n) = (u32_at(b, 8) as usize, u32_at(b, 12) as usize, u32_at(b, 16) as usize);
        let upto = |from: usize, most: usize| -> Option<String> {
            let s = b.get(from..)?;
            let s = &s[..s.len().min(most)];
            Some(String::from_utf8_lossy(s.split(|c| *c == 0).next()?).trim().to_string())
        };
        let mut all = vec![];
        for i in 0..n.min(200) {
            let e = b.get(20 + i * 16..36 + i * 16)?;
            let u16_at = |i: usize| u16::from_le_bytes([e[i], e[i + 1]]);
            // The others are numbers, of which none is needed.
            if matches!(u16_at(2), 0x0004 | 0x0204) {
                let key = upto(keys.checked_add(u16_at(0) as usize)?, 64)?;
                all.push((key, upto(data.checked_add(u32_at(e, 12) as usize)?, u32_at(e, 4).min(4096) as usize)?));
            }
        }
        Some(Self(all))
    }

    pub fn get(&self, key: &str) -> &str {
        self.0.iter().find(|e| e.0 == key).map_or("", |e| &e.1)
    }

    /// The game it belongs to. Some titles have a line break in them.
    fn found(&self) -> Option<Found> {
        let serial = self.get("TITLE_ID").to_string();
        let title = self.get("TITLE").split_whitespace().collect::<Vec<_>>().join(" ");
        let version = Some(self.get("APP_VER")).filter(|v| !v.is_empty()).unwrap_or("01.00").to_string();
        is_serial(&serial).then_some(Found { disc: Disc { serial, version }, title, locked: false })
    }
}

/// Read at most this much of a file.
fn some_of(path: &Path, most: u64) -> io::Result<Vec<u8>> {
    let mut b = vec![];
    fs::File::open(path)?.take(most).read_to_end(&mut b)?;
    Ok(b)
}

/// The version of a game in its folder in `dev_hdd0`, where updates go.
pub fn version_in(dir: &Path) -> Option<String> {
    let s = Sfo::read(&some_of(&dir.join("PARAM.SFO"), 1 << 20).ok()?)?;
    Some(s.get("APP_VER").to_string()).filter(|v| !v.is_empty())
}

/// The file that says that a folder is a copy of a disc.
pub fn sign(dir: &Path) -> PathBuf {
    dir.join("PS3_GAME").join("PARAM.SFO")
}

/// What PS3 game a folder is. None for anything else.
pub fn folder(dir: &Path) -> io::Result<Option<Found>> {
    let Some(mut f) = Sfo::read(&some_of(&sign(dir), 1 << 20)?).and_then(|s| s.found()) else { return Ok(None) };
    // Copied file by file without the key, its program is there, but nobody can read it.
    let program = dir.join("PS3_GAME/USRDIR/EBOOT.BIN");
    if !program.is_file() {
        return Ok(None);
    }
    f.locked = !is_program(&some_of(&program, 4)?);
    Ok(Some(f))
}

fn is_program(b: &[u8]) -> bool {
    b.starts_with(b"SCE\0") || b.starts_with(b"\x7fELF")
}

/// What PS3 game a copy of a whole disc is. None for anything else, such as a game for another console.
pub fn iso(path: &Path) -> io::Result<Option<Found>> {
    let Some(mut d) = Sectors::open(path)? else { return Ok(None) };
    let Some((at, len)) = d.find("PS3_GAME/PARAM.SFO")? else { return Ok(None) };
    let sfo = Sfo::read(&d.read(at, len.min(1 << 20) as usize)?).and_then(|s| s.found());
    let program = d.find("PS3_GAME/USRDIR/EBOOT.BIN")?;
    let open = match program {
        Some((at, len)) if len >= 4 => is_program(&d.read(at, 4)?),
        _ => true,
    };
    if let Some(mut f) = sfo {
        f.locked = !open;
        return Ok(Some(f));
    }
    // What is at the very front of a disc can always be read.
    let Some((at, len)) = d.find("PS3_DISC.SFB")? else { return Ok(None) };
    let b = d.read(at, len.min(SECTOR as u32 * 2) as usize)?;
    let serial = b.windows(10).filter_map(|w| std::str::from_utf8(w).ok()).map(|w| w.replace('-', "")).find(|w| is_serial(w)).unwrap_or_default();
    Ok(b.starts_with(b".SFB").then_some(Found { disc: Disc { serial, version: "01.00".into() }, title: String::new(), locked: true }))
}

/// Whether the key of a locked copy is beside it, where RPCS3 looks.
pub fn has_key(path: &Path) -> bool {
    ["dkey", "key"].iter().any(|e| path.with_extension(e).is_file())
}

/// Copy a picture out of a game.
pub fn picture(game: &Path, name: &str) -> Option<Vec<u8>> {
    let b = if game.is_dir() {
        some_of(&game.join("PS3_GAME").join(name), MOST_PICTURE as u64).ok()?
    } else {
        let mut d = Sectors::open(game).ok()??;
        let (at, len) = d.find(&format!("PS3_GAME/{name}")).ok()??;
        d.read(at, Some(len).filter(|l| *l <= MOST_PICTURE)? as usize).ok()?
    };
    b.starts_with(b"\x89PNG").then_some(b)
}

/// The sets of trophies a game has, by their names.
pub fn sets(game: &Path) -> Vec<String> {
    let mut all: Vec<String> = if game.is_dir() {
        sets_in(&game.join("PS3_GAME"))
    } else {
        Sectors::open(game).ok().flatten().and_then(|mut d| d.names("PS3_GAME/TROPDIR").ok()).unwrap_or_default()
    };
    all.retain(|s| super::trophies::is_set(s));
    all.sort();
    all
}

/// The same in a folder of the console's disk, where updates go.
pub fn sets_in(dir: &Path) -> Vec<String> {
    fs::read_dir(dir.join("TROPDIR")).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|s| super::trophies::is_set(s)).collect()
}

/// Read such a set out of a game.
pub fn trophies(game: &Path, set: &str) -> Option<Vec<u8>> {
    const MOST: u32 = 64 << 20;
    let name = format!("PS3_GAME/TROPDIR/{set}/TROPHY.TRP");
    if game.is_dir() {
        return some_of(&game.join(name), MOST as u64).ok();
    }
    let mut d = Sectors::open(game).ok()??;
    let (at, len) = d.find(&name).ok()??;
    d.read(at, Some(len).filter(|l| *l <= MOST)? as usize).ok()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::xbox::tests::dir;

    /// A PARAM.SFO with these words in it.
    pub(crate) fn sfo(all: &[(&str, &str)]) -> Vec<u8> {
        let (mut keys, mut data, mut list) = (vec![], vec![], vec![]);
        for (k, v) in all {
            list.extend((keys.len() as u16).to_le_bytes());
            list.extend(0x0204u16.to_le_bytes());
            for n in [v.len() as u32 + 1, v.len() as u32 + 1, data.len() as u32] {
                list.extend(n.to_le_bytes());
            }
            keys.extend([k.as_bytes(), b"\0"].concat());
            data.extend([v.as_bytes(), b"\0"].concat());
        }
        let at = 20 + list.len() as u32;
        let head = [u32::from_le_bytes(*b"\0PSF"), 0x101, at, at + keys.len() as u32, all.len() as u32];
        [head.iter().flat_map(|n| n.to_le_bytes()).collect(), list, keys, data].concat()
    }
    pub(crate) fn words(serial: &str, title: &str) -> Vec<u8> {
        sfo(&[("APP_VER", "01.00"), ("CATEGORY", "DG"), ("TITLE", title), ("TITLE_ID", serial)])
    }
    /// A copy of a disc, file by file.
    pub(crate) fn copied(to: &Path, serial: &str, title: &str) {
        fs::create_dir_all(to.join("PS3_GAME/USRDIR")).unwrap();
        fs::write(sign(to), words(serial, title)).unwrap();
        fs::write(to.join("PS3_GAME/USRDIR/EBOOT.BIN"), b"SCE\0program").unwrap();
    }

    /// A disc with these files and folders on it. A folder's name ends with /, and comes before what is in it.
    pub(crate) fn disc(all: &[(&str, &[u8])]) -> Vec<u8> {
        let both = |n: u32| [n.to_le_bytes(), n.to_be_bytes()].concat();
        let entry = |name: &str, at: u32, len: u32, folder: bool| {
            let mut e = vec![0u8; 33 + name.len() + (name.len() + 1) % 2];
            e[0] = e.len() as u8;
            e[2..10].copy_from_slice(&both(at));
            e[10..18].copy_from_slice(&both(len));
            e[25] = if folder { 2 } else { 0 };
            e[32] = name.len() as u8;
            e[33..33 + name.len()].copy_from_slice(name.as_bytes());
            e
        };
        // Every folder has one sector, and the files come after them.
        let mut out = vec![0u8; SECTOR * 18];
        let mut folders = vec![("", 18u32)];
        folders.extend(all.iter().filter(|f| f.0.ends_with('/')).enumerate().map(|(i, f)| (f.0, 19 + i as u32)));
        out.resize(SECTOR * (18 + folders.len()), 0);
        let mut lists: Vec<Vec<u8>> = vec![vec![]; folders.len()];
        for (name, content) in all {
            let (path, folder) = (name.trim_end_matches('/'), name.ends_with('/'));
            let (inside, own) = path.rsplit_once('/').map_or(("", path), |(a, b)| (&path[..a.len() + 1], b));
            let i = folders.iter().position(|f| f.0 == inside).unwrap();
            let e = if folder {
                entry(own, folders.iter().find(|f| f.0 == *name).unwrap().1, SECTOR as u32, true)
            } else {
                let at = out.len() / SECTOR;
                out.extend_from_slice(content);
                out.resize(out.len().next_multiple_of(SECTOR), 0);
                entry(&format!("{own};1"), at as u32, content.len() as u32, false)
            };
            lists[i].extend(e);
        }
        for (l, f) in lists.iter().zip(&folders) {
            out[f.1 as usize * SECTOR..][..l.len()].copy_from_slice(l);
        }
        out[16 * SECTOR..][..6].copy_from_slice(b"\x01CD001");
        out[16 * SECTOR + 156..][..34].copy_from_slice(&entry("\0", 18, SECTOR as u32, true));
        out
    }

    #[test]
    fn a_folder_says_what_game_it_is() {
        let d = dir("ps3-folder");
        copied(&d, "BLUS30443", "Iron\nTide™");
        assert_eq!(folder(&d).unwrap(), Some(Found { disc: Disc { serial: "BLUS30443".into(), version: "01.00".into() }, title: "Iron Tide™".into(), locked: false }));
        fs::write(d.join("PS3_GAME/USRDIR/EBOOT.BIN"), b"\x12\x34\x56\x78").unwrap();
        assert!(folder(&d).unwrap().unwrap().locked);
        fs::write(sign(&d), sfo(&[("TITLE_ID", "../../etc")])).unwrap();
        assert_eq!(folder(&d).unwrap(), None);
        fs::write(sign(&d), b"\0PSF\0\0").unwrap();
        assert_eq!(folder(&d).unwrap(), None);
        assert!(Sfo::read(&[b"\0PSF".as_slice(), &[255; 40]].concat()).is_none());
        // Nine bytes, with a letter of two across the place where the digits begin.
        fs::write(sign(&d), sfo(&[("TITLE_ID", "BLUé3044")])).unwrap();
        assert_eq!(folder(&d).unwrap(), None);
    }

    #[test]
    fn a_whole_disc_says_it_too() {
        let (d, sfo) = (dir("ps3-iso"), words("BCES00569", "Wide Roads"));
        let png = b"\x89PNG....";
        let of = |eboot: &[u8], sfo: &[u8]| {
            disc(&[("PS3_DISC.SFB", b".SFB....TITLE_ID..BCES-00569...."), ("PS3_GAME/", b""), ("PS3_GAME/USRDIR/", b""), ("PS3_GAME/PARAM.SFO", sfo), ("PS3_GAME/PIC1.PNG", png), ("PS3_GAME/USRDIR/EBOOT.BIN", eboot)])
        };
        let p = d.join("a.iso");
        fs::write(&p, of(b"SCE\0....", &sfo)).unwrap();
        let f = iso(&p).unwrap().unwrap();
        assert_eq!((&*f.disc.serial, &*f.title, f.locked), ("BCES00569", "Wide Roads", false));
        assert_eq!(picture(&p, "PIC1.PNG").as_deref(), Some(png.as_slice()));
        assert_eq!(picture(&p, "ICON0.PNG"), None);
        // Locked, with its words still to be read, and without.
        fs::write(&p, of(b"\x01\x02\x03\x04", &sfo)).unwrap();
        assert!(iso(&p).unwrap().unwrap().locked && !has_key(&p));
        fs::write(&p, of(b"\x01\x02\x03\x04", b"\x09\x08\x07\x06")).unwrap();
        let f = iso(&p).unwrap().unwrap();
        assert!(f.locked && f.disc.serial == "BCES00569" && f.title.is_empty());
        fs::write(d.join("a.dkey"), "00").unwrap();
        assert!(has_key(&p));
        // Something for another console.
        fs::write(&p, disc(&[("SYSTEM.CNF", b"BOOT2 = x")])).unwrap();
        assert_eq!(iso(&p).unwrap(), None);
        fs::write(&p, b"no disc at all").unwrap();
        assert!(!matches!(iso(&p), Ok(Some(_))));
    }
}
