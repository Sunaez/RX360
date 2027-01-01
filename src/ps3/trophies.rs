//! The trophies of PS3 games. A game brings a set of them along, in one file, and RPCS3 unpacks it for everyone who plays
//! the game: `TROPCONF.SFM` has their names, `TROPUSR.DAT` says which are unlocked, and each has a picture. All of it is
//! only read here.
use super::{
    disc,
    rpcs3::{self, Kept},
};
use crate::{
    achievements::{Achievement, Grade, Of, Progress, Reply, order},
    note,
};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    time::SystemTime,
};

/// No real file comes near this.
const LARGEST: u64 = 64 << 20;
/// A game has at most 128.
const MOST: u32 = 999;
/// From the year 1, where the console's clock starts, to 1970.
const SINCE_YEAR_1: u64 = 62_135_596_800;

pub use crate::xbox::gpd::{DAMAGED, NOT_YET};
const NONE: &str = "This game has no achievements.";

/// The game whose trophies are to be read.
#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    pub of: Of,
    pub who: String,
    pub sets: Vec<String>,
    /// Where the game is. Its trophies can be read there before it was played.
    pub place: Option<PathBuf>,
    pub language: String,
}

/// The name of a set, such as NPWR00001_00. It becomes a part of names of files.
pub fn is_set(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 12 && b[..4].iter().all(u8::is_ascii_uppercase) && b[4..9].iter().chain(&b[10..]).all(u8::is_ascii_digit) && b[9] == b'_'
}

/// The number of a language in the names of the files.
fn language(code: &str) -> u8 {
    match code {
        "fr" => 2,
        "es" => 3,
        "de" => 4,
        "it" => 5,
        "pt" => 17,
        _ => 1,
    }
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(b.get(at..at.checked_add(8)?)?.try_into().ok()?))
}

/// Words as they are written in XML.
fn words(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';').filter(|e| *e < 12 && !rest[1..*e].contains('&')) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..end];
        let c = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => name.strip_prefix('#').and_then(|n| n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())).and_then(char::from_u32),
        };
        match c {
            Some(c) => out.push(c),
            None => out.push_str(&rest[..=end]),
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The list of trophies in a set, by their number. Nothing if this is no such list.
fn list(text: &str) -> Option<BTreeMap<u32, Achievement>> {
    let mut rest = &text[text.find("<trophyconf")?..];
    let mut all = BTreeMap::new();
    while let Some(i) = rest.find("<trophy") {
        rest = &rest[i + 7..];
        // Others begin with the same letters.
        if !rest.starts_with(char::is_whitespace) {
            continue;
        }
        let Some(end) = rest.find('>') else { break };
        let (head, after) = (&rest[..end], &rest[end + 1..]);
        let inside = if head.ends_with('/') { "" } else { &after[..after.find("</trophy>").unwrap_or(0)] };
        let get = |k: &str| {
            let from = head.find(&format!(" {k}=")).map(|i| &head[i + k.len() + 2..])?;
            from.get(1..)?.split(from.chars().next()?).next()
        };
        let part = |k: &str| {
            let from = inside.find(&format!("<{k}>")).map(|i| &inside[i + k.len() + 2..])?;
            Some(words(&from[..from.find("</")?]))
        };
        let grade = match get("ttype").unwrap_or_default() {
            "B" => Some(Grade::Bronze),
            "S" => Some(Grade::Silver),
            "G" => Some(Grade::Gold),
            "P" => Some(Grade::Platinum),
            _ => None,
        };
        if let Some(id) = get("id").and_then(|n| n.trim().parse::<u32>().ok()).filter(|n| *n <= MOST) {
            let one = Achievement { id: id.to_string(), name: part("name").unwrap_or_default(), about: part("detail").unwrap_or_default(), secret: get("hidden") == Some("yes"), grade, ..Default::default() };
            all.insert(id, one);
        }
        rest = after;
    }
    Some(all)
}

/// Which trophies are unlocked, and since when in Unix seconds. Nothing if this is no such file, or only half of one.
fn unlocked(b: &[u8]) -> Option<HashMap<u32, u64>> {
    const HEAD: usize = 48;
    const TABLE: usize = 32;
    /// The kind of table that matters here.
    const STATES: u32 = 6;
    if u32_at(b, 0)? != 0x818F_54AD {
        return None;
    }
    let mut all = HashMap::new();
    for t in 0..(u32_at(b, 8)? as usize).min(64) {
        let at = HEAD + t * TABLE;
        if u32_at(b, at)? != STATES {
            continue;
        }
        let (size, n, from) = (u32_at(b, at + 4)? as usize + 16, u32_at(b, at + 12)?, usize::try_from(u64_at(b, at + 16)?).ok()?);
        for i in 0..n.min(MOST + 1) as usize {
            let e = from.checked_add(i.checked_mul(size)?)?;
            let e = b.get(e..e.checked_add(48)?)?;
            if u32_at(e, 20)? != 0 {
                all.insert(u32_at(e, 16)?, (u64_at(e, 32)? / 1_000_000).saturating_sub(SINCE_YEAR_1));
            }
        }
    }
    Some(all)
}

/// Nothing if there is no such file.
fn load(file: &Path) -> io::Result<Option<Vec<u8>>> {
    let f = match fs::File::open(file) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        f => f?,
    };
    let mut b = vec![];
    f.take(LARGEST).read_to_end(&mut b)?;
    Ok(Some(b))
}

