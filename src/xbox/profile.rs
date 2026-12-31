//! The profile of a person in Xenia, made the way an Xbox 360 keeps it: a folder named after its
//! number, the XUID, with an encrypted `Account` file inside. Games write their saves and achievements
//! beside it as they are played. Nothing else is made up here: no gamerscore, no picture, no Xbox Live.
use crate::note;
use sha1::{Digest, Sha1};
use std::{
    fmt, fs,
    hash::{BuildHasher, Hasher},
    path::{Path, PathBuf},
};

/// The file on the disk, and the account inside it without its seal.
const SIZE: usize = 0x194;
const INSIDE: usize = 0x17C;
/// Where things are in the account, all with the highest byte first.
const NAME: usize = 0x08;
const NAME_LETTERS: usize = 16;
const FLAGS: usize = 0x30;
/// Every console has these two, so they protect nothing: they only show that a file is whole.
const RETAIL: [u8; 16] = [0xE1, 0xBC, 0x15, 0x9C, 0x73, 0xB1, 0xEA, 0xE9, 0xAB, 0x31, 0x70, 0xF3, 0xAD, 0x47, 0xEB, 0xF3];
const DEVKIT: [u8; 16] = [0xDA, 0xB6, 0x9A, 0xD9, 0x8E, 0x28, 0x76, 0x4F, 0x97, 0x7E, 0xE2, 0x48, 0x7E, 0x4F, 0x3F, 0x68];
/// The dashboard's own title, under which a console keeps profiles, and the kind of content they are.
const DASHBOARD: &str = "FFFE07D1";
const KIND: &str = "00010000";
/// The longest gamertag.
pub const LONGEST: usize = 15;

/// The number of a profile.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Xuid(pub u64);

impl fmt::Display for Xuid {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{:016X}", self.0)
    }
}
impl fmt::Debug for Xuid {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl Xuid {
    /// A new one, for a profile that was never on Xbox Live.
    pub fn new() -> Self {
        // The keys of a hasher are random, which is all that is needed here.
        let r = std::collections::hash_map::RandomState::new().build_hasher().finish();
        Self(0xE03 << 52 | r & 0x7FFF_FFFF)
    }

    /// As it is written in a folder name or in the settings.
    pub fn parse(s: &str) -> Option<Self> {
        let ok = s.len() == 16 && s.bytes().all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b));
        ok.then(|| u64::from_str_radix(s, 16).ok()).flatten().filter(|&n| n != 0).map(Self)
    }
}

fn hmac(key: &[u8; 16], data: &[u8]) -> [u8; 16] {
    let pad = |with: u8| {
        let mut p = [with; 64];
        p.iter_mut().zip(key).for_each(|(p, k)| *p ^= k);
        p
    };
    let inside = Sha1::new().chain_update(pad(0x36)).chain_update(data).finalize();
    let all = Sha1::new().chain_update(pad(0x5C)).chain_update(inside).finalize();
    all[..16].try_into().unwrap()
}

fn rc4(key: &[u8; 16], data: &mut [u8]) {
    let mut s: [u8; 256] = std::array::from_fn(|i| i as u8);
    let mut j = 0u8;
    for i in 0..256 {
        j = j.wrapping_add(s[i]).wrapping_add(key[i % 16]);
        s.swap(i, j as usize);
    }
    let (mut i, mut j) = (0u8, 0u8);
    for b in data {
        i = i.wrapping_add(1);
        j = j.wrapping_add(s[i as usize]);
        s.swap(i as usize, j as usize);
        *b ^= s[s[i as usize].wrapping_add(s[j as usize]) as usize];
    }
}

/// An account that was read or is to be written. What is in it that RX360 knows nothing about stays.
#[derive(Clone, PartialEq)]
pub struct Account {
    inside: [u8; INSIDE],
    key: [u8; 16],
}

impl Account {
    /// `country` is one of `COUNTRIES`, or 0. The language is left out on purpose: Xenia takes any
    /// language in here for a child's account. It goes where games look for it, see `console`.
    pub fn new(gamertag: &str, country: u8) -> Self {
        let mut a = Self { inside: [0; INSIDE], key: RETAIL };
        a.rename(gamertag);
        a.inside[FLAGS..FLAGS + 4].copy_from_slice(&(u32::from(country) << 8).to_be_bytes());
        a
    }

