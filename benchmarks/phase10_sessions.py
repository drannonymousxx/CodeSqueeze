"""Record local handoff costs and source verification, without a model or credentials."""

import datetime
import hashlib
import json
import math
from pathlib import Path
import platform
from statistics import median
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
from mcp_smoke import Client, cli, fixture_env, only_index, payload
from session_smoke import FIELDS, NOTE, QUERY, SOURCE, SOURCE_PATH

TASK = {"query": QUERY, "budget": 4096}
TRIALS = 21
FIXTURE_VERSION = 1


def timed(operation):
    start = time.perf_counter_ns()
    result = operation()
    return result, (time.perf_counter_ns() - start) / 1_000_000


def sample(response, ms, texts, correct):
    return {
        "duration_ms": round(ms, 4),
        "structured_result_utf8_bytes": len(
            json.dumps(response, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
        ),
        "excerpt_utf8_bytes": sum(len(text.encode("utf-8")) for text in texts),
        "matched_expected_source": correct,
    }


def summarize(rows):
    times = sorted(row["duration_ms"] for row in rows)
    return {
        "min_ms": times[0], "median_ms": median(times),
        "p95_ms": times[math.ceil(0.95 * len(times)) - 1], "max_ms": times[-1],
        "matched_expected_source": sum(row["matched_expected_source"] for row in rows),
    }


def run(binary, base):
    root = base / "checkout"
    root.mkdir()
    corpus = {SOURCE_PATH: SOURCE}
    for topic in ("billing", "catalog", "customer", "inventory", "order", "refund", "routing", "tax"):
        for number, action in enumerate(("validate", "create", "update", "remove", "load")):
            corpus[f"{topic}_{number}.rs"] = (
                f"// {action} a {topic} record before running the next stage\n"
                f"pub fn {action}_{topic}(record: u32) -> bool {{\n"
                f"    record >= {number}\n"
                "}\n"
            )
    for path, text in corpus.items():
        (root / path).write_bytes(text.encode())
    encoded = json.dumps(corpus, sort_keys=True).encode()
    env = fixture_env(base)
    with Client(binary, root, env) as author:
        author.initialize("handoff-benchmark-author")
        cold, cold_ms = timed(lambda: payload(author.call("context", TASK)))
        proof = next(item for item in cold["evidence"] if item["path"] == SOURCE_PATH)
        save = {"id": "delivery", "note": NOTE, "references": [{key: proof[key] for key in FIELDS}]}
        _, save_ms = timed(lambda: payload(author.call("session_save", save)))
    rows = {"reretrieve": [], "resume": []}
    with Client(binary, root, env) as reader:
        reader.initialize("handoff-benchmark-reader")

        def retrieve():
            response, ms = timed(lambda: payload(reader.call("context", TASK)))
            evidence = response["evidence"]
            return sample(response, ms, [item["text"] for item in evidence],
                          any(item["path"] == SOURCE_PATH and item["text"] == SOURCE for item in evidence))

        def resume():
            response, ms = timed(lambda: payload(reader.call("session_resume", {"id": "delivery"})))
            evidence = response["handoff"]["sources"]
            return sample(response, ms, [item["text"] for item in evidence if "text" in item],
                          any(item["state"] == "verified" and item["path"] == SOURCE_PATH
                              and item["text"] == SOURCE for item in evidence))

        def run_pair(order):
            for mode in order:
                result = retrieve() if mode == "reretrieve" else resume()
                yield mode, result

        modes = list(rows)
        list(run_pair(modes))  # Exclude warmup consistently.
        for index in range(TRIALS):
            for mode, result in run_pair(modes if index % 2 == 0 else reversed(modes)):
                rows[mode].append(result)
        updated = SOURCE.replace("12", "24")
        (root / SOURCE_PATH).write_bytes(updated.encode())
        stale, stale_ms = timed(lambda: payload(reader.call("session_resume", {"id": "delivery"})))
        fresh, fresh_ms = timed(lambda: payload(reader.call("context", TASK)))
        stale_source = stale["handoff"]["sources"][0]

    return {
        "fixture_version": FIXTURE_VERSION, "fixture_sha256": hashlib.sha256(encoded).hexdigest(),
        "files": len(corpus), "context_budget_bytes": TASK["budget"], "timeout_ms": 15000,
        "trials": TRIALS, "database_bytes": only_index(base).stat().st_size,
        "cold_context_ms": round(cold_ms, 4), "first_save_ms": round(save_ms, 4),
        "warm": {mode: {"summary": summarize(values), "samples": values} for mode, values in rows.items()},
        "after_edit": {
            "resume_ms": round(stale_ms, 4), "resume_state": stale_source["state"],
            "resume_returned_text": "text" in stale_source,
            "reretrieve_ms": round(fresh_ms, 4),
            "reretrieve_returned_new_source": any(item["text"] == updated for item in fresh["evidence"]),
        },
        "contextsqueeze_version": cli(binary, root, env, "--version").strip(),
    }


def main(executable, commit=None):
    binary = Path(executable).resolve(strict=True)
    with binary.open("rb") as file:
        binary_hash = hashlib.file_digest(file, "sha256").hexdigest()
    with tempfile.TemporaryDirectory() as directory:
        report = run(binary, Path(directory).resolve())
    print(json.dumps({
        "schema_version": 1,
        "timestamp_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "contextsqueeze_commit": commit, "binary_sha256": binary_hash,
        "platform": platform.platform(), "architecture": platform.machine(),
        "processor": platform.processor(), "python": platform.python_version(),
        **report,
    }, indent=2))


if __name__ == "__main__":
    main(*sys.argv[1:])
