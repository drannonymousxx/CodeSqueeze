use crate::{Error, Result};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior};

const APP_ID: i64 = 0x4353515a;
pub(crate) const VERSION: i64 = 3;

pub(crate) fn prepare(db: &mut Connection, root: &[u8], initialize: bool) -> Result<()> {
    let mode = if initialize {
        TransactionBehavior::Immediate
    } else {
        TransactionBehavior::Deferred
    };
    let tx = db.transaction_with_behavior(mode)?;
    let id: i64 = tx.query_row("PRAGMA application_id", [], |r| r.get(0))?;
    let version: i64 = tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if initialize && id == 0 && version == 0 {
        let objects: i64 = tx.query_row("SELECT count(*) FROM sqlite_schema", [], |r| r.get(0))?;
        if objects != 0 {
            return Err(Error::Incompatible);
        }
        tx.execute_batch(include_str!("v1.sql"))?;
        tx.execute("INSERT INTO project(id,root) VALUES(1,?1)", [root])?;
        tx.pragma_update(None, "application_id", APP_ID)?;
        tx.pragma_update(None, "user_version", 1)?;
    } else if id != APP_ID || !(1..=VERSION).contains(&version) {
        return Err(Error::Incompatible);
    }
    let stored: Option<Vec<u8>> = tx
        .query_row("SELECT root FROM project WHERE id=1", [], |r| r.get(0))
        .optional()?;
    if stored.as_deref() != Some(root) {
        return Err(Error::Incompatible);
    }
    if initialize && version < 2 {
        tx.execute_batch(include_str!("v2.sql"))?;
        tx.pragma_update(None, "user_version", 2)?;
    }
    if initialize && version < 3 {
        tx.execute_batch(include_str!("v3.sql"))?;
        tx.pragma_update(None, "user_version", 3)?;
    }
    tx.commit()?;
    Ok(())
}