    pub fn open(file: &[u8]) -> Option<Self> {
        let file = file.get(..SIZE)?;
        [RETAIL, DEVKIT].into_iter().find_map(|key| {
            let seal: [u8; 16] = file[..16].try_into().unwrap();
            let mut rest = file[16..].to_vec();
            rc4(&hmac(&key, &seal), &mut rest);
            (hmac(&key, &rest) == seal).then(|| Self { inside: rest[8..].try_into().unwrap(), key })
        })
    }

    pub fn seal(&self) -> Vec<u8> {
        // Eight bytes that are there to be different each time. Xenia uses these, too.
        let mut rest = vec![0xFD; 8];
        rest.extend(self.inside);
        let seal = hmac(&self.key, &rest);
        rc4(&hmac(&self.key, &seal), &mut rest);
        [&seal[..], &rest].concat()
    }

    pub fn gamertag(&self) -> String {
        let all = self.inside[NAME..NAME + 2 * NAME_LETTERS].chunks(2).map(|c| u16::from_be_bytes([c[0], c[1]]));
        String::from_utf16_lossy(&all.take_while(|&c| c != 0).collect::<Vec<_>>())
    }

    pub fn rename(&mut self, gamertag: &str) {
        let room = &mut self.inside[NAME..NAME + 2 * NAME_LETTERS];
        room.fill(0);
        for (to, c) in room.chunks_mut(2).zip(gamertag.encode_utf16().take(LONGEST)) {
            to.copy_from_slice(&c.to_be_bytes());
        }
    }

    #[cfg(test)]
    fn flags(&self) -> u32 {
        u32::from_be_bytes(self.inside[FLAGS..FLAGS + 4].try_into().unwrap())
    }
}

/// What is wrong with a gamertag, if anything. The rules are the console's own, and Xenia checks them.
pub fn wrong(gamertag: &str) -> Option<&'static str> {
    let bad = |c: char| !c.is_ascii_alphanumeric() && c != ' ';
    if gamertag.is_empty() {
        Some("Type a gamertag.")
    } else if gamertag.chars().any(bad) {
        Some("A gamertag has only letters from A to Z, numbers and spaces.")
    } else if gamertag.len() > LONGEST {
        Some("A gamertag has 15 letters at most.")
    } else if !gamertag.starts_with(|c: char| c.is_ascii_alphabetic()) {
        Some("A gamertag starts with a letter.")
    } else if gamertag.ends_with(' ') || gamertag.contains("  ") {
        Some("A gamertag has single spaces, and none at the end.")
    } else {
        None
    }
}

/// A letter from A to Z that reads like this one.
fn plain(c: char) -> &'static str {
    const LIKE: &[(&str, &str)] = &[
        ("a", "àáâãåāăą"), ("ae", "äæ"), ("c", "çćĉċč"), ("d", "ďđð"), ("e", "èéêëēĕėęě"), ("g", "ĝğġģ"), ("h", "ĥħ"), ("i", "ìíîïĩīĭįı"),
        ("j", "ĵ"), ("k", "ķ"), ("l", "ĺļľŀł"), ("n", "ñńņňŋ"), ("o", "òóôõøōŏő"), ("oe", "öœ"), ("r", "ŕŗř"), ("s", "śŝşšș"), ("ss", "ß"),
        ("t", "ţťŧț"), ("th", "þ"), ("u", "ùúûũūŭůűų"), ("ue", "ü"), ("w", "ŵ"), ("y", "ýÿŷ"), ("z", "źżž"),
    ];
    LIKE.iter().find(|l| l.1.contains(c)).map_or("", |l| l.0)
}

/// The gamertag that comes closest to a name. It always follows the rules.
pub fn suggest(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if c.is_alphabetic() {
            let like = plain(c.to_lowercase().next().unwrap_or(c));
            let mut like = like.chars();
            if let Some(first) = like.next() {
                out.push(if c.is_uppercase() { first.to_ascii_uppercase() } else { first });
                out.extend(like);
            }
        } else if c != '\'' && c != '’' && !out.ends_with(' ') {
            // Anything between two words, such as a dot or a line.
            out.push(' ');
        }
    }
    let out = out.trim_start_matches(|c: char| !c.is_ascii_alphabetic());
    let out = out[..out.len().min(LONGEST)].trim_end();
    if out.is_empty() { "Player".into() } else { out.into() }
}

/// The folder a person's things are in, below Xenia's folder for content.
pub fn folder(content: &Path, id: Xuid) -> PathBuf {
    content.join(id.to_string())
}

