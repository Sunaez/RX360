//! New versions of RX360 itself: asking GitHub what the latest release is, and for an installed copy
//! getting its installer, checking it against the release's checksums and running it. Nothing is
//! installed without the user choosing to.
use crate::{
    lists::{Answer, Question},
    state::{Effect, State, What},
    t,
};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub const HERE: &str = env!("CARGO_PKG_VERSION");
const LATEST: &str = "https://api.github.com/repos/Sunaez/RX360/releases/latest";
const RELEASES: &str = "https://github.com/Sunaez/RX360/releases";
const MSI: &str = "RX360.msi";
const SUMS: &str = "SHA256SUMS.txt";
/// Opening the dashboard does not ask GitHub again within this many seconds.
const AGAIN: f64 = 3600.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Unknown,
    Checking,
    UpToDate,
    Newer,
    Downloading,
    /// The installer is here, but it was not a good moment to run it.
    Ready(PathBuf),
    Installing,
    Failed,
}

#[derive(Clone, Default)]
pub struct Update {
    pub stage: Stage,
    /// The newest version there is, if it is newer than this one.
    pub latest: Option<String>,
    /// This copy was put here by the installer, so the installer can replace it.
    pub installed: bool,
    checked: Option<f64>,
    /// The user was already asked about it since this program started.
    asked: bool,
    /// The user asked for this check, and wants to hear how it went.
    by_hand: bool,
}

#[derive(Debug)]
pub enum Event {
    /// The version of the latest release, or nothing if GitHub could not be asked.
    Latest(Option<String>),
    Downloaded(Result<PathBuf, String>),
}

impl State {
    /// Ask GitHub, unless that was done a short while ago.
    pub fn check_for_update(&mut self, by_hand: bool, now: f64) {
        let busy = matches!(self.update.stage, Stage::Checking | Stage::Downloading | Stage::Ready(_))
            // Asking by hand gets out of this again, if the installer was cancelled.
            || !by_hand && self.update.stage == Stage::Installing;
        let lately = self.update.checked.is_some_and(|t| now - t < AGAIN);
        if busy || !by_hand && (!self.settings.check_updates || lately) {
            return;
        }
        (self.update.stage, self.update.by_hand, self.update.checked) = (Stage::Checking, by_hand, Some(now));
        self.fx.push(Effect::UpdateCheck);
    }

    /// Ask about a newer version, if there is one and this is a good moment.
    pub fn offer_update(&mut self, now: f64) {
        let quiet = !self.away
            && self.screens.is_empty()
            && self.guide.is_none()
            && self.question.is_none()
            && self.entry.is_none()
            && self.picker.is_none()
            && self.live.starting.is_none();
        let skipped = self.update.latest.as_deref() == Some(&self.settings.update_skip);
        if quiet && !skipped && !self.update.asked && self.update.stage == Stage::Newer {
            self.ask_update(now);
        }
    }

    fn ask_update(&mut self, now: f64) {
        let Some(new) = self.update.latest.clone() else { return };
        self.update.asked = true;
        let mut answers = vec![("Open the download page", Answer::UpdatePage), ("Later", Answer::Nothing), ("Skip this version", Answer::UpdateSkip)];
        let text = if self.update.installed {
            answers.insert(0, ("Install it for me", Answer::UpdateNow));
            t!("RX360 {} is available. You have {}. RX360 closes while it is installed, and opens again. Microsoft Defender may show an alert or block it, as it is not signed.", new, HERE)
        } else {
            t!("RX360 {} is available. You have {}. This copy was not installed, so get the new one from its download page.", new, HERE)
        };
        self.question = Some(Question {
            title: t!("Update RX360?"),
            text,
            answers,
            sel: 0,
            opened: now,
        });
    }

    /// The row in the settings was chosen.
    pub(crate) fn update_row(&mut self, now: f64) {
        match &self.update.stage {
            Stage::Newer => self.ask_update(now),
            Stage::Ready(p) => {
                let p = p.clone();
                self.install_update(p, now);
            }
            Stage::Downloading => {}
            _ => self.check_for_update(true, now),
        }
    }

    pub(crate) fn download_update(&mut self, now: f64) {
        let Some(new) = self.update.latest.clone() else { return };
        self.update.stage = Stage::Downloading;
        self.say(t!("Downloading RX360 {}", new), now);
        self.fx.push(Effect::UpdateDownload(new));
    }

    pub(crate) fn skip_update(&mut self) {
        self.settings.update_skip = self.update.latest.clone().unwrap_or_default();
        self.fx.push(Effect::SaveSettings);
    }

    /// The release notes, or where to download it, in the browser.
    pub(crate) fn update_page(&mut self) {
        let page = self.update.latest.as_ref().map_or_else(|| format!("{RELEASES}/latest"), |v| format!("{RELEASES}/tag/v{v}"));
        self.fx.push(Effect::Open { target: page, args: String::new(), what: What::Link });
    }

    fn install_update(&mut self, installer: PathBuf, now: f64) {
        self.update.stage = Stage::Installing;
        self.say("Installing. RX360 will close and open again", now);
        self.fx.push(Effect::UpdateInstall(installer));
    }

