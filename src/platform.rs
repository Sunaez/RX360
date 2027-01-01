//! The few things that differ per operating system.
use crate::{guide::Power, lang::Local};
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
    use windows_sys::Win32::UI::{
        Shell::ShellExecuteW,
        WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow, SW_SHOWNORMAL},
    };
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (file, args_w) = (wide(target), wide(args));
    let dir = std::path::Path::new(target).parent().filter(|p| p.is_dir()).map(|p| wide(&p.to_string_lossy()));
    let null = std::ptr::null();
    // SAFETY: every pointer is null or a NUL-terminated buffer that outlives the call.
    let r = unsafe {
        // What opens may come to the front, even if Steam or a launcher starts it for us.
        AllowSetForegroundWindow(ASFW_ANY);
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
    match r {
        33.. => Ok(()),
        // There is no such file, or no such folder.
        2 | 3 => Err(io::Error::new(io::ErrorKind::NotFound, format!("error {r}"))),
        _ => Err(io::Error::other(format!("error {r}"))),
    }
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

/// Start a program with these arguments, and keep hold of it to know when it ends. What it says can be read, if
/// that is wanted, and then has to be.
pub fn run(program: &std::path::Path, args: &[String], listen: bool) -> io::Result<std::process::Child> {
    run_with(program, args, listen, &[], None)
}

/// The same, with things it finds in its environment, and a file for what it says about mistakes.
pub fn run_with(program: &std::path::Path, args: &[String], listen: bool, with: &[(&str, String)], mistakes: Option<std::fs::File>) -> io::Result<std::process::Child> {
    let mut c = std::process::Command::new(program);
    c.args(args).current_dir(program.parent().unwrap_or(std::path::Path::new(".")));
    c.envs(with.iter().map(|w| (w.0, &w.1)));
    if let Some(f) = mistakes {
        c.stderr(f);
    }
    if listen {
        c.stdout(std::process::Stdio::piped());
    }
    #[cfg(windows)]
    // SAFETY: takes a number and nothing else.
    unsafe {
        // Only the program in front may let another come to the front.
        use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
        AllowSetForegroundWindow(ASFW_ANY);
    }
    c.spawn()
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

/// The time and date on this PC.
pub fn local_time() -> Local {
    #[cfg(windows)]
    {
        // SAFETY: fills a plain struct.
        let t = unsafe {
            let mut t = std::mem::zeroed();
            windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
            t
        };
        Local { year: t.wYear as u32, month: t.wMonth as u32, day: t.wDay as u32, weekday: t.wDayOfWeek as u32, hour: t.wHour as u32, minute: t.wMinute as u32 }
    }
    #[cfg(not(windows))]
    {
        // SAFETY: both pointers are valid for the call.
        let t = unsafe {
            let mut t = std::mem::zeroed();
            libc::localtime_r(&libc::time(std::ptr::null_mut()), &mut t);
            t
        };
        Local {
            year: (t.tm_year + 1900) as u32,
            month: t.tm_mon as u32 + 1,
            day: t.tm_mday as u32,
            weekday: t.tm_wday as u32,
            hour: t.tm_hour as u32,
            minute: t.tm_min as u32,
        }
    }
}

/// The language Windows is in, such as "de-DE".
#[cfg(windows)]
pub fn language() -> String {
    use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
    let (mut b, mut n, mut size) = ([0u16; 256], 0, 256);
    // SAFETY: the buffer's length is given.
    let ok = unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut n, b.as_mut_ptr(), &mut size) };
    if ok == 0 { String::new() } else { String::from_utf16_lossy(b.split(|c| *c == 0).next().unwrap_or(&[])) }
}

#[cfg(not(windows))]
pub fn language() -> String {
    if cfg!(test) { String::new() } else { std::env::var("LANG").unwrap_or_default() }
}

/// Which Windows this is, for the log.
pub fn system() -> String {
    #[cfg(windows)]
    {
        let k = windows_registry::LOCAL_MACHINE.open(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
        let get = |n: &str| k.as_ref().ok().and_then(|k| k.get_string(n).ok()).unwrap_or_default();
        // Windows 11 still calls itself 10 there. Its builds start at 22000.
        let build = get("CurrentBuild");
        let name = if build.parse::<u32>().is_ok_and(|b| b >= 22_000) { get("ProductName").replace("Windows 10", "Windows 11") } else { get("ProductName") };
        format!("{name} {} ({build})", get("DisplayVersion"))
    }
    #[cfg(not(windows))]
    std::env::consts::OS.into()
}

/// The country Windows is set to, such as "DE".
pub fn country() -> String {
    #[cfg(windows)]
    return region(windows_sys::Win32::Globalization::LOCALE_SISO3166CTRYNAME);
    #[cfg(not(windows))]
    {
        let l = language();
        l.split(['_', '-']).nth(1).map_or(String::new(), |c| c.chars().take(2).collect())
    }
}

/// One of the ways Windows writes things in the user's region.
#[cfg(windows)]
fn region(what: u32) -> String {
    let mut b = [0u16; 128];
    // SAFETY: no name means the user's own region; the buffer's length is given.
    let n = unsafe { windows_sys::Win32::Globalization::GetLocaleInfoEx(std::ptr::null(), what, b.as_mut_ptr(), b.len() as i32) };
    String::from_utf16_lossy(&b[..(n - 1).max(0) as usize])
}

/// What comes first in a date: 0 the month, 1 the day, 2 the year.
pub fn date_order() -> u32 {
    #[cfg(windows)]
    return match region(windows_sys::Win32::Globalization::LOCALE_SSHORTDATE).chars().find(|c| "Mdy".contains(*c)) {
        Some('d') => 1,
        Some('y') => 2,
        _ => 0,
    };
    #[cfg(not(windows))]
    0
}

/// How the user has set up Windows, for the first start: a clock that goes up to 24, high contrast,
/// and no animations.
pub fn preferences() -> (bool, bool, bool) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::{Globalization::LOCALE_STIMEFORMAT, UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW}, UI::WindowsAndMessaging::*};
        // SAFETY: both structs are ours, and the first states its size.
        let (contrast, moving) = unsafe {
            let mut c: HIGHCONTRASTW = std::mem::zeroed();
            c.cbSize = size_of::<HIGHCONTRASTW>() as u32;
            SystemParametersInfoW(SPI_GETHIGHCONTRAST, c.cbSize, (&raw mut c).cast(), 0);
            let mut on = 1i32;
            SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut on).cast(), 0);
            (c.dwFlags & HCF_HIGHCONTRASTON != 0, on != 0)
        };
        (region(LOCALE_STIMEFORMAT).contains('H'), contrast, !moving)
    }
    #[cfg(not(windows))]
    (false, false, false)
}

