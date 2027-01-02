//! Copies of folders, above all of saved games.
use std::{fs, path::Path};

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
