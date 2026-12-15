//! Per-checkout index lifecycle.
use crate::{AppPaths, SessionPolicy};
use cs_storage::{Changes, Error, Result, Store};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

/// Successful scan and committed update counts.
pub use cs_index::Stats;
/// Stable on-disk index format version.
pub use cs_storage::SCHEMA_VERSION;

/// Local index readiness without exposing its file location.
#[derive(Debug, PartialEq, Eq)]
pub enum IndexState {
    Missing,
    Unready,
    Ready,
}

/// Canonical checkout and its isolated, derived database.
pub struct Project {
    pub(crate) root: PathBuf,
    database: PathBuf,
    pub(crate) identity: Vec<u8>,
    pub(crate) retention: SessionPolicy,
}

fn root_bytes(path: &Path) -> Vec<u8> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        path.as_os_str()
            .encode_wide()
            .flat_map(u16::to_le_bytes)
            .collect()
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        path.as_os_str().as_bytes().to_vec()
    }
    #[cfg(not(any(unix, windows)))]
    {
        path.as_os_str().as_encoded_bytes().to_vec()
    }
}

// Resolve through the deepest existing ancestor before creating any app state.
fn resolved_destination(path: &Path) -> io::Result<PathBuf> {
    for ancestor in path.ancestors() {
        match fs::canonicalize(ancestor) {
            Ok(base) => {
                return Ok(base.join(
                    path.strip_prefix(ancestor)
                        .map_err(|_| io::ErrorKind::InvalidInput)?,
                ));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::ErrorKind::NotFound.into())
}

impl Project {
    /// Bind an explicitly selected directory. Discovery alone creates no files.
    pub fn locate(paths: &AppPaths, root: &Path) -> Result<Self> {
        let root = fs::canonicalize(root)?;
        if !root.is_dir() {
            return Err(Error::Invalid("expected a project directory"));
        }
        if !paths.data_dir.is_absolute()
            || paths
                .data_dir
                .components()
                .any(|c| c == std::path::Component::ParentDir)
        {
            return Err(Error::Invalid(
                "expected an absolute application data path without parent components",
            ));
        }
        let data = resolved_destination(&paths.data_dir)?;
        if data.starts_with(&root) || root.starts_with(&data) {
            return Err(Error::Invalid(
                "project and application data directories must be separate",
            ));
        }
        let identity = root_bytes(&root);
        let name = format!("{}.sqlite", blake3::hash(&identity).to_hex());
        Ok(Self {
            root,
            database: data.join(name),
            identity,
            retention: SessionPolicy::default(),
        })
    }

    /// Apply validated local handoff retention.
    pub fn with_session_policy(mut self, retention: SessionPolicy) -> Self {
        self.retention = retention;
        self
    }

    pub(crate) fn has_database(&self) -> io::Result<bool> {
        self.database.try_exists()
    }

    pub(crate) fn store(&self, create: bool, write: bool) -> Result<Store> {
        let parent = self
            .database
            .parent()
            .ok_or(Error::Invalid("invalid data location"))?;
        if resolved_destination(parent)? != parent {
            return Err(Error::Invalid("application data location changed"));
        }
        if create {
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            builder.recursive(true).create(parent)?;
        } else if !self.database.try_exists()? {
            return Err(Error::Invalid(
                "project has no index; run contextsqueeze index first",
            ));
        }
        Store::open(&self.database, &self.identity, create, write)
    }

    /// Reconcile the current scan with the last committed snapshot.
    pub fn index(&self) -> Result<(Stats, Changes)> {
        self.index_with_cancel(&std::sync::atomic::AtomicBool::new(false))
    }

    /// Abort between entries when cancellation is requested, preserving the committed snapshot.
    pub fn index_with_cancel(
        &self,
        cancelled: &std::sync::atomic::AtomicBool,
    ) -> Result<(Stats, Changes)> {
        let (stats, changes, _) = self.index_observing(cancelled, None)?;
        Ok((stats, changes))
    }

    pub(crate) fn index_observing(
        &self,
        cancelled: &AtomicBool,
        observe: Option<Arc<AtomicBool>>,
    ) -> Result<(Stats, Changes, Store)> {
        active(cancelled)?;
        let mut store = self.store(true, true)?;
        if let Some(observe) = observe {
            store.observe_cancellation(observe)?;
        }
        let (stats, changes) = store.refresh(|snapshot| {
            let stats = cs_index::scan(&self.root, cancelled, |path, text, hash| {
                snapshot.record_source(path, text, hash, || {
                    let analysis = crate::syntax::parse(path, text, cancelled);
                    if cancelled.load(std::sync::atomic::Ordering::Relaxed) {
                        return Err(io::Error::from(io::ErrorKind::Interrupted).into());
                    }
                    Ok(analysis)
                })
            })?;
            active(cancelled)?;
            Ok(stats)
        })?;
        Ok((stats, changes, store))
    }
    /// Inspect syntax and outgoing dependency edges in a single committed snapshot.
    pub fn structure(&self, path: &str) -> Result<cs_storage::Structure> {
        self.store(false, false)?
            .structure(path, cs_graph::candidates)
    }
    /// Find indexed paths containing a literal phrase.
    pub fn search(&self, phrase: &str) -> Result<Vec<String>> {
        self.store(false, false)?.search(phrase)
    }

    /// Search the committed snapshot with cancellation during SQLite work.
    pub fn search_cancellable(&self, phrase: &str, cancel: Arc<AtomicBool>) -> Result<Vec<String>> {
        active(&cancel)?;
        let mut store = self.store(false, false)?;
        store.observe_cancellation(cancel)?;
        store.search(phrase)
    }

    /// Read a bounded page of syntax facts from the committed snapshot.
    pub fn symbols_cancellable(
        &self,
        path: &str,
        limit: u16,
        cancel: Arc<AtomicBool>,
    ) -> Result<(cs_storage::Structure, bool)> {
        active(&cancel)?;
        let mut store = self.store(false, false)?;
        store.observe_cancellation(cancel)?;
        store.structure_limited(path, cs_graph::candidates, limit)
    }

    /// Read index readiness with no filesystem changes.
    pub fn index_state(&self) -> Result<IndexState> {
        if !self.database.try_exists()? {
            return Ok(IndexState::Missing);
        }
        Ok(if self.store(false, false)?.ready()? {
            IndexState::Ready
        } else {
            IndexState::Unready
        })
    }

    /// Read checkout HEAD without a full Git snapshot.
    pub fn checkout_head(
        &self,
    ) -> std::result::Result<Option<cs_git::CheckoutHead>, cs_git::Error> {
        cs_git::checkout_head(&self.root)
    }
    /// Remove this checkout's indexed rows while retaining its identity.
    pub fn clean(&self) -> Result<usize> {
        self.store(false, true)?.clean()
    }
    /// Reclaim unused space in this checkout's existing database.
    pub fn gc(&self) -> Result<()> {
        let mut store = self.store(false, true)?;
        store.prune_sessions(crate::sessions::retention(self.retention)?)?;
        store.gc()
    }
}

fn active(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        return Err(io::Error::from(io::ErrorKind::Interrupted).into());
    }
    Ok(())
}
