//! YouTube, through VacuumTube (https://github.com/shy1132/VacuumTube, MIT licence): finding it on
//! this PC, and noticing when there is a newer one. It is installed and updated only after a yes.
use crate::{
    emu::get::Program,
    lists::{Answer, Question},
    setup::{self, CAN_INSTALL, Setup, Stage},
    state::{Effect, State, TileAction, What, YOUTUBE},
    t,
};
use std::path::PathBuf;

const NAME: &str = "YouTube";
pub const TUBE: Setup = Setup {
    program: Program { name: "VacuumTube", repo: "shy1132/VacuumTube", area: "youtube", file: |_| "VacuumTube-Setup.exe".into(), newest: "latest" },
    installed,
};
const RELEASES: &str = "https://github.com/shy1132/VacuumTube/releases";

#[derive(Clone, Default)]
pub struct Tube {
    /// The program and its version.
    pub installed: Option<(PathBuf, String)>,
    pub latest: Option<String>,
    /// The tile was pressed, and this PC is being searched for it.
    pressed: bool,
    /// The user went to its page, so there may be another version here by now.
    changed: bool,
    /// How far it is, if it is being got.
    pub stage: Stage,
}

#[derive(Debug)]
pub enum Event {
    Installed(Option<(PathBuf, String)>),
    Latest(String),
    Setup(setup::Event),
}

