//! Reading discs, BIOS files and codes. Every file here comes from somebody else, so nothing in it is trusted.

use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
};

const SECTOR: u64 = 2048;

fn little(b: &[u8], i: usize) -> u32 {
    b.get(i..i + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn short(b: &[u8], i: usize) -> usize {
    b.get(i..i + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]) as usize)
}

fn at(f: &mut File, place: u64, len: usize) -> io::Result<Vec<u8>> {
    let mut b = vec![0; len];
    f.seek(SeekFrom::Start(place))?;
    f.read_exact(&mut b)?;
    Ok(b)
}

#[derive(Debug, PartialEq)]
pub struct Disc {
    /// As in PCSX2's lists: SLUS-20946.
    pub serial: String,
    /// What the names of the codes end with.
    pub crc: u32,
}

/// A file in a folder of an ISO file, as its place and length. No name is the main folder.
fn find(f: &mut File, path: &str) -> io::Result<Option<(u64, u32)>> {
    let head = at(f, 16 * SECTOR, SECTOR as usize)?;
    if &head[1..6] != b"CD001" {
        return Ok(None);
    }
    let mut now = (little(&head, 158), little(&head, 166));
    for part in path.split(['\\', '/']).filter(|p| !p.is_empty()) {
        if now.1 > 4 << 20 {
            return Ok(None);
        }
        let list = at(f, now.0 as u64 * SECTOR, now.1 as usize)?;
        let (mut i, mut hit) = (0, None);
        while i < list.len() {
            let len = list[i] as usize;
            if len == 0 {
                // An entry never goes over the end of a sector.
                i = (i / SECTOR as usize + 1) * SECTOR as usize;
                continue;
            }
            if let Some(e) = list.get(i..i + len).filter(|e| e.len() > 33) {
                let name = e.get(33..33 + e[32] as usize).unwrap_or_default();
                let name = String::from_utf8_lossy(name);
                if name.split(';').next().is_some_and(|n| n.eq_ignore_ascii_case(part)) {
                    hit = Some((little(e, 2), little(e, 10)));
                    break;
                }
            }
            i += len;
        }
        let Some(h) = hit else { return Ok(None) };
        now = h;
    }
    Ok(Some((now.0 as u64 * SECTOR, now.1)))
}

/// What PS2 game an ISO file is. None for anything else.
pub fn disc(path: &Path) -> io::Result<Option<Disc>> {
    let mut f = File::open(path)?;
    if f.metadata()?.len() < 17 * SECTOR {
        return Ok(None);
    }
    let Some((place, len)) = find(&mut f, "SYSTEM.CNF")? else { return Ok(None) };
    let text = at(&mut f, place, len.min(4096) as usize)?;
    let text = String::from_utf8_lossy(&text);
    let boot = text.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == "BOOT2").map(|(_, v)| v.trim().to_string());
    let Some(boot) = boot else { return Ok(None) };
    // cdrom0:\SLUS_209.46;1
    let file = boot.split_once(':').map_or(&*boot, |b| b.1);
    let file = file.split(';').next().unwrap_or_default();
    let name = file.rsplit(['\\', '/']).next().unwrap_or_default();
    let serial: String = name.to_uppercase().replace('.', "").replace('_', "-");
    let good = serial.len() > 5 && serial.len() < 16 && serial.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    let Some((place, len)) = find(&mut f, file)?.filter(|p| good && p.1 <= 64 << 20) else { return Ok(None) };
    let crc = at(&mut f, place, len as usize)?.chunks_exact(4).fold(0, |x, c| x ^ little(c, 0));
    Ok(Some(Disc { serial, crc }))
}

/// Where a PS2 BIOS is from, or none if this is not one.
pub fn bios(b: &[u8]) -> Option<&'static str> {
    if !(1 << 20..=16 << 20).contains(&b.len()) {
        return None;
    }
    let start = (0..b.len().min(8 << 20) - 16).step_by(16).find(|&i| b[i..].starts_with(b"RESET\0"))?;
    let mut place = 0usize;
    for e in b[start..].chunks_exact(16).take(1000) {
        if e[0] == 0 {
            return None;
        }
        if e.starts_with(b"ROMVER\0") {
            return Some(match b.get(place + 4)? {
                b'J' => "Japan",
                b'A' => "America",
                b'E' => "Europe",
                b'H' => "Asia",
                b'C' => "China",
                _ => "another region",
            });
        }
        place = place.checked_add((little(e, 12) as usize).checked_add(15)? & !15)?;
    }
    None
}

