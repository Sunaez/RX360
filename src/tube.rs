//! YouTube, through VacuumTube (https://github.com/shy1132/VacuumTube, MIT licence): finding it,
//! installing it from its own releases, and noticing when there is a newer one.
use crate::{
    lists::{Answer, Question},
    state::{Effect, State, YOUTUBE},
};
use base64::Engine;
use sha2::{Digest, Sha512};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

/// Elsewhere the YouTube tile opens the website.
pub const CAN_INSTALL: bool = cfg!(windows);
const RELEASES: &str = "https://github.com/shy1132/VacuumTube/releases";

#[derive(Default)]
pub struct Tube {
    /// The program and its version.
    pub installed: Option<(PathBuf, String)>,
    pub latest: Option<String>,
    pub job: Option<Job>,
    /// False until this PC has been searched for it.
    known: bool,
}

/// An installation on its way.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Job {
    pub got: u64,
    pub total: u64,
    /// The download is complete, and its installer is running.
    pub installing: bool,
}

impl Job {
    pub fn part(&self) -> f64 {
        if self.total == 0 { 0.0 } else { (self.got as f64 / self.total as f64).min(1.0) }
    }
    pub fn text(&self) -> String {
        if self.installing { "Installing".into() } else { format!("YouTube {:.0}%", self.part() * 100.0) }
    }
}

#[derive(Debug)]
pub enum Event {
    Installed(Option<(PathBuf, String)>),
    Latest(String),
    Progress(u64, u64),
    Installing,
    Done((PathBuf, String)),
    Failed(&'static str),
}

fn newer(a: &str, b: &str) -> bool {
    let n = |v: &str| v.split(['.', '-']).map(|p| p.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>();
    n(a) > n(b)
}

impl Tube {
    /// The newer version, if there is one.
    pub fn update(&self) -> Option<&str> {
        let (_, have) = self.installed.as_ref()?;
        self.latest.as_deref().filter(|l| newer(l, have))
    }
}

impl State {
    /// The YouTube tile was pressed.
    pub(crate) fn youtube(&mut self, now: f64) {
        if !CAN_INSTALL && self.tube.installed.is_none() {
            self.remember(YOUTUBE);
            return self.fx.push(Effect::Open { target: "https://www.youtube.com".into(), args: String::new(), game: false });
        }
        if let Some(j) = &self.tube.job {
            let t = format!("{} YouTube. It opens from here when it is ready", if j.installing { "Installing" } else { "Still downloading" });
            return self.say(t, now);
        }
        if !self.tube.known {
            return self.say("Still looking for YouTube on this PC", now);
        }
        let Some((_, have)) = &self.tube.installed else { return self.install_youtube(now) };
        match self.tube.update().filter(|n| *n != self.settings.tube_skip) {
            Some(n) => {
                self.question = Some(Question {
                    title: "Update YouTube?".into(),
                    text: format!("VacuumTube {n} is available. You have {have}. Updating downloads about 230 MB."),
                    answers: vec![("Open without updating", Answer::OpenYoutube), ("Update now", Answer::Update), ("Skip this version", Answer::SkipUpdate)],
                    sel: 0,
                    opened: now,
                })
            }
            None => self.open_youtube(now),
        }
    }

    pub(crate) fn open_youtube(&mut self, now: f64) {
        let Some((exe, _)) = self.tube.installed.clone() else { return };
        self.remember(YOUTUBE);
        let args = if self.settings.fullscreen { "--fullscreen" } else { "" };
        self.fx.push(Effect::Open { target: exe.to_string_lossy().into_owned(), args: args.into(), game: true });
        self.say("Starting YouTube", now);
    }

    pub(crate) fn install_youtube(&mut self, now: f64) {
        if self.tube.job.is_none() {
            self.tube.job = Some(Job::default());
            self.say("Getting YouTube, about 230 MB", now);
            self.fx.push(Effect::TubeInstall);
        }
    }

    pub fn tube_event(&mut self, e: Event, now: f64) {
        match e {
            Event::Installed(v) => (self.tube.installed, self.tube.known) = (v, true),
            Event::Latest(v) => self.tube.latest = Some(v),
            Event::Progress(got, total) => self.tube.job = Some(Job { got, total, installing: false }),
            Event::Installing => self.tube.job = Some(Job { got: 1, total: 1, installing: true }),
            Event::Done((exe, version)) => {
                self.say(format!("YouTube is ready, with VacuumTube {version}"), now);
                (self.tube.installed, self.tube.job) = (Some((exe, version)), None);
            }
            Event::Failed(why) => {
                self.tube.job = None;
                self.say(why, now);
            }
        }
    }
}

struct Release {
    version: String,
    file: String,
    sha512: String,
}

/// The few lines wanted from electron-builder's `latest.yml`.
fn release(yml: &str) -> Option<Release> {
    let line = |k: &str| yml.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix(": ")).map(|v| v.trim().trim_matches(['\'', '"']).to_string());
    // These end up in an address and a file name.
    let plain = |s: &String| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
    Some(Release { version: line("version").filter(plain)?, file: line("path").filter(plain)?, sha512: line("sha512")? })
}

fn latest(base: &str) -> Option<Release> {
    let mut r = crate::art::agent(20).get(format!("{base}/latest/download/latest.yml")).call().ok()?;
    release(&r.body_mut().read_to_string().ok()?)
}

/// Look on this PC, then online. `send` returns false to stop.
pub fn check(send: impl Fn(Event) -> bool) {
    if CAN_INSTALL
        && send(Event::Installed(installed()))
        && let Some(r) = latest(RELEASES)
    {
        send(Event::Latest(r.version));
    }
}

/// Download the newest version, make sure it arrived whole, and run its installer without questions.
pub fn install(dir: &Path, send: impl Fn(Event) -> bool) {
    let setup = dir.join("VacuumTube-Setup.exe");
    let done = download(RELEASES, &setup, &send).and_then(|_| {
        send(Event::Installing);
        run(&setup)
    });
    let _ = fs::remove_file(&setup);
    send(done.map_or_else(Event::Failed, Event::Done));
}

fn download(base: &str, to: &Path, send: &impl Fn(Event) -> bool) -> Result<(), &'static str> {
    const OFFLINE: &str = "YouTube could not be downloaded. Check the connection and try again";
    const FULL: &str = "YouTube could not be saved. Is the disk full?";
    let r = latest(base).ok_or(OFFLINE)?;
    let mut http = crate::art::agent(3600).get(format!("{base}/download/v{}/{}", r.version, r.file)).call().map_err(|_| OFFLINE)?;
    let total = http.body().content_length().unwrap_or(0);
    let mut from = http.body_mut().with_config().limit(1 << 30).reader();
    let mut file = fs::File::create(to).map_err(|_| FULL)?;
    let (mut hash, mut buf, mut got, mut told) = (Sha512::new(), vec![0; 1 << 16], 0, 0);
    loop {
        let n = from.read(&mut buf).map_err(|_| OFFLINE)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|_| FULL)?;
        got += n as u64;
        if (got - told) * 200 > total {
            told = got;
            if !send(Event::Progress(got, total)) {
                return Err("Stopped");
            }
        }
    }
    if base64::engine::general_purpose::STANDARD.encode(hash.finalize()) != r.sha512 {
        return Err("The YouTube download was damaged. Try again");
    }
    Ok(())
}

