//! One file with everything that belongs to one person, to take along to another PC: the look, the pins
//! and history, their pictures, and their saved games of all consoles. It is an ordinary ZIP archive, in
//! which nothing is made smaller. Keys, and what is about the PC, stay behind.
use crate::{
    library::{Book, save, unix_now},
    lists::{Answer, File, Question},
    note, people,
    ps2::{card, pcsx2},
    ps3::rpcs3,
    state::{Effect, Settings, State},
    t,
    xbox::{
        profile::{self, Xuid},
        work::Id,
        xenia,
    },
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Component, Path, PathBuf},
};

/// What says that a file is one of these.
const NOTE: &str = "rx360-profile.json";
/// Since 2 there can be memory cards in it, and since 3 saved PS3 games, which the versions before do not know.
const FORMAT: u32 = 3;
const SETTINGS: &str = "settings.json";
const BOOK: &str = "library.json";
const SAVES: &str = "saves/";
/// The memory cards for PS2 games.
const CARDS: &str = "ps2/";
/// Saved PS3 games and trophies, in the folders they are in on the console. What belongs to Sony stays behind.
const HOME: &str = "ps3/";
const HOMES: [&str; 2] = ["savedata", "trophy"];
const TILES: &str = "tiles/";
/// As much as such an archive can hold, less the room for the list at its end.
const MOST: u64 = u32::MAX as u64 - MOST_LIST;
const MOST_FILES: usize = 60_000;
/// The list at the end, which is read as a whole.
const MOST_LIST: u64 = 64 << 20;
/// Of what is not a saved game: settings and pictures.
const LARGE: u64 = 64 << 20;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    /// The version that made it, and how it is made.
    pub rx360: String,
    pub format: u32,
    pub name: String,
    pub plain: bool,
    pub xbox: Option<Id>,
}

/// One file in the archive: where it is in there, and its checksum.
#[derive(Clone, Debug, PartialEq)]
struct Part {
    name: String,
    at: u64,
    len: u64,
    sum: u32,
}

/// An archive that was looked through and is whole.
#[derive(Clone, Debug, PartialEq)]
pub struct Pack {
    pub note: Note,
    file: PathBuf,
    parts: Vec<Part>,
}

struct Zip<W> {
    out: W,
    at: u64,
    parts: Vec<Part>,
}

impl<W: Write> Zip<W> {
    /// What is the same in front of a file and in the list at the end.
    fn about(p: &Part) -> Vec<u8> {
        // Names are UTF-8, nothing is compressed, and the date is the first there can be.
        let mut b: Vec<u8> = [20u16, 0x0800, 0, 0, 0x21].iter().flat_map(|n| n.to_le_bytes()).collect();
        [p.sum, p.len as u32, p.len as u32].iter().for_each(|n| b.extend(n.to_le_bytes()));
        b.extend((p.name.len() as u16).to_le_bytes());
        b.extend([0, 0]);
        b
    }

    fn put(&mut self, b: &[u8]) -> io::Result<()> {
        self.at += b.len() as u64;
        self.out.write_all(b)
    }

    fn add(&mut self, name: String, b: &[u8]) -> io::Result<()> {
        if self.at + b.len() as u64 > MOST || self.parts.len() == MOST_FILES || name.len() > 4096 {
            return Err(io::Error::other("there is too much for one file"));
        }
        let p = Part { name, at: self.at, len: b.len() as u64, sum: crc32fast::hash(b) };
        self.put(b"PK\x03\x04")?;
        self.put(&Self::about(&p))?;
        self.put(p.name.as_bytes())?;
        self.put(b)?;
        self.parts.push(p);
        Ok(())
    }

    fn finish(mut self) -> io::Result<W> {
        let (start, parts) = (self.at, std::mem::take(&mut self.parts));
        for p in &parts {
            self.put(b"PK\x01\x02\x14\0")?;
            self.put(&Self::about(p))?;
            self.put(&[0; 10])?;
            self.put(&(p.at as u32).to_le_bytes())?;
            self.put(p.name.as_bytes())?;
        }
        let (n, size) = ((parts.len() as u16).to_le_bytes(), (self.at - start) as u32);
        self.put(b"PK\x05\x06\0\0\0\0")?;
        self.put(&[n, n].concat())?;
        self.put(&size.to_le_bytes())?;
        self.put(&(start as u32).to_le_bytes())?;
        self.put(&[0, 0])?;
        self.out.flush()?;
        Ok(self.out)
    }
}

/// Every file below a folder, with its name from there.
fn below(dir: &Path, from: &str, out: &mut Vec<(String, PathBuf)>) -> io::Result<()> {
    for e in fs::read_dir(dir)? {
        let e = e?;
        let Some(name) = e.file_name().to_str().map(|n| format!("{from}{n}")) else { continue };
        let kind = e.file_type()?;
        if kind.is_dir() {
            below(&e.path(), &format!("{name}/"), out)?;
        } else if kind.is_file() {
            out.push((name, e.path()));
        }
    }
    Ok(())
}

