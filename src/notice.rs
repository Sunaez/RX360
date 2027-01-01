//! Messages at the bottom of the screen, which open and close the way those of the Xbox 360 did: a circle
//! with the ring of light that widens until there is room for the words. There are two kinds. An answer to
//! what the user just did takes the place of the one before it. News, such as an achievement, waits for
//! its turn, makes a sound, and can also be seen over a game.
use crate::{
    achievements::Grade,
    anim::{Ease, linear, pace},
    audio::Sound,
    scene::settle,
    state::{State, Wake},
};

/// As many players as a PC has room for, so the ring has an arc for each, where the console had four.
pub const PLAYERS: usize = 8;

/// How long news takes to open, stays, and takes to close.
const NEWS: [f64; 3] = [1.0, 4.5, 0.67];
/// The same for an answer, which nobody should have to wait for.
const ANSWER: [f64; 3] = [0.40, 2.40, 0.32];
/// News stays at least this long when an answer is waiting.
const HURRIED: f64 = 1.5;
/// How long it takes to become as wide as new words need.
const RESIZE: f64 = 0.18;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum About {
    Answer,
    /// The controller with this number, from 1.
    Pad(u8),
    /// With the player who unlocked it, if that is known.
    Achievement(Option<u8>),
    /// Something the PS3 gives a trophy for, and of what kind.
    Trophy(Option<Grade>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub about: About,
    pub title: String,
    /// A second line, or nothing.
    pub text: String,
    at: f64,
    hold: f64,
    /// What it said before, and until when that could be seen.
    pub was: Option<(String, f64)>,
}

/// What can be seen of a notice at some moment, each from 0 to about 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// The size of the circle.
    pub circle: f64,
    /// How far it has widened.
    pub open: f64,
    pub words: f64,
    /// The ring of light: 0 before it goes on, and more than 1 while it flashes.
    pub light: f64,
}

impl Notice {
    fn new(about: About, title: String, text: String) -> Self {
        // A long answer takes longer to read.
        let more = (title.chars().count() as f64 - 40.0).clamp(0.0, 60.0) * 0.04;
        let hold = if about == About::Answer { ANSWER[1] + more } else { NEWS[1] };
        Self { about, title, text, at: 0.0, hold, was: None }
    }

    pub fn pad(number: usize, title: String) -> Self {
        Self::new(About::Pad(number as u8), title, String::new())
    }

    pub fn achievement(player: Option<u8>, name: &str, score: Option<u32>) -> Self {
        let text = score.map_or_else(|| name.to_string(), |n| format!("{n}G - {name}"));
        Self::new(About::Achievement(player), crate::lang::tr("Achievement unlocked").into_owned(), text)
    }

    pub fn trophy(grade: Option<Grade>, name: &str) -> Self {
        let text = grade.map_or_else(|| name.to_string(), |g| format!("{} - {name}", crate::lang::tr(g.name())));
        Self::new(About::Trophy(grade), crate::lang::tr("Achievement unlocked").into_owned(), text)
    }

    pub fn is_news(&self) -> bool {
        self.about != About::Answer
    }

    /// Opening and closing go at the pace of everything else. Reading does not.
    fn times(&self) -> [f64; 3] {
        let [open, _, close] = if self.is_news() { NEWS } else { ANSWER };
        [open / pace(), self.hold, close / pace()]
    }

    fn ends(&self) -> f64 {
        self.at + self.times().iter().sum::<f64>()
    }

    pub fn look(&self, now: f64) -> Look {
        let [open, hold, close] = self.times();
        let t = now - self.at;
        if t < open {
            let part = |a: f64, b: f64| ((t / open - a) / (b - a)).clamp(0.0, 1.0);
            // First only the circle, then its light goes on, and then it makes room for the words.
            let light = if part(0.18, 0.32) < 1.0 { 1.8 * part(0.18, 0.32) } else { 1.8 - 0.8 * Ease::CubicOut.at(part(0.32, 0.85)) };
            return Look { circle: settle(part(0.0, 0.26)), open: settle(part(0.38, 1.0)), words: part(0.68, 0.92), light };
        }
        let u = if t < open + hold { 0.0 } else if close > 0.0 { ((t - open - hold) / close).min(1.0) } else { 1.0 };
        let part = |a: f64, b: f64| 1.0 - ((u - a) / (b - a)).clamp(0.0, 1.0);
        Look { circle: 1.0 - (1.0 - part(0.7, 1.0)).powi(2), open: part(0.1, 0.75).powi(2) * (3.0 - 2.0 * part(0.1, 0.75)), words: part(0.0, 0.3), light: 1.0 }
    }

    /// How far it is from the size it had for the words before to that for these.
    pub fn resized(&self, now: f64) -> f64 {
        self.was.as_ref().map_or(1.0, |w| Ease::CubicOut.at(linear(now - (w.1 - RESIZE), RESIZE)))
    }

