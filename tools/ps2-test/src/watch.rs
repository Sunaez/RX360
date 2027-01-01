//! Getting PCSX2, starting it, and writing down every window it shows.

use crate::{read, settings};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, FILETIME, HWND, INVALID_HANDLE_VALUE, LPARAM, RECT},
    System::{
        Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS},
        Threading::{AttachThreadInput, GetCurrentThreadId, GetProcessTimes},
    },
    UI::{
        Controls::Dialogs::{GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OPENFILENAMEW},
        HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
        Input::{KeyboardAndMouse::GetAsyncKeyState, XboxController::*},
        WindowsAndMessaging::*,
    },
};

const FROM: &str = "https://github.com/PCSX2/pcsx2/releases/download/v2.6.3/pcsx2-v2.6.3-windows-x64-Qt.7z";
const SUM: &str = "963ae6c82bc858a09115c2455247feb76b453862c04f60d41ef80739d802ae60";

type Res<T> = Result<T, Box<dyn std::error::Error>>;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn line() -> String {
    let _ = io::stdout().flush();
    let mut s = String::new();
    let _ = io::stdin().read_line(&mut s);
    s.trim().to_string()
}

fn yes(ask: &str) -> bool {
    print!("{ask} (Y or N) ");
    line().to_lowercase().starts_with('y')
}

fn choose(title: &str, filter: &str) -> Option<PathBuf> {
    let (title, filter) = (wide(title), wide(filter));
    let mut file = vec![0u16; 4096];
    // SAFETY: the struct may be all zeros, and its pointers are to buffers that outlive the call.
    unsafe {
        let mut o: OPENFILENAMEW = std::mem::zeroed();
        o.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        o.lpstrFilter = filter.as_ptr();
        o.lpstrTitle = title.as_ptr();
        o.lpstrFile = file.as_mut_ptr();
        o.nMaxFile = file.len() as u32;
        o.Flags = OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR;
        if GetOpenFileNameW(&mut o) == 0 {
            return None;
        }
    }
    Some(PathBuf::from(String::from_utf16_lossy(file.split(|c| *c == 0).next()?)))
}

fn download() -> Res<Vec<u8>> {
    let mut b = Vec::new();
    // With Windows' own certificates and proxy settings, as RX360 does it.
    let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(1800)))
        .timeout_connect(Some(Duration::from_secs(20)))
        .user_agent("RX360")
        .tls_config(tls)
        .build()
        .into();
    let r = agent.get(FROM).call()?;
    let all: u64 = r.headers().get("content-length").and_then(|l| l.to_str().ok()?.parse().ok()).unwrap_or(27_000_000);
    let mut r = r.into_body().into_reader().take(200 << 20);
    let mut part = vec![0; 1 << 18];
    loop {
        let n = r.read(&mut part)?;
        if n == 0 {
            break;
        }
        b.extend_from_slice(&part[..n]);
        print!("\r      {}% ", (b.len() as u64 * 100 / all.max(1)).min(100));
        let _ = io::stdout().flush();
    }
    println!();
    Ok(b)
}

fn get(to: &Path) -> Res<()> {
    // Somebody whose download does not work can put the file beside this program.
    let here = std::env::current_exe()?.with_file_name(FROM.rsplit('/').next().unwrap_or_default());
    let b = if here.is_file() { fs::read(here)? } else { download()? };
    if Sha256::digest(&b).iter().map(|x| format!("{x:02x}")).collect::<String>() != SUM {
        return Err("The download is not the file that was expected. Nothing was unpacked.".into());
    }
    let new = to.with_extension("new");
    let _ = fs::remove_dir_all(&new);
    fs::create_dir_all(&new)?;
    unpack(b, &new)?;
    fs::rename(&new, to)?;
    Ok(())
}

fn unpack(archive: Vec<u8>, to: &Path) -> Res<()> {
    use std::path::Component;
    let mut a = sevenz_rust2::ArchiveReader::new(io::Cursor::new(archive), sevenz_rust2::Password::empty())?;
    a.for_each_entries(|e, from| {
        let name = e.name().replace('\\', "/");
        // Only ever into the folder itself.
        if name.is_empty() || name.contains(':') || !Path::new(&name).components().all(|c| matches!(c, Component::Normal(_))) {
            return Err(io::Error::other(format!("{name:?} does not belong in it")).into());
        }
        let at = to.join(&name);
        if e.is_directory() {
            fs::create_dir_all(&at)?;
        } else {
            if let Some(p) = at.parent() {
                fs::create_dir_all(p)?;
            }
            io::copy(from, &mut fs::File::create(&at)?)?;
        }
        Ok(true)
    })?;
    Ok(())
}

