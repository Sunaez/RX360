//! What happened, one line at a time, in `logs/rx360.log` in the data folder. It is meant to be sent
//! along when something does not work, so every line has the same shape and can be read by a person as
//! well as searched by a program:
//!
//! `2026-12-28T22:31:52.123Z WARN  xbox.launch  "the game closed at once" title=4D5307E6 seconds=3`
//!
//! A time in UTC, how serious it is, which part said it, what happened, and then the facts by name.
//! The words of one event never change, whatever the facts are, so all of a kind can be found.
//! Keys and the name of the Windows account never end up in it.
use std::{
    fmt::{Display, Write as _},
    fs::{self, File},
    io::Write as _,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

/// How large the file gets before a new one is started, and how many older ones are kept.
const FULL: u64 = 1 << 20;
const OLDER: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Only written with `--debug`: what was looked at and why nothing came of it.
    Debug,
    /// Something was done.
    Info,
    /// Something went wrong, and RX360 found a way on.
    Warn,
    /// Something the user asked for did not happen.
    Error,
}

impl Level {
    fn word(self) -> &'static str {
        match self {
            Self::Debug => "DEBUG",
            Self::Info => "INFO ",
            Self::Warn => "WARN ",
            Self::Error => "ERROR",
        }
    }
}

struct Log {
    dir: PathBuf,
    file: Option<File>,
    size: u64,
    least: Level,
}

static LOG: Mutex<Option<Log>> = Mutex::new(None);
/// Never written down: what to look for, and what to put in its place.
static HIDDEN: Mutex<Vec<(String, &str)>> = Mutex::new(vec![]);

/// Write an event down: `note!(Info, "xbox.scan", "looked for games"; found = 12, folder = dir.display())`.
#[macro_export]
macro_rules! note {
    ($level:ident, $area:expr, $what:expr $(; $($name:ident = $value:expr),+ $(,)?)?) => {
        $crate::log::event($crate::log::Level::$level, $area, $what, &[$($((stringify!($name), &$value as &dyn ::std::fmt::Display)),+)?])
    };
}

/// Start writing. Until then, and in the tests, nothing is saved.
pub fn start(data: &Path, debug: bool) {
    let dir = data.join("logs");
    let _ = fs::create_dir_all(&dir);
    *LOG.lock().unwrap() = Some(Log { dir, file: None, size: 0, least: if debug { Level::Debug } else { Level::Info } });
    if let Some(home) = std::env::var("USERPROFILE").ok().filter(|h| h.len() > 3) {
        hide(&home, "%USERPROFILE%");
        // Some programs write paths the other way round.
        hide(&home.replace('\\', "/"), "%USERPROFILE%");
    }
}

/// Where the files are.
pub fn folder(data: &Path) -> PathBuf {
    data.join("logs")
}

/// From now on, write `instead` wherever `secret` would be.
pub fn hide(secret: &str, instead: &'static str) {
    let mut all = HIDDEN.lock().unwrap();
    if secret.len() > 3 && !all.iter().any(|h| h.0 == secret) {
        all.push((secret.into(), instead));
        // The longest first, or a part of it would be left over.
        all.sort_by_key(|h| std::cmp::Reverse(h.0.len()));
    }
}

/// Something that must never be written: a key for a web service.
pub fn hide_key(key: &str) {
    hide(key, "<key>");
}

/// `s` without anything that is hidden.
pub fn clean(s: &str) -> String {
    let all = HIDDEN.lock().unwrap();
    all.iter().fold(s.into(), |s: String, (secret, instead)| replace(&s, secret, instead))
}

/// `str::replace`, whatever the case: Windows paths come in both.
pub fn replace(s: &str, what: &str, with: &str) -> String {
    let (low, what) = (s.to_ascii_lowercase(), what.to_ascii_lowercase());
    let (mut out, mut at) = (String::new(), 0);
    while let Some(i) = low[at..].find(&what) {
        out.push_str(&s[at..at + i]);
        out.push_str(with);
        at += i + what.len();
    }
    out + &s[at..]
}

