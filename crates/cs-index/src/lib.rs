//! Streaming, capability-relative repository scanning.
#![forbid(unsafe_code)]
mod rules;
use cap_fs_ext::{DirExt, FollowSymlinks, OpenOptionsFollowExt};
use cap_std::fs::{Dir, Metadata, OpenOptions};
use ignore::gitignore::Gitignore;
use std::sync::atomic::{AtomicBool, Ordering};
use std::{
    io::{self, Read},
    path::{Component, Path},
};

/// Observable work done by a successful scan (counts are local).
#[derive(Default, Debug)]
pub struct Stats {
    /// Directory entries visited, including excluded entries.
    pub visited: usize,
    /// Eligible UTF-8 files supplied to the index.
    pub files: usize,
    /// Bytes read from candidates, including binary files.
    pub bytes: u64,
    /// Aggregate size of ignore inputs, limited independently of source files.
    pub ignore_bytes: u64,
}

fn is_link(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use cap_std::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

fn read_regular(dir: &Dir, name: &str, max: u64) -> io::Result<Option<Vec<u8>>> {
    let mut options = OpenOptions::new();
    options.read(true).follow(FollowSymlinks::No);
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    let file = dir.open_with(name, &options)?;
    let meta = file.metadata()?;
    if !meta.is_file() || is_link(&meta) || meta.len() > max {
        return Ok(None);
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(max + 1).read_to_end(&mut bytes)?;
    Ok((bytes.len() as u64 <= max).then_some(bytes))
}

fn open_root(root: &Path) -> io::Result<Dir> {
    let anchor = root
        .ancestors()
        .last()
        .filter(|p| p.is_absolute())
        .ok_or(io::ErrorKind::InvalidInput)
        .map_err(io::Error::from)?;
    let mut dir = Dir::open_ambient_dir(anchor, cap_std::ambient_authority())?;
    for component in root
        .strip_prefix(anchor)
        .map_err(|_| io::ErrorKind::InvalidInput)
        .map_err(io::Error::from)?
        .components()
    {
        let Component::Normal(name) = component else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        dir = dir.open_dir_nofollow(name)?;
    }
    Ok(dir)
}

/// Read indexed project keys using the same no-follow boundary as the scanner.
pub struct Sources(Dir);

impl Sources {
    /// Open a canonical checkout root without following links in the route.
    pub fn open(root: &Path) -> io::Result<Self> {
        open_root(root).map(Self)
    }

    /// Read at most one MiB from a regular file beneath the checkout.
    pub fn read(&self, key: &str) -> io::Result<Option<Vec<u8>>> {
        self.read_key(key, None)
    }

    /// Recheck current ignore rules for a previously selected source without scanning siblings.
    pub fn read_visible(&self, root: &Path, key: &str) -> io::Result<Option<Vec<u8>>> {
        self.read_key(key, Some(root))
    }

    fn read_key(&self, key: &str, root: Option<&Path>) -> io::Result<Option<Vec<u8>>> {
        let mut parts = key.split('/').peekable();
        let mut parent = None;
        let mut path = root.map(Path::to_path_buf);
        let mut ignores = Vec::new();
        let mut ignore_bytes = 0;
        if key.len() > 4096 || parts.clone().count() > 65 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        while let Some(name) = parts.next() {
            if !matches!(Path::new(name).components().next(), Some(Component::Normal(n)) if n == name)
                || (cfg!(windows) && name.contains(':'))
                || rules::hard_exclusion(name)
            {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            let dir = parent.as_ref().unwrap_or(&self.0);
            if let Some(path) = path.as_mut() {
                ignores.extend(rules::load(dir, path, &mut ignore_bytes)?);
                path.push(name);
                if ignored(&ignores, path, parts.peek().is_some()) {
                    return Ok(None);
                }
            }
            if parts.peek().is_none() {
                // Reject reparse points before opening, as in the scanner.
                let meta = dir.symlink_metadata(name)?;
                if !meta.is_file() || is_link(&meta) {
                    return Ok(None);
                }
                return read_regular(dir, name, 1024 * 1024);
            }
            parent = Some(dir.open_dir_nofollow(name)?);
        }
        Ok(None)
    }
}

fn ignored(rules: &[Gitignore], path: &Path, directory: bool) -> bool {
    rules
        .iter()
        .rev()
        .map(|rule| rule.matched(path, directory))
        .find(|rule| !rule.is_none())
        .is_some_and(|rule| rule.is_ignore())
}

/// Scan a canonical checkout root. Errors and cancellation abort the caller's transaction.
pub fn scan<E: From<io::Error>>(
    root: &Path,
    cancelled: &AtomicBool,
    mut visit: impl FnMut(&str, &str, &[u8; 32]) -> Result<(), E>,
) -> Result<Stats, E> {
    let dir = open_root(root)?;
    let mut stats = Stats::default();
    walk(
        &dir,
        root,
        Path::new(""),
        &mut Vec::new(),
        &mut stats,
        cancelled,
        &mut visit,
    )?;
    Ok(stats)
}

fn walk<E: From<io::Error>>(
    dir: &Dir,
    root: &Path,
    relative: &Path,
    rules: &mut Vec<Gitignore>,
    stats: &mut Stats,
    cancelled: &AtomicBool,
    visit: &mut impl FnMut(&str, &str, &[u8; 32]) -> Result<(), E>,
) -> Result<(), E> {
    if cancelled.load(Ordering::Relaxed) {
        return Err(io::Error::from(io::ErrorKind::Interrupted).into());
    }
    if relative.components().count() > 64 {
        return Err(io::Error::new(io::ErrorKind::QuotaExceeded, "scan depth limit").into());
    }
    let local = rules::load(dir, &root.join(relative), &mut stats.ignore_bytes)?;
    let previous = rules.len();
    rules.extend(local);
    for entry in dir.entries()? {
        if cancelled.load(Ordering::Relaxed) {
            return Err(io::Error::from(io::ErrorKind::Interrupted).into());
        }
        stats.visited += 1;
        if stats.visited > 250_000 {
            return Err(io::Error::new(io::ErrorKind::QuotaExceeded, "scan entry limit").into());
        }
        let entry = entry?;
        let os_name = entry.file_name();
        let Some(name) = os_name.to_str() else {
            continue;
        };
        if rules::hard_exclusion(name) {
            continue;
        }
        let meta = dir.symlink_metadata(name)?;
        if is_link(&meta) {
            continue;
        }
        let rel = relative.join(name);
        if rel.as_os_str().len() > 4096 {
            return Err(io::Error::new(io::ErrorKind::QuotaExceeded, "relative path limit").into());
        }
        let full = root.join(&rel);
        if ignored(rules, &full, meta.is_dir()) {
            continue;
        }
        if meta.is_dir() {
            walk(
                &dir.open_dir_nofollow(name)?,
                root,
                &rel,
                rules,
                stats,
                cancelled,
                visit,
            )?;
        } else if meta.is_file() && meta.len() <= 1024 * 1024 {
            let Some(bytes) = read_regular(dir, name, 1024 * 1024)? else {
                continue;
            };
            stats.bytes += bytes.len() as u64;
            if stats.bytes > 512 * 1024 * 1024 {
                return Err(io::Error::new(io::ErrorKind::QuotaExceeded, "scan byte limit").into());
            }
            if bytes.contains(&0) {
                continue;
            }
            let Ok(text) = std::str::from_utf8(&bytes) else {
                continue;
            };
            let key = rel
                .iter()
                .map(|s| s.to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            visit(&key, text, blake3::hash(&bytes).as_bytes())?;
            stats.files += 1;
        }
    }
    rules.truncate(previous);
    Ok(())
}