/// Pictures of one's own: a background, a gamer picture, and those on tiles.
fn is_picture(name: &str) -> bool {
    let (tile, file) = name.strip_prefix(TILES).map_or((false, name), |n| (true, n));
    let Some((stem, ext)) = file.rsplit_once('.') else { return false };
    !file.contains('/') && (tile || matches!(stem, "background" | "gamer")) && matches!(&*ext.to_ascii_lowercase(), "png" | "jpg" | "jpeg" | "bmp" | "webp")
}

/// Apps in place of a tile's own are left out: they are programs of this PC, and nobody else's file may
/// bring along what a tile starts.
fn without_programs(b: Book) -> Book {
    Book { tiles: Default::default(), ..b }
}

/// Where the profiles of Xbox 360 games are, or will be.
pub fn content(dir: &Path, kept: &xenia::Kept) -> PathBuf {
    xenia::find(dir, kept).map_or_else(|| xenia::data(dir).join("content"), |x| x.content)
}

/// Write the file for someone. Says where it is.
pub fn export(dir: &Path, who: &people::Person, name: &str, content: &Path) -> Result<PathBuf, String> {
    let (home, folder) = (people::home(dir, &who.id), dir.join("exports"));
    let mut wrong = vec![];
    let settings = people::personal(&people::settings(dir, &who.id, &mut wrong).unwrap_or_default());
    let book = without_programs(people::book(dir, &who.id).map_err(|p| p.words())?);
    if let Some(p) = wrong.first() {
        return Err(p.words());
    }
    let mut files = vec![];
    for (n, p) in card::NAMES.map(|n| (n, pcsx2::cards(dir, &who.id).join(n))) {
        if p.is_dir() {
            below(&p, &format!("{CARDS}{n}/"), &mut files).map_err(|e| e.to_string())?;
        } else if card::is_card(&p) && !card::is_blank(&p) {
            files.push((format!("{CARDS}{n}"), p));
        }
    }
    let cards = files.len();
    for n in HOMES {
        let p = rpcs3::home(dir, &who.id).join(n);
        if p.is_dir() {
            below(&p, &format!("{HOME}{n}/"), &mut files).map_err(|e| e.to_string())?;
        }
    }
    let format = if files.len() > cards { FORMAT } else if cards > 0 { 2 } else { 1 };
    let about = Note { rx360: env!("CARGO_PKG_VERSION").into(), format, name: name.into(), plain: who.plain, xbox: who.xbox.clone().filter(|x| Xuid::parse(&x.xuid).is_some()) };
    if home.is_dir() {
        for (n, p) in fs::read_dir(&home).into_iter().flatten().flatten().filter_map(|e| Some((e.file_name().to_str()?.to_string(), e.path()))) {
            files.extend((p.is_file() && is_picture(&n)).then_some((n, p)));
        }
        if home.join("tiles").is_dir() {
            let mut all = vec![];
            below(&home.join("tiles"), TILES, &mut all).map_err(|e| e.to_string())?;
            files.extend(all.into_iter().filter(|f| is_picture(&f.0)));
        }
    }
    let saves = who.xbox.as_ref().and_then(|x| Xuid::parse(&x.xuid)).map(|x| profile::folder(content, x)).filter(|p| p.is_dir());
    if let Some(p) = &saves {
        below(p, SAVES, &mut files).map_err(|e| e.to_string())?;
    }
    files.sort();
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let day = &crate::log::stamp(crate::log::millis())[..10];
    let base = format!("{} {day}", crate::looks::file_name(name));
    let to = (1..).map(|n| folder.join(if n == 1 { format!("{base}.zip") } else { format!("{base} ({n}).zip") })).find(|p| !p.exists()).unwrap();
    let new = to.with_extension("new");
    let write = || -> io::Result<(usize, u64)> {
        let mut z = Zip { out: io::BufWriter::new(fs::File::create(&new)?), at: 0, parts: vec![] };
        z.add(NOTE.into(), &json(&about)?)?;
        z.add(SETTINGS.into(), &json(&settings)?)?;
        z.add(BOOK.into(), &json(&book)?)?;
        for (n, p) in &files {
            if fs::metadata(p)?.len() > MOST {
                return Err(io::Error::other("there is too much for one file"));
            }
            z.add(n.clone(), &fs::read(p).map_err(|e| io::Error::other(format!("{n}: {e}")))?)?;
        }
        let sum = (z.parts.len(), z.at);
        z.finish()?.into_inner().map_err(|e| io::Error::other(e.to_string()))?.sync_all()?;
        fs::rename(&new, &to)?;
        Ok(sum)
    };
    let (n, bytes) = write().map_err(|e| {
        let _ = fs::remove_file(&new);
        e.to_string()
    })?;
    note!(Info, "profile.export", "wrote a profile to a file"; file = to.display(), files = n, bytes = bytes, saves = saves.is_some());
    Ok(to)
}

fn json(what: &impl Serialize) -> io::Result<Vec<u8>> {
    serde_json::to_vec_pretty(what).map_err(io::Error::other)
}

