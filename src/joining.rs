//! An Xbox 360 game wants to know who is playing. Xenia has a window for that, made for a mouse. This asks in
//! its place, over the game and in the way of the Guide: who is it on this controller, or is it someone new?
use crate::{
    guide::{Cmd, Inner, Row},
    lists::EntryFor,
    note,
    people::MOST,
    seats::SLOTS,
    state::{Action, Effect, State},
    t,
    xbox::{
        signin::{Answers, Pick},
        work::{Ask, Id},
    },
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stage {
    Choosing,
    /// Xenia is being told.
    Busy,
    /// Xenia did not do it. Its own window is still open.
    Failed,
}

#[derive(Clone, Debug)]
pub struct Joining {
    /// How many players the game wants: one, two or four.
    wanted: usize,
    /// The controller that is asked about. Nothing is the keyboard.
    pad: Option<u8>,
    /// Those that are still to be asked about after it.
    pads: Vec<Option<u8>>,
    /// The controller Xenia asks about if it is only one, from 0.
    slot: usize,
    picks: Vec<Pick>,
    /// Who there is to choose from for it.
    cards: Vec<Card>,
    /// The window of the game.
    window: isize,
    pub stage: Stage,
    /// The game asked again as soon as this was cancelled.
    again: bool,
    /// Since when the cards are there, and since when they are not any more.
    came: f64,
    left: Option<f64>,
}

/// A game that asks again within this many seconds after it was cancelled does not take no for an answer.
const AGAIN: f64 = 2.0;

/// Someone to choose, or a place for someone new.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Card {
    pub person: Option<usize>,
    /// The other controller they are on, which means that they cannot be chosen.
    pub held: Option<u8>,
    /// They are signed in on this one already.
    pub here: bool,
}

/// How many cards are in one row.
pub const COLUMNS: usize = crate::people::CARDS.0;

fn slot(pad: Option<u8>) -> usize {
    pad.map_or(0, |p| usize::from(p) - 1)
}

impl State {
    /// The game that is running asks for so many players. `pressed` is the controller that was used last,
    /// which is the one Xenia goes by too.
    pub fn game_asks(&mut self, wanted: usize, pressed: Option<u8>, now: f64) {
        // While somebody chooses it is the same question. Once Xenia is told, it is another.
        if self.xbox.running.is_some() && self.joining.as_ref().is_none_or(|j| j.stage == Stage::Busy) && now >= self.left_to_xenia {
            self.asked = Some((wanted, pressed));
        }
    }

    /// Pass that on as soon as the game is what everybody looks at: it has to be in front, without a Guide.
    pub fn ask_for_game(&mut self, front: Option<isize>, now: f64) {
        let going = self.join_goes();
        let Some((target, _)) = self.xbox.running.clone().filter(|_| self.asked.is_some() && (self.guide.is_none() || going) && !self.xbox_ending()) else { return };
        // The window this was over is still there, and comes back.
        let front = if going { self.live.front } else { front };
        let Some(window) = front.filter(|w| self.open_as(&target).is_some_and(|o| o.windows.contains(w))) else { return };
        if let Some(g) = self.guide.as_mut().filter(|_| going) {
            (g.closing, g.turned, g.opened) = (None, (now, 0.0), now - crate::guide::OPENING);
            // It may have been the Guide of somebody else.
            self.step_back();
        }
        self.ask_who(target, window, now);
    }

    /// Whether the last question, or the Guide, is on its way out, back to the game.
    pub(crate) fn join_goes(&self) -> bool {
        self.joining.is_none() && self.guide.as_ref().is_some_and(|g| g.closing.is_some() && g.back_to_game)
    }

    fn ask_who(&mut self, target: String, window: isize, now: f64) {
        let Some((wanted, pressed)) = self.asked.take() else { return };
        let again = now < std::mem::replace(&mut self.join_cancelled, f64::MIN) + AGAIN;
        let on = |p: u8| self.pads.is_none_or(|all| all.get(usize::from(p) - 1).is_some_and(Option::is_some));
        let pressed = pressed.filter(|&p| usize::from(p) <= SLOTS);
        let mut pads = vec![pressed];
        if wanted > 1 {
            // Someone who plays with the keyboard has a place too, and the controller of that place is not asked.
            let keys = self.xbox.players.iter().any(|id| self.pad_of(id).is_none());
            let theirs = (1..=SLOTS as u8).find(|&p| self.seat(p).is_none()).filter(|_| keys);
            // Everyone who has a controller and is not signed in yet, whoever asked first.
            let new: Vec<Option<u8>> = (1..=SLOTS as u8).filter(|&p| self.pads.is_some() && on(p) && self.seat(p).is_none() && Some(p) != theirs).map(Some).collect();
            let here = (1..=SLOTS as u8).filter(|&p| on(p) && self.seat(p).is_some()).count() + usize::from(keys);
            pads = pads.into_iter().filter(|p| new.contains(p)).chain(new.iter().copied().filter(|p| *p != pressed)).take(wanted.saturating_sub(here).max(1)).collect();
            if pads.is_empty() {
                pads = vec![pressed];
            }
        }
        note!(Info, "xbox.signin", "asking who is playing"; game = target, wanted = wanted, controllers = pads.len(), again = again);
        self.joining = Some(Joining { wanted, slot: slot(pressed), pad: pressed, pads, window, picks: vec![], cards: vec![], stage: Stage::Choosing, again, came: now, left: None });
        self.leave_starting(now);
        self.ask_next(now);
        if again {
            self.say("The game asks again. Use the Guide button to leave", now);
        }
    }

