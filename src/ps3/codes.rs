//! Codes that change how a game runs: more pictures a second, no blur, and more. RPCS3's own list has them for more than
//! a thousand games. Each fits certain versions of a game only. Users can add files of their own.
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    path::Path,
};

/// One place in the list where a code is: everything RPCS3 has to know to use it.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Hit {
    pub hash: String,
    pub name: String,
    pub title: String,
    pub serial: String,
    /// "01.00", or "All".
    pub version: String,
}

/// A code as it is in the list, for one game.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub hit: Hit,
    pub about: String,
    /// Of those with the same one, only one may be on.
    pub group: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Code {
    pub name: String,
    pub about: String,
    pub group: String,
    pub hits: Vec<Hit>,
}

/// All codes for one version of a game.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Codes {
    pub all: Vec<Code>,
    /// There is one for more pictures a second, but only once the game was updated to this version.
    pub later: Option<String>,
}

/// The list, line by line. It is YAML, but of a kind that most readers refuse: names are given away twice in it.
struct List<'a> {
    lines: Vec<(usize, &'a str)>,
    /// Where something got a name to be used again by, such as `&versions`.
    named: HashMap<&'a str, Vec<usize>>,
}

/// Where a remark begins that is no part of the line.
fn without_remark(l: &str) -> &str {
    let (mut quoted, mut before) = (false, ' ');
    for (i, c) in l.char_indices() {
        match c {
            '"' if before != '\\' => quoted = !quoted,
            '#' if !quoted && before.is_whitespace() => return l[..i].trim_end(),
            _ => {}
        }
        before = c;
    }
    l.trim_end()
}

/// A text, without its quotes.
fn text(v: &str) -> String {
    let v = v.trim();
    if v.starts_with('"') {
        return serde_json::from_str(v).unwrap_or_else(|_| v.trim_matches('"').to_string());
    }
    v.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')).map_or(v.to_string(), |v| v.replace("''", "'"))
}

/// `"Name": value`, as both of its parts.
fn pair(l: &str) -> Option<(String, &str)> {
    let end = if l.starts_with('"') {
        let mut before = ' ';
        l.char_indices().skip(1).find(|&(_, c)| std::mem::replace(&mut before, c) != '\\' && c == '"')?.0 + 1
    } else {
        l.find(": ").or_else(|| l.strip_suffix(':').map(str::len))?
    };
    Some((text(&l[..end]), l[end..].trim_start().strip_prefix(':')?.trim()))
}

impl<'a> List<'a> {
    fn of(all: &'a str) -> Self {
        let lines: Vec<(usize, &str)> = all.lines().map(|l| (l.len() - l.trim_start().len(), without_remark(l.trim_start()))).filter(|l| !l.1.is_empty()).collect();
        let mut named: HashMap<&str, Vec<usize>> = HashMap::new();
        for (i, l) in lines.iter().enumerate() {
            if let Some(n) = l.1.find(": &").and_then(|a| l.1[a + 3..].split_whitespace().next()) {
                named.entry(n).or_default().push(i);
            }
        }
        Self { lines, named }
    }

    /// The lines that belong to line `i`.
    fn below(&self, i: usize) -> std::ops::Range<usize> {
        let n = self.lines[i + 1..].iter().position(|l| l.0 <= self.lines[i].0).map_or(self.lines.len(), |n| i + 1 + n);
        i + 1..n
    }

    /// Of these, those that are not below another one of them.
    fn first(&self, of: std::ops::Range<usize>) -> Vec<usize> {
        let (mut all, mut i) = (vec![], of.start);
        while i < of.end {
            all.push(i);
            i = self.below(i).end.min(of.end);
        }
        all
    }

    /// The line that has what belongs here, and the value in it. `*name` stands for another one further up.
    fn real(&self, i: usize, deep: usize) -> Option<(usize, &'a str)> {
        let l = self.lines[i].1;
        let v = if let Some(v) = l.strip_prefix("- ") { v } else { pair(l)?.1 };
        if let Some(n) = v.strip_prefix('*') {
            let at = *self.named.get(n.trim())?.iter().rev().find(|&&d| d < i)?;
            return if deep < 8 { self.real(at, deep + 1) } else { None };
        }
        Some((i, v.strip_prefix('&').map_or(v, |v| v.split_once(char::is_whitespace).map_or("", |v| v.1.trim()))))
    }

    /// The entries of a table, with their lines. `<<` takes in those of another table.
    fn table(&self, i: usize, deep: usize) -> Vec<(String, usize)> {
        let Some((at, _)) = self.real(i, 0) else { return vec![] };
        let mut all = vec![];
        for l in self.first(self.below(at)) {
            match pair(self.lines[l].1) {
                Some((k, _)) if k == "<<" && deep < 8 => all.extend(self.table(l, deep + 1)),
                Some((k, _)) => all.push((k, l)),
                None => {}
            }
        }
        all
    }

