//! Build bounded, source-backed context from the existing project index.
mod chunk;
mod rank;

pub use rank::{RANKING_VERSION, Signals, Weights};

use crate::project::Project;
use cs_storage::{Error, Result};
use std::collections::BTreeSet;
use std::io;
use std::ops::Range;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub const DEFAULT_BUDGET: usize = 4096;
pub const MIN_BUDGET: usize = 64;
pub const MAX_BUDGET: usize = 32 * 1024;
const MAX_CHUNKS: usize = 8;

/// One request. The budget counts exact UTF-8 source bytes.
pub struct Request<'a> {
    pub task: &'a str,
    pub budget: usize,
    pub continuation: Option<&'a str>,
    pub weights: Weights,
}

/// Unmodified source and the observations that explain why it was selected.
#[derive(Debug, PartialEq, Eq)]
pub struct Evidence {
    pub path: String,
    pub source_hash: String,
    pub range: Range<usize>,
    pub text: String,
    pub score: i32,
    pub signals: Signals,
    pub syntax_boundary: bool,
    pub parsed: bool,
    pub truncated: bool,
}

/// A ranked page. Empty evidence is never proof of absence.
#[derive(Debug, PartialEq, Eq)]
pub struct Page {
    pub indexed_files: usize,
    pub used_bytes: usize,
    pub candidates_limited: bool,
    pub source_changed: bool,
    pub git_unavailable: bool,
    pub recommend_source: bool,
    pub evidence: Vec<Evidence>,
    pub continuation: Option<String>,
}

fn checkpoint(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        return Err(io::Error::from(io::ErrorKind::Interrupted).into());
    }
    Ok(())
}

fn terms(task: &str) -> Vec<String> {
    let mut unique = BTreeSet::new();
    task.split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|term| term.chars().any(char::is_alphanumeric))
        .filter(|term| unique.insert(*term))
        .take(12)
        .map(str::to_owned)
        .collect()
}

fn cursor(value: &str) -> Option<(&str, usize)> {
    let (digest, offset) = value.split_once('.')?;
    if digest.len() != 64
        || !digest.bytes().all(|b| b.is_ascii_hexdigit())
        || offset.len() > 2
        || !offset.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let offset = offset.parse().ok()?;
    (offset > 0 && offset < rank::MAX_CANDIDATES).then_some((digest, offset))
}

impl Request<'_> {
    /// Validate bounded request fields before touching the repository.
    pub fn validate(&self) -> Result<()> {
        if self.task.len() > 512
            || self.task.contains('\0')
            || !self.task.chars().any(char::is_alphanumeric)
            || !(MIN_BUDGET..=MAX_BUDGET).contains(&self.budget)
        {
            return Err(Error::Invalid(
                "expected a task of up to 512 bytes and a budget between 64 and 32768 bytes",
            ));
        }
        if self
            .continuation
            .is_some_and(|value| cursor(value).is_none())
        {
            return Err(Error::Invalid("invalid context continuation"));
        }
        Ok(())
    }
}

fn validate_position(
    request: &Request<'_>,
    identity: &[u8],
    ranked: &[rank::Candidate],
) -> Result<(String, usize)> {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"contextsqueeze context");
    hasher.update(&[RANKING_VERSION]);
    hasher.update(blake3::hash(identity).as_bytes());
    hasher.update(blake3::hash(request.task.as_bytes()).as_bytes());
    hasher.update(&(request.budget as u64).to_le_bytes());
    hasher.update(format!("{:?}", request.weights).as_bytes());
    for item in ranked {
        hasher.update(blake3::hash(item.path.as_bytes()).as_bytes());
        hasher.update(&item.file.hash);
        hasher.update(&item.score.to_le_bytes());
        hasher.update(format!("{:?}", item.signals).as_bytes());
    }
    let fingerprint = hasher.finalize().to_hex().to_string();
    let offset = if let Some(value) = request.continuation {
        let (digest, offset) =
            cursor(value).ok_or(Error::Invalid("invalid context continuation"))?;
        if digest != fingerprint || offset >= ranked.len() {
            return Err(Error::Invalid(
                "context changed; start again without a continuation",
            ));
        }
        offset
    } else {
        0
    };
    Ok((fingerprint, offset))
}

impl Project {
    /// Refresh the index, rank candidates and return one page of verified source.
    pub fn context(&self, request: &Request<'_>, cancel: &AtomicBool) -> Result<Page> {
        self.context_observing(request, cancel, None)
    }

