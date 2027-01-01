//! Languages. English is what the code says; the others are looked up by the English text, from a
//! table that comes with the launcher and from files of the user's own.
use crate::looks::DateStyle;
use std::{borrow::Cow, cell::RefCell, collections::HashMap, path::Path};

/// Code, own name, and how Windows starts the name of that language.
pub const LANGUAGES: [(&str, &str); 6] = [("en", "English"), ("es", "Español"), ("fr", "Français"), ("de", "Deutsch"), ("it", "Italiano"), ("pt", "Português (Brasil)")];

type Table = HashMap<String, String>;

thread_local! {
    /// Everything that is shown is put together on one thread. Empty means English.
    static NOW: RefCell<Table> = RefCell::new(HashMap::new());
    #[cfg(test)]
    pub static MISSING: RefCell<std::collections::BTreeSet<String>> = const { RefCell::new(std::collections::BTreeSet::new()) };
}

/// One line per text: the English, then the others in the order of `LANGUAGES`, with tabs between them.
const TEXTS: &str = include_str!("../assets/languages.tsv");

fn built_in(code: &str) -> Table {
    let Some(col) = LANGUAGES.iter().position(|l| l.0 == code).filter(|&c| c > 0) else { return HashMap::new() };
    TEXTS.lines().filter_map(|l| Some((l.split('\t').next()?.to_string(), l.split('\t').nth(col)?.to_string()))).filter(|(k, v)| !k.is_empty() && !v.is_empty()).collect()
}

/// The user's own languages: `languages\<name>.json`, English text to translation.
pub fn own(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")))
        .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .filter(|n| n != EXAMPLE)
        .collect();
    v.sort();
    v
}

const EXAMPLE: &str = "example";

/// Explains the folder to whoever opens it, with everything there is to translate.
pub fn explain(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let all: std::collections::BTreeMap<&str, &str> = TEXTS.lines().filter_map(|l| l.split('\t').next()).filter(|k| !k.is_empty()).map(|k| (k, "")).collect();
    std::fs::write(dir.join(format!("{EXAMPLE}.json")), serde_json::to_string_pretty(&all)?)?;
    std::fs::write(
        dir.join("How to add a language.txt"),
        "A language of your own for RX360\r\n\r\n1. Copy example.json and give the copy the name of your language, such as Nederlands.json.\r\n2. Write the translation of each text between the empty quotes after it.\r\n   Leave {} , {0} and {1} in: a name or a number goes there.\r\n   Whatever stays empty is shown in English.\r\n3. Choose it under Settings > Accessibility > Language.\r\n",
    )
}

/// The language to use, from the setting. Empty means the one Windows is in.
pub fn code(setting: &str) -> String {
    if !setting.is_empty() {
        return setting.into();
    }
    let here = crate::platform::language().to_lowercase();
    LANGUAGES.iter().find(|l| here.split(['-', '_']).next() == Some(l.0)).map_or("en", |l| l.0).into()
}

/// Show everything in this language from now on.
pub fn choose(setting: &str, dir: &Path) {
    let code = code(setting);
    let mut table = built_in(&code);
    let known = LANGUAGES.iter().any(|l| l.0 == code);
    // The name comes from a list of files, or from settings that someone may have edited.
    if !known && crate::looks::file_name(&code) == code {
        let file = std::fs::read_to_string(dir.join(format!("{code}.json"))).ok();
        table = file.and_then(|t| serde_json::from_str::<Table>(&t).ok()).unwrap_or_default();
        table.retain(|_, v| !v.trim().is_empty());
    }
    NOW.set(table);
}

/// The name of a language as its speakers write it.
pub fn name(setting: &str) -> String {
    match LANGUAGES.iter().find(|l| l.0 == setting) {
        Some(l) => l.1.into(),
        None if setting.is_empty() => tr("As in Windows").into_owned(),
        None => setting.into(),
    }
}