/// A BIOS from PCSX2's usual folder, or one the user chooses. It is copied, and stays where it was.
fn bios(to: &Path, log: &mut Vec<String>) -> Res<String> {
    fs::create_dir_all(to)?;
    let usual = std::env::var_os("USERPROFILE").map(|u| PathBuf::from(u).join(r"Documents\PCSX2\bios"));
    for (i, dir) in [Some(to.to_path_buf()), usual].into_iter().flatten().enumerate() {
        let files = fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path());
        for p in files.filter(|p| fs::metadata(p).is_ok_and(|m| m.is_file() && (1 << 20..=16 << 20).contains(&m.len()))) {
            let b = fs::read(&p)?;
            if let Some(region) = read::bios(&b) {
                if i > 0 {
                    fs::write(to.join("bios.bin"), &b)?;
                }
                println!("      Found one, from {region}.");
                log.push(format!("BIOS: found by itself, {region}"));
                return Ok(if i > 0 { "bios.bin".into() } else { p.file_name().unwrap_or_default().to_string_lossy().into() });
            }
        }
    }
    println!("      None found. Choose the file from your own PS2 in the window that opens.");
    loop {
        let p = choose("The BIOS of your PS2", "BIOS files\0*.bin;*.rom;*.rom0;*.zip\0All files\0*.*\0").ok_or("No BIOS was chosen.")?;
        let b = if fs::metadata(&p)?.len() <= 16 << 20 { fs::read(&p)? } else { Vec::new() };
        if let Some(region) = read::bios(&b) {
            fs::write(to.join("bios.bin"), &b)?;
            println!("      That is one, from {region}.");
            log.push(format!("BIOS: chosen, {region}"));
            return Ok("bios.bin".into());
        }
        println!("      That is not a PS2 BIOS. Choose another file, or Cancel to stop.");
    }
}

/// The program and everything it started.
fn family(root: u32) -> Vec<u32> {
    let mut all = Vec::new();
    // SAFETY: the snapshot is closed once, and the struct has its size set.
    unsafe {
        let s = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if s != INVALID_HANDLE_VALUE {
            let mut e: PROCESSENTRY32W = std::mem::zeroed();
            e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            let mut ok = Process32FirstW(s, &mut e);
            while ok != 0 {
                all.push((e.th32ProcessID, e.th32ParentProcessID));
                ok = Process32NextW(s, &mut e);
            }
            CloseHandle(s);
        }
    }
    let mut out = vec![root];
    let mut i = 0;
    while i < out.len() {
        let p = out[i];
        out.extend(all.iter().filter(|a| a.1 == p && !out.contains(&a.0)).map(|a| a.0).collect::<Vec<_>>());
        i += 1;
    }
    out
}

#[derive(Clone, PartialEq)]
struct Seen {
    class: String,
    title: String,
    place: (i32, i32, i32, i32),
    full: bool,
}

unsafe extern "system" fn add(w: HWND, to: LPARAM) -> i32 {
    // SAFETY: `to` is the list that `windows` passes, which outlives the call.
    unsafe { (*(to as *mut Vec<HWND>)).push(w) };
    1
}

/// Every window of these programs that can be seen.
fn windows(of: &[u32]) -> Vec<(HWND, Seen)> {
    let mut all: Vec<HWND> = Vec::new();
    // SAFETY: a window that closes meanwhile makes these calls fail, and then nothing is used.
    unsafe {
        EnumWindows(Some(add), &raw mut all as LPARAM);
        all.into_iter()
            .filter_map(|w| {
                let mut pid = 0;
                GetWindowThreadProcessId(w, &mut pid);
                if !of.contains(&pid) || IsWindowVisible(w) == 0 {
                    return None;
                }
                let mut b = [0u16; 256];
                let n = GetClassNameW(w, b.as_mut_ptr(), 256);
                let class = String::from_utf16_lossy(&b[..n.max(0) as usize]);
                let n = GetWindowTextW(w, b.as_mut_ptr(), 256);
                let title = String::from_utf16_lossy(&b[..n.max(0) as usize]);
                let mut r: RECT = std::mem::zeroed();
                GetWindowRect(w, &mut r);
                let full = r.left <= 0 && r.top <= 0 && r.right >= GetSystemMetrics(SM_CXSCREEN) && r.bottom >= GetSystemMetrics(SM_CYSCREEN);
                Some((w, Seen { class, title, place: (r.left, r.top, r.right - r.left, r.bottom - r.top), full }))
            })
            .collect()
    }
}

struct Watch {
    start: Instant,
    child: Child,
    of: Vec<u32>,
    looked: Instant,
    seen: HashMap<isize, Seen>,
    log: Vec<String>,
}

