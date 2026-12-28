//! How long starting takes, step by step. It ends up in `start-up.txt` in the data folder, where it
//! shows whether Windows or RX360 is what takes the time.
use crate::platform;
use std::{
    fmt::Write,
    path::PathBuf,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

static START: OnceLock<Instant> = OnceLock::new();
/// What was ready when, in seconds. Nothing more is added once it is written down.
static STEPS: Mutex<Option<Vec<(&str, f64)>>> = Mutex::new(Some(vec![]));

/// Something is ready.
pub fn step(what: &'static str) {
    let t = START.get_or_init(Instant::now).elapsed().as_secs_f64();
    if let Some(s) = &mut *STEPS.lock().unwrap() {
        s.push((what, t));
    }
}

/// The dashboard can be seen. Write it all down in a while, when there is less to do.
pub fn seen(file: PathBuf, by_windows: bool) {
    step("the dashboard is there");
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(6));
        let now = START.get_or_init(Instant::now).elapsed().as_secs_f64();
        let steps = STEPS.lock().unwrap().take().unwrap_or_default();
        // Loading the program comes before the first step.
        let (waited, loading) = platform::start_times().map_or((None, 0.0), |(w, since)| (w, (since - now).max(0.0)));
        let _ = std::fs::write(file, tell(&steps, loading, waited.filter(|_| by_windows)));
    });
}

fn tell(steps: &[(&str, f64)], loading: f64, waited: Option<f64>) -> String {
    let mut out = format!("The last start of RX360 {}\r\n\r\n", env!("CARGO_PKG_VERSION"));
    if let Some(w) = waited {
        let _ = write!(out, "{w:8.2} s  from the desktop starting until Windows started RX360\r\n\r\nFrom then on:\r\n");
    }
    for (what, t) in steps {
        let _ = write!(out, "{:8.3} s  {what}\r\n", loading + t);
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn tells_what_windows_took_apart_from_what_rx360_took() {
        let steps = [("the program is loaded", 0.0), ("the dashboard is there", 0.5)];
        let text = super::tell(&steps, 0.125, Some(12.0));
        assert!(text.contains("   12.00 s  from the desktop") && text.contains("   0.125 s  the program is loaded") && text.contains("   0.625 s  the dashboard"), "{text}");
        assert!(!super::tell(&steps, 0.0, None).contains("Windows"));
    }
}
