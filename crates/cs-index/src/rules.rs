use cap_std::fs::Dir;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use std::{io, path::Path};

pub(crate) fn hard_exclusion(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        ".git"
            | ".hg"
            | ".svn"
            | ".contextsqueeze"
            | "node_modules"
            | "vendor"
            | "target"
            | "build"
            | "dist"
            | "out"
            | ".venv"
            | "venv"
            | "__pycache__"
            | ".gradle"
            | ".next"
            | ".cache"
            | ".env"
            | ".gitignore"
            | ".contextsqueezeignore"
    ) || name.ends_with(".min.js")
        || name.ends_with(".min.css")
        || name.ends_with(".map")
        || name.ends_with(".pyc")
}

pub(crate) fn load(dir: &Dir, base: &Path, total: &mut u64) -> io::Result<Option<Gitignore>> {
    let mut builder = GitignoreBuilder::new(base);
    let mut count = 0;
    for name in [".gitignore", ".contextsqueezeignore"] {
        let meta = match dir.symlink_metadata(name) {
            Ok(m) => m,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        if !meta.is_file() || super::is_link(&meta) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unsafe ignore file",
            ));
        }
        let bytes = super::read_regular(dir, name, 65536)?.ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "ignore file exceeds limit")
        })?;
        *total += bytes.len() as u64;
        if *total > 4 * 1024 * 1024 {
            return Err(io::Error::new(
                io::ErrorKind::QuotaExceeded,
                "ignore input limit",
            ));
        }
        let text = std::str::from_utf8(&bytes).map_err(|_| io::ErrorKind::InvalidData)?;
        for line in text.lines() {
            count += 1;
            if count > 1024 || line.len() > 4096 {
                return Err(io::ErrorKind::InvalidData.into());
            }
            builder
                .add_line(None, line)
                .map_err(|_| io::ErrorKind::InvalidData)?;
        }
    }
    if count == 0 {
        return Ok(None);
    }
    builder
        .build()
        .map(Some)
        .map_err(|_| io::ErrorKind::InvalidData.into())
}