/// Whether apps are to be dark: Settings > Personalisation > Colours in Windows.
pub fn dark_apps() -> bool {
    #[cfg(windows)]
    {
        windows_registry::CURRENT_USER
            .open(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
            .and_then(|k| k.get_u32("AppsUseLightTheme"))
            .is_ok_and(|light| light == 0)
    }
    #[cfg(not(windows))]
    false
}

/// The window in front, so the Guide can cover its screen and give control back.
#[derive(Clone, Copy, Debug)]
pub struct Front {
    pub window: isize,
    pub centre: (i32, i32),
}

#[cfg(windows)]
pub fn front() -> Option<Front> {
    // SAFETY: no pointers involved.
    place_of(unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() } as isize)
}

#[cfg(windows)]
pub fn place_of(window: isize) -> Option<Front> {
    // SAFETY: a null window is checked before use; the rectangle is ours.
    unsafe {
        let mut r = std::mem::zeroed();
        if window == 0 || windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(window as _, &mut r) == 0 {
            return None;
        }
        Some(Front { window, centre: ((r.left + r.right) / 2, (r.top + r.bottom) / 2) })
    }
}

#[cfg(not(windows))]
pub fn place_of(_: isize) -> Option<Front> {
    None
}

/// The window that has the keyboard, whichever program it is of. Zero if there is none, which is so on the way from one
/// to another, and nothing where that cannot be asked.
#[cfg(windows)]
pub fn in_front_now() -> Option<isize> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, IsIconic, IsWindowVisible};
    // SAFETY: no pointers involved; Windows checks the handle. One that is minimised or hidden can still have the keyboard.
    unsafe {
        let w = GetForegroundWindow();
        Some(if w.is_null() || IsIconic(w) != 0 || IsWindowVisible(w) == 0 { 0 } else { w as isize })
    }
}

#[cfg(not(windows))]
pub fn in_front_now() -> Option<isize> {
    None
}

/// The one of these windows that lies over all of `ours`, if there is one. A window can be on top and not have the
/// keyboard. Only those of games and apps are asked about, as many programs lay something see-through over the screen.
#[cfg(windows)]
pub fn covered_by(ours: isize, windows: &[isize]) -> Option<isize> {
    use windows_sys::Win32::{
        Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
        UI::WindowsAndMessaging::*,
    };
    if ours == 0 || windows.is_empty() {
        return None;
    }
    // SAFETY: Windows checks the handles, and what is filled is ours, with its size given.
    unsafe {
        let mut mine = std::mem::zeroed();
        if GetWindowRect(ours as _, &mut mine) == 0 {
            return None;
        }
        let mut w = ours as _;
        // The order can change meanwhile, so this does not go on for ever.
        for _ in 0..1000 {
            w = GetWindow(w, GW_HWNDPREV);
            if w.is_null() {
                return None;
            }
            if !windows.contains(&(w as isize)) || IsWindowVisible(w) == 0 || IsIconic(w) != 0 {
                continue;
            }
            let (mut r, mut cloaked) = (std::mem::zeroed(), 0u32);
            DwmGetWindowAttribute(w, DWMWA_CLOAKED as u32, (&raw mut cloaked).cast(), 4);
            let style = GetWindowLongPtrW(w, GWL_EXSTYLE) as u32;
            let (mut alpha, mut how) = (0, 0);
            // Windows that can be see-through say how much they are. What does not say has holes where it wants to.
            let solid = style & WS_EX_LAYERED == 0
                || GetLayeredWindowAttributes(w, std::ptr::null_mut(), &mut alpha, &mut how) != 0 && how & LWA_COLORKEY == 0 && (how & LWA_ALPHA == 0 || alpha == 255);
            if cloaked == 0 && solid && style & WS_EX_TRANSPARENT == 0 && GetWindowRect(w, &mut r) != 0 && r.left <= mine.left && r.top <= mine.top && r.right >= mine.right && r.bottom >= mine.bottom {
                return Some(w as isize);
            }
        }
    }
    None
}

#[cfg(not(windows))]
pub fn covered_by(_: isize, _: &[isize]) -> Option<isize> {
    None
}

/// Whether the program of a window is in front. With nothing in front, Windows is on the way from one to another.
#[cfg(windows)]
pub fn in_front(window: isize) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    // A game may have more windows than are known, or a new one since.
    let program = |w| {
        let mut pid = 0;
        // SAFETY: Windows checks the handle, and the number is ours.
        unsafe { GetWindowThreadProcessId(w, &mut pid) };
        pid
    };
    // SAFETY: no pointers involved.
    let front = unsafe { GetForegroundWindow() };
    front.is_null() || front as isize == window || program(front) != 0 && program(front) == program(window as _)
}

#[cfg(not(windows))]
pub fn in_front(_: isize) -> bool {
    true
}

/// Whether Windows animates this window when it opens, closes or is minimised.
#[cfg(windows)]
pub fn animate(w: &winit::window::Window, on: bool) {
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute};
    let off = i32::from(!on);
    // SAFETY: the value is a BOOL, and is read during the call.
    unsafe { DwmSetWindowAttribute(handle(w) as _, DWMWA_TRANSITIONS_FORCEDISABLED as u32, (&raw const off).cast(), 4) };
}

#[cfg(not(windows))]
pub fn animate(_: &winit::window::Window, _: bool) {}

/// The window never gets the focus, and clicks go to whatever is behind it.
#[cfg(windows)]
pub fn let_through(w: &winit::window::Window) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let w = handle(w) as _;
    // SAFETY: the window is ours. One with these styles is only shown once it has been told how opaque it is.
    unsafe {
        let styles = GetWindowLongPtrW(w, GWL_EXSTYLE);
        SetWindowLongPtrW(w, GWL_EXSTYLE, styles | (WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE) as isize);
        SetLayeredWindowAttributes(w, 0, 255, LWA_ALPHA);
    }
}

