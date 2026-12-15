use crate::Error;
use cap_std::fs::Dir;
use cs_adapter_api::storage::{self, CODEX_LAYOUT};
use std::{fs::File, path::Path};

pub use storage::path_is_absolute;
pub const CONFIG: &str = CODEX_LAYOUT.config;
pub const BACKUP: &str = CODEX_LAYOUT.backup;
pub const MAX_CONFIG: usize = 256 * 1024;
pub const MAX_BACKUP: usize = 2 * 1024 * 1024;

impl From<storage::Error> for Error {
    fn from(error: storage::Error) -> Self {
        match error {
            storage::Error::Home => Self::Home,
            storage::Error::UnsafeFile => Self::UnsafeFile,
            storage::Error::TooLarge => Self::TooLarge,
            storage::Error::InvalidConfig => Self::InvalidConfig,
            storage::Error::Conflict => Self::Conflict,
            storage::Error::Recovery => Self::Recovery,
            storage::Error::Io(error) => Self::Io(error),
        }
    }
}

pub fn open_home(path: &Path, create: bool) -> Result<Option<Dir>, Error> {
    Ok(storage::open_home(path, create)?)
}
pub fn read(dir: &Dir, name: &str, max: usize) -> Result<Option<String>, Error> {
    Ok(storage::read(dir, name, max)?)
}
pub fn lock(dir: &Dir) -> Result<File, Error> {
    Ok(storage::lock(dir, CODEX_LAYOUT)?)
}
pub fn ensure_private_home(dir: &Dir) -> Result<(), Error> {
    Ok(storage::ensure_private_home(dir)?)
}
pub fn check_recovery(dir: &Dir) -> Result<(), Error> {
    Ok(storage::check_recovery(dir, CODEX_LAYOUT)?)
}
pub fn verify(dir: &Dir, name: &str, expected: Option<&str>, max: usize) -> Result<(), Error> {
    Ok(storage::verify(dir, name, expected, max)?)
}
pub fn replace(
    dir: &Dir,
    name: &str,
    expected: Option<&str>,
    contents: Option<&str>,
    max: usize,
) -> Result<(), Error> {
    Ok(storage::replace(
        CODEX_LAYOUT,
        dir,
        name,
        expected,
        contents,
        max,
    )?)
}
