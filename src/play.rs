//! What happens after something is opened: the launch screen, going back to what is open already,
//! closing it, and the dashboard coming back when it ends.
use crate::{
    audio::Sound,
    lists::{Answer, Question},
    library::Source,
    looks::Pause,
    state::{Action, Effect, Ref, State, What},
    t,
};

/// A game or app that has windows, the one used last first. A game Steam is still starting has none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Open {
    pub title: String,
    /// Nothing for a game that is not in the library.
    pub target: Option<String>,
    pub app: bool,
    /// Its program has windows of other things too, such as the browser a website is in.
    pub shared: bool,
    pub windows: Vec<isize>,
}

/// The launch screen.
#[derive(Clone, Debug)]
pub struct Starting {
    pub title: String,
    pub target: String,
    pub app: bool,
    pub opened: f64,
    /// Since when it has been fading away.
    pub leaving: Option<f64>,
    /// Windows with questions that were brought to the front.
    helped: Vec<isize>,
}

/// What was opened from here last.
#[derive(Clone, Debug)]
struct Playing {
    title: String,
    target: Option<String>,
    app: bool,
    since: f64,
    /// Its window has been there.
    seen: bool,
    /// Nothing else was used after it.
    front: bool,
    gone: Option<f64>,
    /// The dashboard has come back.
    over: bool,
}

#[derive(Clone, Debug)]
struct Closing {
    what: Open,
    at: f64,
    asked: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Play {
    pub open: Vec<Open>,
    /// The windows of browsers, with their titles.
    pub titles: Vec<(isize, String)>,
    pub starting: Option<Starting>,
    playing: Option<Playing>,
    closing: Option<Closing>,
    /// The window the Guide was opened over.
    pub front: Option<isize>,
    /// The targets of what was in front since the dashboard was there, the latest first.
    used: Vec<String>,
}

pub const STARTING_IN: f64 = 0.35;
pub const STARTING_OUT: f64 = 0.30;
/// After this long, the launch screen says how to leave it.
pub const HINT: f64 = 12.0;
/// Not everything can be recognised once it is open, so the launch screen does not wait forever.
const PATIENCE: (f64, f64) = (150.0, 9.0);
/// A program that is asked to close gets this long before the user is asked about it.
const CLOSING: f64 = 7.0;

impl Open {
    pub(crate) fn is(&self, title: &str, target: Option<&str>) -> bool {
        match (&self.target, target) {
            (Some(a), Some(b)) => a == b,
            _ => self.title == title,
        }
    }
}

impl Play {
    /// The same app goes by another target from now on.
    pub(crate) fn rename(&mut self, from: &str, to: &str) {
        let open = self.open.iter_mut().filter_map(|o| o.target.as_mut());
        let playing = self.playing.as_mut().and_then(|p| p.target.as_mut());
        open.chain(playing).chain(&mut self.used).filter(|t| *t == from).for_each(|t| *t = to.into());
    }
}

impl State {
    /// What is open of this game or app.
    pub fn open_as(&self, target: &str) -> Option<&Open> {
        self.live.open.iter().find(|o| o.target.as_deref() == Some(target))
    }

    /// This window is in front now.
    pub fn used(&mut self, window: isize) {
        let Some(t) = self.live.open.iter().find(|o| o.windows.contains(&window)).and_then(|o| o.target.clone()) else { return };
        if self.live.used.first() != Some(&t) {
            self.live.used.retain(|u| *u != t);
            self.note_used(&t);
            self.live.used.insert(0, t);
            self.live.used.truncate(20);
        }
    }

    /// The game or app that is in use: of those that are still open, the one that was in front last.
    pub fn active(&self) -> Option<Ref> {
        self.live.used.iter().filter(|t| self.open_as(t).is_some()).filter_map(|t| self.find(t)).find(|&r| !self.is_hidden(self.item(r)))
    }

    /// The game to go back to.
    pub fn open_game(&self) -> Option<&Open> {
        self.live.open.iter().find(|o| !o.app && !o.windows.is_empty())
    }

    /// A game is being played, or has only just ended.
    pub fn playing_game(&self) -> bool {
        self.xbox.running.is_some() || self.ps2.running.is_some() || self.ps3.running.is_some() || self.open_game().is_some() || self.live.playing.as_ref().is_some_and(|p| !p.app)
    }

