//! Codes that change how a game runs: 60 pictures a second, a wide picture, and more. PCSX2 comes with them for
//! thousands of discs, in one ZIP archive. Users can add files of their own.
use super::disc::{Disc, u32_at};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

/// The two that PCSX2 knows by name, and turns on by a setting.
const WIDE: &str = "Widescreen 16:9";
const CALM: &str = "No-Interlacing";
const MOST: usize = 16 << 20;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Code {
    pub name: String,
    pub about: String,
}

/// All codes for one disc.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Codes {
    pub all: Vec<Code>,
    /// There is one for a wide picture.
    pub wide: bool,
}

/// What a file with codes has in it.
pub fn read(text: &str) -> Codes {
    let mut c = Codes::default();
    for l in text.lines().map(str::trim) {
        if let Some(n) = l.strip_prefix('[').and_then(|l| l.split(']').next()) {
            c.all.push(Code { name: n.trim().into(), about: String::new() });
        } else if let (Some(c), Some(("description" | "comment", v))) = (c.all.last_mut(), l.split_once('=').map(|(k, v)| (k.trim(), v.trim()))) {
            c.about = format!("{} {v}", c.about).trim().into();
        }
    }
    c.wide = c.all.iter().any(|c| c.name == WIDE);
    c.all.retain(|c| !c.name.is_empty() && c.name != WIDE && c.name != CALM);
    c
}

impl Codes {
    /// The one that makes the whole game run faster, and to how many pictures a second. It is 50 for most
    /// European discs, as their televisions had no more.
    pub fn faster(&self) -> Option<(&Code, u32)> {
        // Those that are only for a part of the game, or that turn it off.
        const NOT: [&str; 7] = ["menu", "crash", "cutscene", "split", "slow", "display", "30"];
        self.all.iter().find_map(|c| {
            let n = c.name.to_lowercase();
            let at = n.find("fps").filter(|_| !NOT.iter().any(|w| n.contains(w)))?;
            let digits: String = n[..at].trim_end().chars().rev().take_while(char::is_ascii_digit).collect::<Vec<_>>().into_iter().rev().collect();
            Some((c, digits.parse().ok().filter(|f| (40..=240).contains(f)).unwrap_or(60)))
        })
    }

    /// Those without a place of their own among the settings of a game.
    pub fn others(&self) -> impl Iterator<Item = &Code> {
        let f = self.faster().map(|f| f.0.name.as_str());
        self.all.iter().filter(move |c| Some(c.name.as_str()) != f)
    }
}

impl Code {
    /// How much faster the PS2 has to be for it, in the steps PCSX2 has: 130, 180 and 300 in a hundred.
    pub fn speed(&self) -> u8 {
        let a = self.about.to_lowercase();
        let has = |n: &str| a.contains(&format!("{n}%")) || a.contains(&format!("{n} %"));
        if has("300") {
            3
        } else if has("180") || has("200") {
            2
        } else if has("130") || a.contains("overclock") || a.contains("cycle") {
            1
        } else {
            0
        }
    }
}

/// PCSX2's archive. Only its list is read beforehand.
#[derive(Default)]
pub struct Archive {
    zip: Vec<u8>,
    /// Where each is, by its name.
    at: HashMap<String, usize>,
}

fn u16_at(b: &[u8], i: usize) -> usize {
    b.get(i..i + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]) as usize)
}

impl Archive {
    pub fn open(file: &Path) -> Self {
        Self::of(fs::read(file).unwrap_or_default())
    }

    fn of(zip: Vec<u8>) -> Self {
        let mut at = HashMap::new();
        let end = zip.len().checked_sub(22).and_then(|l| (0..=l).rev().take(70_000).find(|&i| zip[i..].starts_with(b"PK\x05\x06")));
        let (n, mut i) = end.map_or((0, 0), |e| (u16_at(&zip, e + 10), u32_at(&zip, e + 16) as usize));
        for _ in 0..n {
            let Some(e) = zip.get(i..).filter(|e| e.len() >= 46 && e.starts_with(b"PK\x01\x02")) else { break };
            let len = u16_at(e, 28);
            let Some(name) = e.get(46..46 + len) else { break };
            at.insert(String::from_utf8_lossy(name).to_ascii_uppercase(), i);
            i += 46 + len + u16_at(e, 30) + u16_at(e, 32);
        }
        Self { zip, at }
    }

