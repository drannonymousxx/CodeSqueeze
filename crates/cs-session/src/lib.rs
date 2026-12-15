//! Bounded, host-independent session handoff data.
#![forbid(unsafe_code)]
use serde::{Deserialize, Serialize};

pub const MAX_ID: usize = 48;
pub const MAX_NOTE: usize = 2048;
pub const MAX_REFERENCES: usize = 4;
pub const MAX_PATH: usize = 512;
pub const MAX_EXCERPT: usize = 4096;
pub const MAX_FILE: usize = 1024 * 1024;
pub const REVISION_LENGTH: usize = 32;
pub const HASH_LENGTH: usize = 64;

pub fn valid_id(id: &str) -> bool {
    (1..=MAX_ID).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn lowercase_hex(text: &str, size: usize) -> bool {
    text.len() == size
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub fn valid_revision(revision: &str) -> bool {
    lowercase_hex(revision, REVISION_LENGTH)
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Reference {
    pub path: String,
    pub start_byte: usize,
    pub end_byte: usize,
    pub source_hash: String,
}

impl Reference {
    pub fn valid(&self) -> bool {
        self.path.len() <= MAX_PATH
            && !self.path.contains(['\\', ':'])
            && !self.path.chars().any(char::is_control)
            && self.path.split('/').count() <= 65
            && self.path.split('/').all(|p| !matches!(p, "" | "." | ".."))
            && self.end_byte <= MAX_FILE
            && (1..=MAX_EXCERPT).contains(&self.end_byte.saturating_sub(self.start_byte))
            && lowercase_hex(&self.source_hash, HASH_LENGTH)
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Handoff {
    pub note: String,
    pub references: Vec<Reference>,
}

impl Handoff {
    pub fn valid(&self) -> bool {
        !self.note.trim().is_empty()
            && self.note.len() <= MAX_NOTE
            && !self
                .note
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
            && (1..=MAX_REFERENCES).contains(&self.references.len())
            && self
                .references
                .iter()
                .enumerate()
                .all(|(i, entry)| entry.valid() && !self.references[..i].contains(entry))
    }
}

#[derive(Debug, Serialize)]
pub struct Source {
    #[serde(flatten)]
    pub reference: Reference,
    pub state: SourceState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceState {
    Verified,
    Changed,
    Unavailable,
}

#[derive(Debug, Serialize)]
pub struct Resumed {
    pub revision: String,
    pub updated_unix_ms: i64,
    pub unverified_note: String,
    pub sources: Vec<Source>,
}
