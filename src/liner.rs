//! Liner (https://github.com/tryliner/desktop), a music player by other people. RX360 leads to its page, and installs nothing.
//! Once the user has it, it is an app like any other on this PC, and keeps itself up to date.
use crate::{
    lists::{Answer, Question},
    state::{Effect, Ref, State, What},
    t,
};

pub const NAME: &str = "Liner";
const RELEASES: &str = "https://github.com/tryliner/desktop/releases/latest";

impl State {
    pub(crate) fn liner_app(&self) -> Option<Ref> {
        self.apps.iter().position(|a| a.title.eq_ignore_ascii_case(NAME)).map(|i| Ref { app: true, i })
    }

    /// The tile was pressed.
    pub(crate) fn liner(&mut self, now: f64) {
        if let Some(r) = self.liner_app() {
            return self.launch(r, now);
        }
        if self.scanning_apps {
            return self.say("Still looking for apps", now);
        }
        self.ask_liner(now);
    }

    pub(crate) fn ask_liner(&mut self, now: f64) {
        self.question = Some(Question {
            title: t!("Get Liner?"),
            text: t!("A free music player by other people, from GitHub. Choose Liner-Setup on its page. It plays from YouTube Music and needs a Liner account. About 160 MB."),
            answers: vec![("Open the download page", Answer::LinerPage), ("Not now", Answer::Nothing)],
            sel: 0,
            opened: now,
        });
    }

    pub(crate) fn liner_page(&mut self, now: f64) {
        self.fx.push(Effect::Open { target: RELEASES.into(), args: String::new(), what: What::Link });
        self.look_for(NAME);
        self.say(t!("Press {} again after installing", NAME), now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        library::{Game, Source},
        state::{Action, TileAction, tests::state},
    };

    #[test]
    fn its_page_opens_after_a_yes() {
        let mut s = state();
        let tab = s.layout.tabs.iter().position(|t| t.key == "music").unwrap();
        s.go_tab(tab, 1.0);
        s.set_focus(s.layout.tabs[tab].tiles.iter().position(|t| t.action == TileAction::Liner).unwrap(), 1.0);
        let opened = |s: &mut State| s.take_effects().into_iter().filter_map(|e| if let Effect::Open { target, .. } = e { Some(target) } else { None }).collect::<Vec<_>>();
        opened(&mut s);
        s.input(Action::Activate, 2.0);
        assert!(s.question.is_none(), "it may be found any moment");
        s.set_apps(vec![]);
        s.input(Action::Activate, 3.0);
        assert!(s.question.is_some() && opened(&mut s).is_empty(), "asked first");
        s.input(Action::Activate, 4.0);
        assert_eq!(opened(&mut s), [RELEASES]);
        assert_eq!(s.looking.as_deref(), Some(NAME));
        // The user has installed it, and it is among the apps.
        let listed = Game { title: NAME.into(), target: r"shell:AppsFolder\com.hkamori.liner".into(), source: Source::Desktop, ..Default::default() };
        s.set_apps(vec![listed.clone()]);
        assert!(s.looking.is_none() && opened(&mut s).is_empty());
        s.live = Default::default();
        s.input(Action::Activate, 20.0);
        assert_eq!(opened(&mut s), [listed.target]);
        assert_eq!(s.book.large["music"], "music.liner");
        // It was uninstalled while RX360 was open.
        s.launch_gone(20.1);
        assert!(s.launched().is_none() && s.live.starting.is_none());
        s.input(Action::Activate, 21.0);
        assert_eq!(opened(&mut s), [RELEASES]);
    }
}
