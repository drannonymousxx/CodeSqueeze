//! Read-only Git intelligence for one explicitly selected checkout.
#![forbid(unsafe_code)]
mod history;
use git2::{ErrorCode, Repository, Status, StatusOptions};
pub use history::{History, MAX_COMMITS, Revision};
use std::{
    fs, io,
    io::Read,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

/// Safe diagnostics omit repository-controlled error text and paths.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The directory or Git marker could not be read.
    #[error("cannot inspect Git location ({0})")]
    Location(io::ErrorKind),
    /// The Git metadata redirects outside the selected checkout.
    #[error("expected a local Git checkout with a matching working directory")]
    Invalid,
    /// The Git library could not read the local state.
    #[error("cannot read local Git metadata ({0:?})")]
    Git(ErrorCode),
    /// The caller requested cancellation.
    #[error("Git inspection cancelled")]
    Cancelled,
    /// The branch moved while collecting a snapshot.
    #[error("Git HEAD changed during inspection; retry")]
    Changed,
}
impl From<git2::Error> for Error {
    fn from(error: git2::Error) -> Self {
        Self::Git(error.code())
    }
}
impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Location(error.kind())
    }
}

/// One changed path and the two sides of its Git diff.
#[derive(Debug)]
pub struct Change {
    /// Slash-separated Git key.
    pub path: String,
    /// HEAD to index change.
    pub staged: Option<&'static str>,
    /// Index to working tree change, including untracked files.
    pub unstaged: Option<&'static str>,
    /// Unresolved index conflict.
    pub conflict: bool,
}

/// Git metadata collected for one invocation.
#[derive(Debug)]
pub struct Snapshot {
    /// Branch name or None for detached HEAD.
    pub branch: Option<String>,
    /// Full commit ID or None before the initial commit.
    pub head: Option<String>,
    /// Current staged, unstaged, conflicting and untracked paths.
    pub changes: Vec<Change>,
    /// Some entries exceeded the output budget or had non-UTF-8 names.
    pub partial_status: bool,
    /// Bounded first-parent history and co-change counts.
    pub history: History,
}

fn head(repo: &Repository) -> Result<(Option<String>, Option<git2::Oid>), Error> {
    match repo.head() {
        Ok(reference) => {
            let name = if reference.is_branch() {
                Some(reference.shorthand().ok_or(Error::Invalid)?.to_owned())
            } else {
                None
            };
            Ok((name, Some(reference.peel_to_commit()?.id())))
        }
        Err(e) if e.code() == ErrorCode::UnbornBranch => {
            let reference = repo.find_reference("HEAD")?;
            let name = reference
                .symbolic_target()
                .and_then(|s| s.strip_prefix("refs/heads/"))
                .ok_or(Error::Invalid)?;
            Ok((Some(name.to_owned()), None))
        }
        Err(e) => Err(e.into()),
    }
}

fn change(path: &str, status: Status) -> Change {
    let staged = if status.is_index_new() {
        Some("added")
    } else if status.is_index_deleted() {
        Some("deleted")
    } else if status.is_index_typechange() {
        Some("typechange")
    } else if status.is_index_modified() {
        Some("modified")
    } else {
        None
    };
    let unstaged = if status.is_wt_new() {
        Some("untracked")
    } else if status.is_wt_deleted() {
        Some("deleted")
    } else if status.is_wt_typechange() {
        Some("typechange")
    } else if status.is_wt_modified() {
        Some("modified")
    } else if status.contains(Status::WT_UNREADABLE) {
        Some("unreadable")
    } else {
        None
    };
    Change {
        path: path.to_owned(),
        staged,
        unstaged,
        conflict: status.is_conflicted(),
    }
}

fn open_checkout(root: &Path) -> Result<Option<Repository>, Error> {
    let root = fs::canonicalize(root)?;
    if !root.is_dir() {
        return Err(Error::Invalid);
    }
    let marker = root.join(".git");
    let metadata = match fs::symlink_metadata(&marker) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    if metadata.is_symlink() || !(metadata.is_dir() || metadata.is_file() && metadata.len() <= 8192)
    {
        return Err(Error::Invalid);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return Err(Error::Invalid);
        }
    }
    let repo = Repository::open(&root)?;
    if fs::canonicalize(repo.workdir().ok_or(Error::Invalid)?)? != root {
        return Err(Error::Invalid);
    }
    if metadata.is_file() {
        let backlink = repo.path().join("gitdir");
        let meta = fs::symlink_metadata(&backlink)?;
        if !repo.is_worktree() || !meta.is_file() || meta.len() > 8192 {
            return Err(Error::Invalid);
        }
        let mut value = String::new();
        fs::File::open(backlink)?
            .take(8193)
            .read_to_string(&mut value)?;
        if value.len() > 8192
            || fs::canonicalize(repo.path().join(value.trim_end_matches(['\r', '\n'])))?
                != fs::canonicalize(marker)?
        {
            return Err(Error::Invalid);
        }
    }
    Ok(Some(repo))
}

/// HEAD metadata without scanning the working tree or commit history.
#[derive(Debug)]
pub struct CheckoutHead {
    pub branch: Option<String>,
    pub commit: Option<String>,
}

/// Return HEAD only for an explicitly selected worktree.
pub fn checkout_head(root: &Path) -> Result<Option<CheckoutHead>, Error> {
    let Some(repo) = open_checkout(root)? else {
        return Ok(None);
    };
    let (branch, id) = head(&repo)?;
    Ok(Some(CheckoutHead {
        branch,
        commit: id.map(|id| id.to_string()),
    }))
}

/// Inspect a checkout without parent discovery. A directory without a Git marker returns None.
pub fn inspect(root: &Path, cancel: &AtomicBool) -> Result<Option<Snapshot>, Error> {
    if cancel.load(Ordering::Relaxed) {
        return Err(Error::Cancelled);
    }
    let Some(repo) = open_checkout(root)? else {
        return Ok(None);
    };
    let (branch, oid) = head(&repo)?;
    let mut options = StatusOptions::new();
    options
        .include_untracked(true)
        .include_ignored(false)
        .exclude_submodules(true)
        .include_unreadable(true)
        .recurse_untracked_dirs(true)
        .sort_case_sensitively(true)
        .renames_head_to_index(false)
        .renames_index_to_workdir(false)
        .update_index(false);
    let statuses = repo.statuses(Some(&mut options))?;
    let mut changes = Vec::new();
    let mut partial_status = statuses.len() > 1024;
    for entry in statuses.iter().take(1024) {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        if let Some(path) = entry.path().filter(|p| p.len() <= 4096) {
            changes.push(change(path, entry.status()));
        } else {
            partial_status = true;
        }
    }
    let history = match oid {
        Some(id) => history::read(&repo, id, cancel)?,
        None => History::default(),
    };
    if head(&repo)? != (branch.clone(), oid) {
        return Err(Error::Changed);
    }
    Ok(Some(Snapshot {
        branch,
        head: oid.map(|id| id.to_string()),
        changes,
        partial_status,
        history,
    }))
}
