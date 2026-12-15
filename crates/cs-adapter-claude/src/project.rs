use crate::Error;
use cs_adapter_api::storage;
use std::{
    env, fs,
    path::{Path, PathBuf},
};

pub fn config_home() -> Result<PathBuf, Error> {
    match env::var_os("CLAUDE_CONFIG_DIR") {
        Some(path) => {
            let path = PathBuf::from(path);
            if storage::path_is_absolute(&path) {
                Ok(path)
            } else {
                Err(Error::Root)
            }
        }
        None => env::home_dir()
            .filter(|path| storage::path_is_absolute(path))
            .ok_or(Error::Root),
    }
}

pub fn available() -> bool {
    #[cfg(windows)]
    const NAMES: &[&str] = &["claude.exe", "claude.cmd"];
    #[cfg(not(windows))]
    const NAMES: &[&str] = &["claude"];
    env::var_os("PATH")
        .iter()
        .flat_map(env::split_paths)
        .take(128)
        .filter(|path| storage::path_is_absolute(path))
        .any(|path| {
            NAMES.iter().any(|name| {
                path.join(name).metadata().is_ok_and(|metadata| {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
                    }
                    #[cfg(not(unix))]
                    metadata.is_file()
                })
            })
        })
}

pub fn host_path(path: &Path) -> Result<String, Error> {
    if !storage::path_is_absolute(path) {
        return Err(Error::Root);
    }
    let text = path
        .to_str()
        .filter(|text| {
            text.len() <= 4096 && !text.contains("${") && !text.chars().any(char::is_control)
        })
        .ok_or(Error::Root)?;
    #[cfg(windows)]
    let text = text
        .strip_prefix(r"\\?\")
        .unwrap_or(text)
        .replace('\\', "/");
    #[cfg(not(windows))]
    let text = text.to_owned();
    Ok(text)
}

pub fn canonical_root(root: &Path) -> Result<PathBuf, Error> {
    let path = root.canonicalize().map_err(|_| Error::Root)?;
    if !path.is_dir() {
        return Err(Error::Root);
    }
    host_path(&path)?;
    Ok(path)
}

/// Claude Code uses its Git project root as the local config key. The adapter
/// restricts this to normal checkouts and explicit non-Git directories.
pub fn scope(root: &Path) -> Result<(PathBuf, String), Error> {
    let root = canonical_root(root)?;
    for directory in root.ancestors().take(128) {
        match fs::symlink_metadata(directory.join(".git")) {
            Ok(m) if m.is_dir() && !m.file_type().is_symlink() => {
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if m.file_attributes() & 0x400 != 0 {
                        return Err(Error::UnsupportedProject);
                    }
                }
                return Ok((directory.to_path_buf(), host_path(directory)?));
            }
            Ok(_) => return Err(Error::UnsupportedProject),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(Error::UnsupportedProject),
        }
    }
    if root.ancestors().count() > 128 {
        return Err(Error::UnsupportedProject);
    }
    let key = host_path(&root)?;
    Ok((root, key))
}