    /// When it has to be drawn next.
    fn wake(&self, now: f64) -> Wake {
        let [open, hold, _] = self.times();
        let still = now >= self.at + open && now < self.at + open + hold && self.was.as_ref().is_none_or(|w| now >= w.1);
        if still { Wake::At(self.at + open + hold) } else { Wake::Now }
    }
}

impl State {
    /// Answer what the user did.
    pub fn say(&mut self, msg: impl Into<String>, now: f64) {
        self.notices_tick(now);
        let mut new = Notice::new(About::Answer, crate::lang::maybe(&msg.into()), String::new());
        match &mut self.toast {
            Some(t) if t.is_news() => {
                t.hold = t.hold.min((now - t.at - t.times()[0]).max(HURRIED));
                self.waiting.retain(Notice::is_news);
                return self.waiting.push_front(new);
            }
            Some(t) if now < t.at + t.times()[0] + t.hold => {
                let open = t.times()[0];
                // One that is opening goes on with that.
                new.at = t.at.max(now - open);
                new.was = (now >= t.at + open).then(|| (std::mem::take(&mut t.title), now + RESIZE));
            }
            _ => new.at = now,
        }
        self.toast = Some(new);
    }

    /// Tell of something that happened by itself.
    pub fn announce(&mut self, new: Notice, now: f64) {
        self.notices_tick(now);
        if !self.settings.notices || !self.noticed {
            return;
        }
        // A loose cable has only one thing to say in the end.
        self.waiting.retain(|n| !(matches!(n.about, About::Pad(_)) && n.about == new.about));
        self.waiting.push_back(new);
        self.notices_tick(now);
    }

    /// Go on to the next one if it is time for that. Returns whether there is something new to see.
    pub fn notices_tick(&mut self, now: f64) -> bool {
        if self.toast.as_ref().is_some_and(|t| now < t.ends()) {
            return false;
        }
        let next = self.waiting.pop_front().map(|n| Notice { at: now, ..n });
        if next.as_ref().is_some_and(Notice::is_news) {
            self.play(Sound::Notice);
        }
        let new = next.is_some() || self.toast.is_some();
        self.toast = next;
        new
    }

    /// Whether there is news to be seen, now or in a moment.
    pub fn has_news(&self) -> bool {
        self.toast.iter().chain(&self.waiting).any(Notice::is_news)
    }

    /// Whether the message on the screen is news.
    pub fn shows_news(&self) -> bool {
        self.toast.as_ref().is_some_and(Notice::is_news)
    }

    /// Whether anyone could see a message. News that nobody saw is old by the time they are back, and nobody
    /// wants any once it is turned off.
    pub fn set_noticed(&mut self, yes: bool) {
        let yes = yes && self.settings.notices;
        self.noticed = yes;
        if !yes {
            self.waiting.retain(|n| !n.is_news());
            self.toast.take_if(|t| t.is_news());
        }
    }

    /// Making its window took a moment: play the opening from its first frame. One that was open somewhere
    /// else already just stays open.
    pub fn restart_notice(&mut self, now: f64) {
        if let Some(t) = self.toast.as_mut().filter(|t| now < t.at + t.times()[0]) {
            t.at = now;
        }
    }

