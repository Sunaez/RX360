//! What controller buttons mean. Pure logic: a snapshot of the controller in, actions out.
use crate::state::Action;

/// Button bits as XInput numbers them.
pub mod bit {
    pub const UP: u16 = 0x0001;
    pub const DOWN: u16 = 0x0002;
    pub const LEFT: u16 = 0x0004;
    pub const RIGHT: u16 = 0x0008;
    pub const START: u16 = 0x0010;
    pub const BACK: u16 = 0x0020;
    pub const LS: u16 = 0x0040;
    pub const RS: u16 = 0x0080;
    pub const LB: u16 = 0x0100;
    pub const RB: u16 = 0x0200;
    pub const GUIDE: u16 = 0x0400;
    pub const A: u16 = 0x1000;
    pub const B: u16 = 0x2000;
    pub const X: u16 = 0x4000;
    pub const Y: u16 = 0x8000;
}
use bit::*;

/// One reading. Triggers run 0..1; sticks -1..1, up and right positive.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Snap {
    pub buttons: u16,
    pub lt: f32,
    pub rt: f32,
    pub left: (f32, f32),
    pub right: (f32, f32),
}

impl Snap {
    /// Whether a button is down that a game would take for its own when it comes to the front.
    pub fn holds(&self) -> bool {
        self.buttons & !GUIDE != 0
    }

    /// Whether anyone does anything with it that a program could take for a button.
    #[cfg(any(windows, test))]
    pub fn pressed(&self) -> bool {
        let far = |s: (f32, f32)| s.0.abs().max(s.1.abs()) > 0.4;
        self.buttons != 0 || self.lt.max(self.rt) > 0.4 || far(self.left) || far(self.right)
    }
}

const PRESS: [(u16, Action); 8] = [
    (A, Action::Activate),
    (B, Action::Back),
    (X, Action::Details),
    (Y, Action::Search),
    (LB, Action::PrevTab),
    (RB, Action::NextTab),
    (LS, Action::Caps),
    (RS, Action::Symbols),
];
const DPAD: [(u16, Action); 4] = [(UP, Action::Up), (DOWN, Action::Down), (LEFT, Action::Left), (RIGHT, Action::Right)];

/// A stick must pass the first value to count and fall below the second to stop, so a worn stick
/// hovering near the edge does not stutter.
const STICK_ON: f32 = 16000.0 / 32767.0;
const STICK_OFF: f32 = 12000.0 / 32767.0;
const TRIGGER_ON: f32 = 120.0 / 255.0;
const TRIGGER_OFF: f32 = 70.0 / 255.0;
const REPEAT: f64 = 0.185;
/// Holding a direction speeds up after this many steps.
const HURRY_AFTER: u32 = 7;
const HURRY: f64 = 0.090;
/// Holding the Guide button this long asks for the power options.
const HOLD: f64 = 1.0;

/// A direction that repeats while held.
#[derive(Default)]
struct Held {
    dir: Option<Action>,
    next: f64,
    steps: u32,
}

impl Held {
    fn update(&mut self, dir: Option<Action>, now: f64) -> Option<Action> {
        if dir != self.dir {
            (self.dir, self.steps) = (dir, 0);
        } else if dir.is_none() || now < self.next {
            return None;
        }
        self.steps += 1;
        self.next = now + if self.steps > HURRY_AFTER { HURRY } else { REPEAT };
        dir
    }
}

fn stick((x, y): (f32, f32), was: Option<Action>) -> Option<Action> {
    if x.abs().max(y.abs()) < if was.is_some() { STICK_OFF } else { STICK_ON } {
        return None;
    }
    Some(match (x.abs() > y.abs(), x > 0.0, y > 0.0) {
        (true, true, _) => Action::Right,
        (true, false, _) => Action::Left,
        (false, _, true) => Action::Up,
        (false, _, false) => Action::Down,
    })
}