#[cfg(windows)]
fn run(setup: &Path) -> Result<(PathBuf, String), &'static str> {
    // An existing copy for every user of the PC stays that way; a new one is for this user only,
    // which needs no administrator.
    let mine = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let shared = installed().is_some_and(|(p, _)| mine.is_none_or(|m| !p.starts_with(m)));
    let mut c = std::process::Command::new(setup);
    c.arg("/S");
    if !shared {
        c.arg("/currentuser");
    }
    let ok = c.status().is_ok_and(|s| s.success());
    installed().filter(|_| ok).ok_or("The YouTube installer did not finish")
}

#[cfg(not(windows))]
fn run(_: &Path) -> Result<(PathBuf, String), &'static str> {
    Err("YouTube can only be installed on Windows")
}

#[cfg(windows)]
pub fn installed() -> Option<(PathBuf, String)> {
    use windows_registry::{CURRENT_USER, LOCAL_MACHINE};
    const LIST: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
    for root in [CURRENT_USER, LOCAL_MACHINE] {
        let Ok(list) = root.open(LIST) else { continue };
        for name in list.keys().into_iter().flatten() {
            let Ok(k) = list.open(&name) else { continue };
            if !k.get_string("DisplayName").is_ok_and(|n| n.starts_with("VacuumTube")) {
                continue;
            }
            // "C:\...\VacuumTube.exe,0"
            let icon = k.get_string("DisplayIcon").unwrap_or_default();
            let exe = PathBuf::from(icon.rsplit_once(',').map_or(&*icon, |i| i.0).trim_matches('"'));
            if exe.is_file() {
                return Some((exe, k.get_string("DisplayVersion").unwrap_or_default()));
            }
        }
    }
    None
}

