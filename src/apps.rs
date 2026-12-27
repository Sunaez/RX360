//! The apps on this PC, as the Start menu lists them, with their own names and icons.
//! Everything here is read from this PC; nothing is sent anywhere.
use crate::library::{Game, Source};
use std::path::{Path, PathBuf};

/// Start menus are full of things nobody wants to open from a sofa.
#[cfg_attr(not(windows), allow(dead_code))]
fn junk(name: &str, target: &str) -> bool {
    const WORDS: [&str; 14] = [
        "uninstall", "readme", "read me", "release notes", "documentation", "license", "licence", "changelog", "what's new", "website", "web site", "manual", "faq", "user guide",
    ];
    const FILES: [&str; 9] = [".url", ".txt", ".htm", ".html", ".chm", ".pdf", ".rtf", ".ini", ".msc"];
    let (n, t) = (name.to_lowercase(), target.to_lowercase());
    n.is_empty() || WORDS.iter().any(|w| n.contains(w)) || t.starts_with("http") || t.starts_with("steam:") || FILES.iter().any(|f| t.ends_with(f)) || t.contains("unins")
}

/// The names in Windows' record of opened programs have their letters moved along by thirteen.
#[cfg_attr(not(windows), allow(dead_code))]
fn rot13(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'a'..='z' => ((c as u8 - b'a' + 13) % 26 + b'a') as char,
            'A'..='Z' => ((c as u8 - b'A' + 13) % 26 + b'A') as char,
            c => c,
        })
        .collect()
}

/// Windows counts 100 ns steps from 1601.
#[cfg_attr(not(windows), allow(dead_code))]
fn unix(filetime: u64) -> u64 {
    (filetime / 10_000_000).saturating_sub(11_644_473_600)
}

/// A file name for an app's icon.
pub fn icon_file(dir: &Path, target: &str) -> PathBuf {
    let hash = target.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    dir.join(format!("{hash:016x}.png"))
}

/// The title and address in an Internet shortcut, which is how other game shops start their games.
fn shortcut(path: &Path, text: &str) -> Option<Game> {
    let line = |k: &str| text.lines().find_map(|l| l.trim().strip_prefix(k)).map(str::to_string);
    Some(Game { title: path.file_stem()?.to_string_lossy().into_owned(), target: line("URL=")?, ..Default::default() })
}

/// A program the user picked, ready to be added.
pub fn from_file(path: &Path) -> Option<Game> {
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    if ext == "url" {
        return shortcut(path, &String::from_utf8_lossy(&std::fs::read(path).ok()?));
    }
    let title = path.file_stem()?.to_string_lossy().replace('_', " ");
    let mut g = Game { title, target: path.to_string_lossy().into_owned(), ..Default::default() };
    #[cfg(windows)]
    if ext == "lnk"
        && let Some((to, args)) = win::follow(path).filter(|(to, _)| Path::new(to).is_file())
    {
        (g.target, g.args) = (to, args);
    }
    g.place = Some(PathBuf::from(&g.target)).filter(|p| p.is_file());
    Some(g)
}

/// Every app, without icons that have not been saved yet.
pub fn scan(icons: &Path) -> Vec<Game> {
    let _ = icons;
    #[cfg(windows)]
    let mut v = win::list();
    #[cfg(not(windows))]
    let mut v: Vec<Game> = vec![];
    // The launcher itself, and VacuumTube, which is the YouTube tile.
    v.retain(|g| {
        let own = g.place.as_ref().and_then(|p| p.file_stem()).is_some_and(|s| s.eq_ignore_ascii_case("rx360"));
        !own && !g.title.eq_ignore_ascii_case("VacuumTube")
    });
    let mut seen = std::collections::HashSet::new();
    v.retain(|g| seen.insert(g.title.to_lowercase()));
    v
}

/// Fill in icons, making those that are missing. `send` returns false to stop.
pub fn icons(dir: &Path, items: &[Game], send: impl Fn(&str, PathBuf) -> bool) {
    let _ = std::fs::create_dir_all(dir);
    for g in items.iter().filter(|g| g.icon.is_none() && g.source != Source::Steam && g.source != Source::Web) {
        let to = icon_file(dir, &g.target);
        #[cfg(windows)]
        let made = win::icon(&g.target, g.place.as_deref(), &to);
        #[cfg(not(windows))]
        let made: Option<()> = None;
        if made.is_some() && !send(&g.target, to) {
            return;
        }
    }
}

