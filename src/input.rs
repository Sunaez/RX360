//! Reads controllers on their own threads: Xbox 360 and compatible ones through XInput, and any other through
//! gilrs, which is only for those who have no controller of the first kind.
use crate::{
    battery::bars,
    pad::{Battery, Pad, Pads, Snap, bit},
    state::Action,
};
use gilrs::{Axis, Button, Gilrs, PowerInfo};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
    time::{Duration, Instant},
};

pub enum Event {
    /// What was pressed, and the number of the controller, from 1 to 8.
    Action(Action, u8),
    /// A controller was plugged in or out, or its battery changed. The second is whether these are the ones of
    /// Windows, which Xenia knows by the same numbers.
    Pads(Pads, bool),
    /// Whether the controller that was to be turned off is off.
    #[cfg_attr(not(windows), allow(dead_code))]
    Off(bool),
}

/// The controller on which something was pressed last, wherever that went. Zero is none so far.
static LAST: AtomicU8 = AtomicU8::new(0);
/// A button is down on one of them.
static TOUCHED: AtomicBool = AtomicBool::new(false);
/// The controllers that were there last, a bit for each.
#[cfg(windows)]
static THERE: AtomicU8 = AtomicU8::new(0);

/// See now who presses something. While a game has the controllers, they are only looked at now and then.
pub fn look() {
    #[cfg(windows)]
    if let Some(xi) = crate::platform::XInput::load() {
        let there = THERE.load(Ordering::Relaxed);
        for i in (0..4u8).filter(|i| there & 1 << i != 0) {
            if xi.read(i.into()).is_some_and(|s| s.buttons != 0) {
                LAST.store(i + 1, Ordering::Relaxed);
            }
        }
    }
}

/// The number of the controller on which something was pressed last, also if that was in a game.
pub fn last() -> Option<u8> {
    Some(LAST.load(Ordering::Relaxed)).filter(|n| *n != 0)
}
pub fn touched() -> bool {
    TOUCHED.load(Ordering::Relaxed)
}

/// No controller has this number.
const ANY: u8 = u8::MAX;

#[derive(Clone, Default)]
pub struct Shared {
    /// The launcher or its Guide should receive the controller.
    pub live: Arc<AtomicBool>,
    /// The controllers that XInput sees, a bit for each.
    xinput: Arc<AtomicU8>,
    /// How many others there are, which only count while there is no Xbox one.
    others: Arc<AtomicU8>,
    /// Those of them that are from a PlayStation: true for a DualSense.
    sony: Arc<std::sync::Mutex<Vec<bool>>>,
    /// Turn off the controller with this number, or the one that was used last. Zero is none.
    off: Arc<AtomicU8>,
    found: Arc<Mutex<Found>>,
}

/// Which of the two threads knows of a controller.
#[derive(Clone, Copy, Debug, PartialEq)]
enum By {
    #[cfg_attr(not(windows), allow(dead_code))]
    XInput,
    Others,
}

/// What each thread has found, once it has looked, and what was told of that.
#[derive(Default)]
struct Found {
    by: [Option<Pads>; 2],
    told: Option<(Pads, By)>,
}

impl Found {
    /// The controllers that can be used, if that is news. Others only count while there is no Xbox one. Before both
    /// threads have looked that is not known, and those that are there from the start are to be known all at once.
    fn put(&mut self, by: By, pads: Pads) -> Option<(Pads, By)> {
        self.by[by as usize] = Some(pads);
        let all = match self.by {
            [Some(xinput), _] if xinput.iter().any(Option::is_some) => (xinput, By::XInput),
            [Some(_), Some(others)] => (others, By::Others),
            _ => return None,
        };
        (self.told.replace(all) != Some(all)).then_some(all)
    }
}

impl Shared {
    /// The controllers that are on.
    /// The same for PS3 games.
    pub fn for_ps3(&self) -> crate::ps3::config::Pads {
        crate::ps3::config::Pads { xinput: self.here().xinput, sony: self.sony.lock().map(|s| s.clone()).unwrap_or_default() }
    }

    pub fn here(&self) -> crate::ps2::config::Pads {
        let bits = self.xinput.load(Ordering::Relaxed);
        crate::ps2::config::Pads { xinput: (0..4).filter(|i| bits & 1 << i != 0).collect(), others: self.others.load(Ordering::Relaxed) }
    }

    /// Returns false if no controller is there that could be turned off. Otherwise an event tells how it went.
    pub fn turn_off(&self, pad: Option<u8>) -> bool {
        let there = self.xinput.load(Ordering::Relaxed) != 0;
        if there {
            self.off.store(pad.unwrap_or(ANY), Ordering::Relaxed);
        }
        there
    }

