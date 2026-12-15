//! Bounded read queries over a committed index snapshot.
use crate::{Error, Observation, Result, Store};
use rusqlite::{OptionalExtension, Transaction, params};

/// A single SQLite read transaction for candidate and source metadata lookup.
pub struct ContextIndex<'a>(Transaction<'a>);

/// Indexed identity and source metadata used by the retrieval engine.
pub struct IndexedFile {
    pub hash: [u8; 32],
    pub size: usize,
    pub facts: Vec<Observation>,
    pub parsed: bool,
}

impl Store {
    /// Run retrieval lookups against one committed version of the index.
    pub fn context_index(&mut self) -> Result<ContextIndex<'_>> {
        let tx = self.0.transaction()?;
        if !tx.query_row("SELECT ready FROM project WHERE id=1", [], |r| {
            r.get::<_, bool>(0)
        })? {
            return Err(Error::Invalid(
                "refresh the index before retrieving context",
            ));
        }
        Ok(ContextIndex(tx))
    }
}

impl ContextIndex<'_> {
    /// A literal FTS phrase, with stable ordering and an overflow probe.
    pub fn lexical(&self, term: &str) -> Result<Vec<String>> {
        let phrase = format!("\"{}\"", term.replace('"', "\"\""));
        let mut stmt = self.0.prepare_cached(
            "SELECT path FROM terms JOIN files ON id=terms.rowid WHERE terms MATCH ?1
             ORDER BY rank, path COLLATE BINARY LIMIT 17",
        )?;
        Ok(stmt
            .query_map([phrase], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Exact definitions and reference-like syntax facts.
    pub fn named(&self, term: &str) -> Result<Vec<(String, bool)>> {
        let mut stmt = self.0.prepare_cached(
            "SELECT path, max(kind NOT IN ('import','export')) AS definition
             FROM facts JOIN files ON id=file_id WHERE name=?1
             GROUP BY path ORDER BY definition DESC, path COLLATE BINARY LIMIT 17",
        )?;
        Ok(stmt
            .query_map([term], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Check a derived key against the same index view.
    pub fn contains(&self, path: &str) -> Result<bool> {
        Ok(self
            .0
            .prepare_cached("SELECT 1 FROM files WHERE path=?1")?
            .exists([path])?)
    }

    /// Read bounded syntax and identity for a ranked candidate.
    pub fn file(&self, path: &str) -> Result<Option<IndexedFile>> {
        let Some((id, hash, size, parsed)) = self
            .0
            .query_row(
                "SELECT id, hash, size, coalesce(analysis='parsed',0) FROM files WHERE path=?1",
                [path],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, Vec<u8>>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get(3)?,
                    ))
                },
            )
            .optional()?
        else {
            return Ok(None);
        };
        let hash = hash.try_into().map_err(|_| Error::Incompatible)?;
        let size = usize::try_from(size).map_err(|_| Error::Incompatible)?;
        let mut query = self.0.prepare_cached(
            "SELECT kind,name,start_byte,end_byte FROM facts WHERE file_id=?1
             ORDER BY start_byte,end_byte,kind,name LIMIT 2048",
        )?;
        let facts = query
            .query_map(params![id], |r| {
                Ok(Observation {
                    kind: r.get(0)?,
                    name: r.get(1)?,
                    start: r.get(2)?,
                    end: r.get(3)?,
                    target: None,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Some(IndexedFile {
            hash,
            size,
            facts,
            parsed,
        }))
    }
}
