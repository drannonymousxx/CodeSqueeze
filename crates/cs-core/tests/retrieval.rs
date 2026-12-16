use cs_core::{
    AppPaths, IndexError,
    project::Project,
    retrieval::{Request, Weights},
};
use std::{fs, io, path::Path, sync::atomic::AtomicBool};

static RUN: AtomicBool = AtomicBool::new(false);

fn fixture() -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("checkout");
    fs::create_dir(&root).unwrap();
    let project = Project::locate(
        &AppPaths {
            data_dir: dir.path().join("data"),
            config_file: dir.path().join("config"),
        },
        &root,
    )
    .unwrap();
    (dir, project)
}

fn request(task: &str) -> Request<'_> {
    Request {
        task,
        budget: 4096,
        continuation: None,
        weights: Weights::default(),
    }
}

fn put(root: &Path, path: &str, source: &str) {
    let target = root.join(path);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(target, source).unwrap();
}

#[test]
fn golden_definition_importer_and_test_outrank_lexical_noise() {
    let (dir, project) = fixture();
    let root = dir.path().join("checkout");
    let source = "// π\nexport function reconcileLedger() { return normalize(); }\nimport { normalize } from './normalizer';\n";
    put(&root, "ledger math.ts", source);
    put(
        &root,
        "normalizer.ts",
        "export function normalize() { return 4; }\n",
    );
    put(
        &root,
        "ledger.spec.ts",
        "import * as ledger from './ledger math';\nit('handles a missing entry', () => { ledger.reconcileLedger(); });\n",
    );
    put(
        &root,
        "notes.txt",
        "reconcileLedger reconcileLedger reconcileLedger\n",
    );
    let spec = request("reconcileLedger");
    let page = project.context(&spec, &RUN).unwrap();
    assert_eq!(page, project.context(&spec, &RUN).unwrap());
    assert_eq!(page.evidence[0].path, "ledger math.ts");
    let best = &page.evidence[0];
    assert_eq!(best.signals.exact_symbols, 1);
    assert!(best.syntax_boundary && best.parsed && best.truncated);
    assert_eq!(best.text, source[best.range.clone()]);
    let test = page
        .evidence
        .iter()
        .position(|e| e.path == "ledger.spec.ts")
        .unwrap();
    let noise = page
        .evidence
        .iter()
        .position(|e| e.path == "notes.txt")
        .unwrap();
    assert!(test < noise);
    assert!(page.evidence[test].signals.related_test);
    assert!(
        page.evidence
            .iter()
            .any(|e| e.path == "normalizer.ts" && e.signals.dependency)
    );
    assert!(!page.recommend_source);
}

#[test]
fn fitting_exact_declaration_beats_a_stronger_lexical_anchor_in_the_same_file() {
    let (dir, project) = fixture();
    let root = dir.path().join("checkout");
    let source = "fn other() { let _ = \"reconcile_λ invoice\"; }\nfn reconcile_λ() {}\n";
    put(&root, "ledger.rs", source);

    let page = project
        .context(&request("reconcile_λ invoice"), &RUN)
        .unwrap();
    let evidence = &page.evidence[0];
    let start = source.find("fn reconcile_λ").unwrap();
    assert!(evidence.syntax_boundary && evidence.parsed);
    assert_eq!(evidence.range, start..source.len() - 1);
    assert_eq!(evidence.text, "fn reconcile_λ() {}");
}

#[test]
fn budget_pages_are_deterministic_and_stale_handles_fail() {
    let (dir, project) = fixture();
    let root = dir.path().join("checkout");
    for path in ["α note.txt", "β note.txt", "γ note.txt"] {
        put(
            &root,
            path,
            &format!("receipt {path} {}\n", "🧾".repeat(30)),
        );
    }
    // Identical content under another key is suppressed across pages.
    fs::copy(root.join("α note.txt"), root.join("δ duplicate.txt")).unwrap();
    let mut spec = Request {
        budget: 64,
        ..request("receipt")
    };
    let first = project.context(&spec, &RUN).unwrap();
    assert_eq!(first.evidence[0].path, "α note.txt");
    assert!(first.used_bytes <= 64);
    assert!(!first.evidence[0].syntax_boundary);
    assert_eq!(first.used_bytes, first.evidence[0].text.len());
    assert!(first.recommend_source);
    let handle = first.continuation.as_deref().unwrap();
    spec.continuation = Some(handle);
    let second = project.context(&spec, &RUN).unwrap();
    assert_eq!(second, project.context(&spec, &RUN).unwrap());
    assert_eq!(second.evidence[0].path, "β note.txt");
    spec.continuation = second.continuation.as_deref();
    let third = project.context(&spec, &RUN).unwrap();
    assert_eq!(third.evidence[0].path, "γ note.txt");
    assert!(third.continuation.is_none());
    spec.continuation = Some(handle);
    put(&root, "α note.txt", "receipt revised\n");
    assert!(matches!(
        project.context(&spec, &RUN),
        Err(IndexError::Invalid(_))
    ));
}

