use crate::Error;
use std::{
    env,
    path::{Component, PathBuf},
};

/// Absolute per-user locations. Discovery performs no filesystem access.
#[derive(Debug)]
pub struct AppPaths {
    /// Global TOML configuration file.
    pub config_file: PathBuf,
    /// Application data directory.
    pub data_dir: PathBuf,
}

fn absolute(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && !p.components().any(|c| c == Component::ParentDir))
}

impl AppPaths {
    /// Resolve platform locations without using the current repository.
    pub fn discover() -> Result<Self, Error> {
        let (config, data) = roots()?;
        Ok(Self {
            config_file: config.join("contextsqueeze").join("config.toml"),
            data_dir: data.join("contextsqueeze"),
        })
    }
}

#[cfg(windows)]
fn roots() -> Result<(PathBuf, PathBuf), Error> {
    Ok((
        absolute("APPDATA").ok_or(Error::Environment("expected absolute APPDATA"))?,
        absolute("LOCALAPPDATA").ok_or(Error::Environment("expected absolute LOCALAPPDATA"))?,
    ))
}

#[cfg(target_os = "macos")]
fn roots() -> Result<(PathBuf, PathBuf), Error> {
    let base = absolute("HOME")
        .ok_or(Error::Environment("expected absolute HOME"))?
        .join("Library")
        .join("Application Support");
    Ok((base.clone(), base))
}

#[cfg(target_os = "linux")]
fn roots() -> Result<(PathBuf, PathBuf), Error> {
    let home = absolute("HOME");
    let config = absolute("XDG_CONFIG_HOME")
        .or_else(|| home.as_ref().map(|p| p.join(".config")))
        .ok_or(Error::Environment(
            "expected absolute XDG_CONFIG_HOME or HOME",
        ))?;
    let data = absolute("XDG_DATA_HOME")
        .or_else(|| home.map(|p| p.join(".local").join("share")))
        .ok_or(Error::Environment(
            "expected absolute XDG_DATA_HOME or HOME",
        ))?;
    Ok((config, data))
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn roots() -> Result<(PathBuf, PathBuf), Error> {
    Err(Error::Environment("unsupported operating system"))
}
