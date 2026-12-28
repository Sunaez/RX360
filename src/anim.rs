//! Easing curves and tweens, as pure functions of time (seconds).

#[derive(Clone, Copy, Debug)]
pub enum Ease {
    CubicOut,
    SineOut,
    CubicIn,
    SineIn,
    QuartInOut,
}

thread_local! {
    /// How many times faster than usual everything moves.
    static PACE: std::cell::Cell<f64> = const { std::cell::Cell::new(1.0) };
}

/// Move faster from now on, on this thread. Infinity means that nothing slides at all.
pub fn set_pace(p: f64) {
    PACE.set(p);
}

/// How many times faster than usual everything moves.
pub fn pace() -> f64 {
    PACE.get()
}

/// How far along something is that began `t` seconds ago, from 0 to 1 and at a steady rate.
pub fn linear(t: f64, dur: f64) -> f64 {
    if t <= 0.0 { 0.0 } else { (t / dur * PACE.get()).min(1.0) }
}

impl Ease {
    pub fn at(self, t: f64) -> f64 {
        // At the very start, even without movement, everything is where it was.
        let t = if t <= 0.0 { 0.0 } else { (t * PACE.get()).min(1.0) };
        match self {
            Ease::CubicOut => 1.0 - (1.0 - t).powi(3),
            Ease::SineOut => (t * std::f64::consts::FRAC_PI_2).sin(),
            Ease::CubicIn => t.powi(3),
            Ease::SineIn => 1.0 - (t * std::f64::consts::FRAC_PI_2).cos(),
            Ease::QuartInOut if t < 0.5 => 8.0 * t.powi(4),
            Ease::QuartInOut => 1.0 - (-2.0 * t + 2.0).powi(4) / 2.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Tween {
    pub from: f64,
    pub to: f64,
    pub start: f64,
    pub dur: f64,
    pub ease: Ease,
}

impl Tween {
    pub fn new(from: f64, to: f64, start: f64, dur: f64, ease: Ease) -> Self {
        Self { from, to, start, dur, ease }
    }
    pub fn fixed(v: f64) -> Self {
        Self::new(v, v, 0.0, 0.0, Ease::SineOut)
    }
    pub fn done(&self, now: f64) -> bool {
        now >= self.start + self.dur
    }
    pub fn at(&self, now: f64) -> f64 {
        if self.done(now) {
            return self.to;
        }
        self.from + (self.to - self.from) * self.ease.at((now - self.start) / self.dur)
    }
    /// How much of the way has been covered, from 0 to 1.
    pub fn progress(&self, now: f64) -> f64 {
        if self.done(now) { 1.0 } else { self.ease.at((now - self.start) / self.dur) }
    }
    /// Start a new tween from wherever this one currently is.
    pub fn retarget(&self, to: f64, now: f64, dur: f64, ease: Ease) -> Self {
        Self::new(self.at(now), to, now, dur, ease)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_hit_endpoints_and_never_go_backwards() {
        for e in [Ease::CubicOut, Ease::SineOut, Ease::CubicIn, Ease::SineIn, Ease::QuartInOut] {
            assert!(e.at(0.0).abs() < 1e-9);
            assert!((e.at(1.0) - 1.0).abs() < 1e-9);
            let mut last = 0.0;
            for i in 0..=100 {
                let v = e.at(i as f64 / 100.0);
                assert!(v >= last - 1e-12);
                last = v;
            }
        }
        assert!((Ease::QuartInOut.at(0.5) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn without_movement_everything_is_there_at_once() {
        set_pace(f64::INFINITY);
        let t = Tween::new(0.0, 1.0, 5.0, 0.4, Ease::QuartInOut);
        assert_eq!((t.at(5.0), t.at(5.001), t.at(9.0)), (0.0, 1.0, 1.0));
        set_pace(2.0);
        assert_eq!(t.at(5.2), 1.0);
        set_pace(1.0);
    }

    #[test]
    fn retarget_is_continuous() {
        let a = Tween::new(1.0, 1.07, 0.0, 0.16, Ease::CubicOut);
        let b = a.retarget(1.0, 0.05, 0.12, Ease::SineOut);
        assert!((a.at(0.05) - b.at(0.05)).abs() < 1e-9);
        assert_eq!(b.at(1.0), 1.0);
    }
}
