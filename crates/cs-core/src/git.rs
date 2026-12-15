//! Local Git observations independent of syntax indexing and terminal rendering.
pub use cs_git::{Error, Snapshot};
use std::{path::Path, sync::atomic::AtomicBool};

/// Validate an exact slash-separated project key. It is never opened as a path.
pub fn valid_key(key: &str) -> bool {
    key.len() <= 4096
        && !key.contains('\0')
        && !key.split('/').any(|s| matches!(s, "" | "." | ".."))
}

/// Get a whole checkout report or retain only evidence touching one exact file.
pub fn report(
    root: &Path,
    key: Option<&str>,
    cancel: &AtomicBool,
) -> Result<Option<Snapshot>, Error> {
    if key.is_some_and(|k| !valid_key(k)) {
        return Err(Error::Invalid);
    }
    let Some(mut snapshot) = cs_git::inspect(root, cancel)? else {
        return Ok(None);
    };
    if let Some(path) = key {
        snapshot.changes.retain(|item| item.path == path);
        snapshot
            .history
            .revisions
            .retain(|rev| rev.paths.iter().any(|p| p == path));
        snapshot
            .history
            .pairs
            .retain(|(a, b), _| a == path || b == path);
    }
    Ok(Some(snapshot))
}
