//! What games are called, and how well they run, from the list that comes with PCSX2.
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Known {
    pub title: String,
    /// Which disc of the game it is, if there are several.
    pub disc: u8,
    /// From 1, it does nothing, to 6, it is as on the console. 0 if nobody has said.
    pub runs: u8,
}

/// What the list has about these discs.
pub fn of(list: &str, wanted: &HashSet<&str>) -> HashMap<String, Known> {
    let mut out = HashMap::new();
    let (mut now, mut english): (Option<(&str, Known)>, bool) = (None, false);
    for l in list.lines() {
        if !l.starts_with([' ', '#']) {
            out.extend(now.take().map(|(s, k)| (s.to_string(), k)));
            now = l.trim_end().strip_suffix(':').filter(|s| wanted.contains(s)).map(|s| (s, Known::default()));
            english = false;
        }
        let Some((_, k)) = &mut now else { continue };
        // Only what belongs to the disc itself, and not to one of its fixes.
        let Some((key, v)) = l.strip_prefix("  ").filter(|l| !l.starts_with(' ')).and_then(|l| l.split_once(": ")) else { continue };
        match key {
            "name-en" | "name" if key == "name-en" || !english => {
                english = key == "name-en";
                (k.title, k.disc) = plain(text(v));
            }
            "compat" => k.runs = v.trim().parse().unwrap_or(0),
            _ => {}
        }
    }
    out.extend(now.map(|(s, k)| (s.to_string(), k)));
    out
}

/// A text, without its quotes and without a remark after it.
fn text(v: &str) -> &str {
    let v = v.trim();
    v.strip_prefix('"').map_or(v, |r| r.split('"').next().unwrap_or(r))
}

/// "Great Escape, The [Disc 2 of 2]" is the second disc of The Great Escape.
pub fn plain(name: &str) -> (String, u8) {
    let (mut out, mut inside, mut disc) = (String::new(), String::new(), 0);
    let mut deep = 0usize;
    for c in name.chars() {
        match c {
            '(' | '[' => deep += 1,
            ')' | ']' => {
                deep = deep.saturating_sub(1);
                if deep == 0 {
                    disc = disc.max(disc_in(&inside));
                    inside.clear();
                }
            }
            c if deep > 0 => inside.push(c),
            '_' => out.push(' '),
            c => out.push(c),
        }
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let (first, rest) = out.split_once(" - ").map_or((&*out, None), |(a, b)| (a, Some(b)));
    let first = ["The", "A", "An"].iter().find_map(|a| Some(format!("{a} {}", first.strip_suffix(a)?.strip_suffix(", ")?))).unwrap_or(first.into());
    let out = rest.map_or(first.clone(), |r| format!("{first} - {r}"));
    (if out.is_empty() { name.trim().into() } else { out }, disc)
}

/// "Disc 2 of 2", "Disc2of2", "Japanese - Disc 2" and "CD 2" are disc 2.
fn disc_in(s: &str) -> u8 {
    let s = s.to_lowercase();
    let at = ["disc", "disk", "dvd", "cd"].iter().find_map(|w| Some(s.find(w)? + w.len()));
    at.and_then(|i| s[i..].trim_start().chars().next()?.to_digit(10)).map_or(0, |d| d as u8)
}

/// How well it runs, in a few words.
pub fn words(runs: u8) -> Option<&'static str> {
    Some(match runs {
        6 => "As on the console",
        5 => "Can be played to the end",
        4 => "Starts, but has problems",
        3 => "Only gets to the menu",
        2 => "Only shows its opening",
        1 => "Does not work",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_come_from_the_list() {
        let list = "# a list\nSLUS-20946:\n  name: \"Grand Theft Auto - San Andreas\" # no\n  region: \"NTSC-U\"\n  compat: 5\n  gsHWFixes:\n    name: \"x\"\nSLPM-1:\n  name: \"ゲーム\"\n  name-sort: \"x\"\n  name-en: \"Fear, The [Disc 3of 4]\"\nSLES-9:\n  name: \"Not wanted\"\n";
        let k = of(list, &["SLUS-20946", "SLPM-1", "SLUS-1"].into());
        assert_eq!(k.len(), 2);
        assert_eq!(k["SLUS-20946"], Known { title: "Grand Theft Auto - San Andreas".into(), disc: 0, runs: 5 });
        assert_eq!(k["SLPM-1"], Known { title: "The Fear".into(), disc: 3, runs: 0 });
    }

    #[test]
    fn names_are_tidied_up() {
        for (from, to, disc) in [
            ("Simpsons, The - Hit & Run", "The Simpsons - Hit & Run", 0),
            ("Some_Game (USA) (Disc 2)", "Some Game", 2),
            ("Sakura Wars [Japanese - Disc 2]", "Sakura Wars", 2),
            ("Xenosaga II [Disc1of2]", "Xenosaga II", 1),
            ("Tokyo Xtreme Racer 3", "Tokyo Xtreme Racer 3", 0),
            ("[Only this]", "[Only this]", 0),
        ] {
            assert_eq!(plain(from), (to.to_string(), disc));
        }
        assert!(words(5).is_some() && words(0).is_none());
    }
}