/// Use the icons saved earlier.
pub fn saved_icons(dir: &Path, items: &mut [Game]) {
    for g in items.iter_mut().filter(|g| g.icon.is_none() && g.source != Source::Steam) {
        g.icon = Some(icon_file(dir, &g.target)).filter(|p| p.is_file());
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::collections::HashMap;
    use windows::{
        Win32::{
            Foundation::{PROPERTYKEY, SIZE},
            Graphics::Gdi::*,
            System::Com::*,
            UI::{Shell::*, WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO, PrivateExtractIconsW}},
        },
        core::{GUID, HSTRING, Interface, PCWSTR, PWSTR},
    };

    const LINK: GUID = GUID::from_u128(0xB9B4B3FC_2B51_4A42_B5D8_324146AFCF25);
    const LINK_TARGET: PROPERTYKEY = PROPERTYKEY { fmtid: LINK, pid: 2 };
    const APPS: &str = r"shell:AppsFolder\";

    /// Every thread that asks the shell for something has to say so first. Asking twice does no harm.
    fn ready() {
        // SAFETY: this thread belongs to this module's callers, which hand no COM objects between threads.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
    }

    /// Copy a string the shell made, and free it.
    fn take(p: PWSTR) -> String {
        // SAFETY: the shell gave us this NUL-terminated string to free.
        unsafe {
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as _));
            s
        }
    }

    pub fn list() -> Vec<Game> {
        ready();
        let mut v = apps_folder().unwrap_or_default();
        if v.is_empty() {
            v = start_menu();
        }
        let opened = opened();
        for g in &mut v {
            let id = g.target.strip_prefix(APPS).unwrap_or("").to_lowercase();
            let place = g.place.as_ref().map(|p| p.to_string_lossy().to_lowercase()).unwrap_or_default();
            g.last_played = [&id, &place].iter().filter(|k| !k.is_empty()).filter_map(|k| opened.get(*k)).copied().max().unwrap_or(0);
        }
        v
    }

    /// What the Start menu shows, including apps from the Microsoft Store.
    fn apps_folder() -> windows::core::Result<Vec<Game>> {
        let mut v = vec![];
        // SAFETY: plain COM calls on objects that live for this function.
        unsafe {
            let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
            let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
            loop {
                let (mut one, mut n) = ([None], 0);
                if items.Next(&mut one, Some(&mut n)).is_err() || n == 0 {
                    break;
                }
                let Some(item) = one[0].take() else { break };
                let (Ok(title), Ok(id)) = (item.GetDisplayName(SIGDN_NORMALDISPLAY), item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING)) else { continue };
                let (title, id) = (take(title), take(id));
                let place = item.cast::<IShellItem2>().and_then(|i| i.GetString(&LINK_TARGET)).map(take).unwrap_or_default();
                if junk(&title, &id) || junk(&title, &place) {
                    continue;
                }
                v.push(Game {
                    title,
                    // Store apps are named package!app.
                    source: if place.is_empty() && id.contains('!') { Source::Store } else { Source::Desktop },
                    target: format!("{APPS}{id}"),
                    place: Some(PathBuf::from(place)).filter(|p| p.is_file()),
                    ..Default::default()
                });
            }
        }
        Ok(v)
    }

    /// The Start menu's folders, for when Windows will not list its apps.
    fn start_menu() -> Vec<Game> {
        let mut v = vec![];
        for base in ["APPDATA", "ProgramData"].iter().filter_map(std::env::var_os) {
            let mut dirs = vec![PathBuf::from(base).join(r"Microsoft\Windows\Start Menu\Programs")];
            while let Some(d) = dirs.pop() {
                for p in std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()) {
                    if p.is_dir() {
                        dirs.push(p);
                    } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
                        let title = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                        let place = follow(&p).map(|l| l.0).unwrap_or_default();
                        if !junk(&title, &place) {
                            let place = Some(PathBuf::from(place)).filter(|p| p.is_file());
                            v.push(Game { title, target: p.to_string_lossy().into_owned(), source: Source::Desktop, place, ..Default::default() });
                        }
                    }
                }
            }
        }
        v
    }

    /// Where a shortcut leads, and with what arguments.
    pub fn follow(lnk: &Path) -> Option<(String, String)> {
        ready();
        let (mut path, mut args) = ([0u16; 1024], [0u16; 1024]);
        // SAFETY: the buffers are ours, and the calls are told their lengths.
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            link.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(lnk), STGM_READ).ok()?;
            link.GetPath(&mut path, std::ptr::null_mut(), 0).ok()?;
            let _ = link.GetArguments(&mut args);
        }
        let text = |b: &[u16]| String::from_utf16_lossy(b.split(|c| *c == 0).next().unwrap_or(&[]));
        Some((text(&path), text(&args)))
    }

    /// When programs were last opened, by the id or path Windows knows them by, in lower case.
    fn opened() -> HashMap<String, u64> {
        const LIST: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\UserAssist\{CEBFF5CD-ACE2-4F4F-9178-9926F41749EA}\Count";
        // Paths begin with the id of a well-known folder.
        let folders: Vec<(&str, String)> = [
            ("{6d809377-6af0-444b-8957-a3773f02200e}", "ProgramFiles", ""),
            ("{7c5a40ef-a0fb-4bfc-874a-c0f2e0b9fa8e}", "ProgramFiles(x86)", ""),
            ("{1ac14e77-02e7-4e5d-b744-2eb1ae5198b7}", "WINDIR", r"\system32"),
            ("{f38bf404-1d43-42f2-9305-67de0b28fc23}", "WINDIR", ""),
        ]
        .iter()
        .filter_map(|(id, var, more)| Some((*id, format!("{}{more}", std::env::var(var).ok()?).to_lowercase())))
        .collect();
        let mut out = HashMap::new();
        let Ok(key) = windows_registry::CURRENT_USER.open(LIST) else { return out };
        for (name, value) in key.values().into_iter().flatten() {
            let Some(time) = value.get(60..68).map(|b| unix(u64::from_le_bytes(b.try_into().unwrap()))).filter(|t| *t > 0) else { continue };
            let name = rot13(&name).to_lowercase();
            if let Some((id, dir)) = folders.iter().find(|(id, _)| name.starts_with(id)) {
                out.insert(format!("{dir}{}", &name[id.len()..]), time);
            }
            out.insert(name, time);
        }
        out
    }

    /// Save an app's icon as a picture, as large as it comes.
    pub fn icon(target: &str, program: Option<&Path>, to: &Path) -> Option<()> {
        ready();
        // The shell knows the icons of Store apps too; the program's own is there if it has none.
        let img = shell_icon(target).filter(|i| i.width() >= 16).or_else(|| program_icon(program?))?;
        img.save(to).ok()
    }

    fn shell_icon(target: &str) -> Option<image::RgbaImage> {
        // SAFETY: the bitmap is ours to free.
        unsafe {
            let f: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(HSTRING::from(target).as_ptr()), None).ok()?;
            let bmp = f.GetImage(SIZE { cx: 256, cy: 256 }, SIIGBF_ICONONLY).ok()?;
            let px = pixels(bmp);
            let _ = DeleteObject(bmp.into());
            let (px, w, h) = px?;
            super::tidy(px, None, w, h)
        }
    }

    fn program_icon(program: &Path) -> Option<image::RgbaImage> {
        let mut name = [0u16; 260];
        let path: Vec<u16> = program.to_string_lossy().encode_utf16().collect();
        name.get_mut(..path.len()).filter(|_| path.len() < 260)?.copy_from_slice(&path);
        // SAFETY: the name is NUL-terminated; the icon and its two bitmaps are ours to free.
        unsafe {
            let mut icon = [HICON::default()];
            if PrivateExtractIconsW(&name, 0, 256, 256, Some(&mut icon), None, 0) == 0 || icon[0].is_invalid() {
                return None;
            }
            let mut i = ICONINFO::default();
            let ok = GetIconInfo(icon[0], &mut i).is_ok();
            let (colour, mask) = (pixels(i.hbmColor), pixels(i.hbmMask));
            let _ = DestroyIcon(icon[0]);
            let _ = DeleteObject(i.hbmColor.into());
            let _ = DeleteObject(i.hbmMask.into());
            let (px, w, h) = colour.filter(|_| ok)?;
            super::tidy(px, mask.filter(|m| (m.1, m.2) == (w, h)).map(|m| m.0), w, h)
        }
    }

    /// A bitmap's pixels from the top down, four bytes each, blue first.
    ///
    /// # Safety
    /// `bmp` must be a bitmap that is not selected into anything, or null.
    unsafe fn pixels(bmp: HBITMAP) -> Option<(Vec<u8>, u32, u32)> {
        let mut info = BITMAP::default();
        // SAFETY: the buffer is as large as the header says.
        unsafe {
            if GetObjectW(bmp.into(), size_of::<BITMAP>() as i32, Some((&raw mut info).cast())) == 0 {
                return None;
            }
            let (w, h) = (info.bmWidth, info.bmHeight.abs());
            let mut head = BITMAPINFO::default();
            head.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
            let mut px = vec![0u8; (w.max(0) * h * 4) as usize];
            let dc = GetDC(None);
            let rows = GetDIBits(dc, bmp, 0, h as u32, Some(px.as_mut_ptr().cast()), &mut head, DIB_RGB_COLORS);
            ReleaseDC(None, dc);
            (rows > 0 && !px.is_empty()).then_some((px, w as u32, h as u32))
        }
    }
}