    /// `[ a, b ]`, also over several lines, or a list with dashes.
    fn list(&self, i: usize) -> Vec<String> {
        let Some((at, v)) = self.real(i, 0) else { return vec![] };
        let rest = self.below(at).map(|l| self.lines[l].1);
        if v.is_empty() && rest.clone().next().is_some_and(|l| l.starts_with("- ")) {
            return rest.filter_map(|l| l.strip_prefix("- ")).map(text).collect();
        }
        let all: String = std::iter::once(v).chain(rest).collect::<Vec<_>>().join(" ");
        let inside = all.trim().trim_start_matches('[').split(']').next().unwrap_or_default();
        inside.split(',').map(text).filter(|v| !v.is_empty()).collect()
    }

    /// `[ "a", *b ]`, with all of its texts one after another.
    fn joined(&self, all: &str, at: usize) -> String {
        let (mut out, mut rest) = (vec![], all.trim().trim_start_matches('[').trim_end_matches(']'));
        loop {
            rest = rest.trim_start_matches([',', ' ']);
            if let Some(n) = rest.strip_prefix('*') {
                let n = n.split([',', ' ']).next().unwrap_or_default();
                if let Some(&i) = self.named.get(n).and_then(|d| d.iter().rev().find(|&&d| d < at)) {
                    out.push(self.words(i));
                }
                rest = &rest[1 + n.len()..];
                continue;
            }
            let end = if rest.starts_with('"') {
                let mut before = ' ';
                rest.char_indices().skip(1).find(|&(_, c)| std::mem::replace(&mut before, c) != '\\' && c == '"').map_or(rest.len(), |e| e.0 + 1)
            } else {
                rest.find(',').unwrap_or(rest.len())
            };
            if end == 0 {
                return out.join(" ");
            }
            out.push(text(&rest[..end]));
            rest = &rest[end..];
        }
    }

    /// A text of one line, or of several below it.
    fn words(&self, i: usize) -> String {
        let Some((at, v)) = self.real(i, 0) else { return String::new() };
        let first = (!v.is_empty() && !v.starts_with(['>', '|'])).then_some(v);
        let all = first.into_iter().chain(self.below(at).map(|l| self.lines[l].1)).collect::<Vec<_>>().join(" ");
        if all.starts_with('[') { self.joined(&all, at) } else { text(&all) }
    }
}

/// What a list has for these games.
pub fn read(list: &str, wanted: &HashSet<&str>) -> HashMap<String, Vec<Entry>> {
    let l = List::of(list);
    let mut out: HashMap<String, Vec<Entry>> = HashMap::new();
    for h in (0..l.lines.len()).filter(|&i| l.lines[i].0 == 0 && ["PPU-", "SPU-", "OVL-", "PRX-"].iter().any(|p| l.lines[i].1.starts_with(p))) {
        let Some((hash, _)) = pair(l.lines[h].1) else { continue };
        for (name, code) in l.table(h, 0) {
            let about = l.table(code, 0);
            let of = |k: &str| about.iter().find(|a| a.0 == k).map(|a| a.1);
            let Some(games) = of("Games") else { continue };
            for (title, i) in l.table(games, 0) {
                for (serial, i) in l.table(i, 0).into_iter().filter(|s| wanted.contains(&*s.0)) {
                    for version in l.list(i) {
                        let hit = Hit { hash: hash.clone(), name: name.clone(), title: title.clone(), serial: serial.clone(), version };
                        let e = Entry { hit, about: of("Notes").map_or(String::new(), |n| l.words(n)), group: of("Group").map_or(String::new(), |n| l.words(n)) };
                        out.entry(serial.clone()).or_default().push(e);
                    }
                }
            }
        }
    }
    out
}

/// How many pictures a second the whole game has with a code of this name. 60 for those that only end the limit.
fn rate(name: &str) -> Option<u32> {
    // Those that are only for a part of the game, that mend something, or that slow it down.
    const NOT: [&str; 11] = ["menu", "cutscene", "minigame", "crash", "split", "fix", "30", "50", "120", "slow", "video"];
    let n = name.to_lowercase();
    (n.contains("fps") && !NOT.iter().any(|w| n.contains(w))).then_some(60)
}

