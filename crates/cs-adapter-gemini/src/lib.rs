//! Registers ContextSqueeze in the Gemini CLI user settings.
#![forbid(unsafe_code)]

mod settings;
use cs_adapter_api::{Capabilities, Change, HostAdapter, json_patch, probe, storage};
use settings::{BACKUP_LIMIT, Backup, Entry, LAYOUT, LIMIT};
use std::{
    env,
    path::{Path, PathBuf},
};

const TOOLS: &[&str] = &["context", "search", "symbol", "project"];

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Gemini CLI is unavailable on PATH")]
    Unavailable,
    #[error("expected an existing checkout with an absolute, literal UTF-8 path")]
    Root,
    #[error("expected an absolute GEMINI_CLI_HOME or a local user home")]
    Home,
    #[error("the ContextSqueeze executable is unavailable or its path is unsupported")]
    Executable,
    #[error("Gemini settings are invalid or contain duplicate object keys")]
    InvalidConfig,
    #[error("the Gemini registration is user-owned or was edited")]
    Conflict,
    #[error("the Gemini user MCP policy blocks contextsqueeze")]
    Policy,
    #[error("the Gemini backup is invalid or unrecognized")]
    Backup,
    #[error("no restorable Gemini backup is available")]
    NoBackup,
    #[error("ContextSqueeze MCP did not initialize, list tools and answer a project request")]
    Mcp,
    #[error(transparent)]
    Storage(#[from] storage::Error),
}

impl From<json_patch::Error> for Error {
    fn from(_: json_patch::Error) -> Self {
        Self::InvalidConfig
    }
}

pub struct Detection {
    pub available: bool,
    pub home: PathBuf,
    pub label: &'static str,
    pub repair: bool,
}

pub struct Gemini {
    home: PathBuf,
    executable: String,
    available: bool,
}

pub(crate) fn literal_path(path: &Path) -> Result<String, Error> {
    if !storage::path_is_absolute(path) {
        return Err(Error::Root);
    }
    let text = path
        .to_str()
        .filter(|text| {
            text.len() <= 4096 && !text.contains('$') && !text.chars().any(char::is_control)
        })
        .ok_or(Error::Root)?;
    #[cfg(windows)]
    let text = text.strip_prefix(r"\\?\").unwrap_or(text);
    Ok(text.to_owned())
}

fn host_available() -> bool {
    #[cfg(windows)]
    const NAMES: &[&str] = &["gemini.exe", "gemini.cmd"];
    #[cfg(not(windows))]
    const NAMES: &[&str] = &["gemini"];

    env::var_os("PATH")
        .iter()
        .flat_map(env::split_paths)
        .take(128)
        .filter(|path| storage::path_is_absolute(path))
        .any(|path| {
            NAMES.iter().any(|name| {
                path.join(name).metadata().is_ok_and(|meta| {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        meta.is_file() && meta.permissions().mode() & 0o111 != 0
                    }
                    #[cfg(not(unix))]
                    meta.is_file()
                })
            })
        })
}

struct Snapshot {
    config: Option<String>,
    journal: Option<String>,
    backup: Option<Backup>,
    entry: Option<Entry>,
}

impl Snapshot {
    fn read(home: &Path) -> Result<Self, Error> {
        let dir = storage::open_home(home, false)?;
        if let Some(dir) = &dir {
            storage::check_recovery(dir, &LAYOUT)?;
        }
        let read = |name, limit| {
            dir.as_ref()
                .map(|dir| storage::read(dir, name, limit))
                .transpose()
                .map(Option::flatten)
        };
        let config = read(LAYOUT.config, LIMIT)?;
        let journal = read(LAYOUT.backup, BACKUP_LIMIT)?;
        let backup = journal.as_deref().map(Backup::decode).transpose()?;
        let entry = settings::entry(config.as_deref().unwrap_or("{}"))?;
        if let Some(entry) = &entry
            && !backup
                .as_ref()
                .is_some_and(|b| b.owns(config.as_deref(), entry))
        {
            return Err(Error::Conflict);
        }
        Ok(Self {
            config,
            journal,
            backup,
            entry,
        })
    }