    /// The installer could not be started.
    pub fn update_failed(&mut self) {
        self.update.stage = Stage::Failed;
    }

    /// `in_front`: the dashboard is what the user is looking at, so it may close and open again.
    pub fn update_event(&mut self, e: Event, in_front: bool, now: f64) {
        match e {
            Event::Latest(None) => {
                self.update.stage = Stage::Failed;
                // It may be asked again at once: perhaps there was no network yet.
                self.update.checked = None;
                if self.update.by_hand {
                    self.say("Could not check for updates", now);
                }
            }
            Event::Latest(Some(v)) => {
                if !crate::tube::newer(&v, HERE) {
                    self.update.stage = Stage::UpToDate;
                    self.update.latest = None;
                    if self.update.by_hand {
                        self.say("RX360 is up to date", now);
                    }
                    return;
                }
                self.update.stage = Stage::Newer;
                self.update.latest = Some(v);
                if self.update.by_hand && self.question.is_none() {
                    self.ask_update(now);
                } else {
                    self.offer_update(now);
                }
            }
            Event::Downloaded(Ok(p)) => {
                if in_front && self.guide.is_none() && self.live.starting.is_none() {
                    self.install_update(p, now);
                } else {
                    self.update.stage = Stage::Ready(p);
                    self.say("The update is ready. Install it from Settings, System", now);
                }
            }
            Event::Downloaded(Err(e)) => {
                self.update.stage = Stage::Newer;
                self.say(t!("The update was not downloaded: {}", e), now);
            }
        }
    }
}

/// The version of a release, from GitHub's description of it. Nothing unless it has the installer
/// and the checksums.
fn release(json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let has = |name: &str| v["assets"].as_array().is_some_and(|a| a.iter().any(|a| a["name"] == name));
    let version = v["tag_name"].as_str()?.strip_prefix('v')?;
    // It becomes part of an address and of a file name.
    let plain = version.len() < 20 && version.split('.').all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    (plain && has(MSI) && has(SUMS)).then(|| version.into())
}

pub fn check() -> Event {
    let latest = || crate::art::agent(20).get(LATEST).header("Accept", "application/vnd.github+json").call().ok()?.body_mut().read_to_string().ok();
    Event::Latest(latest().and_then(|j| release(&j)))
}

/// The checksum of a file, from what `sha256sum` wrote.
fn sum_of<'a>(sums: &'a str, name: &str) -> Option<&'a str> {
    sums.lines().find_map(|l| {
        let (sum, file) = l.split_once(char::is_whitespace)?;
        (file.trim_start().trim_start_matches('*') == name && sum.len() == 64).then_some(sum)
    })
}

fn matches(data: &[u8], sum: &str) -> bool {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect::<String>().eq_ignore_ascii_case(sum)
}

fn fetch(version: &str, name: &str) -> Result<Vec<u8>, String> {
    let url = format!("{RELEASES}/download/v{version}/{name}");
    let mut r = crate::art::agent(600).get(url).call().map_err(|e| e.to_string())?;
    r.body_mut().with_config().limit(200 << 20).read_to_vec().map_err(|e| e.to_string())
}

/// Get the installer of a version into `dir`, and only keep it if it is the one that was published.
pub fn download(dir: &Path, version: &str) -> Event {
    let get = || {
        let sums = String::from_utf8(fetch(version, SUMS)?).map_err(|e| e.to_string())?;
        let sum = sum_of(&sums, MSI).ok_or("no checksum")?;
        let msi = fetch(version, MSI)?;
        if !matches(&msi, sum) {
            return Err("the file is damaged".into());
        }
        clear(dir);
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let at = dir.join(format!("RX360-{version}.msi"));
        std::fs::write(&at, msi).map_err(|e| e.to_string())?;
        Ok(at)
    };
    Event::Downloaded(get())
}

/// Installers of earlier updates are not needed any more.
pub fn clear(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir);
}

/// Whether the program that is running is the one the installer puts there.
pub fn is_installed() -> bool {
    let at = || Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"Programs\RX360\rx360.exe"));
    cfg!(windows) && std::env::current_exe().ok().zip(at()).is_some_and(|(a, b)| a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy()))
}

