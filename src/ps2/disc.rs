//! What PS2 game a file is. The disc itself says so, whatever the file is called and however it is packed. Every file
//! here comes from somebody else, so nothing in it is trusted.
use std::{
    fs::File,
    io::{self, BufReader, Read, Seek, SeekFrom},
    path::Path,
};

const SECTOR: usize = 2048;
/// No program of a PS2 game is larger.
const MOST_PROGRAM: u32 = 64 << 20;

pub(crate) fn u32_at(b: &[u8], i: usize) -> u32 {
    b.get(i..i + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn odd(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why.to_string())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Disc {
    /// Its number, as in PCSX2's lists: SLUS-20946.
    pub serial: String,
    /// A sum of its program, which tells which print of the disc it is. Codes only fit one of them.
    pub crc: u32,
}

/// The ways a disc is kept in a file. Each gives back bytes as they were before they were packed.
enum Packed {
    Not(File),
    Cso(Cso),
    Chd(Box<Chd>),
}

impl Packed {
    fn open(path: &Path) -> io::Result<Self> {
        let mut f = File::open(path)?;
        let mut head = [0; 24];
        f.read_exact(&mut head)?;
        Ok(match &head[..4] {
            b"CISO" | b"ZISO" => Self::Cso(Cso::open(f, &head)?),
            b"MCom" => Self::Chd(Box::new(Chd::open(f)?)),
            _ => Self::Not(f),
        })
    }

    fn read(&mut self, at: u64, to: &mut [u8]) -> io::Result<()> {
        match self {
            Self::Not(f) => {
                f.seek(SeekFrom::Start(at))?;
                f.read_exact(to)
            }
            Self::Cso(c) => in_blocks(c, at, to),
            Self::Chd(c) => in_blocks(&mut **c, at, to),
        }
    }
}

/// Something in blocks of one size.
trait Blocks {
    fn size(&self) -> usize;
    fn load(&mut self, n: u32) -> io::Result<&[u8]>;
}

/// Put together what is asked for, from as many blocks as it takes.
fn in_blocks(b: &mut impl Blocks, mut at: u64, mut to: &mut [u8]) -> io::Result<()> {
    let size = b.size().max(1);
    while !to.is_empty() {
        let n = u32::try_from(at / size as u64).map_err(|_| odd("it is too long"))?;
        let some = b.load(n)?.get((at % size as u64) as usize..).filter(|s| !s.is_empty()).ok_or_else(|| odd("a block is too short"))?;
        let len = some.len().min(to.len());
        to[..len].copy_from_slice(&some[..len]);
        to = &mut to[len..];
        at += len as u64;
    }
    Ok(())
}

/// CSO and ZSO: blocks packed each by itself, with a list of where they are in front.
struct Cso {
    f: File,
    block: usize,
    shift: u8,
    lz4: bool,
    blocks: u32,
    now: Option<u32>,
    data: Vec<u8>,
}

impl Cso {
    fn open(f: File, head: &[u8; 24]) -> io::Result<Self> {
        let (total, block) = (u32_at(head, 8) as u64 | (u32_at(head, 12) as u64) << 32, u32_at(head, 16) as usize);
        if !(SECTOR..=1 << 20).contains(&block) || head[21] > 31 {
            return Err(odd("its blocks have an odd size"));
        }
        let blocks = u32::try_from(total.div_ceil(block as u64)).map_err(|_| odd("it is too long"))?;
        Ok(Self { f, block, shift: head[21], lz4: head[0] == b'Z', blocks, now: None, data: vec![] })
    }
}

impl Blocks for Cso {
    fn size(&self) -> usize {
        self.block
    }

    fn load(&mut self, n: u32) -> io::Result<&[u8]> {
        if self.now != Some(n) {
            if n >= self.blocks {
                return Err(odd("there is no such block"));
            }
            let mut two = [0; 8];
            self.f.seek(SeekFrom::Start(24 + n as u64 * 4))?;
            self.f.read_exact(&mut two)?;
            let (first, next) = (u32_at(&two, 0), u32_at(&two, 4));
            let place = |i: u32| ((i & 0x7FFF_FFFF) as u64) << self.shift;
            let len = place(next).checked_sub(place(first)).filter(|l| *l <= 2 << 20).ok_or_else(|| odd("its list is damaged"))?;
            let mut b = vec![0; len as usize];
            self.f.seek(SeekFrom::Start(place(first)))?;
            self.f.read_exact(&mut b)?;
            let whole = if first >> 31 == 1 {
                Some(b)
            } else if self.lz4 {
                lz4(&b, self.block)
            } else {
                // What is left over after the end is only there to fill up.
                let mut out = vec![0; self.block];
                let mut d = miniz_oxide::inflate::core::DecompressorOxide::new();
                let flags = miniz_oxide::inflate::core::inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF;
                let (done, _, n) = miniz_oxide::inflate::core::decompress(&mut d, &b, &mut out, 0, flags);
                out.truncate(n);
                (done == miniz_oxide::inflate::TINFLStatus::Done).then_some(out)
            };
            self.data = whole.ok_or_else(|| odd("a block is damaged"))?;
            self.now = Some(n);
        }
        Ok(&self.data)
    }
}

/// Unpack one block of LZ4, of which no more than `most` bytes are wanted.
fn lz4(b: &[u8], most: usize) -> Option<Vec<u8>> {
    let (mut i, mut out) = (0, Vec::with_capacity(most));
    let long = |i: &mut usize, n: u8| {
        let mut n = n as usize;
        if n == 15 {
            loop {
                let x = *b.get(*i)?;
                *i += 1;
                n += x as usize;
                if x != 255 {
                    break;
                }
            }
        }
        Some(n)
    };
    while out.len() < most {
        let token = *b.get(i)?;
        i += 1;
        let n = long(&mut i, token >> 4)?;
        out.extend_from_slice(b.get(i..i.checked_add(n)?)?);
        i += n;
        if out.len() >= most {
            break;
        }
        let back = u16::from_le_bytes([*b.get(i)?, *b.get(i + 1)?]) as usize;
        i += 2;
        let n = long(&mut i, token & 15)? + 4;
        let from = out.len().checked_sub(back).filter(|_| back > 0)?;
        for k in 0..n.min(most - out.len()) {
            out.push(out[from + k]);
        }
    }
    out.truncate(most);
    Some(out)
}

/// CHD, the packed format of MAME, which most people keep PS2 games in.
struct Chd {
    chd: chd::Chd<BufReader<File>>,
    now: Option<u32>,
    packed: Vec<u8>,
    data: Vec<u8>,
}

impl Chd {
    fn open(mut f: File) -> io::Result<Self> {
        f.rewind()?;
        let chd = chd::Chd::open(BufReader::new(f), None).map_err(io::Error::other)?;
        if chd.header().hunk_size() > 16 << 20 {
            return Err(odd("its blocks have an odd size"));
        }
        let data = chd.get_hunksized_buffer();
        Ok(Self { chd, now: None, packed: vec![], data })
    }
}

impl Blocks for Chd {
    fn size(&self) -> usize {
        self.data.len()
    }

    fn load(&mut self, n: u32) -> io::Result<&[u8]> {
        if self.now != Some(n) {
            self.now = None;
            self.chd.hunk(n).and_then(|mut h| h.read_hunk_in(&mut self.packed, &mut self.data)).map_err(io::Error::other)?;
            self.now = Some(n);
        }
        Ok(&self.data)
    }
}

/// A disc as rows of sectors, without what a CD has around each of them.
pub(crate) struct Sectors {
    of: Packed,
    apart: u64,
    skip: u64,
}

impl Sectors {
    /// None if it is no disc with files on it.
    pub(crate) fn open(path: &Path) -> io::Result<Option<Self>> {
        let mut of = Packed::open(path)?;
        // DVDs, then CDs as they are on the disc, without and with the part for its own data.
        for (apart, skip) in [(2048, 0), (2352, 16), (2352, 24), (2448, 16), (2448, 24), (2448, 0)] {
            let mut b = [0; 6];
            if of.read(16 * apart + skip, &mut b).is_ok() && b == *b"\x01CD001" {
                return Ok(Some(Self { of, apart, skip }));
            }
        }
        Ok(None)
    }

    pub(crate) fn read(&mut self, sector: u32, len: usize) -> io::Result<Vec<u8>> {
        let mut b = vec![0; len];
        if self.apart == SECTOR as u64 {
            self.of.read(sector as u64 * self.apart, &mut b)?;
            return Ok(b);
        }
        for (i, part) in b.chunks_mut(SECTOR).enumerate() {
            self.of.read((sector as u64 + i as u64) * self.apart + self.skip, part)?;
        }
        Ok(b)
    }

    /// Where a file is, and how long. Its folders are parted by \.
    pub(crate) fn find(&mut self, path: &str) -> io::Result<Option<(u32, u32)>> {
        let head = self.read(16, SECTOR)?;
        let mut now = (u32_at(&head, 158), u32_at(&head, 166));
        for part in path.split(['\\', '/']).filter(|p| !p.is_empty()) {
            if now.1 > 4 << 20 {
                return Ok(None);
            }
            let list = self.read(now.0, now.1 as usize)?;
            let Some(hit) = entries(&list).into_iter().find(|e| e.0.eq_ignore_ascii_case(part)) else { return Ok(None) };
            now = hit.1;
        }
        Ok(Some(now))
    }

    /// The names of what is in a folder.
    pub(crate) fn names(&mut self, folder: &str) -> io::Result<Vec<String>> {
        let Some((at, len)) = self.find(folder)?.filter(|f| f.1 <= 4 << 20) else { return Ok(vec![]) };
        Ok(entries(&self.read(at, len as usize)?).into_iter().map(|e| e.0).collect())
    }
}

/// What is in a folder of a disc: each name, where it is, and how long.
fn entries(list: &[u8]) -> Vec<(String, (u32, u32))> {
    let (mut i, mut all) = (0, vec![]);
    while i < list.len() {
        let len = list[i] as usize;
        if len == 0 {
            // An entry never goes over the end of a sector.
            i = (i / SECTOR + 1) * SECTOR;
            continue;
        }
        if let Some(e) = list.get(i..i + len).filter(|e| e.len() > 33) {
            let name = String::from_utf8_lossy(e.get(33..33 + e[32] as usize).unwrap_or_default());
            all.push((name.split(';').next().unwrap_or_default().to_string(), (u32_at(e, 2), u32_at(e, 10))));
        }
        i += len;
    }
    all
}

/// What PS2 game a file is. None for anything else, such as a game for another console.
pub fn read(path: &Path) -> io::Result<Option<Disc>> {
    let Some(mut d) = Sectors::open(path)? else { return Ok(None) };
    let Some((at, len)) = d.find("SYSTEM.CNF")? else { return Ok(None) };
    let text = d.read(at, len.min(4096) as usize)?;
    // "BOOT2 = cdrom0:\SLUS_209.46;1". Discs for the first PlayStation say BOOT.
    let text = String::from_utf8_lossy(&text);
    let Some(boot) = text.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == "BOOT2").map(|(_, v)| v.trim()) else { return Ok(None) };
    let file = boot.split_once(':').map_or(boot, |b| b.1).split(';').next().unwrap_or_default();
    let name = file.rsplit(['\\', '/']).next().unwrap_or_default();
    let serial = name.to_uppercase().replace('.', "").replace('_', "-");
    if !is_serial(&serial) {
        return Ok(None);
    }
    let Some((at, len)) = d.find(file)?.filter(|p| p.1 <= MOST_PROGRAM) else { return Ok(None) };
    let crc = d.read(at, len as usize)?.chunks_exact(4).fold(0, |x, c| x ^ u32_at(c, 0));
    Ok(Some(Disc { serial, crc }))
}

/// It becomes a part of names of files.
pub fn is_serial(s: &str) -> bool {
    s.len() > 5 && s.len() < 16 && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::xbox::tests::dir;
    use std::fs;

    /// A disc with one program on it, and what this console reads first.
    pub(crate) fn iso(serial: &str, program: &[u8]) -> Vec<u8> {
        with(&format!("BOOT2 = cdrom0:\\{};1\r\nVER = 1.00\r\n", name(serial)), serial, program)
    }
    fn name(serial: &str) -> String {
        format!("{}_{}.{}", &serial[..4], &serial[5..8], &serial[8..])
    }
    fn with(text: &str, serial: &str, program: &[u8]) -> Vec<u8> {
        let mut d = vec![0; 24 * SECTOR + program.len().next_multiple_of(SECTOR)];
        d[16 * SECTOR..16 * SECTOR + 6].copy_from_slice(b"\x01CD001");
        let put = |d: &mut Vec<u8>, at: usize, b: &[u8]| d[at..at + b.len()].copy_from_slice(b);
        put(&mut d, 16 * SECTOR + 158, &20u32.to_le_bytes());
        put(&mut d, 16 * SECTOR + 166, &4096u32.to_le_bytes());
        // The second entry is in the next sector, as entries do not go over the end of one.
        for (at, n, sector, len) in [(20 * SECTOR, format!("{};1", name(serial)), 23u32, program.len()), (21 * SECTOR, "SYSTEM.CNF;1".into(), 22, text.len())] {
            d[at] = (33 + n.len()) as u8;
            put(&mut d, at + 2, &sector.to_le_bytes());
            put(&mut d, at + 10, &(len as u32).to_le_bytes());
            d[at + 32] = n.len() as u8;
            put(&mut d, at + 33, n.as_bytes());
        }
        put(&mut d, 22 * SECTOR, text.as_bytes());
        put(&mut d, 23 * SECTOR, program);
        d
    }

    const PROGRAM: [u8; 5000] = {
        let mut b = [7; 5000];
        (b[0], b[4]) = (0xAA, 0x55);
        b
    };
    fn want() -> Disc {
        // Everything else is there twice.
        Disc { serial: "SLUS-20946".into(), crc: 0xAA ^ 0x55 }
    }

    #[test]
    fn a_disc_says_what_it_is_however_it_is_kept() {
        let d = dir("ps2-disc");
        let iso = iso("SLUS-20946", &PROGRAM);
        let p = d.join("x.iso");
        fs::write(&p, &iso).unwrap();
        assert_eq!(read(&p).unwrap(), Some(want()));
        // As it is on a CD.
        for (apart, skip) in [(2352, 16), (2352, 24), (2448, 24)] {
            let mut cd = vec![0; iso.len() / SECTOR * apart];
            for (i, s) in iso.chunks(SECTOR).enumerate() {
                cd[i * apart + skip..][..SECTOR].copy_from_slice(s);
            }
            fs::write(&p, cd).unwrap();
            assert_eq!(read(&p).unwrap(), Some(want()), "{apart} {skip}");
        }
        for z in [false, true] {
            fs::write(&p, cso(&iso, z)).unwrap();
            assert_eq!(read(&p).unwrap(), Some(want()), "{z}");
        }
    }

    /// Packed with the plainest way each of them has.
    fn cso(iso: &[u8], lz4: bool) -> Vec<u8> {
        let blocks = iso.chunks(SECTOR).enumerate().map(|(i, b)| match (i % 3, lz4) {
            (0, _) => (true, b.to_vec()),
            (_, false) => (false, [&miniz_oxide::deflate::compress_to_vec(b, 6)[..], &[0, 0]].concat()),
            // All of it as it is, in one piece: 15, and then 2033 more.
            (_, true) => (false, [&[0xF0][..], &[255; 7], &[248], b].concat()),
        });
        let blocks: Vec<_> = blocks.collect();
        let mut out = [if lz4 { &b"ZISO"[..] } else { b"CISO" }, &24u32.to_le_bytes(), &(iso.len() as u64).to_le_bytes(), &(SECTOR as u32).to_le_bytes(), &[1, 0, 0, 0]].concat();
        let mut at = out.len() + (blocks.len() + 1) * 4;
        for (plain, b) in &blocks {
            out.extend((at as u32 | (*plain as u32) << 31).to_le_bytes());
            at += b.len();
        }
        out.extend((at as u32).to_le_bytes());
        blocks.iter().for_each(|b| out.extend(&b.1));
        out
    }

    #[test]
    fn lz4_is_unpacked() {
        // "abc", then nine more from three back, then "!".
        assert_eq!(lz4(&[0x35, b'a', b'b', b'c', 3, 0, 0x10, b'!'], 13).unwrap(), b"abcabcabcabc!");
        assert!(lz4(&[0x35, b'a', b'b', b'c', 9, 0], 13).is_none(), "from before the start");
        assert!(lz4(&[], 1).is_none() && lz4(&[0xF0, 255], 1).is_none());
    }

    /// Made with `chdman createdvd` and `createcd` from the same kind of disc.
    #[test]
    fn a_chd_is_read() {
        let d = dir("ps2-chd");
        for (name, b) in [("dvd", &include_bytes!("../../assets/tests/ps2-dvd.chd")[..]), ("cd", include_bytes!("../../assets/tests/ps2-cd.chd"))] {
            let p = d.join(name);
            fs::write(&p, b).unwrap();
            assert_eq!(read(&p).unwrap(), Some(want()), "{name}");
            fs::write(&p, &b[..b.len() / 2]).unwrap();
            assert!(!matches!(read(&p), Ok(Some(_))), "half of it");
        }
    }

    #[test]
    fn other_files_are_no_ps2_games() {
        let d = dir("ps2-none");
        let p = d.join("x");
        for (b, why) in [
            (with("BOOT = cdrom:\\SLUS_012.34;1\r\n", "SLUS-01234", &PROGRAM), "the first PlayStation"),
            (with("BOOT2 = cdrom0:\\..\\..\\x;1\r\n", "SLUS-20946", &PROGRAM), "no number"),
            (with("BOOT2 = cdrom0:\\SLUS_999.99;1\r\n", "SLUS-20946", &PROGRAM), "its program is not there"),
            (vec![0; 1 << 20], "nothing"),
        ] {
            fs::write(&p, b).unwrap();
            assert_eq!(read(&p).unwrap(), None, "{why}");
        }
        for b in [&b"CISO"[..], b"MComprHD and then nothing that fits", b"ZISO\x18\0\0\0\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\0\x08\0\0\x01\xFF\0\0"] {
            fs::write(&p, b).unwrap();
            assert!(!matches!(read(&p), Ok(Some(_))));
        }
        // Lists that lead round in circles or nowhere do not hang it.
        let mut b = iso("SLUS-20946", &PROGRAM);
        b[16 * SECTOR + 166..][..4].fill(0xFF);
        fs::write(&p, &b).unwrap();
        assert_eq!(read(&p).unwrap(), None);
    }
}
