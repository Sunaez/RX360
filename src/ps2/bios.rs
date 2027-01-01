//! The BIOS of the user's own PS2, which PCSX2 cannot play without. RX360 has none, and says to nobody where there is
//! one. It looks for the one the user has, by what is in it and not by its name, and keeps a copy.
use super::disc::u32_at;
use crate::note;
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Every one that is known has 4 MB, and some have a little more behind it.
const SIZES: std::ops::RangeInclusive<u64> = 1 << 20..=16 << 20;
/// How many files of that size are looked into.
const MANY: usize = 400;

/// Where a PS2 was sold, as the letter that its BIOS has.
pub type Region = char;

pub fn name(r: Region) -> &'static str {
    match r {
        'J' => "Japan",
        'A' => "America",
        'E' => "Europe",
        'H' => "Asia",
        'C' => "China",
        _ => "Another region",
    }
}

/// Where the PS2 is from that this was copied from, or none if it is no BIOS.
pub fn region(b: &[u8]) -> Option<Region> {
    if !SIZES.contains(&(b.len() as u64)) {
        return None;
    }
    // It has a list of its parts, one after the other, and the second part of them is that list.
    let start = (0..b.len().min(8 << 20) - 16).step_by(16).find(|&i| b[i..].starts_with(b"RESET\0"))?;
    let mut at = 0usize;
    for e in b[start..].chunks_exact(16).take(1000) {
        if e[0] == 0 {
            return None;
        }
        if e.starts_with(b"ROMVER\0") {
            // Such as 0220AC20060905.
            return b.get(at..at + 14).filter(|v| v[..4].iter().all(u8::is_ascii_digit)).map(|v| v[4] as char).filter(char::is_ascii_uppercase);
        }
        at = at.checked_add((u32_at(e, 12) as usize).checked_add(15)? & !15)?;
    }
    None
}

/// The region of a disc, by its number. What is from elsewhere plays as well.
pub fn region_of(serial: &str) -> Region {
    match serial.as_bytes() {
        [b'S', _, b'U', ..] => 'A',
        [b'S', _, b'E', ..] => 'E',
        [b'S', _, b'P', ..] => 'J',
        [b'S', _, b'A' | b'K', ..] => 'H',
        _ => 'A',
    }
}

fn file(r: Region) -> String {
    format!("bios-{}.bin", name(r).to_lowercase().replace(' ', "-"))
}

const REGIONS: [Region; 6] = ['A', 'E', 'J', 'H', 'C', 'X'];

/// Those that are kept in this folder.
pub fn here(folder: &Path) -> Vec<Region> {
    REGIONS.into_iter().filter(|r| fs::metadata(folder.join(file(*r))).is_ok_and(|m| SIZES.contains(&m.len()))).collect()
}

/// The file to play a disc with: one from the same region, if there is one.
pub fn best(folder: &Path, serial: Option<&str>) -> Option<String> {
    let all = here(folder);
    let fits = serial.map(region_of).filter(|r| all.contains(r));
    fits.or(all.first().copied()).map(file)
}

/// Keep a copy of this file, if it is a BIOS. The file itself stays as it is.
pub fn keep(from: &Path, folder: &Path) -> Result<Option<Region>, String> {
    let size = fs::metadata(from).map_err(|e| e.to_string())?.len();
    if !SIZES.contains(&size) {
        return Ok(None);
    }
    let b = fs::read(from).map_err(|e| e.to_string())?;
    let Some(r) = region(&b) else { return Ok(None) };
    let r = if REGIONS.contains(&r) { r } else { 'X' };
    fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let (to, new) = (folder.join(file(r)), folder.join("bios.new"));
    fs::write(&new, &b).and_then(|()| fs::rename(&new, &to)).map_err(|e| e.to_string())?;
    note!(Info, "ps2.bios", "kept a copy of a BIOS"; region = name(r), bytes = b.len());
    Ok(Some(r))
}

