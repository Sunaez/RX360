//! How full the batteries of controllers are, as Windows itself knows it. XInput only tells that of controllers on
//! Microsoft's own wireless adapters, and not of those on Bluetooth. So two more places are read: the battery reports
//! of Windows.Gaming.Input, and the percentage that Windows shows under its Bluetooth settings. Neither knows the numbers
//! of the players, so what they say is matched by the maker and model of the controller.
#![cfg_attr(not(windows), allow(dead_code))]
use crate::pad::{Battery, Pads};

/// The maker and the model, as USB and Bluetooth number them.
pub type Model = (u16, u16);

/// What one controller is said to have.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub model: Model,
    pub battery: Battery,
}

/// What each of the two places says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub reports: Vec<Reading>,
    pub bluetooth: Vec<Reading>,
}

/// What the Guide tells apart: one red bar that flashes, one red bar, two bars, three, and three green ones.
pub fn step(percent: u8) -> u8 {
    match percent {
        0..=9 => 0,
        10..=29 => 1,
        30..=69 => 2,
        70..=89 => 3,
        _ => 4,
    }
}

/// XInput has only four: empty, low, medium and full.
pub fn xinput_step(level: u8) -> u8 {
    [0, 1, 2].get(usize::from(level)).copied().unwrap_or(4)
}

/// What a battery report means. Without a percentage, a controller on a cable is known to be on one, at least.
fn told(wired: bool, charging: bool, percent: Option<u8>) -> Battery {
    match percent.map(step) {
        Some(n) if wired || charging => Battery::Charging(n),
        Some(n) => Battery::Level(n),
        None if wired => Battery::Wired,
        None => Battery::Unknown,
    }
}

/// What to show for each controller: what Windows knows if it is certain which one is meant, and otherwise what was `known`.
pub fn merge(known: Pads, models: &[Option<Model>], found: &Found) -> Pads {
    let model = |i: usize| models.get(i).copied().flatten();
    std::array::from_fn(|i| {
        let was = known[i]?;
        let here = || (0..known.len()).filter(|&n| known[n].is_some());
        let certain = |all: &[Reading]| {
            let mut same: Vec<_> = all.iter().filter(|r| Some(r.model) == model(i)).collect();
            let mut pads = here().filter(|&n| model(n) == model(i)).count();
            // Some drivers give the model another number. With only one of each there is no doubt.
            if same.is_empty() && here().count() == 1 && all.len() == 1 && model(i).is_none_or(|m| m.0 == all[0].model.0) {
                (same, pads) = (vec![&all[0]], 1);
            }
            // Two of one model cannot be told apart, unless both are as full.
            let b = same.first()?.battery;
            (same.len() == pads && same.iter().all(|r| r.battery == b)).then_some(b)
        };
        // A mouse has a battery there as well, so only the very same model counts.
        let bluetooth: Vec<_> = found.bluetooth.iter().copied().filter(|r| Some(r.model) == model(i)).collect();
        let full = |b: &Battery| matches!(b, Battery::Level(_) | Battery::Charging(_));
        let report = certain(&found.reports);
        // If nobody knows how full it is, Windows still knows better than XInput whether it is on a cable.
        Some(report.filter(full).or_else(|| certain(&bluetooth)).or(Some(was).filter(full)).or(report).unwrap_or(was))
    })
}

/// The model and the address in the name that Windows gives to the part of a Bluetooth device that is a controller, mouse
/// or keyboard. There is one form for Bluetooth LE and one for the older kind:
///   BTHLEDEVICE\{00001812-...}_DEV_VID&02045E_PID&0B13_REV&0509_AABBCCDDEEFF\9&1A2B3C&0&0024
///   BTHENUM\{00001124-...}_VID&0002045E_PID&02E0\7&1A2B3C&0&AABBCCDDEEFF_C00000000
fn bluetooth_name(id: &str) -> Option<(Model, String)> {
    let id = id.to_ascii_uppercase();
    let mut parts = id.split('\\');
    let (_, kind, place) = (parts.next()?, parts.next()?, parts.next()?);
    let le = kind.starts_with("{00001812-");
    if !le && !kind.starts_with("{00001124-") {
        return None;
    }
    // The maker comes after a number that says who gave it its own.
    let number = |key: &str| {
        let digits = kind.split_once(key)?.1.split('_').next()?;
        u16::from_str_radix(digits.get(digits.len().checked_sub(4)?..)?, 16).ok()
    };
    let address = if le { kind.rsplit('_').next()? } else { place.rsplit('&').next()?.split('_').next()? };
    let good = address.len() == 12 && address.bytes().all(|b| b.is_ascii_hexdigit());
    good.then_some(((number("_VID&")?, number("_PID&")?), address.to_string()))
}

