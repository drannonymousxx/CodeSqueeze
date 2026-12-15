//! Claude Code local-scope MCP integration.
#![forbid(unsafe_code)]

mod project;

use cap_std::fs::Dir;
use cs_adapter_api::{Capabilities, Change, HostAdapter, json_patch, probe, storage};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    env,
    path::{Path, PathBuf},
};

const TOOLS: &[&str] = &["context", "search", "symbol", "project"];
const NAME: &str = "contextsqueeze";
const MAX_CONFIG: usize = 1024 * 1024;
const MAX_BACKUP: usize = 8 * 1024 * 1024;
const MAX_PROJECTS: usize = 128;
const LAYOUT: storage::Layout = storage::Layout {
    config: ".claude.json",
    backup: "contextsqueeze-claude-backup.json",
    config_recovery: "contextsqueeze-claude-config-recovery",
    backup_recovery: "contextsqueeze-claude-backup-recovery",
    lock: "contextsqueeze-claude.lock",
    temp_prefix: ".contextsqueeze-claude",
};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Claude Code is unavailable on PATH")]
    Unavailable,
    #[error("expected a local checkout with a bounded literal path")]
    Root,
    #[error("Claude local scope requires a normal Git checkout or a non-Git directory")]
    UnsupportedProject,
    #[error("Claude MCP configuration is invalid or contains duplicate keys")]
    InvalidConfig,
    #[error("the Claude registration is user-owned, was edited, or conflicts with another scope")]
    Conflict,
    #[error("the managed Claude backup is invalid or exceeds the project limit")]
    Backup,
    #[error("no matching restorable Claude backup is available for this project")]
    NoBackup,
    #[error("the ContextSqueeze executable is unavailable")]
    Executable,
    #[error("ContextSqueeze MCP failed to initialize, list tools or answer the project request")]
    Mcp,
    #[error(transparent)]
    Storage(#[from] storage::Error),
}

impl From<json_patch::Error> for Error {
    fn from(_: json_patch::Error) -> Self {
        Self::InvalidConfig
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    NotConfigured,
    Configured,
    Healthy,
    MissingExecutable,
    StaleExecutable,
    InvalidRoot,
    Conflict,
    InvalidConfig,
    InvalidBackup,
    Unreadable,
    RecoveryRequired,
    McpFailed,
}

pub struct Detection {
    pub available: bool,
    pub home: PathBuf,
    pub state: State,
}

#[derive(Debug, PartialEq, Eq, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    #[serde(rename = "type")]
    transport: String,
    command: String,
    args: [String; 3],
}

impl Entry {
    fn from_raw(raw: &str) -> Result<Self, Error> {
        json_patch::unique_object(raw).map_err(|_| Error::Conflict)?;
        serde_json::from_str(raw).map_err(|_| Error::Conflict)
    }

    fn root(&self) -> &str {
        &self.args[2]
    }

    fn valid(&self) -> bool {
        self.transport == "stdio"
            && self.args[0] == "mcp"
            && self.args[1] == "--root"
            && project::host_path(Path::new(&self.command)).is_ok()
            && project::host_path(Path::new(self.root())).is_ok()
    }

