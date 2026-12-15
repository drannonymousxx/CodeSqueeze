//! Checked, no-follow adapter configuration transactions.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid adapter home directory")]
    Home,
    #[error("unsafe file or directory")]
    UnsafeFile,
    #[error("configuration exceeds size limit")]
    TooLarge,
    #[error("configuration is not UTF-8")]
    InvalidConfig,
    #[error("configuration changed concurrently")]
    Conflict,
    #[error("manual recovery required")]
    Recovery,
    #[error("configuration I/O failed ({})", .0.kind())]
    Io(#[from] io::Error),
}

/// Names assigned by a host for its config and private transaction artifacts.
pub struct Layout {
    pub config: &'static str,
    pub backup: &'static str,
    pub config_recovery: &'static str,
    pub backup_recovery: &'static str,
    pub lock: &'static str,
    pub temp_prefix: &'static str,
}

const CODEX: Layout = Layout {
    config: "config.toml",
    backup: "contextsqueeze-codex-backup.json",
    config_recovery: "contextsqueeze-config-recovery",
    backup_recovery: "contextsqueeze-backup-recovery",
    lock: "contextsqueeze-codex.lock",
    temp_prefix: ".contextsqueeze-codex",
};
pub const CODEX_LAYOUT: &Layout = &CODEX;
use cap_fs_ext::{DirExt, FollowSymlinks, OpenOptionsFollowExt};
use cap_std::fs::{Dir, Metadata, OpenOptions};
use std::{
    fs::File,
    io::{self, Read, Write},
    path::{Component, Path},
    sync::atomic::{AtomicU64, Ordering},
};

pub fn path_is_absolute(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::path::Prefix;
        if !matches!(path.components().next(), Some(Component::Prefix(p))
            if matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
        {
            return false;
        }
    }
    path.is_absolute() && !path.components().any(|c| c == Component::ParentDir)
}

// Walk from the filesystem anchor without following symlinks or reparse points.
pub fn open_home(path: &Path, create: bool) -> Result<Option<Dir>, Error> {
    if !path_is_absolute(path) {
        return Err(Error::Home);
    }
    let anchor = path
        .ancestors()
        .last()
        .filter(|p| p.is_absolute())
        .ok_or(Error::Home)?;
    let mut dir = Dir::open_ambient_dir(anchor, cap_std::ambient_authority())?;
    let mut parts = path
        .strip_prefix(anchor)
        .map_err(|_| Error::Home)?
        .components()
        .peekable();
    if parts.peek().is_none() {
        return Err(Error::Home);
    }
    while let Some(Component::Normal(name)) = parts.next() {
        match dir.open_dir_nofollow(name) {
            Ok(next) => dir = next,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if !create || parts.peek().is_some() {
                    return if create { Err(Error::Home) } else { Ok(None) };
                }
                #[cfg(unix)]
                {
                    use cap_std::fs::DirBuilderExt;
                    let mut options = cap_std::fs::DirBuilder::new();
                    options.mode(0o700);
                    dir.create_dir_with(name, &options)?;
                }
                #[cfg(not(unix))]
                dir.create_dir(name)?;
                dir = dir.open_dir_nofollow(name)?;
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok(Some(dir))
}

fn link(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use cap_std::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

fn open_regular(dir: &Dir, name: &str, options: &OpenOptions) -> Result<cap_std::fs::File, Error> {
    match dir.symlink_metadata(name) {
        Ok(meta) if link(&meta) || !meta.is_file() => return Err(Error::UnsafeFile),
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let file = dir.open_with(name, options)?;
    let meta = file.metadata()?;
    if !meta.is_file() || link(&meta) {
        return Err(Error::UnsafeFile);
    }
    Ok(file)
}

fn read_options() -> OpenOptions {
    let mut opts = OpenOptions::new();
    opts.read(true).follow(FollowSymlinks::No);
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NONBLOCK);
    }
    opts
}

pub fn read(dir: &Dir, name: &str, max: usize) -> Result<Option<String>, Error> {
    let file = match open_regular(dir, name, &read_options()) {
        Ok(file) => file,
        Err(Error::Io(e)) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    if file.metadata()?.len() > max as u64 {
        return Err(Error::TooLarge);
    }
    let mut bytes = Vec::new();
    file.take((max + 1) as u64).read_to_end(&mut bytes)?;
    if bytes.len() > max {
        return Err(Error::TooLarge);
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| Error::InvalidConfig)
}

fn private_write() -> OpenOptions {
    let mut opts = read_options();
    opts.write(true);
    #[cfg(windows)]
    crate::windows::allow_private_acl(&mut opts);
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts
}

pub fn lock(dir: &Dir, layout: &Layout) -> Result<File, Error> {
    let mut opts = private_write();
    opts.create(true);
    let file = open_regular(dir, layout.lock, &opts)?.into_std();
    file.try_lock().map_err(|_| Error::Conflict)?;
    Ok(file)
}

pub fn ensure_private_home(dir: &Dir) -> Result<(), Error> {
    let meta = dir.dir_metadata()?;
    if meta.permissions().readonly() {
        return Err(Error::UnsafeFile);
    }
    #[cfg(unix)]
    {
        use cap_std::fs::PermissionsExt;
        if meta.permissions().mode() & 0o022 != 0 {
            return Err(Error::UnsafeFile);
        }
    }
    Ok(())
}

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

struct Staged<'a> {
    dir: &'a Dir,
    name: String,
}

impl Drop for Staged<'_> {
    fn drop(&mut self) {
        let _ = self.dir.remove_file(&self.name);
    }
}

fn stage<'a>(dir: &'a Dir, contents: &str, prefix: &str) -> Result<Staged<'a>, Error> {
    stage_with(dir, contents, || {
        let nonce = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        format!("{prefix}-{}-{nonce}.tmp", std::process::id())
    })
}

