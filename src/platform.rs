//! The few things that differ per operating system.
use crate::guide::MediaKey;
use std::{io, path::PathBuf};

#[cfg(windows)]
pub fn steam_dir() -> Option<PathBuf> {
    let reg = windows_registry::CURRENT_USER
        .open(r"Software\Valve\Steam")
        .and_then(|k| k.get_string("SteamPath"))
        .map(PathBuf::from);
    reg.into_iter()
        .chain([r"C:\Program Files (x86)\Steam".into(), r"C:\Program Files\Steam".into()])
        .find(|p| p.is_dir())
}

#[cfg(not(windows))]
pub fn steam_dir() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    [".steam/steam", ".local/share/Steam"].iter().map(|p| home.join(p)).find(|p| p.is_dir())
}

pub fn data_dir() -> PathBuf {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config"))
    };
    data_dir_in(&base.unwrap_or_else(|| ".".into()))
}

/// Versions before 0.4.1 were called Metro360. Bring their settings and artwork along.
fn data_dir_in(base: &std::path::Path) -> PathBuf {
    let (old, new) = (base.join("Metro360"), base.join("RX360"));
    if !new.exists() && old.is_dir() && std::fs::rename(&old, &new).is_err() {
        // Perhaps the old version is still running. Try again next time.
        return old;
    }
    new
}

pub fn user_name() -> String {
    std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_else(|_| "Player".into())
}

#[cfg(windows)]
pub fn alert(msg: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (msg, title) = (wide(msg), wide("RX360"));
    // SAFETY: both strings are NUL-terminated and outlive the call.
    unsafe { MessageBoxW(std::ptr::null_mut(), msg.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR) };
}

#[cfg(not(windows))]
pub fn alert(msg: &str) {
    eprintln!("{msg}");
}

/// Open a URI, file or program with its default handler.
#[cfg(windows)]
pub fn open(target: &str, args: &str) -> io::Result<()> {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (file, args_w) = (wide(target), wide(args));
    let dir = std::path::Path::new(target).parent().filter(|p| p.is_dir()).map(|p| wide(&p.to_string_lossy()));
    let null = std::ptr::null();
    // SAFETY: every pointer is null or a NUL-terminated buffer that outlives the call.
    let r = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            null,
            file.as_ptr(),
            if args.is_empty() { null } else { args_w.as_ptr() },
            dir.as_ref().map_or(null, |d| d.as_ptr()),
            SW_SHOWNORMAL,
        )
    } as isize;
    // ShellExecute reports failure as a value of 32 or less.
    if r > 32 { Ok(()) } else { Err(io::Error::other(format!("error {r}"))) }
}

#[cfg(not(windows))]
pub fn open(target: &str, args: &str) -> io::Result<()> {
    use std::process::Command;
    let mut child = if std::path::Path::new(target).is_file() {
        Command::new(target).args(args.split_whitespace()).spawn()?
    } else {
        Command::new("xdg-open").arg(target).spawn()?
    };
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Only the fonts we use, plus CJK fallbacks: much faster than scanning every installed font.
#[cfg(windows)]
pub fn fonts() -> Vec<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into())).join("Fonts");
    ["segoeui.ttf", "segoeuil.ttf", "seguisb.ttf", "YuGothR.ttc", "msyh.ttc", "malgun.ttf"]
        .iter()
        .map(|f| dir.join(f))
        .filter(|p| p.is_file())
        .collect()
}

#[cfg(not(windows))]
pub fn fonts() -> Vec<PathBuf> {
    vec![]
}

pub const FONT: &str = if cfg!(windows) { "Segoe UI" } else { "Open Sans" };

/// Local time, such as "8:45 PM".
pub fn clock() -> String {
    #[cfg(windows)]
    let (h, m) = {
        // SAFETY: fills a plain struct.
        let t = unsafe {
            let mut t = std::mem::zeroed();
            windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
            t
        };
        (t.wHour as u32, t.wMinute as u32)
    };
    #[cfg(not(windows))]
    let (h, m) = {
        // SAFETY: both pointers are valid for the call.
        let t = unsafe {
            let mut t = std::mem::zeroed();
            libc::localtime_r(&libc::time(std::ptr::null_mut()), &mut t);
            t
        };
        (t.tm_hour as u32, t.tm_min as u32)
    };
    clock_text(h, m)
}

