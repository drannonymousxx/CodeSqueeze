use cs_benchmark::{AgentExchange, Corpus, SOURCE, corpus_hash};
use serde_json::{Value, json};
use std::{fs, process::Command};

#[test]
fn version_is_available_without_running_a_corpus() {
    let executable = env!("CARGO_BIN_EXE_cs-benchmark");
    let version = Command::new(executable).arg("--version").output().unwrap();
    assert!(version.status.success());
    assert_eq!(
        version.stdout,
        format!("cs-benchmark {}\n", env!("CARGO_PKG_VERSION")).as_bytes()
    );
    let invalid = Command::new(executable).arg("--unknown").output().unwrap();
    assert_eq!(invalid.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("Usage:"));
}

fn manifest() -> Value {
    serde_json::from_str(SOURCE).unwrap()
}

#[test]
fn manifest_rejects_versions_unknown_fields_paths_and_ground_truth_drift() {
    assert!(Corpus::parse(SOURCE).is_ok());
    assert_eq!(corpus_hash().len(), 64);
    for mutation in [
        ("/schema_version", json!(99)),
        ("/trials", json!(255)),
        ("/budgets/0", json!(0)),
        ("/repositories/0/files/0/path", json!("../escaped.py")),
        ("/repositories/0/files/0/path", json!("CON.py")),
        ("/repositories/0/files/0/path", json!("C:\\secret.py")),
        ("/compression/0/copies", json!(usize::MAX)),
        (
            "/retrieval/0/evidence/0/contains",
            json!("unverifiable excerpt"),
        ),
    ] {
        let mut value = manifest();
        *value.pointer_mut(mutation.0).unwrap() = mutation.1;
        assert!(Corpus::parse(&value.to_string()).is_err(), "{}", mutation.0);
    }
    let mut value = manifest();
    value["command"] = json!("must never execute");
    assert!(Corpus::parse(&value.to_string()).is_err());
    assert!(Corpus::parse("{\"schema_version\":").is_err());
}

#[test]
fn model_exchange_grades_answers_and_retains_distinct_failure_classes() {
    let corpus = Corpus::parse(SOURCE).unwrap();
    let mut raw = json!({
        "schema_version":1, "corpus_blake3":corpus_hash(), "experiment_blake3":"a".repeat(64),
        "trials":[
            {"task":"delivery-trace","mode":"baseline","trial":1,"outcome":"answered",
             "answer":{"source":"pricing.py","value":8},"input_tokens_reported":31},
            {"task":"delivery-trace","mode":"contextsqueeze","trial":1,"outcome":"answered",
             "answer":{"source":"/home/private/SECRET","value":8},"input_tokens_estimated":12},
            {"task":"delivery-trace","mode":"baseline","trial":2,"outcome":"timeout"},
            {"task":"delivery-trace","mode":"contextsqueeze","trial":2,"outcome":"infrastructure_failure"},
            {"task":"billing-trace","mode":"competitor","trial":1,"outcome":"no_answer"}
        ]
    });
    let exchange: AgentExchange = serde_json::from_value(raw.clone()).unwrap();
    let report = exchange.grade(&corpus).unwrap();
    let value = serde_json::to_value(&report).unwrap();
    let rendered = report.markdown();
    assert!(!value.to_string().contains("SECRET") && !rendered.contains("SECRET"));
    let trials = value["trials"].as_array().unwrap();
    assert!(
        trials
            .iter()
            .any(|r| r["status"] == "success" && r["metrics"]["input_tokens_reported"] == 31)
    );
    assert!(trials.iter().any(|r| r["status"] == "partial"
        && r["metrics"]["input_tokens_estimated"] == 12
        && r["metrics"]["input_tokens_reported"].is_null()));
    assert!(
        trials
            .iter()
            .any(|r| r["status"] == "timeout" && r["metrics"]["task_success"].is_null())
    );
    assert!(
        trials
            .iter()
            .any(|r| r["status"] == "infrastructure_failure"
                && r["metrics"]["task_success"].is_null())
    );
    assert!(
        trials
            .iter()
            .any(|r| r["status"] == "failure" && r["metrics"]["task_success"] == false)
    );
    raw["schema_version"] = json!(2);
    assert!(
        serde_json::from_value::<AgentExchange>(raw)
            .unwrap()
            .grade(&corpus)
            .is_err()
    );
}

#[test]
fn isolated_worker_resets_repository_and_reports_repeatable_evidence() {
    let parent = tempfile::Builder::new()
        .prefix("phase 12 é")
        .tempdir()
        .unwrap();
    let worker = env!("CARGO_BIN_EXE_cs-benchmark");
    // Index 5 is the first retrieval task at its smallest budget.
    let run = || {
        let output = Command::new(worker)
            .args(["--worker", "5", "contextsqueeze"])
            .arg(parent.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "worker failed: {:?}",
            output.status.code()
        );
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(fs::read_dir(parent.path()).unwrap().count(), 0);
        result
    };
    let first = run();
    let second = run();
    let commit = first["repository_commit"].as_str().unwrap();
    assert_eq!(commit.len(), 40);
    assert_eq!(first["repository_commit"], second["repository_commit"]);
    for key in [
        "context_bytes",
        "found_items",
        "recall",
        "first_relevant_rank",
    ] {
        assert_eq!(first["metrics"][key], second["metrics"][key]);
    }
    assert!(
        first["metrics"]["context_bytes"]
            .as_u64()
            .is_some_and(|n| n <= 256)
    );
    assert!(first["metrics"]["input_tokens_reported"].is_null());
}