    pub fn notice_wake(&self, now: f64) -> Wake {
        self.toast.as_ref().map_or(Wake::Never, |t| t.wake(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        anim::set_pace,
        state::{Effect, Layout, Settings},
    };

    fn state() -> State {
        let mut s = State::new(Layout::built_in(), Settings::default(), 0.0);
        s.take_effects();
        s
    }
    fn title(s: &State) -> &str {
        s.toast.as_ref().map_or("", |t| &t.title)
    }
    fn chimes(s: &mut State) -> usize {
        s.take_effects().iter().filter(|e| **e == Effect::Play(Sound::Notice)).count()
    }

    #[test]
    fn it_opens_from_a_circle_and_closes_into_one() {
        let n = Notice { at: 10.0, ..Notice::achievement(Some(1), "Landfall", Some(20)) };
        assert_eq!((&*n.title, &*n.text), ("Achievement unlocked", "20G - Landfall"));
        assert_eq!(n.look(10.0), Look { circle: 0.0, open: 0.0, words: 0.0, light: 0.0 });
        let full = Look { circle: 1.0, open: 1.0, words: 1.0, light: 1.0 };
        assert_eq!((n.look(11.01), n.look(15.2)), (full, full));
        let gone = n.look(n.ends());
        assert!(gone.circle.abs() < 1e-9 && gone.open.abs() < 1e-9 && gone.words.abs() < 1e-9, "{gone:?}");
        let all: Vec<Look> = (0..=600).map(|i| n.look(10.0 + i as f64 / 100.0)).collect();
        assert!(all.iter().any(|l| l.open > 1.02), "a little too wide at first");
        assert!(all.iter().all(|l| l.open < 1.1 && l.circle < 1.1 && l.open > -1e-9), "but not by much");
        assert!(all.iter().any(|l| l.light > 1.5) && all.iter().all(|l| l.open == 0.0 || l.light >= 1.0), "the light goes on before it opens");
        assert!(all.iter().all(|l| l.words == 0.0 || l.open > 0.5), "no words without room for them");
    }

    #[test]
    fn another_window_does_not_start_it_again() {
        let mut s = state();
        s.announce(Notice::achievement(Some(1), "Landfall", None), 10.0);
        s.restart_notice(10.3);
        assert_eq!(s.toast.as_ref().unwrap().at, 10.3);
        s.restart_notice(13.0);
        assert_eq!(s.toast.as_ref().unwrap().at, 10.3, "it was open already");
    }

    #[test]
    fn it_only_draws_while_something_moves() {
        let n = Notice { at: 10.0, ..Notice::pad(1, "x".into()) };
        assert_eq!((n.wake(10.9), n.wake(11.1), n.wake(15.6)), (Wake::Now, Wake::At(15.5), Wake::Now));
    }

    #[test]
    fn without_movement_it_is_there_at_once_and_just_as_long() {
        set_pace(f64::INFINITY);
        let n = Notice { at: 10.0, ..Notice::pad(1, "x".into()) };
        let (first, last, ends) = (n.look(10.0), n.look(14.4), n.ends());
        set_pace(1.0);
        assert_eq!((first.open, first.words, last.words, ends), (1.0, 1.0, 1.0, 14.5));
    }

    #[test]
    fn news_waits_for_its_turn_and_each_makes_a_sound() {
        let mut s = state();
        s.announce(Notice::achievement(Some(1), "One", Some(5)), 1.0);
        s.announce(Notice::achievement(Some(1), "Two", Some(10)), 1.1);
        assert_eq!((s.toast.as_ref().unwrap().text.clone().as_str(), chimes(&mut s)), ("5G - One", 1));
        assert!(!s.notices_tick(6.0));
        assert!(s.notices_tick(7.2));
        assert_eq!((s.toast.as_ref().unwrap().text.clone().as_str(), chimes(&mut s)), ("10G - Two", 1));
        s.notices_tick(13.4);
        assert!(s.toast.is_none() && !s.has_news() && s.notice_wake(13.4) == Wake::Never);
    }

    #[test]
    fn answers_take_each_others_place_and_do_not_wait_long() {
        let mut s = state();
        s.say("one", 1.0);
        s.say("two", 1.1);
        assert_eq!((title(&s), s.toast.as_ref().unwrap().at), ("two", 1.0), "it goes on opening");
        s.say("three", 2.0);
        let t = s.toast.as_ref().unwrap();
        assert_eq!((t.look(2.0), t.was.as_ref().unwrap().0.as_str()), (Look { circle: 1.0, open: 1.0, words: 1.0, light: 1.0 }, "two"), "it stays open");
        assert!(t.resized(2.0) < 0.01 && t.resized(2.2) == 1.0);
        assert_eq!(chimes(&mut s), 0);
        s.announce(Notice::pad(2, "pad".into()), 2.1);
        assert_eq!(title(&s), "three", "it can be read first");
        s.notices_tick(5.0);
        assert_eq!(title(&s), "pad");
        s.say("four", 5.1);
        s.say("five", 5.2);
        assert_eq!(title(&s), "pad");
        s.notices_tick(8.2);
        assert_eq!(title(&s), "five", "sooner than the news would have ended, and only the last one");
        s.say("six", 50.0);
        assert_eq!((title(&s), s.toast.as_ref().unwrap().at), ("six", 50.0));
    }

    #[test]
    fn a_loose_cable_does_not_fill_the_queue() {
        let mut s = state();
        for i in 0..9 {
            s.announce(Notice::pad(1, format!("{i}")), 1.0);
        }
        s.announce(Notice::pad(2, "other".into()), 1.0);
        assert_eq!((title(&s), s.waiting.iter().map(|n| &*n.title).collect::<Vec<_>>()), ("0", vec!["8", "other"]));
    }

    #[test]
    fn news_can_be_turned_off_and_is_not_kept_for_later() {
        let mut s = state();
        s.settings.notices = false;
        s.announce(Notice::pad(1, "x".into()), 1.0);
        s.say("still answers", 1.0);
        assert_eq!((title(&s), s.waiting.len()), ("still answers", 0));
        s.settings.notices = true;
        s.announce(Notice::pad(1, "x".into()), 1.0);
        s.set_noticed(false);
        assert!(!s.has_news() && title(&s) == "still answers");
        s.announce(Notice::pad(1, "x".into()), 2.0);
        assert!(!s.has_news() && chimes(&mut s) == 0);
    }

    #[test]
    fn turning_it_off_also_ends_what_is_there_already() {
        let mut s = state();
        s.announce(Notice::pad(1, "seen".into()), 1.0);
        s.announce(Notice::pad(2, "waiting".into()), 1.0);
        s.settings.notices = false;
        s.set_noticed(true);
        assert!(!s.has_news() && s.toast.is_none());
    }
}
