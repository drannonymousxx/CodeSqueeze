//! Read-only user configuration and platform path discovery.
#![forbid(unsafe_code)]

mod paths;
pub use paths::AppPaths;

use std::{
    fmt, fs,
    io::{self, Read},
    path::Path,
};

/// The origin of the validated version-one settings.
#[derive(Debug, PartialEq, Eq)]
pub enum ConfigSource {
    /// No user config exists.
    Defaults,
    /// A compatible user config was read.
    File,
}

/// Diagnostic categories safe to render without exposing user input.
#[derive(Debug)]
pub enum Error {
    /// A required platform location could not be resolved.
    Environment(&'static str),
    /// The configuration did not satisfy the schema.
    Invalid(&'static str),
    /// A filesystem operation failed.
    Filesystem(&'static str, io::ErrorKind),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Environment(message) => write!(f, "environment: {message}"),
            Self::Invalid(message) => write!(f, "configuration: {message}"),
            Self::Filesystem(action, kind) => write!(f, "{action}: {kind}"),
        }
    }
}

impl std::error::Error for Error {}

const MAX_BYTES: u64 = 16 * 1024;

/// Load optional global settings. Only a missing file selects built-in defaults.
pub fn load(path: &Path) -> Result<ConfigSource, Error> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(ConfigSource::Defaults),
        Err(e) => return Err(Error::Filesystem("inspect config file", e.kind())),
    };
    if !metadata.is_file() {
        return Err(Error::Invalid("expected a regular config file"));
    }
    let file = fs::File::open(path).map_err(|e| Error::Filesystem("open config file", e.kind()))?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| Error::Filesystem("read config file", e.kind()))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(Error::Invalid("config exceeds 16 KiB"));
    }
    let source = std::str::from_utf8(&bytes).map_err(|_| Error::Invalid("expected UTF-8"))?;
    let fields: toml::Table = source.parse().map_err(|_| Error::Invalid("invalid TOML"))?;
    match fields
        .get("schema_version")
        .and_then(toml::Value::as_integer)
    {
        Some(1) if fields.len() == 1 => Ok(ConfigSource::File),
        Some(1) => Err(Error::Invalid("unknown setting for schema version 1")),
        Some(_) => Err(Error::Invalid("unsupported schema version")),
        None => Err(Error::Invalid("expected integer schema_version")),
    }
}
