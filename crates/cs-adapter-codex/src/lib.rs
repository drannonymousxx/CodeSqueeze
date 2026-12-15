//! Codex user configuration adapter. Repository paths never select the configuration directory.
#![deny(unsafe_code)]
mod config_fs;
mod document;
mod probe;
#[cfg(windows)]
#[allow(unsafe_code)]
mod windows;

use cap_std::fs::Dir;
use config_fs::{BACKUP, CONFIG, MAX_BACKUP, MAX_CONFIG};
use cs_adapter_api::{Capabilities, Change, HostAdapter};
use std::{
    env,
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

const TOOLS: &[&str] = &["context", "search", "symbol", "project"];

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("expected an absolute local Codex home with an existing safe parent")]
    Home,
    #[error("Codex is unavailable on PATH")]
    Unavailable,
    #[error("Codex config is not valid UTF-8 TOML")]
    InvalidConfig,
    #[error("the Codex MCP table cannot be patched safely")]
    ConfigShape,
    #[error("the contextsqueeze entry is user-owned or was edited; review it before retrying")]
    Ownership,
    #[error("the managed Codex entry has an invalid launch configuration")]
    MalformedEntry,
    #[error("expected an existing checkout directory with a bounded UTF-8 path")]
    Root,
    #[error("the ContextSqueeze executable is unavailable or its path is unsupported")]
    Executable,
    #[error("ContextSqueeze MCP did not initialize, list tools, and answer a project request")]
    Mcp,
    #[error("the Codex backup is invalid or belongs to another application")]
    Backup,
    #[error(
        "the config changed or another adapter operation holds the lock; retry after reviewing it"
    )]
    Conflict,
    #[error(
        "an interrupted write or racing editor left a recovery file in Codex home; preserve it before retrying"
    )]
    Recovery,
    #[error("no restorable Codex config backup is available")]
    NoBackup,
    #[error("the config has changed since the backup; restore would discard edits")]
    RestoreConflict,
    #[error("unsafe Codex config, backup, lock, or parent permissions")]
    UnsafeFile,
    #[error("Codex config or backup exceeds the size limit")]
    TooLarge,
    #[error("Codex configuration I/O failed ({})", .0.kind())]
    Io(#[from] io::Error),
}

#[derive(Debug, PartialEq, Eq)]
pub enum State {
    NotConfigured,
    Configured,
    Healthy,
    MissingExecutable,
    StaleExecutable,
    InvalidRoot,
    MalformedEntry,
    UserOwnedOrEdited,
    InvalidConfig,
    Unreadable,
    InvalidBackup,
    RecoveryRequired,
    McpFailed,
}

pub struct Detection {
    pub available: bool,
    pub home: PathBuf,
    pub state: State,
}

#[derive(PartialEq, Eq)]
struct Launch {
    executable: String,
    root: String,
}

struct Snapshot {
    config: Option<String>,
    raw_backup: Option<String>,
    journal: Option<document::Record>,
}

impl Snapshot {
    fn read(dir: Option<&Dir>) -> Result<Self, Error> {
        let config = dir
            .map(|dir| config_fs::read(dir, CONFIG, MAX_CONFIG))
            .transpose()?
            .flatten();
        let raw_backup = dir
            .map(|dir| config_fs::read(dir, BACKUP, MAX_BACKUP))
            .transpose()?
            .flatten();
        let journal = raw_backup
            .as_deref()
            .map(document::Record::decode)
            .transpose()?;
        Ok(Self {
            config,
            raw_backup,
            journal,
        })
    }

    fn text(&self) -> &str {
        self.config.as_deref().unwrap_or_default()
    }

    fn block(&self) -> Result<Option<&str>, Error> {
        document::managed(self.text(), &self.journal)
    }
}

pub struct Codex {
    home: PathBuf,
    executable: PathBuf,
    available: bool,
}

fn discover_home() -> Result<PathBuf, Error> {
    if let Some(path) = env::var_os("CODEX_HOME") {
        let path = PathBuf::from(path);
        if config_fs::path_is_absolute(&path) {
            return Ok(path);
        }
        return Err(Error::Home);
    }
    env::home_dir()
        .filter(|p| config_fs::path_is_absolute(p))
        .map(|p| p.join(".codex"))
        .ok_or(Error::Home)
}