#[cfg(windows)]
pub use windows_side::{found, look};

#[cfg(windows)]
mod windows_side {
    use super::*;
    use std::sync::{Mutex, OnceLock};
    use windows::{Gaming::Input::RawGameController, System::Power::BatteryStatus};
    use windows_sys::{
        Win32::{Devices::DeviceAndDriverInstallation::*, Foundation::DEVPROPKEY},
        core::GUID,
    };

    static FOUND: Mutex<Found> = Mutex::new(Found { reports: vec![], bluetooth: vec![] });

    /// What was read last.
    pub fn found() -> Found {
        FOUND.lock().map(|f| f.clone()).unwrap_or_default()
    }

    /// Read them again. That may take a while, so it has a thread of its own and does not hold up the buttons.
    pub fn look() {
        static THREAD: OnceLock<std::thread::Thread> = OnceLock::new();
        let watch = || {
            loop {
                let new = read();
                if let Ok(mut f) = FOUND.lock()
                    && *f != new
                {
                    crate::note!(Info, "input", "batteries of controllers"; windows = format!("{:04X?}", new.reports), bluetooth = format!("{:04X?}", new.bluetooth));
                    *f = new;
                }
                std::thread::park();
            }
        };
        THREAD.get_or_init(|| std::thread::spawn(watch).thread().clone()).unpark();
    }

    pub(super) fn read() -> Found {
        Found { reports: reports(), bluetooth: bluetooth() }
    }

    /// Every controller that Windows.Gaming.Input knows, also those without a battery.
    fn reports() -> Vec<Reading> {
        let Ok(all) = RawGameController::RawGameControllers() else { return vec![] };
        // Not with an iterator: that crashes in a program started by Steam (gilrs issue 132).
        let all = (0..all.Size().unwrap_or(0)).filter_map(|i| all.GetAt(i).ok());
        all.filter_map(|c| {
            let model = (c.HardwareVendorId().ok()?, c.HardwareProductId().ok()?);
            let (charging, percent) = report(&c).unwrap_or_default();
            Some(Reading { model, battery: told(!c.IsWireless().unwrap_or(false), charging, percent) })
        })
        .collect()
    }

    /// Whether it is charging, and how full it is. Nothing is an error here if it has no battery.
    fn report(c: &RawGameController) -> windows::core::Result<(bool, Option<u8>)> {
        let r = c.TryGetBatteryReport()?;
        let status = r.Status()?;
        if status == BatteryStatus::NotPresent {
            return Ok((false, None));
        }
        let full = r.FullChargeCapacityInMilliwattHours()?.Value()?;
        let left = r.RemainingCapacityInMilliwattHours()?.Value()?;
        let percent = (full > 0).then(|| (left as f64 / full as f64 * 100.0).round().clamp(0.0, 100.0) as u8);
        Ok((status == BatteryStatus::Charging, percent))
    }

