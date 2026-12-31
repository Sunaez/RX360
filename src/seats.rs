//! Which controller is whose. Everyone signs in on a controller of their own, and a controller nobody has
//! signed in on is a guest's. None of this is written down: Windows only gives controllers a number, in the
//! order they come, so after a start nobody knows any more whose is whose.
use crate::{
    note,
    pad::Pads,
    state::{Action, Effect, State},
    t,
};

/// The controllers an Xbox 360 has.
pub const SLOTS: usize = 4;

pub struct Seats {
    /// The profile on each controller, by its number less one.
    at: [Option<String>; 8],
    /// Someone was signed in without a controller, so the first one to do something is theirs.
    pub(crate) free: bool,
    /// The controller that does what is being done now. Nothing for the keyboard and the mouse.
    pub(crate) acting: Option<u8>,
}

impl Default for Seats {
    fn default() -> Self {
        Self { at: Default::default(), free: true, acting: None }
    }
}

impl State {
    /// Who has signed in on this controller. Nobody means that it is a guest's.
    pub fn seat(&self, pad: u8) -> Option<&str> {
        self.seats.at.get(usize::from(pad).checked_sub(1)?)?.as_deref()
    }

    /// The controller this profile is signed in on.
    pub fn pad_of(&self, id: &str) -> Option<u8> {
        self.seats.at.iter().position(|a| a.as_deref() == Some(id)).map(|i| i as u8 + 1)
    }

    /// Whose dashboard it is.
    pub fn here(&self) -> Option<&str> {
        (!self.signed_out).then_some(&*self.people.current)
    }

    /// A controller is about to do something. Returns false if it may not: the Guide belongs to whoever
    /// opened it. The keyboard and the mouse are not asked.
    pub fn pad_acts(&mut self, pad: u8) -> bool {
        if let Some(g) = &self.guide {
            // One that was opened with the keyboard is for whoever has the dashboard.
            let owner = g.by.or_else(|| self.pad_of(self.here()?));
            if owner.is_some_and(|o| o != pad) {
                return false;
            }
        }
        if std::mem::take(&mut self.seats.free) {
            match self.here().map(String::from) {
                Some(id) if self.seats.at.iter().all(Option::is_none) => _ = self.sit(pad, id),
                _ => {}
            }
        }
        (self.seats.acting, self.pad_used) = (Some(pad), Some(pad));
        true
    }

    /// Give a controller to someone. They are on no other one from then on. Returns whether that is new.
    pub(crate) fn sit(&mut self, pad: u8, id: String) -> bool {
        let i = usize::from(pad.max(1) - 1).min(self.seats.at.len() - 1);
        if self.seats.at[i].as_ref() == Some(&id) {
            return false;
        }
        self.unseat(&id);
        self.seats.at[i] = Some(id);
        note!(Info, "profile", "someone has a controller"; controller = pad);
        true
    }

    pub(crate) fn unseat(&mut self, id: &str) {
        self.seats.at.iter_mut().filter(|a| a.as_deref() == Some(id)).for_each(|a| *a = None);
    }

    /// This profile is gone. If it had the dashboard, nobody has it until someone else gets it, and its name
    /// is not written down as that of whoever comes next. Its number may be given to someone new.
    pub fn person_removed(&mut self, id: &str, had_it: bool) {
        self.unseat(id);
        self.signed_out |= had_it;
    }

    /// The one who has the dashboard now signed in with what is being used.
    pub(crate) fn take_seat(&mut self, now: f64) {
        let id = self.people.current.clone();
        let Some(pad) = self.seats.acting else {
            // With the keyboard. If nobody has a controller, the next one is theirs.
            self.seats.free = self.seats.at.iter().all(Option::is_none);
            return;
        };
        self.seats.free = false;
        if self.sit(pad, id.clone()) && self.xbox.running.is_some() && !self.xbox.players.contains(&id) {
            self.say("Xbox 360 games know you from the next start of a game", now);
        }
    }