/// The profile itself: a folder, or a file from a console.
pub(super) fn package(content: &Path, id: Xuid) -> PathBuf {
    let n = id.to_string();
    folder(content, id).join(DASHBOARD).join(KIND).join(n)
}

/// A profile that Xenia has.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub id: Xuid,
    pub gamertag: String,
}

/// Every profile that Xenia would find, by name.
pub fn list(content: &Path) -> Vec<Found> {
    let mut all = vec![];
    for id in fs::read_dir(content).into_iter().flatten().flatten().filter_map(|e| Xuid::parse(e.file_name().to_str()?)) {
        let p = package(content, id);
        let gamertag = if p.is_dir() {
            fs::read(p.join("Account")).ok().and_then(|b| Account::open(&b)).map(|a| a.gamertag())
        } else {
            // A package from a console carries its name on the outside.
            super::title::read(&p).ok().map(|t| t.name)
        };
        match gamertag {
            Some(gamertag) => all.push(Found { id, gamertag }),
            None if p.exists() => note!(Warn, "xbox.profile", "a profile cannot be read"; xuid = id),
            None => {}
        }
    }
    all.sort_by_key(|f| (f.gamertag.to_lowercase(), f.id.0));
    all
}

/// Whether there is an account, either by itself or packed into one file.
pub fn exists(content: &Path, id: Xuid) -> bool {
    let p = package(content, id);
    p.is_file() || p.join("Account").is_file()
}

/// The numbers of all profiles, without opening them.
pub fn ids(content: &Path) -> Vec<Xuid> {
    fs::read_dir(content).into_iter().flatten().flatten().filter_map(|e| Xuid::parse(e.file_name().to_str()?)).filter(|&id| exists(content, id)).collect()
}

/// Make a new profile.
pub fn create(content: &Path, gamertag: &str, country: u8) -> Result<Xuid, String> {
    let id = std::iter::repeat_with(Xuid::new).find(|&i| !folder(content, i).exists()).unwrap();
    put(content, id, gamertag, country).map(|()| id)
}

/// Make a profile with this number. It is either there afterwards, and can be read, or nothing is.
pub fn put(content: &Path, id: Xuid, gamertag: &str, country: u8) -> Result<(), String> {
    if let Some(w) = wrong(gamertag) {
        return Err(w.into());
    }
    let account = Account::new(gamertag, country).seal();
    // Saved games may be there without the account they belong to. They stay as they are.
    let there = folder(content, id).exists();
    // Xenia sees only folders with a number for a name, so it never finds half a profile.
    let half = content.join(format!("new-{id}"));
    let made = if there {
        let inside = package(content, id);
        fs::create_dir_all(&inside).and_then(|_| fs::write(inside.join("Account"), &account))
    } else {
        let inside = half.join(DASHBOARD).join(KIND).join(id.to_string());
        fs::create_dir_all(&inside).and_then(|_| fs::write(inside.join("Account"), &account)).and_then(|_| fs::rename(&half, folder(content, id)))
    };
    if let Err(e) = made {
        let _ = fs::remove_dir_all(&half);
        note!(Error, "xbox.profile", "a profile could not be made"; folder = content.display(), error = e);
        return Err(e.to_string());
    }
    if !list(content).iter().any(|f| f.id == id && f.gamertag == gamertag) {
        note!(Error, "xbox.profile", "a new profile does not read back"; xuid = id);
        if !there {
            let _ = fs::remove_dir_all(folder(content, id));
        }
        return Err(crate::lang::tr("The new profile could not be read back.").into());
    }
    note!(Info, "xbox.profile", "made a profile"; xuid = id, country = country, had_saves = there);
    Ok(())
}

/// Give a profile another gamertag. Everything else about it stays.
pub fn rename(content: &Path, id: Xuid, gamertag: &str) -> Result<(), String> {
    if let Some(w) = wrong(gamertag) {
        return Err(w.into());
    }
    let file = package(content, id).join("Account");
    let failed = |e: String| {
        note!(Warn, "xbox.profile", "a profile kept its old gamertag"; xuid = id, error = e);
        e
    };
    let mut a = fs::read(&file).map_err(|e| failed(e.to_string()))
        .and_then(|b| Account::open(&b).ok_or_else(|| failed("the account cannot be read".into())))?;
    if a.gamertag() == gamertag {
        return Ok(());
    }
    a.rename(gamertag);
    let new = file.with_extension("new");
    fs::write(&new, a.seal()).and_then(|_| fs::rename(&new, &file)).map_err(|e| {
        let _ = fs::remove_file(&new);
        failed(e.to_string())
    })?;
    note!(Info, "xbox.profile", "changed a gamertag"; xuid = id);
    Ok(())
}

