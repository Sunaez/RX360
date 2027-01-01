//! Reads controllers on their own threads: Xbox 360 and compatible ones through XInput, others
//! (PlayStation, Switch) through gilrs.
use crate::{
    pad::{Pad, Pads, Snap, bit},
    state::Action,
};
use gilrs::{Axis, Button, Gilrs};
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
    time::{Duration, Instant},
};

pub enum Event {
    /// What was pressed, and the number of the controller, from 1 to 8.
    Action(Action, u8),
    /// A controller was plugged in or out, or its battery changed.
    Pads(Pads),
    /// Whether the controller that was to be turned off is off.
    #[cfg_attr(not(windows), allow(dead_code))]
    Off(bool),
}

#[derive(Clone, Default)]
pub struct Shared {
    /// The launcher or its Guide should receive the controller.
    pub live: Arc<AtomicBool>,
    /// The controllers that XInput sees, a bit for each.
    xinput: Arc<AtomicU8>,
    /// How many others there are.
    others: Arc<AtomicU8>,
    /// Turn off the controller that was used last.
    off: Arc<AtomicBool>,
}

impl Shared {
    /// The controllers that are on.
    pub fn here(&self) -> crate::ps2::config::Pads {
        let bits = self.xinput.load(Ordering::Relaxed);
        crate::ps2::config::Pads { xinput: (0..4).filter(|i| bits & 1 << i != 0).collect(), others: self.others.load(Ordering::Relaxed) }
    }

    /// Returns false if no controller is there that could be turned off. Otherwise an event tells how it went.
    pub fn turn_off(&self) -> bool {
        let there = self.xinput.load(Ordering::Relaxed) != 0;
        if there {
            self.off.store(true, Ordering::Relaxed);
        }
        there
    }
}

/// `send` returns false once the app has closed.
pub fn start(shared: Shared, send: impl Fn(Event) -> bool + Clone + Send + 'static) {
    #[cfg(windows)]
    {
        let (shared, send) = (shared.clone(), send.clone());
        std::thread::spawn(move || xinput(shared, send));
    }
    std::thread::spawn(move || others(shared, send));
}

fn snapshot(p: &gilrs::Gamepad) -> Snap {
    let map = [
        (Button::DPadUp, bit::UP),
        (Button::DPadDown, bit::DOWN),
        (Button::DPadLeft, bit::LEFT),
        (Button::DPadRight, bit::RIGHT),
        (Button::Start, bit::START),
        (Button::Select, bit::BACK),
        (Button::LeftThumb, bit::LS),
        (Button::RightThumb, bit::RS),
        (Button::LeftTrigger, bit::LB),
        (Button::RightTrigger, bit::RB),
        (Button::Mode, bit::GUIDE),
        (Button::South, bit::A),
        (Button::East, bit::B),
        (Button::West, bit::X),
        (Button::North, bit::Y),
    ];
    let trigger = |b| p.button_data(b).map_or(0.0, |d| d.value());
    Snap {
        buttons: map.iter().filter(|(b, _)| p.is_pressed(*b)).fold(0, |n, (_, v)| n | v),
        lt: trigger(Button::LeftTrigger2),
        rt: trigger(Button::RightTrigger2),
        left: (p.value(Axis::LeftStickX), p.value(Axis::LeftStickY)),
        right: (p.value(Axis::RightStickX), p.value(Axis::RightStickY)),
    }
}

/// Windows shows an Xbox controller to both threads. Leave it to XInput, or every press would count twice.
fn is_ours(vendor: Option<u16>, xinput: bool) -> bool {
    const SONY: u16 = 0x054c;
    const NINTENDO: u16 = 0x057e;
    !xinput || matches!(vendor, Some(SONY | NINTENDO))
}

/// The first number that is free, counting from 1. `taken` has a bit for each that is not.
/// XInput's controllers keep the numbers Windows gives them, and the others get what is left.
fn free_number(taken: u8) -> u8 {
    (taken.trailing_ones() as u8 + 1).min(8)
}

