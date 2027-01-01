//! Programs by other people that have an installer: VacuumTube for YouTube, and Liner. Once the user says yes, the
//! installer is got from the program's own releases on GitHub, checked against the checksum there, and run.
use crate::{
    emu::get::{self, Program, Release, Sites},
    note,
    state::{State, TileAction},
    t,
    tube::newer,
};
use base64::Engine;
use sha2::{Digest, Sha512};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Elsewhere there is nothing that could be installed.
pub const CAN_INSTALL: bool = cfg!(any(windows, test));

pub struct Setup {
    pub program: Program,
    /// Where it is on this PC, and its version.
    pub installed: fn() -> Option<(PathBuf, String)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Idle,
    /// How much of it is here, in hundredths.
    Loading(u8),
    Installing,
    /// It is installed, and about to be opened.
    Here,
}

#[derive(Debug, PartialEq)]
pub enum Event {
    Loading(u8),
    Installing,
    Here(PathBuf, String),
    Failed(String),
}

impl Stage {
    /// What its tile says instead of its name while it is on its way.
    pub fn says(self, name: &str) -> Option<String> {
        match self {
            Stage::Idle => None,
            // Three figures have no room on a small tile with large letters, and would only be there for a moment.
            Stage::Loading(p) => Some(t!("Getting {}, {}%", name, p.min(99))),
            Stage::Installing | Stage::Here => Some(t!("Installing {}", name)),
        }
    }

    /// From nothing to everything.
    pub fn part(self) -> Option<f64> {
        match self {
            Stage::Idle => None,
            Stage::Loading(p) => Some(f64::from(p) / 100.0),
            Stage::Installing | Stage::Here => Some(1.0),
        }
    }
}

impl State {
    /// Whether the user is still looking at this tile, and at nothing else.
    pub(crate) fn still_on(&self, action: &TileAction, in_front: bool) -> bool {
        let t = self.focused_tile();
        in_front
            && !self.away
            && !self.bar
            && t.action == *action
            && self.swapped(t).is_none()
            && self.screens.is_empty()
            && self.guide.is_none()
            && self.question.is_none()
            && self.picker.is_none()
            && self.live.starting.is_none()
    }
}

/// Get it, and install it. With `update` also if it is here already. `send` returns false once nobody listens any more.
pub fn get(p: &Setup, dir: &Path, update: bool, send: impl Fn(Event) -> bool) {
    let at = dir.join(p.program.area);
    // It may have been installed in the meantime.
    let r = (p.installed)().filter(|_| !update).map_or_else(|| install(p, &Sites::default(), &at, &send), Ok);
    let _ = fs::remove_dir_all(&at);
    send(match r {
        Ok((exe, version)) => Event::Here(exe, version),
        Err(e) => {
            note!(Error, p.program.area, "it was not installed"; error = e);
            Event::Failed(e)
        }
    });
}

fn install(p: &Setup, sites: &Sites, at: &Path, send: &impl Fn(Event) -> bool) -> Result<(PathBuf, String), String> {
    let (setup, version) = download(p, sites, at, send)?;
    send(Event::Installing);
    let r = run(p, &setup).and_then(|(exe, have)| {
        // An update that did nothing leaves the old one.
        if newer(&version, &have) { Err(t!("The old version is still there.")) } else { Ok((exe, have)) }
    });
    note!(Info, p.program.area, "its installer has finished"; installed = r.is_ok(), version = version);
    r
}

/// The newest installer, if it is the one that was published, and its version.
fn download(p: &Setup, sites: &Sites, at: &Path, send: &impl Fn(Event) -> bool) -> Result<(PathBuf, String), String> {
    let (release, sum) = newest(&p.program, sites)?;
    let file = get::download(&p.program, &release, get::in_hundred(|n| _ = send(Event::Loading(n))))?;
    if base64::engine::general_purpose::STANDARD.encode(Sha512::digest(&file)) != sum {
        note!(Error, p.program.area, "the download is not the file that was published"; version = release.tag, bytes = file.len());
        return Err(t!("The download is damaged."));
    }
    fs::create_dir_all(at).map_err(|e| e.to_string())?;
    let setup = at.join((p.program.file)(&release.tag));
    fs::write(&setup, file).map_err(|e| e.to_string())?;
    Ok((setup, release.tag))
}

/// The newest version and its checksum, from the list that these programs use themselves to look for updates.
fn newest(p: &Program, sites: &Sites) -> Result<(Release, String), String> {
    let all = format!("{}/{}/releases", sites.web, p.repo);
    let mut r = crate::art::agent(20).get(format!("{all}/latest/download/latest.yml")).call().map_err(|e| e.to_string())?;
    let yml = r.body_mut().with_config().limit(1 << 20).read_to_string().map_err(|e| e.to_string())?;
    let (version, size, sum) = described(p, &yml).ok_or("its page does not say which file is the newest")?;
    Ok((Release { url: format!("{all}/download/v{version}/{}", (p.file)(&version)), tag: version, size, sum: None }, sum))
}