/// A fact as it is written: in quotes when it would not be one word.
fn fact(v: &str) -> String {
    let plain = !v.is_empty() && v.chars().all(|c| !c.is_whitespace() && !c.is_control() && !matches!(c, '"' | '='));
    if plain {
        return v.into();
    }
    let mut out = String::from("\"");
    for c in v.chars() {
        match c {
            '"' => out.push_str("'"),
            '\r' => {}
            '\n' => out.push_str("\\n"),
            c if c.is_control() => out.push('?'),
            c => out.push(c),
        }
    }
    out + "\""
}

/// Year, month and day of a day since 1970.
fn date(days: i64) -> (i64, u32, u32) {
    // The year starts in March here, so that the odd day comes last.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day = z.rem_euclid(146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let left = day - (365 * year + year / 4 - year / 100);
    let month = (5 * left + 2) / 153;
    let m = if month < 10 { month + 3 } else { month - 9 };
    (year + era * 400 + (m <= 2) as i64, m as u32, (left - (153 * month + 2) / 5 + 1) as u32)
}

/// A moment, in milliseconds since 1970, the way it is written everywhere.
pub fn stamp(ms: u64) -> String {
    let (s, ms) = (ms / 1000, ms % 1000);
    let (y, m, d) = date((s / 86_400) as i64);
    let s = s % 86_400;
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{ms:03}Z", s / 3600, s / 60 % 60, s % 60)
}

fn line(ms: u64, level: Level, area: &str, what: &str, facts: &[(&str, &dyn Display)]) -> String {
    let mut out = format!("{} {} {area:<13} \"{what}\"", stamp(ms), level.word());
    for (name, value) in facts {
        let _ = write!(out, " {name}={}", fact(&clean(&value.to_string())));
    }
    out
}

/// Now, for `stamp`.
pub fn millis() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Use `note!` instead.
pub fn event(level: Level, area: &str, what: &str, facts: &[(&str, &dyn Display)]) {
    let ms = millis();
    let line = line(ms, level, area, what, facts);
    #[cfg(test)]
    tests::SAID.with_borrow_mut(|s| s.push(line.clone()));
    if level >= Level::Warn {
        eprintln!("{line}");
    }
    // Something may have gone wrong while a line was written. That is no reason to stop writing.
    let mut log = LOG.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(l) = log.as_mut().filter(|l| level >= l.least) {
        l.write(&line);
    }
}

fn name(older: usize) -> String {
    if older == 0 { "rx360.log".into() } else { format!("rx360-{older}.log") }
}

impl Log {
    fn write(&mut self, line: &str) {
        let path = self.dir.join(name(0));
        if self.file.is_none() {
            self.size = fs::metadata(&path).map_or(0, |m| m.len());
        }
        if self.size > FULL {
            self.file = None;
            for i in (0..OLDER).rev() {
                let _ = fs::rename(self.dir.join(name(i)), self.dir.join(name(i + 1)));
            }
            self.size = fs::metadata(&path).map_or(0, |m| m.len());
        }
        if self.file.is_none() {
            self.file = File::options().create(true).append(true).open(&path).ok();
        }
        // The program may end at any moment, so nothing waits to be written.
        let text = format!("{line}\r\n");
        if let Some(f) = &mut self.file {
            if f.write_all(text.as_bytes()).is_err() {
                self.file = None;
            }
            self.size += text.len() as u64;
        }
    }
}

