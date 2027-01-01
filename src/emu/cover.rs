//! Keeps everything an emulator shows out of sight, apart from the game itself.
//!
//! Most of its windows never open, because its settings and a look at the PC beforehand see to that. This is for what
//! is left: a message is hidden before it can be seen, and RX360 says what it means in its own words. Nothing in here
//! ever answers a question about a memory card with anything but "let it finish".

/// What a message of PCSX2 means for the one who plays.
#[derive(Clone, Debug, PartialEq)]
pub enum Say {
    /// Nobody has to know. It is closed, and the game goes on.
    Nothing,
    /// Whether to really close the game. Whoever closed it said so already.
    Sure,
    /// The game is saving. Closing it now could destroy all saved games, so it has to run on for a moment.
    Saving,
    /// The game can go on, but something is not as it should be.
    Tell { title: &'static str, text: String },
    /// There is nothing to go on with. `safer` if other settings may help.
    Stop { title: &'static str, text: String, safer: bool },
    /// Not one that RX360 knows.
    Else(String),
}

/// Put a message of PCSX2 2.6 into plain words. The text is what it wrote into its log, if it did.
pub fn explain(title: &str, text: &str) -> Say {
    let (t, x) = (title.to_lowercase(), text.to_lowercase());
    let has = |w: &[&str]| w.iter().any(|w| t.contains(w) || x.contains(w));
    let stop = |title, text: &str, safer| Say::Stop { title, text: text.into(), safer };
    if t.contains("memory card busy") {
        return Say::Saving;
    }
    if t == "confirm shutdown" {
        return Say::Sure;
    }
    if t.contains("confirm") {
        // Closing it means no, which is always safe.
        return Say::Nothing;
    }
    if has(&["audio stream", "ffmpeg", "achievements", "sdl3 migration", "automatic updater", "update error"]) {
        return Say::Nothing;
    }
    if has(&["memory card", "memcard"]) {
        let text = "The memory card for this game cannot be used. If you play on, nothing is saved. Is the drive full, or is its folder protected?";
        return Say::Tell { title: "Saved games are not available", text: text.into() };
    }
    if has(&["requires a playstation 2 bios", "load bios", "bios setup"]) {
        return stop("The BIOS does not work", "The file with the BIOS of your PS2 is gone, or is not complete. Choose it again under Settings.", false);
    }
    if has(&["hardware check failed"]) {
        return stop("This PC cannot play PS2 games", "Its processor is too old for PCSX2. Your other games are not affected.", false);
    }
    if has(&["visual c++ runtime"]) {
        return stop("Windows lacks a part", "PCSX2 needs a newer Microsoft Visual C++ Redistributable. It is free, and from Microsoft.", false);
    }
    if t == "gs" || has(&["renderer", "vulkan", "opengl", "d3d", "direct3d", "render window", "render device", "physical devices"]) {
        return stop("The picture could not be started", "The graphics card did not do what was asked of it. Other settings often help, and so does a newer driver.", true);
    }
    if has(&["vm memory", "shared memory", "data memory", "code memory", "fastmem", "page fault"]) {
        return stop("There is not enough memory", "Close other programs, and try again.", false);
    }
    if has(&["r5900 exception", "tlb miss"]) {
        return stop("The game stopped", "It came to a place where PCSX2 does not know what to do. Safer settings may help. What you saved is still there.", true);
    }
    if has(&["startup error", "requested filename", "does not exist", "failed to open", "cdvd", "disc"]) {
        return stop("The game could not be started", "Its file cannot be read. Is its drive connected, and is the copy complete?", false);
    }
    let said = text.trim();
    let said = if said.is_empty() { title.trim() } else { said };
    let short: String = said.lines().map(str::trim).filter(|l| !l.is_empty()).take(3).collect::<Vec<_>>().join(" ").chars().take(200).collect();
    Say::Else(short)
}

/// The messages in PCSX2's log, as their title and text, the oldest first.
pub fn messages(log: &str) -> Vec<(String, String)> {
    let mut all: Vec<(String, String)> = Vec::new();
    let mut open = false;
    for l in log.lines() {
        // A line begins with the time, such as "[    1.4800] ". The rest of a longer message does not have to.
        let timed = l.strip_prefix('[').and_then(|r| r.split_once("] ")).filter(|(n, _)| n.trim().parse::<f64>().is_ok());
        let rest = timed.map_or(l, |r| r.1);
        if let Some(i) = rest.find("ReportErrorAsync: ").or_else(|| rest.find("ReportInfoAsync: ")) {
            let m = rest[i..].split_once(": ").map_or("", |m| m.1);
            let (t, x) = m.split_once(": ").unwrap_or(("", m));
            all.push((t.trim().into(), x.trim().into()));
            open = true;
        } else if timed.is_some() {
            open = false;
        } else if let Some(m) = all.last_mut().filter(|_| open && !l.trim().is_empty()) {
            m.1 = format!("{}\n{}", m.1, l.trim());
        }
    }
    all
}

/// One of the emulator's windows.
#[derive(Clone, Debug, PartialEq)]
pub struct Win {
    pub id: isize,
    pub title: String,
    /// How much of its screen it takes, in a hundred.
    pub fills: u32,
}

/// The game's own window is the first that takes most of the screen. Everything else is hidden. Once there `was` one
/// that is gone, the game is ending, and the main window flashes up. Only a game that changes its window comes again.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn game(known: Option<isize>, was: bool, w: &Win) -> bool {
    known.map_or(w.fills >= 60 && (!was || asks(w)), |k| k == w.id)
}

/// Whether a hidden window wants an answer. Its main window does not: that only flashes up while it closes. RPCS3 writes
/// the speed of a game on the window of that.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn asks(w: &Win) -> bool {
    !w.title.is_empty() && !["PCSX2 v", "FPS: ", "RPCS3 "].iter().any(|t| w.title.starts_with(t)) && w.title != "PCSX2" && w.title != "RPCS3"
}