    /// Whether the game being played is also in front, and not a browser for example. `in_front` tells that of
    /// a window. As long as no window of a game is known, it is taken to be.
    pub fn playing_in_front(&self, in_front: impl Fn(isize) -> bool) -> bool {
        let mut windows = self.live.open.iter().filter(|o| !o.app).flat_map(|o| &o.windows).peekable();
        self.playing_game() && (windows.peek().is_none() || windows.any(|&w| in_front(w)))
    }

    /// The windows of the games that are to stand still while the Guide or the dashboard has the controllers.
    /// Not while one is starting or closing: it could never get done.
    pub fn to_hold(&self) -> Vec<isize> {
        // Xenia's own window would take every button that is pressed over it.
        let asks = self.joining.is_some();
        let which = self.settings.pause;
        if which == Pause::Off && !asks || self.join_busy() || self.live.closing.is_some() || self.live.starting.as_ref().is_some_and(|s| s.leaving.is_none()) {
            return vec![];
        }
        let xbox = |o: &Open| self.xbox.running.as_ref().is_some_and(|r| o.target.as_deref() == Some(&r.0));
        // PCSX2 and RPCS3 stand still by themselves when they are not in front. Held from outside they could not finish
        // saving.
        let calm = |o: &Open| o.target.as_deref().is_some_and(|t| crate::ps2::menu::is_ps2(t) || crate::ps3::menu::is_ps3(t));
        let games = self.live.open.iter().filter(|o| !o.app && !o.shared && !calm(o));
        games.filter(|o| if xbox(o) { !self.xbox_ending() } else { which == Pause::All }).flat_map(|o| o.windows.clone()).collect()
    }

    /// The app the Guide is over, or the last one that was opened from here.
    pub fn open_app(&self) -> Option<&Open> {
        let mine = |o: &&Open| self.live.playing.as_ref().is_some_and(|p| o.is(&p.title, p.target.as_deref()));
        let app = |o: &&Open| o.app && !o.windows.is_empty();
        self.in_front().filter(app).or_else(|| self.live.open.iter().filter(app).find(mine))
    }

    /// What the Guide was opened over, if it is known.
    pub fn in_front(&self) -> Option<&Open> {
        self.live.front.and_then(|w| self.live.open.iter().find(|o| o.windows.contains(&w)))
    }

    /// Whether to look more often at what is open.
    pub fn busy(&self) -> bool {
        self.live.starting.is_some() || self.live.closing.is_some() || self.live.playing.as_ref().is_some_and(|p| !p.seen || p.gone.is_some())
    }

    /// Open a game or app, or go to it if it is open already.
    pub(crate) fn launch(&mut self, r: Ref, now: f64) {
        let g = self.item(r);
        let (title, target) = (g.title.clone(), g.target.clone());
        match self.open_as(&target).cloned() {
            Some(o) if o.windows.is_empty() => {
                // Steam is still busy with it. Asking again would not help.
                self.remember(&target);
                self.begin(&title, &target, r.app, now);
            }
            Some(o) => {
                self.remember(&target);
                self.enter(o, now);
            }
            None => self.start(r, now),
        }
    }

    /// Open it even if it is open already.
    pub(crate) fn start(&mut self, r: Ref, now: f64) {
        let g = self.item(r).clone();
        if g.target == crate::state::YOUTUBE {
            return self.youtube(now);
        }
        if g.source == Source::Xbox {
            return self.start_xbox(r, now);
        }
        if g.source == Source::Ps2 {
            return self.start_ps2(r, now);
        }
        if g.source == Source::Ps3 {
            return self.start_ps3(r, now);
        }
        self.remember(&g.target);
        let what = match (r.app, g.source) {
            (false, _) => What::Game,
            (true, Source::Web) => What::Site,
            (true, _) => What::App,
        };
        self.fx.push(Effect::Open { target: g.target.clone(), args: g.args, what });
        self.begin(&g.title, &g.target, r.app, now);
    }

    /// Something is on its way.
    pub(crate) fn begin(&mut self, title: &str, target: &str, app: bool, now: f64) {
        let p = &mut self.live;
        p.playing = Some(Playing { title: title.into(), target: Some(target.into()), app, since: now, seen: false, front: true, gone: None, over: false });
        if self.settings.launch_screen {
            p.starting = Some(Starting { title: title.into(), target: target.into(), app, opened: now, leaving: None, helped: vec![] });
            return;
        }
        self.say(t!("Starting {}", title), now);
        if !app && self.settings.minimise_on_launch {
            self.fx.push(Effect::Hide);
        }
    }

