//! New versions of RX360 itself: asking GitHub what the latest release is, and telling the user where to get it. RX360
//! does not download or install it.
use crate::{
    lists::{Answer, Question},
    state::{Effect, State, What},
    t,
};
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
    Failed,
}

#[derive(Clone, Default)]
pub struct Update {
    pub stage: Stage,
    /// The newest version there is, if it is newer than this one.
    pub latest: Option<String>,
    /// This copy was put here by the installer, so Windows can uninstall it.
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
}

impl State {
    /// Ask GitHub, unless that was done a short while ago.
    pub fn check_for_update(&mut self, by_hand: bool, now: f64) {
        let busy = self.update.stage == Stage::Checking;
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
        self.question = Some(Question {
            title: t!("Update RX360?"),
            text: t!("RX360 {} is available. You have {}. Get it from its page on GitHub, which also says what is new. Your settings stay.", new, HERE),
            answers: vec![("Open the download page", Answer::UpdatePage), ("Later", Answer::Nothing), ("Skip this version", Answer::UpdateSkip)],
            sel: 0,
            opened: now,
        });
    }

    /// The row in the settings was chosen.
    pub(crate) fn update_row(&mut self, now: f64) {
        if self.update.stage == Stage::Newer { self.ask_update(now) } else { self.check_for_update(true, now) }
    }

    pub(crate) fn skip_update(&mut self) {
        self.settings.update_skip = self.update.latest.clone().unwrap_or_default();
        self.fx.push(Effect::SaveSettings);
    }

    /// Where to download it, and what is new in it, in the browser.
    pub(crate) fn update_page(&mut self) {
        let page = self.update.latest.as_ref().map_or_else(|| format!("{RELEASES}/latest"), |v| format!("{RELEASES}/tag/v{v}"));
        self.fx.push(Effect::Open { target: page, args: String::new(), what: What::Link });
    }

    pub fn update_event(&mut self, e: Event, now: f64) {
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
        }
    }
}

/// The version of a release, from GitHub's description of it. Nothing unless all of it is there.
fn release(json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let has = |name: &str| v["assets"].as_array().is_some_and(|a| a.iter().any(|a| a["name"] == name));
    let version = v["tag_name"].as_str()?.strip_prefix('v')?;
    // It becomes part of an address.
    let plain = version.len() < 20 && version.split('.').all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    (plain && has(MSI) && has(SUMS)).then(|| version.into())
}

pub fn check() -> Event {
    let latest = || crate::art::agent(20).get(LATEST).header("Accept", "application/vnd.github+json").call().ok()?.body_mut().read_to_string().ok();
    Event::Latest(latest().and_then(|j| release(&j)))
}

/// The installers that an older RX360 downloaded are not needed any more.
pub fn clear(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir);
}

/// Whether the program that is running is the one the installer puts there.
pub fn is_installed() -> bool {
    let at = || Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"Programs\RX360\rx360.exe"));
    cfg!(windows) && std::env::current_exe().ok().zip(at()).is_some_and(|(a, b)| a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy()))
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
        s.update_event(Event::Latest(Some("99.0.0".into())), 11.0);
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
    fn its_page_is_opened_and_nothing_is_downloaded() {
        let mut s = newer_is_out();
        answer(&mut s, 0);
        let fx = s.take_effects();
        assert!(matches!(&fx[..], [Effect::Play(_), Effect::Open { target, .. }] if target.ends_with("/releases/tag/v99.0.0")), "{fx:?}");
        s.update_row(21.0);
        assert!(s.question.is_some(), "and again from the settings");
    }

    #[test]
    fn a_skipped_version_is_not_asked_about_again() {
        let mut s = newer_is_out();
        answer(&mut s, 2);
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
        s.update_event(Event::Latest(Some("99.0.0".into())), 11.0);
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
            s.update_event(Event::Latest(Some("99.0.0".into())), 11.0);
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
        s.update_event(Event::Latest(Some(HERE.into())), 11.0);
        assert_eq!(s.update.stage, Stage::UpToDate);
        s.check_for_update(false, 20.0);
        assert!(!asks(&mut s));
        s.check_for_update(false, 10.0 + AGAIN);
        assert!(asks(&mut s));
        s.update_event(Event::Latest(None), 4000.0);
        assert!(s.toast.is_none(), "being offline is not worth a word");
        s.settings.check_updates = false;
        s.check_for_update(false, 9000.0);
        assert!(!asks(&mut s));
        s.check_for_update(true, 9000.0);
        assert!(asks(&mut s), "asking by hand always works");
    }
}
