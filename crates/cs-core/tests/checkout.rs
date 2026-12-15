use cs_core::{AppPaths, IndexError, project::Project};
use std::{fs, sync::atomic::AtomicBool};
use tempfile::tempdir;

#[test]
fn cancelled_first_scan_and_cancelled_refresh_have_distinct_read_states() {
    let f = tempdir().unwrap();
    let root = f.path().join("checkout");
    fs::create_dir(&root).unwrap();
    let paths = AppPaths {
        config_file: f.path().join("config"),
        data_dir: f.path().join("data"),
    };
    let p = Project::locate(&paths, &root).unwrap();
    fs::write(root.join("one"), "old").unwrap();
    let cancelled = AtomicBool::new(true);
    assert!(p.index_with_cancel(&cancelled).is_err());
    assert!(p.search("old").is_err());
    p.index().unwrap();
    fs::write(root.join("one"), "new").unwrap();
    assert!(p.index_with_cancel(&cancelled).is_err());
    assert_eq!(p.search("old").unwrap(), ["one"]);
}

#[test]
fn overlapping_data_path_is_rejected_before_creation() {
    let f = tempdir().unwrap();
    let paths = AppPaths {
        config_file: f.path().join("config"),
        data_dir: f.path().join("new").join("data"),
    };
    assert!(Project::locate(&paths, f.path()).is_err());
    assert!(!f.path().join("new").exists());
}

#[test]
fn hostile_checkout_exclusions_are_repeatable_and_depth_failure_keeps_the_snapshot() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("checkout");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("café source.py"), "def café(\n# fixtureterm\n").unwrap();
    fs::write(root.join("assets.bin"), b"fixtureterm\0").unwrap();
    fs::write(root.join("bad-encoding.txt"), b"fixtureterm\xff").unwrap();
    fs::write(root.join("large.txt"), vec![b'x'; 1024 * 1024 + 1]).unwrap();
    fs::create_dir(root.join("vendor")).unwrap();
    fs::write(root.join("vendor/third-party.py"), "fixtureterm").unwrap();
    #[cfg(unix)]
    {
        fs::write(dir.path().join("outside.txt"), "fixtureterm").unwrap();
        std::os::unix::fs::symlink(".", root.join("cycle")).unwrap();
        std::os::unix::fs::symlink("../outside.txt", root.join("redirect.txt")).unwrap();
    }
    let project = Project::locate(
        &AppPaths {
            config_file: dir.path().join("config"),
            data_dir: dir.path().join("data"),
        },
        &root,
    )
    .unwrap();
    let (stats, first) = project.index().unwrap();
    assert_eq!((stats.files, first.changed), (1, 1));
    let (_, repeat) = project.index().unwrap();
    assert_eq!((repeat.changed, repeat.removed, repeat.analyzed), (0, 0, 0));
    assert_eq!(project.search("fixtureterm").unwrap(), ["café source.py"]);

    let deep = (0..65).fold(root.join("deep"), |path, _| path.join("d"));
    fs::create_dir_all(deep).unwrap();
    fs::write(root.join("café source.py"), "changedterm").unwrap();
    assert!(
        matches!(project.index(), Err(IndexError::Io(e)) if e.kind() == std::io::ErrorKind::QuotaExceeded)
    );
    assert_eq!(project.search("fixtureterm").unwrap(), ["café source.py"]);
    assert!(project.search("changedterm").unwrap().is_empty());
}

#[cfg(unix)]
#[test]
fn a_relocated_data_directory_is_rejected_before_initialization() {
    use std::os::unix::fs::symlink;

    let dir = tempdir().unwrap();
    let root = dir.path().join("checkout");
    let data = dir.path().join("data");
    let other = dir.path().join("other");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&other).unwrap();
    let project = Project::locate(
        &AppPaths {
            config_file: dir.path().join("config"),
            data_dir: data.clone(),
        },
        &root,
    )
    .unwrap();
    symlink(&other, data).unwrap();
    assert!(matches!(project.index(), Err(IndexError::Invalid(_))));
    assert_eq!(fs::read_dir(other).unwrap().count(), 0);
}