pub(crate) fn newer(a: &str, b: &str) -> bool {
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
        // Elsewhere there is the website.
        if !CAN_INSTALL && self.tube.installed.is_none() {
            return self.youtube_site(now);
        }
        if let Some(s) = self.tube.stage.says(NAME) {
            return self.say(s, now);
        }
        // It may have been installed since the last time.
        let Some((_, have)) = self.tube.installed.as_ref().filter(|_| !self.tube.changed) else {
            if !std::mem::replace(&mut self.tube.pressed, true) {
                self.fx.push(Effect::TubeLook);
            }
            return;
        };
        match self.tube.update().filter(|n| *n != self.settings.tube_skip) {
            Some(n) => {
                self.question = Some(Question {
                    title: t!("Update YouTube?"),
                    text: t!("VacuumTube {} is available. You have {}. RX360 can install it for you, but is not signed, so Microsoft Defender may show an alert or block it.", n, have),
                    answers: vec![("Open without updating", Answer::OpenYoutube), ("Install it for me", Answer::GetTube), ("Open the download page", Answer::TubePage), ("Skip this version", Answer::SkipUpdate)],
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
        self.fx.push(Effect::Open { target: exe.to_string_lossy().into_owned(), args: args.into(), what: What::App });
        self.begin("YouTube", YOUTUBE, true, now);
    }

    pub(crate) fn youtube_site(&mut self, now: f64) {
        self.remember(YOUTUBE);
        self.fx.push(Effect::Open { target: "https://www.youtube.com".into(), args: String::new(), what: What::Site });
        self.begin("YouTube", YOUTUBE, true, now);
    }

    pub(crate) fn ask_youtube(&mut self, now: f64) {
        self.question = Some(Question {
            title: t!("Get YouTube?"),
            text: t!("YouTube here needs VacuumTube, which is free and about 240 MB. RX360 can install it for you, but is not signed, so Microsoft Defender may show an alert or block it."),
            answers: vec![("Install it for me", Answer::GetTube), ("Open the download page", Answer::TubePage), ("Use the YouTube website", Answer::TubeSite), ("Not now", Answer::Nothing)],
            sel: 0,
            opened: now,
        });
    }

    /// Get it or the newer one, and install it.
    pub(crate) fn get_youtube(&mut self, now: f64) {
        if self.tube.stage != Stage::Idle {
            return;
        }
        // Its installer would close it.
        if self.open_as(YOUTUBE).is_some_and(|o| !o.windows.is_empty()) {
            return self.say(t!("{} was not installed: {}", NAME, t!("It is open. Close it first.")), now);
        }
        self.tube.stage = Stage::Loading(0);
        self.fx.push(Effect::GetTube { update: self.tube.installed.is_some() });
        // Its tile says so itself.
        if !self.still_on(&TileAction::Youtube, true) {
            self.say(self.tube.stage.says(NAME).unwrap_or_default(), now);
        }
    }

    /// If it has just been installed, it opens, if its tile is still what the user is looking at.
    pub fn tube_ready(&mut self, in_front: bool, now: f64) {
        if self.tube.stage != Stage::Here {
            return;
        }
        self.tube.stage = Stage::Idle;
        if self.still_on(&TileAction::Youtube, in_front) { self.open_youtube(now) } else { self.say(t!("{} is ready", NAME), now) }
    }

    /// VacuumTube's own page, in the browser.
    pub(crate) fn youtube_page(&mut self, now: f64) {
        self.fx.push(Effect::Open { target: format!("{RELEASES}/latest"), args: String::new(), what: What::Link });
        self.tube.changed = true;
        self.say("Press YouTube again after installing", now);
    }

    pub fn tube_event(&mut self, e: Event, now: f64) {
        match e {
            Event::Latest(v) => self.tube.latest = Some(v),
            Event::Setup(setup::Event::Loading(p)) => self.tube.stage = Stage::Loading(p),
            Event::Setup(setup::Event::Installing) => self.tube.stage = Stage::Installing,
            Event::Setup(setup::Event::Here(exe, version)) => (self.tube.stage, self.tube.installed, self.tube.changed) = (Stage::Here, Some((exe, version)), false),
            Event::Setup(setup::Event::Failed(why)) => {
                self.tube.stage = Stage::Idle;
                self.say(t!("{} was not installed: {}", NAME, why), now);
            }
            Event::Installed(v) => {
                (self.tube.installed, self.tube.changed) = (v, false);
                if !std::mem::take(&mut self.tube.pressed) {
                    return;
                }
                if self.tube.installed.is_some() {
                    return self.open_youtube(now);
                }
                self.ask_youtube(now);
            }
        }
    }
}

/// The version in electron-builder's `latest.yml`.
fn version(yml: &str) -> Option<String> {
    let v = yml.lines().find_map(|l| l.strip_prefix("version: "))?.trim().trim_matches(['\'', '"']);
    (!v.is_empty() && v.len() < 40 && v.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))).then(|| v.into())
}

/// Look on this PC, then ask GitHub whether there is a newer one. `send` returns false to stop.
pub fn check(send: impl Fn(Event) -> bool) {
    let here = CAN_INSTALL.then(installed).flatten();
    let any = here.is_some();
    if send(Event::Installed(here))
        && any
        && let Ok(mut r) = crate::art::agent(20).get(format!("{RELEASES}/latest/download/latest.yml")).call()
        && let Some(v) = r.body_mut().read_to_string().ok().and_then(|y| version(&y))
    {
        send(Event::Latest(v));
    }
}

pub fn installed() -> Option<(PathBuf, String)> {
    listed(|n| n.starts_with("VacuumTube"))
}

/// A program among those that can be uninstalled, by its name there: its file and its version.
#[cfg(windows)]
pub(crate) fn listed(ours: impl Fn(&str) -> bool) -> Option<(PathBuf, String)> {
    use windows_registry::{CURRENT_USER, LOCAL_MACHINE};
    const LIST: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
    for root in [CURRENT_USER, LOCAL_MACHINE] {
        let Ok(list) = root.open(LIST) else { continue };
        for name in list.keys().into_iter().flatten() {
            let Ok(k) = list.open(&name) else { continue };
            if !k.get_string("DisplayName").is_ok_and(|n| ours(&n)) {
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
pub(crate) fn listed(_: impl Fn(&str) -> bool) -> Option<(PathBuf, String)> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Action, Layout, Settings, Wake};

    #[test]
    fn versions_compare_as_numbers() {
        assert!(newer("2.10.0", "2.9.9") && newer("2.1.1", "2.1") && newer("3.0.0", ""));
        assert!(!newer("2.1.1", "2.1.1") && !newer("2.1.1", "2.2.0"));
    }

    #[test]
    fn an_odd_version_is_refused() {
        assert_eq!(version("version: 2.1.1\nfiles:\n  - url: X.exe\n").as_deref(), Some("2.1.1"));
        assert_eq!(version("version: ../2\n"), None);
        assert_eq!(version("path: X.exe\n"), None);
    }

    #[test]
    fn it_is_got_after_a_yes_and_opens() {
        let mut s = State::new(Layout::built_in(), Settings::default(), 0.0);
        s.take_effects();
        s.youtube(1.0);
        s.youtube(1.1);
        assert_eq!(s.take_effects().iter().filter(|e| **e == Effect::TubeLook).count(), 1, "looked for once");
        s.tube_event(Event::Installed(None), 1.2);
        assert!(s.question.is_some() && !s.take_effects().iter().any(|e| matches!(e, Effect::GetTube { .. })), "asked first");
        s.input(Action::Activate, 2.0);
        assert!(s.take_effects().contains(&Effect::GetTube { update: false }));
        s.tube_event(Event::Setup(setup::Event::Loading(40)), 3.0);
        assert_eq!(s.tube.stage.says(NAME).as_deref(), Some("Getting YouTube, 40%"));
        s.youtube(3.5);
        assert!(s.question.is_none() && s.take_effects().is_empty(), "one at a time");
        s.tube_event(Event::Setup(setup::Event::Failed("no".into())), 4.0);
        // Its page is another way.
        s.youtube(5.0);
        s.tube_event(Event::Installed(None), 5.1);
        s.question_select(1);
        s.input(Action::Activate, 6.0);
        assert!(s.take_effects().iter().any(|e| matches!(e, Effect::Open { target, .. } if target.starts_with("https://github.com/shy1132/VacuumTube/"))));
        // It opens if the user waits for it on its tile.
        let opens = |s: &mut State| s.take_effects().iter().any(|e| matches!(e, Effect::Open { target, .. } if target.ends_with("VacuumTube.exe")));
        let here = || Event::Setup(setup::Event::Here("/v/VacuumTube.exe".into(), "2.1.1".into()));
        s.tube_event(here(), 7.0);
        s.tube_ready(true, 7.0);
        assert!(!opens(&mut s) && s.tube.stage == Stage::Idle, "the user is on Home");
        s.go_tab(s.layout.tabs.iter().position(|t| t.key == "media").unwrap(), 7.1);
        s.tube_event(here(), 7.2);
        s.tube_ready(false, 7.2);
        assert!(!opens(&mut s), "another program is in front");
        s.tube_event(here(), 7.3);
        s.tube_ready(true, 7.3);
        assert!(opens(&mut s));
        s.tube_ready(true, 7.4);
        assert!(!opens(&mut s), "once");
        s.live = Default::default();
        // Installed by the user in the meantime.
        s.youtube(9.0);
        s.tube_event(Event::Installed(Some(("/v/VacuumTube.exe".into(), "2.1.1".into()))), 9.1);
        assert!(s.question.is_none() && opens(&mut s));
        // It was uninstalled while RX360 was open.
        s.launch_gone(9.2);
        assert!(s.launched().is_none() && s.question.is_some() && s.tube.installed.is_none());
        s.input(Action::Activate, 9.8);
        assert!(s.take_effects().contains(&Effect::GetTube { update: false }), "it can be got again");
        s.tube_event(Event::Setup(setup::Event::Failed("no".into())), 9.9);
        // Found while nobody asked.
        s.tube_event(Event::Installed(None), 10.0);
        assert!(s.question.is_none());
    }

    #[test]
    fn an_update_is_offered_but_never_forced() {
        let mut s = State::new(Layout::built_in(), Settings::default(), 0.0);
        let have = |v: &str| Event::Installed(Some(("/v/VacuumTube.exe".into(), v.into())));
        s.tube_event(have("2.1.0"), 1.0);
        s.tube_event(Event::Latest("2.1.1".into()), 1.0);
        s.take_effects();
        let opens = |s: &mut State| {
            s.live.starting = None;
            s.take_effects().iter().any(|e| matches!(e, Effect::Open { target, .. } if target.ends_with("VacuumTube.exe")))
        };
        s.youtube(2.0);
        assert!(s.question.is_some() && !opens(&mut s));
        s.input(crate::state::Action::Activate, 3.0);
        assert!(opens(&mut s), "the first answer opens it as it is");
        s.youtube(4.0);
        s.question_select(3);
        s.input(crate::state::Action::Activate, 5.0);
        assert!(opens(&mut s) && s.settings.tube_skip == "2.1.1");
        s.youtube(6.0);
        assert!(s.question.is_none() && opens(&mut s), "not asked again about that version");
        s.tube_event(Event::Latest("2.2.0".into()), 7.0);
        s.youtube(8.0);
        s.question_select(1);
        // Its installer would close it, and that is up to the user.
        s.set_open(vec![crate::play::Open { title: NAME.into(), target: Some(YOUTUBE.into()), app: true, windows: vec![3], ..Default::default() }], None, true, 8.5);
        s.input(crate::state::Action::Activate, 9.0);
        assert!(!s.take_effects().contains(&Effect::GetTube { update: true }) && s.tube.stage == Stage::Idle);
        s.set_open(vec![], None, true, 9.5);
        s.youtube(10.0);
        s.question_select(1);
        s.input(crate::state::Action::Activate, 11.0);
        assert!(s.take_effects().contains(&Effect::GetTube { update: true }));
        s.tube_event(Event::Setup(setup::Event::Here("/v/VacuumTube.exe".into(), "2.2.0".into())), 12.0);
        s.tube_ready(true, 12.0);
        s.youtube(13.0);
        assert!(s.question.is_none() && opens(&mut s), "it is the newest one now");
        s.tick(100.0);
        assert_eq!(s.wake(100.0), Wake::Never);
    }
}