#[cfg(not(windows))]
pub fn installed() -> Option<(PathBuf, String)> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Layout, Settings, Wake};
    use std::sync::Mutex;

    #[test]
    fn versions_compare_as_numbers() {
        assert!(newer("2.10.0", "2.9.9") && newer("2.1.1", "2.1") && newer("3.0.0", ""));
        assert!(!newer("2.1.1", "2.1.1") && !newer("2.1.1", "2.2.0"));
    }

    #[test]
    fn a_release_with_odd_names_is_refused() {
        let yml = "version: 2.1.1\nfiles:\n  - url: X.exe\n    sha512: inner\npath: X.exe\nsha512: outer==\n";
        let r = release(yml).unwrap();
        assert_eq!((&*r.version, &*r.file, &*r.sha512), ("2.1.1", "X.exe", "outer=="));
        assert!(release(&yml.replace("path: X.exe", "path: ../X.exe")).is_none());
    }

    #[test]
    fn an_update_is_offered_but_never_forced() {
        let mut s = State::new(Layout::built_in(), Settings::default(), 0.0);
        let have = |v: &str| Event::Installed(Some(("/v/VacuumTube.exe".into(), v.into())));
        s.tube_event(have("2.1.0"), 1.0);
        s.tube_event(Event::Latest("2.1.1".into()), 1.0);
        s.take_effects();
        let opens = |s: &mut State| s.take_effects().iter().any(|e| matches!(e, Effect::Open { target, .. } if target.ends_with("VacuumTube.exe")));
        s.youtube(2.0);
        assert!(s.question.is_some() && !opens(&mut s));
        s.input(crate::state::Action::Activate, 3.0);
        assert!(opens(&mut s), "the first answer opens it as it is");
        s.youtube(4.0);
        s.question_select(2);
        s.input(crate::state::Action::Activate, 5.0);
        assert!(opens(&mut s) && s.settings.tube_skip == "2.1.1");
        s.youtube(6.0);
        assert!(s.question.is_none() && opens(&mut s), "not asked again about that version");
        s.tube_event(Event::Latest("2.2.0".into()), 7.0);
        s.youtube(8.0);
        s.question_select(1);
        s.input(crate::state::Action::Activate, 9.0);
        assert!(s.take_effects().contains(&Effect::TubeInstall) && s.tube.job.is_some());
        s.youtube(10.0);
        assert!(!s.take_effects().contains(&Effect::TubeInstall), "one download at a time");
        s.tube_event(Event::Failed("no"), 11.0);
        assert!(s.tube.job.is_none());
        s.tick(100.0);
        assert_eq!(s.wake(100.0), Wake::Never);
    }

    #[test]
    fn a_damaged_download_is_not_run() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let good = base64::engine::general_purpose::STANDARD.encode(Sha512::digest(b"program"));
        std::thread::spawn(move || {
            for (i, c) in l.incoming().flatten().enumerate() {
                let mut b = [0; 2048];
                let n = (&c).read(&mut b).unwrap();
                let ask = String::from_utf8_lossy(&b[..n]).into_owned();
                let body = if ask.contains("latest.yml") {
                    format!("version: 1.2.3\npath: S.exe\nsha512: {good}\n")
                } else {
                    assert!(ask.starts_with("GET /download/v1.2.3/S.exe "));
                    if i < 2 { "program".into() } else { "progrxm".into() }
                };
                write!(&c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            }
        });
        let to = std::env::temp_dir().join(format!("rx360-tube-{}", std::process::id()));
        let seen = Mutex::new(vec![]);
        let send = |e: Event| {
            seen.lock().unwrap().push(format!("{e:?}"));
            true
        };
        assert_eq!(download(&base, &to, &send), Ok(()));
        assert_eq!(fs::read(&to).unwrap(), b"program");
        assert_eq!(*seen.lock().unwrap(), ["Progress(7, 7)"]);
        assert!(download(&base, &to, &send).unwrap_err().contains("damaged"));
        fs::remove_file(to).unwrap();
    }
}
