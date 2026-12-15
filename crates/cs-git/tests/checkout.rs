use cs_git::{Error, MAX_COMMITS, inspect};
use git2::{Oid, Repository, Signature};
use std::{fs, path::Path, sync::atomic::AtomicBool};
use tempfile::tempdir;

static ACTIVE: AtomicBool = AtomicBool::new(false);

fn stage(repo: &Repository, name: &str, content: &str) {
    let path = repo.workdir().unwrap().join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(Path::new(name)).unwrap();
    index.write().unwrap();
}

fn commit(repo: &Repository) -> Oid {
    let tree = repo
        .find_tree(repo.index().unwrap().write_tree().unwrap())
        .unwrap();
    let parent = repo.head().ok().map(|r| r.peel_to_commit().unwrap());
    let sig = Signature::now("Fixture", "fixture@example.invalid").unwrap();
    repo.commit(
        Some("HEAD"),
        &sig,
        &sig,
        "private message",
        &tree,
        &parent.iter().collect::<Vec<_>>(),
    )
    .unwrap()
}

#[test]
fn ordinary_directory_unborn_and_detached_head() {
    let dir = tempdir().unwrap();
    assert!(inspect(dir.path(), &ACTIVE).unwrap().is_none());
    let repo = Repository::init(dir.path()).unwrap();
    repo.set_head("refs/heads/topic").unwrap();
    stage(&repo, "src/file", "one");
    let snapshot = inspect(dir.path(), &ACTIVE).unwrap().unwrap();
    assert_eq!(snapshot.branch.as_deref(), Some("topic"));
    assert!(snapshot.head.is_none() && snapshot.history.revisions.is_empty());
    assert_eq!(snapshot.changes[0].staged, Some("added"));
    assert!(inspect(&dir.path().join("src"), &ACTIVE).unwrap().is_none());
    let oid = commit(&repo);
    repo.set_head_detached(oid).unwrap();
    let snapshot = inspect(dir.path(), &ACTIVE).unwrap().unwrap();
    assert!(snapshot.branch.is_none() && snapshot.changes.is_empty());
    assert_eq!(snapshot.head, Some(oid.to_string()));
}

#[test]
fn both_diff_sides_ignored_untracked_deletions_and_cochanges() {
    let d = tempdir().unwrap();
    let repo = Repository::init(d.path()).unwrap();
    stage(&repo, ".gitignore", "*.tmp\n");
    for content in ["first", "second"] {
        stage(&repo, "src/λ.rs", content);
        stage(&repo, "tests/test file", content);
        commit(&repo);
    }
    stage(&repo, "src/λ.rs", "stage");
    fs::write(d.path().join("src/λ.rs"), "working tree").unwrap();
    fs::remove_file(d.path().join("tests/test file")).unwrap();
    fs::write(d.path().join("extra"), "private content").unwrap();
    fs::write(d.path().join("ignore.tmp"), "ignored").unwrap();
    let index = fs::read(repo.path().join("index")).unwrap();
    let s = inspect(d.path(), &ACTIVE).unwrap().unwrap();
    assert_eq!(fs::read(repo.path().join("index")).unwrap(), index);
    assert_eq!(s.changes.len(), 3);
    let find = |name: &str| s.changes.iter().find(|c| c.path == name).unwrap();
    assert_eq!(find("extra").unstaged, Some("untracked"));
    assert_eq!(find("src/λ.rs").staged, Some("modified"));
    assert_eq!(find("src/λ.rs").unstaged, Some("modified"));
    assert_eq!(find("tests/test file").unstaged, Some("deleted"));
    assert_eq!(
        s.history.pairs[&("src/λ.rs".into(), "tests/test file".into())],
        2
    );
    assert_eq!(
        s.history.revisions[0].paths,
        ["src/λ.rs", "tests/test file"]
    );
    assert!(!s.history.incomplete);
    assert!(!format!("{s:?}").contains("private"));
}

#[test]
fn history_and_pair_limits_are_enforced() {
    let d = tempdir().unwrap();
    let repo = Repository::init(d.path()).unwrap();
    for i in 0..129 {
        stage(&repo, &format!("f{i}"), "first");
    }
    commit(&repo);
    let history = inspect(d.path(), &ACTIVE).unwrap().unwrap().history;
    assert!(history.incomplete && history.pairs.is_empty());
    assert_eq!(history.revisions[0].paths.len(), 128);
    for i in 0..33 {
        stage(&repo, &format!("f{i}"), "second");
    }
    commit(&repo);
    assert_eq!(
        inspect(d.path(), &ACTIVE)
            .unwrap()
            .unwrap()
            .history
            .broad_changes,
        1
    );
    for i in 0..MAX_COMMITS {
        stage(&repo, "key", &i.to_string());
        commit(&repo);
    }
    let h = inspect(d.path(), &ACTIVE).unwrap().unwrap().history;
    assert!(h.incomplete);
    assert_eq!(h.revisions.len(), MAX_COMMITS);
    assert!(h.revisions.iter().all(|r| r.paths == ["key"]));
    assert!(matches!(
        inspect(d.path(), &AtomicBool::new(true)),
        Err(Error::Cancelled)
    ));
}

#[test]
fn linked_worktree_uses_its_own_head_and_index() {
    let d = tempdir().unwrap();
    let root = d.path().join("main");
    let repo = Repository::init(&root).unwrap();
    stage(&repo, "file", "main");
    commit(&repo);
    let linked = d.path().join("other");
    repo.worktree("topic", &linked, None).unwrap();
    fs::write(linked.join("file"), "linked edit").unwrap();
    let s = inspect(&linked, &ACTIVE).unwrap().unwrap();
    assert_eq!(s.branch.as_deref(), Some("topic"));
    assert_eq!(s.changes[0].unstaged, Some("modified"));
    assert!(inspect(&root, &ACTIVE).unwrap().unwrap().changes.is_empty());
}

#[test]
fn malformed_marker_returns_a_redacted_error() {
    let d = tempdir().unwrap();
    fs::write(d.path().join(".git"), "private data").unwrap();
    let error = inspect(d.path(), &ACTIVE).unwrap_err();
    assert!(!error.to_string().contains("private"));
}

#[test]
fn a_large_binary_rename_is_file_level_evidence() {
    let dir = tempdir().unwrap();
    let repo = Repository::init(dir.path()).unwrap();
    let original = dir.path().join("old blob.dat");
    fs::write(&original, [0; 1024 * 1024]).unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(Path::new("old blob.dat")).unwrap();
    index.write().unwrap();
    commit(&repo);
    fs::rename(&original, dir.path().join("new blob.dat")).unwrap();

    let snapshot = inspect(dir.path(), &ACTIVE).unwrap().unwrap();
    let changes: Vec<_> = snapshot
        .changes
        .iter()
        .map(|change| (change.path.as_str(), change.unstaged))
        .collect();
    assert_eq!(
        changes,
        [
            ("new blob.dat", Some("untracked")),
            ("old blob.dat", Some("deleted"))
        ]
    );
    assert_eq!(snapshot.history.revisions[0].paths, ["old blob.dat"]);
}