#[cfg(windows)]
pub use windows::{Alone, Veil, agree, dismiss, quiet_start, rpcs3_in_front, sound, title};
#[cfg(not(windows))]
pub use others::{Alone, Veil, agree, dismiss, quiet_start, rpcs3_in_front, sound, title};

/// Without windows there is nothing to hide.
#[cfg(not(windows))]
mod others {
    use super::Win;
    use std::sync::mpsc::{self, Receiver};

    pub struct Veil {
        pub asked: Receiver<Win>,
    }
    /// Nothing holds the program together here.
    pub struct Alone;
    impl Alone {
        pub fn with(_: &std::process::Child) -> Self {
            Self
        }
    }
    impl Veil {
        pub fn over(_: u32) -> Self {
            Self { asked: mpsc::channel().1 }
        }
        pub fn holding(pid: u32) -> Self {
            Self::over(pid)
        }
        pub fn release(&self) {}
        pub fn game(&self) -> Option<isize> {
            None
        }
        pub fn reveal(&self, _: isize) {}
        pub fn revealed(&self) -> bool {
            false
        }
    }
    pub fn dismiss(_: isize) {}
    pub fn rpcs3_in_front() -> bool {
        false
    }
    pub fn title(_: isize) -> String {
        String::new()
    }
    pub fn agree(_: isize) {}
    pub fn sound() -> bool {
        true
    }
    pub fn quiet_start<T>(start: impl FnOnce() -> T) -> T {
        start()
    }
}