#[cfg(not(windows))]
pub fn let_through(_: &winit::window::Window) {}

/// Go a little ahead of the other programs that start when the user signs in, or back in line.
#[cfg(windows)]
pub fn hurry(on: bool) {
    use windows_sys::Win32::System::Threading::{ABOVE_NORMAL_PRIORITY_CLASS, GetCurrentProcess, NORMAL_PRIORITY_CLASS, SetPriorityClass};
    // SAFETY: no pointers but the handle that always stands for this program.
    unsafe { SetPriorityClass(GetCurrentProcess(), if on { ABOVE_NORMAL_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS }) };
}

#[cfg(not(windows))]
pub fn hurry(_: bool) {}

/// Bring one of our windows to the front with the keyboard. Windows often refuses this to a
/// program in the background, unless it shares its input state with the one in front.
#[cfg(windows)]
pub fn take_front(w: &winit::window::Window) {
    stop_resuming();
    to_front(handle(w) as _);
}

/// Give the keyboard to the desktop if one of our windows still has it once it is hidden. Windows passes it on to another
/// window, but if none is open it stays where it is until the user clicks on something.
#[cfg(windows)]
pub fn leave_front(w: &winit::window::Window) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetShellWindow};
    // SAFETY: no pointers involved.
    let (front, desktop) = unsafe { (GetForegroundWindow(), GetShellWindow()) };
    let ours = front as isize == handle(w);
    // installer/focus.ps1 reads this.
    crate::note!(Debug, "focus", "the dashboard is hidden"; kept_the_keyboard = ours);
    if ours {
        to_front(desktop);
    }
}

#[cfg(not(windows))]
pub fn leave_front(_: &winit::window::Window) {}

/// A game that was on its way to the front just now is not any more.
#[cfg(windows)]
pub fn stop_resuming() {
    RESUMED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(not(windows))]
pub fn stop_resuming() {}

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
        let mut program = 0;
        let them = if front.is_null() { 0 } else { GetWindowThreadProcessId(front, &mut program) };
        // One that stands still would keep us waiting with it.
        let joined = them != 0 && !is_held(program) && them != us && AttachThreadInput(us, them, 1) != 0;
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
        SetFocus(hwnd);
        if joined {
            AttachThreadInput(us, them, 0);
        }
    }
}

