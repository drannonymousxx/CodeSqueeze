use cs_storage::{Error, Store};
use rusqlite::Connection;
use std::{
    sync::{Arc, Barrier},
    thread,
};
use tempfile::tempdir;

#[test]
fn migration_is_atomic_and_refuses_foreign_or_future_state() {
    let dir = tempdir().unwrap();
    // On macOS, the temporary directory may be reached through /var.
    // Match the application's canonical data path before opening with NOFOLLOW.
    let base = dir.path().canonicalize().unwrap();
    let db = base.join("state");
    drop(Store::open(&db, b"a", true, true).unwrap());
    let raw = Connection::open(&db).unwrap();
    assert_eq!(
        raw.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        cs_storage::SCHEMA_VERSION
    );
    drop(Store::open(&db, b"a", true, true).unwrap());
    assert!(matches!(
        Store::open(&db, b"b", true, true),
        Err(Error::Incompatible)
    ));
    raw.execute_batch("PRAGMA user_version=99").unwrap();
    assert!(matches!(
        Store::open(&db, b"a", true, true),
        Err(Error::Incompatible)
    ));
    assert_eq!(
        raw.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        99
    );
    let foreign = base.join("foreign");
    let other = Connection::open(&foreign).unwrap();
    other
        .execute_batch("CREATE TABLE keep_me(x); INSERT INTO keep_me VALUES(42)")
        .unwrap();
    assert!(Store::open(&foreign, b"a", true, true).is_err());
    assert_eq!(
        other
            .query_row("SELECT x FROM keep_me", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        42
    );
    let invalid = dir.path().join("corrupt");
    std::fs::write(&invalid, b"invalid database").unwrap();
    assert!(Store::open(&invalid, b"a", true, true).is_err());
    assert_eq!(std::fs::read(invalid).unwrap(), b"invalid database");
}

#[test]
fn failed_refresh_preserves_committed_search_and_next_retry() {
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap().join("state");
    let mut store = Store::open(&path, b"a", true, true).unwrap();
    store
        .refresh(|s| s.record("z.rs", "old term", &[1; 32]))
        .unwrap();
    let failure = store.refresh(|s| {
        s.record("z.rs", "new term", &[2; 32])?;
        let reader = Store::open(&path, b"a", false, false)?;
        assert_eq!(reader.search("old")?, ["z.rs"]);
        Err::<(), _>(Error::Invalid("cancelled"))
    });
    assert!(failure.is_err());
    assert_eq!(store.search("old").unwrap(), ["z.rs"]);
    assert!(store.search("new").unwrap().is_empty());
    let (_, delta) = store
        .refresh(|s| s.record("z.rs", "new term", &[2; 32]))
        .unwrap();
    assert_eq!(delta.changed, 1);
    drop(store);
    assert_eq!(
        Store::open(&path, b"a", false, false)
            .unwrap()
            .search("new")
            .unwrap(),
        ["z.rs"]
    );
}

#[test]
fn concurrent_initialization_and_writers_publish_whole_snapshots() {
    let dir = tempdir().unwrap();
    let db = dir.path().canonicalize().unwrap().join("db");
    let barrier = Arc::new(Barrier::new(2));
    thread::scope(|scope| {
        for name in ["one", "two"] {
            let barrier = barrier.clone();
            let db = &db;
            scope.spawn(move || {
                barrier.wait();
                let mut store = Store::open(db, b"root", true, true).unwrap();
                store
                    .refresh(|s| s.record(name, "shared", &[9; 32]))
                    .unwrap();
            });
        }
    });
    let paths = Store::open(&db, b"root", false, false)
        .unwrap()
        .search("shared")
        .unwrap();
    assert!(paths == ["one"] || paths == ["two"]);
}

#[test]
fn upgrade_from_v1_preserves_search_and_backfills_once() {
    let dir = tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap().join("old.sqlite");
    let db = Connection::open(&path).unwrap();
    db.execute_batch(include_str!("../src/v1.sql")).unwrap();
    db.execute_batch(
        "PRAGMA application_id=0x4353515a; PRAGMA user_version=1;
        INSERT INTO project VALUES(1,x'61',1);
        INSERT INTO files VALUES(1,'lib.rs',zeroblob(32),12);
        INSERT INTO terms(rowid,body) VALUES(1,'fn old() {}');",
    )
    .unwrap();
    drop(db);
    let mut reader = Store::open(&path, b"a", false, false).unwrap();
    assert_eq!(reader.search("old").unwrap(), ["lib.rs"]);
    assert!(reader.structure("lib.rs", |_, _| vec![]).is_err());
    drop(reader);
    let mut writer = Store::open(&path, b"a", true, true).unwrap();
    for expected in [1, 0] {
        let (_, delta) = writer
            .refresh(|s| s.record("lib.rs", "fn old() {}", &[0; 32]))
            .unwrap();
        assert_eq!(delta.changed, 0);
        assert_eq!(delta.analyzed, expected);
        assert_eq!(writer.search("old").unwrap(), ["lib.rs"]);
    }
}

#[test]
fn failed_later_migration_rolls_back_schema_and_fts() {
    let dir = tempdir().unwrap();
    let path = dir
        .path()
        .canonicalize()
        .unwrap()
        .join("interrupted.sqlite");
    let db = Connection::open(&path).unwrap();
    db.execute_batch(include_str!("../src/v1.sql")).unwrap();
    db.execute_batch(
        "PRAGMA application_id=0x4353515a; PRAGMA user_version=1;
         INSERT INTO project VALUES(1,x'61',1);
         INSERT INTO files VALUES(1,'lib.rs',zeroblob(32),12);
         INSERT INTO terms(rowid,body) VALUES(1,'fn retained() {}');
         CREATE TABLE handoffs(keep INTEGER); INSERT INTO handoffs VALUES(7);",
    )
    .unwrap();
    assert!(Store::open(&path, b"a", true, true).is_err());
    assert_eq!(
        db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM sqlite_schema WHERE name='facts'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
    assert_eq!(
        db.query_row("SELECT keep FROM handoffs", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        7
    );
    assert_eq!(
        Store::open(&path, b"a", false, false)
            .unwrap()
            .search("retained")
            .unwrap(),
        ["lib.rs"]
    );
}

#[test]
fn process_exit_during_refresh_recovers_the_last_commit() {
    const CHILD_DIR: &str = "CONTEXTSQUEEZE_TEST_REFRESH_EXIT_DIR";
    if let Some(directory) = std::env::var_os(CHILD_DIR) {
        let path = std::path::PathBuf::from(directory).join("state.sqlite");
        let mut store = Store::open(&path, b"fixture", false, true).unwrap();
        store
            .refresh::<()>(|snapshot| {
                snapshot.record("source.rs", "discarded", &[2; 32])?;
                // Exit before SQLite can run any transaction destructor.
                std::process::exit(71);
            })
            .unwrap();
        return;
    }

    let dir = tempdir().unwrap();
    let directory = dir.path().canonicalize().unwrap();
    let path = directory.join("state.sqlite");
    let mut store = Store::open(&path, b"fixture", true, true).unwrap();
    store
        .refresh(|snapshot| snapshot.record("source.rs", "committed", &[1; 32]))
        .unwrap();
    drop(store);
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "process_exit_during_refresh_recovers_the_last_commit",
        ])
        .env(CHILD_DIR, directory)
        .output()
        .unwrap();
    assert_eq!(
        child.status.code(),
        Some(71),
        "{}",
        String::from_utf8_lossy(&child.stdout)
    );
    let mut store = Store::open(&path, b"fixture", false, true).unwrap();
    assert_eq!(store.search("committed").unwrap(), ["source.rs"]);
    assert!(store.search("discarded").unwrap().is_empty());
    store
        .refresh(|snapshot| snapshot.record("source.rs", "retried", &[3; 32]))
        .unwrap();
    assert_eq!(store.search("retried").unwrap(), ["source.rs"]);
}
