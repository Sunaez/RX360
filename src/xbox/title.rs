//! Which game a file is. Every Xbox 360 game says so itself, wherever it comes from: a number of eight
//! digits, the title ID, is in the program of a disc and on the outside of a download. Only the first
//! few kilobytes are read, and nothing is ever written.
use crate::note;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fmt,
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

const SECTOR: u64 = 2048;
/// Where the part of a disc with the game on it may start, in the ways discs are copied.
const STARTS: [u64; 5] = [0, 0xFB20, 0x2_0600, 0x208_0000, 0xFD9_0000];
const MARK: &[u8] = b"MICROSOFT*XBOX*MEDIA";
/// How deep to look below the folder with games in it.
const DEEP: usize = 5;
/// More than anyone has, so a wrong folder such as a whole drive comes to an end.
const MANY: usize = 200_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    /// A folder with the files of a disc in it, or a program by itself.
    #[default]
    Program,
    /// A copy of a disc.
    Disc,
    /// A download, as the console keeps it.
    Package,
    /// A disc packed by Xenia. It would have to be unpacked to know more.
    Archive,
}

/// What a file says about itself.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Title {
    /// 0 if it does not say.
    pub id: u32,
    pub disc: u8,
    pub discs: u8,
    pub kind: Kind,
    /// Its name, if it carries one.
    pub name: String,
}

/// Why a file is no game that can be played.
#[derive(Debug)]
pub enum Odd {
    /// Something else altogether, which is what most files are.
    Other,
    /// Of an Xbox 360, but something for a game: an extra, a save, an update.
    Extra(u32),
    /// A game of the first Xbox, which Xenia does not play.
    Older,
    /// It should be a game, but is cut short or damaged.
    Damaged(&'static str),
    Io(io::Error),
}

impl From<io::Error> for Odd {
    fn from(e: io::Error) -> Self {
        if e.kind() == io::ErrorKind::UnexpectedEof { Self::Damaged("it ends too soon") } else { Self::Io(e) }
    }
}

impl fmt::Display for Odd {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Other => f.write_str("it is something else"),
            Self::Extra(kind) => write!(f, "it belongs to a game, but is none (kind {kind:08X})"),
            Self::Older => f.write_str("it is for the first Xbox"),
            Self::Damaged(why) => f.write_str(why),
            Self::Io(e) => e.fmt(f),
        }
    }
}

fn at(f: &mut File, from: u64, len: usize) -> io::Result<Vec<u8>> {
    f.seek(SeekFrom::Start(from))?;
    let mut b = vec![0; len];
    f.read_exact(&mut b)?;
    Ok(b)
}
fn big(b: &[u8], i: usize) -> u32 {
    u32::from_be_bytes(b[i..i + 4].try_into().unwrap())
}
fn little(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(b[i..i + 4].try_into().unwrap())
}

/// The program of a game, `default.xex`, which starts at `from`.
fn program(f: &mut File, from: u64) -> Result<Title, Odd> {
    let head = at(f, from, 0x18)?;
    if &head[..4] != b"XEX2" {
        return Err(if &head[..4] == b"XBEH" { Odd::Older } else { Odd::Damaged("its program is not one") });
    }
    let (size, count) = (big(&head, 8) as u64, big(&head, 0x14));
    if count > 256 || size > 16 << 20 {
        return Err(Odd::Damaged("its program makes no sense"));
    }
    let table = at(f, from + 0x18, count as usize * 8)?;
    // What it says about running it, among many other things.
    let Some(place) = table.chunks(8).find(|c| big(c, 0) == 0x0004_0006).map(|c| big(c, 4) as u64) else {
        return Ok(Title::default());
    };
    let b = at(f, from + place, 0x18)?;
    Ok(Title { id: big(&b, 0xC), disc: b[0x12], discs: b[0x13], ..Default::default() })
}

/// The place and length of a file in the main folder of a disc. It is kept as a tree by name, but a
/// damaged tree could go round in circles, so every branch is looked at once.
fn on_disc(f: &mut File, start: u64, name: &str) -> Result<Option<(u64, u32)>, Odd> {
    let head = at(f, start + 32 * SECTOR, 32)?;
    let (sector, size) = (little(&head, 20) as u64, little(&head, 24));
    if !(13..=32 << 20).contains(&size) {
        return Err(Odd::Damaged("the list of files on it makes no sense"));
    }
    let tree = at(f, start + sector * SECTOR, size as usize)?;
    let (mut todo, mut seen) = (vec![0usize], HashSet::new());
    while let Some(n) = todo.pop() {
        let i = n * 4;
        if !seen.insert(n) || i + 14 > tree.len() {
            continue;
        }
        let half = |k: usize| u16::from_le_bytes([tree[i + k], tree[i + k + 1]]) as usize;
        let len = tree[i + 13] as usize;
        let Some(this) = tree.get(i + 14..i + 14 + len) else { continue };
        if this.eq_ignore_ascii_case(name.as_bytes()) {
            return Ok(Some((start + little(&tree, i + 4) as u64 * SECTOR, little(&tree, i + 8))));
        }
        todo.extend([half(0), half(2)].into_iter().filter(|&n| n != 0 && n != 0xFFFF));
    }
    Ok(None)
}