    /// Whether the Guide button opens the Guide, as the only way out of a game that asks again and again.
    pub(crate) fn join_insists(&self) -> bool {
        self.joining.as_ref().is_some_and(|j| j.again && j.stage == Stage::Choosing) && self.guide.as_ref().is_some_and(|g| g.closing.is_none())
    }

    /// Make place for the Guide. The question comes back when the game does.
    pub(crate) fn put_off_joining(&mut self) {
        if let Some(j) = self.joining.take() {
            // However long they stay there, it is still the game that asks again and again.
            (self.asked, self.join_cancelled) = (Some((j.wanted, j.pad)), f64::MAX);
            (self.osk, self.entry, self.guide, self.toast) = (None, None, None, None);
        }
    }

    /// Since when the cards are on the screen, and since when they are on their way out.
    pub(crate) fn join_times(&self) -> (f64, Option<f64>) {
        self.join_shown().map_or((0.0, None), |j| (j.came, j.left))
    }

    /// Ask about the first of the controllers that are left.
    fn ask_next(&mut self, now: f64) {
        let Some(j) = &mut self.joining else { return };
        j.pad = j.pads.remove(0);
        let pad = j.pad;
        self.open_joining(pad, now);
        self.lay_out();
        // Themselves, or the first one who is free.
        let at = self.join_cards().iter().position(|c| c.held.is_none()).unwrap_or(0);
        self.guide_inner(Inner::Join, at, now);
    }

    fn lay_out(&mut self) {
        let cards = self.all_cards();
        if let Some(j) = &mut self.joining {
            j.cards = cards;
        }
    }

    /// It is over, one way or the other.
    fn end_joining(&mut self) -> bool {
        let was = self.joining.take();
        let there = was.is_some();
        self.joined_last = was.or(self.joined_last.take());
        there
    }

    /// Everyone here, with the controller they are on if that is another one. Whoever is on this one comes first.
    fn join_people(&self) -> Vec<(usize, Option<u8>)> {
        let Some(j) = &self.joining else { return vec![] };
        let pad = j.pad;
        let held = |id: &str| {
            let picked = j.picks.iter().find(|p| p.who == id && p.slot != slot(pad)).map(|p| p.slot as u8 + 1);
            let on = |p: &u8| self.pads.as_ref().is_none_or(|all| all.get(usize::from(*p) - 1).is_some_and(Option::is_some));
            picked.or(self.pad_of(id).filter(|&p| Some(p) != pad).filter(on))
        };
        let mut all: Vec<(usize, Option<u8>)> = self.people.list.iter().enumerate().map(|(i, p)| (i, held(&p.id))).collect();
        all.sort_by_key(|&(i, _)| !self.join_is_me(i));
        all
    }

    /// Whether this one is signed in on the controller that is asked about.
    fn join_is_me(&self, i: usize) -> bool {
        let id = &self.people.list[i].id;
        match self.join_pad() {
            Some(p) => self.seat(p) == Some(id),
            // With the keyboard, whoever plays without a controller.
            None => self.xbox.players.contains(id) && self.pad_of(id).is_none(),
        }
    }

    /// Xenia's own window is all there is now. The game may go on asking for it once it goes on, but that is the
    /// same question.
    pub(crate) fn leave_to_xenia(&mut self, now: f64) {
        self.end_joining();
        (self.osk, self.entry) = (None, None);
        self.left_to_xenia = now + 2.0;
    }

    /// Everyone here, and a card for someone new if there is a place for them.
    fn all_cards(&self) -> Vec<Card> {
        let person = |(i, held)| Card { person: Some(i), held, here: self.join_is_me(i) };
        let new = Card { person: None, held: None, here: false };
        self.join_people().into_iter().map(person).chain((self.people.list.len() < MOST).then_some(new)).collect()
    }