    fn text(&self) -> &str {
        self.config.as_deref().unwrap_or("{}")
    }
}

impl Gemini {
    /// Resolve the documented profile home and check bounded PATH entries.
    pub fn discover() -> Result<Self, Error> {
        let base = env::var_os("GEMINI_CLI_HOME")
            .map(PathBuf::from)
            .or_else(env::home_dir)
            .filter(|p| storage::path_is_absolute(p))
            .ok_or(Error::Home)?;
        let executable = env::current_exe()
            .and_then(|p| p.canonicalize())
            .map_err(|_| Error::Executable)?;
        Ok(Self {
            home: base.join(".gemini"),
            executable: literal_path(&executable).map_err(|_| Error::Executable)?,
            available: host_available(),
        })
    }

    fn prepare(&self, root: &Path) -> Result<(Snapshot, Entry), Error> {
        if !self.available {
            return Err(Error::Unavailable);
        }
        let path = root.canonicalize().map_err(|_| Error::Root)?;
        if !path.is_dir() {
            return Err(Error::Root);
        }
        let root = literal_path(&path)?;
        let current = Snapshot::read(&self.home)?;
        if settings::policy_blocks(current.text())? {
            return Err(Error::Policy);
        }
        let entry = Entry {
            command: self.executable.clone(),
            args: ["mcp".into(), "--root".into(), root],
        };
        settings::patch(current.text(), Some(&entry))?;
        Ok((current, entry))
    }

    fn inspect(&self, verify: bool) -> Detection {
        let check = (|| {
            let current = Snapshot::read(&self.home)?;
            let Some(entry) = &current.entry else {
                return Ok("not-configured");
            };
            if settings::policy_blocks(current.text())? {
                return Err(Error::Policy);
            }
            if !Path::new(&entry.command).is_file() {
                return Ok("missing-executable");
            }
            if entry.command != self.executable {
                return Ok("stale-executable");
            }
            let root = Path::new(&entry.args[2]);
            if root
                .canonicalize()
                .ok()
                .filter(|p| p.is_dir())
                .and_then(|p| literal_path(&p).ok())
                .as_deref()
                != Some(&entry.args[2])
            {
                return Ok("invalid-root");
            }
            if verify {
                self.probe(entry)?;
                Ok("healthy")
            } else {
                Ok("configured")
            }
        })();
        let label = match check {
            Ok(label) => label,
            Err(Error::Policy) => "blocked-by-policy",
            Err(Error::Conflict) => "user-owned-or-edited",
            Err(Error::Backup) => "invalid-backup",
            Err(Error::InvalidConfig | Error::Storage(storage::Error::InvalidConfig)) => {
                "invalid-config"
            }
            Err(Error::Storage(storage::Error::Recovery)) => "recovery-required",
            Err(Error::Mcp) => "mcp-failed",
            Err(_) => "unreadable",
        };
        Detection {
            available: self.available,
            home: self.home.clone(),
            label,
            repair: matches!(
                label,
                "missing-executable" | "stale-executable" | "invalid-root"
            ),
        }
    }

    fn probe(&self, entry: &Entry) -> Result<(), Error> {
        // Only the currently running executable is trusted for this probe.
        probe::verify(
            &self.executable,
            &entry.args[2],
            "contextsqueeze-gemini-adapter",
            TOOLS,
        )
        .map_err(|_| Error::Mcp)
    }

