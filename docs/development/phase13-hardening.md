# Phase 13 hardening checklist

The blueprint gates Phase 13 on fuzz and property tests, hostile checkout fixtures, concurrency, crash recovery, database integrity and migrations, resource limits, and the security and performance checklist. Phase 12 corpus v1 and its evidence criteria remain the comparison baseline. The [original results](../benchmarks/phase12-results.md) retain their historical measurements.

## Trust boundaries

Repository authors control file content, names, ignore rules and Git metadata. The local MCP client controls request framing, tool arguments and cancellation. The operator selects the checkout, application state directory and host profile. The application assumes the operator controls write access to its state directory and host profile. Returned repository text is untrusted evidence and may contain sensitive material.

| Surface | Defensive control and evidence |
|---|---|
| Source and index | The scanner uses capability-relative opens, skips links and binary and oversized files, and bounds depth, entries and bytes. The hostile checkout test verifies that an aborted scan leaves the previous search snapshot visible. The release smoke uses a Windows junction and a Unix symlink. |
| Persistence | SQLite schema changes and refreshes are transactional. Tests check concurrent snapshot writers, future versions, bad headers, failed migrations and an abruptly exited refresh. The application verifies the bound data location before opening an index and checks Windows database reparse points before calling SQLite. |
| Context and session | Excerpts use exact UTF-8 ranges, recheck indexed hashes and respect byte caps. Tests cover compact continuation, Unicode anchoring, session revision conflicts, changed source and checkout isolation. |
| MCP and compression | Bounded mutation tests cover framing, deterministic response recovery, parser offsets, terminal controls and compressor output spans. The release regression exercises malformed inputs, timeout, cancellation, recovery and EOF. |
| Configuration | Shared adapter storage stages private files and checks for competing edits. An existing destination after failed exclusive publication is reported as a conflict. The three release fixtures check ownership, unrelated preferences, uninstall and restore. |
| Processes and privacy | Production Git uses a linked library. Adapter probes invoke the selected ContextSqueeze executable with structured arguments and reap it. Benchmark workers use fixed arguments and a cleared environment. Local execution adds no network or telemetry path. |
| Dependencies | The CI review uses pinned cargo-deny 0.22.0 to check the locked graph against RustSec and allowed dependency license expressions, including dev dependencies. License compatibility for the eventual distribution remains a separate decision. [cargo-deny releases](https://github.com/EmbarkStudios/cargo-deny/releases) |

## Findings and limits

- Medium severity with high confidence. The bundled Windows SQLite VFS lacks the Unix pathname link check. The application rejects reparse entries before opening the database and checks its resolved parent. The Windows preflight and SQLite open are separate operations. Keep application directories writable only by the current user.
- Low severity with high confidence. An exclusive adapter write could preserve a competing file but surface a generic filesystem error on Windows. The publication path now returns an explicit conflict when the destination exists.
- Low severity with high confidence. A failed or interrupted benchmark export could leave a partial JSON report. The exporter now publishes the synced JSON file last and refuses to clobber existing files. An interrupted directory can remain available for inspection.
- The baseline dependency scan passed the license check and found three advisories. The project uses Git file and commit APIs, which are distinct from the remote-list and buffer-blame APIs covered by the two `git2` reports. The bundled SQLite build was in the affected version range. The patched lockfile selects `git2` 0.21.0 and `rusqlite` 0.41.1 with `libsqlite3-sys` 0.39.1. [Git remote advisory](https://rustsec.org/advisories/RUSTSEC-2026-0183) · [Git blame advisory](https://rustsec.org/advisories/RUSTSEC-2026-0184) · [SQLite advisory](https://rustsec.org/advisories/RUSTSEC-2026-0459)
- Compact context excerpts can omit the body on the first page. Candidate order and weights are unchanged. Long mixed-case Unicode lines now map case-insensitive match positions back to original UTF-8 offsets.
- The defensive source review found existing documented Windows FFI for protected ACLs and config replacement. This phase adds no unsafe blocks. Test assertions and benchmark-only assertions are distinct from ordinary product error paths.
- Native Git calls and OS filesystem calls can run beyond an MCP cancellation request before returning control to Rust. Linked worktrees and submodule layouts remain outside the Claude local-scope acceptance contract.

## Reproduce

Run `cargo fmt --all -- --check`, locked workspace check, test, Clippy, documentation and release build. The regular Rust test suite covers 322 MCP frame variations, 702 compression input and format combinations, and 504 source mutations across Python, Rust and TypeScript. These deterministic checks assert framing recovery, compression bounds and provenance, and valid source ranges or lexical fallback. Coverage-guided fuzzing and sanitizer campaigns remain unmeasured. Run `scripts/mcp_smoke.py` and the four adapter and session release fixtures against the built executable. For offline comparisons use the [benchmark commands](../benchmarks/phase12-platform.md) and a new export path for every run.

The scale diagnostic uses `python -B benchmarks/phase2_index.py target/release/contextsqueeze --syntax --files 10000 --context`. It measures a generated, non-Git checkout and includes process startup in wall-clock timings. It reports cold, unchanged and one-edit indexing, search and context latencies, and database bytes. These results address fixture scale only. The deterministic suite has no paid provider requests or live model usage.