fn codex_on_path(path: Option<&OsStr>) -> bool {
    #[cfg(windows)]
    const NAMES: &[&str] = &["codex.exe", "codex.cmd"];
    #[cfg(not(windows))]
    const NAMES: &[&str] = &["codex"];

    path.into_iter()
        .flat_map(env::split_paths)
        .take(128)
        .filter(|p| config_fs::path_is_absolute(p))
        .any(|dir| {
            NAMES.iter().any(|name| {
                dir.join(name).metadata().is_ok_and(|m| {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        m.is_file() && m.permissions().mode() & 0o111 != 0
                    }
                    #[cfg(not(unix))]
                    m.is_file()
                })
            })
        })
}

fn path_text(path: &Path) -> Option<String> {
    path.to_str()
        .filter(|p| p.len() <= 4096 && !p.chars().any(char::is_control))
        .map(str::to_owned)
}

fn safe_launch_path(path: &Path, directory: bool) -> Result<String, Error> {
    let error = || {
        if directory {
            Error::Root
        } else {
            Error::Executable
        }
    };
    let path = fs::canonicalize(path).map_err(|_| error())?;
    let metadata = path.metadata().map_err(|_| error())?;
    if (directory && !metadata.is_dir()) || (!directory && !metadata.is_file()) {
        return Err(error());
    }
    if !config_fs::path_is_absolute(&path) {
        return Err(error());
    }
    path_text(&path).ok_or_else(error)
}

impl Codex {
    /// Resolve only the documented user configuration directory and bounded PATH entries.
    pub fn discover() -> Result<Self, Error> {
        Ok(Self {
            home: discover_home()?,
            executable: env::current_exe().map_err(|_| Error::Executable)?,
            available: codex_on_path(env::var_os("PATH").as_deref()),
        })
    }

    fn snapshot(&self) -> Result<Snapshot, Error> {
        let dir = config_fs::open_home(&self.home, false)?;
        if let Some(dir) = &dir {
            config_fs::check_recovery(dir)?;
        }
        Snapshot::read(dir.as_ref())
    }

    fn launch(&self, root: &Path) -> Result<Launch, Error> {
        Ok(Launch {
            executable: safe_launch_path(&self.executable, false)?,
            root: safe_launch_path(root, true)?,
        })
    }

    fn inspect(&self, probe: bool) -> State {
        let result = (|| {
            let current = self.snapshot()?;
            let Some(block) = current.block()? else {
                return Ok(State::NotConfigured);
            };
            let launch = document::read_launch(block)?;
            let target = Path::new(&launch.executable);
            if !config_fs::path_is_absolute(target) {
                return Ok(State::MalformedEntry);
            }
            if !target.is_file() {
                return Ok(State::MissingExecutable);
            }
            if safe_launch_path(target, false).ok()
                != Some(safe_launch_path(&self.executable, false)?)
            {
                return Ok(State::StaleExecutable);
            }
            let root = Path::new(&launch.root);
            if !config_fs::path_is_absolute(root)
                || safe_launch_path(root, true).ok().as_deref() != Some(&launch.root)
            {
                return Ok(State::InvalidRoot);
            }
            if !probe {
                return Ok(State::Configured);
            }
            probe::verify(&launch)?;
            Ok(State::Healthy)
        })();
        match result {
            Ok(state) => state,
            Err(Error::InvalidConfig) => State::InvalidConfig,
            Err(Error::ConfigShape | Error::MalformedEntry) => State::MalformedEntry,
            Err(Error::Ownership) => State::UserOwnedOrEdited,
            Err(Error::Backup) => State::InvalidBackup,
            Err(Error::Recovery) => State::RecoveryRequired,
            Err(Error::Mcp) => State::McpFailed,
            Err(Error::Executable) => State::MissingExecutable,
            Err(_) => State::Unreadable,
        }
    }

    fn checked_home(&self, create: bool) -> Result<Option<Dir>, Error> {
        let dir = config_fs::open_home(&self.home, create)?;
        if let Some(dir) = &dir {
            config_fs::ensure_private_home(dir)?;
        }
        Ok(dir)
    }

    fn validate_backup(&self, dir: &Dir, current: &Snapshot) -> Result<(), Error> {
        config_fs::verify(dir, BACKUP, current.raw_backup.as_deref(), MAX_BACKUP)
    }
}