/// The text in the language that is chosen, or as it is.
pub fn tr(s: &str) -> Cow<'_, str> {
    NOW.with_borrow(|t| match t.get(s) {
        Some(v) => Cow::Owned(v.clone()),
        None => {
            #[cfg(test)]
            if !t.is_empty() {
                MISSING.with_borrow_mut(|m| m.insert(s.into()));
            }
            Cow::Borrowed(s)
        }
    })
}

/// The same, for a text that may have been put together already.
pub fn maybe(s: &str) -> String {
    NOW.with_borrow(|t| t.get(s).cloned()).unwrap_or_else(|| s.into())
}

/// A text with names or numbers in it. `{}` stands for the next one, `{0}` and `{1}` for a certain one.
pub fn fill(s: &str, with: &[&dyn std::fmt::Display]) -> String {
    let s = tr(s);
    let (mut out, mut rest, mut next) = (String::new(), &*s, 0);
    while let Some(i) = rest.find('{') {
        let (before, from) = rest.split_at(i);
        out += before;
        let Some(end) = from.find('}') else {
            rest = from;
            break;
        };
        let n = if end == 1 { next } else { from[1..end].parse().unwrap_or(usize::MAX) };
        match with.get(n) {
            Some(w) => out += &w.to_string(),
            None => out += &from[..=end],
        }
        next += 1;
        rest = &from[end + 1..];
    }
    out + rest
}

/// `t!("Starting {}", title)`: the text in the chosen language, filled in.
#[macro_export]
macro_rules! t {
    ($s:literal) => { $crate::lang::tr($s).into_owned() };
    ($s:literal, $($w:expr),+ $(,)?) => { $crate::lang::fill($s, &[$(&$w),+]) };
}

/// A moment, as the clock on the wall has it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Local {
    pub year: u32,
    pub month: u32,
    pub day: u32,
    /// 0 is Sunday.
    pub weekday: u32,
    pub hour: u32,
    pub minute: u32,
}

pub fn clock(t: Local, whole_day: bool) -> String {
    let (h, m) = (t.hour, t.minute);
    if whole_day { format!("{h}:{m:02}") } else { format!("{}:{m:02} {}", (h + 11) % 12 + 1, if h < 12 { "AM" } else { "PM" }) }
}

