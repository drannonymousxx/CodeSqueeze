use crate::{Error, Result, Snapshot, Store};
use rusqlite::{OptionalExtension, params};

/// File node and its outgoing syntax and import edges.
#[derive(Debug)]
pub struct Structure {
    /// Parsed or a lexical fallback reason.
    pub status: String,
    /// Facts in byte order.
    pub facts: Vec<Observation>,
}

/// Source-backed syntax observation.
#[derive(Debug)]
pub struct Observation {
    /// Syntax category.
    pub kind: String,
    /// Name or import specifier.
    pub name: String,
    /// Inclusive byte offset.
    pub start: i64,
    /// Exclusive byte offset.
    pub end: i64,
    /// First matching indexed file for a local import.
    pub target: Option<String>,
}

impl Snapshot<'_> {
    pub(super) fn save_analysis(&mut self, id: i64, analysis: cs_parser::Analysis) -> Result<()> {
        self.tx
            .prepare_cached("DELETE FROM facts WHERE file_id=?1")?
            .execute([id])?;
        self.tx
            .prepare_cached("UPDATE files SET analysis=?1 WHERE id=?2")?
            .execute(params![analysis.fallback.unwrap_or("parsed"), id])?;
        let mut insert = self
            .tx
            .prepare_cached("INSERT OR IGNORE INTO facts VALUES(?1,?2,?3,?4,?5)")?;
        for fact in analysis.facts {
            insert.execute(params![
                id,
                fact.kind,
                fact.name,
                fact.start as i64,
                fact.end as i64
            ])?;
        }
        self.analyzed += 1;
        Ok(())
    }
}

impl Store {
    /// Resolve static imports only against indexed keys within the same read transaction.
    pub fn structure(
        &mut self,
        path: &str,
        candidates: fn(&str, &str) -> Vec<String>,
    ) -> Result<Structure> {
        self.structure_limited(path, candidates, 2048)
            .map(|(structure, _)| structure)
    }

    /// Read a bounded window of facts with an overflow indicator.
    pub fn structure_limited(
        &mut self,
        path: &str,
        candidates: fn(&str, &str) -> Vec<String>,
        limit: u16,
    ) -> Result<(Structure, bool)> {
        let limit = limit.clamp(1, 2048);
        let tx = self.0.transaction()?;
        if tx.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? < 2 {
            return Err(Error::Invalid(
                "run contextsqueeze index to populate syntax data",
            ));
        }
        let (id, status): (i64, Option<String>) = tx
            .query_row("SELECT id,analysis FROM files WHERE path=?1", [path], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?
            .ok_or(Error::Invalid(
                "file absent from index; check the relative path and refresh the index",
            ))?;
        let status = status.ok_or(Error::Invalid(
            "run contextsqueeze index to finish syntax backfill",
        ))?;
        let mut facts = Vec::new();
        let mut query=tx.prepare("SELECT kind,name,start_byte,end_byte FROM facts WHERE file_id=?1 ORDER BY start_byte,end_byte,kind,name LIMIT ?2")?;
        let mut exists = tx.prepare("SELECT 1 FROM files WHERE path=?1")?;
        let mut rows = query.query(params![id, limit + 1])?;
        while let Some(row) = rows.next()? {
            if facts.len() == usize::from(limit) {
                return Ok((Structure { status, facts }, true));
            }
            let mut fact = Observation {
                kind: row.get(0)?,
                name: row.get(1)?,
                start: row.get(2)?,
                end: row.get(3)?,
                target: None,
            };
            if fact.kind == "import" {
                for key in candidates(path, &fact.name) {
                    if key != path && exists.exists([&key])? {
                        fact.target = Some(key);
                        break;
                    }
                }
            }
            facts.push(fact);
        }
        Ok((Structure { status, facts }, false))
    }
}
