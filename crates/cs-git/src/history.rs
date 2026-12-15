use crate::Error;
use git2::{Commit, ObjectType, Oid, Repository, Tree};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};

/// Maximum number of first-parent commits included in a snapshot.
pub const MAX_COMMITS: usize = 32;
const MAX_PATHS: usize = 128;
const MAX_PAIR_PATHS: usize = 32;
const ENTRY_BUDGET: usize = 50_000;

/// Metadata for a first-parent change. Root commits compare against an empty tree.
#[derive(Debug)]
pub struct Revision {
    /// Full object ID.
    pub id: String,
    /// Committer time in Unix seconds.
    pub timestamp: i64,
    /// Paths changed against the first parent.
    pub paths: Vec<String>,
    /// True when path or traversal bounds prevented a full comparison.
    pub incomplete: bool,
}

/// A bounded history and precomputed co-change counts scoped to its HEAD.
#[derive(Debug, Default)]
pub struct History {
    /// Most recent commit first.
    pub revisions: Vec<Revision>,
    /// Earlier commits or some paths were unavailable or beyond the scan budget.
    pub incomplete: bool,
    /// Number of complete revisions excluded from pair counting due to size.
    pub broad_changes: usize,
    /// Sorted pairs of distinct file keys and their shared commit counts.
    pub pairs: BTreeMap<(String, String), usize>,
}

impl History {
    fn push(&mut self, revision: Revision) {
        self.incomplete |= revision.incomplete;
        if !revision.incomplete {
            if revision.paths.len() > MAX_PAIR_PATHS {
                self.broad_changes += 1;
            } else {
                for (index, left) in revision.paths.iter().enumerate() {
                    for right in &revision.paths[index + 1..] {
                        *self.pairs.entry((left.clone(), right.clone())).or_default() += 1;
                    }
                }
            }
        }
        self.revisions.push(revision);
    }
}

struct Budget<'a> {
    remaining: usize,
    cancel: &'a AtomicBool,
}

impl Budget<'_> {
    fn consume(&mut self) -> Result<bool, Error> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        if self.remaining == 0 {
            return Ok(false);
        }
        self.remaining -= 1;
        Ok(true)
    }
}

// Compare object IDs and modes only. Equal subtrees and all blob bodies are skipped.
fn compare(
    repo: &Repository,
    old: Option<&Tree<'_>>,
    new: Option<&Tree<'_>>,
    prefix: &str,
    depth: usize,
    budget: &mut Budget<'_>,
    paths: &mut BTreeSet<String>,
) -> Result<bool, Error> {
    if depth > 64 {
        return Ok(false);
    }
    for (side, other, reverse) in [(new, old, false), (old, new, true)] {
        let Some(tree) = side else { continue };
        for entry in tree.iter() {
            if !budget.consume()? {
                return Ok(false);
            }
            let Some(name) = entry.name() else {
                return Ok(false);
            };
            if prefix.len() + name.len() > 4096 || matches!(name, "." | "..") || name.contains('/')
            {
                return Ok(false);
            }
            let counterpart = other.and_then(|t| t.get_name(name));
            if counterpart
                .as_ref()
                .is_some_and(|e| e.id() == entry.id() && e.filemode() == entry.filemode())
            {
                continue;
            }
            let directory = entry.kind() == Some(ObjectType::Tree);
            let same_kind = counterpart
                .as_ref()
                .is_some_and(|e| (e.kind() == Some(ObjectType::Tree)) == directory);
            if reverse && same_kind {
                continue;
            }
            let key = format!("{prefix}{name}");
            if directory {
                let child = repo.find_tree(entry.id())?;
                let previous = counterpart
                    .filter(|_| same_kind)
                    .map(|e| repo.find_tree(e.id()))
                    .transpose()?;
                if !compare(
                    repo,
                    previous.as_ref(),
                    Some(&child),
                    &format!("{key}/"),
                    depth + 1,
                    budget,
                    paths,
                )? {
                    return Ok(false);
                }
            } else {
                if paths.len() >= MAX_PATHS {
                    return Ok(false);
                }
                paths.insert(key);
            }
        }
    }
    Ok(true)
}

pub(crate) fn read(repo: &Repository, head: Oid, cancel: &AtomicBool) -> Result<History, Error> {
    let mut history = History::default();
    let mut budget = Budget {
        remaining: ENTRY_BUDGET,
        cancel,
    };
    let mut current = repo.find_commit(head)?;
    for _ in 0..MAX_COMMITS {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let parent = first_parent(&current)?;
        let missing = parent.is_none() && (current.parent_count() > 0 || repo.is_shallow());
        let mut paths = BTreeSet::new();
        let old = parent.as_ref().map(Commit::tree).transpose()?;
        let complete = !missing
            && compare(
                repo,
                old.as_ref(),
                Some(&current.tree()?),
                "",
                0,
                &mut budget,
                &mut paths,
            )?;
        history.push(Revision {
            id: current.id().to_string(),
            timestamp: current.time().seconds(),
            paths: paths.into_iter().collect(),
            incomplete: !complete,
        });
        let Some(next) = parent else {
            return Ok(history);
        };
        if budget.remaining == 0 {
            break;
        }
        current = next;
    }
    history.incomplete = true;
    Ok(history)
}

fn first_parent<'r>(commit: &Commit<'r>) -> Result<Option<Commit<'r>>, Error> {
    if commit.parent_count() == 0 {
        return Ok(None);
    }
    match commit.parent(0) {
        Ok(parent) => Ok(Some(parent)),
        Err(e) if e.code() == git2::ErrorCode::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
