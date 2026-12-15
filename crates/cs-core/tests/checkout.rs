use cs_core::{AppPaths, project::Project};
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
