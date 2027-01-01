//! How full the batteries of controllers are, as Windows itself knows it. XInput only tells that of controllers on
//! Microsoft's own wireless adapters, and not of those on Bluetooth. So two more places are read: the battery reports
//! of Windows.Gaming.Input, and the percentage that Windows shows under its Bluetooth settings. Neither knows the numbers
//! of the players, so what they say is matched by the maker and model of the controller.
//!
//! A controller with a receiver of its own in a USB port is one on a cable to Windows, and always full. Those that are known
//! here are asked themselves, and nothing is shown for the others, as nobody knows it.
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

/// What each of the places says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// The controllers themselves.
    pub own: Vec<Reading>,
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

/// What a battery report means. To Windows, a controller with a receiver in a USB port is on a cable and full, however full
/// it is and whether it charges or not. So that says nothing, and it only charges if Windows says that it does.
fn told(wired: bool, charging: bool, percent: Option<u8>) -> Battery {
    match percent.filter(|p| !wired || *p < 100).map(step) {
        Some(n) if charging => Battery::Charging(n),
        Some(n) => Battery::Level(n),
        None if wired => Battery::Wired,
        None => Battery::Unknown,
    }
}

/// Whether a controller that Windows takes for one on a cable really is on one. Those of Microsoft for the Xbox One and
/// later, Sony and Nintendo have no receivers that look like that. Many others call themselves one for the Xbox 360.
fn has_cable(m: Model) -> bool {
    match m {
        (0x045E, n) => ![0x028E, 0x028F, 0x0291, 0x02A1, 0x0719].contains(&n),
        (0x054C, n) => n != 0x0BA0,
        (0x057E, _) => true,
        _ => false,
    }
}

/// The GameSir Cyclone 2, by the number of its receiver.
const CYCLONE: Model = (0x3537, 0x100B);

