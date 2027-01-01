//! Getting a program from its own page on GitHub: what the newest version is, the download, whether it is the file that
//! was published, and unpacking it.
use crate::note;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Component, Path},
};

/// The downloads are 4 to 40 MB, and what is in them up to 150.
const MOST_DOWNLOAD: u64 = 300 << 20;
const MOST_UNPACKED: u64 = 1 << 30;

/// Where to get it. Tests point this at a server of their own.
#[derive(Clone, Debug)]
pub struct Sites {
    pub api: String,
    pub web: String,
}

impl Default for Sites {
    fn default() -> Self {
        Self { api: "https://api.github.com".into(), web: "https://github.com".into() }
    }
}

/// A program on GitHub.
pub struct Program {
    pub name: &'static str,
    /// Where it is, and where the log says things about it.
    pub repo: &'static str,
    pub area: &'static str,
    /// What its file for Windows is called, for a version.
    pub file: fn(&str) -> String,
    /// An address below `releases` that leads on to one with the newest version in it.
    pub newest: &'static str,
}

/// A version that can be got.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    /// Its name. It does not have to tell which of two is newer.
    pub tag: String,
    pub url: String,
    pub size: Option<u64>,
    /// The SHA-256 GitHub has for the file.
    pub sum: Option<String>,
}