    /// What is on the screen. When it is done, that stays the way it was while it goes away.
    fn join_shown(&self) -> Option<&Joining> {
        self.joining.as_ref().or(self.joined_last.as_ref())
    }

    /// The cards to choose from.
    pub(crate) fn join_cards(&self) -> &[Card] {
        self.join_shown().map_or(&[], |j| &j.cards)
    }

    /// Whether Xenia is being told, as far as anyone can see.
    pub(crate) fn join_waits(&self) -> bool {
        self.join_shown().is_some_and(|j| j.stage == Stage::Busy)
    }

    /// The same as rows, for whatever moves about in them.
    pub(crate) fn join_rows(&self) -> Vec<Row> {
        let row = |label: String, cmd| Row { label, value: String::new(), icon: String::new(), cmd };
        if self.join_failed() {
            return vec![row(t!("Go to it"), Cmd::JoinNot)];
        }
        let one = |c: &Card| c.person.map_or_else(|| row(t!("Create Profile"), Cmd::JoinNew), |i| row(self.person_name(i), Cmd::Join(i)));
        self.join_cards().iter().map(one).collect()
    }

    /// The controller it is about, unless it is the keyboard.
    pub(crate) fn join_pad(&self) -> Option<u8> {
        self.join_shown()?.pad
    }