fn disc(f: &mut File) -> Result<Title, Odd> {
    let size = f.metadata()?.len();
    let mut found = None;
    for s in STARTS {
        if size > s + 33 * SECTOR && at(f, s + 32 * SECTOR, MARK.len())? == MARK {
            found = Some(s);
            break;
        }
    }
    let start = found.ok_or(Odd::Other)?;
    let Some((place, _)) = on_disc(f, start, "default.xex")? else {
        return Err(if on_disc(f, start, "default.xbe")?.is_some() { Odd::Older } else { Odd::Damaged("there is no program on it") });
    };
    Ok(Title { kind: Kind::Disc, ..program(f, place)? })
}

fn package(f: &mut File) -> Result<Title, Odd> {
    let b = at(f, 0, 0x1711)?;
    let kind = big(&b, 0x344);
    let text = |from: usize, letters: usize| {
        let all = b[from..from + letters * 2].chunks(2).map(|c| u16::from_be_bytes([c[0], c[1]])).take_while(|&c| c != 0);
        String::from_utf16_lossy(&all.collect::<Vec<_>>()).trim().to_string()
    };
    // Its own name, or that of the title it belongs to.
    let name = Some(text(0x411, 128)).filter(|n| !n.is_empty()).unwrap_or_else(|| text(0x1691, 64));
    match kind {
        // Installed from a disc, bought as a whole, a game by its title, a demo, an arcade game, one by a player.
        0x4000 | 0x7000 | 0xA_0000 | 0x8_0000 | 0xD_0000 | 0x200_0000 => {
            Ok(Title { id: big(&b, 0x360), disc: b[0x366], discs: b[0x367], kind: Kind::Package, name })
        }
        0x5000 => Err(Odd::Older),
        // A profile is none either, but it has a name that is wanted.
        0x1_0000 => Ok(Title { name, kind: Kind::Package, ..Default::default() }),
        _ => Err(Odd::Extra(kind)),
    }
}

/// Look at one file.
pub fn read(path: &Path) -> Result<Title, Odd> {
    let mut f = File::open(path)?;
    let size = f.metadata()?.len();
    if size < 0x20 {
        return Err(Odd::Other);
    }
    let head = at(&mut f, 0, 4)?;
    match &head[..] {
        b"XEX2" => program(&mut f, 0),
        b"XBEH" => Err(Odd::Older),
        b"CON " | b"LIVE" | b"PIRS" => package(&mut f),
        _ => match disc(&mut f) {
            Err(Odd::Other) if at(&mut f, size - 4, 4)? == [0x16, 0x9F, 0x52, 0xD6] => Ok(Title { kind: Kind::Archive, ..Default::default() }),
            r => r,
        },
    }
}

/// A game that was found in the folder with games.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub path: PathBuf,
    /// To see whether the file has changed since.
    pub size: u64,
    pub time: u64,
    pub title: Title,
}

impl Entry {
    /// What it is called on the disk, without everything people add to file names.
    pub fn file_name(&self) -> String {
        let program = self.title.kind == Kind::Program;
        let named = if program { self.path.parent() } else { Some(self.path.as_path()) };
        let whole = named.and_then(|p| p.file_name()).unwrap_or_default().to_string_lossy().into_owned();
        let stem = match whole.rsplit_once('.') {
            Some((s, e)) if !program && e.len() <= 4 && !e.contains(' ') => s.to_string(),
            _ => whole,
        };
        tidy(&stem)
    }
}

