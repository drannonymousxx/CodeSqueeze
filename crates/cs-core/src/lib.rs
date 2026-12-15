//! Host-independent domain and orchestration for ContextSqueeze.
#![forbid(unsafe_code)]
pub mod git;
pub mod project;
pub mod retrieval;
pub mod sessions;
mod syntax;
pub use cs_storage::Error as IndexError;

pub use cs_config::{AppPaths, ConfigSource, Error, SessionPolicy};
use std::{fs, io};

/// Read-only health observations for the currently implemented components.
#[derive(Debug)]
pub struct Health {
    /// Source of the validated version-one settings.
    pub config: ConfigSource,
    pub sessions: SessionPolicy,
    /// Whether the resolved data directory already exists.
    pub data_exists: bool,
}

/// Validate the optional configuration and inspect the data directory.
pub fn diagnose(paths: &AppPaths) -> Result<Health, Error> {
    let config = cs_config::load(&paths.config_file)?;
    let data_exists = match fs::symlink_metadata(&paths.data_dir) {
        Ok(metadata) if metadata.is_dir() => true,
        Ok(_) => return Err(Error::Invalid("data location must be a directory")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        Err(e) => return Err(Error::Filesystem("inspect data directory", e.kind())),
    };
    Ok(Health {
        config: config.source,
        sessions: config.sessions,
        data_exists,
    })
}