    /// Go to something that is open.
    pub(crate) fn enter(&mut self, o: Open, now: f64) {
        let Some(&window) = o.windows.first() else { return };
        self.fx.push(Effect::Enter { window, hide: !o.app && self.settings.minimise_on_launch });
        self.live.playing = Some(Playing { title: o.title, target: o.target, app: o.app, since: now - 1e4, seen: true, front: true, gone: None, over: false });
    }

    /// It could not be opened after all.
    pub fn launch_failed(&mut self) {
        (self.live.starting, self.live.playing) = (None, None);
    }

    /// What was to be opened is not on this PC any more. Liner and YouTube can be got again.
    pub fn launch_gone(&mut self, now: f64) {
        let gone = self.live.playing.take();
        self.launch_failed();
        let Some(p) = gone else { return };
        if p.target.as_deref() == Some(crate::state::YOUTUBE) {
            self.tube.installed = None;
            self.ask_youtube(now);
        } else if p.app && p.title.eq_ignore_ascii_case(crate::liner::NAME) {
            self.ask_liner(now);
        } else {
            let (title, target) = (p.title, p.target.unwrap_or_default());
            let list = if p.app { &self.apps } else { &self.games };
            let mine = self.book.pins.contains(&target) || list.iter().any(|g| g.target == target && g.source == Source::Own);
            if !mine {
                return self.say(t!("{} was not found. It may have been uninstalled.", title), now);
            }
            // It would stay where the user has put it.
            self.question = Some(Question {
                title: t!("{} was not found", title),
                text: t!("It may have been uninstalled. Take it off the dashboard? Nothing on your PC is deleted."),
                answers: vec![("Remove", Answer::Remove { app: p.app, target }), ("Keep it", Answer::Nothing)],
                sel: 1,
                opened: now,
            });
        }
    }

    /// Whether what was opened from here last is this, and has had a window.
    pub(crate) fn was_seen(&self, target: &str) -> bool {
        self.live.playing.as_ref().is_some_and(|p| p.seen && p.target.as_deref() == Some(target))
    }

    /// For how long the window of what was opened last has been gone.
    pub(crate) fn gone_for(&self, target: &str, now: f64) -> Option<f64> {
        let p = self.live.playing.as_ref().filter(|p| p.seen && p.target.as_deref() == Some(target))?;
        p.gone.map(|t| now - t)
    }

    /// It is still on its way, and its window is yet to come.
    pub(crate) fn still_coming(&mut self, target: &str, now: f64) {
        if let Some(p) = self.live.playing.as_mut().filter(|p| !p.seen && p.target.as_deref() == Some(target)) {
            p.since = now;
        }
    }

    /// What was opened from here last: its title, its target, and whether it is an app.
    pub fn launched(&self) -> Option<(String, String, bool)> {
        let p = self.live.playing.as_ref()?;
        Some((p.title.clone(), p.target.clone()?, p.app))
    }

    pub(crate) fn leave_starting(&mut self, now: f64) {
        if let Some(s) = self.live.starting.as_mut().filter(|s| s.leaving.is_none()) {
            s.leaving = Some(now);
        }
    }

    /// The launch screen has the buttons to itself.
    pub(crate) fn starting_input(&mut self, a: Action, now: f64) {
        if a == Action::Back && self.live.starting.as_ref().is_some_and(|s| s.leaving.is_none()) {
            self.play(Sound::Back);
            self.leave_starting(now);
        }
    }

    pub(crate) fn play_tick(&mut self, now: f64) {
        let Some(s) = &self.live.starting else { return };
        let patience = if s.app { PATIENCE.1 } else { PATIENCE.0 };
        if s.leaving.is_some_and(|t| now >= t + STARTING_OUT) {
            self.live.starting = None;
        } else if now > s.opened + patience && !self.prepares_ps3(&s.target) {
            self.leave_starting(now);
        }
    }

    /// The PC was looked at again. `asking` is a window with a question about the game being
    /// started, and `elsewhere` whether another program is in front.
    pub fn set_open(&mut self, mut open: Vec<Open>, asking: Option<isize>, elsewhere: bool, now: f64) {
        // Nothing else keeps the time while the dashboard is out of sight.
        self.play_tick(now);
        // RPCS3 may have a window before the game has begun.
        open.retain(|o| !o.target.as_deref().is_some_and(|t| self.prepares_ps3(t)));
        self.live.open = open;
        self.follow_starting(asking, elsewhere, now);
        self.follow_playing(now);
        self.follow_closing(now);
    }