/// Turn Windows' blue-first colours, already multiplied by their opacity, into an ordinary picture,
/// and cut away an empty border so that small old icons are as large as the rest.
#[cfg_attr(not(windows), allow(dead_code))]
fn tidy(mut px: Vec<u8>, mask: Option<Vec<u8>>, w: u32, h: u32) -> Option<image::RgbaImage> {
    // Very old icons have no opacity of their own, but a second picture that is white where they
    // are see-through.
    let old = px.chunks_exact(4).all(|p| p[3] == 0);
    for (i, p) in px.chunks_exact_mut(4).enumerate() {
        p.swap(0, 2);
        if old {
            p[3] = if mask.as_ref().is_some_and(|m| m[i * 4] > 0) { 0 } else { 255 };
        } else if p[3] > 0 {
            let a = p[3] as u32;
            p[..3].iter_mut().for_each(|c| *c = (*c as u32 * 255 / a).min(255) as u8);
        }
    }
    let img = image::RgbaImage::from_raw(w, h, px)?;
    let on = || img.enumerate_pixels().filter(|p| p.2[3] > 8);
    let (x0, x1) = (on().map(|p| p.0).min()?, on().map(|p| p.0).max()?);
    let (y0, y1) = (on().map(|p| p.1).min()?, on().map(|p| p.1).max()?);
    let side = (x1 - x0).max(y1 - y0) + 1;
    let mut out = image::RgbaImage::new(side, side);
    let part = image::imageops::crop_imm(&img, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image();
    image::imageops::replace(&mut out, &part, ((side - part.width()) / 2) as i64, ((side - part.height()) / 2) as i64);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_out_what_is_not_an_app() {
        assert!(junk("Uninstall Foo", "a.exe") && junk("Foo Help", "foo.chm") && junk("Foo on the web", "https://foo") && junk("Portal 2", "steam://rungameid/620"));
        assert!(!junk("Spotify", r"C:\Users\me\AppData\Roaming\Spotify\Spotify.exe") && !junk("Calculator", "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"));
    }

    #[test]
    fn reads_windows_names_and_times() {
        assert_eq!(rot13("P:\\Tnzrf\\Nccyr.rkr"), "C:\\Games\\Apple.exe");
        assert_eq!(unix(133_485_408_000_000_000), 1_704_067_200, "the start of 2024");
    }

    #[test]
    fn a_shop_shortcut_keeps_its_address() {
        let g = shortcut(Path::new("/x/Fort Game.url"), "[InternetShortcut]\r\nIDList=\r\nURL=com.epicgames.launcher://apps/x?action=launch\r\n").unwrap();
        assert_eq!((&*g.title, &*g.target), ("Fort Game", "com.epicgames.launcher://apps/x?action=launch"));
    }

    #[test]
    fn small_icons_lose_their_empty_border() {
        let mut px = vec![0u8; 16 * 16 * 4];
        for y in 2..6 {
            for x in 3..9 {
                px[(y * 16 + x) * 4..][..4].copy_from_slice(&[128, 0, 64, 128]);
            }
        }
        let i = tidy(px, None, 16, 16).unwrap();
        assert_eq!(i.dimensions(), (6, 6));
        assert_eq!(i.get_pixel(2, 2).0, [127, 0, 255, 128], "red and blue swapped, opacity divided out");
        assert_eq!(i.get_pixel(0, 0).0[3], 0);
        // Without any opacity, the mask decides.
        let px = [10, 20, 30, 0].repeat(4);
        let i = tidy(px, Some([[0; 4], [255; 4], [255; 4], [255; 4]].concat()), 2, 2).unwrap();
        assert_eq!((i.dimensions(), i.get_pixel(0, 0).0), ((1, 1), [30, 20, 10, 255]));
    }
}
