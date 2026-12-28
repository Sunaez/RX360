//! The Xbox 360 games of this PC, the way the launcher lists games.
use super::{
    names::Names,
    pages::{Pages, Wanted},
    title::{Entry, Kind},
};
use crate::{
    library::{Game, Source},
    note,
};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

/// Every target of a game that is played with Xenia starts with this.
pub const PREFIX: &str = "xenia:";

/// The title ID in a target. The later discs of a game have the same.
pub fn id_of(target: &str) -> Option<u32> {
    let id = target.strip_prefix(PREFIX)?.split(':').next()?;
    u32::from_str_radix(id, 16).ok().filter(|_| id.len() == 8)
}

/// What stays the same when a file without an ID is moved.
fn hash(name: &str) -> u32 {
    let h = name.to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    (h ^ (h >> 32)) as u32
}

fn target(e: &Entry, id: u32) -> String {
    match id {
        0 => format!("{PREFIX}file-{:08x}", hash(&e.file_name())),
        _ if e.title.disc > 1 && e.title.discs > 1 => format!("{PREFIX}{id:08X}:{}", e.title.disc),
        _ => format!("{PREFIX}{id:08X}"),
    }
}

/// The copy to play when a game is there twice: the disc or the download comes before loose files.
fn rank(k: Kind) -> usize {
    match k {
        Kind::Disc => 0,
        Kind::Package => 1,
        Kind::Program => 2,
        Kind::Archive => 3,
    }
}

/// The games that these files are, and what to look for on the wiki.
pub fn games(found: &[Entry], names: &Names, pages: &Pages) -> (Vec<Game>, Vec<Wanted>) {
    let mut best: Vec<(String, u32, &Entry)> = vec![];
    let mut at: HashMap<String, usize> = HashMap::new();
    for e in found {
        // A packed disc does not say what it is, but its name may.
        let id = if e.title.id != 0 { e.title.id } else { names.by_name(&e.file_name()).map_or(0, |k| k.ids[0]) };
        let t = target(e, id);
        match at.get(&t).copied() {
            Some(i) => {
                let (keep, drop) = if rank(e.title.kind) < rank(best[i].2.title.kind) { (e, best[i].2) } else { (best[i].2, e) };
                note!(Debug, "xbox.games", "a game is there twice"; game = t, used = keep.path.display(), not_used = drop.path.display());
                best[i].2 = keep;
            }
            None => {
                at.insert(t.clone(), best.len());
                best.push((t, id, e));
            }
        }
    }
    let (mut games, mut wanted) = (vec![], vec![]);
    for (target, id, e) in best {
        let known = names.get(id).map(|k| &**k);
        let file = e.file_name();
        wanted.push(Wanted::new(&target, id, known, &[&e.title.name, &file]));
        let better = pages.read(&target).and_then(|r| r.title);
        let title = [better, known.map(|k| k.title.clone()), Some(e.title.name.trim().to_string()), Some(file)].into_iter().flatten().find(|t| !t.is_empty()).unwrap_or_else(|| target.clone());
        let title = if e.title.disc > 1 && e.title.discs > 1 { crate::t!("{} (Disc {})", title, e.title.disc) } else { title };
        games.push(Game { title, target, source: Source::Xbox, place: Some(e.path.clone()), info: known.map(|k| k.info.clone()), x360db: known.map_or(id, |k| k.ids[0]), ..Default::default() });
    }
    (games, wanted)
}

const FOUND: &str = "found.json";