/// The countries a console knows, with its numbers for them, and what people there call them.
pub const COUNTRIES: [(u8, &str, &str); 108] = [
    (1, "AE", "الإمارات"), (2, "AL", "Shqipëria"), (3, "AM", "Հայաստան"), (4, "AR", "Argentina"), (5, "AT", "Österreich"), (6, "AU", "Australia"),
    (7, "AZ", "Azərbaycan"), (8, "BE", "België / Belgique"), (9, "BG", "България"), (10, "BH", "البحرين"), (11, "BN", "Brunei"), (12, "BO", "Bolivia"),
    (13, "BR", "Brasil"), (14, "BY", "Беларусь"), (15, "BZ", "Belize"), (16, "CA", "Canada"), (18, "CH", "Schweiz / Suisse"), (19, "CL", "Chile"),
    (20, "CN", "中国"), (21, "CO", "Colombia"), (22, "CR", "Costa Rica"), (23, "CZ", "Česko"), (24, "DE", "Deutschland"), (25, "DK", "Danmark"),
    (26, "DO", "República Dominicana"), (27, "DZ", "الجزائر"), (28, "EC", "Ecuador"), (29, "EE", "Eesti"), (30, "EG", "مصر"), (31, "ES", "España"),
    (32, "FI", "Suomi"), (33, "FO", "Føroyar"), (34, "FR", "France"), (35, "GB", "United Kingdom"), (36, "GE", "საქართველო"), (37, "GR", "Ελλάδα"),
    (38, "GT", "Guatemala"), (39, "HK", "香港"), (40, "HN", "Honduras"), (41, "HR", "Hrvatska"), (42, "HU", "Magyarország"), (43, "ID", "Indonesia"),
    (44, "IE", "Ireland"), (45, "IL", "ישראל"), (46, "IN", "India"), (47, "IQ", "العراق"), (48, "IR", "ایران"), (49, "IS", "Ísland"),
    (50, "IT", "Italia"), (51, "JM", "Jamaica"), (52, "JO", "الأردن"), (53, "JP", "日本"), (54, "KE", "Kenya"), (55, "KG", "Кыргызстан"),
    (56, "KR", "대한민국"), (57, "KW", "الكويت"), (58, "KZ", "Қазақстан"), (59, "LB", "لبنان"), (60, "LI", "Liechtenstein"), (61, "LT", "Lietuva"),
    (62, "LU", "Luxembourg"), (63, "LV", "Latvija"), (64, "LY", "ليبيا"), (65, "MA", "المغرب"), (66, "MC", "Monaco"), (67, "MK", "Северна Македонија"),
    (68, "MN", "Монгол"), (69, "MO", "澳門"), (70, "MV", "Maldives"), (71, "MX", "México"), (72, "MY", "Malaysia"), (73, "NI", "Nicaragua"),
    (74, "NL", "Nederland"), (75, "NO", "Norge"), (76, "NZ", "New Zealand"), (77, "OM", "عمان"), (78, "PA", "Panamá"), (79, "PE", "Perú"),
    (80, "PH", "Pilipinas"), (81, "PK", "Pakistan"), (82, "PL", "Polska"), (83, "PR", "Puerto Rico"), (84, "PT", "Portugal"), (85, "PY", "Paraguay"),
    (86, "QA", "قطر"), (87, "RO", "România"), (88, "RU", "Россия"), (89, "SA", "السعودية"), (90, "SE", "Sverige"), (91, "SG", "Singapore"),
    (92, "SI", "Slovenija"), (93, "SK", "Slovensko"), (95, "SV", "El Salvador"), (96, "SY", "سوريا"), (97, "TH", "ไทย"), (98, "TN", "تونس"),
    (99, "TR", "Türkiye"), (100, "TT", "Trinidad and Tobago"), (101, "TW", "台灣"), (102, "UA", "Україна"), (103, "US", "United States"), (104, "UY", "Uruguay"),
    (105, "UZ", "Oʻzbekiston"), (106, "VE", "Venezuela"), (107, "VN", "Việt Nam"), (108, "YE", "اليمن"), (109, "ZA", "South Africa"), (110, "ZW", "Zimbabwe"),
];