impl Codes {
    pub fn of(entries: &[Entry], version: &str) -> Self {
        let mut c = Self::default();
        for e in entries.iter().filter(|e| e.hit.version == version || e.hit.version == "All") {
            match c.all.iter_mut().find(|c| c.name == e.hit.name) {
                Some(c) => c.hits.push(e.hit.clone()),
                None => c.all.push(Code { name: e.hit.name.clone(), about: e.about.clone(), group: e.group.clone(), hits: vec![e.hit.clone()] }),
            }
        }
        if c.faster().is_none() {
            c.later = entries.iter().filter(|e| rate(&e.hit.name).is_some() && *e.hit.version > *version).map(|e| e.hit.version.clone()).max();
        }
        c
    }

    /// The one that makes the whole game run faster, and to how many pictures a second.
    pub fn faster(&self) -> Option<(&Code, u32)> {
        let all = || self.all.iter().filter_map(|c| Some((c, rate(&c.name)?)));
        all().find(|c| c.0.name.contains("60")).or_else(|| all().next())
    }

    /// Those without a place of their own among the settings of a game.
    pub fn others(&self) -> impl Iterator<Item = &Code> {
        let f = self.faster().map(|f| f.0.name.as_str());
        self.all.iter().filter(move |c| Some(c.name.as_str()) != f)
    }
}

impl Code {
    /// How often a second the console has to tell the game that the screen was drawn, if this code needs it otherwise than
    /// it is. Its notes say so in words.
    pub fn beat(&self) -> Option<u32> {
        let a = self.about.to_lowercase();
        let after = |w: &str| a.match_indices(w).any(|(i, _)| a[i..].chars().take(50).collect::<String>().contains("120"));
        (a.contains("half the vblank") || after("vblank")).then_some(120)
    }
}

/// Which codes are on, as RPCS3 keeps it.
pub fn chosen<'a>(hits: impl Iterator<Item = &'a Hit>) -> String {
    let mut all: BTreeMap<&str, BTreeMap<&str, BTreeMap<&str, BTreeMap<&str, Vec<&str>>>>> = BTreeMap::new();
    for h in hits {
        all.entry(&h.hash).or_default().entry(&h.name).or_default().entry(&h.title).or_default().entry(&h.serial).or_default().push(&h.version);
    }
    let q = |s: &str| serde_json::to_string(s).unwrap_or_default();
    let mut out = String::new();
    for (hash, names) in all {
        out += &format!("{}:\n", q(hash));
        for (name, titles) in names {
            out += &format!("  {}:\n", q(name));
            for (title, serials) in titles {
                out += &format!("    {}:\n", q(title));
                for (serial, versions) in serials {
                    out += &format!("      {}:\n", q(serial));
                    versions.iter().for_each(|v| out += &format!("        {}:\n          Enabled: true\n", q(v)));
                }
            }
        }
    }
    out
}

/// What the user's own file with codes for a game is called, which is the name RPCS3 looks for.
pub fn file(serial: &str) -> String {
    format!("{serial}_patch.yml")
}