fn states(folder: &Path) -> PathBuf {
    folder.join("TROPUSR.DAT")
}

/// A set that RPCS3 has unpacked for someone. Nothing if they have not played the game yet.
fn played(folder: &Path) -> Result<Option<Vec<Achievement>>, String> {
    let Some(text) = load(&folder.join("TROPCONF.SFM")).map_err(|e| e.to_string())? else { return Ok(None) };
    let all = list(&String::from_utf8_lossy(&text)).ok_or("the list is damaged")?;
    let got = match load(&states(folder)).map_err(|e| e.to_string())? {
        Some(b) => unlocked(&b).ok_or("the file with what is unlocked is damaged")?,
        None => HashMap::new(),
    };
    let one = |(n, a): (u32, Achievement)| Achievement { unlocked: got.get(&n).copied(), ..a };
    Ok(Some(all.into_iter().map(one).collect()))
}

/// The files in the one that a game brings along, by their names. Nothing if it is something else, or still locked.
fn files(b: &[u8]) -> Option<HashMap<String, &[u8]>> {
    const HEAD: usize = 64;
    const ENTRY: usize = 64;
    if u32_at(b, 0)? != 0xDCA2_4D00 {
        return None;
    }
    let one = |i: usize| {
        let e = b.get(HEAD + i * ENTRY..HEAD + (i + 1) * ENTRY)?;
        let name = String::from_utf8_lossy(e[..32].split(|c| *c == 0).next()?).to_uppercase();
        let from = usize::try_from(u64_at(e, 32)?).ok()?;
        Some((name, b.get(from..from.checked_add(usize::try_from(u64_at(e, 40)?).ok()?)?)?))
    };
    Some((0..u32_at(b, 16)?.min(4096) as usize).filter_map(one).collect())
}

/// A set as the game brings it along. Its pictures are put into `pictures`.
fn brought(game: &Path, set: &str, code: &str, pictures: &Path) -> Option<Vec<Achievement>> {
    let b = disc::trophies(game, set)?;
    let files = files(&b)?;
    let text = [format!("TROP_{:02}.SFM", language(code)), "TROP.SFM".into(), "TROPCONF.SFM".into()].iter().find_map(|n| files.get(n))?;
    let all = list(&String::from_utf8_lossy(text))?;
    let _ = fs::create_dir_all(pictures);
    let picture = |n: u32| {
        let png = files.get(&picture_of(n)).filter(|b| b.starts_with(b"\x89PNG"))?;
        let to = pictures.join(format!("ps3-{set}-{n:03}.png"));
        let have = fs::metadata(&to).is_ok_and(|m| m.len() == png.len() as u64);
        (have || fs::write(&to, png).is_ok()).then_some(to)
    };
    Some(all.into_iter().map(|(n, a)| Achievement { icon: picture(n), ..a }).collect())
}

fn picture_of(n: u32) -> String {
    format!("TROP{n:03}.PNG")
}