#[test]
fn invalid_cancelled_and_empty_requests_are_distinct() {
    let (dir, project) = fixture();
    let spec = request("nothing");
    assert!(matches!(
        project.context(&spec, &AtomicBool::new(true)),
        Err(IndexError::Io(error)) if error.kind() == io::ErrorKind::Interrupted
    ));
    assert!(!dir.path().join("data").exists());
    for spec in [
        request("   !"),
        Request {
            budget: 63,
            ..request("nothing")
        },
        Request {
            budget: 32769,
            ..request("nothing")
        },
        Request {
            continuation: Some("../anything"),
            ..request("nothing")
        },
    ] {
        assert!(matches!(
            project.context(&spec, &RUN),
            Err(IndexError::Invalid(_))
        ));
    }
    let empty = project.context(&spec, &RUN).unwrap();
    assert_eq!(empty.indexed_files, 0);
    assert!(empty.evidence.is_empty() && empty.recommend_source);
}

#[test]
fn refresh_updates_hits_and_invalid_git_degrades() {
    let (dir, project) = fixture();
    let root = dir.path().join("checkout");
    put(&root, ".git", "broken");
    put(&root, "λ.go", "package example\n// kinetic receipt\n");
    put(&root, "vendor/hidden.txt", "receipt");
    let page = project.context(&request("kinetic receipt"), &RUN).unwrap();
    assert_eq!(page.indexed_files, 1);
    assert!(page.git_unavailable);
    assert_eq!(page.evidence[0].path, "λ.go");
    assert!(!page.evidence[0].parsed);
    put(&root, "λ.go", "package example\n// changed\n");
    assert!(
        project
            .context(&request("kinetic receipt"), &RUN)
            .unwrap()
            .evidence
            .is_empty()
    );
}

#[test]
fn capped_lexical_results_keep_the_hit_on_a_long_unicode_line() {
    let (dir, project) = fixture();
    let root = dir.path().join("checkout");
    for i in 0..20 {
        put(
            &root,
            &format!("{i:02}.txt"),
            &format!("{} LANTERN {i} {}\n", "🌿İ".repeat(100), "x".repeat(100)),
        );
    }
    let page = project
        .context(
            &Request {
                budget: 64,
                ..request("lantern")
            },
            &RUN,
        )
        .unwrap();
    assert!(page.candidates_limited);
    assert_eq!(page.evidence.len(), 1);
    assert!(page.used_bytes <= 64);
    assert!(page.evidence[0].text.contains("LANTERN"));
    assert!(page.evidence[0].range.start > 0);
    assert!(page.continuation.is_some());
}

#[test]
fn tight_page_preserves_a_later_declaration_and_continues_to_its_body() {
    let (dir, project) = fixture();
    let root = dir.path().join("checkout");
    let source = concat!(
        "from sensors import read_sensor\n\n",
        "def filter_temperature(value):\n",
        "    return read_sensor(value) + len('🌡️ temperature')\n",
    );
    put(&root, "temperature.py", source);
    put(
        &root,
        "sensors.py",
        "def read_sensor(value):\n    return value + 100\n",
    );
    let mut spec = Request {
        budget: 90,
        ..request("read_sensor temperature")
    };
    let page = project.context(&spec, &RUN).unwrap();
    assert_eq!(page, project.context(&spec, &RUN).unwrap());
    assert_eq!(page.evidence[0].path, "sensors.py");
    let declaration = &page.evidence[1];
    assert_eq!(declaration.path, "temperature.py");
    assert_eq!(declaration.text, "def filter_temperature(value):");
    assert_eq!(declaration.text, source[declaration.range.clone()]);
    assert!(declaration.truncated && !declaration.syntax_boundary);
    assert_eq!(
        page.used_bytes,
        page.evidence.iter().map(|e| e.text.len()).sum::<usize>()
    );
    assert!(page.used_bytes <= spec.budget);

    spec.continuation = Some(page.continuation.as_deref().unwrap());
    let next = project.context(&spec, &RUN).unwrap();
    let body = &next.evidence[0];
    assert_eq!(body.path, declaration.path);
    assert_eq!(body.text, source[body.range.clone()]);
    assert!(body.text.len() > declaration.text.len());
    assert_ne!(next.continuation, page.continuation);
}

#[cfg(unix)]
#[test]
fn bounded_evidence_reader_refuses_symlink_and_parent_escape() {
    let (dir, _) = fixture();
    let root = dir.path().join("checkout");
    put(dir.path(), "outside/private", "restricted");
    std::os::unix::fs::symlink(dir.path().join("outside"), root.join("link")).unwrap();
    std::os::unix::fs::symlink(dir.path().join("outside/private"), root.join("file")).unwrap();
    let sources = cs_index::Sources::open(&root.canonicalize().unwrap()).unwrap();
    assert!(sources.read("link/private").is_err());
    assert!(sources.read("../outside/private").is_err());
    assert!(sources.read("file").unwrap().is_none());
}