const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// The date, with the month and day in the order Windows has them: 0 month first, 1 day first, 2 year first.
pub fn date(t: Local, style: DateStyle, order: u32) -> String {
    let (day, month) = (tr(DAYS[t.weekday as usize % 7]), tr(MONTHS[(t.month.max(1) as usize - 1) % 12]));
    let short = |s: &str| s.chars().take(3).collect::<String>();
    let english = NOW.with_borrow(Table::is_empty);
    match style {
        DateStyle::Off => String::new(),
        DateStyle::Short if english && order == 0 => format!("{}, {} {}", short(&day), short(&month), t.day),
        DateStyle::Short => format!("{} {} {}", short(&day), t.day, short(&month)),
        DateStyle::Long if english && order == 0 => format!("{day}, {month} {}", t.day),
        // In other languages the words between them differ.
        DateStyle::Long => fill("{0} {1} {2}", &[&day, &t.day, &month]),
        DateStyle::Numbers => match order {
            0 => format!("{}/{}/{}", t.month, t.day, t.year),
            1 => format!("{:02}/{:02}/{}", t.day, t.month, t.year),
            _ => format!("{}-{:02}-{:02}", t.year, t.month, t.day),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: Local = Local { year: 2026, month: 3, day: 7, weekday: 6, hour: 20, minute: 5 };

    #[test]
    fn the_clock_and_the_date_can_be_written_in_many_ways() {
        assert_eq!([clock(DAY, false), clock(DAY, true), clock(Local { hour: 0, ..DAY }, false), clock(Local { hour: 12, ..DAY }, false)], ["8:05 PM", "20:05", "12:05 AM", "12:05 PM"]);
        use DateStyle::*;
        let all = |order| [Short, Long, Numbers, Off].map(|s| date(DAY, s, order));
        assert_eq!(all(0), ["Sat, Mar 7", "Saturday, March 7", "3/7/2026", ""]);
        assert_eq!(all(1), ["Sat 7 Mar", "Saturday 7 March", "07/03/2026", ""]);
        assert_eq!(all(2)[2], "2026-03-07");
        choose("de", Path::new("none"));
        assert_eq!(date(DAY, Long, 1), "Samstag, 7. März");
        choose("es", Path::new("none"));
        assert_eq!([date(DAY, Long, 1), date(DAY, Short, 1)], ["sábado 7 de marzo", "sáb 7 mar"]);
        choose("en", Path::new("none"));
    }

    #[test]
    fn names_go_where_the_language_wants_them() {
        assert_eq!(fill("{} is in place of {}", &[&"A", &2]), "A is in place of 2");
        assert_eq!(fill("{1} statt {0}", &[&"A", &2]), "2 statt A");
        assert_eq!(fill("{} and {", &[&"{0}"]), "{0} and {", "names are not looked at again");
        assert_eq!(fill("{5}", &[&1]), "{5}");
    }

    /// Every line has every language, and keeps the places for names.
    #[test]
    fn the_translations_are_complete() {
        let mut seen = std::collections::HashSet::new();
        let holes = |s: &str| {
            let mut v: Vec<char> = s.match_indices('{').filter_map(|(i, _)| s[i + 1..].chars().next()).collect();
            v.sort();
            v
        };
        for l in TEXTS.lines() {
            let c: Vec<&str> = l.split('\t').collect();
            assert_eq!(c.len(), LANGUAGES.len(), "{l}");
            assert!(seen.insert(c[0]), "twice: {}", c[0]);
            for t in &c[1..] {
                assert!(!t.trim().is_empty() && holes(t).len() == holes(c[0]).len(), "{} -> {t}", c[0]);
            }
        }
    }

    #[test]
    fn a_language_can_be_added_as_a_file() {
        let dir = std::env::temp_dir().join(format!("rx360-lang-{}", std::process::id()));
        explain(&dir).unwrap();
        std::fs::write(dir.join("Nederlands.json"), r#"{"Back": "Terug", "Select": ""}"#).unwrap();
        assert_eq!(own(&dir), ["Nederlands"]);
        choose("Nederlands", &dir);
        assert_eq!((&*tr("Back"), &*tr("Select")), ("Terug", "Select"));
        choose("../Nederlands", &dir);
        assert_eq!(&*tr("Back"), "Back", "only from this folder");
        choose("en", &dir);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Every text in the code that is meant for the screen is in the table.
    #[test]
    fn no_text_was_forgotten() {
        let known = built_in("de");
        let mut missing = vec![];
        let of = |dir: &str| std::fs::read_dir(dir).unwrap().flatten().map(|f| f.path()).collect::<Vec<_>>();
        for f in [of("src"), of("src/xbox"), of("src/ps2"), of("src/ps3"), of("src/emu")].concat().into_iter().filter(|f| f.extension().is_some_and(|e| e == "rs")) {
            let code = std::fs::read_to_string(&f).unwrap();
            let code = code.split("mod tests {").next().unwrap();
            for start in ["t!(\"", "tr(\"", ".say(\"", "fill(\""] {
                for (i, _) in code.match_indices(start) {
                    // Not the end of another name, such as assert! or push_str.
                    if !start.starts_with('.') && code[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_') || code[..i].lines().last().is_some_and(|l| l.trim_start().starts_with("//")) {
                        continue;
                    }
                    let rest = &code[i + start.len()..];
                    let text = rest[..rest.find('"').unwrap()].replace("\\\\", "\\");
                    if !known.contains_key(&text) {
                        missing.push(format!("{}: {text}", f.display()));
                    }
                }
            }
        }
        assert!(missing.is_empty(), "{missing:#?}");
    }
}
