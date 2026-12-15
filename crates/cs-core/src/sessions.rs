//! Explicit cross-host handoffs. Notes are never used as source evidence.
use crate::{SessionPolicy, project::Project};
use cs_index::Sources;
pub use cs_session::{Handoff, Reference, Resumed, Source, SourceState};
use cs_storage::{
    Error, Result,
    sessions::{Retention, Save},
};
use std::{
    io,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

pub(crate) fn retention(policy: SessionPolicy) -> Result<Retention> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|time| i64::try_from(time.as_millis()).ok())
        .ok_or(Error::Invalid(
            "system clock is outside the supported range",
        ))?;
    let cutoff = now - i64::from(policy.max_age_days.clamp(1, 90)) * 86_400_000;
    Ok(Retention {
        now,
        cutoff,
        capacity: policy.max_entries.clamp(1, 32),
    })
}

fn active(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        Err(io::Error::from(io::ErrorKind::Interrupted).into())
    } else {
        Ok(())
    }
}

fn validate(id: &str, revision: Option<&str>) -> Result<()> {
    if !cs_session::valid_id(id) || revision.is_some_and(|r| !cs_session::valid_revision(r)) {
        Err(Error::Invalid("invalid session ID or revision"))
    } else {
        Ok(())
    }
}

fn excerpt(sources: &Sources, root: &Path, reference: &Reference) -> (SourceState, Option<String>) {
    let Ok(Some(bytes)) = sources.read_visible(root, &reference.path) else {
        return (SourceState::Unavailable, None);
    };
    if blake3::hash(&bytes).to_hex().as_str() != reference.source_hash {
        return (SourceState::Changed, None);
    }
    let text = std::str::from_utf8(&bytes)
        .ok()
        .and_then(|text| text.get(reference.start_byte..reference.end_byte))
        .map(str::to_owned);
    if text.is_some() {
        (SourceState::Verified, text)
    } else {
        (SourceState::Unavailable, None)
    }
}

impl Project {
    /// Create a named handoff or replace it only at the expected revision.
    pub fn save_session(
        &self,
        id: &str,
        revision: Option<&str>,
        handoff: &Handoff,
        cancel: Arc<AtomicBool>,
    ) -> Result<String> {
        validate(id, revision)?;
        if !handoff.valid() {
            return Err(Error::Invalid(
                "expected a bounded note and one to four distinct source references",
            ));
        }
        active(&cancel)?;
        let sources = Sources::open(&self.root)?;
        let mut hashes = Vec::with_capacity(handoff.references.len());
        for reference in &handoff.references {
            active(&cancel)?;
            if excerpt(&sources, &self.root, reference).1.is_none() {
                return Err(Error::Invalid(
                    "session source changed or is unavailable; retrieve it again",
                ));
            }
            let hash = blake3::Hash::from_hex(&reference.source_hash)
                .map_err(|_| Error::Invalid("invalid source hash"))?;
            hashes.push((reference.path.as_str(), *hash.as_bytes()));
        }
        if !self.has_database()? {
            return Err(Error::Invalid(
                "session requires a committed index; retrieve context first",
            ));
        }
        let payload = serde_json::to_vec(handoff).map_err(|_| Error::Incompatible)?;
        active(&cancel)?;
        let mut store = self.store(false, true)?;
        store.observe_cancellation(Arc::clone(&cancel))?;
        store.save_session(
            Save {
                id,
                expected_revision: revision,
                payload: &payload,
                sources: &hashes,
                retention: retention(self.retention)?,
            },
            &cancel,
        )
    }

    /// Read a named handoff and only include excerpts still verified against the checkout.
    pub fn resume_session(&self, id: &str, cancel: Arc<AtomicBool>) -> Result<Option<Resumed>> {
        validate(id, None)?;
        active(&cancel)?;
        if !self.has_database()? {
            return Ok(None);
        }
        let mut store = self.store(false, false)?;
        store.observe_cancellation(Arc::clone(&cancel))?;
        let Some(record) = store.resume_session(id, retention(self.retention)?)? else {
            return Ok(None);
        };
        drop(store);
        let handoff: Handoff =
            serde_json::from_slice(&record.payload).map_err(|_| Error::Incompatible)?;
        if !handoff.valid() || !cs_session::valid_revision(&record.revision) {
            return Err(Error::Incompatible);
        }
        let sources = Sources::open(&self.root)?;
        let mut evidence = Vec::with_capacity(handoff.references.len());
        for reference in handoff.references {
            active(&cancel)?;
            let (state, text) = excerpt(&sources, &self.root, &reference);
            evidence.push(Source {
                reference,
                state,
                text,
            });
        }
        active(&cancel)?;
        Ok(Some(Resumed {
            revision: record.revision,
            updated_unix_ms: record.updated,
            unverified_note: handoff.note,
            sources: evidence,
        }))
    }

    /// Delete only the named handoff at the supplied revision.
    pub fn forget_session(
        &self,
        id: &str,
        revision: &str,
        cancel: Arc<AtomicBool>,
    ) -> Result<bool> {
        validate(id, Some(revision))?;
        active(&cancel)?;
        if !self.has_database()? {
            return Ok(false);
        }
        let mut store = self.store(false, true)?;
        store.observe_cancellation(Arc::clone(&cancel))?;
        store.forget_session(id, revision, &cancel)
    }
}