/// "Halo 3 (USA) [Disc 1]" is Halo 3.
fn tidy(name: &str) -> String {
    let (mut out, mut inside) = (String::new(), 0usize);
    for c in name.chars() {
        match c {
            '(' | '[' | '{' => inside += 1,
            ')' | ']' | '}' => inside = inside.saturating_sub(1),
            '_' if inside == 0 => out.push(' '),
            c if inside == 0 => out.push(c),
            _ => {}
        }
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if out.is_empty() { name.trim().into() } else { out }
}

/// Files that may be a game. Downloads have no ending, only a long row of letters and digits.
fn likely(name: &str) -> bool {
    let name = name.to_lowercase();
    match name.rsplit_once('.') {
        Some((_, e)) => matches!(e, "iso" | "xex" | "zar" | "con" | "live" | "pirs") && !name.starts_with('.'),
        None => name.len() >= 8,
    }
}

fn time_of(m: &std::fs::Metadata) -> u64 {
    m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())
}

/// All games in the folders. What has not changed since `before` is not read again, so that disks may
/// stay asleep.
pub fn scan(folders: &[PathBuf], before: &[Entry]) -> Vec<Entry> {
    let clock = std::time::Instant::now();
    let known: std::collections::HashMap<&Path, &Entry> = before.iter().map(|e| (e.path.as_path(), e)).collect();
    let (mut all, mut files, mut read_now, mut odd) = (vec![], 0, 0, 0);
    let mut todo: Vec<(PathBuf, usize)> = folders.iter().rev().map(|f| (f.clone(), 0)).collect();
    while let Some((dir, depth)) = todo.pop() {
        let list = match std::fs::read_dir(&dir) {
            Ok(l) => l,
            Err(e) => {
                note!(Warn, "xbox.scan", "a folder cannot be read"; folder = dir.display(), error = e);
                continue;
            }
        };
        let mut list: Vec<PathBuf> = list.flatten().map(|e| e.path()).collect();
        list.sort();
        let named = |p: &PathBuf| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        // The files of a disc: that is one game, whatever else is in there.
        let main = list.iter().find(|p| named(p).eq_ignore_ascii_case("default.xex")).cloned();
        let look = match main {
            Some(p) => vec![p],
            None => {
                // The parts of a large download are in a folder of their own beside it.
                let folders = list.iter().filter(|p| p.is_dir() && !named(p).to_lowercase().ends_with(".data") && !named(p).starts_with(['.', '$']));
                if depth < DEEP {
                    todo.extend(folders.rev().map(|p| (p.clone(), depth + 1)));
                }
                list.into_iter().filter(|p| likely(&named(p)) && p.is_file()).collect()
            }
        };
        for path in look {
            files += 1;
            let Ok(m) = std::fs::metadata(&path) else { continue };
            let (size, time) = (m.len(), time_of(&m));
            if let Some(e) = known.get(path.as_path()).filter(|e| (e.size, e.time) == (size, time)) {
                all.push((*e).clone());
                continue;
            }
            read_now += 1;
            match read(&path) {
                Ok(title) if title.kind == Kind::Package && title.id == 0 => {}
                Ok(title) => {
                    note!(Debug, "xbox.scan", "a game"; title = format_args!("{:08X}", title.id), disc = title.disc, kind = format_args!("{:?}", title.kind), file = path.display());
                    all.push(Entry { path, size, time, title });
                }
                Err(Odd::Other | Odd::Extra(_)) => {}
                Err(e) => {
                    odd += 1;
                    note!(Warn, "xbox.scan", "a file is no game that can be played"; file = path.display(), why = e);
                }
            }
        }
        if files > MANY {
            note!(Warn, "xbox.scan", "stopped looking, because there are too many files"; files = files);
            break;
        }
    }
    note!(Info, "xbox.scan", "looked for games"; folders = folders.len(), files = files, read = read_now, found = all.len(), odd = odd, ms = clock.elapsed().as_millis());
    all
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::log::tests::said;
    use std::fs;

    pub(crate) fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rx360-title-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }
    fn put(b: &mut [u8], i: usize, v: &[u8]) {
        b[i..i + v.len()].copy_from_slice(v);
    }
    /// A program with nothing in it but what it says about itself.
    pub(crate) fn xex(id: u32, disc: u8, discs: u8) -> Vec<u8> {
        let mut b = vec![0; 0x200];
        put(&mut b, 0, b"XEX2");
        put(&mut b, 8, &0x200u32.to_be_bytes());
        put(&mut b, 0x14, &3u32.to_be_bytes());
        for (i, (k, v)) in [(0x0001_0100u32, 7u32), (0x0004_0006, 0x100), (0x000E_0001, 1)].into_iter().enumerate() {
            put(&mut b, 0x18 + i * 8, &k.to_be_bytes());
            put(&mut b, 0x1C + i * 8, &v.to_be_bytes());
        }
        put(&mut b, 0x10C, &id.to_be_bytes());
        put(&mut b, 0x112, &[disc, discs]);
        b
    }
    /// A disc whose main folder is a small tree with `name` on a branch.
    pub(crate) fn iso(start: u64, name: &str, inside: &[u8]) -> Vec<u8> {
        let (s, k) = (start as usize, SECTOR as usize);
        let mut b = vec![0; s + 60 * k];
        put(&mut b, s + 32 * k, MARK);
        put(&mut b, s + 32 * k + 20, &40u32.to_le_bytes());
        put(&mut b, s + 32 * k + 24, &2048u32.to_le_bytes());
        let mut entry = |n: usize, l: u16, r: u16, sector: u32, len: usize, name: &str| {
            let i = s + 40 * k + n * 4;
            put(&mut b, i, &l.to_le_bytes());
            put(&mut b, i + 2, &r.to_le_bytes());
            put(&mut b, i + 4, &sector.to_le_bytes());
            put(&mut b, i + 8, &(len as u32).to_le_bytes());
            put(&mut b, i + 13, &[name.len() as u8]);
            put(&mut b, i + 14, name.as_bytes());
        };
        // The last one leads back to the first, as only a damaged disc would have it.
        entry(0, 10, 20, 50, 5, "media");
        entry(10, 0, 0xFFFF, 0, 0, "avatar");
        entry(20, 30, 0, 50, 9, "nxeart");
        entry(30, 0, 20, 45, inside.len(), name);
        put(&mut b, s + 45 * k, inside);
        b
    }
    pub(crate) fn stfs(magic: &[u8; 4], kind: u32, id: u32, name: &str) -> Vec<u8> {
        let mut b = vec![0; 0xA000];
        put(&mut b, 0, magic);
        put(&mut b, 0x344, &kind.to_be_bytes());
        put(&mut b, 0x360, &id.to_be_bytes());
        put(&mut b, 0x366, &[1, 1]);
        let wide: Vec<u8> = name.encode_utf16().flat_map(u16::to_be_bytes).collect();
        put(&mut b, 0x411, &wide);
        b
    }
    fn of(b: &[u8]) -> Result<Title, Odd> {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!("rx360-title-one-{}-{n}", std::process::id()));
        fs::write(&p, b).unwrap();
        let r = read(&p);
        fs::remove_file(p).unwrap();
        r
    }

    #[test]
    fn a_program_says_which_game_it_is() {
        assert_eq!(of(&xex(0x4D53_07E6, 1, 2)).unwrap(), Title { id: 0x4D53_07E6, disc: 1, discs: 2, ..Default::default() });
        // One that says nothing can still be played.
        let mut b = xex(5, 1, 1);
        put(&mut b, 0x20, &[0; 4]);
        assert_eq!(of(&b).unwrap().id, 0);
        assert!(matches!(of(b"XBEH and some more of what an old game has"), Err(Odd::Older)));
        for cut in [0x19, 0x30, 0x105, 0x117] {
            assert!(matches!(of(&xex(5, 1, 1)[..cut.max(0x20)]), Err(Odd::Damaged(_))), "{cut:x}");
        }
        let mut b = xex(5, 1, 1);
        put(&mut b, 0x14, &[0xFF; 4]);
        assert!(matches!(of(&b), Err(Odd::Damaged(_))), "it does not ask for all the memory there is");
    }

    #[test]
    fn a_disc_is_known_however_it_was_copied() {
        for start in &STARTS[..4] {
            let t = of(&iso(*start, "Default.XEX", &xex(0x5454_082B, 1, 1))).unwrap();
            assert_eq!((t.id, t.kind), (0x5454_082B, Kind::Disc), "from {start:x}");
        }
        assert!(matches!(of(&iso(0, "default.xbe", b"XBEH")), Err(Odd::Older)));
        assert!(matches!(of(&iso(0, "other.xex", &xex(1, 1, 1))), Err(Odd::Damaged(_))));
        assert!(matches!(of(&iso(0, "default.xex", b"nonsense which is long enough")), Err(Odd::Damaged(_))));
        assert!(matches!(of(&vec![0; 100_000]), Err(Odd::Other)), "a film or anything else");
        // The list of files is past the end.
        let mut b = iso(0, "default.xex", &xex(1, 1, 1));
        put(&mut b, 32 * 2048 + 20, &0x7FFF_FFFFu32.to_le_bytes());
        assert!(matches!(of(&b), Err(Odd::Damaged(_))));
    }

    #[test]
    fn a_download_says_it_on_the_outside() {
        let t = of(&stfs(b"LIVE", 0xD_0000, 0x5841_0889, "Limbo ")).unwrap();
        assert_eq!((t.id, t.name.as_str(), t.kind), (0x5841_0889, "Limbo", Kind::Package));
        assert_eq!(of(&stfs(b"PIRS", 0x7000, 1, "Über 日本")).unwrap().name, "Über 日本");
        for (kind, what) in [(1, "a save"), (2, "an extra"), (0xB_0000, "an update"), (0x3_0000, "a theme")] {
            assert!(matches!(of(&stfs(b"CON ", kind, 1, "x")), Err(Odd::Extra(k)) if k == kind), "{what}");
        }
        assert_eq!(of(&stfs(b"CON ", 0x1_0000, 1, "Ann")).unwrap(), Title { name: "Ann".into(), kind: Kind::Package, ..Default::default() }, "a profile");
        assert!(matches!(of(&stfs(b"LIVE", 0x7000, 1, "x")[..0x1000]), Err(Odd::Damaged(_))));
        let mut zar = vec![7; 5000];
        zar.extend([0x61, 0xBF, 0x3A, 0x01, 0x16, 0x9F, 0x52, 0xD6]);
        assert_eq!(of(&zar).unwrap().kind, Kind::Archive);
    }

    #[test]
    fn file_names_lose_what_people_add_to_them() {
        let of = |path: &str, kind| Entry { path: path.into(), title: Title { kind, ..Default::default() }, ..Default::default() }.file_name();
        assert_eq!(of("/g/Halo 3 (USA) [Disc 1].iso", Kind::Disc), "Halo 3");
        assert_eq!(of("/g/Ninety_Nine_Nights.zar", Kind::Archive), "Ninety Nine Nights");
        assert_eq!(of("/g/Mr. Driller Online/default.xex", Kind::Program), "Mr. Driller Online");
        assert_eq!(of("/g/Vol. 2", Kind::Package), "Vol. 2");
        assert_eq!(of("/g/(unnamed).iso", Kind::Disc), "(unnamed)");
    }

    #[test]
    fn a_folder_of_games_is_looked_through() {
        let d = dir("scan");
        let put = |p: &str, b: &[u8]| {
            fs::create_dir_all(d.join(p).parent().unwrap()).unwrap();
            fs::write(d.join(p), b).unwrap();
        };
        put("b.iso", &iso(0, "default.xex", &xex(2, 1, 1)));
        put("A game/default.xex", &xex(1, 1, 1));
        put("A game/extras/default.xex", &xex(9, 1, 1));
        put("A game/tool.xex", &xex(9, 1, 1));
        put("4D5307E6/000D0000/0123456789ABCDEF0123456789ABCDEF01234567", &stfs(b"LIVE", 0xD_0000, 3, "Arcade"));
        put("4D5307E6/00000002/1123456789ABCDEF0123456789ABCDEF01234567", &stfs(b"LIVE", 2, 3, "Extra"));
        put("big/00007000/ABCDEF0123456789", &stfs(b"PIRS", 0x7000, 4, "Large"));
        put("big/00007000/ABCDEF0123456789.data/Data0000", &stfs(b"PIRS", 0x7000, 5, "part"));
        put("a/b/c/d/e/deep.iso", &iso(0, "default.xex", &xex(6, 1, 1)));
        put("a/b/c/d/e/f/too deep.iso", &iso(0, "default.xex", &xex(7, 1, 1)));
        put("readme.txt", b"XEX2 is only a word in here, and this is long enough");
        put("broken.iso", &iso(0, "default.xex", b"nonsense which is long enough"));
        said();
        let v = scan(&[d.clone(), d.join("gone")], &[]);
        let ids: Vec<u32> = v.iter().map(|e| e.title.id).collect();
        assert_eq!(ids, [2, 3, 1, 6, 4], "in the order of their folders");
        let lines = said();
        assert!(lines.iter().any(|l| l.starts_with("WARN  xbox.scan") && l.contains("broken.iso")), "{lines:#?}");
        assert!(lines.iter().any(|l| l.contains("a folder cannot be read") && l.contains("gone")));
        let last = lines.last().unwrap();
        assert!(last.contains(r#""looked for games" folders=2 files=7 read=7 found=5 odd=1 ms="#), "{last}");

        // Nothing is opened again until it changes.
        assert_eq!(scan(std::slice::from_ref(&d), &v), v);
        assert!(said().last().unwrap().contains(" read=2 "), "only the two that were no games");
        let mut b = iso(0, "default.xex", &xex(8, 1, 1));
        b.push(0);
        put("b.iso", &b);
        assert_eq!(scan(std::slice::from_ref(&d), &v)[0].title.id, 8);
        fs::remove_dir_all(d).unwrap();
    }
}
