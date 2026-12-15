//! Local SQLite storage for a single checkout. All SQL stays in this crate.
#![forbid(unsafe_code)]
pub mod retrieval;
mod schema;
pub mod sessions;
mod structure;
use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params,
};
use std::{io, path::Path, time::Duration};
pub use structure::{Observation, Structure};

/// Storage and scan failures with content-free diagnostics.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Database is foreign, unsupported or belongs to another checkout.
    #[error("index identity or schema is incompatible; preserve the database for inspection")]
    Incompatible,
    /// Database engine error; retain the original error for programmatic inspection.
    #[error("SQLite operation failed ({code:?})", code=.0.sqlite_error_code())]
    Sql(#[from] rusqlite::Error),
    /// Filesystem or resource-limit failure.
    #[error("local filesystem operation failed ({kind})", kind=.0.kind())]
    Io(#[from] io::Error),
    /// Invalid user request.
    #[error("{0}")]
    Invalid(&'static str),
}
/// Fallible index operation.
pub type Result<T> = std::result::Result<T, Error>;

/// A checked database handle for one project.
pub struct Store(Connection);

/// Supported schema version.
pub const SCHEMA_VERSION: i64 = schema::VERSION;

impl Store {
    /// Initialize an empty database or open and validate an existing one.
    pub fn open(path: &Path, root: &[u8], create: bool, writable: bool) -> Result<Self> {
        #[cfg(windows)]
        reject_reparse_file(path)?;
        let mut flags = if writable {
            OpenFlags::SQLITE_OPEN_READ_WRITE
        } else {
            OpenFlags::SQLITE_OPEN_READ_ONLY
        };
        flags |= OpenFlags::SQLITE_OPEN_NOFOLLOW;
        if create {
            flags |= OpenFlags::SQLITE_OPEN_CREATE;
        }
        let mut db = Connection::open_with_flags(path, flags)?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.execute_batch(
            "PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF; PRAGMA temp_store=FILE; PRAGMA cache_size=-4096;",
        )?;
        schema::prepare(&mut db, root, create)?;
        Ok(Self(db))
    }

    /// Replace the visible snapshot only after the producer finishes successfully.
    pub fn refresh<T>(
        &mut self,
        scan: impl FnOnce(&mut Snapshot<'_>) -> Result<T>,
    ) -> Result<(T, Changes)> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch("CREATE TEMP TABLE seen(path TEXT PRIMARY KEY) WITHOUT ROWID")?;
        let mut snapshot = Snapshot {
            tx: &tx,
            changed: 0,
            analyzed: 0,
        };
        let stats = scan(&mut snapshot)?;
        let changed = snapshot.changed;
        let analyzed = snapshot.analyzed;
        tx.execute_batch("DELETE FROM terms WHERE rowid IN (SELECT id FROM files WHERE path NOT IN (SELECT path FROM seen))")?;
        let removed = tx.execute(
            "DELETE FROM files WHERE path NOT IN (SELECT path FROM seen)",
            [],
        )?;
        tx.execute_batch("DROP TABLE seen; UPDATE project SET ready=1 WHERE id=1")?;
        tx.commit()?;
        Ok((
            stats,
            Changes {
                changed,
                removed,
                analyzed,
            },
        ))
    }

    /// Match a literal phrase and return at most fifty relative paths in stable order.
    pub fn search(&self, phrase: &str) -> Result<Vec<String>> {
        if phrase.trim().is_empty() || phrase.len() > 512 || phrase.contains('\0') {
            return Err(Error::Invalid(
                "expected a nonempty search phrase of at most 512 bytes",
            ));
        }
        if !self.ready()? {
            return Err(Error::Invalid(
                "index initialization was interrupted; run contextsqueeze index",
            ));
        }
        let query = format!("\"{}\"", phrase.replace('"', "\"\""));
        let mut stmt = self.0.prepare(
            "SELECT files.path FROM terms JOIN files ON files.id=terms.rowid
             WHERE terms MATCH ?1 ORDER BY files.path LIMIT 50",
        )?;
        Ok(stmt
            .query_map([query], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Report whether this index contains a committed scan.
    pub fn ready(&self) -> Result<bool> {
        Ok(self
            .0
            .query_row("SELECT ready FROM project WHERE id=1", [], |r| r.get(0))?)
    }

    /// Interrupt SQLite VM work when a caller signals cancellation.
    pub fn observe_cancellation(
        &mut self,
        flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) -> Result<()> {
        self.0.progress_handler(
            1000,
            Some(move || flag.load(std::sync::atomic::Ordering::Relaxed)),
        )?;
        Ok(())
    }

    /// Clear only the selected project's derived records, atomically.
    pub fn clean(&mut self) -> Result<usize> {
        self.0.pragma_update(None, "secure_delete", true)?;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute("INSERT INTO terms(terms) VALUES('delete-all')", [])?;
        let n = tx.execute("DELETE FROM files", [])?;
        if sessions::available(&tx)? {
            tx.execute("DELETE FROM handoffs", [])?;
        }
        tx.commit()?;
        Ok(n)
    }

    /// Merge FTS segments and reclaim free database pages.
    pub fn gc(&mut self) -> Result<()> {
        self.0
            .execute_batch("INSERT INTO terms(terms) VALUES('optimize'); VACUUM;")?;
        Ok(())
    }
}

// The bundled Windows VFS does not expose the same link detection as the Unix VFS.
#[cfg(windows)]
fn reject_reparse_file(path: &Path) -> Result<()> {
    use std::os::windows::fs::MetadataExt;

    const REPARSE_POINT: u32 = 0x400;
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_attributes() & REPARSE_POINT != 0 => Err(Error::Incompatible),
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// Counts committed by one refresh.
#[derive(Debug, Default)]
pub struct Changes {
    /// New or content-changed files.
    pub changed: usize,
    /// Previously indexed paths now absent or excluded.
    pub removed: usize,
    /// Files classified or parsed during this refresh.
    pub analyzed: usize,
}

/// Bounded per-file ingestion within a refresh transaction.
pub struct Snapshot<'a> {
    tx: &'a Transaction<'a>,
    changed: usize,
    analyzed: usize,
}
impl Snapshot<'_> {
    /// Record a file and retokenize only if its fingerprint changed.
    pub fn record(&mut self, path: &str, body: &str, hash: &[u8; 32]) -> Result<()> {
        self.record_source(path, body, hash, || {
            Ok(cs_parser::Analysis::lexical("unsupported"))
        })
    }

    /// Compute syntax only for changed files and pending schema backfills.
    pub fn record_source(
        &mut self,
        path: &str,
        body: &str,
        hash: &[u8; 32],
        parse: impl FnOnce() -> Result<cs_parser::Analysis>,
    ) -> Result<()> {
        self.tx
            .prepare_cached("INSERT INTO seen VALUES(?1)")?
            .execute([path])?;
        let previous: Option<(i64, Vec<u8>, bool)> = self
            .tx
            .prepare_cached("SELECT id,hash,analysis IS NULL FROM files WHERE path=?1")?
            .query_row([path], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()?;
        let id = match previous {
            Some((id, old, pending)) if old == hash => {
                if pending {
                    self.save_analysis(id, parse()?)?;
                }
                return Ok(());
            }
            Some((id, _, _)) => {
                self.tx
                    .prepare_cached("DELETE FROM terms WHERE rowid=?1")?
                    .execute([id])?;
                self.tx
                    .prepare_cached("UPDATE files SET hash=?1,size=?2 WHERE id=?3")?
                    .execute(params![hash, body.len() as i64, id])?;
                id
            }
            None => {
                self.tx
                    .prepare_cached("INSERT INTO files(path,hash,size) VALUES(?1,?2,?3)")?
                    .execute(params![path, hash, body.len() as i64])?;
                self.tx.last_insert_rowid()
            }
        };
        self.tx
            .prepare_cached("INSERT INTO terms(rowid,body) VALUES(?1,?2)")?
            .execute(params![id, body])?;
        self.changed += 1;
        self.save_analysis(id, parse()?)
    }
}