    fn follow_starting(&mut self, asking: Option<isize>, elsewhere: bool, now: f64) {
        let Some(s) = self.live.starting.as_mut().filter(|s| s.leaving.is_none()) else { return };
        let there = self.live.open.iter().find(|o| o.is(&s.title, Some(&s.target)) && !o.windows.is_empty()).cloned();
        if let Some(o) = there {
            // Its first windows are often small ones that go again at once.
            if now > s.opened + 0.8 {
                self.enter(o, now);
                if let Some((s, p)) = self.live.starting.as_ref().zip(self.live.playing.as_mut()) {
                    p.since = s.opened;
                }
                self.leave_starting(now);
            }
        } else if let Some(w) = asking.filter(|w| now > s.opened + 3.0 && !s.helped.contains(w)) {
            s.helped.push(w);
            self.fx.push(Effect::Enter { window: w, hide: false });
        } else if s.app && elsewhere && now > s.opened + 1.5 {
            // It is open, whatever it is called.
            self.leave_starting(now);
        }
    }

    fn follow_playing(&mut self, now: f64) {
        let hide = self.settings.minimise_on_launch;
        let Some(p) = &mut self.live.playing else { return };
        let mut windows = self.live.open.iter().filter(|o| !o.windows.is_empty());
        let at = windows.clone().position(|o| o.is(&p.title, p.target.as_deref()));
        if let Some(at) = at {
            let window = windows.nth(at).map_or(0, |o| o.windows[0]);
            // Some games close their first window and open another much later.
            if std::mem::take(&mut p.over) {
                self.fx.push(Effect::Enter { window, hide: !p.app && hide });
            }
            (p.seen, p.front, p.gone) = (true, at == 0, None);
            return;
        }
        if !p.seen {
            // It never showed up, or could not be recognised.
            if now > p.since + 400.0 {
                self.live.playing = None;
            }
            return;
        }
        let gone = *p.gone.get_or_insert(now);
        if p.over {
            if now > gone + 60.0 {
                self.live.playing = None;
            }
            return;
        }
        let steam_says = self.live.open.iter().any(|o| o.is(&p.title, p.target.as_deref()));
        let wait = if steam_says { 20.0 } else if now < p.since + 90.0 { 5.0 } else { 1.5 };
        if now >= gone + wait {
            p.over = true;
            let back = p.front && self.settings.come_back && self.live.closing.is_none();
            p.front = false;
            if back {
                self.fx.push(Effect::ShowLauncher);
            }
        }
    }

    fn follow_closing(&mut self, now: f64) {
        let Some(c) = &mut self.live.closing else { return };
        let still = self.live.open.iter().find(|o| o.is(&c.what.title, c.what.target.as_deref()) && !o.windows.is_empty()).cloned();
        let Some(o) = still else {
            let title = std::mem::take(&mut c.what.title);
            (self.live.closing, self.live.playing) = (None, None);
            // It may have closed while that was being asked.
            if self.question.as_ref().is_some_and(|q| q.answers.iter().any(|a| a.1 == Answer::StopWaiting)) {
                self.question = None;
            }
            return self.say(t!("{} is closed", title), now);
        };
        if now > c.at + CLOSING && !c.asked {
            c.asked = true;
            let mut answers = vec![("Go to it", Answer::GoTo(o.clone())), ("Leave it open", Answer::StopWaiting)];
            let mut text = "It may be asking you something, such as whether to save.";
            // Ending a browser would take all of its other windows with it.
            if !o.shared {
                answers.insert(1, ("End it now", Answer::End(o.clone())));
                text = "It may be asking you something, such as whether to save. If you end it now, anything that is not saved is lost.";
            }
            self.question = Some(Question {
                title: t!("{} is still open", o.title),
                text: crate::lang::tr(text).into_owned(),
                answers,
                sel: 0,
                opened: now,
            });
        }
    }

    /// The dashboard was left, so it does not come back by itself when what was opened from it ends.
    pub(crate) fn stop_following(&mut self) {
        (self.live.starting, self.live.playing) = (None, None);
    }

