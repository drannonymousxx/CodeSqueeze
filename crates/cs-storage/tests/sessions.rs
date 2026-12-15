use cs_storage::sessions::{Retention, Save};
use cs_storage::{Error, Store};
use rusqlite::Connection;
use std::{
    sync::{Arc, Barrier, atomic::AtomicBool},
    thread,
};

fn save<'a>(id: &'a str, revision: Option<&'a str>, now: i64) -> Save<'a> {
    Save {
        id,
        expected_revision: revision,
        payload: b"{\"note\":\"fixture\"}",
        sources: &[("src.rs", [7; 32])],
        retention: Retention {
            now,
            cutoff: now - 100,
            capacity: 2,
        },
    }
}

#[test]
fn upgrades_v2_and_expires_without_read_side_writes() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().canonicalize().unwrap().join("index");
    let mut store = Store::open(&path, b"checkout", true, true).unwrap();
    store
        .refresh(|snapshot| snapshot.record("src.rs", "fixture", &[7; 32]))
        .unwrap();
    drop(store);
    let db = Connection::open(&path).unwrap();
    db.execute_batch("DROP TABLE handoffs; PRAGMA user_version=2")
        .unwrap();
    let expired = Retention {
        now: 201,
        cutoff: 101,
        capacity: 2,
    };
    let reader = Store::open(&path, b"checkout", false, false).unwrap();
    assert!(reader.resume_session("old", expired).unwrap().is_none());
    assert_eq!(
        db.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
            .unwrap(),
        2
    );
    drop(reader);
    let mut writer = Store::open(&path, b"checkout", true, true).unwrap();
    assert_eq!(writer.search("fixture").unwrap(), ["src.rs"]);
    let cancel = AtomicBool::new(false);
    writer
        .save_session(save("old", None, 100), &cancel)
        .unwrap();
    writer
        .save_session(save("fresh", None, 180), &cancel)
        .unwrap();
    assert!(writer.resume_session("old", expired).unwrap().is_none());
    assert_eq!(
        db.query_row("SELECT count(*) FROM handoffs", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        2
    );
    writer.prune_sessions(expired).unwrap();
    assert_eq!(
        db.query_row("SELECT count(*) FROM handoffs", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert!(writer.resume_session("fresh", expired).unwrap().is_some());
}

#[test]
fn concurrent_revisions_and_cancelled_writes_never_publish_parts() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().canonicalize().unwrap().join("index");
    let mut store = Store::open(&path, b"checkout", true, true).unwrap();
    store
        .refresh(|snapshot| snapshot.record("src.rs", "fixture", &[7; 32]))
        .unwrap();
    let cancel = AtomicBool::new(false);
    let current = store
        .save_session(save("active", None, 100), &cancel)
        .unwrap();
    let barrier = Arc::new(Barrier::new(2));
    let results = thread::scope(|scope| {
        let launch = || {
            let barrier = Arc::clone(&barrier);
            let path = &path;
            let current = &current;
            let cancel = &cancel;
            scope.spawn(move || {
                let mut writer = Store::open(path, b"checkout", false, true).unwrap();
                barrier.wait();
                writer.save_session(save("active", Some(current), 101), cancel)
            })
        };
        let first = launch();
        let second = launch();
        [first.join().unwrap(), second.join().unwrap()]
    });
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    assert_eq!(
        results
            .iter()
            .filter(|r| matches!(r, Err(Error::Invalid(_))))
            .count(),
        1
    );
    let valid = save("active", None, 102).retention;
    let published = store.resume_session("active", valid).unwrap().unwrap();
    assert_ne!(published.revision, current);
    let cancelled = AtomicBool::new(true);
    assert!(
        store
            .save_session(save("active", Some(&published.revision), 102), &cancelled)
            .is_err()
    );
    assert!(
        store
            .forget_session("active", &published.revision, &cancelled)
            .is_err()
    );
    assert_eq!(
        store
            .resume_session("active", valid)
            .unwrap()
            .unwrap()
            .revision,
        published.revision
    );
    store
        .refresh(|snapshot| snapshot.record("src.rs", "changed", &[8; 32]))
        .unwrap();
    assert!(store.save_session(save("bad", None, 103), &cancel).is_err());
    assert!(store.resume_session("bad", valid).unwrap().is_none());
}