/// Keep one of our windows above all others without the keyboard, and let the one below go on.
#[cfg(windows)]
pub fn above(w: &winit::window::Window, game: Option<isize>) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    // SAFETY: Windows checks both handles.
    unsafe {
        let order = if game.is_some() { HWND_TOPMOST } else { HWND_NOTOPMOST };
        SetWindowPos(handle(w) as _, order, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
    if let Some(g) = game {
        to_front(g as _);
    }
}

#[cfg(not(windows))]
pub fn above(_: &winit::window::Window, _: Option<isize>) {}

#[cfg(not(windows))]
pub fn take_front(w: &winit::window::Window) {
    w.focus_window();
}

#[cfg(not(windows))]
pub fn front() -> Option<Front> {
    None
}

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
                return crate::note!(Warn, "input", "Ctrl+Alt+G is taken by another program");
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

/// The icon inside this program, for its window.
pub fn icon() -> Option<winit::window::Icon> {
    #[cfg(windows)]
    return winit::platform::windows::IconExtWindows::from_resource(1, None).ok();
    #[cfg(not(windows))]
    None
}

/// Load a library that belongs to Windows from the folder of Windows, and from nowhere else. By its
/// name alone, one that something had left next to this program would be taken first.
#[cfg(windows)]
fn system_library(name: &str) -> Option<windows_sys::Win32::Foundation::HMODULE> {
    use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
    let n: Vec<u16> = name.encode_utf16().chain([0]).collect();
    // SAFETY: the name is NUL-terminated, and the second value has to be null.
    let l = unsafe { LoadLibraryExW(n.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    (!l.is_null()).then_some(l)
}

/// The graphics code asks for these by name, and gets the ones that are loaded already.
pub fn load_system_libraries() {
    #[cfg(windows)]
    for n in ["d3d12.dll", "dcomp.dll", "d3dcompiler_47.dll"] {
        system_library(n);
    }
}

#[cfg(windows)]
mod xinput {
    use crate::pad::{Battery, Snap};
    use windows_sys::Win32::{
        System::LibraryLoader::GetProcAddress,
        UI::Input::XboxController::*,
    };

    // The variant that reports the Guide button may write a little past the public struct.
    #[repr(C)]
    struct Padded(XINPUT_STATE, [u32; 4]);
    type GetState = unsafe extern "system" fn(u32, *mut Padded) -> u32;
    type GetBattery = unsafe extern "system" fn(u32, u8, *mut XINPUT_BATTERY_INFORMATION) -> u32;

    type TurnOff = unsafe extern "system" fn(u32) -> u32;

    /// What XInputGetCapabilitiesEx fills in: the public struct, and who made the controller.
    #[repr(C)]
    struct Capabilities {
        public: XINPUT_CAPABILITIES,
        vendor: u16,
        product: u16,
        version: u16,
        unknown: u16,
        more: u32,
    }
    type GetCapabilities = unsafe extern "system" fn(u32, u32, u32, *mut Capabilities) -> u32;

    pub struct XInput {
        state: GetState,
        battery: Option<GetBattery>,
        off: Option<TurnOff>,
        capabilities: Option<GetCapabilities>,
    }

    impl XInput {
        pub fn load() -> Option<Self> {
            // The first is part of Windows 8 and later, the others come with older games.
            let (name, lib) = ["xinput1_4.dll", "xinput1_3.dll", "xinput9_1_0.dll"].into_iter().find_map(|n| Some((n, super::system_library(n)?)))?;
            // SAFETY: these are the documented signatures. Ordinal 100 is XInputGetState plus the Guide
            // button; it is undocumented, so fall back to the public function.
            unsafe {
                let state = GetProcAddress(lib, 100 as *const u8).or_else(|| GetProcAddress(lib, c"XInputGetState".as_ptr().cast()))?;
                let battery = GetProcAddress(lib, c"XInputGetBatteryInformation".as_ptr().cast());
                // Undocumented as well: XInputPowerOffController. The library of Windows and 1_3 have it.
                let off = GetProcAddress(lib, 103 as *const u8);
                // And XInputGetCapabilitiesEx, which only the library of Windows has.
                let capabilities = if name == "xinput1_4.dll" { GetProcAddress(lib, 108 as *const u8) } else { None };
                Some(Self {
                    capabilities: capabilities.map(|f| std::mem::transmute::<unsafe extern "system" fn() -> isize, GetCapabilities>(f)),
                    off: off.map(|f| std::mem::transmute::<unsafe extern "system" fn() -> isize, TurnOff>(f)),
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

        /// Turn off a wireless controller. One that cannot do that may still be said to have done it.
        pub fn turn_off(&self, i: u32) -> bool {
            // SAFETY: takes a plain number.
            self.off.is_some_and(|f| unsafe { f(i) } == 0)
        }

        /// Who made it, and which one of theirs it is.
        pub fn model(&self, i: u32) -> Option<crate::battery::Model> {
            // SAFETY: fills a plain struct. The first argument is always 1.
            let c = unsafe {
                let mut c: Capabilities = std::mem::zeroed();
                if (self.capabilities?)(1, i, 0, &mut c) != 0 {
                    return None;
                }
                c
            };
            (c.vendor != 0).then_some((c.vendor, c.product))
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
                BATTERY_TYPE_ALKALINE | BATTERY_TYPE_NIMH => Battery::Level(crate::battery::xinput_step(b.BatteryLevel)),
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

/// Goes up with everything that is put in front, as only the last of them should stay there.
#[cfg(windows)]
static RESUMED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Bring back a window, even one that was minimised or left behind other windows, and see to it that
/// it stays: when the Guide's window goes, Windows may put the dashboard in front instead.
#[cfg(windows)]
pub fn resume(window: isize) {
    use windows_sys::Win32::{System::Threading::GetCurrentProcessId, UI::WindowsAndMessaging::*};
    fn go(w: isize, again: bool) {
        let w = w as _;
        // SAFETY: Windows ignores a handle that is no longer valid. A game that is busy is not waited for.
        unsafe {
            if IsIconic(w) != 0 {
                ShowWindowAsync(w, SW_RESTORE);
            }
            to_front(w);
            if again && GetForegroundWindow() != w {
                SwitchToThisWindow(w, 1);
            }
        }
    }
    use std::sync::atomic::Ordering::Relaxed;
    let turn = RESUMED.fetch_add(1, Relaxed) + 1;
    // At once, while this program is in front and so may choose what comes next.
    go(window, false);
    if is_desktop(window) {
        return;
    }
    std::thread::spawn(move || {
        let mut held = 0;
        for i in 0..30 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            // There is a Guide again, or another game.
            if RESUMED.load(Relaxed) != turn {
                return;
            }
            // SAFETY: no pointers but our own.
            let (front, ours) = unsafe {
                if IsWindow(window as _) == 0 {
                    return;
                }
                let (w, mut pid) = (GetForegroundWindow(), 0);
                GetWindowThreadProcessId(w, &mut pid);
                (w as isize, pid == GetCurrentProcessId() || w.is_null())
            };
            if front == window {
                held += 1;
                // Longer than the Guide takes to close.
                if held > 9 {
                    return;
                }
            } else if held > 0 && !ours {
                return; // the user has moved on already
            } else {
                go(window, i > 2);
            }
        }
    });
}

#[cfg(not(windows))]
pub fn resume(_: isize) {}

#[cfg(windows)]
fn is_desktop(window: isize) -> bool {
    let mut b = [0u16; 64];
    // SAFETY: the buffer is ours, and its length is given.
    let n = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetClassNameW(window as _, b.as_mut_ptr(), b.len() as i32) };
    window == 0 || matches!(String::from_utf16_lossy(&b[..n.max(0) as usize]).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd")
}

/// Whether the desktop or taskbar has the keyboard, rather than a program.
#[cfg(windows)]
pub fn desktop_in_front() -> bool {
    // SAFETY: no pointers involved.
    is_desktop(unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() } as isize)
}

#[cfg(not(windows))]
pub fn desktop_in_front() -> bool {
    false
}

/// Ask windows to close, as their own X does. Fails if Windows does not pass that on.
#[cfg(windows)]
pub fn close(windows: &[isize]) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsWindow, PostMessageW, WM_CLOSE};
    // SAFETY: Windows checks the handles.
    windows.iter().fold(true, |ok, &w| unsafe { IsWindow(w as _) == 0 || PostMessageW(w as _, WM_CLOSE, 0, 0) != 0 } && ok)
}

/// Presses keys in the window of a Xenia, wherever the keyboard is.
pub struct Keys(pub isize);

impl crate::xbox::signin::Window for Keys {
    fn press(&mut self, k: crate::xbox::signin::Key) -> bool {
        press(self.0, k)
    }

    #[cfg(windows)]
    fn picture(&mut self) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SMTO_NORMAL, SendMessageTimeoutW, WM_NULL};
        // Longer than there is between two pictures on most screens. If it draws one now, it answers after that.
        std::thread::sleep(std::time::Duration::from_millis(18));
        // SAFETY: Windows checks the handle, and nothing is asked for.
        unsafe { SendMessageTimeoutW(self.0 as _, WM_NULL, 0, 0, SMTO_NORMAL, 1000, std::ptr::null_mut()) };
    }

    #[cfg(not(windows))]
    fn picture(&mut self) {}
}

/// Press a key in a window. Returns false if it is gone.
#[cfg(windows)]
fn press(window: isize, key: crate::xbox::signin::Key) -> bool {
    use crate::xbox::signin::Key;
    use windows_sys::Win32::UI::{
        Input::KeyboardAndMouse::{MAPVK_VK_TO_VSC, MapVirtualKeyW, VK_DOWN, VK_END, VK_HOME, VK_LEFT, VK_RETURN, VK_RIGHT, VK_TAB},
        WindowsAndMessaging::{IsWindow, PostMessageW, WM_CHAR, WM_KEYDOWN, WM_KEYUP},
    };
    let (vk, far) = match key {
        Key::Home => (VK_HOME, true),
        Key::End => (VK_END, true),
        Key::Left => (VK_LEFT, true),
        Key::Right => (VK_RIGHT, true),
        Key::Down => (VK_DOWN, true),
        Key::Tab => (VK_TAB, false),
        Key::Enter => (VK_RETURN, false),
        // SAFETY: Windows checks the handle.
        Key::Char(c) => return c.encode_utf16(&mut [0; 2]).iter().all(|&u| unsafe { IsWindow(window as _) != 0 && PostMessageW(window as _, WM_CHAR, u as usize, 1) != 0 }),
    };
    // SAFETY: as above.
    unsafe {
        // Pressed once, its place on the keyboard, and whether it is one of those beside the numbers.
        let is = 1 | (MapVirtualKeyW(vk.into(), MAPVK_VK_TO_VSC) as isize) << 16 | isize::from(far) << 24;
        IsWindow(window as _) != 0 && PostMessageW(window as _, WM_KEYDOWN, vk.into(), is) != 0 && PostMessageW(window as _, WM_KEYUP, vk.into(), is | 0b11 << 30) != 0
    }
}

#[cfg(not(windows))]
fn press(_: isize, _: crate::xbox::signin::Key) -> bool {
    false
}

/// A program that stands still: its number, a handle of it, and its windows.
#[cfg(windows)]
type Held = (u32, isize, Vec<isize>);
#[cfg(windows)]
static HELD: std::sync::Mutex<Vec<Held>> = std::sync::Mutex::new(vec![]);

#[cfg(windows)]
#[link(name = "ntdll", kind = "raw-dylib")]
unsafe extern "system" {
    fn NtSuspendProcess(process: windows_sys::Win32::Foundation::HANDLE) -> i32;
    fn NtResumeProcess(process: windows_sys::Win32::Foundation::HANDLE) -> i32;
}

/// Also when a mistake somewhere else has ended the program: what stands still has to go on.
#[cfg(windows)]
fn all_held() -> std::sync::MutexGuard<'static, Vec<Held>> {
    HELD.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(windows)]
fn is_held(program: u32) -> bool {
    all_held().iter().any(|h| h.0 == program)
}

/// Make the programs of these windows stand still. A game reads the controllers whether it is in front or not,
/// and there is no other way to keep them from one.
#[cfg(windows)]
pub fn hold(windows: &[isize]) {
    for &w in windows {
        let mut pid = 0;
        // SAFETY: Windows checks the handle.
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(w as _, &mut pid) };
        if pid != 0 && pid != std::process::id() {
            hold_program(pid, w);
        }
    }
}

#[cfg(windows)]
fn hold_program(pid: u32, window: isize) {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{OpenProcess, PROCESS_SUSPEND_RESUME, PROCESS_SYNCHRONIZE},
    };
    let mut held = all_held();
    if let Some(h) = held.iter_mut().find(|h| h.0 == pid) {
        if !h.2.contains(&window) {
            h.2.push(window);
        }
        return;
    }
    // SAFETY: no pointers involved. The handle is kept until the program goes on.
    unsafe {
        let p = OpenProcess(PROCESS_SUSPEND_RESUME | PROCESS_SYNCHRONIZE, 0, pid);
        // Some do not let anyone do this, such as those with protection against cheating.
        if p.is_null() || NtSuspendProcess(p) < 0 {
            crate::note!(Info, "play", "a game cannot be paused"; program = pid);
            if !p.is_null() {
                CloseHandle(p);
            }
            return;
        }
        crate::note!(Info, "play", "a game is paused"; program = pid);
        held.push((pid, p as isize, vec![window]));
    }
}

/// Let everything go on that stands still.
#[cfg(windows)]
pub fn let_go() {
    for (pid, p, _) in all_held().drain(..) {
        // SAFETY: the handle is ours, and is not used again.
        let r = unsafe {
            let r = NtResumeProcess(p as _);
            windows_sys::Win32::Foundation::CloseHandle(p as _);
            r
        };
        crate::note!(Info, "play", "a game goes on"; program = pid, result = r);
    }
}

/// The windows of what stands still. Windows may take one for a program that hangs, and put a picture in its place.
#[cfg(windows)]
pub fn held() -> Vec<isize> {
    use windows_sys::Win32::{Foundation::WAIT_TIMEOUT, System::Threading::WaitForSingleObject};
    // SAFETY: the handles are ours, and nothing is waited for.
    all_held().iter().filter(|h| unsafe { WaitForSingleObject(h.1 as _, 0) } == WAIT_TIMEOUT).flat_map(|h| h.2.clone()).collect()
}

#[cfg(not(windows))]
pub fn hold(_: &[isize]) {}
#[cfg(not(windows))]
pub fn let_go() {}
#[cfg(not(windows))]
pub fn held() -> Vec<isize> {
    vec![]
}

/// End the programs that windows belong to. Only ever done when the user has asked for just that.
#[cfg(windows)]
pub fn end(windows: &[isize]) -> bool {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{GetCurrentProcessId, OpenProcess, PROCESS_TERMINATE, TerminateProcess},
        UI::WindowsAndMessaging::GetWindowThreadProcessId,
    };
    let mut ok = true;
    for &w in windows {
        let mut pid = 0;
        // SAFETY: Windows checks the handle of the window; that of the program is closed.
        unsafe {
            GetWindowThreadProcessId(w as _, &mut pid);
            // It has closed by now.
            if pid == 0 || pid == GetCurrentProcessId() {
                continue;
            }
            let p = OpenProcess(PROCESS_TERMINATE, 0, pid);
            ok &= !p.is_null() && TerminateProcess(p, 1) != 0;
            if !p.is_null() {
                CloseHandle(p);
            }
        }
    }
    ok
}