    /// The other controller this profile is signed in on, if that is on.
    pub(crate) fn taken(&self, id: &str) -> Option<u8> {
        let pad = self.pad_of(id).filter(|&p| self.seats.acting.is_some_and(|a| a != p))?;
        let on = |p: &Pads| p.get(usize::from(pad) - 1).is_some_and(Option::is_some);
        self.pads.as_ref().is_none_or(on).then_some(pad)
    }

    /// Whose dashboard has to come up for the controller that does something now, if it is not there
    /// already. `Some(None)` is that of a guest.
    pub fn wanted(&self) -> Option<Option<String>> {
        let who = self.seat(self.seats.acting?);
        (who != self.here() && !self.welcome).then(|| who.map(String::from))
    }

    /// The same, for the Guide button: only when it opens the Guide.
    pub fn wanted_by(&self, a: Action, now: f64) -> Option<Option<String>> {
        self.wanted().filter(|_| a == Action::Guide && self.can_open_guide(now))
    }

    /// Controllers came or went. Windows gives one that comes back the first number that is free, so if more
    /// than one was off there is no telling which of them it is, and nobody plays as somebody else.
    pub(crate) fn pads_changed(&mut self, old: &Pads, new: &Pads, now: f64) {
        for i in 0..SLOTS {
            if old[i].is_some() && new[i].is_none() && self.guide.as_ref().is_some_and(|g| g.by == Some(i as u8 + 1)) {
                // Nobody else could close it.
                self.close_guide(true, now);
            }
        }
        let gone: Vec<usize> = (0..SLOTS).filter(|&i| old[i].is_none() && self.seats.at[i].is_some()).collect();
        let Some(back) = gone.iter().copied().find(|&i| new[i].is_some()) else { return };
        if gone.len() > 1 {
            gone.iter().for_each(|&i| self.seats.at[i] = None);
            note!(Info, "profile", "it is not known whose controller came back"; controller = back + 1, were_off = gone.len());
            return self.say("It is not certain whose controller this is. Press the Guide button to sign in", now);
        }
        let name = self.name_of(self.seats.at[back].as_deref().unwrap_or_default());
        self.say(t!("{} is back on controller {}", name, back + 1), now);
    }

    pub(crate) fn name_of(&self, id: &str) -> String {
        self.people.list.iter().position(|p| p.id == id).map_or(String::new(), |i| self.person_name(i))
    }

    /// Who plays an Xbox 360 game, by the slots of the console. Its first is controller 1. Someone without
    /// a controller, who uses the keyboard, gets the first slot that is free.
    pub(crate) fn players(&self) -> [Option<&str>; SLOTS] {
        let mut all: [Option<&str>; SLOTS] = std::array::from_fn(|i| self.seats.at[i].as_deref());
        if let Some(me) = self.here().filter(|me| !all.contains(&Some(me)))
            && let Some(free) = all.iter_mut().find(|a| a.is_none())
        {
            *free = Some(me);
        }
        all
    }