/// The version, its size and its checksum in electron-builder's `latest.yml`. Nothing if its file is not called what
/// it always was.
fn described(p: &Program, yml: &str) -> Option<(String, Option<u64>, String)> {
    let line = |k: &str| yml.lines().find_map(|l| l.strip_prefix(k)).map(|v| v.trim().trim_matches(['\'', '"']).to_string());
    let version = line("version: ").filter(|v| get::plain(v))?;
    let sum = line("sha512: ").filter(|s| s.len() == 88)?;
    (line("path: ")? == (p.file)(&version)).then_some(())?;
    Some((version, line("    size: ").and_then(|s| s.parse().ok()), sum))
}

/// Without its questions, which need a mouse.
#[cfg(windows)]
fn run(p: &Setup, setup: &Path) -> Result<(PathBuf, String), String> {
    let before = (p.installed)();
    if let Some((exe, _)) = &before {
        // The installer would close it.
        let name = exe.file_name().unwrap_or_default();
        if crate::recall::open().iter().any(|w| Path::new(&w.program).file_name().is_some_and(|n| n.eq_ignore_ascii_case(name))) {
            return Err(t!("It is open. Close it first."));
        }
    }
    // A new one is for this user only, which needs no administrator. One for everybody stays that way.
    let mine = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let shared = before.is_some_and(|(exe, _)| mine.is_none_or(|m| !exe.starts_with(m)));
    let mut c = std::process::Command::new(setup);
    c.arg("/S");
    if !shared {
        c.arg("/currentuser");
    }
    let s = c.status().map_err(|e| e.to_string())?;
    (p.installed)().filter(|_| s.success()).ok_or_else(|| t!("Its installer stopped ({}).", s))
}

#[cfg(not(windows))]
fn run(_: &Setup, _: &Path) -> Result<(PathBuf, String), String> {
    Err("only Windows can do this".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{liner::LINER, tube::TUBE};
    use std::{io::{Read, Write}, sync::Mutex};

    #[test]
    fn an_odd_description_is_refused() {
        let sum = "k".repeat(88);
        let yml = format!("version: 2.3.0\nfiles:\n  - url: Liner-Setup-2.3.0.exe\n    sha512: inner\n    size: 164143342\npath: Liner-Setup-2.3.0.exe\nsha512: {sum}\nreleaseDate: 'x'\n");
        let described = |yml: &str| super::described(&LINER.program, yml);
        assert_eq!(described(&yml), Some(("2.3.0".into(), Some(164_143_342), sum.clone())));
        for (a, b) in [("version: 2.3.0", "version: ../2"), ("path: Liner-Setup-2.3.0.exe", "path: ../x.exe"), ("path: Liner-Setup-2.3.0.exe", "path: Other.exe"), (sum.as_str(), "short")] {
            assert_eq!(described(&yml.replace(a, b)), None, "{b}");
        }
        // The file of VacuumTube has no version in its name.
        let yml = format!("version: 2.1.1\npath: VacuumTube-Setup.exe\nsha512: {sum}\n");
        assert_eq!(super::described(&TUBE.program, &yml), Some(("2.1.1".into(), None, sum)));
        assert_eq!(described(&yml), None);
    }

    #[test]
    fn a_damaged_download_is_not_kept() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let web = format!("http://{}", l.local_addr().unwrap());
        let sum = base64::engine::general_purpose::STANDARD.encode(Sha512::digest(b"program"));
        std::thread::spawn(move || {
            for (i, c) in l.incoming().flatten().enumerate() {
                let mut b = [0; 2048];
                let n = (&c).read(&mut b).unwrap();
                let ask = String::from_utf8_lossy(&b[..n]).into_owned();
                let body = if ask.starts_with("GET /tryliner/desktop/releases/latest/download/latest.yml ") {
                    format!("version: 1.2.3\n    size: 7\npath: Liner-Setup-1.2.3.exe\nsha512: {sum}\n")
                } else {
                    assert!(ask.starts_with("GET /tryliner/desktop/releases/download/v1.2.3/Liner-Setup-1.2.3.exe "), "{ask}");
                    if i < 2 { "program".into() } else { "progrxm".into() }
                };
                write!(&c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            }
        });
        let at = std::env::temp_dir().join(format!("rx360-setup-{}", std::process::id()));
        let sites = Sites { api: String::new(), web };
        let seen = Mutex::new(vec![]);
        let send = |e: Event| {
            seen.lock().unwrap().push(e);
            true
        };
        let (setup, version) = download(&LINER, &sites, &at, &send).unwrap();
        assert_eq!(version, "1.2.3");
        assert_eq!((setup.file_name().unwrap().to_str().unwrap(), fs::read(&setup).unwrap()), ("Liner-Setup-1.2.3.exe", b"program".to_vec()));
        assert_eq!(seen.lock().unwrap().last(), Some(&Event::Loading(100)));
        fs::remove_dir_all(&at).unwrap();
        assert!(download(&LINER, &sites, &at, &send).is_err());
        assert!(!at.exists(), "nothing of it is there to be run");
    }

    #[test]
    #[ignore = "needs the network"]
    fn the_real_ones_can_be_got() {
        for p in [&LINER, &TUBE] {
            let at = std::env::temp_dir().join(format!("rx360-setup-{}-{}", p.program.area, std::process::id()));
            let (setup, version) = download(p, &Sites::default(), &at, &|_| true).unwrap();
            println!("{} {version} {}", setup.display(), fs::metadata(&setup).unwrap().len());
            fs::remove_dir_all(at).unwrap();
        }
    }
}