/// Run a downloaded installer. It shows its progress, closes this program, and opens the new one.
pub fn install(installer: &Path) -> std::io::Result<()> {
    let windows = PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into()));
    let msiexec = windows.join(r"System32\msiexec.exe");
    let args = format!("/i \"{}\" /passive /norestart RELAUNCH=1", installer.display());
    crate::platform::open(&msiexec.to_string_lossy(), &args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{state::tests::state, state::Action};

    fn newer_is_out() -> State {
        let mut s = state();
        s.update.installed = true;
        s.check_for_update(false, 10.0);
        s.take_effects();
        s.update_event(Event::Latest(Some("99.0.0".into())), true, 11.0);
        s
    }

    fn answer(s: &mut State, i: usize) {
        s.question_select(i);
        s.input(Action::Activate, 12.0);
    }

    #[test]
    fn only_a_whole_release_counts() {
        let r = |tag: &str, assets: &[&str]| release(&serde_json::json!({"tag_name": tag, "assets": assets.iter().map(|n| serde_json::json!({"name": n})).collect::<Vec<_>>()}).to_string());
        assert_eq!(r("v0.8.0", &[MSI, SUMS, "rx360.exe"]).as_deref(), Some("0.8.0"));
        assert_eq!(r("v0.8.0", &[MSI]), None, "still being uploaded");
        assert_eq!(r("v../..", &[MSI, SUMS]), None);
        assert_eq!(r("0.8.0", &[MSI, SUMS]), None);
        assert_eq!(release("<html>"), None);
    }

    #[test]
    fn the_installer_has_to_match_its_checksum() {
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let sums = format!("{}  rx360.exe\n{abc}  RX360.msi\n", "0".repeat(64));
        assert_eq!(sum_of(&sums, MSI), Some(abc));
        assert_eq!(sum_of("short  RX360.msi", MSI), None);
        assert!(matches(b"abc", abc) && !matches(b"abd", abc));
    }

    #[test]
    fn one_press_downloads_and_installs() {
        let mut s = newer_is_out();
        assert!(s.question.is_some());
        answer(&mut s, 0);
        assert!(s.take_effects().iter().any(|e| matches!(e, Effect::UpdateDownload(v) if v == "99.0.0")));
        s.update_event(Event::Downloaded(Ok("x.msi".into())), true, 20.0);
        assert!(s.take_effects().iter().any(|e| matches!(e, Effect::UpdateInstall(_))));
    }

    #[test]
    fn it_does_not_install_behind_the_users_back() {
        let mut s = newer_is_out();
        answer(&mut s, 0);
        s.take_effects();
        s.update_event(Event::Downloaded(Ok("x.msi".into())), false, 20.0);
        assert!(!s.take_effects().iter().any(|e| matches!(e, Effect::UpdateInstall(_))));
        s.update_row(21.0);
        assert!(s.take_effects().iter().any(|e| matches!(e, Effect::UpdateInstall(_))));
    }

    #[test]
    fn a_copy_that_was_not_installed_gets_its_page_only() {
        let mut s = newer_is_out();
        answer(&mut s, 1);
        assert!(s.take_effects().iter().any(|e| matches!(e, Effect::Open { target, .. } if target.ends_with("/releases/tag/v99.0.0"))));
        s.update.installed = false;
        s.update_row(20.0);
        answer(&mut s, 0);
        let fx = s.take_effects();
        assert!(fx.iter().any(|e| matches!(e, Effect::Open { .. })) && !fx.iter().any(|e| matches!(e, Effect::UpdateDownload(_))), "{fx:?}");
    }

    #[test]
    fn a_skipped_version_is_not_asked_about_again() {
        let mut s = newer_is_out();
        answer(&mut s, 3);
        assert_eq!(s.settings.update_skip, "99.0.0");
        s.update.asked = false;
        s.offer_update(20.0);
        assert!(s.question.is_none());
        s.update_row(21.0);
        assert!(s.question.is_some(), "but can still be chosen in the settings");
    }

    #[test]
    fn it_waits_for_a_good_moment() {
        let mut s = state();
        s.away = true;
        s.check_for_update(false, 10.0);
        s.update_event(Event::Latest(Some("99.0.0".into())), false, 11.0);
        assert!(s.question.is_none());
        s.away = false;
        s.offer_update(12.0);
        assert!(s.question.is_some());
    }

    #[test]
    fn it_asks_once_another_question_is_answered() {
        for a in [Action::Back, Action::Activate] {
            let mut s = state();
            s.ask_startup(9.0);
            s.check_for_update(false, 10.0);
            s.update_event(Event::Latest(Some("99.0.0".into())), true, 11.0);
            assert!(s.question.as_ref().is_some_and(|q| !q.answers.iter().any(|x| x.1 == Answer::UpdateSkip)));
            s.input(a, 12.0);
            assert!(s.question.as_ref().is_some_and(|q| q.answers.iter().any(|x| x.1 == Answer::UpdateSkip)));
        }
    }

    #[test]
    fn checks_are_not_repeated_at_once_and_can_be_turned_off() {
        let asks = |s: &mut State| s.take_effects().iter().any(|e| matches!(e, Effect::UpdateCheck));
        let mut s = state();
        s.check_for_update(false, 10.0);
        assert!(asks(&mut s));
        s.update_event(Event::Latest(Some(HERE.into())), true, 11.0);
        assert_eq!(s.update.stage, Stage::UpToDate);
        s.check_for_update(false, 20.0);
        assert!(!asks(&mut s));
        s.check_for_update(false, 10.0 + AGAIN);
        assert!(asks(&mut s));
        s.update_event(Event::Latest(None), true, 4000.0);
        assert!(s.toast.is_none(), "being offline is not worth a word");
        s.settings.check_updates = false;
        s.check_for_update(false, 9000.0);
        assert!(!asks(&mut s));
        s.check_for_update(true, 9000.0);
        assert!(asks(&mut s), "asking by hand always works");
    }
}