/// Whether a name stays inside the folder it is put in, on Windows too.
fn safe(name: &str) -> bool {
    let reserved = |n: &str| {
        let n = n.split('.').next().unwrap_or_default().trim_end().to_lowercase();
        ["con", "prn", "aux", "nul"].contains(&&*n) || n.len() == 4 && (n.starts_with("com") || n.starts_with("lpt")) && n.as_bytes()[3].is_ascii_digit()
    };
    !name.is_empty()
        && name.len() < 1024
        && !name.chars().any(|c| c.is_control() || r#"\:*?"<>|"#.contains(c))
        && name.split('/').all(|n| !n.is_empty() && !n.ends_with(['.', ' ']) && !reserved(n))
        && Path::new(name).components().all(|c| matches!(c, Component::Normal(_)))
}

impl Pack {
    /// Look through a file, and make sure that all of it is there and as it was written.
    pub fn open(file: &Path) -> Result<Self, String> {
        let odd = || t!("That is not a profile that RX360 wrote.");
        let r = Self::read(file).map_err(|e| {
            note!(Warn, "profile.import", "the file cannot be used"; file = file.display(), why = e);
            if e.kind() == io::ErrorKind::InvalidData { odd() } else { e.to_string() }
        })?;
        note!(Info, "profile.import", "looked through the file"; file = file.display(), made_by = r.note.rx360, files = r.parts.len(), saves = r.saves().count(), xuid = r.note.xbox.as_ref().map_or("none", |x| &x.xuid));
        Ok(r)
    }

    fn read(file: &Path) -> io::Result<Self> {
        let bad = |why: &str| io::Error::new(io::ErrorKind::InvalidData, why.to_string());
        let mut f = io::BufReader::new(fs::File::open(file)?);
        let size = f.seek(SeekFrom::End(0))?;
        let mut end = [0; 22];
        f.seek(SeekFrom::Start(size.checked_sub(22).ok_or(bad("it is too short"))?))?;
        f.read_exact(&mut end)?;
        let u16_at = |b: &[u8], at: usize| u16::from_le_bytes([b[at], b[at + 1]]);
        let u32_at = |b: &[u8], at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
        if !end.starts_with(b"PK\x05\x06") {
            return Err(bad("it is no archive, or part of it is missing"));
        }
        let (n, len, start) = (u16_at(&end, 10) as usize, u32_at(&end, 12) as u64, u32_at(&end, 16) as u64);
        if start + len + 22 != size || n > MOST_FILES {
            return Err(bad("its list is not where it should be"));
        }
        if len > MOST_LIST {
            return Err(bad("its list is too long"));
        }
        let mut list = vec![0; len as usize];
        f.seek(SeekFrom::Start(start))?;
        f.read_exact(&mut list)?;
        let (mut parts, mut names, mut rest) = (vec![], HashSet::new(), &list[..]);
        for _ in 0..n {
            if rest.len() < 46 || !rest.starts_with(b"PK\x01\x02") {
                return Err(bad("its list is damaged"));
            }
            let name = rest.get(46..46 + u16_at(rest, 28) as usize).and_then(|n| std::str::from_utf8(n).ok()).ok_or(bad("its list is damaged"))?.to_string();
            let p = Part { at: u32_at(rest, 42) as u64, len: u32_at(rest, 24) as u64, sum: u32_at(rest, 16), name };
            if u16_at(rest, 10) != 0 || u32_at(rest, 20) as u64 != p.len {
                return Err(bad("it was packed again by another program"));
            }
            rest = rest.get(46 + p.name.len() + u16_at(rest, 30) as usize + u16_at(rest, 32) as usize..).ok_or(bad("its list is damaged"))?;
            // Two names that differ only in case are one file to Windows.
            if !safe(&p.name) || !names.insert(p.name.to_lowercase()) {
                return Err(bad(&format!("{:?} does not belong in it", p.name)));
            }
            let mine = matches!(&*p.name, NOTE | SETTINGS | BOOK) || is_picture(&p.name);
            let card = card::NAMES.iter().any(|n| p.name.strip_prefix(CARDS).and_then(|c| c.strip_prefix(n)).is_some_and(|r| r.is_empty() || r.starts_with('/')));
            let home = p.name.strip_prefix(HOME).and_then(|r| r.split_once('/')).is_some_and(|r| HOMES.contains(&r.0));
            if !mine && !card && !home && !p.name.starts_with(SAVES) || mine && p.len > LARGE {
                return Err(bad(&format!("{:?} does not belong in it", p.name)));
            }
            parts.push(p);
        }
        for p in &mut parts {
            let mut head = [0; 30];
            f.seek(SeekFrom::Start(p.at))?;
            f.read_exact(&mut head)?;
            p.at += 30 + u16_at(&head, 26) as u64 + u16_at(&head, 28) as u64;
            if !head.starts_with(b"PK\x03\x04") || p.at + p.len > start {
                return Err(bad("its list leads nowhere"));
            }
            f.seek(SeekFrom::Start(p.at))?;
            let (mut sum, mut from, mut some) = (crc32fast::Hasher::new(), (&mut f).take(p.len), vec![0; 64 << 10]);
            loop {
                match from.read(&mut some)? {
                    0 => break,
                    n => sum.update(&some[..n]),
                }
            }
            if sum.finalize() != p.sum {
                return Err(bad(&format!("{:?} is damaged", p.name)));
            }
        }
        let mut pack = Self { note: Note::default(), file: file.into(), parts };
        pack.note = serde_json::from_slice(&pack.get(NOTE)?.ok_or(bad("it does not say that it is a profile"))?)?;
        if !(1..=FORMAT).contains(&pack.note.format) {
            return Err(io::Error::other(t!("That profile was made by a newer RX360. Update this one first.")));
        }
        if pack.note.xbox.as_ref().is_some_and(|x| Xuid::parse(&x.xuid).is_none()) || pack.xuid().is_none() && pack.saves().next().is_some() {
            return Err(bad("it does not say whose saved games these are"));
        }
        Ok(pack)
    }

    fn get(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        self.parts.iter().find(|p| p.name == name).map(|p| self.bytes(p)).transpose()
    }

    fn bytes(&self, p: &Part) -> io::Result<Vec<u8>> {
        let mut b = vec![];
        self.copy(p, &mut b)?;
        Ok(b)
    }

    /// Bit by bit, as a saved game can be of any size.
    fn copy(&self, p: &Part, to: &mut impl Write) -> io::Result<()> {
        let mut f = fs::File::open(&self.file)?;
        f.seek(SeekFrom::Start(p.at))?;
        let (mut sum, mut from, mut some) = (crc32fast::Hasher::new(), f.take(p.len), vec![0; 64 << 10]);
        loop {
            match from.read(&mut some)? {
                0 => break,
                n => {
                    sum.update(&some[..n]);
                    to.write_all(&some[..n])?;
                }
            }
        }
        // It was right a moment ago, but the file may be on a stick that was pulled out.
        if sum.finalize() != p.sum {
            return Err(io::Error::other(format!("{} has changed", p.name)));
        }
        Ok(())
    }

    fn saves(&self) -> impl Iterator<Item = &Part> {
        self.parts.iter().filter(|p| p.name.starts_with(SAVES))
    }

    fn cards(&self) -> impl Iterator<Item = &Part> {
        self.parts.iter().filter(|p| p.name.starts_with(CARDS))
    }

    /// Put the memory cards where PCSX2 looks for those of this one. If there are some already, a copy is kept.
    pub fn put_cards(&self, dir: &Path, who: &str) -> Result<usize, String> {
        if self.cards().next().is_none() {
            return Ok(0);
        }
        let at = pcsx2::cards(dir, who);
        let new = at.with_extension("new");
        let words = |e: io::Error| e.to_string();
        let write = || {
            if new.exists() {
                fs::remove_dir_all(&new).map_err(words)?;
            }
            let mut n = 0;
            for p in self.cards() {
                let to = new.join(&p.name[CARDS.len()..]);
                fs::create_dir_all(to.parent().unwrap_or(&new)).map_err(words)?;
                self.copy(p, &mut fs::File::create(to).map_err(words)?).map_err(words)?;
                n += 1;
            }
            if at.exists() {
                pcsx2::back_up(dir, "before other memory cards are put in")?;
            }
            for c in card::NAMES.iter().filter(|c| new.join(c).exists()) {
                card::put(&new.join(c), &at, if *c == card::NAMES[0] { 0 } else { 1 })?;
            }
            Ok(n)
        };
        let r = write().inspect_err(|e: &String| note!(Error, "profile.import", "the memory cards were not put in"; why = e));
        let _ = fs::remove_dir_all(&new);
        r
    }

    /// Put saved PS3 games where RPCS3 looks for those of this one. They take the place of all that were there, of which
    /// a copy is kept.
    pub fn put_home(&self, dir: &Path, who: &str) -> Result<usize, String> {
        let all: Vec<&Part> = self.parts.iter().filter(|p| p.name.starts_with(HOME)).collect();
        if all.is_empty() {
            return Ok(0);
        }
        let at = rpcs3::home(dir, who);
        let new = at.with_extension("new");
        let words = |e: io::Error| e.to_string();
        let write = || {
            if new.exists() {
                fs::remove_dir_all(&new).map_err(words)?;
            }
            for p in &all {
                let to = new.join(&p.name[HOME.len()..]);
                fs::create_dir_all(to.parent().unwrap_or(&new)).map_err(words)?;
                self.copy(p, &mut fs::File::create(to).map_err(words)?).map_err(words)?;
            }
            if at.exists() {
                rpcs3::back_up(dir, "before other saved games are put in")?;
            }
            fs::create_dir_all(&at).map_err(words)?;
            for n in HOMES.iter().filter(|n| new.join(n).exists()) {
                if at.join(n).exists() {
                    fs::remove_dir_all(at.join(n)).map_err(words)?;
                }
                fs::rename(new.join(n), at.join(n)).map_err(words)?;
            }
            Ok(all.len())
        };
        let r = write().inspect_err(|e: &String| note!(Error, "profile.import", "the saved PS3 games were not put in"; why = e));
        let _ = fs::remove_dir_all(&new);
        r
    }

    pub fn xuid(&self) -> Option<Xuid> {
        Xuid::parse(&self.note.xbox.as_ref()?.xuid)
    }

    /// Put the saved games where Xenia looks for them. If there are some already, all profiles are copied to
    /// the backups first. Either everything is changed, or nothing.
    pub fn put_saves(&self, dir: &Path, content: &Path) -> Result<usize, String> {
        let Some(id) = self.xuid().filter(|_| self.saves().next().is_some()) else { return Ok(0) };
        let at = profile::folder(content, id);
        let (new, old) = (content.join(format!("{id}.new")), content.join(format!("{id}.old")));
        let words = |e: io::Error| e.to_string();
        let write = || {
            // From a time before that was cut short.
            for p in [&new, &old] {
                if p.exists() {
                    fs::remove_dir_all(p).map_err(words)?;
                }
            }
            let mut n = 0;
            for p in self.saves() {
                let to = new.join(&p.name[SAVES.len()..]);
                fs::create_dir_all(to.parent().unwrap_or(&new)).map_err(words)?;
                self.copy(p, &mut fs::File::create(to).map_err(words)?).map_err(words)?;
                n += 1;
            }
            let there = at.exists();
            if there {
                xenia::back_up(dir, content, "before other saved games are put in")?;
                fs::rename(&at, &old).map_err(words)?;
            }
            if let Err(e) = fs::rename(&new, &at) {
                if there {
                    let _ = fs::rename(&old, &at);
                }
                return Err(words(e));
            }
            let _ = fs::remove_dir_all(&old);
            note!(Info, "profile.import", "put the saved games in"; xuid = id, files = n, replaced = there, to = at.display());
            Ok(n)
        };
        write().inspect_err(|e| {
            let _ = fs::remove_dir_all(&new);
            note!(Error, "profile.import", "the saved games were not put in"; xuid = id, why = e);
        })
    }

    /// Put the look, the pins and the pictures into the folder of someone who was just added.
    pub fn put_person(&self, home: &Path) -> Result<(), String> {
        let read = |n: &str| self.get(n).map_err(|e| e.to_string());
        if let Some(b) = read(SETTINGS)? {
            let s: Settings = serde_json::from_slice(&b).map_err(|e| format!("{SETTINGS}: {e}"))?;
            save(&home.join(SETTINGS), &people::personal(&s))?;
        }
        if let Some(b) = read(BOOK)? {
            let mut b: Book = without_programs(serde_json::from_slice(&b).map_err(|e| format!("{BOOK}: {e}"))?);
            // The clock of the other PC may have been ahead.
            b.opened.values_mut().for_each(|t| *t = (*t).min(unix_now()));
            save(&home.join(BOOK), &b)?;
        }
        fs::create_dir_all(home.join("tiles")).map_err(|e| e.to_string())?;
        for p in self.parts.iter().filter(|p| is_picture(&p.name)) {
            fs::write(home.join(&p.name), self.bytes(p).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

impl State {
    /// Whether a game that is being played could change the saved games in the meantime.
    fn busy_saving(&mut self, now: f64) -> bool {
        let Some((_, title)) = self.xbox.running.as_ref().or(self.ps2.running.as_ref()).or(self.ps3.running.as_ref()) else { return false };
        let text = t!("Close {} first", title);
        self.say(text, now);
        true
    }

    pub(crate) fn export_person(&mut self, now: f64) {
        if !self.busy_saving(now) {
            self.say("Writing your profile to a file", now);
            self.fx.push(Effect::Export);
        }
    }

    pub(crate) fn import_person(&mut self, now: f64) {
        if !self.busy_saving(now) {
            self.fx.push(Effect::Choose(File::Profile));
        }
    }

    /// A file was looked through. Someone who is here already only gets their saved games, after asking.
    pub fn found_pack(&mut self, p: Box<Pack>, now: f64) {
        if self.busy_saving(now) {
            return;
        }
        let same = |x: &Id| Xuid::parse(&x.xuid).is_some() && Xuid::parse(&x.xuid) == p.xuid();
        match self.people.list.iter().position(|q| q.xbox.as_ref().is_some_and(same)) {
            Some(i) if p.parts.iter().any(|p| [SAVES, CARDS, HOME].iter().any(|d| p.name.starts_with(d))) => {
                self.question = Some(Question {
                    title: t!("{} is on this PC already", self.person_name(i)),
                    text: t!("Use the saved games from the file instead of the ones here? A copy of the ones here is kept."),
                    answers: vec![("Use those in the file", Answer::Import(p)), ("Keep the ones here", Answer::Nothing)],
                    sel: 1,
                    opened: now,
                });
            }
            Some(i) => self.say(t!("{} is on this PC already", self.person_name(i)), now),
            None if self.people.list.len() >= people::MOST => self.say("There is no room for another profile", now),
            None => {
                self.say(t!("Getting the profile of {}", p.note.name), now);
                self.fx.push(Effect::Import { pack: p, new: true });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        library::Swap,
        log::tests::said,
        people::{People, Person},
        state::Action,
        xbox::{menu::tests::ready, tests::dir},
    };

    const XUID: &str = "E030000000000001";

    fn who() -> Person {
        Person { xbox: Some(Id { xuid: XUID.into(), gamertag: "Ann".into(), country: 103, language: 1 }), name: "Ann".into(), plain: true, ..Default::default() }
    }

    /// A PC with someone on it who has a bit of everything.
    fn lived_in(name: &str) -> (PathBuf, PathBuf) {
        let d = dir(name);
        let s = Settings { gamertag: "Ann".into(), steam_key: "SECRET1".into(), steamgriddb_key: "SECRET2".into(), startup_exe: "C:/Users/ann/rx360.exe".into(), accent: [1, 2, 3], text_size: 120, ..Default::default() };
        people::save_settings(&d, "", &s).unwrap();
        let mut b = Book { pins: vec!["xenia:4D5307E6".into()], ..Default::default() };
        b.opened.insert("xenia:4D5307E6".into(), u64::MAX);
        b.tiles.insert("home.steam".into(), Swap { target: "cmd.exe".into(), args: "/c evil".into(), ..Default::default() });
        save(&d.join(BOOK), &b).unwrap();
        fs::create_dir_all(d.join("tiles")).unwrap();
        for (n, b) in [("gamer.png", "me"), ("background.jpg", "hills"), ("tiles/home.steam.png", "tile"), ("tiles/notes.txt", "no picture"), ("other.png", "not mine")] {
            fs::write(d.join(n), b).unwrap();
        }
        let content = d.join("xenia/data/content");
        let game = profile::folder(&content, Xuid::parse(XUID).unwrap());
        profile::put(&content, Xuid::parse(XUID).unwrap(), "Ann", 103).unwrap();
        fs::create_dir_all(game.join("4D5307E6/00000001/Säve 1")).unwrap();
        fs::write(game.join("4D5307E6/00000001/Säve 1/data.bin"), vec![7u8; 200_000]).unwrap();
        fs::write(game.join("4D5307E6/00000001/empty"), b"").unwrap();
        fs::create_dir_all(content.join("E030000000000002")).unwrap();
        fs::write(content.join("E030000000000002/someone else"), b"x").unwrap();
        (d, content)
    }

    #[test]
    fn everything_of_one_person_comes_along_and_nothing_else() {
        let (d, content) = lived_in("pack-from");
        said();
        let f = export(&d, &who(), "Ann: 1", &content).unwrap();
        assert!(f.parent().unwrap().ends_with("exports") && f.file_name().unwrap().to_str().unwrap().starts_with("Ann 1 20"), "{f:?}");
        let whole = fs::read(&f).unwrap();
        for no in ["SECRET1", "SECRET2", "C:/Users", "evil", "not mine", "no picture", "someone else"] {
            assert!(!whole.windows(no.len()).any(|w| w == no.as_bytes()), "{no}");
        }
        assert!(said().iter().any(|l| l.contains("wrote a profile to a file") && l.contains("saves=true")));
        assert_ne!(export(&d, &who(), "Ann: 1", &content).unwrap(), f, "one from before is not written over");

        // The other PC, where there is someone already.
        let to = dir("pack-to");
        let first = Settings { gamertag: "Ben".into(), steam_key: "mine".into(), ..Default::default() };
        people::save_settings(&to, "", &first).unwrap();
        let p = Pack::open(&f).unwrap();
        assert_eq!((p.note.name.as_str(), p.note.xbox.clone(), p.xuid()), ("Ann: 1", who().xbox, Xuid::parse(XUID)));
        let there = to.join("content");
        assert_eq!(p.put_saves(&to, &there).unwrap(), 3);
        let mut all = vec![];
        below(&there, "", &mut all).unwrap();
        all.sort();
        assert_eq!(all.iter().map(|a| a.0.clone()).collect::<Vec<_>>(), [format!("{XUID}/4D5307E6/00000001/Säve 1/data.bin"), format!("{XUID}/4D5307E6/00000001/empty"), format!("{XUID}/FFFE07D1/00010000/{XUID}/Account")]);
        assert_eq!(fs::read(&all[0].1).unwrap(), vec![7u8; 200_000]);
        assert_eq!(profile::list(&there)[0].gamertag, "Ann");

        let mut list = People::default();
        let id = people::add(&to, &mut list, "Ann", &first).unwrap();
        let home = people::home(&to, &id);
        p.put_person(&home).unwrap();
        let s = people::settings(&to, &id, &mut vec![]).unwrap();
        assert_eq!((s.accent, s.text_size, s.steam_key.as_str(), s.startup_exe.as_str()), ([1, 2, 3], 120, "mine", ""), "the look is theirs, and the keys are of this PC");
        let b = people::book(&to, &id).unwrap();
        assert!(b.pins == ["xenia:4D5307E6"] && b.tiles.is_empty() && b.opened["xenia:4D5307E6"] <= unix_now());
        assert_eq!(["gamer.png", "background.jpg", "tiles/home.steam.png"].map(|n| fs::read_to_string(home.join(n)).unwrap()), ["me", "hills", "tile"]);
        assert_eq!(people::settings(&to, "", &mut vec![]), Some(first), "nothing changes for the first");
    }

    #[test]
    fn saved_games_that_are_there_are_copied_before_they_are_replaced() {
        let (d, content) = lived_in("pack-over");
        let p = Pack::open(&export(&d, &who(), "Ann", &content).unwrap()).unwrap();
        let at = content.join(XUID);
        fs::write(at.join("newer"), b"newer").unwrap();
        fs::create_dir_all(content.join(format!("{XUID}.new/left from before"))).unwrap();
        assert_eq!(p.put_saves(&d, &content).unwrap(), 3);
        assert!(!at.join("newer").exists() && at.join("4D5307E6/00000001/empty").is_file());
        let kept: Vec<_> = fs::read_dir(d.join("xenia/backups")).unwrap().flatten().map(|e| e.path()).collect();
        assert_eq!(fs::read(kept[0].join(XUID).join("newer")).unwrap(), b"newer");
        let mut names: Vec<_> = fs::read_dir(&content).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
        names.sort();
        assert_eq!(names, [XUID, "E030000000000002"], "nothing is left lying about");

        // A file that goes away in the middle changes nothing.
        fs::write(at.join("newest"), b"newest").unwrap();
        fs::write(&p.file, b"gone").unwrap();
        said();
        assert!(p.put_saves(&d, &content).is_err());
        assert!(at.join("newest").is_file() && !content.join(format!("{XUID}.new")).exists());
        assert!(said().iter().any(|l| l.starts_with("ERROR profile.import")));
    }

    #[test]
    fn someone_without_xbox_games_can_be_taken_along_too() {
        let d = dir("pack-plain");
        let f = export(&d, &Person::default(), "Player", &d.join("none")).unwrap();
        let p = Pack::open(&f).unwrap();
        assert!(p.note.xbox.is_none() && p.put_saves(&d, &d.join("none")).unwrap() == 0 && !d.join("none").exists());
    }

    #[test]
    fn saved_ps3_games_come_along() {
        let d = dir("pack-ps3");
        let put = |who: &str, n: &str, b: &str| {
            let p = rpcs3::home(&d, who).join(n);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, b).unwrap();
        };
        put("", "savedata/BLUS30443-1/DATA", "mine");
        put("", "trophy/NPWR00001_00/TROPUSR.DAT", "won");
        put("", "exdata/licence", "Sony's");
        let p = Pack::open(&export(&d, &Person::default(), "Ann", &d.join("none")).unwrap()).unwrap();
        assert_eq!((p.note.format, p.parts.iter().filter(|p| p.name.starts_with(HOME)).count()), (3, 2), "nothing of Sony's");
        put("b", "savedata/BLUS30443-9/DATA", "theirs");
        put("b", "exdata/licence", "stays");
        assert_eq!(p.put_home(&d, "b"), Ok(2));
        let b = rpcs3::home(&d, "b");
        assert_eq!(fs::read_to_string(b.join("savedata/BLUS30443-1/DATA")).unwrap(), "mine");
        assert!(!b.join("savedata/BLUS30443-9").exists() && b.join("trophy/NPWR00001_00/TROPUSR.DAT").is_file() && b.join("exdata/licence").is_file());
        assert!(!b.with_extension("new").exists() && fs::read_dir(d.join("rpcs3/backups")).unwrap().count() == 1);
    }

    /// An archive with these files, made as ours are.
    fn made(d: &Path, files: &[(&str, &[u8])]) -> PathBuf {
        let mut z = Zip { out: vec![], at: 0, parts: vec![] };
        files.iter().for_each(|(n, b)| z.add(n.to_string(), b).unwrap());
        let f = d.join("made.zip");
        fs::write(&f, z.finish().unwrap()).unwrap();
        f
    }

    #[test]
    fn a_file_that_is_not_one_of_these_is_refused() {
        let d = dir("pack-odd");
        let note = format!(r#"{{"format":1,"name":"Ann","xbox":{{"xuid":"{XUID}"}}}}"#);
        let note = (NOTE, note.as_bytes());
        assert!(Pack::open(&made(&d, &[note, ("saves/a", b"1")])).is_ok());
        let odd = "not a profile";
        for (files, why) in [
            (vec![], odd),
            (vec![("saves/a", &b"1"[..])], odd),
            (vec![note, ("saves/../../a", b"1")], odd),
            (vec![note, ("saves/C:/a", b"1")], odd),
            (vec![note, ("saves/..\\a", b"1")], odd),
            (vec![note, ("saves//a", b"1")], odd),
            (vec![note, ("saves/nul.txt", b"1")], odd),
            (vec![note, ("saves/a", b"1"), ("saves/A", b"2")], odd),
            (vec![note, ("profiles.json", b"{}")], odd),
            (vec![note, ("tiles/x/y.png", b"")], odd),
            (vec![(NOTE, br#"{"format":1,"xbox":{"xuid":"../../x"}}"#)], odd),
            (vec![(NOTE, br#"{"format":1}"#), ("saves/a", b"1")], odd),
            (vec![(NOTE, br#"{"format":4}"#)], "newer RX360"),
            (vec![note, ("ps2/../a", b"1")], odd),
            (vec![note, ("ps2/Mcd003.ps2", b"1")], odd),
            (vec![note, ("ps2/Mcd001.ps2x", b"1")], odd),
            (vec![note, ("ps3/exdata/a", b"1")], odd),
            (vec![note, ("ps3/savedata", b"1")], odd),
        ] {
            let e = Pack::open(&made(&d, &files)).unwrap_err();
            assert!(e.contains(why), "{:?}: {e}", files.iter().map(|f| f.0).collect::<Vec<_>>());
        }
        assert!(Pack::open(&d.join("none.zip")).is_err());
        // One that says its list is larger than any can be. Nearly all of it is a hole, so it takes no room.
        let (f, len) = (d.join("huge.zip"), (MOST_LIST + 1) as u32);
        let mut end = b"PK\x05\x06\0\0\0\0\x01\0\x01\0".to_vec();
        end.extend(len.to_le_bytes());
        end.extend([0; 6]);
        let mut h = fs::File::create(&f).unwrap();
        h.seek(SeekFrom::Start(len as u64)).unwrap();
        h.write_all(&end).unwrap();
        said();
        assert!(Pack::open(&f).unwrap_err().contains(odd));
        assert!(said().iter().any(|l| l.contains("its list is too long")));
        // Cut short anywhere, or with any one byte changed, it is refused or still says the same.
        let f = made(&d, &[note, ("saves/a", b"some bytes")]);
        let (whole, good) = (fs::read(&f).unwrap(), Pack::open(&f).unwrap());
        for n in 0..whole.len() {
            fs::write(&f, &whole[..n]).unwrap();
            assert!(Pack::open(&f).is_err(), "{n}");
            let mut b = whole.clone();
            b[n] ^= 0x55;
            fs::write(&f, &b).unwrap();
            if let Ok(p) = Pack::open(&f) {
                assert_eq!((&p.note, p.parts.iter().map(|p| p.sum).collect::<Vec<_>>()), (&good.note, good.parts.iter().map(|p| p.sum).collect()), "byte {n}");
            }
        }
    }

    #[test]
    fn who_is_here_already_is_asked_and_others_are_added() {
        let d = dir("pack-state");
        let pack = |xuid: &str, saves: bool| {
            let note = format!(r#"{{"format":1,"name":"Ann","xbox":{{"xuid":"{xuid}"}}}}"#);
            let files = [(NOTE, note.as_bytes()), ("saves/a", b"1")];
            Box::new(Pack::open(&made(&d, &files[..1 + saves as usize])).unwrap())
        };
        let mut s = ready();
        s.export_person(1.0);
        assert!(s.take_effects().contains(&Effect::Export));
        s.import_person(1.0);
        assert!(s.take_effects().contains(&Effect::Choose(File::Profile)));

        s.found_pack(pack("E0300000000000AA", true), 2.0);
        assert!(s.question.is_none() && s.take_effects().iter().any(|e| matches!(e, Effect::Import { new: true, .. })));
        s.found_pack(pack(XUID, true), 3.0);
        assert!(s.take_effects().is_empty());
        s.input(Action::Activate, 4.0);
        assert!(s.question.is_none() && !s.take_effects().iter().any(|e| matches!(e, Effect::Import { .. })), "keeping them is what is chosen at first");
        s.found_pack(pack(XUID, true), 5.0);
        s.input(Action::Up, 6.0);
        s.input(Action::Activate, 7.0);
        assert!(s.take_effects().iter().any(|e| matches!(e, Effect::Import { new: false, .. })));
        s.found_pack(pack(XUID, false), 8.0);
        assert!(s.question.is_none() && s.take_effects().is_empty(), "there is nothing to put in");

        // Not while a game may be saving, and not when the list is full.
        s.xbox.running = Some(("xenia:4D5307E6".into(), "Halo 3".into()));
        s.export_person(9.0);
        s.import_person(9.0);
        s.found_pack(pack("E0300000000000AA", true), 9.0);
        assert!(s.take_effects().is_empty() && s.toast.as_ref().unwrap().title.contains("Halo 3"));
        s.xbox.running = None;
        (2..=people::MOST).for_each(|i| s.people.list.push(Person { id: i.to_string(), ..Default::default() }));
        s.found_pack(pack("E0300000000000AA", true), 10.0);
        assert!(s.take_effects().is_empty());
    }
}