    /// The controllers, mice and keyboards on Bluetooth that are connected and tell how full they are.
    fn bluetooth() -> Vec<Reading> {
        const BATTERY: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x104EA319_6EE2_4701_BD47_8DDBF425BBE5), pid: 2 };
        const CONNECTED: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x83DA6326_97A6_4088_9453_A1923F573B29), pid: 15 };
        let mut out = vec![];
        for (parts, kind) in [("BTHLEDevice", "BTHLE"), ("BTHENUM", "BTHENUM")] {
            let parts: Vec<_> = ids(parts).iter().filter_map(|id| bluetooth_name(id)).collect();
            if parts.is_empty() {
                continue;
            }
            let devices = ids(kind);
            let mut done = vec![];
            for (model, address) in parts {
                // One device can have several such parts.
                if done.contains(&address) {
                    continue;
                }
                let start = format!("{kind}\\DEV_{address}\\");
                let Some(device) = devices.iter().find(|d| d.to_ascii_uppercase().starts_with(&start)) else { continue };
                // A paired device stays in the list with its last percentage when it is off.
                if let Some(percent) = property(device, &BATTERY).filter(|p| *p <= 100)
                    && property(device, &CONNECTED) != Some(0)
                {
                    out.push(Reading { model, battery: Battery::Level(step(percent)) });
                }
                done.push(address);
            }
        }
        out
    }

    /// The names of all devices of one kind that are there.
    pub(super) fn ids(kind: &str) -> Vec<String> {
        let kind: Vec<u16> = kind.encode_utf16().chain([0]).collect();
        let flags = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
        let mut len = 0;
        // SAFETY: the filter ends in a zero, and the buffer has the length that is given.
        let all = unsafe {
            if CM_Get_Device_ID_List_SizeW(&mut len, kind.as_ptr(), flags) != CR_SUCCESS || len == 0 {
                return vec![];
            }
            let mut all = vec![0u16; len as usize];
            if CM_Get_Device_ID_ListW(kind.as_ptr(), all.as_mut_ptr(), len, flags) != CR_SUCCESS {
                return vec![];
            }
            all
        };
        all.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
    }

    /// A property that is a single byte: a small number, or yes (255) or no (0).
    fn property(id: &str, key: &DEVPROPKEY) -> Option<u8> {
        let id: Vec<u16> = id.encode_utf16().chain([0]).collect();
        let (mut node, mut kind, mut value, mut len) = (0, 0, 0u8, 1);
        // SAFETY: the name ends in a zero, and the buffer is one byte, as `len` says.
        unsafe {
            (CM_Locate_DevNodeW(&mut node, id.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) == CR_SUCCESS
                && CM_Get_DevNode_PropertyW(node, key, &mut kind, &mut value, &mut len, 0) == CR_SUCCESS
                && len == 1)
                .then_some(value)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Battery::*;

    const XBOX: Model = (0x045E, 0x0B13);
    const ELITE: Model = (0x045E, 0x0B22);
    const MOUSE: Model = (0x045E, 0x0823);

    fn all(v: &[(Model, Battery)]) -> Vec<Reading> {
        v.iter().map(|&(model, battery)| Reading { model, battery }).collect()
    }
    fn shown(known: &[Battery], models: &[Option<Model>], reports: &[(Model, Battery)], bluetooth: &[(Model, Battery)]) -> Vec<Battery> {
        let known = std::array::from_fn(|i| known.get(i).copied());
        merge(known, models, &Found { reports: all(reports), bluetooth: all(bluetooth) }).into_iter().flatten().collect()
    }

    #[test]
    fn a_percentage_is_one_of_five_steps() {
        assert_eq!([0, 9, 10, 29, 30, 69, 70, 89, 90, 100].map(step), [0, 0, 1, 1, 2, 2, 3, 3, 4, 4]);
        assert_eq!([0, 1, 2, 3].map(xinput_step), [0, 1, 2, 4]);
    }

    #[test]
    fn a_cable_is_told_with_or_without_how_full_it_is() {
        assert_eq!([told(true, false, None), told(true, false, Some(50)), told(true, true, Some(95))], [Wired, Charging(2), Charging(4)]);
        assert_eq!([told(false, false, None), told(false, false, Some(50)), told(false, true, Some(50))], [Unknown, Level(2), Charging(2)]);
    }

    #[test]
    fn windows_knows_what_xinput_does_not() {
        assert_eq!(shown(&[Unknown], &[Some(XBOX)], &[(XBOX, Level(2))], &[]), [Level(2)]);
        assert_eq!(shown(&[Wired], &[Some(XBOX)], &[(XBOX, Charging(1))], &[]), [Charging(1)]);
        assert_eq!(shown(&[Unknown], &[Some(XBOX)], &[(XBOX, Unknown)], &[(XBOX, Level(1))]), [Level(1)], "only Bluetooth says it");
        assert_eq!(shown(&[Level(3)], &[Some(XBOX)], &[(XBOX, Unknown)], &[]), [Level(3)], "only XInput says it");
        assert_eq!(shown(&[Wired], &[Some(XBOX)], &[(XBOX, Wired)], &[]), [Wired], "it has none");
        assert_eq!(shown(&[Wired], &[Some(XBOX)], &[(XBOX, Unknown)], &[]), [Unknown], "XInput takes it for one on a cable");
        assert_eq!(shown(&[Unknown], &[Some(XBOX)], &[(XBOX, Wired)], &[]), [Wired], "it is on a cable after all");
        assert_eq!(shown(&[], &[], &[(XBOX, Level(2))], &[]), [], "nobody is there");
    }

    #[test]
    fn nobody_gets_the_battery_of_another() {
        let two = [Some(ELITE), Some(XBOX)];
        assert_eq!(shown(&[Unknown; 2], &two, &[(XBOX, Level(1)), (ELITE, Level(3))], &[]), [Level(3), Level(1)], "in any order");
        let same = [Some(XBOX); 2];
        assert_eq!(shown(&[Unknown; 2], &same, &[(XBOX, Level(1)), (XBOX, Level(3))], &[]), [Unknown; 2]);
        assert_eq!(shown(&[Unknown; 2], &same, &[(XBOX, Level(2)), (XBOX, Level(2))], &[]), [Level(2); 2]);
        assert_eq!(shown(&[Wired, Unknown], &same, &[], &[(XBOX, Level(2))]), [Wired, Unknown], "one of the two, but which?");
        assert_eq!(shown(&[Unknown], &[Some(XBOX)], &[], &[(MOUSE, Level(1))]), [Unknown], "a mouse");
    }

    #[test]
    fn one_controller_may_have_two_numbers() {
        assert_eq!(shown(&[Unknown], &[Some((0x045E, 0x02FF))], &[(XBOX, Level(2))], &[]), [Level(2)]);
        assert_eq!(shown(&[Unknown], &[None], &[(XBOX, Level(2))], &[]), [Level(2)]);
        assert_eq!(shown(&[Unknown], &[Some(XBOX)], &[((0x054C, 0x0CE6), Level(2))], &[]), [Unknown], "another maker");
        assert_eq!(shown(&[Unknown; 2], &[None, None], &[(XBOX, Level(2))], &[]), [Unknown; 2]);
    }

    #[test]
    fn bluetooth_names() {
        let le = r"BTHLEDevice\{00001812-0000-1000-8000-00805f9b34fb}_Dev_VID&02045e_PID&0b13_REV&0509_aabbccddeeff\9&1a2b3c&0&0024";
        assert_eq!(bluetooth_name(le), Some((XBOX, "AABBCCDDEEFF".into())));
        let old = r"BTHENUM\{00001124-0000-1000-8000-00805f9b34fb}_VID&0002045e_PID&02e0\7&1a2b3c&0&AABBCCDDEEFF_C00000000";
        assert_eq!(bluetooth_name(old), Some(((0x045E, 0x02E0), "AABBCCDDEEFF".into())));
        for other in [
            r"BTHLEDevice\{0000180f-0000-1000-8000-00805f9b34fb}_Dev_VID&02045e_PID&0b13_REV&0509_aabbccddeeff\9&1a2b3c&0&0024",
            r"BTHENUM\{00001124-0000-1000-8000-00805f9b34fb}_LOCALMFG&0002\7&1a2b3c&0&AABBCCDDEEFF_C00000000",
            r"BTHENUM\Dev_AABBCCDDEEFF\7&1a2b3c&0&BluetoothDevice_AABBCCDDEEFF",
            r"BTHLEDevice\{00001812-0000-1000-8000-00805f9b34fb}",
            "",
        ] {
            assert_eq!(bluetooth_name(other), None, "{other}");
        }
    }

    /// Whatever is plugged in, asking Windows works and ends.
    #[cfg(windows)]
    #[test]
    fn windows_can_be_asked() {
        let all = super::windows_side::read();
        println!("{all:04X?}");
        assert!(windows::Gaming::Input::RawGameController::RawGameControllers().and_then(|c| c.Size()).is_ok());
        assert!(super::windows_side::ids("ROOT").iter().all(|id| id.contains('\\')));
        assert!(all.bluetooth.iter().all(|r| matches!(r.battery, Level(0..=4))));
        look();
        assert_eq!(merge(Pads::default(), &[], &found()), Pads::default());
    }
}