    /// Run context retrieval with cancellation during SQLite VM work as well as repository work.
    pub fn context_cancellable(
        &self,
        request: &Request<'_>,
        cancel: Arc<AtomicBool>,
    ) -> Result<Page> {
        self.context_observing(request, &cancel, Some(Arc::clone(&cancel)))
    }

    fn context_observing(
        &self,
        request: &Request<'_>,
        cancel: &AtomicBool,
        observe: Option<Arc<AtomicBool>>,
    ) -> Result<Page> {
        request.validate()?;
        checkpoint(cancel)?;
        let (stats, _) = self.index_observing(cancel, observe.clone())?;
        checkpoint(cancel)?;
        let git = if stats.files == 0 {
            Ok(None)
        } else {
            cs_git::inspect(&self.root, cancel)
        };
        checkpoint(cancel)?;
        let git_unavailable = git.is_err();
        let mut db = self.store(false, false)?;
        if let Some(observe) = observe {
            db.observe_cancellation(observe)?;
        }
        let index = db.context_index()?;
        let terms = terms(request.task);
        let (mut candidates, candidates_limited) = rank::candidates(
            &index,
            &terms,
            request.weights,
            git.ok().flatten().as_ref(),
            cancel,
        )?;
        drop(index);
        let mut hashes = BTreeSet::new();
        candidates.retain(|item| hashes.insert(item.file.hash));
        let (fingerprint, offset) = validate_position(request, &self.identity, &candidates)?;
        let mut page = Page {
            indexed_files: stats.files,
            used_bytes: 0,
            candidates_limited,
            source_changed: false,
            git_unavailable,
            recommend_source: true,
            evidence: Vec::new(),
            continuation: None,
        };
        if candidates.is_empty() {
            return Ok(page);
        }
        let source = cs_index::Sources::open(&self.root)?;
        let mut chunks = BTreeSet::new();
        let max_chunk = request.budget.min(chunk::MAX_CHUNK);
        for (position, candidate) in candidates.into_iter().enumerate().skip(offset) {
            checkpoint(cancel)?;
            if page.evidence.len() == MAX_CHUNKS || page.used_bytes == request.budget {
                page.continuation = Some(format!("{fingerprint}.{position}"));
                break;
            }
            let Ok(Some(bytes)) = source.read(&candidate.path) else {
                page.source_changed = true;
                continue;
            };
            if blake3::hash(&bytes).as_bytes() != &candidate.file.hash {
                page.source_changed = true;
                continue;
            }
            let text = std::str::from_utf8(&bytes).map_err(|_| Error::Incompatible)?;
            let (mut range, mut syntax_boundary) =
                chunk::select(text, &candidate.file, &terms, max_chunk);
            let mut chunk_hash = blake3::hash(text[range.clone()].as_bytes());
            if range.is_empty() || chunks.contains(chunk_hash.as_bytes()) {
                continue;
            }
            let remaining = request.budget - page.used_bytes;
            let compacted = range.len() > remaining;
            if compacted {
                let Some(compact) =
                    chunk::compact_declaration(text, &candidate.file, &terms, remaining)
                else {
                    page.continuation = Some(format!("{fingerprint}.{position}"));
                    break;
                };
                range = compact;
                chunk_hash = blake3::hash(text[range.clone()].as_bytes());
                syntax_boundary = false;
            }
            let body = &text[range.clone()];
            if !chunks.insert(*chunk_hash.as_bytes()) {
                continue;
            }
            page.used_bytes += body.len();
            page.evidence.push(Evidence {
                path: candidate.path,
                source_hash: blake3::Hash::from_bytes(candidate.file.hash)
                    .to_hex()
                    .to_string(),
                truncated: range.len() < text.len(),
                range,
                text: body.to_owned(),
                score: candidate.score,
                signals: candidate.signals,
                syntax_boundary,
                parsed: candidate.file.parsed,
            });
            if compacted {
                // The continuation can return the full body for this declaration.
                page.continuation = Some(format!("{fingerprint}.{position}"));
                break;
            }
        }
        page.recommend_source = page.source_changed
            || page
                .evidence
                .first()
                .is_none_or(|e| e.signals.exact_symbols == 0 && e.signals.lexical_terms < 2);
        checkpoint(cancel)?;
        Ok(page)
    }
}
