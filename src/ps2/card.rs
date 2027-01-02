//! Memory cards. Everyone has their own, and it is ready to be used: a new one of PCSX2 would first have to be formatted
//! in the game, which not all of them offer.
//!
//! A card is 16,384 pages of 512 bytes, each with 16 more for finding mistakes. Two pages are a cluster. In front is a
//! description of the card, then the table that says which clusters belong together, then the files.
use crate::{emu::files::copy_all, note};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

const PAGE: usize = 512;
const PAGES: usize = 16_384;
const CLUSTERS: u32 = 8192;
/// Where the table starts that says where the table is, the table, and the files.
const LIST: u32 = 8;
const TABLE: u32 = 9;
const FILES: u32 = TABLE + 32;
/// Two blocks at the end are for the card itself.
const LAST: u32 = CLUSTERS - 16 - FILES;

/// Three bytes that tell which of 128 has one wrong bit.
fn check(b: &[u8]) -> [u8; 3] {
    let odd = |x: u8| (x.count_ones() & 1) as u8;
    let (mut bits, mut even, mut all) = (0x77u8, 0x7Fu8, 0x7Fu8);
    for (i, &x) in b.iter().enumerate() {
        // Which columns have an odd number of ones.
        bits ^= [0x55, 0x33, 0x0F, 0, 0xAA, 0xCC, 0xF0].iter().enumerate().fold(0, |m, (n, c)| m | odd(x & c) << n);
        if odd(x) == 1 {
            even ^= !(i as u8);
            all ^= i as u8;
        }
    }
    [bits, even & 0x7F, all]
}

/// An empty card of 8 MB, formatted as the console does it. `when` is the time in the eight bytes it has for that.
pub fn empty(when: [u8; 8]) -> Vec<u8> {
    let mut d = vec![0xFF; PAGES * PAGE];
    let mut put = |at: usize, b: &[u8]| d[at..at + b.len()].copy_from_slice(b);
    let cluster = |n: u32| n as usize * PAGE * 2;
    put(0, &[0; 0x152]);
    put(0, b"Sony PS2 Memory Card Format 1.2.0.0");
    for (at, n) in [(0x28, PAGE as u16), (0x2A, 2), (0x2C, 16), (0x2E, 0xFF00)] {
        put(at, &n.to_le_bytes());
    }
    for (at, n) in [(0x30, CLUSTERS), (0x34, FILES), (0x38, LAST), (0x3C, 0), (0x40, 1023), (0x44, 1022), (0x50, LIST)] {
        put(at, &n.to_le_bytes());
    }
    // No block is broken. Then what kind of card it is, and what it can do.
    put(0xD0, &[0xFF; 128]);
    put(0x150, &[2, 0x2B]);
    for i in 0..32 {
        put(cluster(LIST) + i as usize * 4, &(TABLE + i).to_le_bytes());
    }
    for i in 0..LAST {
        // Free, but for the first, which has the main folder in it and nothing after it.
        let n = if i == 0 { u32::MAX } else { 0x7FFF_FFFF };
        put(cluster(TABLE) + i as usize * 4, &n.to_le_bytes());
    }
    // The main folder has two entries: itself, and the one above it, which there is not.
    for (i, (mode, len, name)) in [(0x8427u16, 2u32, &b"."[..]), (0xA426, 0, b"..")].into_iter().enumerate() {
        let at = cluster(FILES) + i * PAGE;
        put(at, &[0; PAGE]);
        put(at, &mode.to_le_bytes());
        put(at + 4, &len.to_le_bytes());
        put(at + 8, &when);
        put(at + 24, &when);
        put(at + 64, name);
    }
    let mut out = Vec::with_capacity(PAGES * (PAGE + 16));
    for (i, p) in d.chunks_exact(PAGE).enumerate() {
        out.extend_from_slice(p);
        if i >= (FILES as usize + 1) * 2 {
            // Nothing was ever written here.
            out.extend([0xFF; 16]);
        } else {
            p.chunks_exact(PAGE / 4).for_each(|b| out.extend(check(b)));
            out.extend([0; 4]);
        }
    }
    out
}

/// Seconds, minutes, hours, day, month and year, as the console has it in Japan. The time itself does not matter.
fn now() -> [u8; 8] {
    let t = crate::log::stamp(crate::log::millis());
    let n = |r: std::ops::Range<usize>| t.get(r).and_then(|s| s.parse::<u16>().ok()).unwrap_or(1);
    let y = n(0..4).to_le_bytes();
    [0, n(17..19) as u8, n(14..16) as u8, n(11..13) as u8, n(8..10) as u8, n(5..7) as u8, y[0], y[1]]
}

/// What the two cards are called.
pub const NAMES: [&str; 2] = ["Mcd001.ps2", "Mcd002.ps2"];

/// See to it that someone has two cards in this folder.
pub fn ready(folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    for p in NAMES.map(|n| folder.join(n)).iter().filter(|p| !p.exists()) {
        let new = p.with_extension("new");
        fs::write(&new, empty(now()))?;
        fs::rename(&new, p)?;
        note!(Info, "ps2.cards", "made a memory card"; file = p.display());
    }
    Ok(())
}