/// The trophies of one game: what someone has of them, or only what there is if they have not played it yet.
pub fn achievements(dir: &Path, kept: &Kept, w: &Wanted, pictures: &Path) -> Reply {
    let (of, home) = (w.of, rpcs3::trophies(dir, kept, &w.who));
    if w.sets.is_empty() {
        note!(Info, "ps3.trophies", "the game has no trophies"; place = w.place.as_deref().unwrap_or(Path::new("")).display());
        return Reply::Failed(of, NONE);
    }
    let (mut all, mut damaged, mut before) = (vec![], false, false);
    for set in &w.sets {
        let folder = home.join(set);
        let found = match played(&folder) {
            Ok(Some(v)) => v
                .into_iter()
                .map(|a| {
                    let icon = a.id.parse().ok().map(|n| folder.join(picture_of(n))).filter(|p| p.is_file());
                    Achievement { icon, ..a }
                })
                .collect(),
            Ok(None) => {
                before = true;
                w.place.as_ref().and_then(|p| brought(p, set, &w.language, pictures)).unwrap_or_default()
            }
            Err(why) => {
                note!(Warn, "ps3.trophies", "the trophies of a game cannot be read"; set = set, why = why);
                damaged = true;
                vec![]
            }
        };
        // A collection of games has a set for each of them, and the numbers start again.
        all.extend(found.into_iter().map(|a| Achievement { id: format!("{set}-{}", a.id), ..a }));
    }
    if all.is_empty() {
        note!(Info, "ps3.trophies", "there are no trophies to show"; sets = w.sets.join(" "), damaged = damaged, not_played = before);
        return Reply::Failed(of, if damaged { DAMAGED } else if before { NOT_YET } else { NONE });
    }
    order(&mut all);
    let got = all.iter().filter(|a| a.unlocked.is_some());
    note!(Info, "ps3.trophies", "read the trophies"; sets = w.sets.join(" "), all = all.len(), unlocked = got.count(), pictures = all.iter().filter(|a| a.icon.is_some()).count());
    Reply::List { of, list: all }
}

fn count<'a>(all: impl Iterator<Item = &'a Achievement>) -> Progress {
    let (got, n) = all.fold((0, 0), |n, a| (n.0 + a.unlocked.is_some() as u32, n.1 + 1));
    (n > 0).then_some((got, n))
}

/// How many are unlocked in each of these games. Nothing for what was not played yet, as the game itself may be on a disk
/// that is asleep.
pub fn progress(dir: &Path, kept: &Kept, who: &str, games: &[(Of, Vec<String>)]) -> Vec<(Of, Progress)> {
    let home = rpcs3::trophies(dir, kept, who);
    let set = |s: &String| {
        played(&home.join(s)).unwrap_or_else(|why| {
            note!(Warn, "ps3.trophies", "the trophies of a game cannot be read"; set = s, why = why);
            None
        })
    };
    let one = |sets: &[String]| count(sets.iter().filter_map(set).flatten().collect::<Vec<_>>().iter());
    let all: Vec<_> = games.iter().map(|(of, sets)| (*of, one(sets))).collect();
    note!(Debug, "ps3.trophies", "looked at all games"; games = all.len(), with = all.iter().filter(|a| a.1.is_some()).count());
    all
}

/// One set while its game is played.
#[derive(Default)]
struct Followed {
    /// What is unlocked already. Nothing if that could not be read yet.
    known: Option<BTreeSet<String>>,
    /// When the file was written that was read last.
    seen: Option<SystemTime>,
}

/// Follows what someone unlocks while a game is played. RPCS3 writes it down at that moment.
pub struct Watch {
    home: PathBuf,
    /// The sets of the game. Without any, all there are count.
    sets: Vec<String>,
    of: HashMap<String, Followed>,
}

impl Watch {
    /// Call this before the game starts. What is unlocked by then is not new.
    pub fn new(home: &Path, sets: &[String]) -> Self {
        let mut w = Self { home: home.into(), sets: sets.to_vec(), of: HashMap::new() };
        for s in w.there() {
            w.of.insert(s, Followed::default());
        }
        w.look();
        w
    }