fn commit(
    dir: &Dir,
    current: &Snapshot,
    before_block: Option<&str>,
    after: Option<&str>,
    after_block: Option<&str>,
    restorable: bool,
) -> Result<Change, Error> {
    if current.config.as_deref() == after {
        return Ok(Change::Unchanged);
    }
    let record = document::Record {
        before: current.config.clone(),
        before_block: before_block.map(str::to_owned),
        after_hash: document::digest(after),
        after_block: after_block.map(str::to_owned),
        restorable,
    };
    let encoded = record.encode();
    config_fs::verify(dir, CONFIG, current.config.as_deref(), MAX_CONFIG)?;
    config_fs::replace(
        dir,
        BACKUP,
        current.raw_backup.as_deref(),
        Some(&encoded),
        MAX_BACKUP,
    )?;
    config_fs::replace(dir, CONFIG, current.config.as_deref(), after, MAX_CONFIG)?;
    config_fs::verify(dir, CONFIG, after, MAX_CONFIG)?;
    Ok(Change::Updated)
}

impl HostAdapter for Codex {
    type Detection = Detection;
    type Backup = bool;
    type Error = Error;

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            transport: "stdio",
            tools: TOOLS,
            operations: &[
                "detect",
                "setup",
                "doctor",
                "backup",
                "uninstall",
                "restore",
            ],
        }
    }

    fn detect(&self) -> Detection {
        Detection {
            available: self.available,
            home: self.home.clone(),
            state: self.inspect(false),
        }
    }

    fn doctor(&self) -> Detection {
        Detection {
            available: self.available,
            home: self.home.clone(),
            state: self.inspect(true),
        }
    }

    fn preview(&self, root: &Path) -> Result<Change, Error> {
        if !self.available {
            return Err(Error::Unavailable);
        }
        let launch = self.launch(root)?;
        let current = self.snapshot()?;
        let old = current.block()?;
        let block = document::build(&launch);
        let candidate = document::edit(current.text(), old, Some(&block))?;
        if candidate.len() > MAX_CONFIG {
            return Err(Error::TooLarge);
        }
        Ok(if old == Some(&block) {
            Change::Unchanged
        } else {
            Change::Updated
        })
    }

    fn install(&self, root: &Path) -> Result<Change, Error> {
        if !self.available {
            return Err(Error::Unavailable);
        }
        let launch = self.launch(root)?;
        let block = document::build(&launch);
        let started = self.snapshot()?;
        let old = started.block()?;
        let candidate = document::edit(started.text(), old, Some(&block))?;
        if candidate.len() > MAX_CONFIG {
            return Err(Error::TooLarge);
        }
        probe::verify(&launch)?;
        if old == Some(&block) {
            let current = self.snapshot()?;
            return if current.config == started.config && current.raw_backup == started.raw_backup {
                Ok(Change::Unchanged)
            } else {
                Err(Error::Conflict)
            };
        }
        let dir = self.checked_home(true)?.ok_or(Error::Home)?;
        let _lock = config_fs::lock(&dir)?;
        self.validate_backup(&dir, &started)?;
        commit(&dir, &started, old, Some(&candidate), Some(&block), true)
    }

    fn uninstall(&self) -> Result<Change, Error> {
        let Some(dir) = self.checked_home(false)? else {
            return Ok(Change::Unchanged);
        };
        let initial = Snapshot::read(Some(&dir))?;
        if initial.block()?.is_none() {
            return Ok(Change::Unchanged);
        }
        let _lock = config_fs::lock(&dir)?;
        let current = Snapshot::read(Some(&dir))?;
        let Some(old) = current.block()? else {
            return Ok(Change::Unchanged);
        };
        let candidate = document::edit(current.text(), Some(old), None)?;
        let created = current
            .journal
            .as_ref()
            .is_some_and(|record| record.before.is_none());
        let after = if candidate.is_empty() && created {
            None
        } else {
            Some(candidate.as_str())
        };
        commit(&dir, &current, Some(old), after, None, true)
    }

    fn config_backup(&self) -> Result<bool, Error> {
        Ok(self
            .snapshot()?
            .journal
            .is_some_and(|record| record.restorable))
    }

    fn restore(&self) -> Result<Change, Error> {
        let dir = self.checked_home(false)?.ok_or(Error::NoBackup)?;
        let _lock = config_fs::lock(&dir)?;
        let current = Snapshot::read(Some(&dir))?;
        let record = current
            .journal
            .as_ref()
            .filter(|record| record.restorable)
            .ok_or(Error::NoBackup)?;
        if current.config == record.before {
            return Ok(Change::Unchanged);
        }
        if document::digest(current.config.as_deref()) != record.after_hash {
            return Err(Error::RestoreConflict);
        }
        let before = record.before.as_deref();
        document::parse(before.unwrap_or_default())?;
        commit(
            &dir,
            &current,
            current.block()?,
            before,
            record.before_block.as_deref(),
            false,
        )
    }
}
