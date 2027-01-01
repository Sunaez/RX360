//! What is open: the games and apps the windows on this PC belong to, the one used last first.
use crate::{
    library::{Game, Source},
    play::Open,
    ps2::menu::is_ps2,
    ps3::menu::is_ps3,
    xbox::menu::is_xbox,
};

/// An open window.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub window: isize,
    /// The program's full path. Empty if Windows does not say, as with some protected games.
    pub program: String,
    pub title: String,
    /// It covers a whole screen, or did when it was last in front.
    pub fills: bool,
    /// When its program was started, in Unix seconds.
    pub born: u64,
    /// What Windows calls the app, if it is from the Microsoft Store.
    pub app: String,
}

/// Something started from here, and when.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Launch {
    pub title: String,
    pub at: u64,
    pub target: String,
    pub app: bool,
    /// The windows that were there already.
    pub before: Vec<isize>,
    /// For a website in a window of its own, the browser it is in. For an Xbox 360 game, the Xenia.
    pub browser: String,
    /// The window that turned out to be it.
    pub window: Option<isize>,
}

/// What the PC looks like at one moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Now {
    pub windows: Vec<Seen>,
    /// The game Steam says is running, or 0.
    pub steam: u32,
    /// The window that has the keyboard, if it is of another program, rather than of this one or the desktop.
    pub front: Option<isize>,
}

/// A game may take this long to show its window, with an update or a launcher of its own first.
const STARTING: u64 = 300;

const BROWSERS: &[&str] = &["chrome", "msedge", "firefox", "brave", "opera", "vivaldi", "arc", "zen", "librewolf", "waterfox", "chromium", "iexplore"];

/// Whether this is the name of a browser, such as Google Chrome.
pub fn is_browser(name: &str) -> bool {
    name.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| w == "edge" || BROWSERS.contains(&w))
}

/// What the windows of browsers are called, which is the page they show.
pub fn titles(windows: &[Seen]) -> Vec<(isize, String)> {
    windows.iter().filter(|w| !w.title.is_empty() && BROWSERS.contains(&stem(&w.program).as_str())).map(|w| (w.window, w.title.clone())).collect()
}

/// Programs that can fill the screen, or start together with a game, without being one.
const NOT_GAMES: &[&str] = &[
    // Films and music
    "vlc", "mpc-hc", "mpc-hc64", "mpc-be", "mpc-be64", "mpv", "potplayermini", "potplayermini64", "wmplayer", "microsoft.media.player", "kodi", "plex",
    "plex htpc", "stremio", "stremio-shell-ng", "jellyfinmediaplayer", "spotify", "liner", "applemusic", "vacuumtube", "video.ui", "microsoft.photos", "photos",
    // Stores and launchers
    "steam", "steamwebhelper", "gameoverlayui", "gameoverlayui64", "epicgameslauncher", "epicwebhelper", "eadesktop", "ealauncher", "origin", "upc",
    "ubisoftconnect", "uplaywebcore", "galaxyclient", "battle.net", "riotclientservices", "riotclientux", "riotclientuxrender", "playnite.desktopapp",
    "playnite.fullscreenapp", "heroic", "xboxpcapp", "gamebar", "gamebarftserver",
    // Work, chat and the desktop
    "explorer", "searchhost", "searchapp", "startmenuexperiencehost", "shellexperiencehost", "textinputhost", "lockapp", "taskmgr", "systemsettings",
    "snippingtool", "discord", "slack", "teams", "ms-teams", "zoom", "whatsapp", "telegram", "obs64", "obs32", "code", "devenv", "powerpnt", "winword",
    "excel", "acrobat", "mstsc", "nvidia app", "nvidia share", "nvidia overlay", "wallpaper32", "wallpaper64", "ui32", "rainmeter", "lively", "rx360",
];

/// Those of them that may have something to say before a game starts.
const STORES: &[&str] = &[
    "steam", "steamwebhelper", "epicgameslauncher", "eadesktop", "ealauncher", "origin", "upc", "ubisoftconnect", "uplaywebcore", "galaxyclient", "battle.net",
    "riotclientservices", "riotclientux", "riotclientuxrender",
];