#[cfg(not(windows))]
pub fn close(_: &[isize]) -> bool {
    true
}
#[cfg(not(windows))]
pub fn end(_: &[isize]) -> bool {
    true
}

/// Put the PC to sleep, turn it off, restart it or sign out. Programs may still object, as they can when
/// this is done from the Start menu. Waits first, so call it from a thread of its own.
#[cfg(windows)]
pub fn power(what: Power, window: isize) -> Result<(), String> {
    use windows_sys::Win32::System::Shutdown::*;
    // Time for the Guide to close, and for the button to be let go, which could wake the PC again.
    std::thread::sleep(std::time::Duration::from_millis(700));
    let how = match what {
        Power::Sleep => return sleep(window),
        Power::Restart => EWX_REBOOT,
        Power::ShutDown => EWX_SHUTDOWN | EWX_POWEROFF,
        Power::SignOut => EWX_LOGOFF,
    };
    if what != Power::SignOut {
        allow_shutdown();
    }
    // SAFETY: no pointers involved.
    if unsafe { ExitWindowsEx(how, SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_FLAG_PLANNED) } == 0 {
        return Err(refused());
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn power(_: Power, _: isize) -> Result<(), String> {
    Err("Only Windows can do this".into())
}

/// What Windows said about the last call.
#[cfg(windows)]
fn refused() -> String {
    // Not in the chosen language: that is only known to the thread that draws.
    format!("Windows did not accept that: {}", io::Error::last_os_error())
}

/// Every user may shut down the PC, unless that was forbidden, but a program has to say that it wants to.
#[cfg(windows)]
fn allow_shutdown() {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        Security::{AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, SE_SHUTDOWN_NAME, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY},
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };
    // SAFETY: the structs are ours and outlive the calls, and the handle is closed. If this does not
    // work, neither does what comes after, and that is reported.
    unsafe {
        let mut token = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token) == 0 {
            return;
        }
        let mut p = TOKEN_PRIVILEGES { PrivilegeCount: 1, Privileges: [LUID_AND_ATTRIBUTES { Attributes: SE_PRIVILEGE_ENABLED, ..std::mem::zeroed() }] };
        if LookupPrivilegeValueW(std::ptr::null(), SE_SHUTDOWN_NAME, &mut p.Privileges[0].Luid) != 0 {
            AdjustTokenPrivileges(token, 0, &p, 0, std::ptr::null_mut(), std::ptr::null_mut());
        }
        CloseHandle(token);
    }
}

