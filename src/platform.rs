//! The few things that differ per operating system.
#[cfg(windows)]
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
    to_front(handle(w) as _);
}

#[cfg(windows)]
fn to_front(hwnd: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::{
        System::Threading::{AttachThreadInput, GetCurrentThreadId},
        UI::{Input::KeyboardAndMouse::SetFocus, WindowsAndMessaging::*},
    };
    // SAFETY: Windows ignores a handle that is no longer valid; every attach is undone.
    unsafe {
        let front = GetForegroundWindow();
        if hwnd.is_null() || front == hwnd {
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

/// The Steam account signed in on this PC.
pub fn steam_user() -> Option<u64> {
    #[cfg(windows)]
    if let Ok(id) = windows_registry::CURRENT_USER.open(r"Software\Valve\Steam\ActiveProcess").and_then(|k| k.get_u32("ActiveUser"))
        && id != 0
    {
        return Some(76_561_197_960_265_728 + id as u64);
    }
    crate::library::last_user(&std::fs::read_to_string(steam_dir()?.join("config/loginusers.vdf")).ok()?)
}

/// Whether a running program is this game. Steam games go by their folder; others by the program
/// itself, or its folder unless that is one many programs share.
#[cfg_attr(not(windows), allow(dead_code))]
fn belongs(program: &str, place: &str, folder: bool) -> bool {
    let tidy = |s: &str| s.replace('/', "\\").to_lowercase();
    let (program, place) = (tidy(program), tidy(place));
    let inside = |dir: &str| program.strip_prefix(dir.trim_end_matches('\\')).is_some_and(|r| r.starts_with('\\'));
    if folder {
        return inside(&place);
    }
    let dir = place.rsplit_once('\\').map_or("", |p| p.0);
    let shared = dir.matches('\\').count() < 2 || dir.contains("\\windows") || ["\\desktop", "\\downloads", "\\program files", "\\program files (x86)"].iter().any(|d| dir.ends_with(d));
    program == place || !shared && inside(dir)
}

/// The window of a game that is running, the one used last if there are several.
#[cfg(windows)]
pub fn running(games: &[crate::library::Game]) -> Option<(String, Front)> {
    use crate::library::Source;
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HWND, LPARAM},
        System::Threading::{GetCurrentProcessId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
        UI::WindowsAndMessaging::*,
    };
    unsafe extern "system" fn add(w: HWND, to: LPARAM) -> i32 {
        // SAFETY: `to` is the list below, which outlives the enumeration.
        unsafe { (*(to as *mut Vec<HWND>)).push(w) };
        1
    }
    let mut all: Vec<HWND> = vec![];
    // SAFETY: every buffer and handle is ours. The windows come from front to back.
    unsafe {
        EnumWindows(Some(add), &raw mut all as LPARAM);
        for w in all {
            let small = GetWindowLongPtrW(w, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0;
            if IsWindowVisible(w) == 0 || small || !GetWindow(w, GW_OWNER).is_null() {
                continue;
            }
            let mut r = std::mem::zeroed();
            GetWindowRect(w, &mut r);
            if IsIconic(w) == 0 && (r.right - r.left < 200 || r.bottom - r.top < 150) {
                continue;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(w, &mut pid);
            if pid == 0 || pid == GetCurrentProcessId() {
                continue;
            }
            let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if p.is_null() {
                continue;
            }
            let (mut name, mut n) = ([0u16; 1024], 1024);
            let ok = QueryFullProcessImageNameW(p, 0, name.as_mut_ptr(), &mut n) != 0;
            CloseHandle(p);
            if !ok {
                continue;
            }
            let name = String::from_utf16_lossy(&name[..n as usize]);
            let hit = games.iter().find(|g| g.place.as_ref().is_some_and(|p| belongs(&name, &p.to_string_lossy(), g.source == Source::Steam)));
            if let Some(g) = hit {
                return Some((g.title.clone(), Front { window: w as isize, centre: ((r.left + r.right) / 2, (r.top + r.bottom) / 2) }));
            }
        }
    }
    None
}

#[cfg(not(windows))]
pub fn running(_: &[crate::library::Game]) -> Option<(String, Front)> {
    None
}

/// Bring back a window, even one that was minimised or left behind other windows.
#[cfg(windows)]
pub fn resume(f: Front) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, SW_RESTORE, ShowWindow};
    let w = f.window as _;
    // SAFETY: Windows ignores a handle that is no longer valid.
    unsafe {
        if IsIconic(w) != 0 {
            ShowWindow(w, SW_RESTORE);
        }
        to_front(w);
    }
}

#[cfg(not(windows))]
pub fn resume(_: Front) {}

/// Whether the desktop or taskbar has the keyboard, rather than a program.
#[cfg(windows)]
pub fn desktop_in_front() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow};
    let mut b = [0u16; 64];
    // SAFETY: the buffer is ours, and its length is given.
    let n = unsafe {
        let w = GetForegroundWindow();
        if w.is_null() {
            return true;
        }
        GetClassNameW(w, b.as_mut_ptr(), b.len() as i32)
    };
    matches!(String::from_utf16_lossy(&b[..n.max(0) as usize]).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd")
}

#[cfg(not(windows))]
pub fn desktop_in_front() -> bool {
    false
}

/// Open the user's own browser on its own start page.
#[cfg(windows)]
pub fn browser() -> io::Result<()> {
    use windows_sys::Win32::UI::Shell::{ASSOCF_NONE, ASSOCSTR_EXECUTABLE, AssocQueryStringW};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (mut b, mut n) = ([0u16; 1024], 1024);
    // SAFETY: the strings are NUL-terminated, and the buffer's length is given.
    let r = unsafe { AssocQueryStringW(ASSOCF_NONE, ASSOCSTR_EXECUTABLE, wide("https").as_ptr(), wide("open").as_ptr(), b.as_mut_ptr(), &mut n) };
    if r != 0 {
        return Err(io::Error::other("no browser is set in Windows"));
    }
    open(&String::from_utf16_lossy(b.split(|c| *c == 0).next().unwrap_or(&[])), "")
}

#[cfg(not(windows))]
pub fn browser() -> io::Result<()> {
    open("about:blank", "")
}

/// Open a file's folder with the file selected.
pub fn show_file(p: &std::path::Path) -> io::Result<()> {
    if cfg!(windows) && p.is_file() {
        return open("explorer.exe", &format!("/select,\"{}\"", p.display()));
    }
    let dir = if p.is_dir() { p } else { p.parent().unwrap_or(p) };
    open(&dir.to_string_lossy(), "")
}

/// Let the user pick a file. Waits for them, so call it from a thread of its own.
#[cfg(windows)]
pub fn choose_file(owner: isize, pictures: bool) -> Option<PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (filter, title) = if pictures {
        (wide("Pictures\0*.png;*.jpg;*.jpeg;*.bmp;*.webp\0"), wide("Choose a picture"))
    } else {
        (wide("Programs and shortcuts\0*.exe;*.lnk;*.url;*.bat;*.cmd\0All files\0*.*\0"), wide("Choose a program"))
    };
    let mut file = [0u16; 2048];
    // SAFETY: the struct states its size, and every buffer outlives the call.
    unsafe {
        let mut o: OPENFILENAMEW = std::mem::zeroed();
        o.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        o.hwndOwner = owner as _;
        o.lpstrFilter = filter.as_ptr();
        o.lpstrTitle = title.as_ptr();
        o.lpstrFile = file.as_mut_ptr();
        o.nMaxFile = file.len() as u32;
        // Shortcuts are read by this program, and the folder it runs in must not change.
        o.Flags = OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_NODEREFERENCELINKS | OFN_EXPLORER | OFN_HIDEREADONLY;
        if GetOpenFileNameW(&mut o) == 0 {
            return None;
        }
    }
    Some(PathBuf::from(String::from_utf16_lossy(file.split(|c| *c == 0).next()?)))
}