fn clock_text(h: u32, m: u32) -> String {
    format!("{}:{m:02} {}", (h + 11) % 12 + 1, if h < 12 { "AM" } else { "PM" })
}

/// Press a media key, which whatever is playing music will answer.
#[cfg(windows)]
pub fn media(k: MediaKey) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    let vk = match k {
        MediaKey::PlayPause => VK_MEDIA_PLAY_PAUSE,
        MediaKey::Next => VK_MEDIA_NEXT_TRACK,
        MediaKey::Previous => VK_MEDIA_PREV_TRACK,
        MediaKey::VolumeUp => VK_VOLUME_UP,
        MediaKey::VolumeDown => VK_VOLUME_DOWN,
        MediaKey::Mute => VK_VOLUME_MUTE,
    };
    // SAFETY: no pointers involved.
    unsafe {
        keybd_event(vk as u8, 0, KEYEVENTF_EXTENDEDKEY, 0);
        keybd_event(vk as u8, 0, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP, 0);
    }
}

#[cfg(not(windows))]
pub fn media(_: MediaKey) {}

/// The window in front, so the Guide can cover its screen and give control back.
#[derive(Clone, Copy, Debug)]
pub struct Front {
    #[cfg_attr(not(windows), allow(dead_code))]
    window: isize,
    pub centre: (i32, i32),
}

#[cfg(windows)]
pub fn front() -> Option<Front> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowRect};
    // SAFETY: a null window is checked before use; the rectangle is ours.
    unsafe {
        let w = GetForegroundWindow();
        let mut r = std::mem::zeroed();
        if w.is_null() || GetWindowRect(w, &mut r) == 0 {
            return None;
        }
        Some(Front { window: w as isize, centre: ((r.left + r.right) / 2, (r.top + r.bottom) / 2) })
    }
}

/// Bring one of our windows to the front with the keyboard. Windows often refuses this to a
/// program in the background, unless it shares its input state with the one in front.
#[cfg(windows)]
pub fn take_front(w: &winit::window::Window) {
    use windows_sys::Win32::{
        System::Threading::{AttachThreadInput, GetCurrentThreadId},
        UI::{Input::KeyboardAndMouse::SetFocus, WindowsAndMessaging::*},
    };
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(RawWindowHandle::Win32(h)) = w.window_handle().map(|h| h.as_raw()) else { return };
    let hwnd = h.hwnd.get() as _;
    // SAFETY: the handle is ours and alive; every attach is undone.
    unsafe {
        let front = GetForegroundWindow();
        if front == hwnd {
            return;
        }
        let us = GetCurrentThreadId();
        let them = if front.is_null() { 0 } else { GetWindowThreadProcessId(front, std::ptr::null_mut()) };
        let joined = them != 0 && them != us && AttachThreadInput(us, them, 1) != 0;
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
        SetFocus(hwnd);
        if joined {
            AttachThreadInput(us, them, 0);
        }
    }
}

#[cfg(not(windows))]
pub fn take_front(w: &winit::window::Window) {
    w.focus_window();
}

#[cfg(windows)]
pub fn give_back(f: Front) {
    // SAFETY: Windows ignores a handle that is no longer valid.
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow(f.window as _) };
}

#[cfg(not(windows))]
pub fn front() -> Option<Front> {
    None
}

#[cfg(not(windows))]
pub fn give_back(_: Front) {}

/// Calls `press` on Ctrl+Alt+G, even while a game is in front.
#[cfg(windows)]
pub fn watch_hotkey(press: impl Fn() -> bool + Send + 'static) {
    use windows_sys::Win32::{
        UI::{
            Input::KeyboardAndMouse::{MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey},
            WindowsAndMessaging::{CreateWindowExW, GetMessageW, HWND_MESSAGE, WM_HOTKEY},
        },
    };
    std::thread::spawn(move || {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let null = std::ptr::null_mut();
        // SAFETY: the hotkey and its invisible window belong to this thread, which reads its own messages.
        unsafe {
            // Windows would accept a hotkey without a window too, but that crashes Wine.
            let w = CreateWindowExW(0, class.as_ptr(), std::ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, null, null, std::ptr::null());
            if w.is_null() || RegisterHotKey(w, 1, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, b'G' as u32) == 0 {
                return eprintln!("Ctrl+Alt+G is taken by another program");
            }
            let mut m = std::mem::zeroed();
            while GetMessageW(&mut m, null, 0, 0) > 0 {
                if m.message == WM_HOTKEY && !press() {
                    return;
                }
            }
        }
    });
}