#[cfg(windows)]
fn sleep(window: isize) -> Result<(), String> {
    use windows_sys::Win32::{
        System::{LibraryLoader::GetProcAddress, Power::SYSTEM_POWER_CAPABILITIES},
        UI::WindowsAndMessaging::{PostMessageW, SC_MONITORPOWER, WM_SYSCOMMAND},
    };
    type Capabilities = unsafe extern "system" fn(*mut SYSTEM_POWER_CAPABILITIES) -> u8;
    type Suspend = unsafe extern "system" fn(u8, u8, u8) -> u8;
    allow_shutdown();
    let lib = system_library("powrprof.dll").ok_or_else(refused)?;
    // SAFETY: these are the documented signatures, and the struct is ours to fill.
    unsafe {
        let capabilities = GetProcAddress(lib, c"GetPwrCapabilities".as_ptr().cast()).ok_or_else(refused)?;
        let suspend = GetProcAddress(lib, c"SetSuspendState".as_ptr().cast()).ok_or_else(refused)?;
        let capabilities = std::mem::transmute::<unsafe extern "system" fn() -> isize, Capabilities>(capabilities);
        let suspend = std::mem::transmute::<unsafe extern "system" fn() -> isize, Suspend>(suspend);
        let mut can: SYSTEM_POWER_CAPABILITIES = std::mem::zeroed();
        let known = capabilities(&mut can) != 0;
        // A PC with Modern Standby has no other sleep than the one it goes into when its screen is off.
        let ok = if known && can.AoAc && !can.SystemS3 { PostMessageW(window as _, WM_SYSCOMMAND, SC_MONITORPOWER as _, 2) != 0 } else { suspend(0, 0, 0) != 0 };
        if ok { Ok(()) } else { Err(refused()) }
    }
}

/// Open a website in a new window of the user's own browser, so that closing it leaves the rest of
/// the browser alone. Gives the path of the browser, or nothing if the website is in a tab.
pub fn open_site(url: &str) -> io::Result<String> {
    // It becomes part of a command line, so it has to be nothing but an address.
    let plain = (url.starts_with("https://") || url.starts_with("http://")) && !url.contains(|c: char| c == '"' || c.is_whitespace() || c.is_control());
    #[cfg(windows)]
    if plain && let Ok(exe) = default_browser() {
        let option = match exe.rsplit(['\\', '/']).next().unwrap_or_default().to_lowercase().as_str() {
            "chrome.exe" | "msedge.exe" | "brave.exe" | "vivaldi.exe" | "opera.exe" | "chromium.exe" => Some("--new-window"),
            "firefox.exe" | "librewolf.exe" | "waterfox.exe" | "zen.exe" => Some("-new-window"),
            _ => None,
        };
        if let Some(o) = option {
            return open(&exe, &format!("{o} \"{url}\"")).map(|()| exe);
        }
    }
    let _ = plain;
    open(url, "").map(|()| String::new())
}

/// Open the user's own browser on its own start page.
#[cfg(windows)]
pub fn browser() -> io::Result<()> {
    open(&default_browser()?, "")
}

#[cfg(windows)]
fn default_browser() -> io::Result<String> {
    use windows_sys::Win32::UI::Shell::{ASSOCF_NONE, ASSOCSTR_EXECUTABLE, AssocQueryStringW};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (mut b, mut n) = ([0u16; 1024], 1024);
    // SAFETY: the strings are NUL-terminated, and the buffer's length is given.
    let r = unsafe { AssocQueryStringW(ASSOCF_NONE, ASSOCSTR_EXECUTABLE, wide("https").as_ptr(), wide("open").as_ptr(), b.as_mut_ptr(), &mut n) };
    if r != 0 {
        return Err(io::Error::other("no browser is set in Windows"));
    }
    Ok(String::from_utf16_lossy(b.split(|c| *c == 0).next().unwrap_or(&[])))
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

/// The kind of file to pick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pick {
    Picture,
    Program,
    Profile,
    Bios,
    Card,
    Codes,
    Sony,
    Update,
    Ps3Codes,
}