#[cfg(not(windows))]
pub fn choose_file(_: isize, _: bool) -> Option<PathBuf> {
    let out = std::process::Command::new("zenity").arg("--file-selection").output().ok()?;
    Some(PathBuf::from(String::from_utf8(out.stdout).ok()?.trim())).filter(|p| p.is_file())
}

#[cfg(windows)]
pub fn handle(w: &winit::window::Window) -> isize {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match w.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => 0,
    }
}

#[cfg(not(windows))]
pub fn handle(_: &winit::window::Window) -> isize {
    0
}

/// The task that opens the dashboard as soon as this user signs in. Programs in the ordinary
/// start-up list have to wait until Windows has finished with the desktop.
#[cfg_attr(not(windows), allow(dead_code))]
fn boot_task(exe: &str, user: &str) -> String {
    let x = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let (exe, user) = (x(exe), x(user));
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Opens RX360 when you sign in. Turn it off in RX360, under Settings.</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <IdleSettings><StopOnIdleEnd>false</StopOnIdleEnd><RestartOnIdle>false</RestartOnIdle></IdleSettings>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>{exe}</Command><Arguments>--boot</Arguments></Exec></Actions>
</Task>
"#
    )
}

/// Tell Windows whether to start this program: in the background, or with the dashboard open.
#[cfg(windows)]
pub fn start_with_windows(background: bool, boot: bool, dir: &std::path::Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const NO_WINDOW: u32 = 0x0800_0000;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?.to_string_lossy().into_owned();
    let task = |args: &[&str]| std::process::Command::new("schtasks.exe").args(args).creation_flags(NO_WINDOW).output().is_ok_and(|o| o.status.success());
    let run = windows_registry::CURRENT_USER.create(RUN).map_err(|e| e.to_string())?;
    let mut quick = false;
    if boot {
        let var = |v: &str| std::env::var(v).unwrap_or_default();
        let file = dir.join("boot-task.xml");
        let xml: Vec<u8> = [0xFEFF].into_iter().chain(boot_task(&exe, &format!("{}\\{}", var("USERDOMAIN"), var("USERNAME"))).encode_utf16()).flat_map(u16::to_le_bytes).collect();
        quick = std::fs::write(&file, xml).is_ok() && task(&["/Create", "/TN", "RX360", "/XML", &file.to_string_lossy(), "/F"]);
        let _ = std::fs::remove_file(file);
    } else {
        task(&["/Delete", "/TN", "RX360", "/F"]);
    }
    if background && !boot || boot && !quick {
        run.set_string("RX360", format!("\"{exe}\" {}", if boot { "--boot" } else { "--background" })).map_err(|e| e.to_string())
    } else {
        // It may not be there, which is just as good.
        let _ = run.remove_value("RX360");
        Ok(())
    }
}