/// One file of a ZIP archive.
pub fn from_zip(zip: &[u8], name: &str) -> Option<Vec<u8>> {
    let end = (0..=zip.len().checked_sub(22)?).rev().take(70_000).find(|&i| zip[i..].starts_with(b"PK\x05\x06"))?;
    let (n, mut i) = (short(zip, end + 10), little(zip, end + 16) as usize);
    for _ in 0..n {
        let e = zip.get(i..).filter(|e| e.len() >= 46 && e.starts_with(b"PK\x01\x02"))?;
        let len = short(e, 28);
        if e.get(46..46 + len)? == name.as_bytes() {
            let (kind, packed, size, place) = (short(e, 10), little(e, 20) as usize, little(e, 24) as usize, little(e, 42) as usize);
            let h = zip.get(place..)?;
            let from = 30 + short(h, 26) + short(h, 28);
            let data = h.get(from..from.checked_add(packed)?)?;
            return match kind {
                0 => Some(data.to_vec()),
                8 if size <= 16 << 20 => miniz_oxide::inflate::decompress_to_vec_with_limit(data, size).ok(),
                _ => None,
            };
        }
        i += 46 + len + short(e, 30) + short(e, 32);
    }
    None
}

#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    pub name: String,
    pub about: String,
}

pub fn codes(text: &str) -> Vec<Code> {
    let mut all: Vec<Code> = Vec::new();
    for l in text.lines().map(str::trim) {
        if let Some(n) = l.strip_prefix('[').and_then(|l| l.split(']').next()) {
            all.push(Code { name: n.into(), about: String::new() });
        } else if let (Some(c), Some(("description" | "comment", v))) = (all.last_mut(), l.split_once('=')) {
            c.about = format!("{} {}", c.about, v).trim().into();
        }
    }
    all
}

/// The code that makes the whole game run at 60 pictures a second, or 50 for European discs.
pub fn faster(all: &[Code]) -> Option<&Code> {
    const NOT: [&str; 7] = ["menu", "crash", "cutscene", "split", "slow", "display", "30"];
    all.iter().find(|c| {
        let n = c.name.to_lowercase();
        n.contains("fps") && !NOT.iter().any(|w| n.contains(w))
    })
}