/// Let the user pick a file. Waits for them, so call it from a thread of its own.
#[cfg(windows)]
pub fn choose_file(owner: isize, what: Pick) -> Option<PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (filter, title) = match what {
        Pick::Picture => (wide("Pictures\0*.png;*.jpg;*.jpeg;*.bmp;*.webp\0"), wide(&crate::lang::tr("Choose a picture"))),
        Pick::Program => (wide("Programs and shortcuts\0*.exe;*.lnk;*.url;*.bat;*.cmd\0All files\0*.*\0"), wide(&crate::lang::tr("Choose a program"))),
        Pick::Profile => (wide("RX360\0*.zip\0"), wide(&crate::lang::tr("Choose a profile"))),
        Pick::Bios => (wide("BIOS\0*.bin;*.rom;*.rom0\0All files\0*.*\0"), wide(&crate::lang::tr("Choose the BIOS of your PS2"))),
        Pick::Card => (wide("PCSX2\0*.ps2\0"), wide(&crate::lang::tr("Choose a memory card"))),
        Pick::Codes => (wide("PCSX2\0*.pnach\0"), wide(&crate::lang::tr("Choose a file with codes"))),
        Pick::Sony => (wide("PS3\0*.pup\0"), wide(&crate::lang::tr("Choose the file from Sony"))),
        Pick::Update => (wide("PS3\0*.pkg\0"), wide(&crate::lang::tr("Choose an update"))),
        Pick::Ps3Codes => (wide("RPCS3\0*.yml\0"), wide(&crate::lang::tr("Choose a file with codes"))),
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

/// Where Windows keeps what was downloaded, wherever the user has moved that.
#[cfg(windows)]
pub fn downloads() -> Option<PathBuf> {
    use windows::Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{FOLDERID_Downloads, KF_FLAG_DEFAULT, SHGetKnownFolderPath},
    };
    // SAFETY: the path is read before it is freed, once.
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
        let path = p.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(p.as_ptr() as _));
        path
    }
}

#[cfg(not(windows))]
pub fn downloads() -> Option<PathBuf> {
    None
}

/// Let the user pick a folder. Waits for them, like `choose_file`.
#[cfg(windows)]
pub fn choose_folder(owner: isize, title: &str) -> Option<PathBuf> {
    use windows::{
        Win32::{
            Foundation::HWND,
            System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize},
            UI::Shell::{FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH},
        },
        core::HSTRING,
    };
    // SAFETY: COM is used on this thread only, between starting and stopping it, and the path is freed once.
    unsafe {
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
            return None;
        }
        let ask = || -> windows::core::Result<PathBuf> {
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            d.SetOptions(d.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST)?;
            d.SetTitle(&HSTRING::from(&*crate::lang::tr(title)))?;
            d.Show(Some(HWND(owner as _)))?;
            let name = d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = PathBuf::from(name.to_string()?);
            CoTaskMemFree(Some(name.as_ptr() as _));
            Ok(path)
        };
        let r = ask();
        CoUninitialize();
        r.ok().filter(|p| p.is_dir())
    }
}

#[cfg(not(windows))]
pub fn choose_folder(_: isize, _: &str) -> Option<PathBuf> {
    let out = std::process::Command::new("zenity").args(["--file-selection", "--directory"]).output().ok()?;
    Some(PathBuf::from(String::from_utf8(out.stdout).ok()?.trim())).filter(|p| p.is_dir())
}

#[cfg(not(windows))]
pub fn choose_file(_: isize, _: Pick) -> Option<PathBuf> {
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

/// Run `end` when Windows wants this program to stop: at shutdown, when signing out, and when an
/// installer has to replace it. Closing the window may only put it out of sight.
#[cfg(windows)]
pub fn when_told_to_end(window: isize, end: impl Fn() + 'static) {
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        UI::{
            Shell::{DefSubclassProc, SetWindowSubclass},
            WindowsAndMessaging::WM_ENDSESSION,
        },
    };
    unsafe extern "system" fn heard(w: HWND, m: u32, a: WPARAM, b: LPARAM, _: usize, end: usize) -> LRESULT {
        // SAFETY: `end` is the box leaked below, which is never freed.
        unsafe {
            if m == WM_ENDSESSION && a != 0 {
                (*(end as *const Box<dyn Fn()>))();
            }
            DefSubclassProc(w, m, a, b)
        }
    }
    let end: Box<dyn Fn()> = Box::new(end);
    // SAFETY: the window belongs to this thread.
    unsafe { SetWindowSubclass(window as _, Some(heard), 1, Box::into_raw(Box::new(end)) as usize) };
}

#[cfg(not(windows))]
pub fn when_told_to_end(_: isize, _: impl Fn() + 'static) {}

/// Encrypt something so that only this user of this PC can read it.
#[cfg(windows)]
pub fn protect(plain: &[u8]) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Security::Cryptography::{CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData};
    // SAFETY: Windows reads the first one, whose length it is told, and fills the second.
    blob(plain, |from, to| unsafe { CryptProtectData(from, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, to) })
}

/// Read what `protect` made. Fails for another user, and on another PC.
#[cfg(windows)]
pub fn unprotect(locked: &[u8]) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Security::Cryptography::{CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData};
    // SAFETY: as above.
    blob(locked, |from, to| unsafe { CryptUnprotectData(from, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, to) })
}

#[cfg(windows)]
fn blob(data: &[u8], f: impl FnOnce(*const windows_sys::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB, *mut windows_sys::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB) -> i32) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::CRYPT_INTEGER_BLOB};
    let from = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut to = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    if f(&from, &mut to) == 0 || to.pbData.is_null() {
        return Err(std::io::Error::last_os_error().to_string());
    }
    // SAFETY: Windows made this many bytes for us, and they are ours to free.
    unsafe {
        let out = std::slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec();
        LocalFree(to.pbData as _);
        Ok(out)
    }
}

/// Only Windows has this. Elsewhere the launcher is only built to be tested, and nobody has keys in it.
#[cfg(not(windows))]
pub fn protect(plain: &[u8]) -> Result<Vec<u8>, String> {
    Ok(plain.to_vec())
}

#[cfg(not(windows))]
pub fn unprotect(locked: &[u8]) -> Result<Vec<u8>, String> {
    Ok(locked.to_vec())
}

/// Seconds from the start of this user's desktop to that of this program, if there is a desktop, and
/// from then to now.
#[cfg(windows)]
pub fn start_times() -> Option<(Option<f64>, f64)> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, FILETIME, HANDLE},
        System::{
            SystemInformation::GetSystemTimeAsFileTime,
            Threading::{GetCurrentProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        },
        UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId},
    };
    let secs = |t: &FILETIME| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 1e7;
    let started = |p: HANDLE| {
        // SAFETY: four plain structs to fill.
        let mut t: [FILETIME; 4] = unsafe { std::mem::zeroed() };
        let [a, b, c, d] = &mut t;
        (unsafe { GetProcessTimes(p, a, b, c, d) } != 0).then(|| secs(&t[0]))
    };
    // SAFETY: the handle is ours to close, and is not used after.
    unsafe {
        let own = started(GetCurrentProcess())?;
        let mut now = std::mem::zeroed();
        GetSystemTimeAsFileTime(&mut now);
        let mut pid = 0;
        GetWindowThreadProcessId(GetShellWindow(), &mut pid);
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        let desktop = if p.is_null() { None } else { started(p) };
        if !p.is_null() {
            CloseHandle(p);
        }
        Some((desktop.map(|d| own - d), secs(&now) - own))
    }
}

