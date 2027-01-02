//! Liner (https://github.com/tryliner/desktop), a music player by other people, which this program installs after a yes.
//! From then on it is an app like any other on this PC, and keeps itself up to date.
use crate::{
    emu::get::Program,
    library::{Game, Source},
    lists::{Answer, Question},
    setup::{CAN_INSTALL, Event, Setup, Stage},
    state::{Effect, Ref, State, TileAction, What},
    t,
};
use std::path::PathBuf;

pub const NAME: &str = "Liner";
pub const LINER: Setup = Setup {
    program: Program { name: NAME, repo: "tryliner/desktop", area: "liner", file: |v| format!("Liner-Setup-{v}.exe"), newest: "latest" },
    installed,
};

#[derive(Clone, Default)]
pub struct Liner {
    pub stage: Stage,
    /// Its program, until Windows lists it among the apps, which may take a moment.
    program: Option<PathBuf>,
}

impl Liner {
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
        if let Some(s) = self.liner.stage.says(NAME) {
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
            text: t!("A free music player, about 160 MB, that needs a Liner account. RX360 can install it for you, but is not signed, so Microsoft Defender may show an alert or block it."),
            answers: vec![("Install it for me", Answer::GetLiner), ("Open the download page", Answer::LinerPage), ("Not now", Answer::Nothing)],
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
        self.fx.push(Effect::Open { target: format!("https://github.com/{}/releases/latest", LINER.program.repo), args: String::new(), what: What::Link });
        self.look_for(NAME);
        self.say(t!("Press {} again after installing", NAME), now);
    }

    pub fn liner_event(&mut self, e: Event, now: f64) {
        match e {
            Event::Loading(p) => self.liner.stage = Stage::Loading(p),
            Event::Installing => self.liner.stage = Stage::Installing,
            Event::Here(p, _) => {
                (self.liner.stage, self.liner.program) = (Stage::Here, Some(p));
                self.look_for(NAME);
                self.fx.push(Effect::FindApps);
            }
            Event::Failed(why) => {
                self.liner.stage = Stage::Idle;
                self.say(t!("{} was not installed: {}", NAME, why), now);
            }
        }
    }

    /// The apps are known again. If that was for Liner, it opens, if its tile is still what the user is looking at.
    pub fn liner_ready(&mut self, in_front: bool, now: f64) {
        if self.liner.stage != Stage::Here {
            return;
        }
        self.liner.stage = Stage::Idle;
        let waiting = self.still_on(&TileAction::Liner, in_front);
        match self.liner_app().filter(|_| waiting) {
            Some(r) => self.launch(r, now),
            None => self.say(t!("{} is ready", NAME), now),
        }
    }
}

fn installed() -> Option<(PathBuf, String)> {
    // "Liner 2.3.0"
    let ours = |n: &str| n.strip_prefix(NAME).is_some_and(|v| v.is_empty() || v.strip_prefix(' ').is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit())));
    crate::tube::listed(ours).filter(|p| p.0.file_stem().is_some_and(|s| s.eq_ignore_ascii_case(NAME)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Action, tests::state};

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
        assert_eq!(s.liner.stage.says(NAME).as_deref(), Some("Getting Liner, 40%"));
        s.input(Action::Activate, 6.0);
        assert!(s.question.is_none() && !s.take_effects().contains(&Effect::GetLiner), "one at a time");
        s.liner_event(Event::Installing, 7.0);
        s.liner_event(Event::Here("/p/Liner.exe".into(), "2.3.0".into()), 8.0);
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
        // It was uninstalled while RX360 was open.
        s.launch_gone(20.1);
        assert!(s.launched().is_none() && s.live.starting.is_none());
        s.input(Action::Activate, 21.0);
        assert!(s.take_effects().contains(&Effect::GetLiner), "it can be got again");
    }

    #[test]
    fn it_does_not_get_in_the_way() {
        let ready = |s: &mut State| {
            s.set_apps(vec![]);
            s.take_effects();
            s.liner_event(Event::Here("/p/Liner.exe".into(), "2.3.0".into()), 8.0);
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
            assert!(s.liner.stage == Stage::Idle);
        }
        // Its page is another way.
        s.input(Action::Activate, 40.0);
        s.question_select(1);
        s.input(Action::Activate, 41.0);
        assert_eq!(opened(&mut s), ["https://github.com/tryliner/desktop/releases/latest"]);
    }
}