/// Look for one in these folders, and so many levels below them, and keep what is found.
pub fn look(places: &[(PathBuf, usize)], folder: &Path) -> Vec<Region> {
    let (mut found, mut files) = (vec![], 0);
    let mut todo: Vec<(PathBuf, usize)> = places.iter().rev().cloned().collect();
    while let Some((dir, deep)) = todo.pop() {
        for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let (Ok(kind), p) = (e.file_type(), e.path()) else { continue };
            if kind.is_dir() && deep > 0 && !e.file_name().to_string_lossy().starts_with(['.', '$']) {
                todo.push((p, deep - 1));
            } else if kind.is_file() && files < MANY && could_be(&p) && e.metadata().is_ok_and(|m| SIZES.contains(&m.len())) {
                files += 1;
                match keep(&p, folder) {
                    Ok(Some(r)) if !found.contains(&r) => found.push(r),
                    Ok(_) => {}
                    Err(e) => note!(Warn, "ps2.bios", "a file could not be read"; file = p.display(), error = e),
                }
            }
        }
    }
    note!(Info, "ps2.bios", "looked for a BIOS"; folders = places.len(), files = files, found = found.len());
    found
}

/// Programs that copy a BIOS give it one of these endings, or none.
fn could_be(p: &Path) -> bool {
    p.extension().is_none_or(|e| ["bin", "rom", "rom0", "dump", "bios"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::xbox::tests::dir;

    /// The list that a BIOS has, and nothing else.
    pub(crate) fn made_up(r: char) -> Vec<u8> {
        let mut b = vec![0; 4 << 20];
        for (i, (n, len)) in [(&b"RESET"[..], 0x2700u32), (b"ROMDIR", 0x3F1), (b"ROMVER", 16)].into_iter().enumerate() {
            b[0x2700 + i * 16..][..n.len()].copy_from_slice(n);
            b[0x2700 + i * 16 + 12..][..4].copy_from_slice(&len.to_le_bytes());
        }
        b[0x2B00..0x2B0E].copy_from_slice(format!("0220{r}C20060905").as_bytes());
        b
    }

    #[test]
    fn a_bios_is_known_by_what_is_in_it() {
        assert_eq!(region(&made_up('E')), Some('E'));
        assert_eq!((region(&made_up('e')), region(&vec![0; 4 << 20]), region(b"RESET\0")), (None, None, None));
        let mut b = made_up('E');
        b[0x270C..0x2710].fill(0xFF);
        assert_eq!(region(&b), None, "a length that leads out of it");
    }

    #[test]
    fn the_one_that_is_on_this_pc_is_found() {
        let (d, to) = (dir("ps2-bios"), dir("ps2-bios-kept"));
        fs::create_dir_all(d.join("a/b/c")).unwrap();
        fs::write(d.join("a/scph.bin"), made_up('E')).unwrap();
        fs::write(d.join("a/b/c/deep.bin"), made_up('J')).unwrap();
        fs::write(d.join("other.bin"), vec![1; 4 << 20]).unwrap();
        fs::write(d.join("a/song.mp3"), made_up('C')).unwrap();
        assert_eq!(best(&to, None), None);
        assert_eq!(look(&[(d.clone(), 1)], &to), ['E']);
        assert_eq!(here(&to), ['E']);
        assert_eq!(best(&to, Some("SLUS-20946")).as_deref(), Some("bios-europe.bin"), "better than none");
        assert_eq!(keep(&d.join("a/b/c/deep.bin"), &to), Ok(Some('J')));
        assert_eq!((best(&to, Some("SLPM-65001")).as_deref(), best(&to, Some("SCES-50000")).as_deref()), (Some("bios-japan.bin"), Some("bios-europe.bin")));
        assert_eq!(keep(&d.join("other.bin"), &to), Ok(None));
        assert!(d.join("a/scph.bin").exists(), "the user's own stays where it was");
    }
}