    /// Whether an Xbox 360 game may be started by what is being used now. A guest has to sign in, and
    /// whoever has a controller of their own plays from their own dashboard.
    pub(crate) fn may_play(&mut self, target: &str, now: f64) -> bool {
        match self.wanted() {
            None => !self.must_sign_in(now),
            Some(None) => {
                self.say("Sign in first", now);
                self.open_people(now);
                false
            }
            Some(Some(_)) => {
                self.xbox.next = Some(target.into());
                self.fx.push(Effect::PlayAsMe);
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        library::Book,
        lists::Answer,
        pad::Battery,
        people::Person,
        shelf::Screen,
        state::{Settings, tests::state},
        xbox::{menu::tests::ready, work::{Ask, Id}},
    };

    const HALO: &str = "xenia:4D5307E6";
    const ON: Option<Battery> = Some(Battery::Wired);

    /// What the window code does with a button of a controller.
    fn press(s: &mut State, pad: u8, a: Action, now: f64) -> Vec<Effect> {
        if !s.pad_acts(pad) {
            return vec![];
        }
        if let Some(w) = s.wanted_by(a, now) {
            come(s, w, now);
        }
        if a == Action::Guide { s.guide_press(false, now) } else { s.input(a, now) }
        let mut fx = s.take_effects();
        for e in fx.clone() {
            match e {
                Effect::Switch(id) => come(s, Some(id), now),
                Effect::PlayAsMe => {
                    if let Some(w) = s.wanted() {
                        come(s, w, now);
                    }
                    s.play_as_me(now);
                }
                _ => continue,
            }
            s.interlude = None;
            fx.extend(s.take_effects());
        }
        s.seats.acting = None;
        fx
    }
    fn come(s: &mut State, who: Option<String>, now: f64) {
        match who {
            Some(id) => {
                let own = Settings { gamertag: s.name_of(&id), ..Default::default() };
                s.become_person(id, own, Book::default(), now);
            }
            None => s.become_guest(now),
        }
        s.interlude = None;
    }
    fn id(n: u64, name: &str) -> Option<Id> {
        Some(Id { xuid: format!("E03000000000000{n}"), gamertag: name.into(), country: 103, language: 1 })
    }
    /// Ann has the PC to herself so far. Ben and Cem have a profile as well.
    fn three() -> State {
        let mut s = ready();
        (s.people.list[0].name, s.people.list[0].xbox, s.settings.gamertag) = ("Ann".into(), id(1, "Ann"), "Ann".into());
        for (n, name) in [(2, "Ben"), (3, "Cem")] {
            s.people.list.push(Person { id: n.to_string(), name: name.into(), xbox: id(n, name), ..Default::default() });
        }
        s.set_pads([ON, ON, ON, None], 0.0);
        s.take_effects();
        s
    }
    /// Ann on controller 1 and Ben on controller 2, with Ben's dashboard up.
    fn two() -> State {
        let mut s = three();
        press(&mut s, 1, Action::Down, 1.0);
        sign_in(&mut s, 2, 1, 2.0);
        s
    }
    /// The Guide of a controller, and from there to the card of a profile.
    fn sign_in(s: &mut State, pad: u8, card: usize, now: f64) {
        press(s, pad, Action::Guide, now);
        press(s, pad, Action::Details, now + 0.1);
        s.tick(now + 1.0);
        let Some(Screen::People(l)) = s.screens.last_mut() else { panic!("not asked who it is") };
        l.sel = card;
        press(s, pad, Action::Activate, now + 1.1);
        s.toast = None;
    }
    fn close(s: &mut State, pad: u8, now: f64) {
        press(s, pad, Action::Back, now);
        s.tick(now + 1.0);
        assert!(s.guide.is_none());
    }
    fn halo(s: &mut State, pad: Option<u8>, now: f64) -> Vec<Ask> {
        if let Some(p) = pad {
            assert!(s.pad_acts(p));
        }
        let r = s.find(HALO).unwrap();
        s.launch(r, now);
        if s.fx.contains(&Effect::PlayAsMe) {
            let w = s.wanted().unwrap();
            come(s, w, now);
            s.play_as_me(now);
        }
        s.seats.acting = None;
        s.take_effects().into_iter().filter_map(|e| if let Effect::Xbox(a) = e { Some(a) } else { None }).collect()
    }
    fn toast(s: &State) -> &str {
        s.toast.as_ref().map_or("", |t| &t.0)
    }

    #[test]
    fn the_first_controller_is_that_of_who_is_signed_in_and_the_next_is_a_guests() {
        let mut s = three();
        assert_eq!((s.seat(1), s.here()), (None, Some("")));
        press(&mut s, 1, Action::Guide, 1.0);
        assert_eq!((s.seat(1), s.here()), (Some(""), Some("")));
        close(&mut s, 1, 2.0);
        press(&mut s, 2, Action::Guide, 4.0);
        assert!(s.signed_out && s.guide.is_some() && s.seat(2).is_none(), "a guest");
        let rows: Vec<String> = s.guide_rows().into_iter().map(|r| r.label).collect();
        assert!(rows.contains(&"Sign In (3 profiles)".into()) && rows.contains(&"Create Profile".into()), "{rows:?}");
        close(&mut s, 2, 5.0);
        // Ann is still signed in on hers.
        press(&mut s, 1, Action::Guide, 7.0);
        assert_eq!((s.here(), s.seat(1)), (Some(""), Some("")));
    }

    #[test]
    fn everyone_gets_their_own_dashboard_with_their_own_guide() {
        let mut s = two();
        assert_eq!((s.seat(1), s.seat(2), s.here()), (Some(""), Some("2"), Some("2")));
        for (pad, who, t) in [(1, "", 10.0), (2, "2", 20.0), (1, "", 30.0)] {
            press(&mut s, pad, Action::Guide, t);
            assert_eq!((s.here(), s.guide.as_ref().unwrap().by), (Some(who), Some(pad)));
            // Home, which is the first row.
            let fx = press(&mut s, pad, Action::Activate, t + 1.0);
            assert!(fx.contains(&Effect::ShowLauncher));
            s.tick(t + 3.0);
            assert!(s.here() == Some(who) && s.guide.is_none());
        }
        // Other buttons do not bring up anything.
        press(&mut s, 2, Action::Down, 40.0);
        assert_eq!(s.here(), Some(""));
    }

    #[test]
    fn nobody_else_gets_at_an_open_guide_but_the_keyboard() {
        let mut s = two();
        press(&mut s, 2, Action::Guide, 10.0);
        for a in [Action::Down, Action::Activate, Action::Back, Action::Guide, Action::Power, Action::Right] {
            assert!(press(&mut s, 1, a, 11.0).is_empty());
            let g = s.guide.as_ref().unwrap();
            assert_eq!((g.page, g.row(), g.closing, s.here()), (crate::guide::HOME, 0, None, Some("2")), "{a:?}");
        }
        assert_eq!(s.pad_used, Some(2), "the ring shows whose it is");
        s.input(Action::Down, 12.0);
        assert_eq!(s.guide.as_ref().unwrap().row(), 1, "the keyboard works everywhere");
        s.guide_press(false, 13.0);
        s.tick(14.0);
        assert!(s.guide.is_none());

        // One that the keyboard opened is for the one with the dashboard, and shows the same dashboard.
        s.guide_press(false, 15.0);
        assert_eq!(s.here(), Some("2"));
        assert!(!s.pad_acts(1) && s.pad_acts(2));
        // The same for the power menu.
        close(&mut s, 2, 16.0);
        s.pad_acts(1);
        s.power_press(false, 18.0);
        assert!(!s.pad_acts(2) && s.pad_acts(1));
    }

    #[test]
    fn a_guide_does_not_stay_without_its_controller() {
        let mut s = two();
        press(&mut s, 2, Action::Guide, 10.0);
        s.set_pads([None, ON, ON, None], 11.0);
        assert!(s.guide.as_ref().unwrap().closing.is_none());
        s.set_pads([None, None, ON, None], 12.0);
        assert!(s.guide.as_ref().unwrap().closing.is_some());
    }

    #[test]
    fn a_guest_cannot_start_an_xbox_360_game() {
        // From their own dashboard, and from that of somebody else.
        for own in [true, false] {
            let mut s = two();
            if own {
                press(&mut s, 3, Action::Guide, 10.0);
                close(&mut s, 3, 11.0);
            }
            assert_eq!(s.signed_out, own);
            assert_eq!(halo(&mut s, Some(3), 13.0), []);
            assert!(s.xbox.running.is_none() && matches!(s.screens.last(), Some(Screen::People(_))) && toast(&s) == "Sign in first");
            // Cem signs in on it, and then may.
            let Some(Screen::People(l)) = s.screens.last_mut() else { panic!() };
            l.sel = 2;
            press(&mut s, 3, Action::Activate, 14.0);
            assert_eq!((s.seat(3), s.here()), (Some("3"), Some("3")));
            assert!(matches!(&halo(&mut s, Some(3), 15.0)[..], [Ask::Start(_)]));
        }
        // Nor can they try one again that somebody else has started.
        let mut s = two();
        s.pad_acts(3);
        s.answer_xbox(crate::xbox::menu::Say::Again(HALO.into()), 10.0);
        assert!(!s.take_effects().iter().any(|e| matches!(e, Effect::Xbox(Ask::Start(_)))) && matches!(s.screens.last(), Some(Screen::People(_))));
    }

    #[test]
    fn everyone_plays_as_themselves_on_their_own_controller() {
        let mut s = two();
        let a = halo(&mut s, Some(2), 10.0);
        let [Ask::Start(g)] = &a[..] else { panic!("{a:?}") };
        let tags: Vec<&str> = g.players.iter().map(|p| p.as_ref().map_or("", |p| &p.gamertag)).collect();
        assert_eq!((tags, g.id.gamertag.as_str(), g.xinput), (vec!["Ann", "Ben", "", ""], "Ben", true));
        assert_eq!(s.xbox.players, ["", "2"]);

        // From somebody else's dashboard, or that of a guest, it is their own that comes up.
        for guest in [false, true] {
            let mut s = two();
            if guest {
                press(&mut s, 3, Action::Guide, 10.0);
                close(&mut s, 3, 11.0);
            }
            let a = halo(&mut s, Some(1), 13.0);
            assert!(matches!(&a[..], [Ask::Start(g)] if g.id.gamertag == "Ann") && s.here() == Some(""), "{a:?}");
        }
        // With the keyboard it is whoever has the dashboard, also without a controller.
        let mut s = three();
        s.set_pads([None; 4], 1.0);
        let a = halo(&mut s, None, 2.0);
        assert!(matches!(&a[..], [Ask::Start(g)] if g.players[0].as_ref().is_some_and(|p| p.gamertag == "Ann") && g.players[1..].iter().all(Option::is_none) && !g.xinput));
    }

    #[test]
    fn everyone_who_plays_gets_an_xbox_360_profile_first() {
        let mut s = two();
        s.people.list[0].xbox = None;
        let a = halo(&mut s, Some(2), 10.0);
        let [Ask::Make { who, id }] = &a[..] else { panic!("{a:?}") };
        assert_eq!((who.as_str(), id.gamertag.as_str()), ("", "Ann"));
        s.xbox_event(crate::xbox::work::Event::Made { who: who.clone(), made: Ok(Id { xuid: "E030000000000009".into(), ..id.clone() }) }, 11.0);
        let fx = s.take_effects();
        let g = fx.iter().find_map(|e| if let Effect::Xbox(Ask::Start(g)) = e { Some(g) } else { None }).expect("it goes on by itself");
        assert_eq!(g.players[0].as_ref().unwrap().xuid, "E030000000000009");
    }

    #[test]
    fn a_profile_is_only_ever_on_one_controller() {
        let mut s = two();
        // Ben is on controller 2, so a guest cannot take him.
        press(&mut s, 3, Action::Guide, 10.0);
        press(&mut s, 3, Action::Details, 10.1);
        s.tick(11.0);
        let Some(Screen::People(l)) = s.screens.last_mut() else { panic!() };
        l.sel = 1;
        press(&mut s, 3, Action::Activate, 11.1);
        assert_eq!((s.seat(2), s.seat(3), toast(&s)), (Some("2"), None, "Ben is signed in on controller 2. Sign out there first"));
        // Nor be removed.
        press(&mut s, 3, Action::Details, 11.2);
        assert!(s.question.is_none());
        // With that one off, he has changed over to this one.
        s.set_pads([ON, None, ON, None], 12.0);
        press(&mut s, 3, Action::Activate, 13.0);
        assert_eq!((s.seat(2), s.seat(3), s.here()), (None, Some("2"), Some("2")));
        // The keyboard only looks at the dashboard of someone, wherever they play.
        s.open_people(14.0);
        let Some(Screen::People(l)) = s.screens.last_mut() else { panic!() };
        l.sel = 0;
        s.input(Action::Activate, 14.1);
        assert!(s.take_effects().contains(&Effect::Switch(String::new())));
        s.become_person(String::new(), Settings::default(), Book::default(), 14.2);
        assert_eq!((s.seat(1), s.seat(3)), (Some(""), Some("2")));
    }

    #[test]
    fn signing_out_is_for_one_controller_and_leaves_the_game_of_the_others() {
        let mut s = two();
        halo(&mut s, Some(2), 10.0);
        s.live.starting = None;
        let out = |s: &mut State, pad, now| {
            press(s, pad, Action::Guide, now);
            press(s, pad, Action::Details, now + 0.1);
            let note = s.power_note();
            press(s, pad, Action::Up, now + 0.2);
            let fx = press(s, pad, Action::Activate, now + 0.3);
            s.tick(now + 2.0);
            (note, fx.contains(&Effect::Xbox(Ask::Stop(HALO.into()))))
        };
        // Someone who came later and does not play in it.
        sign_in(&mut s, 3, 2, 20.0);
        let (note, ended) = out(&mut s, 3, 30.0);
        assert!(!ended && note.contains("stay open"), "{note}");
        let (note, ended) = out(&mut s, 2, 40.0);
        assert!(!ended && note.contains("Halo 3 stays open for the others"), "{note}");
        assert_eq!((s.seat(1), s.seat(2), s.signed_out), (Some(""), None, true));
        let (note, ended) = out(&mut s, 1, 50.0);
        assert!(ended && note.contains("Halo 3 will be closed"), "the last one: {note}");
    }

    #[test]
    fn who_comes_while_a_game_is_open_hears_that_it_does_not_know_them_yet() {
        let mut s = two();
        halo(&mut s, Some(2), 10.0);
        s.live.starting = None;
        press(&mut s, 3, Action::Guide, 20.0);
        press(&mut s, 3, Action::Details, 20.1);
        s.tick(21.0);
        let Some(Screen::People(l)) = s.screens.last_mut() else { panic!() };
        l.sel = 2;
        press(&mut s, 3, Action::Activate, 21.1);
        assert_eq!(toast(&s), "Xbox 360 games know you from the next start of a game");
    }

    #[test]
    fn a_controller_that_comes_back_is_only_someones_if_that_is_certain() {
        let mut s = two();
        s.set_pads([ON, None, ON, None], 10.0);
        assert_eq!(s.seat(2), Some("2"), "a battery is changed quickly");
        s.set_pads([ON, ON, ON, None], 11.0);
        assert_eq!((s.seat(2), toast(&s)), (Some("2"), "Ben is back on controller 2"));
        // Both were off, and Ben's may be the one that is number 1 now.
        s.set_pads([None, None, ON, None], 12.0);
        s.set_pads([ON, None, ON, None], 13.0);
        assert_eq!((s.seat(1), s.seat(2)), (None, None));
        assert!(toast(&s).contains("not certain"));
        press(&mut s, 1, Action::Down, 14.0);
        assert_eq!(s.seat(1), None, "nor does it get whoever has the dashboard");
        assert_eq!(halo(&mut s, Some(1), 15.0), []);
    }

    #[test]
    fn a_new_start_knows_no_controllers() {
        let s = two();
        let kept = serde_json::to_string(&s.people).unwrap();
        assert!(!kept.contains("seat") && !kept.contains("controller"), "{kept}");
        let mut s = state();
        s.people = serde_json::from_str(&kept).unwrap();
        assert!(s.people.should_ask() && (1..=8).all(|p| s.seat(p).is_none()));
        // It asks who is playing, and until then nobody is signed in: not even on the first controller.
        s.become_guest(0.0);
        s.open_people(0.0);
        s.pad_acts(1);
        s.input(Action::Back, 1.0);
        assert!(s.signed_out && s.seat(1).is_none());
    }

    #[test]
    fn somebody_who_is_removed_has_no_controller() {
        let mut s = two();
        s.open_people(10.0);
        let Some(Screen::People(l)) = s.screens.last_mut() else { panic!() };
        l.sel = 1;
        press(&mut s, 2, Action::Details, 10.1);
        assert!(matches!(&s.question.as_ref().unwrap().answers[0].1, Answer::RemovePerson(id) if id == "2"));
        s.people.list.remove(1);
        s.people.current.clear();
        s.person_removed("2", true);
        assert_eq!(s.seat(2), None);
        // Ann is on controller 1, so it is a guest who stays, and she keeps her name.
        s.become_guest(11.0);
        assert_eq!((s.people.list[0].name.as_str(), s.here(), s.seat(1)), ("Ann", None, Some("")));
    }
}