fn stage_with<'a>(
    dir: &'a Dir,
    contents: &str,
    mut next_name: impl FnMut() -> String,
) -> Result<Staged<'a>, Error> {
    let mut opts = private_write();
    opts.create_new(true);
    for _ in 0..32 {
        let name = next_name();
        match dir.open_with(&name, &opts) {
            Ok(mut file) => {
                let staged = Staged { dir, name };
                #[cfg(windows)]
                crate::windows::protect(&file)?;
                file.write_all(contents.as_bytes())?;
                file.sync_all()?;
                return Ok(staged);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
    }
    Err(Error::Conflict)
}

pub fn verify(dir: &Dir, name: &str, expected: Option<&str>, max: usize) -> Result<(), Error> {
    if read(dir, name, max)?.as_deref() != expected {
        return Err(Error::Conflict);
    }
    Ok(())
}

fn sync_home(dir: &Dir) -> Result<(), Error> {
    #[cfg(unix)]
    {
        // Opening "." explicitly supplies a descriptor suitable for fsync.
        let file = dir.open(".")?;
        file.sync_all()?;
    }
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

pub fn replace(
    layout: &Layout,
    dir: &Dir,
    name: &str,
    expected: Option<&str>,
    contents: Option<&str>,
    max: usize,
) -> Result<(), Error> {
    replace_after_check(layout, dir, name, expected, contents, max, || {})
}

fn replace_after_check(
    layout: &Layout,
    dir: &Dir,
    name: &str,
    expected: Option<&str>,
    contents: Option<&str>,
    max: usize,
    after_check: impl FnOnce(),
) -> Result<(), Error> {
    if contents.is_some_and(|text| text.len() > max) {
        return Err(Error::TooLarge);
    }
    let recovery = match name {
        name if name == layout.config => layout.config_recovery,
        name if name == layout.backup => layout.backup_recovery,
        _ => return Err(Error::UnsafeFile),
    };
    check_recovery(dir, layout)?;
    let staged = contents
        .map(|contents| stage(dir, contents, layout.temp_prefix))
        .transpose()?;
    verify(dir, name, expected, max)?;
    if expected.is_some() && dir.symlink_metadata(name)?.permissions().readonly() {
        return Err(Error::UnsafeFile);
    }
    after_check();
    match (expected, staged) {
        (None, Some(staged)) => {
            // Publish a complete new file without overwriting a race winner.
            dir.hard_link(&staged.name, dir, name).map_err(|error| {
                // Some filesystems report an access error for an existing link destination.
                if dir.symlink_metadata(name).is_ok() {
                    Error::Conflict
                } else {
                    conflict_if_exists(error)
                }
            })?;
        }
        (Some(_), Some(staged)) => {
            reserve(dir, recovery)?;
            #[cfg(unix)]
            {
                dir.rename(&staged.name, dir, recovery)?;
                rustix::fs::renameat_with(
                    dir,
                    recovery,
                    dir,
                    name,
                    rustix::fs::RenameFlags::EXCHANGE,
                )
                .map_err(io::Error::from)?;
            }
            #[cfg(windows)]
            if let Err(error) = crate::windows::replace_file(dir, name, &staged.name, recovery) {
                // ReplaceFileW can move the original to the recovery name before failing
                // to publish the replacement. Restore its original name without clobbering
                // a later writer. The recovery file remains available for manual inspection.
                if crate::windows::original_was_moved(&error) {
                    let _ = dir.hard_link(recovery, dir, name);
                }
                return Err(Error::Recovery);
            }
            finish_recovery(dir, recovery, expected, max)?;
        }
        (Some(_), None) => {
            reserve(dir, recovery)?;
            dir.rename(name, dir, recovery)?;
            finish_recovery(dir, recovery, expected, max)?;
        }
        (None, None) => {}
    }
    sync_home(dir)
}

fn conflict_if_exists(error: io::Error) -> Error {
    if error.kind() == io::ErrorKind::AlreadyExists {
        Error::Conflict
    } else {
        error.into()
    }
}

fn reserve(dir: &Dir, name: &str) -> Result<(), Error> {
    let mut opts = private_write();
    opts.create_new(true);
    let file = dir.open_with(name, &opts).map_err(conflict_if_exists)?;
    #[cfg(windows)]
    crate::windows::protect(&file)?;
    file.sync_all()?;
    sync_home(dir)
}

fn finish_recovery(dir: &Dir, name: &str, expected: Option<&str>, max: usize) -> Result<(), Error> {
    // The OS displaced the exact version that was present at publication. A racing
    // editor's bytes stay on disk even if they arrived just after the preflight.
    sync_home(dir)?;
    verify(dir, name, expected, max).map_err(|_| Error::Recovery)?;
    dir.remove_file(name)?;
    Ok(())
}

pub fn check_recovery(dir: &Dir, layout: &Layout) -> Result<(), Error> {
    for name in [layout.config_recovery, layout.backup_recovery] {
        match dir.symlink_metadata(name) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
            Ok(_) => return Err(Error::Recovery),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const CONFIG: &str = CODEX.config;
    const BACKUP: &str = CODEX.backup;
    const MAX_CONFIG: usize = 256 * 1024;
    const MAX_BACKUP: usize = 2 * 1024 * 1024;

    fn fixture() -> (tempfile::TempDir, Dir) {
        let temp = tempfile::tempdir().unwrap();
        let dir = open_home(&temp.path().canonicalize().unwrap(), false)
            .unwrap()
            .unwrap();
        (temp, dir)
    }

    #[test]
    fn concurrent_edit_before_commit_preserves_config_and_backup() {
        let (_temp, dir) = fixture();
        dir.write(CONFIG, "model = 'user edit'").unwrap();
        dir.write(BACKUP, "unchanged backup").unwrap();
        assert!(matches!(
            replace(
                CODEX_LAYOUT,
                &dir,
                CONFIG,
                Some("stale"),
                Some("replacement"),
                MAX_CONFIG
            ),
            Err(Error::Conflict)
        ));
        assert_eq!(dir.read_to_string(CONFIG).unwrap(), "model = 'user edit'");
        assert_eq!(dir.read_to_string(BACKUP).unwrap(), "unchanged backup");
    }

    #[test]
    fn editor_winning_last_check_keeps_displaced_bytes() {
        let (_temp, dir) = fixture();
        dir.write(CONFIG, "model = 'original'").unwrap();
        let result = replace_after_check(
            CODEX_LAYOUT,
            &dir,
            CONFIG,
            Some("model = 'original'"),
            Some("model = 'new'"),
            MAX_CONFIG,
            || dir.write(CONFIG, "model = 'racing editor'").unwrap(),
        );
        assert!(matches!(result, Err(Error::Recovery)), "{result:?}");
        assert_eq!(
            dir.read_to_string("contextsqueeze-config-recovery")
                .unwrap(),
            "model = 'racing editor'"
        );
        assert_eq!(dir.read_to_string(CONFIG).unwrap(), "model = 'new'");
        assert!(matches!(
            check_recovery(&dir, CODEX_LAYOUT),
            Err(Error::Recovery)
        ));
    }

    #[test]
    fn new_file_publication_never_overwrites_race_winner() {
        let (_temp, dir) = fixture();
        assert!(matches!(
            replace_after_check(
                CODEX_LAYOUT,
                &dir,
                CONFIG,
                None,
                Some("candidate"),
                MAX_CONFIG,
                || dir.write(CONFIG, "new user config").unwrap()
            ),
            Err(Error::Conflict)
        ));
        assert_eq!(dir.read_to_string(CONFIG).unwrap(), "new user config");
    }

    #[test]
    fn backup_marker_prevents_replacing_unrelated_recovery_file() {
        let (_temp, dir) = fixture();
        dir.write("contextsqueeze-backup-recovery", "unrelated")
            .unwrap();
        assert!(matches!(
            replace(
                CODEX_LAYOUT,
                &dir,
                BACKUP,
                None,
                Some("candidate"),
                MAX_BACKUP
            ),
            Err(Error::Recovery)
        ));
        assert_eq!(
            dir.read_to_string("contextsqueeze-backup-recovery")
                .unwrap(),
            "unrelated"
        );
    }

    #[test]
    fn exclusive_staging_retries_a_collision() {
        let (_temp, dir) = fixture();
        dir.write("occupied.tmp", "keep").unwrap();
        let mut names = ["occupied.tmp", "available.tmp"].into_iter();
        let staged = stage_with(&dir, "candidate", || names.next().unwrap().to_owned()).unwrap();
        assert_eq!(staged.name, "available.tmp");
        assert_eq!(dir.read_to_string("occupied.tmp").unwrap(), "keep");
        drop(staged);
        assert!(!dir.exists("available.tmp"));
    }

    #[test]
    fn oversized_and_read_only_config_are_untouched() {
        let (_temp, dir) = fixture();
        dir.write(CONFIG, "original").unwrap();
        assert!(matches!(
            replace(
                CODEX_LAYOUT,
                &dir,
                CONFIG,
                Some("original"),
                Some(&"x".repeat(MAX_CONFIG + 1)),
                MAX_CONFIG
            ),
            Err(Error::TooLarge)
        ));
        let mut permissions = dir.symlink_metadata(CONFIG).unwrap().permissions();
        let original = permissions.clone();
        permissions.set_readonly(true);
        dir.set_permissions(CONFIG, permissions).unwrap();
        let error = replace(
            CODEX_LAYOUT,
            &dir,
            CONFIG,
            Some("original"),
            Some("candidate"),
            MAX_CONFIG,
        );
        dir.set_permissions(CONFIG, original).unwrap();
        assert!(matches!(error, Err(Error::UnsafeFile)));
        assert_eq!(dir.read_to_string(CONFIG).unwrap(), "original");
    }

    #[cfg(unix)]
    #[test]
    fn links_never_select_config_backup_or_parent_paths() {
        let (temp, dir) = fixture();
        let path = temp.path().canonicalize().unwrap();
        dir.write("other", "private synthetic fixture").unwrap();
        std::os::unix::fs::symlink("other", path.join(CONFIG)).unwrap();
        std::os::unix::fs::symlink("absent", path.join(BACKUP)).unwrap();
        std::os::unix::fs::symlink(&path, path.join("home-link")).unwrap();
        assert!(matches!(
            read(&dir, CONFIG, MAX_CONFIG),
            Err(Error::UnsafeFile)
        ));
        assert!(matches!(
            read(&dir, BACKUP, MAX_BACKUP),
            Err(Error::UnsafeFile)
        ));
        assert!(open_home(&path.join("home-link"), false).is_err());
        assert_eq!(
            dir.read_to_string("other").unwrap(),
            "private synthetic fixture"
        );
    }
}
