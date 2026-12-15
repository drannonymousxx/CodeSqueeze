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

/// Retention for explicit session handoffs, independent of index retention.
#[derive(Clone, Copy, Debug)]
pub struct SessionPolicy {
    pub max_age_days: u16,
    pub max_entries: u16,
}

impl Default for SessionPolicy {
    fn default() -> Self {
        Self {
            max_age_days: 14,
            max_entries: 16,
        }
    }
}

pub struct Settings {
    pub source: ConfigSource,
    pub sessions: SessionPolicy,
}

/// Load optional global settings. Only a missing file selects built-in defaults.
pub fn load(path: &Path) -> Result<Settings, Error> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Ok(Settings {
                source: ConfigSource::Defaults,
                sessions: SessionPolicy::default(),
            });
        }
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
        Some(1) => {
            if fields.keys().any(|key| {
                !matches!(
                    key.as_str(),
                    "schema_version" | "session_max_age_days" | "session_max_entries"
                )
            }) {
                return Err(Error::Invalid("unknown setting for schema version 1"));
            }
            let fallback = SessionPolicy::default();
            let bounded = |key: &str, default, max| match fields.get(key) {
                None => Ok(default),
                Some(value) => value
                    .as_integer()
                    .and_then(|n| u16::try_from(n).ok())
                    .filter(|n| (1..=max).contains(n))
                    .ok_or(Error::Invalid(
                        "expected session age in 1..=90 days and entries in 1..=32",
                    )),
            };
            Ok(Settings {
                source: ConfigSource::File,
                sessions: SessionPolicy {
                    max_age_days: bounded("session_max_age_days", fallback.max_age_days, 90)?,
                    max_entries: bounded("session_max_entries", fallback.max_entries, 32)?,
                },
            })
        }
        Some(_) => Err(Error::Invalid("unsupported schema version")),
        None => Err(Error::Invalid("expected integer schema_version")),
    }
}
