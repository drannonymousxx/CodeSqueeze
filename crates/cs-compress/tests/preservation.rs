use cs_compress::{
    Error, Format, MAX_BUDGET, MAX_INPUT_BYTES, MIN_BUDGET, Options, Segment, compress,
};
use serde_json::Value;

fn run(text: &str, format: Format, budget: usize) -> cs_compress::Report {
    compress(text.as_bytes(), Options { format, budget }).unwrap()
}

fn require(body: &str, fragments: &[&str]) {
    for fragment in fragments {
        assert!(
            body.contains(fragment),
            "did not retain {fragment:?} in:\n{body}"
        );
    }
}

const FAILURE: &str = include_str!("fixtures/failure.txt");
const LINT: &str = include_str!("fixtures/lint.txt");
const STACK: &str = include_str!("fixtures/stack.txt");

#[test]
fn logs_keep_errors_at_start_middle_and_end_and_count_exact_repeats() {
    let chatter = "2026-01-02 08:12 INFO refreshing cached permissions\n";
    let warning = "[WARN] disk is close to capacity\n";
    let source = format!(
        "ERROR initial connection failed\n{}{}[ERROR] transaction denied\n{}FATAL shutdown failed\n",
        chatter.repeat(200),
        warning.repeat(35),
        chatter.repeat(140)
    );
    let report = run(&source, Format::Log, 1024);
    require(
        &report.body,
        &[
            "ERROR initial connection failed",
            "[WARN] disk is close to capacity",
            "[ERROR] transaction denied",
            "FATAL shutdown failed",
            "199 identical lines omitted",
            "34 identical lines omitted",
            "139 identical lines omitted",
        ],
    );
    assert_eq!(report.repeated_lines, 372);
    assert_eq!(report.items_omitted, 0);
    assert!(!report.truncated && !report.critical_truncated);
}

#[test]
fn unique_progress_is_budgeted_without_erasing_error_context() {
    let steps: String = (0..700)
        .map(|n| format!("INFO [{n}] sync complete\n"))
        .collect();
    let input = format!(
        "starting sync\n{steps}read lock at checkoutWithSpace\nERROR lock denied\nrequest id e9-1\n{steps}stopped\n"
    );
    let report = run(&input, Format::Log, 650);
    require(
        &report.body,
        &[
            "read lock at checkoutWithSpace",
            "ERROR lock denied",
            "request id e9-1",
            "starting sync",
            "stopped",
            "[ContextSqueeze: lines omitted]",
        ],
    );
    assert!(report.truncated && !report.critical_truncated);
    let retained = report
        .segments
        .iter()
        .filter_map(|segment| match segment {
            Segment::Retained { lines, .. } => Some(lines.len()),
            _ => None,
        })
        .sum::<usize>();
    assert_eq!(
        retained + report.items_omitted + report.repeated_lines,
        report.input_lines
    );
}

#[test]
fn passing_tests_keep_the_run_summary() {
    let passing: String = (0..6000)
        .map(|n| format!("test checkout_{n} ... ok\n"))
        .collect();
    let report = run(
        &format!("running 6000 tests\n{passing}test result: ok. 6000 passed; 0 failed\n"),
        Format::Auto,
        600,
    );
    assert_eq!(report.format, Format::Test);
    require(
        &report.body,
        &[
            "running 6000 tests",
            "test result: ok. 6000 passed; 0 failed",
        ],
    );
    assert!(!report.critical_truncated);
}

#[test]
fn failures_keep_test_names_assertions_locations_and_status() {
    let passing: String = (0..200)
        .map(|n| format!("test unrelated_{n} ... ok\n"))
        .collect();
    let failure = FAILURE.replace("\r\n", "\n");
    let input = failure.replacen(
        "running 201 tests\n",
        &format!("running 201 tests\n{passing}"),
        1,
    );
    let report = run(&input, Format::Test, 1000);
    require(
        &report.body,
        &[
            "test cache::rotation ... FAILED",
            "src/cache.rs:119:9",
            "assertion `left == right` failed",
            "left: [\"stale\", \"enabled\"]",
            "right: [\"rotated\", \"enabled\"]",
            "200 passed; 1 failed",
            "exit code: 101",
        ],
    );
    assert!(!report.critical_truncated);
}