#[cfg(not(windows))]
pub fn watch_hotkey(_: impl Fn() -> bool + Send + 'static) {}

#[cfg(windows)]
mod xinput {
    use crate::pad::{Battery, Snap};
    use windows_sys::Win32::{
        System::LibraryLoader::{GetProcAddress, LoadLibraryW},
        UI::Input::XboxController::*,
    };

    // The variant that reports the Guide button may write a little past the public struct.
    #[repr(C)]
    struct Padded(XINPUT_STATE, [u32; 4]);
    type GetState = unsafe extern "system" fn(u32, *mut Padded) -> u32;
    type GetBattery = unsafe extern "system" fn(u32, u8, *mut XINPUT_BATTERY_INFORMATION) -> u32;

    pub struct XInput {
        state: GetState,
        battery: Option<GetBattery>,
    }

    impl XInput {
        pub fn load() -> Option<Self> {
            // The first is part of Windows 8 and later, the others come with older games.
            let lib = ["xinput1_4.dll", "xinput1_3.dll", "xinput9_1_0.dll"].iter().find_map(|n| {
                let n: Vec<u16> = n.encode_utf16().chain([0]).collect();
                // SAFETY: the name is NUL-terminated.
                let l = unsafe { LoadLibraryW(n.as_ptr()) };
                (!l.is_null()).then_some(l)
            })?;
            // SAFETY: these are the documented signatures. Ordinal 100 is XInputGetState plus the Guide
            // button; it is undocumented, so fall back to the public function.
            unsafe {
                let state = GetProcAddress(lib, 100 as *const u8).or_else(|| GetProcAddress(lib, c"XInputGetState".as_ptr().cast()))?;
                let battery = GetProcAddress(lib, c"XInputGetBatteryInformation".as_ptr().cast());
                Some(Self {
                    state: std::mem::transmute::<unsafe extern "system" fn() -> isize, GetState>(state),
                    battery: battery.map(|f| std::mem::transmute::<unsafe extern "system" fn() -> isize, GetBattery>(f)),
                })
            }
        }

        pub fn read(&self, i: u32) -> Option<Snap> {
            // SAFETY: the buffer is larger than either variant writes.
            let g = unsafe {
                let mut s: Padded = std::mem::zeroed();
                if (self.state)(i, &mut s) != 0 {
                    return None;
                }
                s.0.Gamepad
            };
            let axis = |v: i16| (v as f32 / 32767.0).max(-1.0);
            Some(Snap {
                buttons: g.wButtons,
                lt: g.bLeftTrigger as f32 / 255.0,
                rt: g.bRightTrigger as f32 / 255.0,
                left: (axis(g.sThumbLX), axis(g.sThumbLY)),
                right: (axis(g.sThumbRX), axis(g.sThumbRY)),
            })
        }

        pub fn battery(&self, i: u32) -> Option<Battery> {
            // SAFETY: fills a plain struct.
            let b = unsafe {
                let mut b = std::mem::zeroed();
                if (self.battery?)(i, BATTERY_DEVTYPE_GAMEPAD, &mut b) != 0 {
                    return None;
                }
                b
            };
            Some(match b.BatteryType {
                BATTERY_TYPE_WIRED => Battery::Wired,
                BATTERY_TYPE_ALKALINE | BATTERY_TYPE_NIMH => Battery::Level(b.BatteryLevel.min(3)),
                _ => Battery::Unknown,
            })
        }
    }
}
#[cfg(windows)]
pub use xinput::XInput;

/// The text on the clipboard.
#[cfg(windows)]
pub fn clipboard() -> Option<String> {
    use windows_sys::Win32::System::{DataExchange::*, Memory::*};
    const TEXT: u32 = 13; // CF_UNICODETEXT
    // SAFETY: the block stays valid while the clipboard is open, and is read no further than its size.
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let h = GetClipboardData(TEXT);
        let p = if h.is_null() { std::ptr::null() } else { GlobalLock(h) as *const u16 };
        let text = (!p.is_null()).then(|| {
            let all = std::slice::from_raw_parts(p, GlobalSize(h) / 2);
            let text = String::from_utf16_lossy(all.split(|c| *c == 0).next().unwrap_or(&[]));
            GlobalUnlock(h);
            text
        });
        CloseClipboard();
        text
    }
}