    fn get(&self, name: &str) -> Option<Vec<u8>> {
        let e = self.zip.get(*self.at.get(&name.to_ascii_uppercase())?..)?;
        let (packed, size, place) = (u32_at(e, 20) as usize, u32_at(e, 24) as usize, u32_at(e, 42) as usize);
        let h = self.zip.get(place..)?;
        let from = 30 + u16_at(h, 26) + u16_at(h, 28);
        let data = h.get(from..from.checked_add(packed)?)?;
        match u16_at(e, 10) {
            0 => Some(data.to_vec()),
            8 if size <= MOST => miniz_oxide::inflate::decompress_to_vec_with_limit(data, size).ok(),
            _ => None,
        }
    }
}

/// What a file with codes for this disc is called.
pub fn file(d: &Disc) -> String {
    format!("{}_{:08X}.pnach", d.serial, d.crc)
}

/// Everything there is for a disc: PCSX2's own, then those of the user in `folder`.
pub fn text(a: &Archive, folder: &Path, d: &Disc) -> String {
    let words = |b: Vec<u8>| String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string();
    let own = fs::read(folder.join(file(d))).map(words).unwrap_or_default();
    let theirs = a.get(&file(d)).map(words).unwrap_or_default();
    if own.is_empty() { theirs } else { format!("{theirs}\n{own}\n") }
}

/// Keep codes that the user has from somewhere. `Ok(None)` if there are none in the file, or if they are for another disc.
pub fn add(from: &Path, folder: &Path, d: &Disc) -> Result<Option<usize>, String> {
    if fs::metadata(from).map_err(|e| e.to_string())?.len() > 1 << 20 {
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&fs::read(from).map_err(|e| e.to_string())?).trim_start_matches('\u{feff}').to_string();
    // The name of the file has the sum of the disc in it, as PCSX2 wants it.
    let name = from.file_stem().unwrap_or_default().to_string_lossy().to_uppercase();
    let sum = name.split(['_', ' ', '-', '.']).rfind(|p| p.len() == 8 && p.bytes().all(|b| b.is_ascii_hexdigit()));
    if sum.is_some_and(|s| s != format!("{:08X}", d.crc)) || !text.lines().any(|l| l.trim_start().to_lowercase().starts_with("patch=")) {
        return Ok(None);
    }
    // Older files have no names in them. PCSX2 would use those whether they were chosen or not.
    let first = text.lines().map(str::trim).find(|l| l.starts_with('[') || l.to_lowercase().starts_with("patch="));
    let text = if first.is_some_and(|l| l.starts_with('[')) { text } else { format!("[{}]\n{text}", from.file_stem().unwrap_or_default().to_string_lossy().replace(['[', ']'], "")) };
    let n = read(&text).all.len();
    fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    fs::write(own_file(folder, d), &text).map_err(|e| e.to_string())?;
    Ok(Some(n))
}