#[test]
fn pytest_and_go_failures_keep_structural_evidence() {
    let output = format!(
        "{}___ test_receipt ___\nE   AssertionError: expected two items\nE       assert 1 == 2\ncheckout/test_receipt.py:42: AssertionError\n=== 1 failed, 180 passed ===\n",
        "building temporary fixture not part of the failure\n".repeat(180)
    );
    let test = run(&output, Format::Test, 700);
    require(
        &test.body,
        &[
            "test_receipt",
            "AssertionError: expected two items",
            "assert 1 == 2",
            "test_receipt.py:42",
            "1 failed, 180 passed",
        ],
    );
    let stack = format!(
        "panic: worker stopped\n{}goroutine 7 [running]:\nmain.receipt()\n    C:\\checkout\\receipt.go:43 +0x18\n",
        "    at middleware.repeated (router.js:8:3)\n".repeat(500)
    );
    let trace = run(&stack, Format::StackTrace, 700);
    require(
        &trace.body,
        &[
            "panic: worker stopped",
            "goroutine 7 [running]",
            "main.receipt()",
            "receipt.go:43 +0x18",
        ],
    );
    assert!(!test.critical_truncated && !trace.critical_truncated);
}

#[test]
fn diagnostic_blocks_keep_codes_locations_source_and_fixes() {
    let error = LINT.replace("\r\n", "\n").trim_end().to_owned() + "\n";
    let warning = "src/sync.rs:5:4: warning: dead assignment [unused_value]\n";
    let input = format!(
        "{}{}{}",
        warning.repeat(50),
        error.repeat(8),
        error
            .replace("E0308", "E0425")
            .replace("src/engine.rs:17:9", "src/queue.rs:41:8")
    );
    let report = run(&input, Format::Lint, 1200);
    require(
        &report.body,
        &[
            "warning: dead assignment [unused_value]",
            "error[E0308]",
            "error[E0425]",
            "src/engine.rs:17:9",
            "src/queue.rs:41:8",
            "expected u32, found &str",
            "help: use a numeric value",
            "17 +     let count: u32 = 2;",
            "7 block copies",
        ],
    );
    assert!(report.repeated_lines > 50 && !report.critical_truncated);
}

#[test]
fn traces_keep_causes_project_frames_and_counts() {
    let stack = STACK.replace("\r\n", "\n").replacen(
        "  File \"/framework/poll.py\", line 311, in run_loop\n",
        &"  File \"/framework/poll.py\", line 311, in run_loop\n".repeat(20_000),
        1,
    );
    let report = run(&stack, Format::StackTrace, 1024);
    require(
        &report.body,
        &[
            "Traceback (most recent call last):",
            "19",
            "identical lines omitted",
            "checkout with spaces/éngine.py",
            "line 17",
            "LookupError: missing receipt",
            "direct cause",
            "RuntimeError: unable to process settlement",
        ],
    );
    assert_eq!(report.repeated_lines, 19_999);
    assert!(!report.critical_truncated);
}

#[test]
fn recursive_frame_cycles_keep_one_complete_cycle() {
    let cycle = "    at app.request (app.ts:24:6)\n    at app.retry (retry.ts:11:2)\n";
    let input = format!(
        "Error: too many attempts\n{}Caused by: Error: deadline\n",
        cycle.repeat(900)
    );
    let result = run(&input, Format::StackTrace, 512);
    require(
        &result.body,
        &[cycle, "899 block copies", "Caused by: Error: deadline"],
    );
    assert_eq!(result.repeated_lines, 1798);
    assert!(!result.critical_truncated);
}

#[test]
fn dense_failures_keep_separated_evidence_and_flag_budget_loss() {
    for (format, prefix) in [
        (Format::Test, "FAIL checkout_"),
        (Format::Lint, "error[E0001]: invalid row "),
        (Format::StackTrace, "    at app.main (checkout.js:"),
    ] {
        let source: String = (0..5000).map(|n| format!("{prefix}{n}\n")).collect();
        let report = run(&source, format, 450);
        assert!(report.truncated && report.critical_truncated);
        assert!(report.body.contains(&format!("{prefix}0")));
        assert!(report.body.contains(&format!("{prefix}4999")));
        assert!(report.output_bytes() <= 450);
    }
}

#[test]
fn small_json_and_text_remain_faithful() {
    let input = r#"{"files":[{"id":"é","number":12345678901234567890123456789012345}],"ok":true}"#;
    let json = run(input, Format::Auto, 1024);
    assert_eq!(json.format, Format::Json);
    assert_eq!(json.body, input);
    assert!(!json.truncated);
    assert_eq!(run("a\n\nb", Format::Log, 256).body, "a\n\nb");
    assert_eq!(run("", Format::Auto, 256).output_lines, 0);
}