#[cfg(not(windows))]
pub fn clipboard() -> Option<String> {
    let out = std::process::Command::new("xclip").args(["-o", "-selection", "clipboard"]).output().ok()?;
    String::from_utf8(out.stdout).ok()
}

/// Maker and model of the graphics card that drives the window's screen. Drawing on any other card
/// means copying every frame across, which a fast screen has no time for.
#[cfg(windows)]
pub fn screen_gpu(w: &winit::window::Window) -> Option<(u32, u32)> {
    use windows_sys::Win32::Graphics::Gdi::*;
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let RawWindowHandle::Win32(h) = w.window_handle().ok()?.as_raw() else { return None };
    // SAFETY: both structs state their own size, as the calls require.
    unsafe {
        let mut m: MONITORINFOEXW = std::mem::zeroed();
        m.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(MonitorFromWindow(h.hwnd.get() as _, MONITOR_DEFAULTTONEAREST), (&raw mut m).cast()) == 0 {
            return None;
        }
        for i in 0.. {
            let mut d: DISPLAY_DEVICEW = std::mem::zeroed();
            d.cb = size_of::<DISPLAY_DEVICEW>() as u32;
            if EnumDisplayDevicesW(std::ptr::null(), i, &mut d, 0) == 0 {
                return None;
            }
            if d.DeviceName == m.szDevice {
                return pci_ids(&String::from_utf16_lossy(&d.DeviceID));
            }
        }
    }
    None
}

#[cfg(not(windows))]
pub fn screen_gpu(_: &winit::window::Window) -> Option<(u32, u32)> {
    None
}

/// From text such as `PCI\VEN_10DE&DEV_2684&SUBSYS_...`.
#[cfg_attr(not(windows), allow(dead_code))]
fn pci_ids(s: &str) -> Option<(u32, u32)> {
    let id = |tag: &str| u32::from_str_radix(s.get(s.find(tag)? + tag.len()..)?.get(..4)?, 16).ok();
    Some((id("VEN_")?, id("DEV_")?))
}

#[cfg(test)]
mod tests {
    #[test]
    fn keeps_the_settings_from_before_the_new_name() {
        let base = std::env::temp_dir().join(format!("rx360-rename-{}", std::process::id()));
        let (old, new) = (base.join("Metro360"), base.join("RX360"));
        assert_eq!(super::data_dir_in(&base), new, "a first start");
        std::fs::create_dir_all(old.join("art")).unwrap();
        std::fs::write(old.join("settings.json"), "mine").unwrap();
        assert_eq!(super::data_dir_in(&base), new);
        assert!(!old.exists() && new.join("art").is_dir());
        // A new folder is never replaced by an old one.
        std::fs::create_dir_all(&old).unwrap();
        assert_eq!(super::data_dir_in(&base), new);
        assert_eq!(std::fs::read_to_string(new.join("settings.json")).unwrap(), "mine");
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn reads_graphics_card_ids() {
        assert_eq!(super::pci_ids(r"PCI\VEN_10DE&DEV_2684&SUBSYS_40BF1458&REV_A1"), Some((0x10de, 0x2684)));
        assert_eq!(super::pci_ids("ROOT\\BasicDisplay"), None);
    }

    #[test]
    fn clock_is_twelve_hour() {
        let t = super::clock_text;
        assert_eq!([t(0, 5), t(11, 59), t(12, 0), t(20, 45)], ["12:05 AM", "11:59 AM", "12:00 PM", "8:45 PM"]);
    }
}