/// It becomes the name of a folder.
pub fn plain(tag: &str) -> bool {
    !tag.is_empty() && tag.len() < 80 && !tag.starts_with('.') && !tag.ends_with('.') && tag.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// A release, from GitHub's description of it.
pub fn release(p: &Program, json: &str) -> Result<Release, &'static str> {
    let v: Value = serde_json::from_str(json).map_err(|_| "that is no description of a release")?;
    let tag = v["tag_name"].as_str().filter(|t| plain(t)).ok_or("it has no usable name")?;
    let name = (p.file)(tag);
    let file = v["assets"].as_array().into_iter().flatten().find(|a| a["name"] == *name).ok_or("it has nothing for Windows")?;
    let url = file["browser_download_url"].as_str().ok_or("it has no address")?;
    let sum = file["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).filter(|d| d.len() == 64);
    Ok(Release { tag: tag.into(), url: url.into(), size: file["size"].as_u64(), sum: sum.map(str::to_lowercase) })
}

/// What the newest version is.
pub fn latest(p: &Program, sites: &Sites) -> Result<Release, String> {
    let ask = || {
        let mut r = crate::art::agent(20).get(format!("{}/repos/{}/releases/latest", sites.api, p.repo)).header("Accept", "application/vnd.github+json").call().map_err(|e| e.to_string())?;
        let json = r.body_mut().with_config().limit(4 << 20).read_to_string().map_err(|e| e.to_string())?;
        release(p, &json).map_err(String::from)
    };
    let e = match ask() {
        Ok(r) => return Ok(r),
        Err(e) => e,
    };
    // GitHub only answers so many questions an hour from one address. Its web page knows as well.
    note!(Info, p.area, "GitHub did not answer, so its page is asked"; error = e);
    let r = crate::art::agent(20)
        .get(format!("{}/{}/releases/{}", sites.web, p.repo, p.newest))
        .config()
        .max_redirects(0)
        .max_redirects_will_error(false)
        .build()
        .call()
        .map_err(|e| e.to_string())?;
    let to = r.headers().get("location").and_then(|l| l.to_str().ok()).unwrap_or_default();
    let rest = ["/releases/download/", "/releases/tag/"].iter().find_map(|s| Some(to.split_once(s)?.1)).unwrap_or_default();
    let tag = rest.split('/').next().filter(|t| plain(t)).ok_or("GitHub does not say which version is the newest")?;
    Ok(Release { tag: tag.into(), url: format!("{}/{}/releases/download/{tag}/{}", sites.web, p.repo, (p.file)(tag)), size: None, sum: None })
}

/// Get the file of a release, and make sure that it is the right one. `progress` hears how many of how
/// many bytes are there.
pub fn download(p: &Program, r: &Release, progress: impl Fn(u64, u64)) -> Result<Vec<u8>, String> {
    let mut answer = crate::art::agent(1800).get(&r.url).call().map_err(|e| e.to_string())?;
    let size = r.size.or_else(|| answer.headers().get("content-length")?.to_str().ok()?.parse().ok()).unwrap_or(0);
    let mut from = answer.body_mut().with_config().limit(MOST_DOWNLOAD).reader();
    let (mut all, mut some) = (Vec::with_capacity(size.min(64 << 20) as usize), vec![0; 128 << 10]);
    loop {
        match from.read(&mut some).map_err(|e| e.to_string())? {
            0 => break,
            n => all.extend_from_slice(&some[..n]),
        }
        progress(all.len() as u64, size);
    }
    let sum = Sha256::digest(&all).iter().map(|b| format!("{b:02x}")).collect::<String>();
    if r.size.is_some_and(|s| s != all.len() as u64) || r.sum.as_ref().is_some_and(|s| *s != sum) {
        note!(Error, p.area, "the download is not the file that was published"; version = r.tag, bytes = all.len(), expected = r.size.unwrap_or(0), sha256 = sum, published = r.sum.as_deref().unwrap_or("not given"));
        return Err(crate::t!("The download is damaged."));
    }
    note!(Info, p.area, &format!("downloaded {}", p.name); version = r.tag, bytes = all.len(), sha256 = sum, compared = r.sum.is_some());
    Ok(all)
}

/// The progress of a download in steps of one in a hundred, each told once.
pub fn in_hundred(tell: impl Fn(u8)) -> impl Fn(u64, u64) {
    let shown = std::cell::Cell::new(u8::MAX);
    move |n, of| {
        let p = (n * 100).checked_div(of).unwrap_or(0).min(100) as u8;
        if shown.replace(p) != p {
            tell(p);
        }
    }
}

/// Unpack an archive into a new folder.
pub fn unpack(archive: &[u8], to: &Path) -> Result<usize, String> {
    let mut a = sevenz_rust2::ArchiveReader::new(std::io::Cursor::new(archive), sevenz_rust2::Password::empty()).map_err(|e| e.to_string())?;
    let (mut files, mut room, mut bad) = (0, MOST_UNPACKED, None);
    a.for_each_entries(|e, from| {
        let name = e.name().replace('\\', "/");
        // Only ever into the folder itself.
        let inside = !name.is_empty() && !name.contains(':') && Path::new(&name).components().all(|c| matches!(c, Component::Normal(_)));
        if !inside {
            bad = Some(format!("{name:?} does not belong in it"));
            return Ok(false);
        }
        let at = to.join(&name);
        if e.is_directory() {
            fs::create_dir_all(&at)?;
            return Ok(true);
        }
        if let Some(p) = at.parent() {
            fs::create_dir_all(p)?;
        }
        let n = std::io::copy(&mut from.take(room + 1), &mut fs::File::create(&at)?)?;
        if n > room {
            bad = Some("there is too much in it".into());
            return Ok(false);
        }
        (files, room) = (files + 1, room - n);
        Ok(true)
    })
    .map_err(|e| e.to_string())?;
    bad.map_or(Ok(files), Err)
}

/// Copy a folder with everything in it. Says how many files and bytes that were.
pub fn copy_all(from: &Path, to: &Path) -> std::io::Result<(usize, u64)> {
    fs::create_dir_all(to)?;
    let mut sum = (0, 0);
    for e in fs::read_dir(from)? {
        let e = e?;
        let (kind, at) = (e.file_type()?, to.join(e.file_name()));
        if kind.is_dir() {
            let (n, b) = copy_all(&e.path(), &at)?;
            sum = (sum.0 + n, sum.1 + b);
        } else if kind.is_file() {
            sum = (sum.0 + 1, sum.1 + fs::copy(e.path(), &at)?);
        }
    }
    Ok(sum)
}

/// A folder for a new copy in `all`. The names are the time, so they are in its order.
pub fn new_backup(all: &Path) -> std::path::PathBuf {
    let now: u64 = crate::log::stamp(crate::log::millis()).chars().filter(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0);
    let last = fs::read_dir(all).into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.parse::<u64>().ok()).max().unwrap_or(0);
    all.join(now.max(last + 1).to_string())
}

/// Keep only the last few copies.
pub fn drop_old_backups(all: &Path, keep: usize) {
    let mut old: Vec<_> = fs::read_dir(all).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir() && p.file_name().is_some_and(|n| n.to_str().is_some_and(|n| n.parse::<u64>().is_ok()))).collect();
    old.sort();
    let extra = old.len().saturating_sub(keep);
    old.iter().take(extra).for_each(|p| drop(fs::remove_dir_all(p)));
}