    /// Returns false once the app has closed.
    fn tell(&self, by: By, pads: Pads, send: &impl Fn(Event) -> bool) -> bool {
        // Kept locked while sending, so that the newest is told last.
        let mut found = self.found.lock().unwrap();
        found.put(by, pads).is_none_or(|(all, by)| send(Event::Pads(all, by == By::XInput)))
    }
}

/// `send` returns false once the app has closed.
pub fn start(shared: Shared, send: impl Fn(Event) -> bool + Clone + Send + 'static) {
    #[cfg(windows)]
    {
        let (shared, send) = (shared.clone(), send.clone());
        std::thread::spawn(move || xinput(shared, send));
    }
    #[cfg(not(windows))]
    shared.tell(By::XInput, Pads::default(), &send);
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

/// The first number that is free, counting from 1. `taken` has a bit for each that is not.
fn free_number(taken: u8) -> u8 {
    (taken.trailing_ones() as u8 + 1).min(8)
}

fn battery(p: PowerInfo) -> Battery {
    match p {
        PowerInfo::Unknown => Battery::Unknown,
        PowerInfo::Wired => Battery::Wired,
        PowerInfo::Charging(n) => Battery::Charging(bars(n)),
        // Also said of one that is full and not on a cable.
        PowerInfo::Charged => Battery::Level(3),
        PowerInfo::Discharging(n) => Battery::Level(bars(n)),
    }
}

/// When to look at the batteries again. A controller that has just come does not tell everything at once.
fn next_check(now: f64, came: f64) -> f64 {
    now + if now - came < 12.0 { 2.0 } else { 30.0 }
}

/// How long it may take until all controllers are found that are there from the start.
const SETTLING: f64 = 2.0;

/// Sleeps until a controller does something, and looks now and then which ones there are.
fn others(shared: Shared, send: impl Fn(Event) -> bool) {
    let mut gilrs = match Gilrs::new() {
        Ok(g) => g,
        Err(e) => {
            shared.tell(By::Others, Pads::default(), &send);
            return crate::note!(Warn, "input", "controllers cannot be used"; error = e);
        }
    };
    let t0 = Instant::now();
    let mut pads: HashMap<gilrs::GamepadId, (Pad, u8)> = HashMap::new();
    // Their batteries by number, and when to look at them again.
    let mut batteries = Pads::default();
    let mut check = SETTLING;
    let mut came = 0.0;
    loop {
        let now = t0.elapsed().as_secs_f64();
        let wait = if pads.values().any(|p| p.0.repeating()) {
            Some(Duration::from_millis(8))
        } else if now < SETTLING {
            Some(Duration::from_secs_f64(SETTLING - now + 0.01))
        } else {
            // An Xbox controller may take the number of one of these without any of them being touched.
            (!pads.is_empty()).then_some(Duration::from_secs(1))
        };
        gilrs.next_event_blocking(wait);
        while gilrs.next_event().is_some() {}
        let live = shared.live.load(Ordering::Relaxed);
        // Windows shows an Xbox controller to both threads, and a PlayStation one that a program makes into an
        // Xbox one is there a second time. Every press would count twice, the second time as a guest's.
        if shared.xinput.load(Ordering::Relaxed) != 0 {
            pads.clear();
            batteries = Pads::default();
            if !shared.tell(By::Others, batteries, &send) {
                return;
            }
            continue;
        }
        pads.retain(|id, _| gilrs.connected_gamepad(*id).is_some());
        let mut open = true;
        for (id, p) in gilrs.gamepads() {
            let taken = pads.values().fold(0, |n, p| n | 1 << (p.1 - 1));
            let (pad, number) = pads.entry(id).or_insert_with(|| (Pad::default(), free_number(taken)));
            pad.update(&snapshot(&p), t0.elapsed().as_secs_f64(), live, |a| open &= send(Event::Action(a, *number)));
        }
        shared.others.store(pads.len() as u8, Ordering::Relaxed);
        if let Ok(mut s) = shared.sony.lock() {
            *s = gilrs.gamepads().filter(|(_, p)| p.vendor_id() == Some(0x054C)).map(|(_, p)| matches!(p.product_id(), Some(0x0CE6 | 0x0DF2))).collect();
        }
        let now = t0.elapsed().as_secs_f64();
        let there = |n: usize| pads.values().any(|p| p.1 as usize == n + 1);
        let changed = (0..batteries.len()).any(|n| batteries[n].is_some() != there(n));
        if now >= SETTLING && (changed || now >= check) {
            if changed {
                came = now;
            }
            check = next_check(now, came);
            batteries = Pads::default();
            #[cfg(windows)]
            let mut models = [None; crate::notice::PLAYERS];
            for (id, p) in &pads {
                let g = gilrs.connected_gamepad(*id);
                batteries[p.1 as usize - 1] = g.map(|g| battery(g.power_info()));
                #[cfg(windows)]
                {
                    models[p.1 as usize - 1] = g.and_then(|g| g.vendor_id().zip(g.product_id()));
                }
            }
            #[cfg(windows)]
            if !pads.is_empty() {
                crate::battery::look();
                batteries = crate::battery::merge(batteries, &models, &crate::battery::found());
            }
            open &= shared.tell(By::Others, batteries, &send);
        }
        if !open {
            return;
        }
    }
}

#[cfg(windows)]
fn xinput(shared: Shared, send: impl Fn(Event) -> bool) {
    use crate::platform::XInput;
    let Some(xi) = XInput::load() else {
        shared.tell(By::XInput, Pads::default(), &send);
        return crate::note!(Warn, "input", "XInput is not available");
    };
    let t0 = Instant::now();
    let mut pads: [Pad; 4] = Default::default();
    let mut last: [Option<Snap>; 4] = [None; 4];
    let mut known: Option<Pads> = None;
    let mut batteries = Pads::default();
    let (mut look, mut check, mut active, mut came) = (0.0, 0.0, 0.0, 0.0);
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
                    if s.buttons != 0 {
                        LAST.store(i as u8 + 1, Ordering::Relaxed);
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
                (check, came) = (0.0, now);
            }
            last[i] = snap;
        }
        TOUCHED.store(last.iter().flatten().any(Snap::pressed), Ordering::Relaxed);
        let off = shared.off.swap(0, Ordering::Relaxed);
        if off != 0 {
            // With nothing but a mouse used so far, it is the first one there is.
            let i = (off <= 4).then(|| usize::from(off) - 1).or(used).filter(|&i| last[i].is_some()).or_else(|| last.iter().position(Option::is_some));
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
        let there = last.iter().enumerate().fold(0, |n, (i, s)| n | (s.is_some() as u8) << i);
        shared.xinput.store(there, Ordering::Relaxed);
        THERE.store(there, Ordering::Relaxed);
        if now >= check {
            check = next_check(now, came);
            for i in 0..4 {
                batteries[i] = last[i].map(|_| xi.battery(i as u32).unwrap_or(Battery::Unknown));
            }
            if there != 0 {
                crate::battery::look();
                let models: [_; 4] = std::array::from_fn(|i| last[i].and_then(|_| xi.model(i as u32)));
                batteries = crate::battery::merge(batteries, &models, &crate::battery::found());
            }
        }
        if known != Some(batteries) {
            known = Some(batteries);
            open &= shared.tell(By::XInput, batteries, &send);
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
    fn controllers_get_the_first_free_number() {
        assert_eq!([0, 0b1, 0b101, 0b1111, 0b1111_1111].map(free_number), [1, 2, 2, 5, 8]);
    }

    #[test]
    fn other_controllers_count_only_without_an_xbox_one() {
        let pads = |all: &[usize]| -> Pads { std::array::from_fn(|i| all.contains(&(i + 1)).then_some(Battery::Wired)) };
        let mut f = Found::default();
        assert_eq!(f.put(By::XInput, pads(&[])), None, "the others may be there");
        assert_eq!(f.put(By::Others, pads(&[1, 2, 3, 4, 5])), Some((pads(&[1, 2, 3, 4, 5]), By::Others)));
        assert_eq!(f.put(By::Others, pads(&[1, 2, 3, 4, 5])), None);
        assert_eq!(f.put(By::XInput, pads(&[1])), Some((pads(&[1]), By::XInput)), "at once");
        assert_eq!(f.put(By::Others, pads(&[])), None);
        assert_eq!(f.put(By::XInput, pads(&[])), Some((pads(&[]), By::Others)), "it is gone again");
        assert_eq!([0, 15, 50, 100].map(|n| battery(PowerInfo::Discharging(n))), [0, 1, 2, 3].map(Battery::Level));
        assert_eq!([PowerInfo::Charging(50), PowerInfo::Charged, PowerInfo::Wired].map(battery), [Battery::Charging(2), Battery::Level(3), Battery::Wired]);
    }
}