#[cfg(not(windows))]
pub fn start_with_windows(_: bool, _: bool, _: &std::path::Path) -> Result<(), String> {
    Err("only Windows can do this".into())
}

/// Only one copy runs at a time. Returns false if there is one already, after telling it to show
/// itself if `show` is set. In the first copy, `called` runs whenever a later one asks for that.
#[cfg(windows)]
pub fn only_copy(show: bool, called: impl Fn() -> bool + Send + 'static) -> bool {
    use windows_sys::Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError, WAIT_OBJECT_0},
        System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForSingleObject},
        UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow},
    };
    let name: Vec<u16> = "Local\\RX360-show\0".encode_utf16().collect();
    // SAFETY: the name is NUL-terminated. The handle is kept for as long as this program runs.
    unsafe {
        let e = CreateEventW(std::ptr::null(), 0, 0, name.as_ptr());
        if e.is_null() {
            return true;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if show {
                AllowSetForegroundWindow(ASFW_ANY);
                SetEvent(e);
            }
            return false;
        }
        let e = e as isize;
        std::thread::spawn(move || while WaitForSingleObject(e as _, INFINITE) == WAIT_OBJECT_0 && called() {});
    }
    true
}

#[cfg(not(windows))]
pub fn only_copy(_: bool, _: impl Fn() -> bool + Send + 'static) -> bool {
    true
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
    fn knows_a_games_window_by_its_program() {
        use super::belongs;
        let steam = r"D:\Steam\steamapps\common\Portal 2";
        assert!(belongs(r"d:\steam\steamapps\common\portal 2\bin\portal2.exe", steam, true));
        assert!(!belongs(r"D:\Steam\steamapps\common\Portal 2 Demo\p.exe", steam, true));
        assert!(belongs(r"C:\Games\Foo\bin\game.exe", r"C:/Games/Foo/start.exe", false), "a launcher in the same folder");
        assert!(!belongs(r"C:\Windows\System32\cmd.exe", r"C:\Windows\System32\notepad.exe", false));
        assert!(!belongs(r"C:\Users\me\Downloads\other.exe", r"C:\Users\me\Downloads\game.exe", false));
        assert!(!belongs(r"C:\Other\x.exe", r"C:\game.exe", false));
    }

    #[test]
    fn the_start_up_task_survives_odd_names() {
        let t = super::boot_task(r"C:\R&D\rx360.exe", r"PC\me");
        assert!(t.contains(r"<Command>C:\R&amp;D\rx360.exe</Command><Arguments>--boot</Arguments>") && t.contains(r"<UserId>PC\me</UserId>"));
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