/// What the receiver of a GameSir Cyclone 2 sends when it is asked: whether it charges, and a percentage.
fn cyclone(report: &[u8]) -> Option<Battery> {
    let (Some(0x12), Some(&state), Some(&percent @ 0..=100)) = (report.first(), report.get(35), report.get(36)) else { return None };
    Some(if state == 0 { Battery::Level(step(percent)) } else { Battery::Charging(step(percent)) })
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
            // Some drivers give the model another number, or that of a controller for the Xbox 360. With only one of each there
            // is no doubt.
            if same.is_empty() && here().count() == 1 && all.len() == 1 && model(i).is_none_or(|m| m.0 == all[0].model.0 || m == (0x045E, 0x028E)) {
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
        let own = certain(&found.own);
        // If nobody knows how full it is, Windows still knows better than XInput whether it is on a cable.
        let b = own.or(report.filter(full)).or_else(|| certain(&bluetooth)).or(Some(was).filter(full)).or(report).unwrap_or(was);
        Some(if b == Battery::Wired && !model(i).is_some_and(has_cable) { Battery::Unknown } else { b })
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
        Win32::{
            Devices::{DeviceAndDriverInstallation::*, HumanInterfaceDevice::*},
            Foundation::{CloseHandle, DEVPROPKEY, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0},
            Storage::FileSystem::{CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadFile, WriteFile},
            System::{
                IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
                Threading::{CreateEventW, WaitForSingleObject},
            },
        },
        core::GUID,
    };

    static FOUND: Mutex<Found> = Mutex::new(Found { own: vec![], reports: vec![], bluetooth: vec![] });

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
                    crate::note!(Info, "input", "batteries of controllers"; own = format!("{:04X?}", new.own), windows = format!("{:04X?}", new.reports), bluetooth = format!("{:04X?}", new.bluetooth));
                    *f = new;
                }
                std::thread::park();
            }
        };
        THREAD.get_or_init(|| std::thread::spawn(watch).thread().clone()).unpark();
    }

    pub(super) fn read() -> Found {
        Found { own: own(), reports: reports(), bluetooth: bluetooth() }
    }

    /// Ask the controllers that are known to tell it themselves. No others are opened.
    fn own() -> Vec<Reading> {
        let name = format!("vid_{:04x}&pid_{:04x}", CYCLONE.0, CYCLONE.1);
        let parts = interfaces().into_iter().filter(|p| p.to_lowercase().contains(&name));
        let battery = parts.filter_map(|p| Channel::open(&p)?.only((0xFFF0, 0x0040))).find_map(|c| c.ask(&[0x0F, 0xF2], cyclone));
        battery.map(|battery| Reading { model: CYCLONE, battery }).into_iter().collect()
    }

    /// The paths of everything that is there and speaks as keyboards, mice and controllers do.
    pub(super) fn interfaces() -> Vec<String> {
        const HID: GUID = GUID::from_u128(0x4D1E55B2_F16F_11CF_88CB_001111000030);
        let mut len = 0;
        // SAFETY: the buffer has the length that is given.
        let all = unsafe {
            if CM_Get_Device_Interface_List_SizeW(&mut len, &HID, std::ptr::null(), CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS || len == 0 {
                return vec![];
            }
            let mut all = vec![0u16; len as usize];
            if CM_Get_Device_Interface_ListW(&HID, std::ptr::null(), all.as_mut_ptr(), len, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
                return vec![];
            }
            all
        };
        all.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
    }

    /// A part of a device that is for the software of its maker.
    pub(super) struct Channel {
        file: HANDLE,
        event: HANDLE,
        /// How long its messages are, in and out.
        pub size: (usize, usize),
    }

    impl Drop for Channel {
        fn drop(&mut self) {
            // SAFETY: both were opened here, and nothing is under way any more.
            unsafe {
                CloseHandle(self.event);
                CloseHandle(self.file);
            }
        }
    }

    impl Channel {
        pub fn open(path: &str) -> Option<Self> {
            let path: Vec<u16> = path.encode_utf16().chain([0]).collect();
            // SAFETY: the path ends in a zero, and both are closed in the end.
            unsafe {
                let file = CreateFileW(path.as_ptr(), GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, FILE_FLAG_OVERLAPPED, std::ptr::null_mut());
                if file == INVALID_HANDLE_VALUE {
                    return None;
                }
                let event = CreateEventW(std::ptr::null(), 1, 0, std::ptr::null());
                if event.is_null() {
                    CloseHandle(file);
                    return None;
                }
                Some(Self { file, event, size: (0, 0) })
            }
        }

        /// Only if it is for what is wanted, by the two numbers it gives for that.
        fn only(mut self, usage: (u16, u16)) -> Option<Self> {
            let mut about = 0;
            // SAFETY: the structs are plain, and what Windows makes is freed.
            unsafe {
                if !HidD_GetPreparsedData(self.file, &mut about) {
                    return None;
                }
                let mut caps: HIDP_CAPS = std::mem::zeroed();
                let known = HidP_GetCaps(about, &mut caps) == HIDP_STATUS_SUCCESS;
                HidD_FreePreparsedData(about);
                self.size = (caps.InputReportByteLength.into(), caps.OutputReportByteLength.into());
                (known && (caps.UsagePage, caps.Usage) == usage).then_some(self)
            }
        }

        /// Read or write one message, and wait for it for a moment only. Returns how long it is, which is 0 if there was none,
        /// and nothing if the device is gone.
        fn pass(&self, b: &mut [u8], write: bool, ms: u32) -> Option<usize> {
            // SAFETY: the buffer and the struct stay until Windows is done with them, also if it is told to stop.
            unsafe {
                let mut o: OVERLAPPED = std::mem::zeroed();
                o.hEvent = self.event;
                let (at, len) = (b.as_mut_ptr(), b.len() as u32);
                let begun = if write { WriteFile(self.file, at, len, std::ptr::null_mut(), &mut o) } else { ReadFile(self.file, at, len, std::ptr::null_mut(), &mut o) };
                if begun == 0 && std::io::Error::last_os_error().raw_os_error() != Some(windows_sys::Win32::Foundation::ERROR_IO_PENDING as i32) {
                    return None;
                }
                let late = WaitForSingleObject(self.event, ms) != WAIT_OBJECT_0;
                if late {
                    CancelIoEx(self.file, &o);
                }
                let mut n = 0;
                let done = GetOverlappedResult(self.file, &o, &mut n, 1) != 0;
                (done || late).then_some(if done { n as usize } else { 0 })
            }
        }

        /// Listen first, as it may be telling already. If it is not, ask, and listen again.
        pub fn ask(&self, question: &[u8], read: impl Fn(&[u8]) -> Option<Battery>) -> Option<Battery> {
            let listen = || {
                let end = std::time::Instant::now() + std::time::Duration::from_millis(300);
                let mut b = vec![0; self.size.0];
                while std::time::Instant::now() < end {
                    let n = self.pass(&mut b, false, 100)?;
                    if let Some(found) = b.get(..n).and_then(&read) {
                        return Some(found);
                    }
                }
                None
            };
            listen().or_else(|| {
                let mut b = vec![0; self.size.1];
                b.get_mut(..question.len())?.copy_from_slice(question);
                self.pass(&mut b, true, 200).filter(|n| *n > 0)?;
                listen()
            })
        }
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
        asked(known, models, reports, bluetooth, &[])
    }
    fn asked(known: &[Battery], models: &[Option<Model>], reports: &[(Model, Battery)], bluetooth: &[(Model, Battery)], own: &[(Model, Battery)]) -> Vec<Battery> {
        let known = std::array::from_fn(|i| known.get(i).copied());
        merge(known, models, &Found { own: all(own), reports: all(reports), bluetooth: all(bluetooth) }).into_iter().flatten().collect()
    }

    #[test]
    fn a_percentage_is_one_of_five_steps() {
        assert_eq!([0, 9, 10, 29, 30, 69, 70, 89, 90, 100].map(step), [0, 0, 1, 1, 2, 2, 3, 3, 4, 4]);
        assert_eq!([0, 1, 2, 3].map(xinput_step), [0, 1, 2, 4]);
    }

    #[test]
    fn a_cable_is_told_with_or_without_how_full_it_is() {
        assert_eq!([told(true, false, None), told(true, true, Some(50)), told(true, true, Some(95))], [Wired, Charging(2), Charging(4)]);
        assert_eq!([told(false, false, None), told(false, false, Some(50)), told(false, true, Some(50))], [Unknown, Level(2), Charging(2)]);
    }

    /// A GameSir Cyclone 2 at 98% that did not charge was shown as full and charging.
    #[test]
    fn one_with_a_receiver_is_not_on_a_cable() {
        // What Windows says of it, whatever it does.
        let report = told(true, false, Some(100));
        assert_eq!(report, Wired);
        assert_eq!(told(true, true, Some(100)), Wired);
        assert_eq!(told(true, false, Some(50)), Level(2), "it knows better, and does not say that it charges");
        for other in [Some(CYCLONE), Some((0x2DC8, 0x3106)), Some((0x045E, 0x028E)), None] {
            assert_eq!(shown(&[Wired], &[other], &[(other.unwrap_or(CYCLONE), report)], &[]), [Unknown], "{other:04X?}");
        }
        assert_eq!(shown(&[Wired], &[Some(XBOX)], &[(XBOX, report)], &[]), [Wired], "that one has no such receiver");
        // It knows it itself, under whichever number it goes.
        for other in [Some(CYCLONE), Some((0x045E, 0x028E)), None] {
            assert_eq!(asked(&[Wired], &[other], &[(CYCLONE, report)], &[], &[(CYCLONE, Level(4))]), [Level(4)], "{other:04X?}");
        }
        assert_eq!(asked(&[Wired], &[Some(XBOX)], &[(XBOX, report)], &[], &[(CYCLONE, Level(1))]), [Wired], "that is another one");
    }

    #[test]
    fn what_a_cyclone_says() {
        let say = |id: u8, state: u8, percent: u8| {
            let mut b = [0; 64];
            (b[0], b[35], b[36]) = (id, state, percent);
            cyclone(&b)
        };
        assert_eq!([say(0x12, 0, 98), say(0x12, 0, 15), say(0x12, 1, 50), say(0x12, 2, 100)], [Some(Level(4)), Some(Level(1)), Some(Charging(2)), Some(Charging(4))]);
        assert_eq!([say(0x10, 0, 98), say(0x12, 0, 255), cyclone(&[0x12, 0, 98]), cyclone(&[])], [None; 4]);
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

    /// A pipe stands in for the receiver. It is silent until it is asked, and says something else first.
    #[cfg(windows)]
    #[test]
    fn a_receiver_is_asked() {
        use super::windows_side::Channel;
        use windows_sys::Win32::{
            Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
            Storage::FileSystem::{PIPE_ACCESS_DUPLEX, ReadFile, WriteFile},
            System::Pipes::*,
        };
        let pipe = |name: &str| {
            let path = format!(r"\\.\pipe\rx360-{name}-{}", std::process::id());
            let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
            // SAFETY: the name ends in a zero.
            let p = unsafe { CreateNamedPipeW(wide.as_ptr(), PIPE_ACCESS_DUPLEX, PIPE_TYPE_MESSAGE | PIPE_WAIT, 1, 512, 512, 0, std::ptr::null()) };
            assert_ne!(p, INVALID_HANDLE_VALUE);
            (path, p as isize)
        };
        let (path, receiver) = pipe("receiver");
        let it = std::thread::spawn(move || {
            let (p, mut b, mut n) = (receiver as _, [0u8; 64], 0);
            // SAFETY: the buffers have the length that is given.
            unsafe {
                ConnectNamedPipe(p, std::ptr::null_mut());
                ReadFile(p, b.as_mut_ptr(), 64, &mut n, std::ptr::null_mut());
                for id in [0x10, 0x12] {
                    let mut answer = [0u8; 64];
                    (answer[0], answer[35], answer[36]) = (id, 0, 98);
                    WriteFile(p, answer.as_ptr(), 64, &mut 0, std::ptr::null_mut());
                }
            }
            (n, b)
        });
        let mut c = Channel::open(&path).unwrap();
        c.size = (64, 64);
        assert_eq!(c.ask(&[0x0F, 0xF2], cyclone), Some(Level(4)));
        let (n, asked) = it.join().unwrap();
        assert_eq!((n, &asked[..3]), (64, &[0x0F, 0xF2, 0][..]), "the message has the length that it wants");
        // One that never says anything does not hold it up, and neither does one that is gone.
        let (path, silent) = pipe("silent");
        let mut c = Channel::open(&path).unwrap();
        c.size = (64, 64);
        let began = std::time::Instant::now();
        assert_eq!(c.ask(&[0x0F, 0xF2], cyclone), None);
        assert!(began.elapsed().as_secs_f32() < 2.0);
        // SAFETY: both are open, and nobody else uses them.
        unsafe {
            CloseHandle(silent as _);
            CloseHandle(receiver as _);
        }
        assert_eq!(c.ask(&[0x0F, 0xF2], cyclone), None);
        assert!(Channel::open(&path).is_none());
    }

    /// Whatever is plugged in, asking Windows works and ends.
    #[cfg(windows)]
    #[test]
    fn windows_can_be_asked() {
        let all = super::windows_side::read();
        println!("{all:04X?}");
        assert!(windows::Gaming::Input::RawGameController::RawGameControllers().and_then(|c| c.Size()).is_ok());
        assert!(super::windows_side::ids("ROOT").iter().all(|id| id.contains('\\')));
        assert!(super::windows_side::interfaces().iter().all(|p| p.starts_with(r"\\?\")));
        assert!(all.bluetooth.iter().all(|r| matches!(r.battery, Level(0..=4))));
        look();
        assert_eq!(merge(Pads::default(), &[], &found()), Pads::default());
    }
}