#[test]
fn json_projection_keeps_nested_failure_records_and_counts() {
    let ready = r#"{"status":"ready","id":"poll"},"#.repeat(15_000);
    let special = r#"{"status":"failed","id":"receipt-43","file":"checkout/é.rs","line":12,"message":"checksum mismatch","sequence":123456789012345678901234567890}"#;
    let input = format!("{{\"records\":[{ready}{special}]}}");
    let report = run(&input, Format::Json, 1024);
    let value: Value = serde_json::from_str(&report.body).unwrap();
    let metadata = &value["$contextsqueeze"];
    assert_eq!(metadata["root_type"], "object");
    assert_eq!(metadata["root_items"], 1);
    assert_eq!(metadata["items_omitted"], 1);
    assert!(!report.critical_truncated);
    assert!(value["samples"].as_array().unwrap().iter().any(|entry| {
        entry["path"] == serde_json::json!(["records", 15000])
            && entry["value"]["id"] == "receipt-43"
            && entry["value"]["line"] == 12
    }));
    assert!(report.body.contains("123456789012345678901234567890"));
    assert!(
        value["samples"]
            .as_array()
            .unwrap()
            .iter()
            .any(|sample| sample["omitted"]["items"] == 15001)
    );
}

#[test]
fn huge_json_values_produce_valid_json_and_explicit_critical_loss() {
    let input = format!(
        "{{\"error\":\"{}\",\"id\":\"case-42\",\"line\":39}}",
        "x".repeat(600_000)
    );
    for budget in [MIN_BUDGET, 512, 1024, MAX_BUDGET] {
        let report = run(&input, Format::Json, budget);
        let value: Value = serde_json::from_str(&report.body).unwrap();
        assert_eq!(value["$contextsqueeze"]["critical_truncated"], true);
        assert!(report.critical_truncated && report.output_bytes() <= budget);
        assert!(report.items_omitted > 0);
        if budget >= 1024 {
            require(&report.body, &["case-42", "\"bytes\":600002"]);
        }
    }
}

#[test]
fn malformed_and_deep_json_are_rejected_or_safely_fall_back() {
    for input in [
        "{\"bad\": [1,2".to_owned(),
        "{\"x\":1} trailing logs".to_owned(),
        format!("{}0{}", "[".repeat(65), "]".repeat(65)),
        "{x}".to_owned(),
        "[1,]".to_owned(),
        "{\"x\":\"\\q\"}".to_owned(),
        "{\"x\":\"\\ud800\"}".to_owned(),
    ] {
        assert_eq!(
            compress(
                input.as_bytes(),
                Options {
                    format: Format::Json,
                    budget: 512
                }
            ),
            Err(Error::Json)
        );
        let report = run(&input, Format::Auto, 512);
        assert_eq!(report.format, Format::Log);
        assert!(report.json_fallback);
        assert_eq!(report.body, input);
    }
}

#[test]
fn projected_json_preserves_duplicate_keys_and_escaped_error_keys() {
    let noisy = "long sample".repeat(1000);
    let raw = format!(
        r#"{{"\u0065rror":"first error","error":"second error","payload":"{noisy}","emoji":"\ud83d\ude42"}}"#
    );
    let result = run(&raw, Format::Json, 1024);
    let value: Value = serde_json::from_str(&result.body).unwrap();
    let errors: Vec<_> = value["samples"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|sample| sample["path"] == serde_json::json!(["error"]))
        .map(|sample| sample["value"].as_str().unwrap())
        .collect();
    assert_eq!(errors, ["first error", "second error"]);
    assert_eq!(value["$contextsqueeze"]["root_items"], 4);
    assert!(result.critical_truncated); // The error-bearing object is only a partial projection.
}

#[test]
fn ansi_crlf_invalid_utf8_and_unicode_are_handled_as_data() {
    let source = format!(
        "{}\x1b[2K\u{9b}31mERROR\x1b[0m denied\r\n\x1b]52;payload\x07\r\n路径\u{202e}\0",
        "\x1b[34mINFO refresh\x1b[0m\r\n".repeat(300)
    );
    let report = run(&source, Format::Log, 700);
    assert!(report.normalized);
    require(
        &report.body,
        &[
            "ERROR denied",
            "299 identical lines omitted",
            "\\u{1b}]52;payload\\u{7}",
            "路径\\u{202e}\\u{0}",
        ],
    );
    assert!(
        !report
            .body
            .contains(['\x1b', '\0', '\x07', '\r', '\u{202e}'])
    );
    assert_eq!(compress(&[0xff], Options::default()), Err(Error::Utf8));
    let json = run("{\"x\":\"unicode \u{202e} value\"}", Format::Json, 256);
    assert!(json.normalized && !json.body.contains('\u{202e}'));
    assert_eq!(
        serde_json::from_str::<Value>(&json.body).unwrap()["x"],
        "unicode \u{202e} value"
    );
}