    /// Close something that is open. A game may have progress to lose, so that is asked about first.
    pub(crate) fn ask_close(&mut self, o: Open, now: f64) {
        if o.app {
            return self.close_now(o, now);
        }
        self.ask_in_window(o, now);
    }

    /// What an answer says. Those that close something name it.
    pub fn answer_label(&self, (label, what): &(&'static str, Answer)) -> String {
        match (what, &self.xbox.running) {
            (Answer::Close(o), _) => t!("Close {}", o.title),
            (Answer::Xbox(crate::xbox::menu::Say::Stop(_)), Some((_, title))) => t!("Close {}", title),
            (Answer::Ps2(crate::ps2::menu::Say::Stop(_)), _) => t!("Close {}", self.ps2.running.as_ref().map_or("", |r| &r.1)),
            (Answer::Ps3(crate::ps3::menu::Say::Stop(_)), _) => t!("Close {}", self.ps3.running.as_ref().map_or("", |r| &r.1)),
            _ => crate::lang::tr(label).into_owned(),
        }
    }

    pub(crate) fn close_now(&mut self, o: Open, now: f64) {
        self.say(t!("Closing {}", o.title), now);
        self.meant_to_close(o.target.as_deref(), true);
        // A PS2 or PS3 game may be saving, which only its own thread sees to.
        if !self.close_ps2(o.target.as_deref()) && !self.close_ps3(o.target.as_deref()) {
            self.fx.push(Effect::Close(o.windows.clone()));
        }
        self.live.closing = Some(Closing { what: o, at: now, asked: false });
    }

    pub(crate) fn end_now(&mut self, o: Open, now: f64) {
        if self.close_ps2(o.target.as_deref()) {
            self.fx.push(Effect::Ps2(crate::ps2::work::Ask::Stop(o.target.clone().unwrap_or_default())));
        } else if self.close_ps3(o.target.as_deref()) {
            self.fx.push(Effect::Ps3(crate::ps3::work::Ask::Stop(o.target.clone().unwrap_or_default())));
        } else {
            self.fx.push(Effect::End(o.windows.clone()));
        }
        self.meant_to_close(o.target.as_deref(), true);
        // Nothing more to ask, even if Windows takes a moment.
        self.live.closing = Some(Closing { what: o, at: now, asked: true });
    }

    /// Stop waiting for something to close.
    pub(crate) fn stop_closing(&mut self) {
        if let Some(c) = self.live.closing.take() {
            self.meant_to_close(c.what.target.as_deref(), false);
            self.keep_ps2_open(c.what.target.as_deref());
        }
    }

    /// It is still closing, and there is a good reason that it takes so long.
    pub(crate) fn still_closing(&mut self, now: f64) {
        if let Some(c) = &mut self.live.closing {
            c.at = now + 60.0;
        }
    }

    /// Windows does not let one program close another that has more rights.
    pub fn close_refused(&mut self, now: f64) {
        self.stop_closing();
        self.say("Windows did not allow that. It may be running as administrator", now);
    }

    pub(crate) fn starting_wake(&self, now: f64) -> Option<f64> {
        let s = self.live.starting.as_ref()?;
        let sliding = now < s.opened + STARTING_IN || s.leaving.is_some();
        // The ring turns smoothly enough at 60 steps a second, and the game needs the rest.
        Some(if sliding { now } else if self.settings.motion == crate::looks::Motion::Off { now + 0.5 } else { now + 1.0 / 60.0 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::{app, games, state};

    const G: &str = "steam://rungameid/2";
    fn hades(windows: &[isize]) -> Open {
        Open { title: "G002".into(), target: Some(G.into()), app: false, shared: false, windows: windows.to_vec() }
    }
    fn paint(windows: &[isize]) -> Open {
        Open { title: "Paint".into(), target: Some("Paint.exe".into()), app: true, shared: false, windows: windows.to_vec() }
    }
    fn ready() -> State {
        let mut s = state();
        s.set_games(games(3));
        s.set_apps(vec![app("Paint", 9)]);
        s
    }
    fn go(s: &mut State, target: &str, now: f64) {
        let r = s.find(target).unwrap();
        s.launch(r, now);
    }
    /// Only what has to do with windows.
    fn did(s: &mut State) -> Vec<Effect> {
        s.take_effects().into_iter().filter(|e| matches!(e, Effect::Open { .. } | Effect::Enter { .. } | Effect::ShowLauncher | Effect::Close(_) | Effect::End(_) | Effect::Hide)).collect()
    }

    #[test]
    fn something_that_is_gone_can_be_taken_off_the_dashboard() {
        let mut s = ready();
        s.launch_gone(1.0);
        assert!(s.question.is_none() && s.toast.is_none(), "nothing was opened");
        // Nothing of it stays once the lists are looked through again.
        go(&mut s, "Paint.exe", 2.0);
        s.launch_gone(2.1);
        assert!(s.launched().is_none() && s.question.is_none() && s.toast.is_some());
        s.book.pins = vec!["Paint.exe".into()];
        for (answer, pinned) in [(1, true), (0, false)] {
            go(&mut s, "Paint.exe", 3.0);
            s.launch_gone(3.1);
            assert!(s.question.as_ref().is_some_and(|q| q.title == "Paint was not found"));
            s.question_select(answer);
            s.input(crate::state::Action::Activate, 4.0);
            assert_eq!(s.book.pins.len() == 1, pinned);
        }
    }

    #[test]
    fn a_game_behind_another_program_is_not_in_front() {
        let mut s = ready();
        assert!(!s.playing_in_front(|_| true), "nothing is being played");
        s.xbox.running = Some(("xenia:4D5307E6".into(), String::new()));
        s.set_open(vec![paint(&[7])], None, true, 1.0);
        assert!(s.playing_in_front(|w| w == 7), "its window is not known yet");
        s.set_open(vec![paint(&[7]), hades(&[4, 5])], None, true, 2.0);
        assert!(s.playing_in_front(|w| w == 5));
        assert!(!s.playing_in_front(|w| w == 7), "Paint is in front");
    }

    #[test]
    fn games_stand_still_behind_the_guide_but_not_while_they_come_or_go() {
        const X: &str = "xenia:4D5307E6";
        let mut s = ready();
        let halo = Open { title: "Halo 3".into(), target: Some(X.into()), windows: vec![8], ..Default::default() };
        s.live.open = vec![halo.clone(), hades(&[7]), paint(&[4])];
        s.xbox.running = Some((X.into(), "Halo 3".into()));
        assert_eq!(s.to_hold(), [8], "a game that is played online is not stopped unless that is wanted");
        s.settings.pause = Pause::All;
        assert_eq!(s.to_hold(), [8, 7], "never an app");
        s.settings.pause = Pause::Off;
        assert!(s.to_hold().is_empty());
        s.settings.pause = Pause::Xbox;
        s.end_xbox();
        assert!(s.to_hold().is_empty(), "it is to end");
        let mut s = ready();
        s.settings.pause = Pause::All;
        go(&mut s, G, 10.0);
        s.live.open = vec![hades(&[7])];
        assert!(s.to_hold().is_empty(), "it is still starting");
        s.set_open(vec![hades(&[7])], None, false, 30.0);
        s.tick(31.0);
        assert_eq!(s.to_hold(), [7]);
        s.close_now(hades(&[7]), 32.0);
        assert!(s.to_hold().is_empty(), "it is to close");
    }

    #[test]
    fn the_launch_screen_stays_until_the_game_is_there() {
        let mut s = ready();
        go(&mut s, G, 10.0);
        assert!(matches!(&did(&mut s)[..], [Effect::Open { what: What::Game, .. }]));
        s.input(Action::Right, 11.0);
        s.input(Action::Activate, 11.0);
        assert!(did(&mut s).is_empty(), "nothing else can be started meanwhile");
        s.set_open(vec![hades(&[])], None, false, 14.0);
        assert!(did(&mut s).is_empty() && s.live.starting.is_some());
        s.set_open(vec![hades(&[7])], None, false, 30.0);
        assert_eq!(did(&mut s), [Effect::Enter { window: 7, hide: true }]);
        s.tick(31.0);
        assert!(s.live.starting.is_none());
    }

    #[test]
    fn back_leaves_the_launch_screen() {
        let mut s = ready();
        go(&mut s, G, 10.0);
        did(&mut s);
        s.input(Action::Back, 12.0);
        s.tick(13.0);
        s.set_open(vec![hades(&[7])], None, false, 20.0);
        assert!(s.live.starting.is_none() && did(&mut s).is_empty(), "the game comes up by itself, and is not forced on anyone");
    }

    #[test]
    fn a_question_of_the_shop_is_brought_up_once() {
        let mut s = ready();
        go(&mut s, G, 10.0);
        did(&mut s);
        for t in 0..5 {
            s.set_open(vec![], Some(55), false, 14.0 + t as f64);
        }
        assert_eq!(did(&mut s), [Effect::Enter { window: 55, hide: false }]);
        assert!(s.live.starting.is_some());
    }

    #[test]
    fn the_dashboard_comes_back_when_the_game_ends() {
        let mut s = ready();
        go(&mut s, G, 10.0);
        s.set_open(vec![hades(&[7]), paint(&[3])], None, true, 20.0);
        did(&mut s);
        s.set_open(vec![hades(&[7]), paint(&[3])], None, true, 900.0);
        s.set_open(vec![paint(&[3])], None, true, 1000.0);
        assert!(did(&mut s).is_empty(), "it may only be opening another window");
        s.set_open(vec![paint(&[3])], None, true, 1002.0);
        assert_eq!(did(&mut s), [Effect::ShowLauncher], "even though another program was behind the game");
        s.set_open(vec![paint(&[3])], None, true, 1004.0);
        assert!(did(&mut s).is_empty(), "once");
    }

    #[test]
    fn it_stays_away_when_the_user_is_busy_with_something_else() {
        let mut s = ready();
        go(&mut s, G, 10.0);
        s.set_open(vec![hades(&[7])], None, true, 20.0);
        s.set_open(vec![paint(&[3]), hades(&[7])], None, true, 900.0);
        did(&mut s);
        s.set_open(vec![paint(&[3])], None, true, 1000.0);
        s.set_open(vec![paint(&[3])], None, true, 1100.0);
        assert!(did(&mut s).is_empty());

        let mut s = ready();
        s.settings.come_back = false;
        go(&mut s, G, 10.0);
        s.set_open(vec![hades(&[7])], None, true, 200.0);
        did(&mut s);
        s.set_open(vec![], None, false, 1000.0);
        s.set_open(vec![], None, false, 1100.0);
        assert!(did(&mut s).is_empty(), "or when told not to");
    }

    #[test]
    fn a_game_with_a_launcher_of_its_own_is_followed() {
        let mut s = ready();
        go(&mut s, G, 10.0);
        s.set_open(vec![hades(&[7])], None, true, 15.0);
        did(&mut s);
        s.set_open(vec![], None, false, 20.0);
        s.set_open(vec![], None, false, 23.0);
        assert!(did(&mut s).is_empty(), "something so short was not the game");
        s.set_open(vec![hades(&[8])], None, true, 24.0);
        s.set_open(vec![], None, false, 30.0);
        s.set_open(vec![], None, false, 36.0);
        assert_eq!(did(&mut s), [Effect::ShowLauncher]);
        s.set_open(vec![hades(&[9])], None, false, 50.0);
        assert_eq!(did(&mut s), [Effect::Enter { window: 9, hide: true }], "it was not over yet");
        // Steam says when it really is.
        s.set_open(vec![hades(&[])], None, false, 200.0);
        s.set_open(vec![hades(&[])], None, false, 210.0);
        assert!(did(&mut s).is_empty());
        s.set_open(vec![], None, false, 212.0);
        assert_eq!(did(&mut s), [Effect::ShowLauncher]);
    }

    #[test]
    fn what_is_open_is_not_started_again() {
        let mut s = ready();
        s.set_open(vec![hades(&[7, 8]), paint(&[3])], None, false, 5.0);
        go(&mut s, G, 10.0);
        assert_eq!(did(&mut s), [Effect::Enter { window: 7, hide: true }]);
        go(&mut s, "Paint.exe", 20.0);
        assert_eq!(did(&mut s), [Effect::Enter { window: 3, hide: false }]);
        assert!(s.live.starting.is_none());
        s.set_open(vec![hades(&[])], None, false, 30.0);
        go(&mut s, G, 31.0);
        assert!(did(&mut s).is_empty() && s.live.starting.is_some(), "Steam is starting it already");
    }

    #[test]
    fn what_is_in_use_has_the_large_tile_on_home() {
        let mut s = state();
        // The game that is opened was played longest ago, and the app never.
        let mut all = games(4);
        all[2].last_played = 0;
        s.set_games(all);
        s.set_apps(vec![app("Paint", 0)]);
        let home = |s: &State| {
            let t = &s.layout.tabs[0].tiles;
            let shown = |id: &str| t.iter().find(|t| t.id == id).and_then(|t| s.tile_item(t)).map(|r| s.item(r).title.clone());
            ["home.feature", "home.b", "home.c", "home.d", "home.e", "home.f"].map(|id| shown(id).unwrap_or_default())
        };
        let before = home(&s);
        assert_eq!(before[..3], ["G003", "G001", "G000"]);
        // Open, but nobody has used it since the dashboard was there.
        s.set_open(vec![hades(&[7]), paint(&[3])], None, false, 5.0);
        s.used(99);
        assert_eq!(home(&s), before);
        // An app, and then a game, which were not started from here.
        s.used(3);
        assert_eq!(home(&s)[0], "Paint");
        assert_eq!(home(&s)[1], before[0], "the others move along");
        s.used(7);
        let now = home(&s);
        assert_eq!(now[0], "G002");
        assert_eq!(now.iter().filter(|t| **t == "G002").count(), 1, "and only there: {now:?}");
        // A goes back to it.
        let at = s.layout.tabs[0].tiles.iter().position(|t| t.id == "home.feature").unwrap();
        (s.tab, s.focus[0]) = (0, at);
        did(&mut s);
        s.input(Action::Activate, 6.0);
        assert_eq!(did(&mut s), [Effect::Enter { window: 7, hide: true }]);
        // Once that is closed, it is the turn of what was used before.
        s.set_open(vec![paint(&[3])], None, false, 7.0);
        assert_eq!(home(&s)[0], "Paint");
        s.book.hidden.push("Paint.exe".into());
        assert_ne!(home(&s)[0], "Paint", "hidden is hidden");
        s.book.hidden.clear();
        s.set_open(vec![], None, false, 8.0);
        assert_ne!(home(&s)[0], "Paint");
    }

    #[test]
    fn a_browser_is_never_ended() {
        let mut s = ready();
        let site = Open { shared: true, ..paint(&[3]) };
        s.close_now(site.clone(), 10.0);
        s.set_open(vec![site], None, false, 18.0);
        assert!(!s.question.as_ref().unwrap().answers.iter().any(|a| matches!(a.1, Answer::End(_))));
    }

    #[test]
    fn closing_is_polite_and_ending_is_asked_about() {
        let mut s = ready();
        s.set_open(vec![paint(&[3, 4])], None, false, 5.0);
        s.ask_close(paint(&[3, 4]), 10.0);
        assert_eq!(did(&mut s), [Effect::Close(vec![3, 4])], "an app asks for itself if there is something to save");
        s.set_open(vec![paint(&[3])], None, false, 12.0);
        assert!(s.question.is_none());
        s.set_open(vec![paint(&[3])], None, false, 18.0);
        assert!(s.question.is_some());
        s.input(Action::Activate, 19.0);
        assert_eq!(did(&mut s), [Effect::Enter { window: 3, hide: false }], "pressing A without reading ends nothing");
        s.set_open(vec![], None, false, 30.0);

        s.ask_close(hades(&[7]), 40.0);
        s.input(Action::Activate, 40.5);
        s.tick(40.9);
        assert!(did(&mut s).is_empty() && s.guide.is_none(), "Cancel comes first, and leads back to where it was asked");
        s.set_open(vec![hades(&[7])], None, false, 41.0);
        did(&mut s);
        s.ask_close(hades(&[7]), 41.0);
        s.input(Action::Up, 41.0);
        s.input(Action::Activate, 41.0);
        assert_eq!(did(&mut s), [Effect::ShowLauncher, Effect::Close(vec![7])]);
        s.set_open(vec![hades(&[7])], None, false, 50.0);
        s.input(Action::Down, 51.0);
        s.input(Action::Activate, 51.0);
        assert_eq!(did(&mut s), [Effect::End(vec![7])]);
        s.set_open(vec![], None, false, 52.0);
        assert_eq!(s.toast.as_ref().unwrap().title, "G002 is closed");
        assert!(did(&mut s).is_empty() && !s.busy());

        // It closes while the question about it is on the screen.
        s.close_now(paint(&[3]), 60.0);
        s.set_open(vec![paint(&[3])], None, false, 68.0);
        assert!(s.question.is_some());
        s.set_open(vec![], None, false, 69.0);
        assert!(s.question.is_none(), "there is nothing left to ask about");
    }
}