impl Watch {
    fn note(&mut self, s: String) {
        self.log.push(format!("{:8.2} s  {s}", self.start.elapsed().as_secs_f32()));
    }

    /// Look once, and write down what changed. False when the program has ended.
    fn look(&mut self) -> bool {
        if self.looked.elapsed() > Duration::from_millis(500) {
            self.of = family(self.child.id());
            self.looked = Instant::now();
        }
        let now = windows(&self.of);
        for (w, s) in &now {
            let old = self.seen.insert(*w as isize, s.clone());
            if old.as_ref() != Some(s) {
                let what = if old.is_none() { "window appears" } else { "window changes" };
                let (x, y, wide, high) = s.place;
                let full = if s.full { ", FULL SCREEN" } else { "" };
                self.note(format!("{what}: \"{}\" [{}] {wide}x{high} at {x},{y}{full}", s.title, s.class));
            }
        }
        let gone: Vec<isize> = self.seen.keys().copied().filter(|k| !now.iter().any(|(w, _)| *w as isize == *k)).collect();
        for k in gone {
            if let Some(s) = self.seen.remove(&k) {
                self.note(format!("window gone: \"{}\"", s.title));
            }
        }
        match self.child.try_wait() {
            Ok(Some(c)) => {
                self.note(format!("PCSX2 ended, {c}"));
                false
            }
            _ => true,
        }
    }