    fn there(&self) -> Vec<String> {
        if !self.sets.is_empty() {
            return self.sets.iter().filter(|s| states(&self.home.join(s)).is_file()).cloned().collect();
        }
        fs::read_dir(&self.home).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| is_set(n)).collect()
    }

    /// What was unlocked since the last look, and how far along the game is now.
    pub fn look(&mut self) -> Option<(Vec<Achievement>, (u32, u32))> {
        let (mut new, mut changed) = (vec![], vec![]);
        for s in self.there() {
            let folder = self.home.join(&s);
            let Some(time) = fs::metadata(states(&folder)).and_then(|m| m.modified()).ok() else { continue };
            // One that was not there when the game started has nothing yet that is known.
            let f = self.of.entry(s.clone()).or_insert_with(|| Followed { known: Some(BTreeSet::new()), seen: None });
            if f.seen == Some(time) {
                continue;
            }
            // RPCS3 may be busy with it. Then it is looked at again the next time.
            let Ok(Some(all)) = played(&folder) else { continue };
            f.seen = Some(time);
            let got = all.iter().filter(|a| a.unlocked.is_some());
            match &mut f.known {
                Some(known) => new.extend(got.filter(|a| known.insert(a.id.clone())).cloned()),
                None => f.known = Some(got.map(|a| a.id.clone()).collect()),
            }
            changed.push(s);
        }
        if new.is_empty() {
            return None;
        }
        // The platinum one is for having got the last of the others.
        new.sort_by_key(|a| (a.grade == Some(Grade::Platinum), a.unlocked));
        let sets = if self.sets.is_empty() { &changed } else { &self.sets };
        let all: Vec<_> = sets.iter().filter_map(|s| played(&self.home.join(s)).ok()?).flatten().collect();
        Some((new, count(all.iter())?))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{ps3::disc::tests::{copied, disc as image, words as sfo}, xbox::tests::dir};

    const SET: &str = "NPWR00001_00";
    const TIDE: Of = Of::Ps3(*b"BLUS30443");

    /// A list as games have it, with a signature before it.
    pub(crate) fn conf(all: &[(&str, &str, &str, &str)]) -> String {
        let one = |(i, (kind, hidden, name, about)): (usize, &(&str, &str, &str, &str))| format!(" <trophy id=\"{i:03}\" hidden=\"{hidden}\" ttype=\"{kind}\" pid=\"000\">\n  <name>{name}</name>\n  <detail>{about}</detail>\n </trophy>\n");
        format!("<!--Sce-Np-Trophy-Signature: 00-->\n<trophyconf version=\"1.1\" platform=\"ps3\" policy=\"large\">\n <npcommid>{SET}</npcommid>\n <trophyset-version>01.00</trophyset-version>\n <title-name>Iron Tide</title-name>\n{}</trophyconf>\n", all.iter().enumerate().map(one).collect::<String>())
    }
    /// What RPCS3 writes: two tables, of kinds and of states.
    pub(crate) fn usr(all: &[Option<u64>]) -> Vec<u8> {
        let n = all.len() as u32;
        let mut b: Vec<u8> = [0x818F_54ADu32, 0x1_0000, 2, 0].iter().flat_map(|n| n.to_be_bytes()).collect();
        b.resize(48, 0);
        let (first, second) = (48 + 64u64, 48 + 64 + all.len() as u64 * 0x60);
        for (kind, size, from) in [(4u32, 0x50u32, first), (6, 0x60, second)] {
            [kind, size, 1, n].iter().for_each(|n| b.extend(n.to_be_bytes()));
            [from, 0].iter().for_each(|n| b.extend(n.to_be_bytes()));
        }
        for i in 0..n {
            [4, 0x50, i, 0, i, 4, 0].iter().for_each(|n| b.extend(n.to_be_bytes()));
            b.resize(first as usize + (i as usize + 1) * 0x60, 0);
        }
        for (i, t) in all.iter().enumerate() {
            let time = t.map_or(0, |t| (t + SINCE_YEAR_1) * 1_000_000);
            [6, 0x60, i as u32, 0, i as u32, t.is_some() as u32, 0, 0].iter().for_each(|n| b.extend(n.to_be_bytes()));
            [time, time].iter().for_each(|n| b.extend(n.to_be_bytes()));
            b.resize(second as usize + (i + 1) * 0x70, 0);
        }
        b
    }
    fn trp(all: &[(&str, &[u8])]) -> Vec<u8> {
        let mut b: Vec<u8> = [0xDCA2_4D00u32, 1, 0, 0, all.len() as u32, 64].iter().flat_map(|n| n.to_be_bytes()).collect();
        b.resize(64, 0);
        let mut at = 64 + 64 * all.len();
        for (name, data) in all {
            let mut e = name.as_bytes().to_vec();
            e.resize(32, 0);
            e.extend((at as u64).to_be_bytes());
            e.extend((data.len() as u64).to_be_bytes());
            e.resize(64, 0);
            b.extend(e);
            at += data.len();
        }
        all.iter().for_each(|f| b.extend(f.1));
        b
    }
    pub(crate) const FOUR: [(&str, &str, &str, &str); 4] =
        [("P", "no", "Lord of the Tide", "Unlock all others"), ("B", "no", "Salt &amp; Iron", "Win &#34;once&#x22;"), ("S", "yes", "Deep\n  Water", "Dive"), ("G", "no", "Storm <b>", "Sail on")];

    fn put(home: &Path, got: &[Option<u64>]) {
        let f = home.join(SET);
        fs::create_dir_all(&f).unwrap();
        fs::write(f.join("TROPCONF.SFM"), conf(&FOUR)).unwrap();
        fs::write(states(&f), usr(got)).unwrap();
        fs::write(f.join("TROP001.PNG"), b"\x89PNG").unwrap();
    }
    fn wanted(sets: &[&str], place: &Path) -> Wanted {
        Wanted { of: TIDE, who: "2".into(), sets: sets.iter().map(|s| s.to_string()).collect(), place: Some(place.into()), language: "de".into() }
    }

    #[test]
    fn what_someone_has_is_read() {
        let d = dir("trophies");
        let home = rpcs3::trophies(&d, &Kept::default(), "2");
        assert!(home.ends_with("dev_hdd0/home/00000002/trophy"));
        put(&home, &[None, Some(1_700_000_000), None, Some(1_700_000_900)]);
        let Reply::List { of, list } = achievements(&d, &Kept::default(), &wanted(&[SET], &d), &d.join("art")) else { panic!() };
        let facts: Vec<_> = list.iter().map(|a| (&*a.name, &*a.about, a.secret, a.unlocked, a.grade.unwrap(), a.icon.is_some())).collect();
        assert_eq!(of, TIDE);
        assert_eq!(facts, [
            ("Storm <b>", "Sail on", false, Some(1_700_000_900), Grade::Gold, false),
            ("Salt & Iron", "Win \"once\"", false, Some(1_700_000_000), Grade::Bronze, true),
            ("Lord of the Tide", "Unlock all others", false, None, Grade::Platinum, false),
            ("Deep Water", "Dive", true, None, Grade::Silver, false),
        ]);
        let all = [(TIDE, vec![SET.to_string()]), (Of::Ps3(*b"BCES00569"), vec!["NPWR00002_00".into()]), (Of::Ps3(*b"BCES00570"), vec![])];
        assert_eq!(progress(&d, &Kept::default(), "2", &all).iter().map(|p| p.1).collect::<Vec<_>>(), [Some((2, 4)), None, None]);
        assert_eq!(progress(&d, &Kept::default(), "3", &all)[0].1, None, "somebody else has none of it");
        fs::write(states(&home.join(SET)), b"something else").unwrap();
        assert!(matches!(achievements(&d, &Kept::default(), &wanted(&[SET], &d), &d), Reply::Failed(_, DAMAGED)));
    }

    #[test]
    fn a_game_that_was_not_played_tells_what_there_is() {
        let d = dir("trophies-game");
        let game = d.join("Tide");
        copied(&game, "BLUS30443", "Iron Tide");
        let inside = game.join("PS3_GAME/TROPDIR").join(SET);
        fs::create_dir_all(&inside).unwrap();
        fs::create_dir_all(game.join("PS3_GAME/TROPDIR/other")).unwrap();
        let own = [("B", "no", "Salz", "Gewinne")];
        let all = trp(&[("TROPCONF.SFM", conf(&[("B", "no", "", "")]).as_bytes()), ("TROP.SFM", conf(&FOUR).as_bytes()), ("TROP_04.SFM", conf(&own).as_bytes()), ("TROP000.PNG", b"\x89PNG..")]);
        fs::write(inside.join("TROPHY.TRP"), &all).unwrap();
        assert_eq!(disc::sets(&game), [SET]);
        let ask = |place: &Path, code: &str, sets: &[&str]| achievements(&d, &Kept::default(), &Wanted { language: code.into(), ..wanted(sets, place) }, &d.join("art"));
        let names = |r: Reply| if let Reply::List { list, .. } = r { list.into_iter().map(|a| (a.name, a.icon)).collect::<Vec<_>>() } else { panic!("{r:?}") };
        assert_eq!(names(ask(&game, "de", &[SET])), [("Salz".to_string(), Some(d.join("art/ps3-NPWR00001_00-000.png")))]);
        assert_eq!(names(ask(&game, "fr", &[SET])).len(), 4, "the usual words if there are none in this language");
        // In a copy of the whole disc, and in one that is still locked.
        let iso = |t: &[u8]| {
            let p = d.join("a.iso");
            fs::write(&p, image(&[("PS3_GAME/", b""), ("PS3_GAME/TROPDIR/", b""), ("PS3_GAME/TROPDIR/NPWR00001_00/", b""), ("PS3_GAME/PARAM.SFO", &sfo("BLUS30443", "Iron Tide")), ("PS3_GAME/TROPDIR/NPWR00001_00/TROPHY.TRP", t)])).unwrap();
            p
        };
        let p = iso(&all);
        assert_eq!(disc::sets(&p), [SET]);
        assert_eq!(names(ask(&p, "de", &[SET])).len(), 1);
        let p = iso(b"\x01\x02\x03\x04 locked");
        assert_eq!(disc::sets(&p), [SET]);
        assert!(matches!(ask(&p, "de", &[SET]), Reply::Failed(_, NOT_YET)));
        assert!(matches!(ask(&p, "de", &[]), Reply::Failed(_, NONE)));
        assert!(is_set(SET) && !is_set("NPWR00001_0x") && !is_set("../R00001_00") && !is_set("NPWR00001"));
    }

    #[test]
    fn what_is_unlocked_while_playing_is_told_once() {
        let d = dir("trophies-watch");
        let mut clock = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        let mut write = |got: &[Option<u64>]| {
            put(&d, got);
            clock += std::time::Duration::from_secs(1);
            fs::File::options().append(true).open(states(&d.join(SET))).unwrap().set_modified(clock).unwrap();
        };
        let look = |w: &mut Watch| w.look().map(|(v, p)| (v.into_iter().map(|a| a.name).collect::<Vec<_>>(), p));
        let sets = [SET.to_string()];
        // The first time it is played, the set comes with the game.
        let (mut first, mut any) = (Watch::new(&d, &sets), Watch::new(&d, &[]));
        assert_eq!(look(&mut first), None);
        write(&[None; 4]);
        assert_eq!((look(&mut first), look(&mut any)), (None, None));
        write(&[None, Some(5), None, None]);
        assert_eq!(look(&mut first), Some((vec!["Salt & Iron".into()], (1, 4))));
        assert_eq!(look(&mut any), Some((vec!["Salt & Iron".into()], (1, 4))), "also if it is not known which set the game has");
        assert_eq!(look(&mut first), None);
        // What was there before is not new, and the platinum one comes last.
        let mut w = Watch::new(&d, &sets);
        assert_eq!(look(&mut w), None);
        write(&[Some(9), Some(5), Some(8), Some(9)]);
        assert_eq!(look(&mut w), Some((vec!["Deep Water".into(), "Storm <b>".into(), "Lord of the Tide".into()], (4, 4))));
        // Another game's set says nothing about this one.
        let mut other = Watch::new(&d, &["NPWR00002_00".into()]);
        write(&[None; 4]);
        write(&[Some(9); 4]);
        assert_eq!(look(&mut other), None);
    }

    #[test]
    fn damaged_files_do_no_harm() {
        let (whole, text, pack) = (usr(&[None, Some(1), Some(2)]), conf(&FOUR), trp(&[("TROP.SFM", b"abc"), ("TROP000.PNG", b"\x89PNG")]));
        for n in 0..whole.len() {
            let _ = unlocked(&whole[..n]);
            let mut b = whole.clone();
            b[n..(n + 8).min(whole.len())].fill(0xFF);
            let _ = unlocked(&b);
        }
        for n in 0..pack.len() {
            let _ = files(&pack[..n]);
            let mut b = pack.clone();
            b[n..(n + 8).min(pack.len())].fill(0xFF);
            let _ = files(&b);
        }
        (0..text.len()).for_each(|n| _ = list(&text[..n]));
        assert!(list("<trophyconf><trophy id=\"1\" ttype='S'/><trophy id=\"x\"><trophy hidden").unwrap().len() == 1);
        assert_eq!((words("&bogus; &#xFFFFFFFF; & &amp;"), list("nothing").is_none()), ("&bogus; &#xFFFFFFFF; & &".into(), true));
    }
}