/// The country Windows is set to, such as "DE". The United States if a console never knew it.
pub fn country(code: &str) -> u8 {
    COUNTRIES.iter().find(|c| c.1.eq_ignore_ascii_case(code)).map_or(103, |c| c.0)
}

/// The languages games can be in, with the console's numbers for them, the code Windows starts them
/// with, and their own names.
pub const LANGUAGES: [(u8, &str, &str); 16] = [
    (1, "en", "English"), (2, "ja", "日本語"), (3, "de", "Deutsch"), (4, "fr", "Français"), (5, "es", "Español"), (6, "it", "Italiano"), (7, "ko", "한국어"),
    (8, "zh-TW", "繁體中文"), (9, "pt", "Português"), (11, "pl", "Polski"), (12, "ru", "Русский"), (13, "sv", "Svenska"), (14, "tr", "Türkçe"),
    (15, "nb", "Norsk"), (16, "nl", "Nederlands"), (17, "zh-CN", "简体中文"),
];

/// The game language for a language of Windows or of RX360, such as "de-DE". English if there is none.
pub fn language(code: &str) -> u8 {
    let code = code.to_lowercase().replace('_', "-");
    let two = code.split('-').next().unwrap_or_default();
    match two {
        // Chinese has two ways of writing, and Norwegian two names.
        "zh" if ["tw", "hk", "mo", "hant"].iter().any(|p| code.contains(p)) => 8,
        "zh" => 17,
        "no" | "nn" => 15,
        _ => LANGUAGES.iter().find(|l| l.1 == two).map_or(1, |l| l.0),
    }
}

/// What a console knows about itself, in `xconfig.settings` beside Xenia's other files. This is where
/// games look for the language. Only the two places that are known are changed, and only in a file of
/// exactly the right size, which Xenia makes when it starts for the first time.
pub mod console {
    use super::*;
    pub const FILE: &str = "xconfig.settings";
    pub(super) const WHOLE: usize = 6680;
    pub(super) const LANGUAGE: usize = 2322;
    pub(super) const COUNTRY: usize = 2342;

    /// Returns whether it is set now.
    pub fn set(storage: &Path, language: u8, country: u8) -> bool {
        let file = storage.join(FILE);
        let Ok(mut b) = fs::read(&file) else {
            note!(Info, "xbox.profile", "the console has no settings before its first start, so the language counts from the second"; language = language);
            return false;
        };
        let now = b.get(LANGUAGE..LANGUAGE + 4).map(|l| u32::from_be_bytes(l.try_into().unwrap()));
        // Another size or an impossible language means that Xenia has changed how it keeps this.
        if b.len() != WHOLE || !now.is_some_and(|n| (1..=18).contains(&n)) {
            note!(Warn, "xbox.profile", "the settings of the console look different, so the language stays"; size = b.len());
            return false;
        }
        let before = b.clone();
        b[LANGUAGE..LANGUAGE + 4].copy_from_slice(&u32::from(language).to_be_bytes());
        if country != 0 {
            b[COUNTRY] = country;
        }
        if b == before {
            return true;
        }
        let new = file.with_extension("new");
        let done = fs::write(&new, &b).and_then(|_| fs::rename(&new, &file));
        match &done {
            Ok(()) => note!(Info, "xbox.profile", "set the language for games"; language = language, country = country),
            Err(e) => note!(Warn, "xbox.profile", "the language for games could not be set"; error = e),
        }
        done.is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::tests::said;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rx360-profile-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }
    fn sum(b: &[u8]) -> String {
        sha2::Sha256::digest(b).iter().map(|b| format!("{b:02x}")).collect()
    }

    /// The other side was made by following the steps in Xenia's source in another language.
    #[test]
    fn an_account_is_what_xenia_itself_would_write() {
        let b = Account::new("Master Chief", 24).seal();
        assert_eq!(b.len(), SIZE);
        assert_eq!(b[..8], [0x06, 0x0f, 0x9d, 0xe3, 0xea, 0xaa, 0xe0, 0x8f]);
        assert_eq!(sum(&b), "27a7f18964b00521cd5a64efb48cbdc63208be1020fcb27f757ba2bc9ad86568");
        // A console for developers seals them in another way, which has to stay as it is.
        let dev = Account { key: DEVKIT, ..Account::new("Dev", 103) };
        assert_eq!(sum(&dev.seal()), "e17cb512166c7914e1561e721e0fc22218a733b2211bf34e41b14574c64e2179");
        assert!(Account::open(&dev.seal()) == Some(dev));
    }