    fn wait(&mut self, d: Duration, mut until: impl FnMut(&Self) -> bool) -> bool {
        let t = Instant::now();
        while t.elapsed() < d {
            if !self.look() {
                return false;
            }
            pump();
            if until(self) {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        true
    }

    /// How busy the processor is with it, where 100 is one whole core.
    fn busy(&mut self, d: Duration) -> Option<u64> {
        use std::os::windows::io::AsRawHandle;
        let spent = |c: &Child| {
            let mut t = [FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 }; 4];
            let [a, b, k, u] = &mut t;
            // SAFETY: the handle belongs to the child and is open for as long as that is.
            unsafe { GetProcessTimes(c.as_raw_handle() as _, a, b, k, u) };
            let n = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
            n(t[2]) + n(t[3])
        };
        let (from, t) = (spent(&self.child), Instant::now());
        if !self.wait(d, |_| false) {
            return None;
        }
        Some(spent(&self.child).saturating_sub(from) / 100 / (t.elapsed().as_millis() as u64).max(1))
    }

    fn game(&self) -> HWND {
        self.seen.iter().find(|(_, s)| s.full).or_else(|| self.seen.iter().next()).map_or(std::ptr::null_mut(), |(w, _)| *w as HWND)
    }
}

/// Lets our own window be drawn.
fn pump() {
    // SAFETY: takes messages of this thread only.
    unsafe {
        let mut m: MSG = std::mem::zeroed();
        while PeekMessageW(&mut m, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

/// The way RX360 comes to the front when the Guide is opened.
fn to_front(w: HWND) {
    // SAFETY: Windows ignores a handle that is no longer valid, and the attach is undone.
    unsafe {
        let front = GetForegroundWindow();
        if w.is_null() || front == w {
            return;
        }
        let us = GetCurrentThreadId();
        let them = if front.is_null() { 0 } else { GetWindowThreadProcessId(front, std::ptr::null_mut()) };
        let joined = them != 0 && them != us && AttachThreadInput(us, them, 1) != 0;
        BringWindowToTop(w);
        SetForegroundWindow(w);
        if joined {
            AttachThreadInput(us, them, 0);
        }
    }
}

/// A plain window that stands for the Guide.
fn guide() -> HWND {
    let text = wide("\r\n\r\nThis stands for the Guide.\r\n\r\nThe game behind it should be standing still, without sound.\r\nIt goes on by itself in a few seconds.");
    // SAFETY: both strings end with zero and outlive the call.
    unsafe {
        let (w, h) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        // 1 is SS_CENTER
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            wide("STATIC").as_ptr(),
            text.as_ptr(),
            WS_POPUP | WS_VISIBLE | WS_BORDER | 1,
            w / 4,
            h / 3,
            w / 2,
            h / 4,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        )
    }
}

fn pads() -> Vec<(u32, u16)> {
    (0..4)
        .filter_map(|i| {
            // SAFETY: fills the struct it is given.
            unsafe {
                let mut s: XINPUT_STATE = std::mem::zeroed();
                (XInputGetState(i, &mut s) == 0).then_some((i, s.Gamepad.wButtons))
            }
        })
        .collect()
}

/// Back and Start on any controller, or F10.
fn enough() -> bool {
    let both = XINPUT_GAMEPAD_BACK | XINPUT_GAMEPAD_START;
    // SAFETY: takes a number.
    pads().iter().any(|p| p.1 & both == both) || unsafe { GetAsyncKeyState(0x79) } < 0
}

fn play(exe: &Path, game: &Path, log: &Path, notes: &mut Vec<String>) -> Res<()> {
    let child = Command::new(exe).args(["-batch", "-nogui", "-portable", "-fullscreen", "-fastboot", "-logfile"]).arg(log).arg("--").arg(game).spawn()?;
    let mut w = Watch { start: Instant::now(), of: vec![child.id()], child, looked: Instant::now(), seen: HashMap::new(), log: Vec::new() };
    let on = tests(&mut w);
    if on {
        w.note("asked to close".into());
        // Every window gets the message, as RX360 does it. PCSX2 may refuse while it writes to a memory card.
        for _ in 0..3 {
            let all: Vec<isize> = w.seen.keys().copied().collect();
            for k in all {
                // SAFETY: a window that is gone is ignored.
                unsafe { PostMessageW(k as HWND, WM_CLOSE, 0, 0) };
            }
            if !w.wait(Duration::from_secs(7), |_| false) {
                break;
            }
            w.note("still open".into());
        }
    }
    if let Ok(None) = w.child.try_wait() {
        w.note("DID NOT CLOSE, and was ended by force".into());
        let _ = w.child.kill();
    }
    notes.append(&mut w.log);
    Ok(())
}

/// False when the game has ended by itself.
fn tests(w: &mut Watch) -> bool {
    // A first start takes a while. Without any window after a minute, there will be none.
    if !w.wait(Duration::from_secs(60), |w| w.seen.values().any(|s| s.full)) {
        return false;
    }
    w.note(if w.seen.values().any(|s| s.full) { "the game is full screen" } else { "NOT FULL SCREEN after a minute" }.into());
    if !w.wait(Duration::from_secs(40), |_| enough()) {
        return false;
    }
    let Some(before) = w.busy(Duration::from_secs(3)) else { return false };
    let game = w.game();
    let g = guide();
    to_front(g);
    let _ = w.wait(Duration::from_secs(1), |_| false);
    // SAFETY: takes nothing.
    let front = unsafe { GetForegroundWindow() } == g;
    let Some(during) = w.busy(Duration::from_secs(5)) else { return false };
    // SAFETY: the window is ours and is closed once.
    unsafe { DestroyWindow(g) };
    to_front(game);
    let _ = w.wait(Duration::from_secs(1), |_| false);
    let Some(after) = w.busy(Duration::from_secs(3)) else { return false };
    w.note(format!("Guide test: our window in front: {front}. Processor before {before}, during {during}, after {after} (100 is one core)"));
    // SAFETY: takes nothing.
    let back = unsafe { GetForegroundWindow() } == game;
    w.note(format!("the game is in front again: {back}"));
    w.wait(Duration::from_secs(20 * 60), |_| enough())
}

fn run(dir: &Path, log: &mut Vec<String>) -> Res<()> {
    let home = dir.join("pcsx2");
    let exe = home.join("pcsx2-qt.exe");
    println!("1 of 4  PCSX2, the program that plays PS2 games (27 MB, from its page on GitHub)");
    if exe.is_file() {
        println!("      Here already.");
    } else {
        let t = Instant::now();
        get(&home).map_err(|e| format!("PCSX2 could not be put in place: {e}\nYou can also download it yourself, and put the file beside this program:\n{FROM}"))?;
        log.push(format!("PCSX2: downloaded and unpacked in {} s", t.elapsed().as_secs()));
    }

    println!("2 of 4  The BIOS of your PS2");
    let bios = bios(&home.join("bios"), log)?;

    println!("3 of 4  A game. Choose its file in the window that opens.");
    // A file that is dropped on this program is the game.
    let game = match std::env::args_os().nth(1) {
        Some(g) => PathBuf::from(g),
        None => choose("A PS2 game", "PS2 games\0*.iso;*.chd;*.cso;*.zso;*.gz;*.bin;*.mdf;*.img\0All files\0*.*\0").ok_or("No game was chosen.")?,
    };
    let kind = game.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    let disc = read::disc(&game).ok().flatten();
    let mut code = None;
    if let Some(d) = &disc {
        let index = fs::read_to_string(home.join(r"resources\GameIndex.yaml")).unwrap_or_default();
        let name = read::title(&index, &d.serial).unwrap_or_else(|| "no name in the list".into());
        println!("      {name} ({})", d.serial);
        log.push(format!("Game: {name}, {} {:08X}, .{kind}", d.serial, d.crc));
        let zip = fs::read(home.join(r"resources\patches.zip")).unwrap_or_default();
        let text = read::from_zip(&zip, &format!("{}_{:08X}.pnach", d.serial, d.crc)).unwrap_or_default();
        let all = read::codes(&String::from_utf8_lossy(&text));
        log.push(format!("Codes: {:?}", all.iter().map(|c| &c.name).collect::<Vec<_>>()));
        match read::faster(&all) {
            Some(c) => {
                let speed = read::speed(c);
                println!("      It has a code for {}.", c.name);
                if yes("      Use it?") {
                    code = Some((c.name.clone(), speed));
                }
                log.push(format!("Frame rate: {} at speed {speed}, used: {}", c.name, code.is_some()));
            }
            None => println!("      There is no 60 fps code for it. It is played as it is."),
        }
    } else {
        println!("      This test can only look into ISO files, so it does not know which game this is. It should play all the same.");
        log.push(format!("Game: could not be read, .{kind}"));
    }

    if pads().is_empty() {
        println!("      No controller is on. Turn one on before you go on.");
    }
    println!();
    println!("4 of 4  Play");
    println!("      - The game starts full screen. The speed is at the top right: near 100% is good.");
    println!("      - After about 45 seconds something comes up in front of it for a few seconds. That is a part of the test.");
    println!("      - When you have seen enough, hold Back and Start on the controller, or F10. The game should then close by itself.");
    print!("      Press Enter to start. ");
    line();
    let pads = pads();
    log.push(format!("Controllers: {:?}", pads.iter().map(|p| p.0 + 1).collect::<Vec<_>>()));

    let inis = home.join("inis");
    fs::create_dir_all(&inis)?;
    fs::write(inis.join("PCSX2.ini"), settings(&bios, code.as_ref().map(|c| (&*c.0, c.1)), pads.len().clamp(1, 2)))?;
    let emulog = dir.join("pcsx2-log.txt");
    let _ = fs::remove_file(&emulog);
    log.push(String::new());
    play(&exe, &game, &emulog, log)?;
    log.push(String::new());

    println!("\nA few questions, and it is done.");
    for q in [
        "Did the game show a picture and play sound?",
        "Did the controller work?",
        "Was it smooth, with a speed near 100%?",
        "Did it stand still while the other window was in front?",
        "Did you see any window or message that was not the game?",
    ] {
        let a = yes(q);
        log.push(format!("{q} {}", if a { "Yes" } else { "No" }));
    }
    print!("Anything else you noticed? (Enter for nothing) ");
    log.push(format!("Noticed: {}", line()));

    log.push("\n--- What PCSX2 wrote ---".into());
    let text = fs::read(&emulog).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_else(|e| e.to_string());
    let lines: Vec<&str> = text.lines().collect();
    log.extend(lines.iter().take(400).map(|l| l.to_string()));
    // What matters most comes late, when the game itself begins.
    let late = lines.iter().skip(400).filter(|l| ["patch", "Patch", "ELF", "Error", "error"].iter().any(|w| l.contains(w)) );
    log.extend(late.take(200).map(|l| l.to_string()));
    Ok(())
}

pub fn main() {
    // SAFETY: takes a constant. It fails on old versions of Windows, which does not matter.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    println!("RX360: a test with one PS2 game\n");
    println!("It makes a folder \"PS2 test\" beside this program and keeps everything in there. Delete it when you are done.\n");
    let here = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.to_path_buf())).unwrap_or_default();
    let dir = here.join("PS2 test");
    let mut log = vec![concat!("RX360: PS2 test ", env!("CARGO_PKG_VERSION")).to_string()];
    if let Err(e) = fs::create_dir_all(&dir).map_err(Into::into).and_then(|()| run(&dir, &mut log)) {
        println!("\n{e}");
        log.push(format!("STOPPED: {e}"));
    }
    // Nobody's name has to be in a report.
    let mut text = log.join("\r\n");
    for (k, v) in [("USERPROFILE", "(user)"), ("USERNAME", "(user)"), ("COMPUTERNAME", "(PC)")] {
        if let Ok(x) = std::env::var(k).map(|x| x.trim().to_string())
            && x.len() > 2
        {
            text = text.replace(&x, v).replace(&x.replace('\\', "/"), v);
        }
    }
    let report = dir.join("report.txt");
    match fs::write(&report, text) {
        Ok(()) => println!("\nDone. Send this file back: {}", report.display()),
        Err(e) => println!("\nThe report could not be written: {e}"),
    }
    print!("Press Enter to close. ");
    line();
}