/// Keep a file with codes for this game. Says how many are in it, or nothing if it has none for it.
pub fn add(from: &Path, to: &Path, serial: &str) -> Result<Option<usize>, String> {
    let b = fs::read(from).map_err(|e| e.to_string())?;
    let t = String::from_utf8_lossy(&b);
    let t = t.trim_start_matches('\u{feff}');
    let all = read(t, &[serial].into()).remove(serial).unwrap_or_default();
    let names: HashSet<&str> = all.iter().map(|e| &*e.hit.name).collect();
    if names.is_empty() || !t.lines().any(|l| l.starts_with("Version:")) {
        return Ok(None);
    }
    fs::create_dir_all(to).and_then(|()| fs::write(to.join(file(serial)), t)).map_err(|e| e.to_string())?;
    Ok(Some(names.len()))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::xbox::tests::dir;

    /// Made up, in all the ways the real list is written.
    pub(crate) const LIST: &str = r#"Version: 1.2

Anchors:
  versions: &versions [ "01.00", 01.02 ]
  tide: &tide
    "Iron Tide":
      BLUS30443: *versions
      BLES00932: [ All ]
  jump: &jump
    - [ be32, 0x00000000, 0x00000000 ]

PPU-aaaa:
  "Unlock FPS": # for all
    Games: *tide
    Author: "someone"
    Notes: >-
      Maximum framerate with the patch is
      half the Vblank frequency.
    Patch Version: 1.0
    Patch:
      - [ load, jump ]
  "No Blur: \"soft\"":
    Games:
      "Iron Tide":
        BLUS30443: [ 01.02 ]
    Group: Picture
    Patch:
      - [ be32, 0x1, 0x2 ]

Anchors:
  versions: &versions
    - "01.05"

PPU-bbbb:
  "60 FPS":
    Games:
      "Wide Roads":
        BCES00569: *versions
    Notes: "Needs no other settings."
  "60 FPS cutscenes":
    Games:
      "Wide Roads":
        BCES00569: [ 01.00 ]
"#;

    pub(crate) fn sample(serial: &str, version: &str) -> Codes {
        Codes::of(&read(LIST, &[serial].into())[serial], version)
    }

    #[test]
    fn the_list_is_read() {
        let c = sample("BLUS30443", "01.02");
        assert_eq!(c.all.iter().map(|c| &*c.name).collect::<Vec<_>>(), ["Unlock FPS", "No Blur: \"soft\""]);
        let (f, n) = c.faster().unwrap();
        assert_eq!((n, f.beat(), &*f.about), (60, Some(120), "Maximum framerate with the patch is half the Vblank frequency."));
        assert_eq!(c.others().map(|c| &*c.group).collect::<Vec<_>>(), ["Picture"]);
        assert_eq!(sample("BLUS30443", "01.00").all.len(), 1);
        assert_eq!(sample("BLES00932", "07.00").all.len(), 1);
        // Only for a newer version of the game. A name that is given twice means the last one before.
        let c = sample("BCES00569", "01.00");
        assert!(c.faster().is_none() && c.later.as_deref() == Some("01.05"));
        assert_eq!(sample("BCES00569", "01.05").faster().unwrap().0.beat(), None);
        assert!(read(LIST, &["BLUS00000"].into()).is_empty() && read("", &["BLUS30443"].into()).is_empty());
    }

    #[test]
    fn what_is_on_is_written_as_rpcs3_keeps_it() {
        let c = sample("BLUS30443", "01.02");
        let s = chosen(c.all.iter().flat_map(|c| &c.hits));
        assert!(s.contains("\"PPU-aaaa\":\n  \"No Blur: \\\"soft\\\"\":\n    \"Iron Tide\":\n      \"BLUS30443\":\n        \"01.02\":\n          Enabled: true\n"), "{s}");
        assert_eq!(chosen([].iter()), "");
    }

    #[test]
    fn the_user_can_add_codes() {
        let (to, from) = (dir("ps3-codes"), dir("ps3-codes-from"));
        let p = from.join("a.yml");
        fs::write(&p, LIST).unwrap();
        assert_eq!(add(&p, &to, "BLUS30443"), Ok(Some(2)));
        assert!(to.join("BLUS30443_patch.yml").is_file());
        assert_eq!(add(&p, &to, "BLUS30000"), Ok(None));
        fs::write(&p, "a letter").unwrap();
        assert_eq!(add(&p, &to, "BLUS30443"), Ok(None));
    }

    /// Against what a complete reader found in RPCS3's real list: `RPCS3_LIST` and `RPCS3_TRUTH` are the files.
    #[test]
    #[ignore = "needs RPCS3's list"]
    fn the_real_list_is_read_as_others_read_it() {
        let list = fs::read_to_string(std::env::var("RPCS3_LIST").unwrap()).unwrap();
        let truth: HashMap<String, Vec<Vec<serde_json::Value>>> = serde_json::from_str(&fs::read_to_string(std::env::var("RPCS3_TRUTH").unwrap()).unwrap()).unwrap();
        let t = std::time::Instant::now();
        let all = read(&list, &truth.keys().map(|k| &**k).collect());
        println!("read in {} ms", t.elapsed().as_millis());
        let (mut same, mut odd) = (0, vec![]);
        for (serial, t) in &truth {
            let squeeze = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
            let mut a: Vec<[String; 6]> = all.get(serial).into_iter().flatten().map(|e| [e.hit.hash.clone(), e.hit.name.clone(), e.hit.title.clone(), e.hit.version.clone(), e.group.clone(), squeeze(&e.about)]).collect();
            let mut b: Vec<[String; 6]> = t.iter().map(|t| std::array::from_fn(|i| if i == 5 { squeeze(t[i].as_str().unwrap()) } else { t[i].as_str().unwrap().into() })).collect();
            (a.sort(), b.sort());
            if a == b {
                same += 1;
            } else {
                // Some have notes in several pieces, or two of them, which the other reader shows in its own way.
                let bare = |v: &[[String; 6]]| v.iter().map(|e| e[..5].to_vec()).collect::<Vec<_>>();
                let plain = b.iter().filter(|b| !b[5].is_empty() && !b[5].starts_with("['")).all(|b| a.contains(b));
                if bare(&a) == bare(&b) && plain && a.iter().all(|a| !a[5].starts_with('[')) {
                    same += 1;
                    continue;
                }
                odd.push((serial, a.iter().find(|a| !b.contains(a)).cloned(), b.iter().find(|b| !a.contains(b)).cloned(), a.len(), b.len()));
            }
        }
        println!("{same} the same, {} not", odd.len());
        odd.iter().take(12).for_each(|o| println!("{o:?}"));
        assert!(odd.is_empty());
    }
}
