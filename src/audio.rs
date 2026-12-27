//! Interface sounds, synthesised at start-up so no Xbox audio is needed.
use kira::{
    AudioManager, AudioManagerSettings, Frame,
    sound::static_sound::{StaticSoundData, StaticSoundSettings},
};
use std::{f32::consts::TAU, sync::mpsc};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sound {
    Focus,
    Tab,
    Select,
    Back,
    Start,
    GuideOpen,
    GuideClose,
}

const RATE: u32 = 48_000;

fn synth(secs: f32, f: impl Fn(f32) -> f32) -> StaticSoundData {
    let n = (secs * RATE as f32) as usize;
    let frames = (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            // Short fades at both ends prevent clicks.
            let edge = (t / 0.002).min((secs - t) / 0.01).clamp(0.0, 1.0);
            Frame::from_mono(f(t) * edge)
        })
        .collect();
    StaticSoundData { sample_rate: RATE, frames, settings: StaticSoundSettings::new(), slice: None }
}

fn bell(t: f32, at: f32, hz: f32, decay: f32) -> f32 {
    if t < at { 0.0 } else { ((t - at) * hz * TAU).sin() * (-(t - at) * decay).exp() }
}

/// Audio opens on its own thread: a slow or missing device must not delay the first frame.
pub fn start() -> mpsc::Sender<Sound> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut manager = match AudioManager::<kira::DefaultBackend>::new(AudioManagerSettings::default()) {
            Ok(m) => m,
            Err(e) => return eprintln!("no audio: {e}"),
        };
        let focus = synth(0.05, |t| 0.10 * bell(t, 0.0, 1500.0, 90.0));
        let tab = synth(0.22, |t| {
            let env = (t / 0.22 * std::f32::consts::PI).sin().powi(2);
            0.13 * env * ((t * (380.0 + 900.0 * t) * TAU).sin() + 0.4 * (t * 1130.0 * TAU).sin())
        });
        let select = synth(0.18, |t| 0.16 * (bell(t, 0.0, 784.0, 30.0) + bell(t, 0.045, 1175.0, 26.0)));
        let back = synth(0.18, |t| 0.16 * (bell(t, 0.0, 740.0, 30.0) + bell(t, 0.045, 494.0, 26.0)));
        let start = synth(1.2, |t| {
            0.11 * (bell(t, 0.0, 392.0, 4.0) + bell(t, 0.09, 587.0, 4.0) + bell(t, 0.18, 784.0, 3.5))
        });
        // A soft rising or falling sweep under two notes.
        let sweep = |t: f32, up: bool| {
            let (a, b, lo, hi) = if up { (523.0, 784.0, 160.0, 900.0) } else { (784.0, 523.0, 340.0, -500.0) };
            let env = (t / 0.3 * std::f32::consts::PI).sin().max(0.0).powi(2);
            0.09 * env * (t * (lo + hi * t) * TAU).sin() + 0.12 * (bell(t, 0.02, a, 16.0) + bell(t, 0.09, b, 13.0))
        };
        let guide_open = synth(0.3, |t| sweep(t, true));
        let guide_close = synth(0.3, |t| sweep(t, false));
        for s in rx {
            let data = match s {
                Sound::Focus => &focus,
                Sound::Tab => &tab,
                Sound::Select => &select,
                Sound::Back => &back,
                Sound::Start => &start,
                Sound::GuideOpen => &guide_open,
                Sound::GuideClose => &guide_close,
            };
            let _ = manager.play(data.clone());
        }
    });
    tx
}
