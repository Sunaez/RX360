//! Frame timing. V-sync decides when frames appear; this decides what time each frame shows.

/// Frames reach the screen evenly, but the moment the program gets to draw one wobbles.
/// Using the raw clock turns that wobble into visible judder, so follow the screen's own rhythm
/// and only lean towards the clock.
#[derive(Default)]
pub struct Pacer {
    last: f64,
}

impl Pacer {
    /// `clock` is the real time, `period` the screen's seconds per refresh.
    pub fn next(&mut self, clock: f64, period: f64) -> f64 {
        let expected = self.last + period;
        let off = clock - expected;
        self.last = if period <= 0.0 || off.abs() > 1.5 * period { clock } else { expected + off * 0.1 };
        self.last
    }
}

/// Refreshes per second, from what the screen says in thousandths. Windows says 0 or 1 a second for "whatever is
/// usual", which is no number to work out the time of a frame with.
pub fn screen_rate(said: Option<u32>) -> f64 {
    said.filter(|&m| m > 1000).map_or(60.0, |m| m as f64 / 1000.0)
}

/// How many frames may be under way at once. One gives the least delay, but then the processor and
/// graphics card must both finish inside a single refresh, which is too tight above 144 Hz.
pub fn frames_in_flight(hz: f64) -> u32 {
    if hz > 150.0 { 2 } else { 1 }
}

/// Counts frames over the last second, for the F3 display.
#[derive(Default)]
pub struct Meter {
    times: std::collections::VecDeque<f64>,
}

impl Meter {
    pub fn frame(&mut self, now: f64) {
        self.times.push_back(now);
        while self.times.front().is_some_and(|t| now - t > 1.0) {
            self.times.pop_front();
        }
    }
    /// Frames per second, and the longest gap between two frames in milliseconds.
    pub fn read(&self) -> Option<(f64, f64)> {
        let span = self.times.back()? - self.times.front()?;
        let worst = self.times.iter().zip(self.times.iter().skip(1)).map(|(a, b)| b - a).fold(0.0, f64::max);
        (span > 0.0).then(|| ((self.times.len() - 1) as f64 / span, worst * 1000.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steady_at_every_refresh_rate() {
        for hz in [60.0, 120.0, 144.0, 165.0, 240.0, 360.0, 540.0, 1000.0] {
            let (period, mut p) = (1.0 / hz, Pacer::default());
            let mut last = p.next(10.0, period);
            for i in 1..5000 {
                // Up to 40% of a refresh early or late, in no pattern.
                let wobble = ((i * 7919) % 81) as f64 / 100.0 - 0.4;
                let real = 10.0 + (i as f64 + wobble) * period;
                let t = p.next(real, period);
                let step = (t - last) / period;
                assert!((0.9..1.1).contains(&step), "{hz} Hz frame {i} stepped {step}");
                assert!((t - real).abs() < 1.5 * period, "{hz} Hz drifted");
                last = t;
            }
        }
    }

    #[test]
    fn a_screen_that_does_not_say_its_rate_still_has_a_time_for_every_frame() {
        assert_eq!([None, Some(0), Some(1000), Some(59_940), Some(144_000)].map(screen_rate), [60.0, 60.0, 60.0, 59.94, 144.0]);
        let mut p = Pacer::default();
        assert!((0..9).all(|i| p.next(i as f64, 1.0 / screen_rate(Some(0))).is_finite()));
    }

    #[test]
    fn catches_up_after_a_pause_and_follows_a_misreported_rate() {
        let mut p = Pacer::default();
        p.next(1.0, 1.0 / 60.0);
        assert_eq!(p.next(9.0, 1.0 / 60.0), 9.0);
        // The screen says 60 Hz but really runs at 59.
        let mut t = 0.0;
        for i in 0..2000 {
            t = p.next(9.0 + i as f64 / 59.0, 1.0 / 60.0);
        }
        assert!((t - (9.0 + 1999.0 / 59.0)).abs() < 1.0 / 59.0);
    }

    #[test]
    fn meter_reads_the_rate_and_the_worst_gap() {
        let mut m = Meter::default();
        for i in 0..=540 {
            m.frame(i as f64 / 540.0 + if i > 300 { 0.005 } else { 0.0 });
        }
        let (fps, worst) = m.read().unwrap();
        assert!((530.0..545.0).contains(&fps) && (worst - 6.85).abs() < 0.1, "{fps} {worst}");
    }
}