fn own_file(folder: &Path, d: &Disc) -> PathBuf {
    folder.join(file(d))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::xbox::tests::dir;

    const TEXT: &str = "gametitle=Some Game\n\n[Widescreen 16:9]\ngsaspectratio=16:9\npatch=1,EE,0,word,0\n\n[No-Interlacing]\npatch=1,EE,0,word,0\n\n[60 FPS]\nauthor=someone\ndescription=Might need EE Overclock at 130%.\npatch=1,EE,1,word,1\n\n[No Blur]\ncomment = Takes\ncomment = it away.\npatch=1,EE,2,word,2\n";

    /// An archive as PCSX2's, with one file as it is and one that is packed.
    pub(crate) fn zip(files: &[(&str, &str)]) -> Vec<u8> {
        let (mut out, mut list) = (vec![], vec![]);
        for (i, (name, text)) in files.iter().enumerate() {
            let (kind, data) = if i % 2 == 0 { (8u16, miniz_oxide::deflate::compress_to_vec(text.as_bytes(), 6)) } else { (0, text.as_bytes().to_vec()) };
            let about = [&[20, 0, 0, 0][..], &kind.to_le_bytes(), &[0; 8], &(data.len() as u32).to_le_bytes(), &(text.len() as u32).to_le_bytes(), &(name.len() as u16).to_le_bytes(), &[0, 0]].concat();
            list.extend([&b"PK\x01\x02\x14\0"[..], &about, &[0; 10], &(out.len() as u32).to_le_bytes(), name.as_bytes()].concat());
            out.extend([&b"PK\x03\x04"[..], &about, name.as_bytes(), &data].concat());
        }
        let n = (files.len() as u16).to_le_bytes();
        let end = [&b"PK\x05\x06\0\0\0\0"[..], &n, &n, &(list.len() as u32).to_le_bytes(), &(out.len() as u32).to_le_bytes(), &[0, 0]].concat();
        [out, list, end].concat()
    }
    pub(crate) fn sample() -> Vec<u8> {
        zip(&[("SLUS-20946_399A49CA.pnach", TEXT), ("SLES-50000_00000001.pnach", "[50 FPS]\npatch=1,EE,0,word,0\n")])
    }
    fn disc() -> Disc {
        Disc { serial: "SLUS-20946".into(), crc: 0x399A_49CA }
    }

    #[test]
    fn codes_come_out_of_the_archive() {
        let (a, d) = (Archive::of(sample()), dir("ps2-codes"));
        let c = read(&text(&a, &d, &disc()));
        assert!(c.wide);
        assert_eq!(c.all.iter().map(|c| &*c.name).collect::<Vec<_>>(), ["60 FPS", "No Blur"], "the other two have settings of their own");
        assert_eq!((c.all[1].about.as_str(), c.all[1].speed()), ("Takes it away.", 0));
        let (f, n) = c.faster().unwrap();
        assert_eq!((f.speed(), n), (1, 60));
        let c = read(&text(&a, &d, &Disc { serial: "SLES-50000".into(), crc: 1 }));
        assert_eq!((c.faster().unwrap().1, c.wide), (50, false));
        assert_eq!(text(&a, &d, &Disc { serial: "SLUS-20946".into(), crc: 1 }), "", "another print of the same disc");
        assert!(Archive::of(vec![]).at.is_empty() && Archive::of(sample()[..300].to_vec()).at.is_empty());
    }

    #[test]
    fn only_a_code_for_the_whole_game_counts() {
        let one = |n: &str| read(&format!("[{n}]")).faster().map(|f| f.1);
        assert_eq!((one("60 FPS"), one("50/60 FPS"), one("60fps (Gameplay)"), one("Unlocked FPS")), (Some(60), Some(60), Some(60), Some(60)));
        assert_eq!((one("60 FPS in menus"), one("30 FPS"), one("60 FPS Cutscenes"), one("No Blur")), (None, None, None, None));
    }

    #[test]
    fn the_user_can_add_codes() {
        let (a, d, from) = (Archive::of(sample()), dir("ps2-codes-own"), dir("ps2-codes-from"));
        let p = from.join("SLUS-20946_399A49CA.pnach");
        fs::write(&p, "\u{feff}[Moon Jump]\npatch=1,EE,3,word,3").unwrap();
        assert_eq!(add(&p, &d, &disc()), Ok(Some(1)));
        let c = read(&text(&a, &d, &disc()));
        assert_eq!(c.all.iter().map(|c| &*c.name).collect::<Vec<_>>(), ["60 FPS", "No Blur", "Moon Jump"]);
        assert_eq!(add(&p, &d, &Disc { crc: 5, ..disc() }), Ok(None), "for another disc");
        // An older one, by the sum alone and without a name in it.
        let p = from.join("399a49ca.pnach");
        fs::write(&p, "// old\npatch=1,EE,3,word,3").unwrap();
        assert_eq!(add(&p, &d, &disc()), Ok(Some(1)));
        assert_eq!(read(&text(&a, &d, &disc())).all.last().unwrap().name, "399a49ca");
        fs::write(&p, "a letter").unwrap();
        assert_eq!(add(&p, &d, &disc()), Ok(None));
    }
}