#[derive(Default)]
pub struct Pad {
    was: u16,
    lt: bool,
    rt: bool,
    /// Back and Start were pressed together, so letting them go means nothing.
    chord: bool,
    /// A game had the controller when it was looked at last.
    away: bool,
    /// Since when the Guide button, or Back and Start, are down, and whether that was long enough already.
    guide: Option<(f64, bool)>,
    left_dir: Option<Action>,
    right_dir: Option<Action>,
    moving: Held,
    paging: Held,
}

impl Pad {
    /// Something is held down that will do more without the controller reporting a change.
    pub fn repeating(&self) -> bool {
        self.moving.dir.is_some() || self.paging.dir.is_some() || matches!(self.guide, Some((_, false)))
    }

    /// The Guide button is down, or what stands in for it.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn calls_guide(&self) -> bool {
        self.guide.is_some()
    }

    /// `live` is false while a game has the controller. Only the Guide works then, and a button
    /// already down when the launcher returns has to be let go before it counts.
    pub fn update(&mut self, s: &Snap, now: f64, live: bool, mut send: impl FnMut(Action)) {
        // What is down the first time may have been pressed in the game, between two looks.
        let live = !std::mem::replace(&mut self.away, !live) && live;
        let pressed = s.buttons & !self.was;
        let released = self.was & !s.buttons;
        self.was = s.buttons;

        let both = BACK | START;
        // Held since a game had the controller, it was meant for the game. Start is what asks many of them for a
        // sign-in, and is still down when RX360 shows that.
        if s.buttons & both == both || !live && s.buttons & both != 0 {
            self.chord = true;
        } else if s.buttons & both == 0 {
            if !self.chord && live {
                // These act on release, because until then they might be half of the pair.
                for (b, a) in [(BACK, Action::Back), (START, Action::Options)] {
                    if released & b != 0 {
                        send(a);
                    }
                }
            }
            self.chord = false;
        }

        // A press opens the Guide when it is let go, because until then it might become a hold.
        let down = s.buttons & GUIDE != 0 || s.buttons & both == both;
        match self.guide {
            None if down => self.guide = Some((now, false)),
            Some((since, false)) if down && now >= since + HOLD => {
                self.guide = Some((since, true));
                send(Action::Power);
            }
            Some((_, held)) if !down => {
                self.guide = None;
                if !held {
                    send(Action::Guide);
                }
            }
            _ => {}
        }

        let level = |v: f32, was: bool| v > if was { TRIGGER_OFF } else { TRIGGER_ON };
        let (lt, rt) = (level(s.lt, self.lt), level(s.rt, self.rt));
        let (lt_down, rt_down) = (lt && !self.lt, rt && !self.rt);
        (self.lt, self.rt) = (lt, rt);

        self.left_dir = stick(s.left, self.left_dir);
        self.right_dir = stick(s.right, self.right_dir);

        for (b, a) in PRESS {
            if live && pressed & b != 0 {
                send(a);
            }
        }
        if !live {
            // Swallow a direction that is already held, as with buttons.
            self.moving = Held { dir: self.moving.dir, next: f64::MAX, steps: 0 };
            self.paging = Held { dir: self.paging.dir, next: f64::MAX, steps: 0 };
        }
        let dir = DPAD.iter().find(|(b, _)| s.buttons & b != 0).map(|d| d.1).or(self.left_dir);
        // The right stick turns pages.
        let page = match self.right_dir {
            Some(Action::Left | Action::Up) => Some(Action::PrevTab),
            Some(Action::Right | Action::Down) => Some(Action::NextTab),
            _ => None,
        };
        if !live {
            self.moving.dir = dir;
            self.paging.dir = page;
            return;
        }
        if lt_down {
            send(Action::JumpBack);
        }
        if rt_down {
            send(Action::JumpNext);
        }
        if let Some(a) = self.moving.update(dir, now) {
            send(a);
        }
        if let Some(a) = self.paging.update(page, now) {
            send(a);
        }
    }
}