/// Whether a running program is this game. Those from stores go by their folder; others by the program
/// itself, or its folder unless that is one many programs share.
pub(crate) fn belongs(program: &str, place: &str, folder: bool) -> bool {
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

fn not_a_game(name: &str) -> bool {
    NOT_GAMES.contains(&name) || BROWSERS.contains(&name)
}

fn stem(program: &str) -> String {
    let name = program.rsplit(['\\', '/']).next().unwrap_or_default().to_lowercase();
    name.strip_suffix(".exe").map_or(name.clone(), String::from)
}

/// The name of the game a window belongs to. `all` is every open window.
fn game_of(w: &Seen, all: &[Seen], games: &[Game], launches: &[Launch]) -> Option<String> {
    let place = |g: &Game| g.place.as_ref().map(|p| p.to_string_lossy().into_owned());
    // Added by the user as a game, so it is one.
    if let Some(g) = games.iter().find(|g| !g.source.by_folder() && place(g).is_some_and(|p| p.eq_ignore_ascii_case(&w.program))) {
        return Some(g.title.clone());
    }
    let program = stem(&w.program);
    if not_a_game(&program) {
        return None;
    }
    // An Xbox 360, PS2 or PS3 game is a file that another program plays. Programs in the same folder are not it.
    let mine = |w: &Seen, g: &Game| !w.program.is_empty() && !g.source.emulated() && place(g).is_some_and(|p| belongs(&w.program, &p, g.source.by_folder()));
    if let Some(g) = games.iter().find(|g| mine(w, g)) {
        return Some(g.title.clone());
    }
    // The first program to appear after a game was started is that game, unless its own window is there.
    let odd = |w: &Seen| !not_a_game(&stem(&w.program)) && !w.program.to_lowercase().contains(r"\windows\") && !games.iter().any(|g| mine(w, g));
    for l in launches.iter().rev().filter(|l| !l.app && !is_xbox(&l.target) && !is_ps2(&l.target) && !is_ps3(&l.target)) {
        let found = games.iter().filter(|g| g.title == l.title).any(|g| all.iter().any(|w| mine(w, g)));
        let new = |w: &&Seen| odd(w) && (l.at..l.at + STARTING).contains(&w.born);
        if !found && all.iter().filter(new).min_by_key(|w| w.born).is_some_and(|f| f.window == w.window) {
            return Some(l.title.clone());
        }
    }
    // Hardly anything but a game takes the whole screen.
    w.fills.then(|| if w.title.is_empty() { program } else { w.title.clone() })
}

/// The game to go back to: the first one, with the windows in the order they were last in front.
#[cfg(test)]
fn last_game(windows: &[Seen], games: &[Game], launches: &[Launch]) -> Option<(isize, String)> {
    windows.iter().find_map(|w| Some((w.window, game_of(w, windows, games, launches)?)))
}

/// Whether a window is this app's.
fn is_app(w: &Seen, a: &Game) -> bool {
    let program = stem(&w.program);
    if a.target == crate::state::YOUTUBE {
        return program == "vacuumtube";
    }
    if let Some(id) = a.target.strip_prefix(r"shell:AppsFolder\").filter(|_| !w.app.is_empty()) {
        return id.eq_ignore_ascii_case(&w.app);
    }
    // The shell is always there, and so is what draws the frames of Store apps.
    if program.is_empty() || ["explorer", "applicationframehost"].contains(&program.as_str()) || a.source == Source::Web && a.place.is_none() {
        return false;
    }
    let same = a.place.as_ref().is_some_and(|p| p.to_string_lossy().eq_ignore_ascii_case(&w.program));
    // Some shortcuts lead to a small program that starts the real one, such as Discord's.
    same || a.source == Source::Desktop && a.title.to_lowercase().replace(' ', "") == program.replace(' ', "")
}

/// Every game and app that is open, with its windows. `windows` has the one used last first.
pub fn running(windows: &[Seen], games: &[Game], apps: &[Game], launches: &mut [Launch], steam: u32) -> Vec<Open> {
    for i in 0..launches.len() {
        let l = &launches[i];
        if !l.app || l.window.is_some() {
            continue;
        }
        let mine = |w: &&Seen| {
            let new = !l.before.contains(&w.window) && !launches.iter().any(|m| m.window == Some(w.window));
            let started = w.born >= l.at && !not_a_game(&stem(&w.program)) && !apps.iter().any(|a| is_app(w, a));
            new && if l.browser.is_empty() { started } else { l.browser.eq_ignore_ascii_case(&w.program) }
        };
        launches[i].window = windows.iter().find(mine).map(|w| w.window);
    }
    let on_steam = |id: u32| games.iter().find(|g| g.target.strip_prefix("steam://rungameid/").is_some_and(|t| t == id.to_string()));
    let mut out: Vec<Open> = vec![];
    for w in windows {
        let player = |l: &&Launch| {
            let name = if is_xbox(&l.target) { "xenia" } else if is_ps2(&l.target) { "pcsx2" } else if is_ps3(&l.target) { "rpcs3" } else { return false };
            stem(&w.program).starts_with(name) || !w.program.is_empty() && l.browser.eq_ignore_ascii_case(&w.program)
        };
        let found = if let Some(l) = launches.iter().rev().find(|l| l.window == Some(w.window)) {
            Some((l.title.clone(), Some(l.target.clone()), true))
        } else if let Some(l) = launches.iter().rev().find(player) {
            // By its target: a game of the same name may be on Steam as well.
            Some((l.title.clone(), Some(l.target.clone()), false))
        } else if let Some(title) = game_of(w, windows, games, launches) {
            // A window that says nothing about itself is most likely what Steam says is running.
            let game = games.iter().find(|g| g.title == title && !g.source.emulated()).or_else(|| on_steam(steam));
            Some(game.map_or((title, None, false), |g| (g.title.clone(), Some(g.target.clone()), false)))
        } else {
            apps.iter().find(|a| is_app(w, a)).map(|a| (a.title.clone(), Some(a.target.clone()), true))
        };
        let Some((title, target, app)) = found else { continue };
        match out.iter_mut().find(|o| o.title == title && o.target == target) {
            Some(o) => o.windows.push(w.window),
            None => {
                let shared = ["applicationframehost", "explorer"].iter().chain(BROWSERS).any(|b| *b == stem(&w.program));
                out.push(Open { title, target, app, shared, windows: vec![w.window] });
            }
        }
    }
    // Steam knows of a game before it has a window, and until it has really ended.
    if let Some(g) = on_steam(steam)
        && !out.iter().any(|o| o.target.as_ref() == Some(&g.target))
    {
        out.push(Open { title: g.title.clone(), target: Some(g.target.clone()), app: false, shared: false, windows: vec![] });
    }
    out
}

/// A window of a game shop that came up after a game was started, perhaps with a question.
pub fn asking(windows: &[Seen], l: &Launch) -> Option<isize> {
    // Its main window is no question.
    let new = |w: &&Seen| !l.before.contains(&w.window) && STORES.contains(&stem(&w.program).as_str()) && !w.title.is_empty() && w.title != "Steam";
    windows.iter().find(new).map(|w| w.window)
}

#[cfg(windows)]
pub use watch::{now, open, start};

/// The rest only makes sense on Windows.
#[cfg(not(windows))]
pub fn start(_: std::sync::Arc<std::sync::atomic::AtomicBool>, _: impl Fn(Now) -> bool + Send + 'static) {}
#[cfg(not(windows))]
pub fn open() -> Vec<Seen> {
    vec![]
}
#[cfg(not(windows))]
pub fn now() -> Now {
    Now::default()
}

#[cfg(windows)]
mod watch {
    use super::{Now, Seen};
    use std::{
        sync::{
            Arc, Mutex,
            atomic::{AtomicBool, Ordering},
        },
        time::Duration,
    };
    use windows_sys::Win32::{
        Foundation::{CloseHandle, FILETIME, HWND, LPARAM, RECT},
        Graphics::{
            Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
            Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect},
        },
        Storage::Packaging::Appx::GetApplicationUserModelId,
        System::Threading::{GetCurrentProcessId, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
        UI::WindowsAndMessaging::*,
    };

    #[derive(Clone, Copy)]
    struct Past {
        window: isize,
        pid: u32,
        filled: bool,
    }

    /// Windows that have been in front since this program started, the latest first.
    static PAST: Mutex<Vec<Past>> = Mutex::new(vec![]);

    /// Keep note of which windows are used, and tell when that changes. While something is being
    /// started or closed, `busy` is set, and it tells several times a second.
    pub fn start(busy: Arc<AtomicBool>, send: impl Fn(Now) -> bool + Send + 'static) {
        std::thread::spawn(move || {
            let (mut last, mut told, mut turn) = (0, Now::default(), 0u32);
            loop {
                turn += 1;
                let hurry = busy.load(Ordering::Relaxed);
                if turn.is_multiple_of(if hurry { 4 } else { 10 }) {
                    let now = now();
                    if hurry || now != told {
                        told = now.clone();
                        if !send(now) {
                            return;
                        }
                    }
                }
                // Windows can put one in front for a moment on the way to another. That does not count.
                // SAFETY: no pointers involved.
                let w = unsafe { GetForegroundWindow() } as isize;
                if w == last {
                    note();
                }
                last = w;
                std::thread::sleep(Duration::from_millis(150));
            }
        });
    }

    pub fn now() -> Now {
        // SAFETY: no pointers but our own.
        let front = unsafe {
            let (w, mut pid) = (GetForegroundWindow(), 0);
            GetWindowThreadProcessId(w, &mut pid);
            main_window(w).filter(|_| pid != 0 && pid != GetCurrentProcessId()).map(|m| m.0 as isize)
        };
        // Steam writes this down itself, for whoever wants to know.
        let steam = windows_registry::CURRENT_USER.open(r"Software\Valve\Steam").and_then(|k| k.get_u32("RunningAppID")).unwrap_or(0);
        Now { windows: open(), steam, front }
    }

    /// The name Windows has for an app from the Store. Its window may belong to a program that only
    /// draws the frame, with the app itself inside.
    fn store_app(w: HWND, pid: u32, program: &str) -> String {
        let id = |pid: u32| {
            let (mut b, mut n) = ([0u16; 256], 256);
            // SAFETY: the buffer's length is given, and the handle is closed.
            unsafe {
                let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                if p.is_null() {
                    return String::new();
                }
                let r = GetApplicationUserModelId(p, &mut n, b.as_mut_ptr());
                CloseHandle(p);
                if r == 0 { String::from_utf16_lossy(b[..n as usize].split(|c| *c == 0).next().unwrap_or(&[])) } else { String::new() }
            }
        };
        let program = program.to_lowercase();
        if !program.ends_with(r"\applicationframehost.exe") {
            // Only what came from the Store, or from the Xbox app, has such a name.
            let packaged = [r"\windowsapps\", r"\systemapps\", r"\immersivecontrolpanel\", r"\xboxgames\", r"\content\"].iter().any(|d| program.contains(d));
            return if packaged { id(pid) } else { String::new() };
        }
        let class: Vec<u16> = "Windows.UI.Core.CoreWindow\0".encode_utf16().collect();
        let mut inner = 0;
        // SAFETY: the name is NUL-terminated, and Windows checks the handles.
        unsafe {
            let c = FindWindowExW(w, std::ptr::null_mut(), class.as_ptr(), std::ptr::null());
            GetWindowThreadProcessId(c, &mut inner);
        }
        if inner == 0 { String::new() } else { id(inner) }
    }

    fn note() {
        // SAFETY: Windows checks the handle.
        let w = unsafe { GetForegroundWindow() };
        let Some((w, pid)) = main_window(w) else { return };
        let mut past = PAST.lock().unwrap();
        let old = past.iter().position(|p| p.window == w as isize && p.pid == pid).map(|i| past.remove(i));
        // A minimised window can still have the keyboard; what matters is how it was before.
        // SAFETY: Windows checks the handle.
        let filled = if unsafe { IsIconic(w) } != 0 { old.map_or_else(|| fills_when_restored(w), |o| o.filled) } else { fills(w) };
        past.insert(0, Past { window: w as isize, pid, filled });
        past.truncate(40);
    }

    /// The window a person would name, and its process. Nothing for our own, the desktop and menus.
    fn main_window(w: HWND) -> Option<(HWND, u32)> {
        // SAFETY: Windows checks the handles; the buffers are ours, with their length given.
        unsafe {
            if w.is_null() {
                return None;
            }
            let top = GetAncestor(w, GA_ROOTOWNER);
            let w = if !top.is_null() && IsWindowVisible(top) != 0 { top } else { w };
            let mut pid = 0;
            GetWindowThreadProcessId(w, &mut pid);
            let mut b = [0u16; 64];
            let n = GetClassNameW(w, b.as_mut_ptr(), b.len() as i32).max(0) as usize;
            const SHELL: [&str; 9] = [
                "Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "ForegroundStaging", "MultitaskingViewFrame", "XamlExplorerHostIslandWindow",
                "Windows.UI.Core.CoreWindow", "TaskSwitcherWnd",
            ];
            let shell = SHELL.contains(&String::from_utf16_lossy(&b[..n]).as_str());
            (pid != 0 && pid != GetCurrentProcessId() && !shell).then_some((w, pid))
        }
    }

    fn covers_screen(r: &RECT) -> bool {
        // SAFETY: the struct states its size.
        let s = unsafe {
            let mut m: MONITORINFO = std::mem::zeroed();
            m.cbSize = size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(MonitorFromRect(r, MONITOR_DEFAULTTONEAREST), &mut m) == 0 {
                return false;
            }
            m.rcMonitor
        };
        r.left <= s.left && r.top <= s.top && r.right >= s.right && r.bottom >= s.bottom
    }

    /// An ordinary window with a title bar, made as large as it goes, is not a game's full screen.
    fn maximised(w: HWND) -> bool {
        // SAFETY: Windows checks the handle.
        unsafe { IsZoomed(w) != 0 && GetWindowLongPtrW(w, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION }
    }

    fn fills(w: HWND) -> bool {
        // SAFETY: fills a plain struct.
        let r = unsafe {
            let mut r = std::mem::zeroed();
            if IsIconic(w) != 0 || GetWindowRect(w, &mut r) == 0 {
                return false;
            }
            r
        };
        covers_screen(&r) && !maximised(w)
    }

    fn fills_when_restored(w: HWND) -> bool {
        // SAFETY: the struct states its size.
        let p = unsafe {
            let mut p: WINDOWPLACEMENT = std::mem::zeroed();
            p.length = size_of::<WINDOWPLACEMENT>() as u32;
            if GetWindowPlacement(w, &mut p) == 0 {
                return false;
            }
            p
        };
        covers_screen(&p.rcNormalPosition) && !maximised(w)
    }

    /// `filled` is whether it did when it was last in front, if that is known.
    fn describe(w: HWND, pid: u32, filled: Option<bool>) -> Seen {
        let (mut name, mut n, mut title, mut born) = ([0u16; 1024], 1024, [0u16; 256], 0);
        // SAFETY: every buffer and handle is ours, with the lengths given.
        unsafe {
            let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if p.is_null() || QueryFullProcessImageNameW(p, 0, name.as_mut_ptr(), &mut n) == 0 {
                n = 0;
            }
            if !p.is_null() {
                let mut t: [FILETIME; 4] = std::mem::zeroed();
                let [a, b, c, d] = &mut t;
                if GetProcessTimes(p, a, b, c, d) != 0 {
                    // Tenths of microseconds since 1601.
                    born = (((a.dwHighDateTime as u64) << 32 | a.dwLowDateTime as u64) / 10_000_000).saturating_sub(11_644_473_600);
                }
                CloseHandle(p);
            }
            let k = GetWindowTextW(w, title.as_mut_ptr(), title.len() as i32).max(0) as usize;
            let program = String::from_utf16_lossy(&name[..n as usize]);
            Seen {
                window: w as isize,
                app: store_app(w, pid, &program),
                program,
                title: String::from_utf16_lossy(&title[..k]).trim().into(),
                fills: fills(w) || filled.unwrap_or_else(|| IsIconic(w) != 0 && fills_when_restored(w)),
                born,
            }
        }
    }

    /// Every open window, in the order they were last in front.
    pub fn open() -> Vec<Seen> {
        note();
        unsafe extern "system" fn add(w: HWND, to: LPARAM) -> i32 {
            // SAFETY: `to` is the list below, which outlives the enumeration.
            unsafe { (*(to as *mut Vec<HWND>)).push(w) };
            1
        }
        let past = PAST.lock().unwrap().clone();
        let alive = |p: &&Past| {
            let mut pid = 0;
            // SAFETY: Windows checks the handle.
            unsafe { IsWindowVisible(p.window as _) != 0 && GetWindowThreadProcessId(p.window as _, &mut pid) != 0 && pid == p.pid }
        };
        let mut out: Vec<Seen> = past.iter().filter(alive).map(|p| describe(p.window as _, p.pid, Some(p.filled))).collect();
        // Those from before this program started: front to back, and minimised ones after the rest.
        let mut all: Vec<HWND> = vec![];
        // SAFETY: as above.
        unsafe {
            EnumWindows(Some(add), &raw mut all as LPARAM);
            all.sort_by_key(|&w| IsIconic(w) != 0);
            for w in all {
                let small = GetWindowLongPtrW(w, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0;
                if IsWindowVisible(w) == 0 || small || !GetWindow(w, GW_OWNER).is_null() || out.iter().any(|s| s.window == w as isize) {
                    continue;
                }
                let (mut r, mut cloaked): (RECT, u32) = (std::mem::zeroed(), 0);
                GetWindowRect(w, &mut r);
                DwmGetWindowAttribute(w, DWMWA_CLOAKED as u32, (&raw mut cloaked).cast(), 4);
                if cloaked != 0 || IsIconic(w) == 0 && (r.right - r.left < 200 || r.bottom - r.top < 150) {
                    continue;
                }
                if let Some((m, pid)) = main_window(w).filter(|m| m.0 == w) {
                    out.push(describe(m, pid, None));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(title: &str, place: &str, source: Source) -> Game {
        Game { title: title.into(), target: title.into(), place: (!place.is_empty()).then(|| place.into()), source, ..Default::default() }
    }
    fn library() -> Vec<Game> {
        vec![
            game("Portal 2", r"D:\Steam\steamapps\common\Portal 2", Source::Steam),
            game("Hades", r"D:\Steam\steamapps\common\Hades", Source::Steam),
            game("Wallpaper Engine", r"D:\Steam\steamapps\common\wallpaper_engine", Source::Steam),
            game("Doom", r"C:\Games\Doom\doom.exe", Source::Own),
            game("Fortnite", "", Source::Own),
        ]
    }
    fn win(window: isize, program: &str) -> Seen {
        Seen { window, program: program.into(), title: format!("window {window}"), ..Default::default() }
    }
    const PORTAL: &str = r"d:\steam\steamapps\common\portal 2\portal2.exe";
    const HADES: &str = r"D:\Steam\steamapps\common\Hades\x64\Hades.exe";
    const CHROME: &str = r"C:\Program Files\Google\Chrome\Application\chrome.exe";

    #[test]
    fn knows_a_games_window_by_its_program() {
        let steam = r"D:\Steam\steamapps\common\Portal 2";
        assert!(belongs(r"d:\steam\steamapps\common\portal 2\bin\portal2.exe", steam, true));
        assert!(!belongs(r"D:\Steam\steamapps\common\Portal 2 Demo\p.exe", steam, true));
        assert!(belongs(r"C:\Games\Foo\bin\game.exe", r"C:/Games/Foo/start.exe", false), "a launcher in the same folder");
        assert!(!belongs(r"C:\Windows\System32\cmd.exe", r"C:\Windows\System32\notepad.exe", false));
        assert!(!belongs(r"C:\Users\me\Downloads\other.exe", r"C:\Users\me\Downloads\game.exe", false));
        assert!(!belongs(r"C:\Other\x.exe", r"C:\game.exe", false));
    }

    #[test]
    fn goes_back_to_the_game_used_last() {
        let to = |w: &[Seen]| last_game(w, &library(), &[]);
        assert_eq!(to(&[win(1, HADES), win(2, PORTAL)]), Some((1, "Hades".into())));
        assert_eq!(to(&[win(2, PORTAL), win(1, HADES)]), Some((2, "Portal 2".into())));
        // Alt+Tab to other programs, one of them on the whole screen.
        let film = Seen { fills: true, ..win(3, CHROME) };
        assert_eq!(to(&[film.clone(), win(4, r"C:\Windows\notepad.exe"), win(2, PORTAL), win(1, HADES)]), Some((2, "Portal 2".into())));
        assert_eq!(to(&[film, win(4, r"C:\Windows\notepad.exe")]), None);
        // It comes from Steam and never closes, but it is no game.
        assert_eq!(to(&[win(5, r"D:\Steam\steamapps\common\wallpaper_engine\wallpaper64.exe"), win(1, HADES)]), Some((1, "Hades".into())));
    }

    #[test]
    fn a_game_from_anywhere_counts_when_it_fills_the_screen() {
        let to = |w: &[Seen]| last_game(w, &library(), &[]);
        let other = Seen { fills: true, title: "Minecraft".into(), ..win(1, r"C:\Java\javaw.exe") };
        assert_eq!(to(&[win(9, r"C:\x\notes.exe"), other, win(2, PORTAL)]), Some((1, "Minecraft".into())));
        // Protected games may not even say what they are.
        assert_eq!(to(&[Seen { fills: true, title: "Secret".into(), ..win(1, "") }]), Some((1, "Secret".into())));
        assert_eq!(to(&[win(1, "")]), None);
    }

    #[test]
    fn a_game_started_from_here_is_known_by_when_its_window_came() {
        let at = |born, w| Seen { born, ..w };
        let launch = [Launch { title: "Fortnite".into(), at: 1000, ..Default::default() }];
        let all = [at(1200, win(1, r"C:\Notes\notes.exe")), at(1060, win(2, r"C:\Epic\Fortnite.exe")), at(1001, win(3, r"C:\Epic\EpicGamesLauncher.exe")), at(20, win(4, r"C:\Old\old.exe"))];
        assert_eq!(last_game(&all, &library(), &launch), Some((2, "Fortnite".into())), "in a window, with something newer in front of it");
        assert_eq!(last_game(&all[2..], &library(), &launch), None);
        // Known by its folder, so nothing else is taken for it.
        let launch = [Launch { title: "Doom".into(), at: 1000, ..Default::default() }];
        let all = [at(1005, win(1, r"C:\Notes\notes.exe")), at(1010, win(2, r"C:\Games\Doom\bin\d.exe"))];
        assert_eq!(last_game(&all, &library(), &launch), Some((2, "Doom".into())));
    }

    fn app(title: &str, target: &str, place: &str) -> Game {
        Game { source: Source::Desktop, target: target.into(), ..game(title, place, Source::Desktop) }
    }

    #[test]
    fn knows_which_games_and_apps_are_open() {
        let apps = [
            app("Paint", r"shell:AppsFolder\Paint", r"C:\Windows\mspaint.exe"),
            app("Netflix", r"shell:AppsFolder\Netflix_1!App", ""),
            app("Discord", r"shell:AppsFolder\com.squirrel.Discord", r"C:\Discord\Update.exe"),
            app("Chrome", r"shell:AppsFolder\Chrome", CHROME),
        ];
        let store = Seen { app: "Netflix_1!App".into(), ..win(3, r"C:\Windows\System32\ApplicationFrameHost.exe") };
        let all = [win(1, PORTAL), win(2, r"c:\windows\MSPAINT.exe"), store, win(4, r"C:\Discord\app-1.2\Discord.exe"), win(5, PORTAL), win(6, r"C:\x\notes.exe")];
        let v = running(&all, &library(), &apps, &mut [], 0);
        let names: Vec<(&str, bool, usize)> = v.iter().map(|o| (o.title.as_str(), o.app, o.windows.len())).collect();
        assert_eq!(names, [("Portal 2", false, 2), ("Paint", true, 1), ("Netflix", true, 1), ("Discord", true, 1)]);
        assert_eq!(v[0].target.as_deref(), Some("Portal 2"));
    }

    #[test]
    fn an_xbox_game_is_what_xenia_was_started_with() {
        const XENIA: &str = r"C:\Users\a\AppData\Roaming\RX360\xenia\builds\9f27f98\xenia_canary.exe";
        let halo = |target: &str, source| Game { target: target.into(), ..game("Halo 3", r"C:\Games\Halo 3.iso", source) };
        let mut games = vec![halo("steam://rungameid/1064273", Source::Steam), halo("xenia:4D5307E6", Source::Xbox)];
        games[0].place = Some(r"C:\Steam\Halo".into());
        let mut l = [
            Launch { title: "Portal 2".into(), target: "steam://rungameid/620".into(), at: 50, ..Default::default() },
            Launch { title: "Halo 3".into(), target: "xenia:4D5307E6".into(), at: 100, browser: XENIA.to_lowercase(), ..Default::default() },
        ];
        let of = |w: Seen, l: &mut [Launch]| running(&[Seen { born: 101, fills: true, ..w }], &games, &[], l, 0).pop().map(|o| (o.target, o.app));
        assert_eq!(of(win(1, XENIA), &mut l), Some((Some("xenia:4D5307E6".into()), false)), "not the one on Steam with the same name");
        assert_eq!(of(win(1, r"C:\Steam\Halo\h.exe"), &mut l), Some((Some("steam://rungameid/1064273".into()), false)));
        assert_eq!(of(win(1, r"C:\Games\other.exe"), &mut l[1..]), Some((None, false)), "a program beside the file is something else");
        assert_eq!(of(win(1, XENIA), &mut l[..0]), Some((None, false)), "nor is a Xenia that was not started from here");
        // The user's own can have any name.
        l[1].browser = r"D:\Emulators\x360.exe".into();
        assert_eq!(of(win(1, r"D:\Emulators\X360.exe"), &mut l), Some((Some("xenia:4D5307E6".into()), false)));
    }

    #[test]
    fn a_website_is_the_new_window_of_the_browser() {
        let apps = [app("Chrome", "Chrome", CHROME)];
        let mut l = [Launch { title: "Netflix".into(), target: "https://netflix.com".into(), at: 100, app: true, before: vec![1], browser: CHROME.to_lowercase(), window: None }];
        let was = [win(1, CHROME)];
        assert_eq!(running(&was, &[], &apps, &mut l, 0)[0].title, "Chrome", "it was there before");
        let v = running(&[win(2, CHROME), win(1, CHROME)], &[], &apps, &mut l, 0);
        assert_eq!(v.iter().map(|o| (o.title.as_str(), o.windows.clone())).collect::<Vec<_>>(), [("Netflix", vec![2]), ("Chrome", vec![1])], "closing one leaves the other alone");
        let v = running(&[win(3, CHROME), win(1, CHROME)], &[], &apps, &mut l, 0);
        assert_eq!(v.len(), 1, "a window opened later is not it");
    }

    #[test]
    fn steam_knows_more_than_the_windows_say() {
        let mut g = library();
        g[1].target = "steam://rungameid/42".into();
        let v = running(&[], &g, &[], &mut [], 42);
        assert_eq!((v[0].title.as_str(), v[0].windows.len()), ("Hades", 0), "it has no window yet");
        let secret = Seen { fills: true, title: "??".into(), ..win(7, "") };
        let v = running(&[secret], &g, &[], &mut [], 42);
        assert_eq!((v.len(), v[0].title.as_str(), v[0].windows.clone()), (1, "Hades", vec![7]));
        assert!(running(&[], &g, &[], &mut [], 0).is_empty());
    }

    #[test]
    fn a_question_from_steam_is_not_missed() {
        let l = Launch { before: vec![1], ..Default::default() };
        let steam = |w, title: &str| Seen { title: title.into(), ..win(w, r"D:\Steam\bin\steamwebhelper.exe") };
        assert_eq!(asking(&[steam(1, "Friends"), steam(2, "Steam"), win(4, CHROME)], &l), None);
        assert_eq!(asking(&[steam(2, "Steam"), steam(3, "Cloud conflict")], &l), Some(3));
    }

    #[test]
    fn a_browser_added_as_a_game_is_one() {
        let games = [game("Web Game", CHROME, Source::Own)];
        assert_eq!(last_game(&[win(1, CHROME)], &games, &[]), Some((1, "Web Game".into())));
    }
}