    #[test]
    fn an_account_holds_a_name_and_a_country_and_nothing_made_up() {
        let a = Account::open(&Account::new("Ann 2", 24).seal()).unwrap();
        assert_eq!((a.gamertag().as_str(), a.flags()), ("Ann 2", 24 << 8));
        assert_eq!(a.flags() & 0x3E00_0000, 0, "with a language, Xenia says that a child is playing");
        let known = |i: usize| (NAME..NAME + 32).contains(&i) || (FLAGS..FLAGS + 4).contains(&i);
        assert!(a.inside.iter().enumerate().all(|(i, &b)| b == 0 || known(i)), "no Xbox Live, no password, no picture");
        // The longest name still ends with a zero.
        let long = Account::new("ABCDEFGHIJKLMNOPQRS", 0);
        assert_eq!((long.gamertag().as_str(), &long.inside[NAME + 30..NAME + 32]), ("ABCDEFGHIJKLMNO", &[0, 0][..]));
    }

    #[test]
    fn a_damaged_account_is_never_believed() {
        let good = Account::new("Ann", 24).seal();
        assert!(Account::open(&good[..SIZE - 1]).is_none() && Account::open(&[]).is_none() && Account::open(&[0; SIZE]).is_none());
        for i in (0..SIZE).step_by(7) {
            let mut b = good.clone();
            b[i] ^= 1;
            assert!(Account::open(&b).is_none(), "byte {i}");
        }
    }