/// How much faster the PS2 has to be for a code, in the steps PCSX2 has: 130, 180 and 300 in a hundred.
pub fn speed(c: &Code) -> u8 {
    let a = c.about.to_lowercase();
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

/// The English name of a game, from PCSX2's own list.
pub fn title(index: &str, serial: &str) -> Option<String> {
    let mut lines = index.lines().skip_while(|l| l.strip_suffix(':') != Some(serial)).skip(1).take_while(|l| l.starts_with(' '));
    let value = |l: &str, k: &str| Some(l.trim().strip_prefix(k)?.strip_prefix(": ")?.trim_matches('"').to_string());
    let name = lines.clone().find_map(|l| value(l, "name-en"));
    name.or_else(|| lines.find_map(|l| value(l, "name")))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An ISO file with a SYSTEM.CNF and a program.
    fn iso(cnf: &str, program: &[u8]) -> Vec<u8> {
        let mut b = vec![0u8; 24 * 2048];
        let root = 17 * 2048;
        b[16 * 2048 + 1..][..5].copy_from_slice(b"CD001");
        b[16 * 2048 + 158..][..4].copy_from_slice(&17u32.to_le_bytes());
        b[16 * 2048 + 166..][..4].copy_from_slice(&2048u32.to_le_bytes());
        let mut i = root;
        for (name, sector, data) in [("SYSTEM.CNF;1", 18u32, cnf.as_bytes()), ("SLUS_209.46;1", 19, program)] {
            let len = 33 + name.len() + 1;
            b[i] = len as u8;
            b[i + 2..][..4].copy_from_slice(&sector.to_le_bytes());
            b[i + 10..][..4].copy_from_slice(&(data.len() as u32).to_le_bytes());
            b[i + 32] = name.len() as u8;
            b[i + 33..][..name.len()].copy_from_slice(name.as_bytes());
            b[sector as usize * 2048..][..data.len()].copy_from_slice(data);
            i += len;
        }
        b
    }

    fn with(name: &str, b: &[u8]) -> io::Result<Option<Disc>> {
        let p = std::env::temp_dir().join(format!("ps2-test-{}-{name}", std::process::id()));
        std::fs::write(&p, b).unwrap();
        let r = disc(&p);
        std::fs::remove_file(p).unwrap();
        r
    }

    #[test]
    fn a_disc_says_what_it_is() {
        let b = iso("BOOT2 = cdrom0:\\SLUS_209.46;1\r\nVER = 1.00\r\n", &[1, 0, 0, 0, 3, 0, 0, 0x10, 9]);
        assert_eq!(with("good", &b).unwrap(), Some(Disc { serial: "SLUS-20946".into(), crc: 0x1000_0002 }));
        assert_eq!(with("ps1", &iso("BOOT = cdrom:\\SLUS_209.46;1", &[])).unwrap(), None);
        assert_eq!(with("gone", &iso("BOOT2 = cdrom0:\\SLES_1.1;1", &[])).unwrap(), None);
        assert_eq!(with("none", &[0; 50_000]).unwrap(), None);
        // Cut off anywhere, and with any byte changed, it may fail but not panic.
        for n in (0..b.len()).step_by(997) {
            let _ = with("cut", &b[..n]);
        }
        for i in (16 * 2048..18 * 2048).step_by(7) {
            let mut c = b.clone();
            c[i] = 0xFF;
            let _ = with("odd", &c);
        }
    }

    #[test]
    fn a_bios_is_known_by_what_is_in_it() {
        let mut b = vec![0u8; 4 << 20];
        let entry = |b: &mut Vec<u8>, i: usize, n: &str, len: u32| {
            b[i..][..n.len()].copy_from_slice(n.as_bytes());
            b[i + 12..][..4].copy_from_slice(&len.to_le_bytes());
        };
        entry(&mut b, 0x2700, "RESET", 0x2700);
        entry(&mut b, 0x2710, "ROMDIR", 0x3F1);
        entry(&mut b, 0x2720, "ROMVER", 16);
        b[0x2B00..][..14].copy_from_slice(b"0220EC20060905");
        assert_eq!(bios(&b), Some("Europe"));
        b[0x2720] = b'X';
        assert_eq!(bios(&b), None);
        assert_eq!(bios(&vec![0; 4 << 20]), None);
        assert_eq!(bios(b"RESET"), None);
    }

    #[test]
    fn codes_are_found_with_the_speed_they_need() {
        let t = "gametitle=X\n[Widescreen 16:9]\nauthor=a\npatch=1,EE,0,word,0\n\n[60 FPS Menus]\n[50/60 FPS]\ndescription=Might need EE Overclock at 180%.\n";
        let all = codes(t);
        assert_eq!(all.len(), 3);
        let c = faster(&all).unwrap();
        assert_eq!((&*c.name, speed(c)), ("50/60 FPS", 2));
        let s = |a: &str| speed(&Code { name: String::new(), about: a.into() });
        assert_eq!([s("(130%)"), s("needs 300 %"), s("needs overclocking"), s("made by me")], [1, 3, 1, 0]);
        assert_eq!(faster(&codes("[Onscreen FPS Display]\n[30 FPS]")), None);
    }

    #[test]
    fn names_come_from_the_list() {
        let t = "A-1:\n  name: \"One\"\nA-12:\n  name: \"Zwei\"\n  name-en: \"Two\"\nA-3:\n  region: x\n";
        assert_eq!([title(t, "A-1"), title(t, "A-12"), title(t, "A-3"), title(t, "A")], [Some("One".into()), Some("Two".into()), None, None]);
    }

    /// With PCSX2's own list: `PATCHES=patches.zip INDEX=GameIndex.yaml cargo test -- --ignored`
    #[test]
    #[ignore]
    fn the_real_lists() {
        let zip = std::fs::read(std::env::var("PATCHES").unwrap()).unwrap();
        let t = String::from_utf8(from_zip(&zip, "SLUS-20946_399A49CA.pnach").unwrap()).unwrap();
        let all = codes(&t);
        let c = faster(&all).unwrap();
        println!("{c:?} {}", speed(c));
        assert!(from_zip(&zip, "nothing").is_none());
        let index = std::fs::read_to_string(std::env::var("INDEX").unwrap()).unwrap();
        println!("{:?}", title(&index, "SLUS-20946"));
        assert!(title(&index, "SLUS-20946").unwrap().contains("San Andreas"));
    }
}