#[cfg(windows)]
mod windows {
    use super::{Win, asks, game};
    use std::{
        cell::RefCell,
        sync::{
            Arc, Mutex,
            mpsc::{self, Receiver, Sender},
        },
        time::{Duration, Instant},
    };
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE, HWND, LPARAM, RECT},
        Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
        Media::Audio::waveOutGetNumDevs,
        System::{
            JobObjects::{AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOBOBJECT_BASIC_LIMIT_INFORMATION, JobObjectBasicLimitInformation, SetInformationJobObject},
            Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SEM_NOOPENFILEERRORBOX, SetErrorMode},
            Threading::GetCurrentThreadId,
        },
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
            Input::KeyboardAndMouse::VK_RETURN,
            WindowsAndMessaging::*,
        },
    };

    /// Whether Windows has anything to play sound with. Without it, PCSX2 has to be told beforehand.
    pub fn sound() -> bool {
        // SAFETY: takes nothing.
        unsafe { waveOutGetNumDevs() > 0 }
    }

    /// Whether RPCS3 has come to the front. With nothing in front, something is on its way there.
    pub fn rpcs3_in_front() -> bool {
        // SAFETY: no pointers involved.
        let w = unsafe { GetForegroundWindow() };
        w.is_null() || ["FPS: ", "RPCS3"].iter().any(|t| title(w as isize).starts_with(t))
    }

    /// What is written on a window.
    pub fn title(window: isize) -> String {
        let mut b = [0u16; 256];
        // SAFETY: the buffer is as long as is said. Windows checks the handle.
        let n = unsafe { GetWindowTextW(window as HWND, b.as_mut_ptr(), b.len() as i32) };
        String::from_utf16_lossy(&b[..n.max(0) as usize])
    }

    /// Start a program so that Windows shows no window of its own if it crashes. What it starts inherits this.
    pub fn quiet_start<T>(start: impl FnOnce() -> T) -> T {
        // SAFETY: takes and gives back a number. What was set before is put back.
        unsafe {
            let before = SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX);
            SetErrorMode(before | SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX);
            let r = start();
            SetErrorMode(before);
            r
        }
    }

    /// Keeps a program from starting others. RPCS3 shows what went wrong in a second RPCS3, and waits for that.
    pub struct Alone(HANDLE);

    impl Alone {
        pub fn with(child: &std::process::Child) -> Alone {
            // SAFETY: the struct is ours and its size is given with it. The handle of the program is open as long as
            // `child` is there. The job does not end the program when its handle is closed.
            unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                let mut l: JOBOBJECT_BASIC_LIMIT_INFORMATION = std::mem::zeroed();
                (l.LimitFlags, l.ActiveProcessLimit) = (JOB_OBJECT_LIMIT_ACTIVE_PROCESS, 1);
                let set = SetInformationJobObject(job, JobObjectBasicLimitInformation, &l as *const _ as *const _, size_of_val(&l) as u32);
                let ok = set != 0 && AssignProcessToJobObject(job, std::os::windows::io::AsRawHandle::as_raw_handle(child) as HANDLE) != 0;
                if !ok {
                    crate::note!(Warn, "emu", "the program may start others"; error = std::io::Error::last_os_error());
                }
                Alone(job)
            }
        }
    }

    impl Drop for Alone {
        fn drop(&mut self) {
            // SAFETY: nobody else has this handle.
            unsafe { CloseHandle(self.0) };
        }
    }

    /// Close a message as its X does. To PCSX2 that is OK if there is only that, and No if there is a choice.
    pub fn dismiss(window: isize) {
        // SAFETY: Windows checks the handle.
        unsafe { PostMessageW(window as HWND, WM_CLOSE, 0, 0) };
    }

    /// Choose what a message suggests, as the Enter key does.
    pub fn agree(window: isize) {
        // SAFETY: Windows checks the handle.
        unsafe {
            PostMessageW(window as HWND, WM_KEYDOWN, VK_RETURN as usize, 0x001C_0001);
            PostMessageW(window as HWND, WM_KEYUP, VK_RETURN as usize, 0xC01C_0001u32 as i32 as isize);
        }
    }

    #[derive(Default)]
    struct Now {
        game: Option<isize>,
        /// There was one before.
        was: bool,
        hidden: Vec<isize>,
        /// Those that were reported, and when. Windows uses the number of one that is gone again for the next.
        told: Vec<(isize, String, Instant)>,
        /// Those the user has to answer.
        open: Vec<isize>,
        /// The game itself is not to be seen yet either.
        hold: bool,
    }

    struct Hook {
        pid: u32,
        now: Arc<Mutex<Now>>,
        tell: Sender<Win>,
        since: Instant,
    }

    thread_local!(static HOOK: RefCell<Option<Hook>> = const { RefCell::new(None) });

    /// Hides the windows of one emulator for as long as it is kept.
    pub struct Veil {
        now: Arc<Mutex<Now>>,
        pub asked: Receiver<Win>,
        thread: u32,
        joined: Option<std::thread::JoinHandle<()>>,
    }

    /// A message that is still there after this long is reported again.
    const STILL: Duration = Duration::from_secs(2);

    /// If no game has shown up after this long, hiding things would only leave people in the dark.
    const PATIENCE: Duration = Duration::from_secs(90);

    impl Veil {
        pub fn over(pid: u32) -> Veil {
            Self::new(pid, false)
        }

        /// Hide the game's own window as well, until it is released.
        pub fn holding(pid: u32) -> Veil {
            Self::new(pid, true)
        }

        fn new(pid: u32, hold: bool) -> Veil {
            let now = Arc::new(Mutex::new(Now { hold, ..Default::default() }));
            let (tell, asked) = mpsc::channel();
            let (ready, wait) = mpsc::channel();
            let shared = now.clone();
            let joined = std::thread::spawn(move || {
                HOOK.set(Some(Hook { pid, now: shared, tell, since: Instant::now() }));
                // SAFETY: the callback has the signature that is asked for, and the hooks end with this thread. Windows
                // calls it on this thread, while it waits for messages below.
                unsafe {
                    let _ = ready.send(GetCurrentThreadId());
                    let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
                    let a = SetWinEventHook(EVENT_OBJECT_CREATE, EVENT_OBJECT_SHOW, std::ptr::null_mut(), Some(event), pid, 0, flags);
                    let b = SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_NAMECHANGE, std::ptr::null_mut(), Some(event), pid, 0, flags);
                    // Events can come late when the PC is busy, so it also looks for itself.
                    SetTimer(std::ptr::null_mut(), 0, 15, None);
                    let mut m: MSG = std::mem::zeroed();
                    while GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) > 0 {
                        if m.message == WM_TIMER {
                            EnumWindows(Some(each), 0);
                        }
                        DispatchMessageW(&m);
                    }
                    UnhookWinEvent(a);
                    UnhookWinEvent(b);
                }
            });
            Veil { now, asked, thread: wait.recv().unwrap_or(0), joined: Some(joined) }
        }

        pub fn game(&self) -> Option<isize> {
            // SAFETY: Windows checks the handle.
            self.now.lock().ok()?.game.filter(|w| unsafe { IsWindow(*w as HWND) } != 0)
        }
    }

    impl Veil {
        /// The game may be seen from now on.
        pub fn release(&self) {
            let Ok(mut now) = self.now.lock() else { return };
            if let Some(g) = now.game.filter(|_| std::mem::replace(&mut now.hold, false)) {
                // SAFETY: Windows checks the handle.
                unsafe { ShowWindow(g as HWND, SW_SHOW) };
            }
        }

        /// Let the user see this one.
        pub fn reveal(&self, window: isize) {
            let Ok(mut now) = self.now.lock() else { return };
            now.hidden.retain(|w| *w != window);
            now.open.push(window);
            show(window as HWND);
        }

        /// Whether one of those is still there.
        pub fn revealed(&self) -> bool {
            // SAFETY: Windows checks the handle.
            self.now.lock().is_ok_and(|n| n.open.iter().any(|w| unsafe { IsWindowVisible(*w as HWND) } != 0))
        }
    }

    impl Drop for Veil {
        fn drop(&mut self) {
            // SAFETY: a message to a thread that has ended is refused.
            unsafe { PostThreadMessageW(self.thread, WM_QUIT, 0, 0) };
            if let Some(j) = self.joined.take() {
                let _ = j.join();
            }
            // Never leave a window behind that nobody can see.
            self.release();
            for w in self.now.lock().map(|n| n.hidden.clone()).unwrap_or_default() {
                show(w as HWND);
            }
        }
    }

    unsafe extern "system" fn event(_: HWINEVENTHOOK, kind: u32, w: HWND, object: i32, child: i32, _: u32, _: u32) {
        if object == OBJID_WINDOW && child == 0 && !w.is_null() {
            look(w, kind == EVENT_OBJECT_CREATE);
        }
    }

    unsafe extern "system" fn each(w: HWND, _: LPARAM) -> i32 {
        look(w, false);
        1
    }

    fn look(w: HWND, new: bool) {
        HOOK.with_borrow(|h| {
            let Some(h) = h else { return };
            // SAFETY: a window that closes meanwhile makes these calls fail, and then nothing is done with it.
            unsafe {
                let mut pid = 0;
                GetWindowThreadProcessId(w, &mut pid);
                if pid != h.pid || GetAncestor(w, GA_ROOT) != w {
                    return;
                }
                let Ok(mut now) = h.now.lock() else { return };
                let id = w as isize;
                now.hidden.retain(|x| IsWindow(*x as HWND) != 0);
                now.told.retain(|x| IsWindow(x.0 as HWND) != 0 && !(new && x.0 == id));
                now.open.retain(|x| IsWindow(*x as HWND) != 0 && !(new && *x == id));
                if now.open.contains(&id) {
                    return;
                }
                if now.game.is_some_and(|g| IsWindow(g as HWND) == 0) {
                    now.game = None;
                }
                if now.game.is_none() && !now.was && h.since.elapsed() > PATIENCE {
                    for x in std::mem::take(&mut now.hidden) {
                        show(x as HWND);
                    }
                    return;
                }
                let seen = IsWindowVisible(w) != 0;
                // Once the game is there, a window is hidden before it is shown for the first time.
                if !seen && !(new && now.was) {
                    return;
                }
                let win = Win { id, title: title(id), fills: fills(w) };
                if game(now.game, now.was, &win) {
                    // It may have been small when it opened.
                    if let Some(i) = now.hidden.iter().position(|x| *x == id) {
                        now.hidden.remove(i);
                        show(w);
                    }
                    (now.game, now.was) = (Some(id), true);
                    if now.hold && seen {
                        ShowWindow(w, SW_HIDE);
                    }
                    return;
                }
                hide(w);
                if !now.hidden.contains(&id) {
                    now.hidden.push(id);
                }
                if seen && asks(&win) && !now.told.iter().any(|t| t.0 == id && t.1 == win.title && t.2.elapsed() < STILL) {
                    now.told.retain(|t| t.0 != id);
                    now.told.push((id, win.title.clone(), Instant::now()));
                    let _ = h.tell.send(win);
                }
            }
        });
    }

    fn fills(w: HWND) -> u32 {
        // SAFETY: both structs are ours, and the size is set where it is asked for.
        unsafe {
            let (mut r, mut m): (RECT, MONITORINFO) = (std::mem::zeroed(), std::mem::zeroed());
            m.cbSize = size_of::<MONITORINFO>() as u32;
            if GetWindowRect(w, &mut r) == 0 || GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut m) == 0 {
                return 0;
            }
            let s = m.rcMonitor;
            let wide = (r.right.min(s.right) - r.left.max(s.left)).max(0) as u64;
            let high = (r.bottom.min(s.bottom) - r.top.max(s.top)).max(0) as u64;
            (wide * high * 100 / (((s.right - s.left) as u64 * (s.bottom - s.top) as u64).max(1))) as u32
        }
    }

    /// Nothing of it is drawn, but for the emulator it is still there and can be closed.
    fn hide(w: HWND) {
        // SAFETY: Windows checks the handle.
        unsafe {
            let style = GetWindowLongPtrW(w, GWL_EXSTYLE);
            if style as u32 & WS_EX_LAYERED == 0 {
                SetWindowLongPtrW(w, GWL_EXSTYLE, style | WS_EX_LAYERED as isize);
            }
            let (mut alpha, mut flags) = (255, 0);
            if GetLayeredWindowAttributes(w, std::ptr::null_mut(), &mut alpha, &mut flags) == 0 || alpha != 0 || flags & LWA_ALPHA == 0 {
                SetLayeredWindowAttributes(w, 0, 0, LWA_ALPHA);
            }
        }
    }

    fn show(w: HWND) {
        // SAFETY: as above.
        unsafe { SetLayeredWindowAttributes(w, 0, 255, LWA_ALPHA) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_memory_card_that_is_being_written_to_is_left_alone() {
        assert_eq!(explain("WARNING: Memory Card Busy", ""), Say::Saving);
        assert_eq!(explain("WARNING: Memory Card Busy", "Your memory card is still saving data."), Say::Saving);
    }

    #[test]
    fn messages_are_put_into_plain_words() {
        let sound = "Failed to create or configure audio stream, falling back to null output. The error was:\nCould not initialize cubeb context";
        assert_eq!(explain("Error", sound), Say::Nothing);
        let stop = |t: &str, x: &str| match explain(t, x) {
            Say::Stop { title, safer, .. } => (title, safer),
            s => panic!("{t}: {s:?}"),
        };
        assert_eq!(stop("Startup Error", "PCSX2 requires a PlayStation 2 BIOS in order to run."), ("The BIOS does not work", false));
        assert_eq!(stop("Startup Error", "Requested filename 'D:\\x.iso' does not exist."), ("The game could not be started", false));
        assert_eq!(stop("GS", "Failed to create dummy texture"), ("The picture could not be started", true));
        assert_eq!(stop("Error", "Failed to create render device. This may be due to your GPU"), ("The picture could not be started", true));
        assert_eq!(stop("R5900 Exception", "TLB Miss, pc=0x1"), ("The game stopped", true));
        assert_eq!(stop("Hardware Check Failed", ""), ("This PC cannot play PS2 games", false));
        assert!(matches!(explain("Memory Card Creation Failed", "x"), Say::Tell { title: "Saved games are not available", .. }));
        assert_eq!(explain("Odd", "One\n\nTwo"), Say::Else("One Two".into()));
        assert_eq!(explain("Odd", ""), Say::Else("Odd".into()));
        assert_eq!((explain("Confirm Shutdown", ""), explain("Confirm Reset", "")), (Say::Sure, Say::Nothing));
    }

    #[test]
    fn what_it_says_is_read_from_its_log() {
        let log = "[    0.1] PCSX2 v2.6.3\n[    1.4801] ReportErrorAsync: Error: Failed to make sound. The error was:\nNo device: none\n\n[    1.5] Next\nnot this\n\
                   [    2.0] ReportInfoAsync: Hello\n";
        let m = messages(log);
        assert_eq!(m[0], ("Error".into(), "Failed to make sound. The error was:\nNo device: none".into()));
        assert_eq!(m[1], (String::new(), "Hello".into()));
        assert_eq!(m.len(), 2);
    }

    #[test]
    fn only_the_game_is_seen() {
        let w = |id, title: &str, fills| Win { id, title: title.into(), fills };
        assert!(game(None, false, &w(1, "PCSX2 v2.6.3", 100)));
        assert!(!game(None, false, &w(2, "Error", 12)));
        assert!(game(Some(1), true, &w(1, "God Game", 40)), "it stays the game, whatever its size");
        assert!(!game(Some(1), true, &w(3, "PCSX2 v2.6.3", 100)) && !game(None, true, &w(3, "PCSX2 v2.6.3", 100)), "its main window while it closes");
        assert!(game(None, true, &w(4, "God Game", 100)), "a game that changed its window");
        assert!(!asks(&w(5, "FPS: 30.00 | Vulkan | 0.0.44 | Iron Tide [BLUS30443]", 20)) && asks(&w(6, "RPCS3: Fatal Error", 20)));
        assert!(asks(&w(2, "Error", 12)) && !asks(&w(3, "PCSX2 v2.6.3", 100)) && !asks(&w(4, "", 1)));
    }
}