    /// What B does.
    pub(crate) fn join_back(&self) -> &'static str {
        if self.join_shown().is_some_and(|j| !j.picks.is_empty()) { "Nobody else" } else { "Cancel" }
    }

    /// Whether somebody was chosen, rather than nobody.
    pub(crate) fn join_chosen(&self) -> bool {
        self.join_shown().is_some_and(|j| j.picks.iter().any(|p| p.slot == slot(j.pad)))
    }

    /// Whether the cards are there.
    pub(crate) fn joins(&self) -> bool {
        self.guide.as_ref().is_some_and(|g| g.inner == Some(Inner::Join)) && self.join_shown().is_some() && !self.join_failed()
    }

    /// Whether Xenia did not do it. There is nothing to choose from then.
    pub(crate) fn join_failed(&self) -> bool {
        self.join_shown().is_some_and(|j| j.stage == Stage::Failed)
    }

    /// Whether Xenia is being told now, and so must not stand still.
    pub(crate) fn join_busy(&self) -> bool {
        self.joining.as_ref().is_some_and(|j| j.stage == Stage::Busy)
    }

    /// Whether a name is being typed over the game.
    pub(crate) fn join_typing(&self) -> bool {
        self.joining.is_some() && self.osk.is_some()
    }

    /// A button while it asks.
    pub(crate) fn join_input(&mut self, a: Action, now: f64) {
        if self.osk.is_some() {
            return self.osk_input(a, now);
        }
        let Some(row) = self.guide.as_ref().map(|g| g.row()) else { return };
        let last = self.join_rows().len().saturating_sub(1);
        match a {
            _ if self.join_busy() => {}
            Action::Left => self.guide_row(row.saturating_sub(1), now),
            Action::Right => self.guide_row(row + 1, now),
            Action::Up if row >= COLUMNS => self.guide_row(row - COLUMNS, now),
            // To the end of a row that is shorter.
            Action::Down if row / COLUMNS < last / COLUMNS => self.guide_row((row + COLUMNS).min(last), now),
            Action::Activate => {
                if let Some(r) = self.join_rows().into_iter().nth(row) {
                    self.join_run(r.cmd, now);
                }
            }
            // Not with Start: that is pressed again and again to join a game.
            Action::Back => self.join_run(Cmd::JoinNot, now),
            _ => {}
        }
    }

    pub(crate) fn join_run(&mut self, cmd: Cmd, now: f64) {
        let Some(j) = &self.joining else { return };
        let (pad, stage) = (j.pad, j.stage);
        match (stage, cmd) {
            (Stage::Failed, _) => {
                self.leave_to_xenia(now);
                self.close_guide(true, now);
            }
            (Stage::Choosing, Cmd::Join(i)) => {
                let Some(p) = self.people.list.get(i).cloned() else { return };
                if let Some((_, Some(held))) = self.join_people().into_iter().find(|x| x.0 == i) {
                    return self.say(t!("{} is signed in on controller {}", self.person_name(i), held), now);
                }
                self.play(crate::audio::Sound::Select);
                // Someone who has never played one of these games before.
                let id = p.xbox.unwrap_or_else(|| self.default_xbox(&self.person_name(i)));
                self.join_next(Some(Pick { slot: slot(pad), who: p.id, id }), now);
            }
            (Stage::Choosing, Cmd::JoinNew) => {
                self.play(crate::audio::Sound::Select);
                self.open_entry(EntryFor::Player, String::new(), now);
            }
            (Stage::Choosing, Cmd::JoinNot) => {
                self.play(crate::audio::Sound::Back);
                self.join_next(None, now);
            }
            _ => {}
        }
    }

    /// A name was typed, and there is a profile with it now.
    pub fn player_added(&mut self, id: &str, now: f64) {
        if let Some(i) = self.people.list.iter().position(|p| p.id == id) {
            // Their card is there now, too.
            self.lay_out();
            let at = self.join_cards().iter().position(|c| c.person == Some(i));
            if let Some(at) = at {
                self.guide_row(at, now);
            }
            self.join_run(Cmd::Join(i), now);
        }
    }

    /// This controller is done. Go on with the next, or tell Xenia.
    fn join_next(&mut self, pick: Option<Pick>, now: f64) {
        let Some(j) = &mut self.joining else { return };
        // With nobody else, the others are not asked any more.
        if pick.is_none() {
            j.pads.clear();
        }
        j.picks.extend(pick);
        if !j.pads.is_empty() {
            return self.ask_next(now);
        }
        j.stage = Stage::Busy;
        if j.picks.is_empty() {
            // Nobody has to wait for Xenia to see that it was cancelled.
            (j.left, self.join_cancelled) = (Some(now), now);
        }
        let (wanted, slot, window, picks) = (j.wanted, j.slot, j.window, j.picks.clone());
        if let Some((target, _)) = self.xbox.running.clone() {
            self.fx.push(Effect::Xbox(Ask::Answer(Box::new(Answers { target, window, wanted, slot, picks }))));
        }
    }

    /// The game is over, and does not need an answer any more.
    pub(crate) fn stop_joining(&mut self, now: f64) {
        self.asked = None;
        if self.end_joining() {
            (self.osk, self.entry) = (None, None);
            if self.guide.as_ref().is_some_and(|g| g.inner == Some(Inner::Join)) {
                self.close_guide(false, now);
            }
        }
    }

    /// Xenia was told, and this is who it has signed in.
    pub(crate) fn joined(&mut self, target: String, r: Result<Vec<Pick>, String>, now: f64) {
        let shown = self.guide.as_ref().is_some_and(|g| g.inner == Some(Inner::Join) && g.closing.is_none());
        let same = self.xbox.running.as_ref().is_some_and(|x| x.0 == target);
        let Ok(picks) = r else {
            match &mut self.joining {
                Some(j) if shown && same => {
                    j.stage = Stage::Failed;
                    self.guide_inner(Inner::Join, 0, now);
                }
                _ => self.leave_to_xenia(now),
            }
            return;
        };
        let me = self.here().map(String::from);
        let had = me.as_ref().is_some_and(|me| self.pad_of(me).is_some());
        for Pick { slot, who, id } in picks {
            if self.people.list.iter().any(|p| p.id == who && p.xbox.as_ref() != Some(&id)) {
                self.set_xbox_of(&who, id);
            }
            if !same {
                continue;
            }
            // Whoever was there before does not play any more.
            let pad = slot as u8 + 1;
            // Someone who plays with the keyboard has no controller to give them.
            if self.pads.is_some_and(|p| p.get(slot).is_some_and(Option::is_some)) {
                if let Some(old) = self.seat(pad).map(String::from) {
                    self.xbox.players.retain(|p| *p != old);
                }
                self.seats.free = false;
                self.sit(pad, who.clone());
            } else {
                let mut players = std::mem::take(&mut self.xbox.players);
                players.retain(|p| self.pad_of(p).is_some());
                self.xbox.players = players;
            }
            self.xbox.players.retain(|p| *p != who);
            self.xbox.players.push(who);
        }
        let window = self.joining.as_ref().map(|j| j.window);
        if shown && same && self.asked.is_some() && let Some(window) = window {
            // It has asked again already.
            self.ask_who(target, window, now);
        } else {
            self.end_joining();
            if shown {
                self.close_guide(true, now);
            }
        }
        // The dashboard was that of someone who gave up their controller: it goes with the controller.
        if let Some(me) = me.filter(|me| had && self.pad_of(me).is_none())
            && let Some(new) = self.xbox.players.iter().rev().find(|p| **p != me && self.pad_of(p).is_some()).cloned()
        {
            self.fx.push(Effect::Come(new));
        }
    }

    /// Who everybody here is in Xenia, as far as they are anyone there yet.
    pub(crate) fn known_to_xenia(&self) -> Vec<Id> {
        self.people.list.iter().filter_map(|p| p.xbox.clone()).filter(|i| !i.xuid.is_empty()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        play::Open,
        seats::tests::{self, come, three, two},
        state::tests::games,
        xbox::work::Event,
    };

    const X: &str = "xenia:4D5307E6";
    const GAME: isize = 8;
    /// The first one here has no number.
    const ANN: &str = "";

    /// What it leads to stays there to be looked at.
    fn press(s: &mut State, pad: u8, a: Action, now: f64) {
        let fx = tests::press(s, pad, a, now);
        s.fx.extend(fx);
    }
    /// The game is in front, started by whoever is there.
    fn play(s: &mut State) {
        s.set_games(games(1));
        s.xbox.running = Some((X.into(), "Halo 3".into()));
        s.xbox.players = s.players().into_iter().flatten().map(String::from).collect();
        s.live.open = vec![Open { title: "Halo 3".into(), target: Some(X.into()), windows: vec![GAME], ..Default::default() }];
        s.take_effects();
    }
    fn asks(s: &mut State, wanted: usize, pad: Option<u8>, now: f64) {
        s.game_asks(wanted, pad, now);
        s.ask_for_game(Some(GAME), now);
        s.tick(now + 1.0);
    }
    /// The names on the cards, with the controller of those who are on another, and a star for whoever is on this.
    fn cards(s: &State) -> Vec<String> {
        let rows = s.guide_rows();
        assert_eq!(rows.len(), s.join_cards().len());
        s.join_cards().iter().zip(rows).map(|(c, r)| r.label + &c.held.map_or(String::new(), |p| format!(" {p}")) + if c.here { " *" } else { "" }).collect()
    }
    fn told(s: &mut State) -> Option<Answers> {
        s.take_effects().into_iter().find_map(|e| if let Effect::Xbox(Ask::Answer(a)) = e { Some(*a) } else { None })
    }
    fn who(a: &Answers) -> Vec<(usize, &str)> {
        a.picks.iter().map(|p| (p.slot, &*p.id.gamertag)).collect()
    }
    /// Xenia did what it was told.
    fn done(s: &mut State, a: Answers, now: f64) -> Vec<Effect> {
        s.xbox_event(Event::Answered { target: X.into(), now: Ok(a.picks) }, now);
        s.tick(now + 1.0);
        s.take_effects()
    }

    #[test]
    fn whoever_picks_up_another_controller_can_join_the_game() {
        let mut s = three();
        press(&mut s, 1, Action::Down, 1.0);
        play(&mut s);
        asks(&mut s, 1, Some(2), 10.0);
        assert!(s.guide.as_ref().is_some_and(|g| g.over_game && g.by == Some(2) && g.is_window()));
        assert_eq!((cards(&s), s.join_pad(), s.join_back()), (vec!["Ann 1".into(), "Ben".into(), "Cem".into(), "Create Profile".into()], Some(2), "Cancel"));
        assert_eq!(s.guide.as_ref().unwrap().row(), 1, "the first who can");
        assert_eq!(s.to_hold(), [GAME], "the game does not hear the buttons");
        // It is theirs alone.
        press(&mut s, 1, Action::Right, 11.0);
        assert_eq!(s.guide.as_ref().unwrap().row(), 1);
        press(&mut s, 2, Action::Left, 11.0);
        press(&mut s, 2, Action::Activate, 11.1);
        assert!(told(&mut s).is_none() && s.toast.is_some(), "Ann plays already, on another controller");
        press(&mut s, 2, Action::Right, 11.2);
        press(&mut s, 2, Action::Activate, 11.3);
        let a = told(&mut s).unwrap();
        assert_eq!((a.window, a.wanted, a.slot, who(&a)), (GAME, 1, 1, vec![(1, "Ben")]));
        assert!(s.to_hold().is_empty() && s.join_busy() && s.join_chosen(), "Xenia has to go on to hear it");
        press(&mut s, 2, Action::Right, 11.4);
        press(&mut s, 2, Action::Back, 11.5);
        assert!(s.guide.as_ref().unwrap().row() == 1 && told(&mut s).is_none(), "it is decided");
        let fx = done(&mut s, a, 12.0);
        assert!(s.guide.is_none() && s.joining.is_none() && fx.contains(&Effect::GuideGone { back_to_game: true }));
        assert_eq!((s.seat(1), s.seat(2), s.here()), (Some(ANN), Some("2"), Some(ANN)));
        assert_eq!(s.xbox.players, [ANN, "2"]);
        assert!(!fx.iter().any(|e| matches!(e, Effect::Come(_))), "the dashboard is still Ann's");
    }

    #[test]
    fn the_guide_button_and_back_leave_the_game_without_anyone_new() {
        for a in [Action::Back, Action::Guide, Action::Power] {
            let mut s = three();
            press(&mut s, 1, Action::Down, 1.0);
            play(&mut s);
            asks(&mut s, 1, Some(2), 10.0);
            if a == Action::Power {
                s.power_press(true, 11.0);
                assert!(told(&mut s).is_none() && s.join_rows().len() == 4, "there is nothing to turn off here");
                continue;
            }
            press(&mut s, 2, Action::Options, 10.5);
            assert!(told(&mut s).is_none() && s.joins(), "Start is pressed again and again to join a game");
            if a == Action::Guide { s.guide_press(true, 11.0) } else { press(&mut s, 2, a, 11.0) }
            let t = told(&mut s).unwrap();
            assert!(t.picks.is_empty() && !s.join_chosen());
            done(&mut s, t, 12.0);
            assert!(s.guide.is_none() && s.joining.is_none() && s.seat(2).is_none());
        }
    }

    #[test]
    fn a_game_that_asks_again_gets_the_cards_again_and_never_the_window_of_xenia() {
        let cancel = |s: &mut State, now: f64| {
            press(s, 2, Action::Back, now);
            told(s).expect("Xenia is told")
        };
        let back = |s: &State| s.joins() && s.joining.as_ref().is_some_and(|j| j.stage == Stage::Choosing && j.again) && s.guide.as_ref().is_some_and(|g| g.closing.is_none());
        // Before Xenia was done with the last one: nothing goes away in between.
        let mut s = three();
        press(&mut s, 1, Action::Down, 1.0);
        play(&mut s);
        asks(&mut s, 1, Some(2), 10.0);
        s.live.front = Some(GAME);
        s.game_asks(1, Some(2), 10.5);
        assert!(s.asked.is_none(), "it is the same question until there is an answer");
        let a = cancel(&mut s, 11.0);
        assert!(s.join_times().1 == Some(11.0) && s.guide.as_ref().unwrap().closing.is_none(), "the cards go at once");
        s.game_asks(1, Some(2), 11.2);
        s.xbox_event(Event::Answered { target: X.into(), now: Ok(a.picks) }, 11.3);
        assert!(back(&s) && s.toast.is_some() && s.join_times().1.is_none());
        // While it goes away.
        let a = cancel(&mut s, 12.0);
        s.xbox_event(Event::Answered { target: X.into(), now: Ok(a.picks) }, 12.1);
        assert!(s.join_goes());
        s.game_asks(1, Some(2), 12.2);
        s.ask_for_game(None, 12.2);
        assert!(back(&s) && !s.take_effects().iter().any(|e| matches!(e, Effect::GuideGone { .. })));
        // And after that.
        let a = cancel(&mut s, 13.0);
        done(&mut s, a, 13.1);
        assert!(s.guide.is_none());
        s.game_asks(1, Some(2), 14.2);
        s.ask_for_game(Some(GAME), 14.2);
        assert!(back(&s));
        // The Guide is the way out. The question is there again when they come back from it.
        assert!(s.join_insists());
        s.put_off_joining();
        s.guide_press(true, 15.0);
        assert!(s.guide.as_ref().is_some_and(|g| g.inner.is_none()) && !s.joins() && told(&mut s).is_none());
        s.live.front = Some(GAME);
        s.ask_for_game(None, 15.5);
        assert!(!s.joins(), "they are still in it");
        s.close_guide(true, 16.0);
        s.ask_for_game(None, 16.0);
        assert!(back(&s) && s.join_insists(), "and so is the way out");
        let a = cancel(&mut s, 30.0);
        done(&mut s, a, 30.1);
        s.game_asks(1, Some(2), 40.0);
        s.ask_for_game(Some(GAME), 40.0);
        assert!(s.joins() && !s.join_insists(), "somebody pressed something for that");
    }

    #[test]
    fn a_game_for_more_asks_everyone_with_a_controller_in_turn() {
        let mut s = three();
        press(&mut s, 1, Action::Down, 1.0);
        play(&mut s);
        asks(&mut s, 4, Some(1), 10.0);
        assert_eq!(s.guide.as_ref().unwrap().by, Some(2), "Ann is in already");
        press(&mut s, 2, Action::Activate, 11.0);
        assert!(told(&mut s).is_none());
        assert_eq!(s.guide.as_ref().unwrap().by, Some(3));
        assert_eq!((cards(&s), s.join_pad(), s.join_back()), (vec!["Ann 1".into(), "Ben 2".into(), "Cem".into(), "Create Profile".into()], Some(3), "Nobody else"));
        press(&mut s, 2, Action::Activate, 11.5);
        assert!(told(&mut s).is_none(), "it is controller 3's turn");
        press(&mut s, 3, Action::Activate, 12.0);
        let a = told(&mut s).unwrap();
        assert_eq!((a.wanted, who(&a)), (4, vec![(1, "Ben"), (2, "Cem")]));
        done(&mut s, a, 13.0);
        assert_eq!(s.players(), [Some(ANN), Some("2"), Some("3"), None]);

        // For two, one is missing. And with nobody else it goes on with those who are there.
        let mut s = three();
        press(&mut s, 1, Action::Down, 1.0);
        play(&mut s);
        asks(&mut s, 2, Some(3), 10.0);
        assert_eq!(s.guide.as_ref().unwrap().by, Some(3), "whoever pressed something comes first");
        press(&mut s, 3, Action::Activate, 11.0);
        assert_eq!(who(&told(&mut s).unwrap()), [(2, "Ben")]);
    }

    #[test]
    fn someone_new_can_join_a_game() {
        let mut s = three();
        press(&mut s, 1, Action::Down, 1.0);
        play(&mut s);
        asks(&mut s, 1, Some(2), 10.0);
        for i in 0..2 {
            press(&mut s, 2, Action::Right, 11.0 + f64::from(i) / 10.0);
        }
        press(&mut s, 2, Action::Activate, 12.0);
        assert!(s.join_typing() && s.typing() && s.joining.is_some());
        // Back only leaves the keyboard.
        press(&mut s, 2, Action::Back, 12.5);
        assert!(!s.join_typing() && s.joining.is_some() && told(&mut s).is_none());
        press(&mut s, 2, Action::Activate, 13.0);
        "Dora".chars().for_each(|c| s.type_char(c));
        s.submit_text(14.0);
        assert!(s.take_effects().contains(&Effect::AddPlayer("Dora".into())));
        let xbox = s.default_xbox("Dora");
        s.people.list.push(crate::people::Person { id: "9".into(), name: "Dora".into(), xbox: Some(xbox), ..Default::default() });
        s.player_added("9", 14.1);
        let mut a = told(&mut s).unwrap();
        assert_eq!((s.guide.as_ref().unwrap().row(), &*cards(&s)[3]), (3, "Dora"));
        assert_eq!((who(&a), &*a.picks[0].id.xuid), (vec![(1, "Dora")], ""), "Xenia makes the profile");
        a.picks[0].id.xuid = "E030000000000009".into();
        assert!(done(&mut s, a, 15.0).contains(&Effect::SavePeople));
        assert_eq!(s.people.list[3].xbox.as_ref().unwrap().xuid, "E030000000000009");
        assert_eq!((s.seat(2), s.here()), (Some("9"), Some(ANN)));
        assert!(s.osk.is_none());
    }

    #[test]
    fn someone_else_can_take_over_a_controller() {
        let mut s = three();
        press(&mut s, 1, Action::Down, 1.0);
        play(&mut s);
        asks(&mut s, 1, Some(1), 10.0);
        assert_eq!(cards(&s)[0], "Ann *");
        press(&mut s, 1, Action::Right, 11.0);
        press(&mut s, 1, Action::Activate, 11.1);
        let a = told(&mut s).unwrap();
        let fx = done(&mut s, a, 12.0);
        assert!(fx.contains(&Effect::Come("2".into())), "the dashboard is that of whoever has the controller");
        come(&mut s, Some("2".into()), 12.0);
        assert_eq!((s.seat(1), s.here(), &s.xbox.players[..]), (Some("2"), Some("2"), &["2".to_string()][..]));
    }

    #[test]
    fn when_xenia_does_not_listen_its_own_window_is_left_to_the_player() {
        let mut s = two();
        play(&mut s);
        asks(&mut s, 1, Some(3), 10.0);
        press(&mut s, 3, Action::Activate, 11.0);
        assert!(told(&mut s).is_some());
        s.xbox_event(Event::Answered { target: X.into(), now: Err("no".into()) }, 12.0);
        assert_eq!((s.guide_rows().len(), s.seat(3)), (1, None));
        assert!(s.join_failed() && s.power_note().contains("Xenia") && s.to_hold() == [GAME]);
        press(&mut s, 3, Action::Activate, 13.0);
        assert!(s.joining.is_none() && s.to_hold().is_empty() || s.guide.as_ref().is_some_and(|g| g.closing.is_some()));
        s.tick(14.0);
        assert!(s.guide.is_none() && told(&mut s).is_none());
    }

    #[test]
    fn it_waits_until_the_game_is_in_front() {
        let mut s = two();
        play(&mut s);
        s.game_asks(1, Some(3), 9.0);
        s.ask_for_game(Some(5), 10.0);
        assert!(s.guide.is_none(), "another program is");
        s.guide_press(true, 10.0);
        s.ask_for_game(Some(GAME), 11.0);
        assert!(s.joining.is_none(), "someone looks at their Guide");
        s.close_guide(true, 12.0);
        s.tick(13.0);
        s.ask_for_game(Some(GAME), 13.0);
        assert!(s.joining.is_some() && s.asked.is_none());
        // Something else comes to the front: Xenia's window is still there.
        s.put_guide_away(false, 14.0);
        s.tick(15.0);
        assert!(s.joining.is_none() && told(&mut s).is_none());
        asks(&mut s, 1, Some(3), 15.1);
        assert!(s.joining.is_none() && s.asked.is_none(), "it goes on asking for that window");
        // The game ends while it is asked.
        asks(&mut s, 1, Some(3), 20.0);
        s.xbox_event(Event::Ended { target: X.into(), code: Some(0), seconds: 500 }, 21.0);
        s.tick(22.0);
        assert!(s.joining.is_none() && s.guide.is_none());
        asks(&mut s, 1, Some(3), 23.0);
        assert!(s.joining.is_none() && s.asked.is_none(), "there is no game");
    }

    #[test]
    fn whoever_plays_with_the_keyboard_is_known() {
        let mut s = three();
        s.set_pads(crate::pad::first([None; 4]), 0.5);
        play(&mut s);
        s.xbox.players = vec!["2".into()];
        asks(&mut s, 1, None, 10.0);
        assert_eq!((&cards(&s)[..2], s.join_pad()), (&["Ben *".to_string(), "Ann".into()][..], None));
        s.input(Action::Right, 11.0);
        s.input(Action::Activate, 11.1);
        let a = told(&mut s).unwrap();
        assert_eq!(who(&a), [(0, "Ann")]);
        done(&mut s, a, 12.0);
        assert_eq!(s.xbox.players, [ANN], "there is one keyboard");
    }

    #[test]
    fn whoever_plays_with_the_keyboard_counts_when_a_game_for_more_asks() {
        // Ann has the first place in the game, so that is not for whoever has controller 1.
        for (pressed, wanted, asked) in [(Some(1), 2, vec![2]), (Some(3), 2, vec![3]), (None, 2, vec![2]), (Some(1), 4, vec![2, 3])] {
            let mut s = three();
            play(&mut s);
            assert!(s.xbox.players == [ANN] && s.pad_of(ANN).is_none());
            asks(&mut s, wanted, pressed, 10.0);
            let j = s.joining.as_ref().unwrap();
            let all: Vec<u8> = [j.pad].iter().chain(&j.pads).flatten().copied().collect();
            assert_eq!(all, asked, "{pressed:?} {wanted}");
        }
    }

    #[test]
    fn many_people_are_in_two_rows() {
        let mut s = two();
        play(&mut s);
        let at = |s: &State| s.guide.as_ref().unwrap().row();
        for i in 4..=8 {
            s.people.list.push(crate::people::Person { id: i.to_string(), name: format!("P{i}"), ..Default::default() });
        }
        asks(&mut s, 1, Some(3), 10.0);
        // Eight people and a plus: six above, and three below. The first two play already.
        assert_eq!((s.join_cards().len(), at(&s)), (9, 2));
        for (i, (a, to)) in [(Action::Up, 2), (Action::Down, 8), (Action::Down, 8), (Action::Right, 8), (Action::Left, 7), (Action::Up, 1), (Action::Left, 0), (Action::Left, 0), (Action::Down, 6), (Action::Left, 5), (Action::Down, 8)].into_iter().enumerate() {
            press(&mut s, 3, a, 11.0 + i as f64);
            assert_eq!(at(&s), to, "{a:?} {i}");
        }
        s.put_guide_away(false, 30.0);
        s.tick(33.0);
        for i in 9..=MOST {
            s.people.list.push(crate::people::Person { id: i.to_string(), name: format!("P{i}"), ..Default::default() });
        }
        asks(&mut s, 1, Some(3), 34.0);
        assert!(s.join_cards().len() == MOST && !cards(&s).contains(&"Create Profile".to_string()), "there is no place for more");
    }

    #[test]
    fn the_mouse_finds_every_card() {
        use crate::{scene::hit, state::Hit};
        let mut s = two();
        play(&mut s);
        asks(&mut s, 1, Some(3), 10.0);
        let mut seen: Vec<usize> = (0..1280).step_by(5).filter_map(|x| hit(&s, f64::from(x), 330.0, 12.0)).map(|h| if let Hit::GuideRow(i) = h { i } else { panic!("{h:?}") }).collect();
        seen.dedup();
        assert_eq!(seen, [0, 1, 2, 3]);
        assert_eq!(hit(&s, 640.0, 60.0, 12.0), None);
        s.click(Hit::GuideRow(3), 13.0);
        assert!(s.join_typing());
        press(&mut s, 3, Action::Back, 14.0);
        s.click(Hit::GuideRow(2), 15.0);
        assert!(told(&mut s).is_some() && hit(&s, 640.0, 330.0, 16.0).is_none());
    }
}
