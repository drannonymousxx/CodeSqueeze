//! Checked storage of bounded handoffs in the existing project database.
use crate::{Error, Result, Store};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use std::{
    io,
    sync::atomic::{AtomicBool, Ordering},
};

pub struct Record {
    pub revision: String,
    pub updated: i64,
    pub payload: Vec<u8>,
}

#[derive(Clone, Copy)]
pub struct Retention {
    pub now: i64,
    pub cutoff: i64,
    pub capacity: u16,
}

pub struct Save<'a> {
    pub id: &'a str,
    pub expected_revision: Option<&'a str>,
    pub payload: &'a [u8],
    pub sources: &'a [(&'a str, [u8; 32])],
    pub retention: Retention,
}

pub(crate) fn available(db: &Connection) -> Result<bool> {
    Ok(db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? >= 3)
}

fn revision(db: &Connection, id: &str) -> Result<Option<String>> {
    Ok(db
        .query_row("SELECT revision FROM handoffs WHERE id=?1", [id], |r| {
            r.get(0)
        })
        .optional()?)
}

fn prune_age(db: &Connection, limit: Retention) -> Result<()> {
    db.execute("DELETE FROM handoffs WHERE updated<=?1", [limit.cutoff])?;
    Ok(())
}

fn prune_capacity(db: &Connection, capacity: u16) -> Result<()> {
    db.execute(
        "DELETE FROM handoffs WHERE id IN
         (SELECT id FROM handoffs ORDER BY ordinal DESC LIMIT -1 OFFSET ?1)",
        [capacity],
    )?;
    Ok(())
}

fn active(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        Err(io::Error::from(io::ErrorKind::Interrupted).into())
    } else {
        Ok(())
    }
}

impl Store {
    pub fn resume_session(&self, id: &str, limit: Retention) -> Result<Option<Record>> {
        if !available(&self.0)? {
            return Ok(None);
        }
        Ok(self
            .0
            .query_row(
                "SELECT revision, updated, payload FROM handoffs
             WHERE id=?1 AND updated>?2 AND length(payload) BETWEEN 1 AND 16384",
                params![id, limit.cutoff],
                |row| {
                    Ok(Record {
                        revision: row.get(0)?,
                        updated: row.get(1)?,
                        payload: row.get(2)?,
                    })
                },
            )
            .optional()?)
    }

    pub fn save_session(&mut self, save: Save<'_>, cancel: &AtomicBool) -> Result<String> {
        if !available(&self.0)? {
            return Err(Error::Invalid(
                "run contextsqueeze index to enable sessions",
            ));
        }
        self.0.pragma_update(None, "secure_delete", true)?;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        prune_age(&tx, save.retention)?;
        if revision(&tx, save.id)?.as_deref() != save.expected_revision {
            return Err(Error::Invalid(
                "session revision changed; resume before writing",
            ));
        }
        {
            let mut read = tx.prepare("SELECT hash FROM files WHERE path=?1")?;
            for (path, expected) in save.sources {
                let hash = read
                    .query_row([path], |r| r.get::<_, Vec<u8>>(0))
                    .optional()?;
                if hash.as_deref() != Some(expected.as_slice()) {
                    return Err(Error::Invalid(
                        "session source left the committed index; retrieve it again",
                    ));
                }
            }
        }
        // Reinsert with the highest live row ID to order writes even when timestamps tie.
        tx.execute("DELETE FROM handoffs WHERE id=?1", [save.id])?;
        prune_capacity(&tx, save.retention.capacity.saturating_sub(1))?;
        let updated = tx.query_row(
            "INSERT INTO handoffs(id,revision,updated,payload)
             VALUES(?1,lower(hex(randomblob(16))),?2,?3) RETURNING revision",
            params![save.id, save.retention.now, save.payload],
            |r| r.get(0),
        )?;
        active(cancel)?;
        tx.commit()?;
        Ok(updated)
    }

    pub fn forget_session(
        &mut self,
        id: &str,
        expected: &str,
        cancel: &AtomicBool,
    ) -> Result<bool> {
        if !available(&self.0)? {
            return Ok(false);
        }
        self.0.pragma_update(None, "secure_delete", true)?;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let Some(found) = revision(&tx, id)? else {
            return Ok(false);
        };
        if found != expected {
            return Err(Error::Invalid(
                "session revision changed; resume before writing",
            ));
        }
        tx.execute("DELETE FROM handoffs WHERE id=?1", [id])?;
        active(cancel)?;
        tx.commit()?;
        Ok(true)
    }

    pub fn prune_sessions(&mut self, limit: Retention) -> Result<()> {
        if !available(&self.0)? {
            return Ok(());
        }
        self.0.pragma_update(None, "secure_delete", true)?;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        prune_age(&tx, limit)?;
        prune_capacity(&tx, limit.capacity)?;
        tx.commit()?;
        Ok(())
    }
}