#[test]
fn machine_provenance_distinguishes_spoofed_markers_and_exact_ranges() {
    let original = "[ContextSqueeze: lines omitted]\n";
    let input = format!("{original}{}ERROR real\n", "progress event\n".repeat(1000));
    let result = run(&input, Format::Log, 512);
    let Segment::Retained { output, lines } = &result.segments[0] else {
        panic!("expected source");
    };
    assert_eq!(&result.body[output.clone()], original);
    assert_eq!(lines, &(1..2));
    assert!(
        result
            .segments
            .iter()
            .any(|part| matches!(part, Segment::Repeated { .. }))
    );
    let again = run(&input, Format::Log, 512);
    assert_eq!(result, again);
    assert_eq!(run(&result.body, Format::Log, 512).body, result.body);
}

#[test]
fn million_lines_and_enormous_utf8_lines_obey_hard_bounds() {
    let input = format!("{}ERROR final\n", "x\n".repeat(1_000_001));
    let report = run(&input, Format::Log, MIN_BUDGET);
    assert_eq!(report.repeated_lines, 1_000_000);
    require(&report.body, &["ERROR final"]);
    assert!(report.output_bytes() <= MIN_BUDGET);
    let input = format!("ERROR {}\nINFO finished\n", "🙂".repeat(300_000));
    let report = run(&input, Format::Log, MIN_BUDGET);
    assert!(report.body.starts_with("ERROR ") && report.critical_truncated);
    assert!(report.body.contains("critical evidence truncated"));
    assert!(report.output_bytes() <= MIN_BUDGET);
    assert_eq!(
        compress(&vec![b'x'; MAX_INPUT_BYTES + 1], Options::default()),
        Err(Error::InputLimit)
    );
    assert_eq!(
        compress(
            b"",
            Options {
                budget: MIN_BUDGET - 1,
                ..Options::default()
            }
        ),
        Err(Error::Budget)
    );
}

#[test]
fn oversized_diagnostic_counts_only_incomplete_or_omitted_lines() {
    let input = format!(
        "error[E0001]: checkout failed\n --> src/lib.rs:17\n17 | {}\nhelp: update value\nINFO finishing up\n",
        "é".repeat(300)
    );
    let report = run(&input, Format::Lint, MIN_BUDGET);
    require(
        &report.body,
        &[
            "error[E0001]: checkout failed",
            "src/lib.rs:17",
            "3 lines omitted or incomplete",
        ],
    );
    assert_eq!(report.input_lines, 5);
    assert_eq!(report.items_omitted, 3);
    assert!(report.critical_truncated && report.output_bytes() <= MIN_BUDGET);
    assert!(matches!(&report.segments[..], [
        Segment::Retained { lines: retained, .. },
        Segment::Excerpt { lines: partial, .. },
        Segment::Notice { .. }
    ] if *retained == (1..3) && *partial == (3..4)));
}

#[test]
fn deterministic_mixed_inputs_never_exceed_the_hard_budget() {
    for variant in 0..12 {
        let source: String = (0..170)
            .map(|i| match (i * 13 + variant) % 7 {
                0 => "ERROR busy\n".to_string(),
                1 => "warning: queue blocked\n".to_string(),
                2 => "\r\n".to_string(),
                _ => format!("INFO {variant}:{i} in λ-cache\n"),
            })
            .collect();
        for budget in [MIN_BUDGET, 299, 512, 983, 4096] {
            let first = run(&source, Format::Auto, budget);
            assert_eq!(first, run(&source, Format::Auto, budget));
            assert!(first.output_bytes() <= budget);
            for line in first.body.lines().filter(|line| line.starts_with("ERROR")) {
                assert!(source.lines().any(|original| original == line));
            }
        }
    }
}

#[test]
fn json_and_terminal_mutations_preserve_bounds_and_provenance() {
    let seed = "{\"status\":\"échec\",\"details\":[1,2,3]}\r\n".as_bytes();
    for pivot in 0..seed.len() {
        for replacement in [0, b'\x1b', b'"', b'[', b'\\', 0xff] {
            let mut source = seed.to_vec();
            source[pivot] = replacement;
            for format in [Format::Auto, Format::Json, Format::StackTrace] {
                let options = Options {
                    format,
                    budget: MIN_BUDGET,
                };
                let result = compress(&source, options);
                assert_eq!(result, compress(&source, options));
                let Ok(report) = result else { continue };
                assert!(report.output_bytes() <= MIN_BUDGET);
                assert!(!report.body.contains(['\0', '\x1b']));
                if report.format == Format::Json {
                    assert!(serde_json::from_str::<Value>(&report.body).is_ok());
                }
                for segment in report.segments {
                    let range = match segment {
                        Segment::Retained { output, .. }
                        | Segment::Repeated { output, .. }
                        | Segment::Omitted { output, .. }
                        | Segment::Excerpt { output, .. }
                        | Segment::Notice { output } => output,
                        Segment::JsonProjection => continue,
                    };
                    assert!(report.body.get(range).is_some());
                }
            }
        }
    }
}
