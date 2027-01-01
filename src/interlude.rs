//! The moments between: the dashboard opening, someone signing in, and the launcher leaving. Each has
//! a layer of its own, above everything else.
use crate::{
    anim::{self, Ease, Tween},
    lang::tr,
    note,
    scene::{Align, Group, HUGE, Layer, WHITE, accent, gamer, grey, rgb},
    state::{Action, Effect, State},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// The launcher has just been started.
    Opening,
    /// Someone has been chosen.
    SigningIn,
    /// The dashboard is put away, to wait for the Guide button.
    Leaving,
    /// The launcher is turned off.
    Exiting,
}

impl Kind {
    fn seconds(self) -> f64 {
        match self {
            Kind::Opening => 3.4,
            Kind::SigningIn => 2.0,
            Kind::Leaving => 0.8,
            Kind::Exiting => 1.4,
        }
    }

    /// What is done when it has been seen.
    fn then(self) -> Option<Effect> {
        match self {
            Kind::Leaving => Some(Effect::Leave),
            Kind::Exiting => Some(Effect::Exit),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Interlude {
    pub kind: Kind,
    start: f64,
    /// Less than usual when animations are set to be fast.
    dur: f64,
}

impl Interlude {
    /// From 0 to 1.
    fn at(&self, now: f64) -> f64 {
        ((now - self.start) / self.dur).clamp(0.0, 1.0)
    }
    pub fn ends(&self) -> f64 {
        self.start + self.dur
    }
}

impl State {
    /// Show one. Returns false, showing nothing, if animations are off.
    fn show_interlude(&mut self, kind: Kind, now: f64) -> bool {
        let dur = kind.seconds() / anim::pace();
        self.interlude = (dur > 0.0).then_some(Interlude { kind, start: now, dur });
        dur > 0.0
    }

    pub fn start_opening(&mut self, now: f64) {
        if self.show_interlude(Kind::Opening, now) {
            // The dashboard comes in as the opening fades away.
            let i = self.interlude.unwrap();
            self.entrance = Tween::new(0.0, 1.0, i.start + i.dur * 0.82, 0.470, Ease::CubicOut);
        }
    }

    pub(crate) fn signing_in(&mut self, now: f64) {
        self.show_interlude(Kind::SigningIn, now);
    }

    /// Turn off, or put the dashboard away, once it has been seen to go. If it cannot be seen, at once.
    pub(crate) fn go(&mut self, kind: Kind, seen: bool, now: f64) {
        let going = self.interlude.is_some_and(|i| i.kind.then().is_some());
        if !seen || self.away || going || !self.show_interlude(kind, now) {
            self.interlude = None;
            self.fx.extend(kind.then());
        }
    }

    pub(crate) fn interlude_tick(&mut self, now: f64) {
        let Some(i) = self.interlude.filter(|i| now >= i.ends()) else { return };
        self.interlude = None;
        self.fx.extend(i.kind.then());
        // Whoever signs in by themselves is welcomed once the launcher has opened.
        if i.kind == Kind::Opening && self.people.auto.is_some() {
            self.signing_in(now);
        }
        if self.interlude.is_none() && i.kind.then().is_none() {
            note!(Debug, "start", "the buttons work now");
        }
    }

    /// Buttons do nothing meanwhile, but A and B hurry an arrival along.
    pub(crate) fn interlude_input(&mut self, a: Action, now: f64) {
        if let Some(i) = &mut self.interlude
            && i.kind.then().is_none()
            && matches!(a, Action::Activate | Action::Back)
        {
            i.dur = (now - i.start).max(0.0);
            if i.kind == Kind::Opening {
                self.entrance = Tween::new(0.0, 1.0, now, 0.470, Ease::CubicOut);
            }
            self.interlude_tick(now);
        }
    }
}

/// How far through the part from `a` to `b` this is, easing out.
fn part(u: f64, a: f64, b: f64) -> f64 {
    let t = ((u - a) / (b - a)).clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

fn circle(l: &mut Layer, g: &Group, r: f64, c: [f32; 4], thick: f64) {
    l.ring(g, [640.0 - r, 330.0 - r, 2.0 * r, 2.0 * r], c, r, thick);
}

/// Dots that run around a ring.
fn spinner(l: &mut Layer, g: &Group, (cx, cy): (f64, f64), r: f64, turns: f64) {
    const DOTS: usize = 12;
    for i in 0..DOTS {
        let at = i as f64 / DOTS as f64;
        let (sin, cos) = (at * std::f64::consts::TAU).sin_cos();
        let light = (1.0 - (turns - at).rem_euclid(1.0) * 1.4).max(0.0).powi(2);
        let d = 5.0 + 2.0 * light;
        l.round(g, [cx + sin * r - d / 2.0, cy - cos * r - d / 2.0, d, d], grey(1.0, (0.14 + 0.86 * light) as f32), d / 2.0);
    }
}

/// Where a streak of light is when this much of the opening has passed, and how near it seems.
fn streak(n: usize, u: f64) -> (f64, f64, f64) {
    use std::f64::consts::TAU;
    // They circle faster and closer until they meet in the middle.
    let fall = (u / FLASH).clamp(0.0, 1.0);
    let turn = n as f64 / STREAKS as f64 * TAU + (2.2 * fall + 2.6 * fall.powi(3)) * TAU / 2.0;
    let far = 560.0 * (1.0 - fall.powf(2.4)) * (0.82 + 0.09 * (n % 3) as f64);
    // Each has an orbit of its own, seen at a slant.
    let (sin, cos) = (n as f64 * 0.83).sin_cos();
    let (x, y) = (far * turn.cos(), far * 0.36 * turn.sin());
    (640.0 + x * cos - y * sin, 330.0 + x * sin + y * cos, 1.0 + 0.35 * turn.sin())
}

const STREAKS: usize = 6;
/// When the streaks meet, as part of the whole opening.
const FLASH: f64 = 0.48;

/// Streaks of light circle in and meet, and out of the flash comes the name.
fn opening(l: &mut Layer, s: &State, u: f64) {
    let out = part(u, 0.84, 1.0);
    let full = Group { x: 0.0, y: 0.0, s: 1.0, a: 1.0 - out, clip: HUGE };
    let tint = |d: i32, a: f64| {
        let c = rgb(accent(s), d);
        [c[0], c[1], c[2], a.clamp(0.0, 1.0) as f32]
    };
    l.fill(&full, HUGE, [0.015, 0.02, 0.025, 1.0]);
    let come = part(u, 0.0, 0.12);
    l.push_light(&full, (640.0, 330.0), 520.0, tint(-20, 0.30 * come));

    if u < FLASH {
        for n in 0..STREAKS {
            // The tail is where the head has just been.
            const TAIL: usize = 110;
            for k in (0..TAIL).rev() {
                let then = u - k as f64 * 0.0013;
                if then < 0.0 {
                    continue;
                }
                let (x, y, near) = streak(n, then);
                let left = 1.0 - k as f64 / TAIL as f64;
                let d = 11.0 * near * (0.25 + 0.75 * left);
                l.round(&full, [x - d / 2.0, y - d / 2.0, d, d], tint((150.0 * left) as i32 - 20, 0.8 * come * left * left), d / 2.0);
            }
            let (x, y, near) = streak(n, u);
            l.push_light(&full, (x, y), 34.0 * near, tint(90, 0.75 * come));
        }
        // What they are heading for brightens as they close in.
        let pull = (u / FLASH).powi(3);
        l.push_light(&full, (640.0, 330.0), 40.0 + 200.0 * pull, tint(120, 0.9 * pull));
    } else {
        // Light fills the screen, and stays bright for the dashboard to come out of.
        let t = part(u, FLASH, FLASH + 0.2);
        l.push_light(&full, (640.0, 330.0), 200.0 + 1300.0 * t, [0.93, 0.95, 0.96, 1.0]);
        let day = Group { a: full.a * part(u, FLASH + 0.04, FLASH + 0.18), ..full };
        l.grad(&day, HUGE, [0.93, 0.95, 0.96, 1.0], [0.93, 0.95, 0.96, 1.0], [0.0, 1.0]);
        l.push_light(&day, (640.0, 330.0), 430.0, tint(70, 0.22));

        // A ripple or two run out from where they met.
        for n in 0..3 {
            let r = part(u, FLASH + 0.05 * n as f64, FLASH + 0.26 + 0.05 * n as f64);
            if r > 0.0 && r < 1.0 {
                circle(l, &full, 60.0 + 620.0 * r, tint(30, 0.7 * (1.0 - r)), 10.0 - 8.0 * r);
            }
        }
        // The name comes forward out of the light, inside a ring that closes around it.
        let name = part(u, FLASH + 0.05, FLASH + 0.2);
        let g = Group { a: full.a * name, ..full }.zoomed(1.35 - 0.35 * name + 0.05 * part(u, 0.6, 1.0) + 0.5 * out, 640.0, 330.0);
        circle(l, &g, 150.0, tint(0, 1.0), 9.0);
        circle(l, &g, 167.0, tint(40, 0.45), 2.0);
        l.text(&g, "RX360", 80.0, 300, tint(-50, 1.0), 440.0, 276.0, Align::Centre, 400.0, 1);
        // Two lights travel once around the ring.
        let lap = part(u, FLASH + 0.08, 0.82);
        for (side, fade) in [(0.0, 1.0), (0.5, 0.7)] {
            let (sin, cos) = ((lap + side) * std::f64::consts::TAU).sin_cos();
            l.push_light(&g, (640.0 + 145.5 * sin, 330.0 - 145.5 * cos), 30.0, tint(110, fade * (1.0 - part(u, 0.74, 0.84))));
        }
    }
}

pub fn draw(l: &mut Layer, s: &State, picture: Option<String>, now: f64) {
    let Some(i) = &s.interlude else { return };
    let u = i.at(now);
    let full = Group { x: 0.0, y: 0.0, s: 1.0, a: 1.0, clip: HUGE };
    let colour = |d: i32, a: f32| {
        let c = rgb(accent(s), d);
        [c[0], c[1], c[2], a]
    };
    match i.kind {
        Kind::Opening => opening(l, s, u),
        Kind::SigningIn => {
            let (come, go) = (part(u, 0.0, 0.18), part(u, 0.82, 1.0));
            let g = &Group { a: come * (1.0 - go), ..full };
            l.fill(g, HUGE, [0.0, 0.0, 0.0, 0.86]);
            let g = &g.zoomed(0.9 + 0.1 * come + 0.08 * go, 640.0, 330.0);
            let k = 144.0;
            circle(l, g, 108.0 + 6.0 * part(u, 0.55, 0.8), colour(50, part(u, 0.5, 0.7) as f32), 4.0);
            gamer(l, s, g, [640.0 - k / 2.0, 330.0 - k / 2.0, k, k], picture);
            l.raw(g, &s.gamertag(), 30.0, 300, WHITE, 240.0, 456.0, Align::Centre, 800.0, 1);
            // The dots run while it happens, and give way to a greeting.
            let done = part(u, 0.55, 0.68);
            spinner(l, &Group { a: g.a * (1.0 - done), ..*g }, (640.0, 535.0), 18.0, (now - i.start) * 1.1);
            l.text(&Group { a: g.a * (1.0 - done), ..*g }, "Signing in", 17.0, 400, grey(1.0, 0.8), 440.0, 568.0, Align::Centre, 400.0, 1);
            l.raw(&Group { a: g.a * done, ..*g }, &tr("Welcome"), 22.0, 600, WHITE, 440.0, 524.0, Align::Centre, 400.0, 1);
        }
        Kind::Leaving | Kind::Exiting => {
            // The screen closes in on the middle, and only then does anything happen.
            let dark = part(u, 0.0, 0.55);
            l.fill(&full, HUGE, [0.0, 0.0, 0.0, dark as f32]);
            let shut = Ease::CubicIn.at((u - 0.45) / 0.55);
            let r = 40.0 + 300.0 * (1.0 - part(u, 0.0, 0.6)) - 40.0 * shut;
            let g = &Group { a: dark * (1.0 - shut), ..full };
            circle(l, g, r.max(2.0), colour(50, 1.0), 4.0);
            if i.kind == Kind::Exiting {
                let words = Group { a: part(u, 0.2, 0.5) * (1.0 - shut), ..full.zoomed(1.0 - 0.2 * shut, 640.0, 330.0) };
                l.text(&words, "See you soon", 30.0, 300, WHITE, 340.0, 404.0, Align::Centre, 600.0, 1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::state;

    #[test]
    fn leaving_happens_after_it_is_seen_and_at_once_if_it_cannot_be() {
        let mut s = state();
        s.go(Kind::Exiting, true, 1.0);
        s.tick(1.5);
        assert!(s.take_effects().is_empty() && s.interlude.is_some());
        s.input(Action::Activate, 1.6);
        assert!(s.interlude.is_some(), "not to be hurried or stopped");
        s.tick(3.0);
        assert_eq!(s.take_effects(), [Effect::Exit]);
        s.go(Kind::Leaving, false, 4.0);
        assert_eq!(s.take_effects(), [Effect::Leave]);
        // A second request while the first is still being shown does not wait.
        s.go(Kind::Exiting, true, 5.0);
        s.go(Kind::Exiting, true, 5.1);
        assert_eq!(s.take_effects(), [Effect::Exit]);
    }

    #[test]
    fn a_press_hurries_the_opening_and_auto_sign_in_follows_it() {
        let mut s = state();
        s.start_opening(1.0);
        s.input(Action::Right, 1.2);
        assert!(s.interlude.is_some());
        s.input(Action::Activate, 1.3);
        assert!(s.interlude.is_none() && s.entrance.start == 1.3);
        s.people.auto = Some(String::new());
        s.start_opening(2.0);
        s.tick(10.0);
        assert_eq!(s.interlude.map(|i| i.kind), Some(Kind::SigningIn));
    }
}