/// What was found last time, for a list that is there at once.
pub fn before(cache: &Path) -> Vec<Entry> {
    fs::read(cache.join(FOUND)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Look through the folders, and remember what is there.
pub fn look(cache: &Path, folders: &[PathBuf], before: &[Entry]) -> Vec<Entry> {
    let found = super::title::scan(folders, before);
    if found != before {
        let kept = fs::create_dir_all(cache).map_err(|e| e.to_string()).and_then(|()| crate::library::save(&cache.join(FOUND), &found));
        if let Err(e) = kept {
            note!(Warn, "xbox.scan", "what was found could not be kept"; error = e);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xbox::{names, tests::dir, title::Title};

    fn entry(path: &str, id: u32, disc: u8, discs: u8, kind: Kind, name: &str) -> Entry {
        Entry { path: path.into(), size: 1, time: 1, title: Title { id, disc, discs, kind, name: name.into() } }
    }

    #[test]
    fn games_get_their_name_from_the_best_place() {
        let d = dir("library");
        let found = [
            entry("/g/sg3.iso", 0x4D53_07E6, 1, 1, Kind::Disc, ""),
            entry("/g/58410A72", 0x5841_0A72, 0, 0, Kind::Package, "Its Own Name "),
            entry("/g/A Folder (EU)/default.xex", 0x9999_9999, 1, 1, Kind::Program, ""),
            entry("/g/Never Read.zar", 0, 0, 0, Kind::Archive, ""),
            entry("/g/Homemade.zar", 0, 0, 0, Kind::Archive, ""),
        ];
        let (games, wanted) = games(&found, &names::tests::names(), &Pages::open(&d));
        let list: Vec<(&str, &str)> = games.iter().map(|g| (g.title.as_str(), g.target.as_str())).collect();
        assert_eq!(list[..4], [("Some Game 3", "xenia:4D5307E6"), ("Its Own Name", "xenia:58410A72"), ("A Folder", "xenia:99999999"), ("Never Read", "xenia:415607E6")]);
        assert!(list[4].0 == "Homemade" && list[4].1.starts_with("xenia:file-"));
        assert!(games.iter().all(|g| g.source == Source::Xbox && g.place.is_some()));
        assert_eq!(games[0].info.as_ref().unwrap().by, "Someone");
        assert_eq!((wanted[0].id, &wanted[0].names[..]), (0x4D53_07E6, &["Some Game 3".to_string(), "sg3".to_string()][..]));
        assert_eq!(wanted[4].id, 0);
    }

    #[test]
    fn a_game_with_more_discs_or_copies() {
        let d = dir("library-discs");
        let found = [
            entry("/g/x/default.xex", 0x4D53_07E6, 1, 2, Kind::Program, ""),
            entry("/g/disc1.iso", 0x4D53_07E6, 1, 2, Kind::Disc, ""),
            entry("/g/disc2.iso", 0x4D53_07E6, 2, 2, Kind::Disc, ""),
            entry("/h/disc2.iso", 0x4D53_07E6, 2, 2, Kind::Disc, ""),
        ];
        let (games, _) = games(&found, &names::tests::names(), &Pages::open(&d));
        let list: Vec<(&str, &str, &str)> = games.iter().map(|g| (g.title.as_str(), g.target.as_str(), g.place.as_ref().unwrap().to_str().unwrap())).collect();
        assert_eq!(list, [("Some Game 3", "xenia:4D5307E6", "/g/disc1.iso"), ("Some Game 3 (Disc 2)", "xenia:4D5307E6:2", "/g/disc2.iso")]);
        assert_eq!((id_of("xenia:4D5307E6:2"), id_of("xenia:file-00000001"), id_of("steam://rungameid/1")), (Some(0x4D53_07E6), None, None));
    }

    #[test]
    fn what_was_found_is_there_the_next_time() {
        let (d, cache) = (dir("library-kept"), dir("library-cache"));
        std::fs::write(d.join("Game.iso"), crate::xbox::title::tests::iso(0, "default.xex", &crate::xbox::title::tests::xex(7, 1, 1))).unwrap();
        assert!(before(&cache).is_empty());
        let found = look(&cache, std::slice::from_ref(&d), &[]);
        assert_eq!((found.len(), before(&cache)), (1, found.clone()));
        fs::write(cache.join(FOUND), "nonsense").unwrap();
        assert!(before(&cache).is_empty());
        // A folder that was taken off the list takes its games with it.
        assert!(look(&cache, &[], &found).is_empty() && before(&cache).is_empty());
    }
}
