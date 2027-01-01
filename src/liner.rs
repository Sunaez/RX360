//! Liner (https://github.com/tryliner/desktop), a music player by other people. Once the user says yes, it is got
//! from its own releases on GitHub, checked against the checksum there, and installed. From then on it is an app like
//! any other on this PC, and keeps itself up to date.
use crate::{
    emu::get::{self, Program, Release, Sites},
    library::{Game, Source},
    lists::{Answer, Question},
    note,
    state::{Effect, Ref, State, TileAction, What},
    t,
};
use base64::Engine;
use sha2::{Digest, Sha512};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const NAME: &str = "Liner";
/// Elsewhere the tile leads to its page.
pub const CAN_INSTALL: bool = cfg!(any(windows, test));
const LINER: Program = Program { name: NAME, repo: "tryliner/desktop", area: "liner", file: |v| format!("Liner-Setup-{v}.exe"), newest: "latest" };
/// What is running is in here, so that nothing is left behind.
const FOLDER: &str = "liner";

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Idle,
    /// How much of it is here, in hundredths.
    Loading(u8),
    Installing,
    /// It is installed, and about to be among the apps.
    Here,
}

#[derive(Clone, Default)]
pub struct Liner {
    pub stage: Stage,
    /// Its program, until Windows lists it among the apps, which may take a moment.
    program: Option<PathBuf>,
}

#[derive(Debug, PartialEq)]
pub enum Event {
    Loading(u8),
    Installing,
    Here(PathBuf),
    Failed(String),
}

impl Liner {
    /// What its tile says instead of its name while it is on its way.
    pub fn says(&self) -> Option<String> {
        match self.stage {
            Stage::Idle => None,
            Stage::Loading(p) => Some(t!("Getting Liner, {}%", p)),
            Stage::Installing | Stage::Here => Some(t!("Installing Liner")),
        }
    }

    /// From nothing to everything.
    pub fn part(&self) -> Option<f64> {
        match self.stage {
            Stage::Idle => None,
            Stage::Loading(p) => Some(f64::from(p) / 100.0),
            Stage::Installing | Stage::Here => Some(1.0),
        }
    }

    /// It among the apps, if Windows does not have it there.
    pub(crate) fn unlisted(&self, apps: &[Game]) -> Option<Game> {
        let p = self.program.as_ref().filter(|_| !apps.iter().any(|a| a.title.eq_ignore_ascii_case(NAME)))?;
        Some(Game { title: NAME.into(), target: p.to_string_lossy().into_owned(), place: Some(p.clone()), source: Source::Desktop, ..Default::default() })
    }
}

impl State {
    /// Windows lists it now, under another name than that of its program. What is remembered of it stays.
    pub(crate) fn liner_listed(&mut self, apps: &[Game]) {
        let Some(to) = apps.iter().find(|a| a.title.eq_ignore_ascii_case(NAME)).map(|a| a.target.clone()) else { return };
        let Some(from) = self.liner.program.take().map(|p| p.to_string_lossy().into_owned()).filter(|f| *f != to) else { return };
        if let Some(at) = self.book.opened.remove(&from) {
            self.book.opened.insert(to.clone(), at);
        }
        self.book.pins.iter_mut().chain(&mut self.book.hidden).filter(|t| **t == from).for_each(|t| t.clone_from(&to));
        self.live.rename(&from, &to);
        self.fx.push(Effect::SaveBook);
    }

    pub(crate) fn liner_app(&self) -> Option<Ref> {
        self.apps.iter().position(|a| a.title.eq_ignore_ascii_case(NAME)).map(|i| Ref { app: true, i })
    }

    /// The tile was pressed.
    pub(crate) fn liner(&mut self, now: f64) {
        if let Some(r) = self.liner_app() {
            return self.launch(r, now);
        }
        if let Some(s) = self.liner.says() {
            return self.say(s, now);
        }
        if self.scanning_apps {
            return self.say("Still looking for apps", now);
        }
        if !CAN_INSTALL {
            return self.liner_page(now);
        }
        self.ask_liner(now);
    }

    pub(crate) fn ask_liner(&mut self, now: f64) {
        self.question = Some(Question {
            title: t!("Get Liner?"),
            text: t!("A free music player by other people, from GitHub. It plays from YouTube Music and needs a Liner account. About 160 MB."),
            answers: vec![("Get Liner", Answer::GetLiner), ("Open the download page", Answer::LinerPage), ("Not now", Answer::Nothing)],
            sel: 0,
            opened: now,
        });
    }