#[cfg(not(windows))]
pub fn start_times() -> Option<(Option<f64>, f64)> {
    None
}

/// What Windows is to do when this user signs in.
#[derive(Clone, Copy)]
#[cfg_attr(not(windows), allow(dead_code))]
pub struct AtStart {
    pub background: bool,
    pub boot: bool,
    /// Look for the scheduled task that versions before 0.6.2 made, and remove it.
    pub old_task: bool,
}

/// Put this program on the list of startup apps, which Task Manager shows, or take it off.
#[cfg(windows)]
pub fn start_with_windows(w: AtStart) -> Result<(), String> {
    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    let no = |e: String| crate::t!("Windows did not accept that: {}", e);
    let run = windows_registry::CURRENT_USER.create(RUN).map_err(|e| no(e.to_string()))?;
    if w.boot || w.background {
        let exe = std::env::current_exe().map_err(|e| no(e.to_string()))?;
        run.set_string("RX360", format!("\"{}\" {}", exe.display(), if w.boot { "--boot" } else { "--background" })).map_err(|e| no(e.to_string()))?;
    } else {
        // It may not be there, which is just as good.
        let _ = run.remove_value("RX360");
    }
    if w.old_task {
        remove_old_task().map_err(|_| "An older version left a task called RX360 in Task Scheduler. Please delete it there")?;
    }
    Ok(())
}

#[cfg(windows)]
fn remove_old_task() -> windows::core::Result<()> {
    use windows::{
        Win32::System::{Com::*, TaskScheduler::*, Variant::VARIANT},
        core::BSTR,
    };
    let name = BSTR::from("RX360");
    // SAFETY: plain COM calls on objects that live for this function, on a thread that shares none of them.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        let none = VARIANT::default();
        service.Connect(&none, &none, &none, &none)?;
        let folder = service.GetFolder(&BSTR::from("\\"))?;
        if folder.GetTask(&name).is_err() {
            return Ok(());
        }
        folder.DeleteTask(&name, 0)
    }
}

#[cfg(not(windows))]
pub fn start_with_windows(_: AtStart) -> Result<(), String> {
    Err("Only Windows can do this".into())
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
    // SAFETY: the struct states its own size, as the call requires.
    let name = unsafe {
        let mut m: MONITORINFOEXW = std::mem::zeroed();
        m.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(MonitorFromWindow(h.hwnd.get() as _, MONITOR_DEFAULTTONEAREST), (&raw mut m).cast()) == 0 {
            return None;
        }
        m.szDevice
    };
    gpu_where(|d| d.DeviceName == name)
}

/// The same for a screen by its name, or for the main one if there is none of that name.
#[cfg(windows)]
pub fn gpu_of_screen(name: &str) -> Option<(u32, u32)> {
    use windows_sys::Win32::Graphics::Gdi::DISPLAY_DEVICE_PRIMARY_DEVICE;
    let named = |n: &[u16]| String::from_utf16_lossy(n).trim_end_matches('\0') == name;
    gpu_where(|d| !name.is_empty() && named(&d.DeviceName)).or_else(|| gpu_where(|d| d.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE != 0))
}

#[cfg(windows)]
fn gpu_where(is: impl Fn(&windows_sys::Win32::Graphics::Gdi::DISPLAY_DEVICEW) -> bool) -> Option<(u32, u32)> {
    use windows_sys::Win32::Graphics::Gdi::{DISPLAY_DEVICEW, EnumDisplayDevicesW};
    for i in 0.. {
        // SAFETY: the struct states its own size, as the call requires.
        let d = unsafe {
            let mut d: DISPLAY_DEVICEW = std::mem::zeroed();
            d.cb = size_of::<DISPLAY_DEVICEW>() as u32;
            if EnumDisplayDevicesW(std::ptr::null(), i, &mut d, 0) == 0 {
                return None;
            }
            d
        };
        if is(&d) {
            return pci_ids(&String::from_utf16_lossy(&d.DeviceID));
        }
    }
    None
}

#[cfg(not(windows))]
pub fn screen_gpu(_: &winit::window::Window) -> Option<(u32, u32)> {
    None
}

#[cfg(not(windows))]
pub fn gpu_of_screen(_: &str) -> Option<(u32, u32)> {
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
    #[cfg(windows)]
    use super::{held, hold_program, is_held, let_go};

    /// Not a test of its own: the other program in the one below.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn something_that_counts() {
        let Some(file) = std::env::var_os("RX360_COUNT") else { return };
        for i in 0..400 {
            std::fs::write(&file, i.to_string()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    /// Needs Windows, or Wine.
    #[cfg(windows)]
    #[test]
    fn a_program_stands_still_and_goes_on() {
        let file = std::env::temp_dir().join(format!("rx360-count-{}", std::process::id()));
        let mut c = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["something_that_counts", "--ignored"])
            .env("RX360_COUNT", &file)
            .spawn()
            .unwrap();
        let wait = || std::thread::sleep(std::time::Duration::from_millis(400));
        let count = || (0..50).find_map(|_| std::fs::read_to_string(&file).ok()?.parse::<u32>().ok()).unwrap_or(0);
        (0..20).take_while(|_| count() == 0).for_each(|_| wait());
        // Twice, as by two windows. It is only stopped once, so once is enough to let it go on.
        hold_program(c.id(), 5);
        hold_program(c.id(), 6);
        wait();
        let at = count();
        wait();
        assert!(at > 0 && count() == at && is_held(c.id()));
        assert_eq!(held(), [5, 6]);
        let_go();
        wait();
        assert!(count() > at && !is_held(c.id()) && held().is_empty());
        // One that has ended while it stood still is not there any more.
        hold_program(c.id(), 5);
        c.kill().unwrap();
        c.wait().unwrap();
        assert!(held().is_empty());
        let_go();
        let _ = std::fs::remove_file(&file);
    }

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
}