/// Whether this is a card with a beginning as it should be: a file, or a folder as PCSX2 has them too.
pub fn is_card(p: &Path) -> bool {
    use std::io::Read;
    if p.is_dir() {
        return p.join("_pcsx2_superblock").is_file();
    }
    let mut b = [0; 28];
    fs::metadata(p).is_ok_and(|m| (8 << 20..=70 << 20).contains(&m.len())) && fs::File::open(p).and_then(|mut f| f.read_exact(&mut b)).is_ok() && b == *b"Sony PS2 Memory Card Format "
}

/// Whether nothing was ever saved on a card: its main folder only has the two entries every folder has.
pub fn is_blank(p: &Path) -> bool {
    use std::io::{Read, Seek};
    let mut b = [0; 8];
    let at = (FILES as u64 * 2) * (PAGE as u64 + 16);
    fs::File::open(p).and_then(|mut f| f.seek(io::SeekFrom::Start(at)).and_then(|_| f.read_exact(&mut b))).is_ok() && b == [0x27, 0x84, 0, 0, 2, 0, 0, 0]
}

/// The cards in the folder of another PCSX2, in the order of their slots.
pub fn of(folder: &Path, ini: &str) -> Vec<PathBuf> {
    let slot = |n: usize| {
        let key = format!("Slot{}_Filename", n + 1);
        let said = ini.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == key).map(|(_, v)| v.trim().to_string());
        folder.join(said.filter(|v| !v.is_empty()).unwrap_or(NAMES[n].into()))
    };
    (0..2).map(slot).filter(|p| is_card(p)).collect()
}

/// Put a copy of this card in the place of one in the folder. Whatever is there is replaced.
pub fn put(from: &Path, folder: &Path, slot: usize) -> Result<(), String> {
    let (to, new) = (folder.join(NAMES[slot]), folder.join("card.new"));
    let remove = |p: &Path| if p.is_dir() { fs::remove_dir_all(p) } else if p.exists() { fs::remove_file(p) } else { Ok(()) };
    let go = || {
        fs::create_dir_all(folder)?;
        remove(&new)?;
        if from.is_dir() {
            copy_all(from, &new)?;
        } else {
            fs::copy(from, &new)?;
        }
        remove(&to)?;
        fs::rename(&new, &to)
    };
    go().map_err(|e| e.to_string())?;
    note!(Info, "ps2.cards", "copied a memory card"; from = from.display(), slot = slot + 1);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xbox::tests::dir;
    use sha2::Digest;

    #[test]
    fn a_new_card_is_formatted() {
        let c = empty([0, 1, 2, 3, 4, 5, 0xEB, 7]);
        assert_eq!(c.len(), 8_650_752, "the size PCSX2 knows");
        assert_eq!(&c[512..528], &[0x07, 0x34, 0x4B, 0x77, 0x7F, 0x7F, 0x16, 0x50, 0x2F, 0x77, 0x7F, 0x7F, 0, 0, 0, 0], "as on a card of a console");
        assert_eq!((c[0x16], check(&[0; 128]), check(&[0xFF; 128])), (0x6F, [0x77, 0x7F, 0x7F], [0x77, 0x7F, 0x7F]));
        // It was read by another program that knows these cards, so it must stay as it is.
        let sum: String = sha2::Sha256::digest(&c).iter().take(8).map(|b| format!("{b:02x}")).collect();
        assert_eq!(sum, "6b492ed5b1729836");
    }

    #[test]
    fn cards_are_made_once_and_can_be_replaced() {
        let (d, other) = (dir("ps2-cards"), dir("ps2-cards-other"));
        ready(&d).unwrap();
        assert!(NAMES.iter().all(|n| is_card(&d.join(n))));
        let mine = d.join(NAMES[0]);
        assert!(is_blank(&mine) && !is_blank(&d));
        let mut b = fs::read(&mine).unwrap();
        *b.last_mut().unwrap() = 1;
        fs::write(&mine, &b).unwrap();
        ready(&d).unwrap();
        assert_eq!(fs::read(&mine).unwrap(), b, "what is on it stays");
        fs::write(other.join("a.ps2"), empty([0; 8])).unwrap();
        fs::write(other.join("b.ps2"), "not one").unwrap();
        let found = of(&other, "[MemoryCards]\nSlot1_Filename = a.ps2\nSlot2_Filename = b.ps2\n");
        assert_eq!(found, [other.join("a.ps2")]);
        put(&found[0], &d, 0).unwrap();
        assert_ne!(fs::read(&mine).unwrap(), b);
        // PCSX2 can keep a card as a folder too.
        fs::create_dir_all(other.join("f.ps2/GAME")).unwrap();
        fs::write(other.join("f.ps2/_pcsx2_superblock"), "x").unwrap();
        put(&other.join("f.ps2"), &d, 1).unwrap();
        assert!(is_card(&d.join(NAMES[1])) && d.join(NAMES[1]).join("GAME").is_dir());
        put(&found[0], &d, 1).unwrap();
        assert!(d.join(NAMES[1]).is_file());
    }
}