    pub(crate) fn get_liner(&mut self) {
        if self.liner.stage == Stage::Idle {
            self.liner.stage = Stage::Loading(0);
            self.fx.push(Effect::GetLiner);
        }
    }

    pub(crate) fn liner_page(&mut self, now: f64) {
        self.fx.push(Effect::Open { target: format!("https://github.com/{}/releases/latest", LINER.repo), args: String::new(), what: What::Link });
        self.look_for(NAME);
        self.say(t!("Press {} again after installing", NAME), now);
    }

    pub fn liner_event(&mut self, e: Event, now: f64) {
        match e {
            Event::Loading(p) => self.liner.stage = Stage::Loading(p),
            Event::Installing => self.liner.stage = Stage::Installing,
            Event::Here(p) => {
                (self.liner.stage, self.liner.program) = (Stage::Here, Some(p));
                self.look_for(NAME);
                self.fx.push(Effect::FindApps);
            }
            Event::Failed(why) => {
                self.liner.stage = Stage::Idle;
                self.say(t!("Liner was not installed: {}", why), now);
            }
        }
    }

    /// The apps are known again. If that was for Liner, it opens, if its tile is still what the user is looking at.
    pub fn liner_ready(&mut self, in_front: bool, now: f64) {
        if self.liner.stage != Stage::Here {
            return;
        }
        self.liner.stage = Stage::Idle;
        let waiting = in_front
            && !self.away
            && !self.bar
            && self.focused_tile().action == TileAction::Liner
            && self.screens.is_empty()
            && self.guide.is_none()
            && self.question.is_none()
            && self.picker.is_none()
            && self.live.starting.is_none();
        match self.liner_app().filter(|_| waiting) {
            Some(r) => self.launch(r, now),
            None => self.say("Liner is ready", now),
        }
    }
}

/// Get it, and install it. `send` returns false once nobody listens any more.
pub fn get(dir: &Path, send: impl Fn(Event) -> bool) {
    let at = dir.join(FOLDER);
    // It may have been installed in the meantime.
    let r = installed().map_or_else(|| install(&Sites::default(), &at, &send), Ok);
    let _ = fs::remove_dir_all(&at);
    send(match r {
        Ok(p) => Event::Here(p),
        Err(e) => {
            note!(Error, "liner", "it was not installed"; error = e);
            Event::Failed(e)
        }
    });
}

fn install(sites: &Sites, at: &Path, send: &impl Fn(Event) -> bool) -> Result<PathBuf, String> {
    let setup = download(sites, at, send)?;
    send(Event::Installing);
    let r = run(&setup);
    note!(Info, "liner", "its installer has finished"; installed = r.is_ok());
    r
}

/// The newest installer, if it is the one that was published.
fn download(sites: &Sites, at: &Path, send: &impl Fn(Event) -> bool) -> Result<PathBuf, String> {
    let (release, sum) = newest(sites)?;
    let file = get::download(&LINER, &release, get::in_hundred(|p| _ = send(Event::Loading(p))))?;
    if base64::engine::general_purpose::STANDARD.encode(Sha512::digest(&file)) != sum {
        note!(Error, "liner", "the download is not the file that was published"; version = release.tag, bytes = file.len());
        return Err(t!("The download is damaged."));
    }
    fs::create_dir_all(at).map_err(|e| e.to_string())?;
    let setup = at.join((LINER.file)(&release.tag));
    fs::write(&setup, file).map_err(|e| e.to_string())?;
    Ok(setup)
}

/// The newest version and its checksum, from the list that Liner itself uses to look for updates.
fn newest(sites: &Sites) -> Result<(Release, String), String> {
    let all = format!("{}/{}/releases", sites.web, LINER.repo);
    let mut r = crate::art::agent(20).get(format!("{all}/latest/download/latest.yml")).call().map_err(|e| e.to_string())?;
    let yml = r.body_mut().with_config().limit(1 << 20).read_to_string().map_err(|e| e.to_string())?;
    let (version, size, sum) = described(&yml).ok_or("its page does not say which file is the newest")?;
    Ok((Release { url: format!("{all}/download/v{version}/{}", (LINER.file)(&version)), tag: version, size, sum: None }, sum))
}