/// Sleeps until a controller does something.
fn others(shared: Shared, send: impl Fn(Event) -> bool) {
    let mut gilrs = match Gilrs::new() {
        Ok(g) => g,
        Err(e) => return crate::note!(Warn, "input", "controllers cannot be used"; error = e),
    };
    let t0 = Instant::now();
    let mut pads: HashMap<gilrs::GamepadId, (Pad, u8)> = HashMap::new();
    loop {
        let wait = pads.values().any(|p| p.0.repeating()).then_some(Duration::from_millis(8));
        gilrs.next_event_blocking(wait);
        while gilrs.next_event().is_some() {}
        let live = shared.live.load(Ordering::Relaxed);
        let windows = shared.xinput.load(Ordering::Relaxed);
        let xinput = windows != 0;
        pads.retain(|id, _| gilrs.connected_gamepad(*id).is_some());
        let mut open = true;
        for (id, p) in gilrs.gamepads().filter(|(_, p)| is_ours(p.vendor_id(), xinput)) {
            let taken = pads.iter().filter(|(other, _)| **other != id).fold(windows, |n, (_, p)| n | 1 << (p.1 - 1));
            let (pad, number) = pads.entry(id).or_insert_with(|| (Pad::default(), free_number(taken)));
            // An Xbox controller that came later may have been given this one's number.
            if windows & 1 << (*number - 1) != 0 {
                *number = free_number(taken);
            }
            pad.update(&snapshot(&p), t0.elapsed().as_secs_f64(), live, |a| open &= send(Event::Action(a, *number)));
        }
        shared.others.store(pads.len() as u8, Ordering::Relaxed);
        if !open {
            return;
        }
    }
}

#[cfg(windows)]
fn xinput(shared: Shared, send: impl Fn(Event) -> bool) {
    use crate::{pad::Battery, platform::XInput};
    let Some(xi) = XInput::load() else { return crate::note!(Warn, "input", "XInput is not available") };
    let t0 = Instant::now();
    let mut pads: [Pad; 4] = Default::default();
    let mut last: [Option<Snap>; 4] = [None; 4];
    let mut known: Option<Pads> = None;
    let mut batteries: Pads = [None; 4];
    let (mut look, mut check, mut active) = (0.0, 0.0, 0.0);
    // The controller that did something last, and one that was told to turn off, with the time it has for that.
    let mut used = None;
    let mut leaving: Option<(usize, f64)> = None;
    loop {
        let now = t0.elapsed().as_secs_f64();
        let live = shared.live.load(Ordering::Relaxed);
        // Asking about an empty slot can take a millisecond or more, so do that only now and then.
        let looking = now >= look;
        if looking {
            look = now + 1.5;
        }
        let mut open = true;
        for i in 0..4 {
            if last[i].is_none() && !looking {
                continue;
            }
            let snap = xi.read(i as u32);
            match &snap {
                Some(s) => {
                    if last[i].as_ref() != Some(s) {
                        active = now;
                    }
                    pads[i].update(s, now, live, |a| {
                        used = Some(i);
                        open &= send(Event::Action(a, i as u8 + 1));
                    });
                }
                // Unplugged with a button down: do not leave it held.
                None => pads[i] = Pad::default(),
            }
            if snap.is_some() != last[i].is_some() {
                check = 0.0;
            }
            last[i] = snap;
        }
        if shared.off.swap(false, Ordering::Relaxed) {
            // With nothing but a mouse used so far, it is the first one there is.
            let i = used.filter(|&i| last[i].is_some()).or_else(|| last.iter().position(Option::is_some));
            match i.filter(|&i| batteries[i] != Some(Battery::Wired) && xi.turn_off(i as u32)) {
                Some(i) => leaving = Some((i, now + 3.0)),
                None => open &= send(Event::Off(false)),
            }
        }
        // Some accept that and stay on, so wait and see.
        if let Some((i, until)) = leaving
            && (last[i].is_none() || now > until)
        {
            leaving = None;
            open &= send(Event::Off(last[i].is_none()));
        }
        shared.xinput.store(last.iter().enumerate().fold(0, |n, (i, s)| n | (s.is_some() as u8) << i), Ordering::Relaxed);
        if now >= check {
            check = now + 30.0;
            for i in 0..4 {
                batteries[i] = last[i].map(|_| xi.battery(i as u32).unwrap_or(Battery::Unknown));
            }
        }
        if known != Some(batteries) {
            known = Some(batteries);
            open &= send(Event::Pads(batteries));
        }
        if !open {
            return;
        }
        // 250 checks a second while in use, twice what the controller itself reports; far fewer
        // when it is lying still or a game is running, when only the Guide matters.
        std::thread::sleep(Duration::from_millis(match () {
            _ if last.iter().all(Option::is_none) => 500,
            _ if !live => 30,
            _ if now - active < 20.0 || pads.iter().any(Pad::repeating) => 4,
            _ => 15,
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controllers_are_numbered_around_those_of_windows() {
        assert_eq!([0, 0b1, 0b101, 0b1111, 0b1111_1111].map(free_number), [1, 2, 2, 5, 8]);
    }

    #[test]
    fn xbox_controllers_are_not_read_twice() {
        assert!(is_ours(Some(0x045e), false) && is_ours(None, false));
        assert!(!is_ours(Some(0x045e), true) && !is_ours(None, true));
        assert!(is_ours(Some(0x054c), true), "a PlayStation controller beside an Xbox one still works");
    }
}