/// The last lines that were written, for a report.
pub fn last(data: &Path, lines: usize) -> Vec<String> {
    let mut all: Vec<String> = vec![];
    for older in 0..=OLDER {
        let text = fs::read(folder(data).join(name(older))).unwrap_or_default();
        let text = String::from_utf8_lossy(&text);
        let mut v: Vec<String> = text.lines().map(String::from).collect();
        v.append(&mut all);
        all = v;
        if all.len() >= lines {
            break;
        }
    }
    all.split_off(all.len().saturating_sub(lines))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        /// What the running test caused to be written.
        pub static SAID: RefCell<Vec<String>> = const { RefCell::new(vec![]) };
    }
    /// The lines written since the last time, without their times.
    pub(crate) fn said() -> Vec<String> {
        SAID.with_borrow_mut(std::mem::take).into_iter().map(|l| l[25..].to_string()).collect()
    }

    #[test]
    fn every_line_has_the_same_shape() {
        let l = line(1_798_497_112_123, Level::Warn, "xbox.launch", "the game closed at once", &[("title", &"4D5307E6"), ("seconds", &3)]);
        assert_eq!(l, r#"2026-12-28T22:31:52.123Z WARN  xbox.launch   "the game closed at once" title=4D5307E6 seconds=3"#);
        let l = line(0, Level::Info, "a", "one", &[]);
        assert_eq!(l, r#"1970-01-01T00:00:00.000Z INFO  a             "one""#, "always in quotes, so it is always in the same place");
        said();
        note!(Info, "xbox.scan", "looked for games"; found = 12, folder = "D:/Xbox 360");
        note!(Error, "x", "no facts");
        assert_eq!(said(), [r#"INFO  xbox.scan     "looked for games" found=12 folder="D:/Xbox 360""#, r#"ERROR x             "no facts""#]);
    }

    #[test]
    fn a_fact_can_never_be_taken_for_another_line_or_another_fact() {
        let of = |v: &str| line(0, Level::Info, "a", "b", &[("v", &v)]).split_once("\"b\" ").unwrap().1.to_string();
        assert_eq!(of("plain"), "v=plain");
        assert_eq!(of(""), r#"v="""#);
        assert_eq!(of("a b=c"), r#"v="a b=c""#);
        assert_eq!(of("one\r\ntwo\u{7}"), r#"v="one\ntwo?""#);
        assert_eq!(of("say \"hi\""), r#"v="say 'hi'""#);
    }

    #[test]
    fn dates_are_right_in_every_kind_of_year() {
        for (ms, want) in [
            (0, "1970-01-01T00:00:00.000Z"),
            (951_782_399_999, "2000-02-28T23:59:59.999Z"),
            (951_782_400_000, "2000-02-29T00:00:00.000Z"),
            (1_709_164_800_000, "2024-02-29T00:00:00.000Z"),
            (1_767_225_599_000, "2025-12-31T23:59:59.000Z"),
            (4_107_542_400_000, "2100-03-01T00:00:00.000Z"),
        ] {
            assert_eq!(stamp(ms), want);
        }
    }

    #[test]
    fn keys_and_the_name_of_the_account_stay_out() {
        hide_key("0123456789abcdefsecret");
        hide(r"C:\Users\Some Body", "%USERPROFILE%");
        hide("", "nothing");
        said();
        note!(Info, "a", "b"; url = "https://x/?key=0123456789ABCDEFSECRET&n=1", file = r"c:\users\some body\Games\é.iso");
        let l = said().remove(0);
        assert!(l.contains("https://x/?key=<key>&n=1") && l.contains(r"%USERPROFILE%\Games\é.iso"), "{l}");
    }

    #[test]
    fn a_full_file_makes_room_and_the_newest_are_kept() {
        let dir = std::env::temp_dir().join(format!("rx360-log-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(folder(&dir)).unwrap();
        let mut l = Log { dir: folder(&dir), file: None, size: 0, least: Level::Info };
        l.write("first");
        let long = "x".repeat(1000);
        for i in 0..(OLDER as u64 + 3) * FULL / 1000 {
            l.write(&format!("{i} {long}"));
        }
        l.write("last");
        let mut files: Vec<_> = fs::read_dir(folder(&dir)).unwrap().map(|f| f.unwrap()).collect();
        files.sort_by_key(|f| f.file_name());
        assert_eq!(files.len(), OLDER + 1, "{files:?}");
        assert!(files.iter().all(|f| f.metadata().unwrap().len() < FULL + 2000));
        let v = last(&dir, 3000);
        assert_eq!((v.len(), v.last().unwrap().as_str()), (3000, "last"));
        let n = |s: &String| s.split(' ').next().unwrap().parse::<u64>().unwrap();
        assert!(v[..2999].windows(2).all(|w| n(&w[0]) + 1 == n(&w[1])), "in order, across the files");
        // Another start goes on in the same file.
        let mut l = Log { dir: folder(&dir), file: None, size: 0, least: Level::Info };
        l.write("later");
        assert_eq!(last(&dir, 2), ["last", "later"]);
        fs::remove_dir_all(dir).unwrap();
    }
}