/// The version, its size and its checksum in electron-builder's `latest.yml`. Nothing if its file is not called what
/// it always was.
fn described(yml: &str) -> Option<(String, Option<u64>, String)> {
    let line = |k: &str| yml.lines().find_map(|l| l.strip_prefix(k)).map(|v| v.trim().trim_matches(['\'', '"']).to_string());
    let version = line("version: ").filter(|v| get::plain(v))?;
    let sum = line("sha512: ").filter(|s| s.len() == 88)?;
    (line("path: ")? == (LINER.file)(&version)).then_some(())?;
    Some((version, line("    size: ").and_then(|s| s.parse().ok()), sum))
}

/// Without its questions, which need a mouse, and for this user only, which needs no administrator.
#[cfg(windows)]
fn run(setup: &Path) -> Result<PathBuf, String> {
    let s = std::process::Command::new(setup).args(["/S", "/currentuser"]).status().map_err(|e| e.to_string())?;
    installed().ok_or_else(|| t!("Its installer stopped ({}).", s))
}

#[cfg(not(windows))]
fn run(_: &Path) -> Result<PathBuf, String> {
    Err("only Windows can do this".into())
}

fn installed() -> Option<PathBuf> {
    // "Liner 2.3.0"
    let ours = |n: &str| n.strip_prefix(NAME).is_some_and(|v| v.is_empty() || v.strip_prefix(' ').is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit())));
    crate::tube::listed(ours).map(|p| p.0).filter(|p| p.file_stem().is_some_and(|s| s.eq_ignore_ascii_case(NAME)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Action, tests::state};
    use std::{io::{Read, Write}, sync::Mutex};

    fn on_tile(s: &mut State) {
        let tab = s.layout.tabs.iter().position(|t| t.key == "music").unwrap();
        s.go_tab(tab, 1.0);
        s.set_focus(s.layout.tabs[tab].tiles.iter().position(|t| t.action == TileAction::Liner).unwrap(), 1.0);
        s.take_effects();
    }

    fn opened(s: &mut State) -> Vec<String> {
        s.take_effects().into_iter().filter_map(|e| if let Effect::Open { target, .. } = e { Some(target) } else { None }).collect()
    }

    #[test]
    fn it_is_got_after_a_yes_and_opens() {
        let mut s = state();
        on_tile(&mut s);
        s.input(Action::Activate, 2.0);
        assert!(s.question.is_none(), "it may be found any moment");
        s.set_apps(vec![]);
        s.input(Action::Activate, 3.0);
        assert!(s.question.is_some() && !s.take_effects().contains(&Effect::GetLiner), "asked first");
        s.input(Action::Activate, 4.0);
        assert!(s.take_effects().contains(&Effect::GetLiner));
        s.liner_event(Event::Loading(40), 5.0);
        assert_eq!(s.liner.says().as_deref(), Some("Getting Liner, 40%"));
        s.input(Action::Activate, 6.0);
        assert!(s.question.is_none() && !s.take_effects().contains(&Effect::GetLiner), "one at a time");
        s.liner_event(Event::Installing, 7.0);
        s.liner_event(Event::Here("/p/Liner.exe".into()), 8.0);
        assert!(s.take_effects().contains(&Effect::FindApps));
        // Windows has it among the apps.
        let listed = Game { title: NAME.into(), target: r"shell:AppsFolder\com.hkamori.liner".into(), source: Source::Desktop, ..Default::default() };
        s.set_apps(vec![listed.clone()]);
        s.liner_ready(true, 9.0);
        assert_eq!(opened(&mut s), [listed.target.clone()]);
        assert_eq!(s.apps.iter().filter(|a| a.title == NAME).count(), 1);
        // From now on it simply opens.
        s.live = Default::default();
        s.input(Action::Activate, 20.0);
        assert_eq!(opened(&mut s), [listed.target]);
        assert_eq!(s.book.large["music"], "music.liner");
    }

    #[test]
    fn it_does_not_get_in_the_way() {
        let ready = |s: &mut State| {
            s.set_apps(vec![]);
            s.take_effects();
            s.liner_event(Event::Here("/p/Liner.exe".into()), 8.0);
            // Windows does not list it, so its program is used.
            s.set_apps(vec![]);
        };
        let mut s = state();
        on_tile(&mut s);
        ready(&mut s);
        s.liner_ready(false, 9.0);
        assert!(opened(&mut s).is_empty(), "another program is in front");
        let mut s = state();
        ready(&mut s);
        s.liner_ready(true, 9.0);
        assert!(opened(&mut s).is_empty(), "the user is somewhere else on the dashboard");
        on_tile(&mut s);
        s.input(Action::Activate, 10.0);
        assert_eq!(opened(&mut s), ["/p/Liner.exe"]);
        // Windows lists it a moment later. What is known of it stays.
        s.book.pins.push("/p/Liner.exe".into());
        s.set_open(vec![crate::play::Open { title: NAME.into(), target: Some("/p/Liner.exe".into()), app: true, windows: vec![4], ..Default::default() }], None, true, 10.5);
        s.used(4);
        assert_eq!(s.looking.as_deref(), Some(NAME));
        let id = r"shell:AppsFolder\com.hkamori.liner";
        s.set_apps(vec![Game { title: NAME.into(), target: id.into(), source: Source::Desktop, ..Default::default() }]);
        assert!(s.looking.is_none() && s.book.pins == [id] && s.item(s.liner_app().unwrap()).last_played > 0);
        assert_eq!(s.apps.iter().filter(|a| a.title == NAME).count(), 1);
        assert_eq!(s.active(), s.liner_app(), "it is still what is in use");
        assert!(s.open_as(id).is_some());
        // Nothing waits for it any more.
        s.live = Default::default();
        s.set_apps(vec![]);
        s.liner_ready(true, 11.0);
        assert!(opened(&mut s).is_empty());
    }

    #[test]
    fn it_can_go_wrong_and_be_tried_again() {
        let mut s = state();
        s.set_apps(vec![]);
        on_tile(&mut s);
        for t in [2.0, 20.0] {
            s.input(Action::Activate, t);
            s.input(Action::Activate, t + 1.0);
            assert!(s.take_effects().contains(&Effect::GetLiner));
            s.liner_event(Event::Failed("no".into()), t + 2.0);
            assert!(s.liner.says().is_none());
        }
        // Its page is another way.
        s.input(Action::Activate, 40.0);
        s.question_select(1);
        s.input(Action::Activate, 41.0);
        assert_eq!(opened(&mut s), ["https://github.com/tryliner/desktop/releases/latest"]);
    }

    #[test]
    fn an_odd_description_is_refused() {
        let sum = "k".repeat(88);
        let yml = format!("version: 2.3.0\nfiles:\n  - url: Liner-Setup-2.3.0.exe\n    sha512: inner\n    size: 164143342\npath: Liner-Setup-2.3.0.exe\nsha512: {sum}\nreleaseDate: 'x'\n");
        assert_eq!(described(&yml), Some(("2.3.0".into(), Some(164_143_342), sum.clone())));
        for (a, b) in [("version: 2.3.0", "version: ../2"), ("path: Liner-Setup-2.3.0.exe", "path: ../x.exe"), ("path: Liner-Setup-2.3.0.exe", "path: Other.exe"), (sum.as_str(), "short")] {
            assert_eq!(described(&yml.replace(a, b)), None, "{b}");
        }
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
        let at = std::env::temp_dir().join(format!("rx360-liner-{}", std::process::id()));
        let sites = Sites { api: String::new(), web };
        let seen = Mutex::new(vec![]);
        let send = |e: Event| {
            seen.lock().unwrap().push(e);
            true
        };
        let setup = download(&sites, &at, &send).unwrap();
        assert_eq!((setup.file_name().unwrap().to_str().unwrap(), fs::read(&setup).unwrap()), ("Liner-Setup-1.2.3.exe", b"program".to_vec()));
        assert_eq!(seen.lock().unwrap().last(), Some(&Event::Loading(100)));
        fs::remove_dir_all(&at).unwrap();
        assert!(download(&sites, &at, &send).is_err());
        assert!(!at.exists(), "nothing of it is there to be run");
    }

    #[test]
    #[ignore = "needs the network"]
    fn the_real_liner_can_be_got() {
        let at = std::env::temp_dir().join(format!("rx360-liner-real-{}", std::process::id()));
        let setup = download(&Sites::default(), &at, &|_| true).unwrap();
        println!("{} {}", setup.display(), fs::metadata(&setup).unwrap().len());
        fs::remove_dir_all(at).unwrap();
    }
}