    fn verify(&self) -> Result<(), Error> {
        if !self.valid() {
            return Err(Error::Conflict);
        }
        probe::verify(
            &self.command,
            self.root(),
            "contextsqueeze-claude-adapter",
            TOOLS,
        )
        .map_err(|_| Error::Mcp)
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ownership {
    before: Option<Entry>,
    after: Option<Entry>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    format: String,
    projects: BTreeMap<String, Ownership>,
    latest: Option<Backup>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Backup {
    project: String,
    source: Option<String>,
    before: Option<Entry>,
    after: Option<Entry>,
    restorable: bool,
}

impl Journal {
    fn read(raw: Option<&str>) -> Result<Self, Error> {
        const FORMAT: &str = "contextsqueeze-claude-v1";
        let Some(text) = raw else {
            return Ok(Self {
                format: FORMAT.into(),
                projects: BTreeMap::new(),
                latest: None,
            });
        };
        let journal: Self = serde_json::from_str(text).map_err(|_| Error::Backup)?;
        if journal.format != FORMAT
            || journal.projects.len() > MAX_PROJECTS
            || journal
                .latest
                .as_ref()
                .and_then(|b| b.source.as_ref())
                .is_some_and(|s| s.len() > MAX_CONFIG)
            || journal.projects.iter().any(|(key, entry)| {
                key.len() > 4096
                    || [&entry.before, &entry.after]
                        .into_iter()
                        .flatten()
                        .any(|e| !e.valid())
            })
            || journal.latest.as_ref().is_some_and(|b| {
                b.project.len() > 4096
                    || [&b.before, &b.after]
                        .into_iter()
                        .flatten()
                        .any(|e| !e.valid())
            })
        {
            return Err(Error::Backup);
        }
        Ok(journal)
    }
}

struct Snapshot {
    config: Option<String>,
    backup: Option<String>,
    journal: Journal,
}

impl Snapshot {
    fn read(dir: Option<&Dir>) -> Result<Self, Error> {
        if let Some(dir) = dir {
            storage::check_recovery(dir, &LAYOUT)?;
        }
        let read = |name, limit| {
            dir.map(|dir| storage::read(dir, name, limit))
                .transpose()
                .map(Option::flatten)
        };
        let config = read(LAYOUT.config, MAX_CONFIG)?;
        let backup = read(LAYOUT.backup, MAX_BACKUP)?;
        let journal = Journal::read(backup.as_deref())?;
        Ok(Self {
            config,
            backup,
            journal,
        })
    }

    fn text(&self) -> &str {
        self.config.as_deref().unwrap_or("{}")
    }

    fn entry(&self, key: &str) -> Result<Option<Entry>, Error> {
        let current = json_patch::lookup(self.text(), &keys(key))?
            .map(Entry::from_raw)
            .transpose()?;
        if let Some(entry) = current.as_ref() {
            let owned = self.journal.projects.get(key).is_some_and(|ownership| {
                ownership.after.as_ref() == Some(entry)
                    || (ownership.before.as_ref() == Some(entry)
                        && self.journal.latest.as_ref().is_some_and(|latest| {
                            latest.project == key && latest.source == self.config
                        }))
            });
            if !owned || !entry.valid() {
                return Err(Error::Conflict);
            }
        }
        Ok(current)
    }

    fn lower_scope_conflict(&self, project: &Path) -> Result<bool, Error> {
        if json_patch::lookup(self.text(), &["mcpServers", NAME])?.is_some() {
            return Ok(true);
        }
        let dir = storage::open_home(project, false)?.ok_or(Error::Root)?;
        let shared = storage::read(&dir, ".mcp.json", MAX_CONFIG)?;
        shared
            .as_deref()
            .map(|text| json_patch::lookup(text, &["mcpServers", NAME]))
            .transpose()
            .map(|entry| entry.flatten().is_some())
            .map_err(Error::from)
    }

    fn change(&self, key: &str, target: Option<&Entry>) -> Result<String, Error> {
        let encoded = target
            .map(serde_json::to_string)
            .transpose()
            .map_err(|_| Error::InvalidConfig)?;
        let config = json_patch::edit(self.text(), &keys(key), encoded.as_deref())?;
        let observed = json_patch::lookup(&config, &keys(key))?
            .map(Entry::from_raw)
            .transpose()?;
        if observed.as_ref() != target {
            return Err(Error::InvalidConfig);
        }
        if config.len() > MAX_CONFIG {
            return Err(storage::Error::TooLarge.into());
        }
        Ok(config)
    }
}

fn keys(key: &str) -> [&str; 4] {
    ["projects", key, "mcpServers", NAME]
}

pub struct Claude {
    home: PathBuf,
    root: PathBuf,
    executable: String,
    available: bool,
}

impl Claude {
    pub fn discover(root: PathBuf) -> Result<Self, Error> {
        let executable = env::current_exe()
            .and_then(|path| path.canonicalize())
            .map_err(|_| Error::Executable)?;
        Ok(Self {
            home: project::config_home()?,
            root,
            executable: project::host_path(&executable).map_err(|_| Error::Executable)?,
            available: project::available(),
        })
    }

    fn snapshot(&self) -> Result<Snapshot, Error> {
        Snapshot::read(storage::open_home(&self.home, false)?.as_ref())
    }

    fn desired(&self, root: &Path) -> Result<Entry, Error> {
        Ok(Entry {
            transport: "stdio".into(),
            command: self.executable.clone(),
            args: [
                "mcp".into(),
                "--root".into(),
                project::host_path(&project::canonical_root(root)?)?,
            ],
        })
    }

    fn plan(&self, root: &Path) -> Result<(String, Snapshot, Option<Entry>, Entry), Error> {
        if !self.available {
            return Err(Error::Unavailable);
        }
        let (project, key) = project::scope(root)?;
        let current = self.snapshot()?;
        let old = current.entry(&key)?;
        if old.is_none() && current.lower_scope_conflict(&project)? {
            return Err(Error::Conflict);
        }
        let entry = self.desired(root)?;
        current.change(&key, Some(&entry))?;
        Ok((key, current, old, entry))
    }

    fn inspect(&self, verify: bool) -> Detection {
        let result = (|| {
            let (project, key) = project::scope(&self.root)?;
            let current = self.snapshot()?;
            let Some(entry) = current.entry(&key)? else {
                return if current.lower_scope_conflict(&project)? {
                    Err(Error::Conflict)
                } else {
                    Ok(State::NotConfigured)
                };
            };
            if !Path::new(&entry.command).is_file() {
                return Ok(State::MissingExecutable);
            }
            if entry.command != self.executable {
                return Ok(State::StaleExecutable);
            }
            if project::scope(Path::new(entry.root()))
                .ok()
                .map(|(_, key)| key)
                .as_ref()
                != Some(&key)
                || project::canonical_root(Path::new(entry.root()))
                    .ok()
                    .and_then(|p| project::host_path(&p).ok())
                    .as_deref()
                    != Some(entry.root())
            {
                return Ok(State::InvalidRoot);
            }
            if !verify {
                return Ok(State::Configured);
            }
            entry.verify()?;
            Ok(State::Healthy)
        })();
        let state = match result {
            Ok(state) => state,
            Err(Error::Root | Error::UnsupportedProject) => State::InvalidRoot,
            Err(Error::InvalidConfig | Error::Storage(storage::Error::InvalidConfig)) => {
                State::InvalidConfig
            }
            Err(Error::Conflict) => State::Conflict,
            Err(Error::Backup) => State::InvalidBackup,
            Err(Error::Mcp) => State::McpFailed,
            Err(Error::Storage(storage::Error::Recovery)) => State::RecoveryRequired,
            Err(_) => State::Unreadable,
        };
        Detection {
            available: self.available,
            home: self.home.clone(),
            state,
        }
    }

    fn mutate(
        &self,
        key: &str,
        mut current: Snapshot,
        before: Option<Entry>,
        after: Option<Entry>,
        restorable: bool,
    ) -> Result<Change, Error> {
        if before == after {
            return Ok(Change::Unchanged);
        }
        let candidate = current.change(key, after.as_ref())?;
        let dir = storage::open_home(&self.home, true)?.ok_or(Error::Root)?;
        storage::ensure_private_home(&dir)?;
        let _lock = storage::lock(&dir, &LAYOUT)?;
        storage::verify(&dir, LAYOUT.config, current.config.as_deref(), MAX_CONFIG)?;
        storage::verify(&dir, LAYOUT.backup, current.backup.as_deref(), MAX_BACKUP)?;
        // An interrupted uninstall may leave either side. Keep the latest pair
        // for recovery, and prune inactive records once their absence is observed.
        let inactive: Vec<_> = current
            .journal
            .projects
            .iter()
            .filter(|(project, owned)| owned.after.is_none() && **project != key)
            .filter_map(|(project, _)| {
                matches!(json_patch::lookup(current.text(), &keys(project)), Ok(None))
                    .then_some(project.clone())
            })
            .collect();
        for project in inactive {
            current.journal.projects.remove(&project);
        }
        if !current.journal.projects.contains_key(key)
            && current.journal.projects.len() >= MAX_PROJECTS
        {
            return Err(Error::Backup);
        }
        current.journal.projects.insert(
            key.to_owned(),
            Ownership {
                before: before.clone(),
                after: after.clone(),
            },
        );
        current.journal.latest = Some(Backup {
            project: key.to_owned(),
            source: current.config.clone(),
            before,
            after,
            restorable,
        });
        let backup = serde_json::to_string(&current.journal).map_err(|_| Error::Backup)?;
        storage::replace(
            &LAYOUT,
            &dir,
            LAYOUT.backup,
            current.backup.as_deref(),
            Some(&backup),
            MAX_BACKUP,
        )?;
        storage::replace(
            &LAYOUT,
            &dir,
            LAYOUT.config,
            current.config.as_deref(),
            Some(&candidate),
            MAX_CONFIG,
        )?;
        storage::verify(&dir, LAYOUT.config, Some(&candidate), MAX_CONFIG)?;
        Ok(Change::Updated)
    }
}

impl HostAdapter for Claude {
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
        let (_, _, old, entry) = self.plan(root)?;
        Ok(if old.as_ref() == Some(&entry) {
            Change::Unchanged
        } else {
            Change::Updated
        })
    }

    fn install(&self, root: &Path) -> Result<Change, Error> {
        let (key, current, old, entry) = self.plan(root)?;
        entry.verify()?;
        if old.as_ref() == Some(&entry) {
            let now = self.snapshot()?;
            if now.config != current.config || now.backup != current.backup {
                return Err(Error::Conflict);
            }
            return Ok(Change::Unchanged);
        }
        self.mutate(&key, current, old, Some(entry), true)
    }

    fn uninstall(&self) -> Result<Change, Error> {
        let (_, key) = project::scope(&self.root)?;
        let current = self.snapshot()?;
        let Some(entry) = current.entry(&key)? else {
            return Ok(Change::Unchanged);
        };
        self.mutate(&key, current, Some(entry), None, true)
    }

    fn config_backup(&self) -> Result<bool, Error> {
        let (_, key) = project::scope(&self.root)?;
        Ok(self
            .snapshot()?
            .journal
            .latest
            .is_some_and(|b| b.restorable && b.project == key))
    }

    fn restore(&self) -> Result<Change, Error> {
        let (project, key) = project::scope(&self.root)?;
        let current = self.snapshot()?;
        let backup = current
            .journal
            .latest
            .as_ref()
            .filter(|b| b.restorable && b.project == key)
            .ok_or(Error::NoBackup)?;
        let observed = current.entry(&key)?;
        if observed == backup.before {
            return Ok(Change::Unchanged);
        }
        if observed != backup.after
            || (observed.is_none() && current.lower_scope_conflict(&project)?)
        {
            return Err(Error::Conflict);
        }
        let target = backup.before.clone();
        self.mutate(&key, current, observed, target, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_concurrent_claude_edit_aborts_before_journaling() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let adapter = Claude {
            root: home.clone(),
            home: home.clone(),
            executable: project::host_path(&env::current_exe().unwrap()).unwrap(),
            available: true,
        };
        let config = home.join(LAYOUT.config);
        fs::write(&config, r#"{"theme":"dark"}"#).unwrap();
        let original = adapter.snapshot().unwrap();
        fs::write(&config, r#"{"theme":"light"}"#).unwrap();
        let entry = adapter.desired(&home).unwrap();
        let key = project::host_path(&home).unwrap();
        assert!(matches!(
            adapter.mutate(&key, original, None, Some(entry), true),
            Err(Error::Storage(storage::Error::Conflict))
        ));
        assert_eq!(fs::read_to_string(config).unwrap(), r#"{"theme":"light"}"#);
        assert!(!home.join(LAYOUT.backup).exists());
    }
}