    fn commit(
        &self,
        current: Snapshot,
        after: Option<Entry>,
        candidate: Option<String>,
        restorable: bool,
    ) -> Result<Change, Error> {
        if candidate == current.config {
            return Ok(Change::Unchanged);
        }
        let dir = storage::open_home(&self.home, true)?.ok_or(Error::Home)?;
        storage::ensure_private_home(&dir)?;
        let _lock = storage::lock(&dir, &LAYOUT)?;
        storage::verify(&dir, LAYOUT.config, current.config.as_deref(), LIMIT)?;
        storage::verify(
            &dir,
            LAYOUT.backup,
            current.journal.as_deref(),
            BACKUP_LIMIT,
        )?;
        let backup = Backup::new(
            current.config.clone(),
            current.entry,
            after,
            candidate.as_deref(),
            restorable,
        );
        let serialized = serde_json::to_string(&backup).map_err(|_| Error::Backup)?;
        storage::replace(
            &LAYOUT,
            &dir,
            LAYOUT.backup,
            current.journal.as_deref(),
            Some(&serialized),
            BACKUP_LIMIT,
        )?;
        storage::replace(
            &LAYOUT,
            &dir,
            LAYOUT.config,
            current.config.as_deref(),
            candidate.as_deref(),
            LIMIT,
        )?;
        storage::verify(&dir, LAYOUT.config, candidate.as_deref(), LIMIT)?;
        Ok(Change::Updated)
    }
}

impl HostAdapter for Gemini {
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
        self.inspect(false)
    }
    fn doctor(&self) -> Detection {
        self.inspect(true)
    }

    fn preview(&self, root: &Path) -> Result<Change, Error> {
        let (current, entry) = self.prepare(root)?;
        Ok(if current.entry.as_ref() == Some(&entry) {
            Change::Unchanged
        } else {
            Change::Updated
        })
    }

    fn install(&self, root: &Path) -> Result<Change, Error> {
        let (current, entry) = self.prepare(root)?;
        self.probe(&entry)?;
        if current.entry.as_ref() == Some(&entry) {
            let reread = Snapshot::read(&self.home)?;
            if reread.config != current.config || reread.journal != current.journal {
                return Err(Error::Conflict);
            }
            return Ok(Change::Unchanged);
        }
        let candidate = settings::patch(current.text(), Some(&entry))?;
        self.commit(current, Some(entry), Some(candidate), true)
    }

    fn uninstall(&self) -> Result<Change, Error> {
        let current = Snapshot::read(&self.home)?;
        if current.entry.is_none() {
            return Ok(Change::Unchanged);
        }
        let candidate = settings::patch(current.text(), None)?;
        self.commit(current, None, Some(candidate), true)
    }

    fn config_backup(&self) -> Result<bool, Error> {
        Ok(Snapshot::read(&self.home)?
            .backup
            .is_some_and(|b| b.restorable))
    }

    fn restore(&self) -> Result<Change, Error> {
        let current = Snapshot::read(&self.home)?;
        let backup = current
            .backup
            .as_ref()
            .filter(|b| b.restorable)
            .ok_or(Error::NoBackup)?;
        if current.entry == backup.before {
            return Ok(Change::Unchanged);
        }
        if current.entry != backup.after {
            return Err(Error::Conflict);
        }
        let entry = backup.before.clone();
        let candidate = match backup.exact_restore(current.config.as_deref()) {
            Some(original) => original.map(str::to_owned),
            None => Some(settings::patch(current.text(), entry.as_ref())?),
        };
        self.commit(current, entry, candidate, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn concurrent_edit_rejects_stale_plan_before_backup() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let adapter = Gemini {
            home: home.clone(),
            executable: String::new(),
            available: true,
        };
        let path = home.join(LAYOUT.config);
        fs::write(&path, "{}").unwrap();
        let snapshot = Snapshot::read(&home).unwrap();
        fs::write(&path, r#"{"new":"keep"}"#).unwrap();
        assert!(matches!(
            adapter.commit(snapshot, None, Some(r#"{"new":"replace"}"#.into()), true),
            Err(Error::Storage(storage::Error::Conflict))
        ));
        assert_eq!(fs::read_to_string(path).unwrap(), r#"{"new":"keep"}"#);
        assert!(!home.join(LAYOUT.backup).exists());
    }
}