/// What the launcher knows about each of the controllers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Battery {
    /// On a cable, and it does not tell how full it is.
    Wired,
    /// How full it is, from 0 (almost empty) to 4 (full): see `battery::step`.
    Level(u8),
    /// The same, while it is on a cable or charging.
    Charging(u8),
    Unknown,
}
impl Battery {
    /// Whether it is on a cable, as far as that is known.
    pub fn on_cable(self) -> bool {
        matches!(self, Self::Wired | Self::Charging(_))
    }
}
pub type Pads = [Option<Battery>; crate::notice::PLAYERS];

/// What the first ones are, with nothing after them.
pub fn first<const N: usize>(some: [Option<Battery>; N]) -> Pads {
    std::array::from_fn(|i| some.get(i).copied().flatten())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(p: &mut Pad, s: Snap, now: f64, live: bool) -> Vec<Action> {
        let mut out = vec![];
        p.update(&s, now, live, |a| out.push(a));
        out
    }
    fn btn(b: u16) -> Snap {
        Snap { buttons: b, ..Default::default() }
    }

    #[test]
    fn a_controller_that_is_only_held_is_not_pressed() {
        assert!(!Snap { left: (0.2, -0.1), lt: 0.1, ..Default::default() }.pressed());
        for s in [btn(A), Snap { left: (0.0, -0.9), ..Default::default() }, Snap { rt: 1.0, ..Default::default() }] {
            assert!(s.pressed());
        }
    }

    #[test]
    fn every_button_does_something_once() {
        for (b, a) in PRESS.into_iter().chain(DPAD) {
            let mut p = Pad::default();
            assert_eq!(play(&mut p, btn(b), 1.0, true), [a]);
            assert_eq!(play(&mut p, btn(b), 1.01, true), [], "held, not pressed again");
            assert_eq!(play(&mut p, btn(0), 1.02, true), []);
        }
        for (b, a) in [(BACK, Action::Back), (START, Action::Options)] {
            let mut p = Pad::default();
            assert_eq!(play(&mut p, btn(b), 1.0, true), []);
            assert_eq!(play(&mut p, btn(0), 1.1, true), [a]);
        }
        let mut p = Pad::default();
        assert_eq!(play(&mut p, Snap { lt: 1.0, ..Default::default() }, 1.0, true), [Action::JumpBack]);
        assert_eq!(play(&mut p, Snap { lt: 0.35, rt: 1.0, ..Default::default() }, 1.1, true), [Action::JumpNext]);
    }

    #[test]
    fn start_that_was_pressed_in_a_game_does_nothing_when_it_is_let_go_in_rx360() {
        for (b, a) in [(BACK, Action::Back), (START, Action::Options)] {
            let mut p = Pad::default();
            assert_eq!(play(&mut p, btn(b), 1.0, false), []);
            assert_eq!(play(&mut p, btn(b), 1.1, true), []);
            assert_eq!(play(&mut p, btn(0), 1.2, true), []);
            assert_eq!(play(&mut p, btn(b), 1.3, true), []);
            assert_eq!(play(&mut p, btn(0), 1.4, true), [a], "pressed again it counts");
        }
    }

    #[test]
    fn what_was_pressed_in_a_game_just_before_rx360_came_does_nothing() {
        for b in [A, B, START, RIGHT] {
            let mut p = Pad::default();
            assert_eq!(play(&mut p, btn(0), 1.0, false), []);
            assert_eq!(play(&mut p, btn(b), 1.03, true), [], "nobody saw it go down");
            assert_eq!(play(&mut p, btn(0), 1.1, true), []);
        }
        let mut p = Pad::default();
        play(&mut p, btn(0), 1.0, false);
        play(&mut p, btn(0), 1.03, true);
        assert_eq!(play(&mut p, btn(A), 1.04, true), [Action::Activate]);
    }

    #[test]
    fn back_and_start_together_open_the_guide_and_nothing_else() {
        for first in [BACK, START] {
            let mut p = Pad::default();
            assert_eq!(play(&mut p, btn(first), 1.0, true), []);
            assert_eq!(play(&mut p, btn(BACK | START), 1.1, true), []);
            assert_eq!(play(&mut p, btn(first), 1.2, true), [Action::Guide]);
            assert_eq!(play(&mut p, btn(0), 1.3, true), []);
        }
    }

    #[test]
    fn holding_the_guide_button_asks_for_the_power_options_once() {
        for (b, live) in [(GUIDE, true), (GUIDE, false), (BACK | START, true), (BACK | START, false)] {
            let mut p = Pad::default();
            assert_eq!(play(&mut p, btn(b), 1.0, live), []);
            assert!(p.repeating(), "looked at again though the controller reports nothing new");
            assert_eq!(play(&mut p, btn(b), 1.95, live), []);
            assert_eq!(play(&mut p, btn(b), 2.01, live), [Action::Power]);
            assert!(!p.repeating());
            // The launcher has the controller by now.
            assert_eq!(play(&mut p, btn(b), 3.0, true), []);
            assert_eq!(play(&mut p, btn(0), 3.1, true), [], "letting go does not open or close the Guide");
            assert_eq!(play(&mut p, btn(b), 4.0, live), []);
            assert_eq!(play(&mut p, btn(0), 4.1, live), [Action::Guide]);
        }
    }

    #[test]
    fn a_game_keeps_the_controller_except_for_the_guide() {
        let mut p = Pad::default();
        assert_eq!(play(&mut p, Snap { buttons: A | LEFT, lt: 1.0, right: (1.0, 0.0), ..Default::default() }, 1.0, false), []);
        assert_eq!(play(&mut p, btn(A | LEFT | GUIDE), 2.0, false), []);
        assert_eq!(play(&mut p, btn(A | LEFT), 2.1, false), [Action::Guide]);
        // Back in the launcher with A and left still down.
        assert_eq!(play(&mut p, btn(A | LEFT), 3.0, true), []);
        assert_eq!(play(&mut p, btn(0), 3.1, true), []);
        assert_eq!(play(&mut p, btn(A | LEFT), 3.2, true), [Action::Activate, Action::Left]);
    }

    #[test]
    fn holding_a_direction_repeats_and_speeds_up() {
        let mut p = Pad::default();
        let s = Snap { left: (0.9, 0.2), ..Default::default() };
        let times: Vec<f64> = (0..3000).map(|i| i as f64 / 1000.0).filter(|t| !play(&mut p, s, *t, true).is_empty()).collect();
        assert!((times[1] - times[0] - REPEAT).abs() < 0.002);
        let n = times.len();
        assert!((times[n - 1] - times[n - 2] - HURRY).abs() < 0.002);
    }

    #[test]
    fn sticks_pick_the_main_axis_and_ignore_wobble() {
        assert_eq!(stick((0.3, 0.3), None), None);
        assert_eq!(stick((-0.9, 0.5), None), Some(Action::Left));
        assert_eq!(stick((0.1, 0.9), None), Some(Action::Up));
        let mut p = Pad::default();
        let at = |x| Snap { left: (x, 0.0), ..Default::default() };
        assert_eq!(play(&mut p, at(0.5), 1.0, true), [Action::Right]);
        for (i, x) in [0.47, 0.5, 0.45, 0.49].into_iter().enumerate() {
            assert_eq!(play(&mut p, at(x), 1.01 + i as f64 / 100.0, true), []);
        }
    }

    #[test]
    fn right_stick_turns_pages() {
        let mut p = Pad::default();
        assert_eq!(play(&mut p, Snap { right: (-1.0, 0.0), ..Default::default() }, 1.0, true), [Action::PrevTab]);
    }
}