    #[test]
    fn numbers_look_like_those_of_a_console() {
        let many: std::collections::HashSet<u64> = (0..200).map(|_| Xuid::new().0).collect();
        assert!(many.len() > 190 && many.iter().all(|x| x >> 52 == 0xE03 && x & 0x000F_FFFF_8000_0000 == 0));
        let x = Xuid(0xE030_0000_0000_002A);
        assert_eq!((x.to_string().as_str(), Xuid::parse("E03000000000002A")), ("E03000000000002A", Some(x)));
        for bad in ["", "0000000000000000", "e03000000000002a", "E03000000000002", "E03000000000002AA", "+030000000000001", "../../../../../.."] {
            assert_eq!(Xuid::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn gamertags_follow_the_rules_of_the_console() {
        for good in ["A", "Ann", "Master Chief", "Player 1", "a1 2 3", "ABCDEFGHIJKLMNO"] {
            assert_eq!(wrong(good), None, "{good}");
        }
        for bad in ["", " ", "1Ann", " Ann", "Ann ", "A  B", "Ann-2", "Jörg", "ABCDEFGHIJKLMNOP", "a\tb", "名前"] {
            assert!(wrong(bad).is_some(), "{bad}");
        }
    }

    #[test]
    fn a_name_always_leads_to_a_gamertag() {
        for (name, tag) in [
            ("Ann", "Ann"), ("Jörg Müller", "Joerg Mueller"), ("xX_Sniper_Xx", "xX Sniper Xx"), ("123abc", "abc"), ("O'Neil", "ONeil"), ("Łukasz", "Lukasz"),
            ("Übermensch", "Uebermensch"), ("The Longest Name Ever", "The Longest Nam"), ("Fourteen Chars X", "Fourteen Chars"), ("名前", "Player"), ("", "Player"),
            ("  ...  ", "Player"), ("a - b", "a b"), ("Straße.7", "Strasse 7"),
        ] {
            assert_eq!(suggest(name), tag, "{name}");
        }
        for i in 0..5000u32 {
            let name: String = (0..i % 23).filter_map(|k| char::from_u32((i * 7919 + k * 104_729) % 0x2FFF)).collect();
            assert_eq!(wrong(&suggest(&name)), None, "{name:?}");
        }
    }

    #[test]
    fn a_new_profile_is_where_xenia_looks_for_it() {
        let d = dir("new");
        said();
        let id = create(&d, "Ann", 24).unwrap();
        let n = id.to_string();
        let file = d.join(&n).join("FFFE07D1/00010000").join(&n).join("Account");
        assert_eq!(fs::metadata(&file).unwrap().len(), 404);
        assert_eq!(fs::read_dir(&d).unwrap().count(), 1, "nothing else is left behind");
        assert_eq!(fs::read_dir(file.parent().unwrap()).unwrap().count(), 1, "no gamerscore and no picture");
        assert_eq!(list(&d), [Found { id, gamertag: "Ann".into() }]);
        assert!(said().iter().all(|l| !l.contains("Ann")), "a name is nobody's business");

        rename(&d, id, "Ann Two").unwrap();
        assert_eq!(list(&d), [Found { id, gamertag: "Ann Two".into() }]);
        assert_eq!(fs::read_dir(file.parent().unwrap()).unwrap().count(), 1);
        assert!(rename(&d, id, "Ann!").is_err() && create(&d, "", 0).is_err());
        assert!(rename(&d, Xuid(5), "Ann").is_err());
        assert_eq!(list(&d).len(), 1);
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn only_whole_profiles_are_found() {
        let d = dir("find");
        let b = create(&d, "Ben", 0).unwrap();
        let a = create(&d, "ann", 0).unwrap();
        for odd in ["0000000000000000", "new-E030000000000001", "E030000000000001", "5454082B"] {
            fs::create_dir_all(d.join(odd)).unwrap();
        }
        let broken = d.join("E030000000000002/FFFE07D1/00010000/E030000000000002");
        fs::create_dir_all(&broken).unwrap();
        fs::write(broken.join("Account"), [1; 404]).unwrap();
        said();
        assert_eq!(list(&d).iter().map(|f| f.id).collect::<Vec<_>>(), [a, b]);
        assert_eq!(said(), [r#"WARN  xbox.profile  "a profile cannot be read" xuid=E030000000000002"#]);
        assert!(list(&d.join("nowhere")).is_empty());
        assert!(exists(&d, a) && !exists(&d, Xuid(0xE030_0000_0000_0001)));
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn languages_and_countries_have_the_numbers_of_the_console() {
        for (code, n) in [("de-DE", 3), ("en", 1), ("pt_BR.UTF-8", 9), ("zh-TW", 8), ("zh-Hant-HK", 8), ("zh-CN", 17), ("nb-NO", 15), ("nn", 15), ("ja-JP", 2), ("fi-FI", 1), ("", 1)] {
            assert_eq!(language(code), n, "{code}");
        }
        assert_eq!([country("de"), country("US"), country("XX"), country("")], [24, 103, 103, 103]);
        assert!(COUNTRIES.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 < w[1].1), "both in order, so none is there twice");
    }

    #[test]
    fn the_language_goes_where_games_look_for_it() {
        let d = dir("console");
        assert!(!console::set(&d, 3, 24), "Xenia makes the file");
        let mut b: Vec<u8> = (0..console::WHOLE).map(|i| i as u8).collect();
        b[console::LANGUAGE..][..4].copy_from_slice(&[0, 0, 0, 1]);
        fs::write(d.join(console::FILE), &b).unwrap();
        assert!(console::set(&d, 3, 24));
        (b[console::LANGUAGE + 3], b[console::COUNTRY]) = (3, 24);
        assert_eq!(fs::read(d.join(console::FILE)).unwrap(), b, "and nothing else has changed");

        for odd in [vec![0; console::WHOLE], b[..6000].to_vec(), vec![]] {
            fs::write(d.join(console::FILE), &odd).unwrap();
            assert!(!console::set(&d, 3, 24));
            assert_eq!(fs::read(d.join(console::FILE)).unwrap(), odd, "a file of another kind stays as it is");
        }
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn saved_games_that_lost_their_account_get_it_back() {
        let content = dir("lost").join("content");
        let id = create(&content, "Tester", 103).unwrap();
        let save = folder(&content, id).join("4D5307E6/save.bin");
        fs::create_dir_all(save.parent().unwrap()).unwrap();
        fs::write(&save, "x").unwrap();
        fs::remove_file(package(&content, id).join("Account")).unwrap();
        assert!(!exists(&content, id) && list(&content).is_empty());
        put(&content, id, "Tester", 103).unwrap();
        assert!(exists(&content, id) && save.is_file() && list(&content).len() == 1);
        // The same number in another place, for another Xenia.
        let other = dir("lost-other").join("content");
        put(&other, id, "Tester", 103).unwrap();
        assert_eq!(list(&other)[0].id, id);
        assert!(put(&other, id, "no!", 103).is_err());
    }
}
