//! The one file PS3 games need from Sony: the software of the console, which Sony gives away on its page. RX360 waits for
//! it in the Downloads folder, and lets RPCS3 put it in place. RX360 itself never gets it, and never brings it along.
use crate::{note, ps2::disc::u32_at};
use std::{
    fs,
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::Child,
    time::{Duration, Instant},
};

/// Sony's own page with the file.
pub const PAGE: &str = "https://www.playstation.com/en-us/support/hardware/ps3/system-software/";
/// A PC with a slow disk takes a few minutes for it.
const PATIENCE: Duration = Duration::from_secs(900);

/// The version in such a file, if it is one and all of it is there.
pub fn version(file: &Path) -> io::Result<Option<String>> {
    let mut f = fs::File::open(file)?;
    let mut head = [0; 48];
    if f.read_exact(&mut head).is_err() || !head.starts_with(b"SCEUF\0\0\0") {
        return Ok(None);
    }
    let big = |b: &[u8], i: usize| u64::from_be_bytes(b[i..i + 8].try_into().unwrap());
    let (n, first, rest) = (big(&head, 24), big(&head, 32), big(&head, 40));
    if first.checked_add(rest) != Some(f.metadata()?.len()) || n == 0 || n > 64 {
        return Ok(None);
    }
    let mut list = vec![0; n as usize * 32];
    f.read_exact(&mut list)?;
    // This one is a line of text with the version.
    let Some(e) = list.chunks(32).find(|e| big(e, 0) == 0x100) else { return Ok(None) };
    f.seek(SeekFrom::Start(big(e, 8)))?;
    let mut text = String::new();
    f.take(big(e, 16).min(64)).read_to_string(&mut text)?;
    Ok(Some(text.trim().to_string()).filter(|v| v.len() < 12 && v.contains('.') && v.bytes().all(|b| b.is_ascii_digit() || b == b'.')))
}

/// The version that is in place, in the data folder of RPCS3. "release:04.9200:" is 4.92.
pub fn installed(data: &Path) -> Option<String> {
    let text = fs::read_to_string(data.join("dev_flash/vsh/etc/version.txt")).ok()?;
    let v = text.lines().find_map(|l| l.strip_prefix("release:"))?.split(':').next()?;
    let v = v.trim_start_matches('0').trim_end_matches('0');
    (v.len() > 2 && v.contains('.')).then(|| if v.starts_with('.') { format!("0{v}") } else { v.to_string() })
}

/// Where browsers put what they download.
pub fn downloads() -> Option<PathBuf> {
    let home = || Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join("Downloads"));
    crate::platform::downloads().or_else(home)
}

/// The newest such file in these folders, with its version.
pub fn find(places: &[PathBuf]) -> Option<(PathBuf, String)> {
    let mut best: Option<(Vec<u32>, PathBuf, String)> = None;
    for p in places.iter().filter_map(|p| fs::read_dir(p).ok()).flatten().flatten().map(|e| e.path()) {
        if !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pup")) {
            continue;
        }
        let Ok(Some(v)) = version(&p) else { continue };
        let n: Vec<u32> = v.split('.').map(|n| n.parse().unwrap_or(0)).collect();
        if best.as_ref().is_none_or(|b| n > b.0) {
            best = Some((n, p, v));
        }
    }
    best.map(|b| (b.1, b.2))
}

/// Wait for RPCS3 to be done with something it does without a window. What it wrote tells how it went.
pub fn wait(mut child: Child) -> Result<(), String> {
    let since = Instant::now();
    loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(c) => {
                note!(Info, "rpcs3.install", "RPCS3 is done"; code = c.code().unwrap_or(-1), seconds = since.elapsed().as_secs());
                return Ok(());
            }
            None if since.elapsed() > PATIENCE => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(crate::t!("It took too long."));
            }
            None => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

/// What a file of Sony's for one game is for: its number, from the front of the file. Updates and extras are such files.
pub fn package(file: &Path) -> io::Result<Option<String>> {
    let mut b = [0; 128];
    let mut f = fs::File::open(file)?;
    if f.read_exact(&mut b).is_err() || !b.starts_with(b"\x7fPKG") || f.metadata()?.len() < 1024 {
        return Ok(None);
    }
    // "UP0001-BLUS30443_00-NAME". Those for the PSP say so in the number before it.
    let id = String::from_utf8_lossy(&b[0x30..0x54]).into_owned();
    let serial = id.get(7..16).unwrap_or_default().to_string();
    Ok((u32_at(&b, 4) >> 24 == 1 && super::disc::is_serial(&serial)).then_some(serial))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::xbox::tests::dir;

    /// Nothing of Sony's: only the front of such a file, and its version.
    pub(crate) fn made_up(version: &str) -> Vec<u8> {
        let mut b = b"SCEUF\0\0\0".to_vec();
        for n in [1u64, 1, 1, 80, version.len() as u64, 0x100, 80, version.len() as u64, 0] {
            b.extend(n.to_be_bytes());
        }
        b.resize(80, 0);
        [b, version.as_bytes().to_vec()].concat()
    }

    #[test]
    fn the_file_is_known_by_what_is_in_it() {
        let d = dir("ps3-sony");
        let p = d.join("PS3UPDAT (1).PUP");
        fs::write(&p, made_up("4.91\n")).unwrap();
        assert_eq!(version(&p).unwrap().as_deref(), Some("4.91"));
        fs::write(d.join("b.pup"), made_up("4.100")).unwrap();
        assert_eq!(find(&[d.join("none"), d.clone()]), Some((d.join("b.pup"), "4.100".into())));
        // Still on its way, or something else.
        let all = made_up("4.91");
        fs::write(&p, &all[..all.len() - 1]).unwrap();
        assert_eq!(version(&p).unwrap(), None);
        fs::write(&p, "a letter").unwrap();
        assert_eq!(version(&p).unwrap(), None);
    }

    #[test]
    fn what_is_in_place_is_read() {
        let d = dir("ps3-flash");
        assert_eq!(installed(&d), None);
        fs::create_dir_all(d.join("dev_flash/vsh/etc")).unwrap();
        fs::write(d.join("dev_flash/vsh/etc/version.txt"), "release:04.9200:\nbuild:1,2:x\n").unwrap();
        assert_eq!(installed(&d).as_deref(), Some("4.92"));
    }

    #[test]
    fn an_update_says_which_game_it_is_for() {
        let d = dir("ps3-pkg");
        let mut b = vec![0; 2048];
        b[..8].copy_from_slice(b"\x7fPKG\x80\0\0\x01");
        b[0x30..0x54].copy_from_slice(b"UP0001-BLUS30443_00-UPDATE0000000000");
        fs::write(d.join("a.pkg"), &b).unwrap();
        assert_eq!(package(&d.join("a.pkg")).unwrap().as_deref(), Some("BLUS30443"));
        b[7] = 2;
        fs::write(d.join("a.pkg"), &b).unwrap();
        assert_eq!(package(&d.join("a.pkg")).unwrap(), None);
    }
}
