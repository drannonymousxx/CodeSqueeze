# Development status

## Phase 0 — PARTIAL

The original workspace had no available Rust on PATH. On December 15, 2026 the repository-local stable toolchain validated that workspace before the Phase 1 code changes. On Windows, rustc and Cargo reported 1.100.1 and rustup reported 1.29.3. The original workspace had zero tests.

The following baseline commands completed successfully.

```sh
cargo metadata --locked --format-version 1 --no-deps
cargo fmt --all -- --check
cargo check --locked --workspace --all-targets
cargo test --locked --workspace --all-targets
cargo clippy --locked --workspace --all-targets -- -D warnings
```

Remote CI had not run at this gate. The [accepted Phase 4 run](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49538004832) later passed on native Windows, Ubuntu and macOS, superseding earlier platform deferrals for the integrated baseline. The competitor capability baseline and reproducible task selection remain open.

## Phase 1 — PARTIAL

Implemented the CLI, platform locations, schema-one global configuration and read-only diagnostics. Ownership runs from cs-cli through cs-core to cs-config. TOML is the only direct external library. The three commands use synchronous standard-library argument handling and return typed results. User-facing behavior and configuration format are in the [README](../../README.md).

### Windows validation — PASS

```sh
cargo fmt --all -- --check
cargo check --locked --workspace --all-targets
cargo test --locked --workspace --all-targets
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo build --locked --workspace --release
cargo doc --locked --workspace --no-deps
```

Five process-level tests passed. They cover command aliases, stdout/stderr and exit codes, read-only defaults, schema and size errors, redaction, Unicode and space-containing paths, missing and malformed locations, and data directory checks. The release executable is 1,597,939 bytes. Manual invocations of `--help`, `--version`, `version`, `paths` and `doctor` exited 0. Both `invalid` and `paths extra` exited 2.

### Linux validation — PASS

Ubuntu 24.04 under WSL2 ran the native x86-64 Linux toolchain in a temporary directory. `cargo test --workspace --all-targets --locked` passed seven integration tests, including XDG fallback and rejection of a dangling configuration symlink. `cargo build --workspace --release --locked` succeeded. The Linux release binary ran `doctor` successfully.

### Cross-target compilation — PASS

Both commands type-checked the implementation and tests from Windows.

```sh
cargo check --locked --workspace --all-targets --target aarch64-apple-darwin
cargo check --locked --workspace --all-targets --target x86_64-unknown-linux-gnu
```

### Startup measurement

On this Windows machine, direct .NET process creation outside the sandbox measured median release process lifetimes of 282 ms for `version` and 281 ms for `doctor` across 21 runs after one warm-up per command. These end-to-end times exceed the provisional 100 ms startup target. The measurement includes Windows process creation and exit. Attribution and validation on representative release hardware remain open.

### Security and operational scope

Reviewed all application entry points and production source. Workspace crates forbid unsafe Rust. Phase 1 reads only user-selected platform locations and global configuration. No source traversal, child process execution, runtime network client, telemetry or application file writes were found. Configuration reads are capped at 16 KiB plus a one-byte overflow probe. Errors omit raw arguments and TOML contents. The config directory and its ancestors are trusted user-owned locations. Phase 2 repository scanning will need a separate untrusted-path boundary.

The temporary Windows toolchain and build outputs live under ignored `target/`. Production manifests and CI use ordinary stable Rust. Git has no initial commit or configured remote in this checkout. The [CI workflow](../../.github/workflows/ci.yml) includes Windows, Linux and macOS jobs.

### Remaining gate

Phase 1 was conditionally accepted for continued development. Native macOS and GitHub Actions had not run at this gate. The accepted Phase 4 matrix later covered the integrated workspace.

## Phase 2 — PASS

The deterministic indexing and incremental-update gate passed on Windows and Linux. The approved development exception covers native macOS and remote CI.

The [storage decision](../adr/0001-local-index.md) describes the new cs-index and cs-storage crates, native path identity, SQLite schema v1, contentless FTS5, limits, locking and recovery. The [CLI guide](../../README.md) covers index, search, clean and gc.

### Local evidence

Rust and Cargo 1.100.1. Windows used the x86_64-pc-windows-msvc target and Visual Studio C compiler. All commands below passed.

```sh
cargo fmt --all -- --check
cargo check --locked --workspace --all-targets
cargo test --locked --workspace --all-targets
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo doc --locked --workspace --no-deps
cargo build --locked --workspace --release
cargo check --locked --workspace --all-targets --target aarch64-apple-darwin
```

Windows ran 11 tests (6 CLI, 2 core, 3 persistence). Ubuntu 24.04 WSL2 x86-64 ran the same locked test and release commands, with 14 tests (9 CLI, 2 core, 3 persistence). The Apple Silicon cross-check used Clang, llvm-ar and Zig 0.13 Darwin headers for bundled SQLite. Native macOS was deferred at the time and later covered by the Phase 4 matrix.

Manual Windows release checks passed for --help, --version, version, paths and doctor (exit 0), an unknown command and search without a phrase (exit 2). Integration tests exercise all four new commands and operational failures (exit 1).

Tests cover initial and repeated migration, foreign and future databases, corrupt input, snapshot visibility, rollback, concurrent writers, cancellation, Unicode, same-size edits, deletes, exclusions, invalid text, size limits, links on Unix, project isolation and cleanup. Production source review found bounded reads, parameterized SQL, no repository code execution, no runtime networking or telemetry and no workspace unsafe blocks. Local filenames and indexed tokens remain sensitive. The application data parent is trusted.

### Release measurements

Run `python benchmarks/phase2_index.py <release-executable>` on Windows or use python3 on Linux. The temporary checkout has 256 files and 217,664 initial bytes. Both hosts reported 16 logical CPUs. Times include process creation, opening SQLite and CLI output. The search column is the median of 11 runs. Other columns are individual wall-clock measurements in milliseconds.

| Environment | Empty initialization | Cold | Unchanged | One edit | Search |
|---|---:|---:|---:|---:|---:|
| Windows 11 AMD64, first run | 631.87 | 865.87 | 1100.89 | 960.63 | 267.44 |
| Windows 11 AMD64, repeat | 306.27 | 807.30 | 869.34 | 811.39 | 248.80 |
| Ubuntu WSL2 x86-64 | 32.51 | 36.29 | 11.62 | 28.98 | 4.94 |

Each run reported 256 changes, then zero, then one. Final databases were 98,304 bytes. Windows refresh exceeds the provisional 100 ms target. Full candidate reads on every refresh and the previously recorded Windows startup overhead merit separate profiling. The exact causes and peak memory remain UNVERIFIED. The Phase 0 competitor baseline remains open.

## Phase 3 — PASS

The [golden fixtures](../../crates/cs-core/tests/golden.rs) and graceful lexical fallback gate passed.

The [syntax decision](../adr/0002-repository-intelligence.md) covers five new crates, language dispatch, parser budgets, local dependency resolution and schema v2. The [CLI guide](../../README.md) documents inspect and backfill. Source names, module specifiers and test labels are sensitive local metadata. The application never executes the parsed source. A review found no new runtime networking, subprocess invocation or workspace unsafe blocks. Native grammar dependencies are pinned in Cargo.lock.

### Validation

Windows 11 x86-64 MSVC passed all commands below using Rust 1.100.1. Windows passed 16 tests (7 CLI, 2 checkout, 3 syntax and graph, 4 storage). Ubuntu 24.04 WSL2 x86-64 passed 19 tests, including three additional Unix/Linux cases, and the release build. Apple Silicon cross-check passed with Clang and Darwin headers. The later Phase 4 matrix superseded this phase's native macOS and GitHub Actions deferrals for the integrated workspace.

```sh
cargo fmt --all -- --check
cargo check --locked --workspace --all-targets
cargo test --locked --workspace --all-targets
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo doc --locked --workspace --no-deps
cargo build --locked --workspace --release
cargo check --locked --workspace --all-targets --target aarch64-apple-darwin
```

Coverage includes TS, TSX, JS, JSX, CommonJS, Rust and Python syntax, import resolution across additions and removals, source ranges, test recognition, explicit exports, unchanged-file reuse, malformed and oversized syntax fallback, unsupported Go text, cleanup, CLI errors and migration from an existing v1 database. The Python golden expectation was corrected to retain a helper declaration excluded from the explicit export list.

### Mixed-language release fixture

Run `python benchmarks/phase2_index.py <release-executable> --syntax` (python3 on Ubuntu). The temporary fixture starts with 256 files, 81,152 bytes and 16 functions per file. Both environments reported 16 logical CPUs. End-to-end times include process startup. Search is the median of 11 runs and the other columns are individual measurements in milliseconds.

| Environment | Empty initialization | Cold | Unchanged | One edit | Search |
|---|---:|---:|---:|---:|---:|
| Windows 11 AMD64 | 613.47 | 988.71 | 910.18 | 870.91 | 317.82 |
| Ubuntu WSL2 x86-64 | 44.26 | 171.23 | 13.30 | 41.67 | 4.98 |

Both runs reported 256, zero and one analyzed files respectively. The fixture verified inspection of functions and exports in all four languages. Final databases were 524,288 bytes. Windows still exceeds the provisional refresh target. The Phase 2 text-only fixture has different inputs, so these measurements cannot isolate parser overhead. Peak memory and the Phase 0 competitor baseline remain open.

## Phase 4 — PASS

`contextsqueeze git [path]` reports branch and HEAD, staged and unstaged changes, recent first-parent history and file co-change counts. A non-Git directory exits successfully with `git=absent`. A path argument filters the report by exact project key. The [CLI guide](../../README.md), [Git decision](../adr/0003-git-signals.md) and [changelog](../../CHANGELOG.md) document the interface and limits.

### Blueprint gate

Checkout tests cover unborn and detached HEAD, non-Git directories, linked worktrees, both sides of the diff, ignored and untracked files, Unicode paths, malformed metadata and cancellation. They also check that the index bytes survive inspection unchanged. History tests cover the 32-revision window, the per-revision path limit and exclusion of broad revisions from co-change counts. CLI tests exercise exact file filtering and graceful operation outside Git.

The Git reader uses local libgit2 APIs with default features disabled. It requires an explicit checkout, validates the working directory and linked worktree backlink, escapes reported names and redacts raw library errors. It reads branch names, object IDs, paths and timestamps. Repository hooks, shell commands and network operations are outside the application path. The history traversal and returned results have explicit limits. Libgit2 still materializes the worktree status list before the output cap applies. The decision record documents this resource limitation and the snapshot-scoped co-change cache.

### Validation

Windows 11 x86-64 MSVC passed formatting, compilation, all 22 tests, Clippy, documentation generation and the release build. The release executable passed manual checks for help, version, the Git report before the first commit and rejection of `git ../bad` with exit code 2. Ubuntu 24.04 WSL2 x86-64 passed 25 tests and the release build. Apple Silicon cross-compilation passed through `cargo check`.

The first native macOS CI run passed the Git tests and uncovered four storage fixtures that passed a path through the `/var` symlink to SQLite. The fixtures now canonicalize their temporary directory, as the application does for its data directory. SQLite still opens databases with `SQLITE_OPEN_NOFOLLOW`. See the [GitHub Actions runs](https://github.com/drannonymousxx/CodeSqueeze/actions/workflows/ci.yml) for the matrix results.

```sh
cargo fmt --all -- --check
cargo check --locked --workspace --all-targets
cargo test --locked --workspace --all-targets
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo doc --locked --workspace --no-deps
cargo build --locked --workspace --release
cargo check --locked --workspace --all-targets --target aarch64-apple-darwin
```

### Release benchmark

Run `python benchmarks/phase4_git.py <release-executable>` or use `python3` on Ubuntu. The 40-commit fixture verifies a 32-commit history window, a partial-history marker, a modified file and 32 co-changes. End-to-end medians across 11 warm runs were 651.51 ms on Windows and 7.89 ms on Ubuntu WSL2. Both hosts reported 16 logical CPUs. These timings include process startup and output. Attribution of the Windows latency and behavior on large checkouts remain open. Windows index refresh performance and the Phase 0 competitor baseline also remain open.

The Phase 4 gate passed on Windows, Ubuntu and macOS and was accepted at commit `73f8514`.

## Phase 5 — PASS

The `context` command generates candidates from FTS and exact syntax names, expands indexed imports and Git co-changes, and packs hash-verified source with per-chunk provenance. Continuations page through the ranked candidate set and reject stale inputs. The [retrieval decision](../adr/0004-context-retrieval.md) describes the design and limits. Existing commands, dependency versions and the SQLite schema remain compatible.

### Validation

Windows 11 x86-64 MSVC passed the commands below and all 28 workspace tests. Ubuntu 24.04 WSL2 x86-64 passed 32 workspace tests and the release build. The [native GitHub Actions matrix](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49543181295) passed on implementation commit `9fbacea`, with 28 tests on Windows, 32 on Ubuntu and 31 on macOS. Each runner passed formatting, compilation, Clippy, documentation generation, the release build and the version smoke check.

```sh
cargo fmt --all -- --check
cargo check --locked --workspace --all-targets
cargo test --locked --workspace --all-targets
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo doc --locked --workspace --no-deps
cargo build --locked --workspace --release
```

Golden tests cover definition ranking, import and test relationships, Git co-change expansion, exact source ranges, Unicode, duplicate evidence, budget and candidate overflow, deterministic pages, stale handles, empty/invalid requests, cancellation, Git and syntax fallback, and Unix symlink boundaries. Existing tests cover index compatibility, migration and storage protections. The release fixture checks ranking, output size, repeatability and continuation using the public CLI.

### Release benchmark

Run `python benchmarks/phase5_context.py <phase5-release> [phase4-release]` or use `python3` in Linux. The disposable non-Git checkout contains 128 TypeScript files totaling 48,019 bytes. Both hosts reported 16 logical CPUs. Warm figures use 11 samples. Each context measurement includes startup, refresh, ranking and output. The p95 uses the nearest-rank method. The baseline executable was built from accepted commit `73f8514` with the same release settings.

| Environment | Cold context | Warm context p50 | Warm context p95 | Warm index p50 | Phase 4 warm index p50 |
|---|---:|---:|---:|---:|---:|
| Windows 11 x86-64 | 1109.47 ms | 742.23 ms | 1025.53 ms | 708.17 ms | 741.76 ms |
| Ubuntu 24.04 WSL2 x86-64 | 95.41 ms | 9.09 ms | 11.91 ms | 7.21 ms | 7.38 ms |

The fixture verifies that the definition ranks first, source stays within 512 bytes and continuation advances. The warm index comparison showed no slowdown on this fixture. Windows context remains substantially slower than WSL2. The measurements leave the causes, large-checkout latency and peak memory open. MCP request overhead excludes indexing and will be measured when the transport exists.

The golden relevance and bounded retrieval gate passed. Phase 5 was accepted at commit `12412ea`.

## Phase 6 — PASS

The [MCP guide](../integrations/mcp.md) covers the stdio entry point, four tools, current and legacy protocol flows and release client. The [stdio decision](../adr/0005-mcp-stdio.md) records the transport, cancellation and security design. Phase 6 was accepted at commit `0ddd25d`.

### Validation

Windows passed all six locked workspace gates listed under Phase 5, including 29 tests and a fresh release build. Ubuntu WSL2 passed 33 workspace tests and its release build. The release MCP client passed on both systems. It exercises actual pipes, legacy initialization and modern discovery, all four tools, CLI parity, malformed and oversized frames, invalid arguments, stale continuations, a SQLite write lock during cancellation and timeout, recovery, EOF and a broken pipe. The Rust framing test checks oversized response fallback.

The [native GitHub Actions matrix](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49553855161) passed on commit `b5ce508`, with 29 tests on Windows, 33 on Ubuntu and 32 on macOS. All three runners passed formatting, compilation, Clippy, documentation generation, release builds, version checks and the release MCP process test. The final client test edits source while the context request is active and verifies rejection of the stale continuation.

### Performance

Run `python -B benchmarks/phase6_mcp.py <release-executable>`. The non-Git fixture indexes 128 files once and matches 16 paths per search. After three warmups the script records 31 calls per operation and reports median and nearest-rank p95. The ping covers the round trip and client parsing with no repository work. Search uses the same committed SQLite index in both entry points. CLI search includes process launch; MCP search reuses the server process. Measurements exclude initial indexing.

| Environment | MCP ping p50 / p95 | MCP search p50 / p95 | CLI search p50 / p95 |
|---|---:|---:|---:|
| Windows x86-64 | 0.167 / 0.354 ms | 4.957 / 7.074 ms | 366.055 / 463.375 ms |
| Ubuntu WSL2 x86-64 | 0.281 / 0.412 ms | 1.660 / 2.225 ms | 4.228 / 6.662 ms |

Warm indexed MCP search met the provisional 50 ms p50 and 200 ms p95 targets on this fixture. Windows Phase 5 context refresh latency, large checkouts and peak memory remain open. Individual native calls and SQLite lock waits can delay cooperative cancellation.

## Phase 7 — PASS

The [Codex guide](../integrations/codex.md) documents detection, dry-run, setup, doctor, uninstall and restore. The [adapter decision](../adr/0006-codex-adapter.md) covers ownership, bounded backups, platform-specific atomic replacement and recovery. Phase 7 was accepted at commit `d7dbaa5`.

### Local validation

Windows passed the six locked workspace gates listed under Phase 5 and 35 Rust tests. Ubuntu 24.04 WSL2 passed 40 Rust tests and the release build. Both passed the Phase 6 MCP process smoke and the isolated Codex adapter release fixture. The installed Windows Codex CLI 0.177.4 read the generated configuration through `mcp get`. Its isolated app-server launched ContextSqueeze, discovered four tools and successfully called `project`. The test used a disposable home, sanitized environment, disabled analytics and no model turn.

The [native GitHub Actions matrix](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49566291086) passed on implementation commit `8afae45`. The job logs confirm 35 Rust tests on Windows, 40 on Ubuntu and 39 on macOS. All three runners passed the locked workspace gates, release version check, Phase 6 MCP smoke and Phase 7 isolated Codex adapter release fixture.

The release fixture covers healthy detection and doctor, repeated setup, stale executable and root repair, startup failure, byte preservation, invalid TOML, edited or duplicate entries, exact restore and refusal to discard newer edits. Rust tests cover config and backup race handling, preserving displaced bytes, exclusive temporary-file collisions, refusing read-only paths and existing recovery artifacts, and Unix symlinks. Retrieval, indexing and MCP server source remain unchanged.

### Release timings

Run `python -B benchmarks/phase7_codex.py <release-executable>`. Each sample uses a fresh isolated home and starts the executable. Figures are medians of five runs after one warmup. Setup and doctor include the MCP child and its read-only project probe. The fixture does not invoke Codex or refresh a repository index during timing.

| Environment | Detect | Setup | Repeat setup | Doctor | Uninstall |
|---|---:|---:|---:|---:|---:|
| Windows x86-64 | 373.91 ms | 860.14 ms | 689.85 ms | 678.46 ms | 580.43 ms |
| Ubuntu WSL2 x86-64 | 4.79 ms | 94.80 ms | 16.80 ms | 16.50 ms | 107.46 ms |

## Phase 8 — PASS

The [Claude Code guide](../integrations/claude.md) documents the local-scope adapter, isolated release fixture and benchmark. The [configuration decision](../adr/0007-claude-code-adapter.md) records the observed host schema, checked publication and entry-only restore. The isolated setup, host connectivity and rollback gate passed. Phase 8 was accepted at `c7cc454`. Claude local scope still rejects linked worktrees and submodules.

### Local validation

Windows passed formatting, locked compilation, workspace tests, Clippy, documentation generation and a release build. Ubuntu WSL2 passed locked workspace tests and built its release executable. On both platforms the release MCP, Codex and Claude fixtures passed. The shared storage tests cover live-writer races before and after comparison, race recovery, temporary-file collisions and read-only paths. Claude-specific tests cover raw JSON preservation, duplicate keys, refusal to write a backup after a concurrent edit, stale binaries and roots, failed MCP startup, idempotency and restore across unrelated user edits.

Installed Windows Claude Code 2.1.333 recognized and connected to the generated local entry through `claude mcp get` in both non-Git and Git fixtures. Its print client loaded the exact registered descriptor via `--mcp-config`, discovered all four tools and called project and search successfully against the real release server. The Messages endpoint was a disposable loopback fixture using synthetic credentials. The installed Codex CLI 0.177.4 also passed the isolated Phase 7 host acceptance after the shared adapter extraction. No live host config or credentials were used.

### Native CI

The [GitHub Actions matrix](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49573353396) passed on implementation commit `1481f4a`. Windows, Ubuntu and macOS passed the locked workspace gates, version smoke check and release process fixtures for MCP, Codex and Claude. The Ubuntu log recorded 43 Rust tests and the macOS log recorded 42.

### Release timings

Run `python -B benchmarks/phase8_claude.py <release-executable>`. Medians use five disposable configurations after a warmup. Timings include executable startup. Setup and doctor include an MCP probe. No Claude process is started by the benchmark.

| Environment | Detect | Setup | Repeat setup | Doctor | Uninstall |
|---|---:|---:|---:|---:|---:|
| Windows x86-64 | 400.93 ms | 935.82 ms | 712.63 ms | 696.14 ms | 613.82 ms |
| Ubuntu WSL2 x86-64 | 3.55 ms | 50.23 ms | 13.11 ms | 13.26 ms | 53.36 ms |

The Windows Codex fixture on the same release binary measured 366.32, 883.48, 723.36, 689.71 and 608.40 ms respectively. An earlier Windows Claude run while builds were active was slower. The paired small-fixture measurements establish a baseline without attributing the wider Windows-to-WSL2 disparity.

## Phase 9 — PASS

The [Gemini CLI guide](../integrations/gemini.md) documents user-scope setup, doctor, uninstall and restore. The [architecture decision](../adr/0008-gemini-cli-adapter.md) records the settings and recovery boundaries. The fresh-machine setup, real host use and rollback gate passed.

### Local validation

Windows and Ubuntu WSL2 passed formatting, locked compilation, workspace tests, Clippy, documentation and release builds. Both passed the MCP, Codex, Claude and Gemini release fixtures. The workspace passed 41 Rust tests on Windows and 46 on Ubuntu WSL2. The Gemini fixture covers a fresh install and exact rollback, dry-run, idempotency, stale executable and root recovery, policy denial, conflicts, preservation of unrelated bytes, uninstall and restore across a newer unrelated edit. Rust tests cover rejecting a stale snapshot before creating a backup, malformed and duplicate JSON, and comment preservation. Shared storage tests cover write races, displaced data, read-only paths and temporary-file collisions.

```sh
cargo fmt --all -- --check
cargo check --locked --workspace --all-targets
cargo test --locked --workspace --all-targets
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo doc --locked --workspace --no-deps
cargo build --locked --workspace --release
```

Gemini CLI 0.73.0 with Node 22.16.0 connected to the registered release MCP server on Windows and Ubuntu WSL2. The headless client discovered all four tools, called `project` and `search`, received real results from a controlled checkout and exited cleanly. The test used an isolated profile and a loopback model fixture with a synthetic key. On Windows, Node 24.14.1 and 24.19.0 returned both results before Gemini hit a libuv shutdown assertion. Node 22.16.0 is the validated runtime for this fixture.

The installed Windows Codex and Claude Code clients also passed their isolated release regressions. Codex initialized MCP, discovered the four tools and called `project`. Claude recognized its local-scope registration, discovered the same tools and called `project` and `search`.

### Native CI

The [GitHub Actions matrix](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49603538704) passed on implementation commit `6e92fcd`. The jobs passed 41 Rust tests on Windows, 46 on Ubuntu and 45 on macOS. Each job passed the locked workspace gates, release version check and release fixtures for MCP, Codex, Claude and Gemini.

### Release timings

Run `python -B scripts/gemini_adapter_smoke.py <release-executable> --benchmark`. Figures are medians from five disposable profiles after a warmup. They include executable startup. Setup and doctor include an MCP probe. The benchmark does not invoke Gemini CLI.

| Environment | Detect | Setup | Repeat setup | Doctor | Uninstall |
|---|---:|---:|---:|---:|---:|
| Windows x86-64 | 371.34 ms | 925.73 ms | 734.96 ms | 703.74 ms | 659.26 ms |
| Ubuntu WSL2 x86-64 | 3.40 ms | 56.66 ms | 13.21 ms | 13.77 ms | 57.68 ms |

## Phase 10 — PASS

The [session handoff guide](../integrations/sessions.md) documents save, resume, forget and retention. The [storage decision](../adr/0009-session-handoffs.md) records the project identity, schema 3 migration and stale-source handling. The competitive runner and model task-quality comparison belong to Phase 12 in the engineering blueprint. This phase measures handoff correctness and local costs on a deterministic fixture. Phases 11–17 are NOT STARTED.

### Validation

The Phase 9 baseline matched local and remote `main` at `33b7e56`, and its final three-platform run was confirmed green. The [Phase 10 native run](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49609903159) passed on implementation commit `b3cdf0d`. Windows passed 43 Rust tests, Ubuntu 48 and macOS 47. Each job passed formatting, locked workspace compilation, Clippy, tests, documentation, release build and all five release fixtures.

The release MCP, Codex, Claude Code, Gemini CLI and cross-host handoff fixtures passed on Windows and Ubuntu WSL2. The handoff fixture starts separate release MCP processes with the launch descriptors written by the three adapters. It checks shared identity, checkout isolation, source changes, ignore changes, missing or linked source, revision conflicts, retention and cleanup. Rust integration tests cover concurrent writers, rollback on cancellation, index hash changes and schema 2 upgrade with expiry. The installed Windows Codex, Claude Code and Gemini CLI clients also passed isolated regression checks and discovered the new tools. Gemini used Node 22.16.0.

Windows passed `cargo fmt --all -- --check`, locked workspace check, test, Clippy, documentation and release build. Ubuntu WSL2 passed locked workspace check, test, documentation and release build. The local WSL2 toolchain lacked rustfmt, so the native Ubuntu runner supplies its formatting and Clippy evidence.

### Measured costs

The [Phase 10 report](../benchmarks/phase10-sessions.md) records a pinned release, before-and-after source verification and 21 paired warm runs per OS. Windows median latency was 110.90 ms for fresh retrieval and 17.50 ms for resume. Ubuntu WSL2 medians were 4.54 ms and 1.72 ms. Both paths returned the same 35 source bytes on every warm trial. There are no model-token or competitor measurements for this phase.

The host-switching gate passed. Phase 11 is ready. Claude local scope still rejects linked worktrees and submodules. The Windows Gemini regression used Node 22 because the Phase 9 Node 24 shutdown assertion remains open.

## Phase 11 — PASS

The [compression guide](../architecture/output-compression.md) documents the host-independent library, byte budgets and preservation contract. The [design decision](../adr/0010-output-compression.md) covers text provenance and structural JSON projection. Phases 12–17 are NOT STARTED.

The Phase 10 final baseline was clean and synchronized at `59e68a3`. Its final native Windows, Ubuntu and macOS CI run passed. Phase 11 adds no automatic compression to the existing CLI, MCP, retrieval or session paths.

The 19 preservation tests cover errors at different positions, diagnostic locations and fixes, test assertions and summaries, cause chains, recursive frames, nested JSON failures and duplicate keys, malformed input, terminal controls, omission counts, deterministic reporting and hostile input sizes. Windows and Ubuntu WSL2 passed the focused suite and the five existing release fixtures for MCP, Codex, Claude Code, Gemini CLI and cross-host handoffs.

The [native matrix](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49617673165) for `ba2786e` passed formatting, locked workspace check, Clippy, tests, documentation and release builds on all three platforms. The logs recorded 62 Rust tests on Windows, 67 on Ubuntu and 66 on macOS. Every runner passed the five release fixtures. The preservation gate passed and Phase 12 is ready.

The installed Windows Codex, Claude Code and Gemini CLI clients also passed isolated checks, including MCP discovery and tool calls. Gemini CLI 0.73.0 ran with Node 22.16.0. The compressor uses bounded UTF-8 input, depth-limited JSON scanning and printable terminal output. It adds no file, network, process execution or logging path.

The [release microbenchmark](../benchmarks/phase11-compression.md) records 21 trials per fixture on Windows and WSL2. The largest fixture went from 1,760,020 to 90 bytes, with a median of 5.04 ms on Windows and 3.37 ms on WSL2. The small 284-byte log fit unchanged. These are byte and latency measurements on synthetic fixtures.

## Phase 12 — PASS

The [benchmark guide](../benchmarks/phase12-platform.md) covers the offline runners, pinned repositories, objective grading, versioned metrics, share-safe export and the optional context-mode run. The [architecture decision](../adr/0011-benchmark-platform.md) records the isolation and measurement boundaries. Phase 13 remains unstarted.

Windows and Ubuntu WSL2 each completed 308 deterministic trials with 301 successes and seven partial results. The 256-byte billing ambiguity task accounted for every partial result. The pinned Windows context-mode comparison recorded seven successes, 21 partial results and seven evidence misses on the first page. Both local suites passed their five existing release regressions. The [initial results](../benchmarks/phase12-results.md) give per-workload bytes, median and p95, and describe the separation from live agent quality and model tokens.

Windows passed the locked workspace gates. Ubuntu WSL2 passed workspace tests and the release build. The four new benchmark tests cover strict manifests, privacy and grading, subprocess timeout cleanup, Unicode checkout isolation and reproducible Git fixture commits.

The [native CI matrix](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49645570069) passed on `c5d1808`. Windows passed 66 Rust tests, Ubuntu 71 and macOS 70. All three runners passed the locked workspace gates, the offline benchmark runner check and the release fixtures for MCP, Codex, Claude Code, Gemini CLI and cross-agent sessions. The reproducibility gate passed across two pinned repositories and multiple tasks. Phase 13 is ready. The tight-budget retrieval miss and Windows latency remain documented for hardening.

## Phase 13 — PASS

The Phase 12 baseline at `05771d0` passed its final [native CI run](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49648598505). Windows and Ubuntu WSL2 offline reruns reproduced 301 successes and seven partial results each. The [post-change benchmark](../benchmarks/phase13-results.md) recorded 308 successes on both platforms. The narrow billing case exhausted 212 bytes before reaching a 114-byte invoice excerpt. A compact, source-faithful declaration fits the remaining 44 bytes and the continuation starts from the full candidate.

Phase 13 checks cover malformed protocol and parser inputs, output preview bounds, interrupted refresh, migration rollback, adapter conflicts, repository traversal limits and export publication. The [hardening checklist](phase13-hardening.md) tracks findings and acceptance. The [final code CI run](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49654564272) passed the dependency advisory and license checks and all native workspace and release gates on `d5a5b94`. Windows passed 75 Rust tests, Ubuntu 81 and macOS 80. Each platform passed the offline benchmark check and all five release fixtures. The first full audited Windows run retained one baseline trial timeout. The complete repeat passed all 308 trials.

The 10,000-file Windows comparison observed full-checkout refresh times of roughly a minute in both versions. The new incremental and unchanged samples ran slower, while the cold sample ran faster. The differing load and single-run indexing measurements leave the relative speed change uncertain. Large-checkout interactive latency remains open. The hardening gate passed and Phase 14 is ready to begin separately.

## Phase 14 — PASS

The [native release dry run](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49732644866) passed on `71ec36d`. It verified the complete private candidate, packaged and installed Windows x64, Ubuntu x64 and macOS Arm64 archives, and exercised core retrieval, MCP, and all three generated adapter registrations against the installed binary. The locked workspace matrix passed 75 Windows, 81 Ubuntu and 80 macOS Rust tests. All release regressions and the advisory/license scan passed.

The unchanged offline corpus passed 308 trials each on Windows and Ubuntu WSL2 with the same evidence and byte counts as Phase 13. The [installation guide](../install.md) and [release evidence](release.md) record checksums, sizes, timings, upgrade and rollback, including the tested Windows transition from an earlier build.

The clean-machine gate passed for the private candidate. The provenance record was digest-bound and unsigned. At the Phase 14 handoff, a reviewed project license and an explicit publication decision were still pending, as were GitHub attestations, OS signing/notarization, and package-manager publication. Phase 15 was ready to begin separately.

## Phase 15 — PASS

Phase 15 started from `fcd39ff`. The final [Phase 14 documentation CI](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49734922690) passed. The README now leads into the [installation guide](../install.md), [delivery demo](../quickstart.md), and [agent guides](../README.md). The [launch checklist](launch.md) tracks fresh-user acceptance, community files, [benchmark methodology](../benchmarks/README.md), and the public distribution decisions.

The Windows workstation passed all six locked workspace gates, including formatting, Clippy, and the release build. Windows and Ubuntu WSL2 each reproduced a 44-trial quick benchmark export, with every evidence check passing. The Phase 14 GitHub bundle passed its outer SHA-256 check and verification of all 12 listed files. Ubuntu WSL2 passed the expanded installation and onboarding fixture against that exact candidate. The Windows release build passed the demo and all three isolated adapter lifecycles.

On Windows, installed Codex CLI 0.162.0-alpha.17.2, Claude Code 2.1.333 and isolated Gemini CLI 0.73.0 with Node 22.16.0 each launched ContextSqueeze and made MCP tool calls. The fixtures used disposable profiles, an ephemeral Codex session, and synthetic loopback responses for Claude Code and Gemini CLI. They made no paid model calls. The GitHub starter issues are linked from the [contributor task list](starter-tasks.md).

The initial macOS package acceptance reached the demo, then stopped when the fixture tried to create the application support directory a second time. The corrected fixture still asserts that the config is absent before writing it. On `2319211`, the revised installation fixture passed on Windows x64, Ubuntu x64 and macOS Arm64. One local Windows package run hit a sharing violation during cleanup after the MCP checks. Native Windows installation, removal and reinstall succeeded. The product and installer code are identical to Phase 14. [Native candidate installation jobs](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49779861349)

The same workflow passed 75 Windows, 81 Ubuntu, and 80 macOS Rust tests, all five MCP, adapter, and session regression fixtures on each runner, and the advisory and license review. [Validated private candidate](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49779861349/artifacts/16988179481)

The candidate above predates license approval. The maintainer has since approved Apache-2.0. The root license and the workspace package metadata record it, and the release workflow requires the same license in new archives, SBOMs, and Homebrew metadata. [Project license](../../LICENSE)

At the private-candidate checkpoint, the external-developer launch gate still required authorization to publish, verification of the private reporting route, and an anonymous installation check. The product release workflow is independent of the website. Phases 16 and 17 remain unstarted.

The pre-public review reverified the licensed candidate at `13a1d79` and prepared the [v0.1.0 notes](../releases/v0.1.0.md) and [ordered launch checklist](launch.md). The [licensed CI run](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49784074025) and [licensed release workflow](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49784074174) both passed. The local redacted audit found no credential matches in the tracked source or reachable history.

The repository is now public. Signed-out checks reached the README, Apache-2.0 license, and Advisories page, where GitHub offers private reporting and prompts for sign-in. Private vulnerability reporting, secret scanning, and push protection are enabled. The launch checklist records the dependency security recheck. The default [CodeQL run](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49876770123) passed for Rust, Python, and GitHub Actions. The exact licensed candidate bundle was verified again before tagging.

The local Windows candidate rerun passed installed CLI version, paths and doctor checks and reached the standalone MCP regression after the isolated adapter lifecycle checks. Windows denied a later child-process launch and held the executable during cleanup. The previous successful native Windows packaging and installation result remains the evidence for the full candidate fixture.

The [production website](https://contextsqueeze.vercel.app/) serves canonical and social metadata, a robots file, sitemap, favicon, and static security headers. Anonymous desktop and touch-browser checks passed on release-link deployment `244670a` with valid TLS, first-party assets, working headline and logo animations, keyboard navigation and runner controls, and no page errors. Requests for local configuration and source-repository files returned 404. Lighthouse 12.8.2 scored the live page 100 for performance, accessibility, best practices, and SEO on both desktop and mobile. Lab LCP, CLS, and Total Blocking Time were 0.51 s, 0, and 0 ms on desktop and 1.51 s, 0.008, and 0 ms on mobile. These are lab measurements.

The maintainer verified the private reporting form from a non-collaborator account. The [published v0.1.0 release](https://github.com/drannonymousxx/CodeSqueeze/releases/tag/v0.1.0) is tagged at candidate revision `13a1d79737c929a85d545f3cf7506d886f2b5fa6`. All 13 public assets downloaded without authentication and matched the exact candidate digests. The release package verifier passed against the downloaded bundle. The public Linux x64 archive passed the isolated WSL installation and MCP fixture, including the delivery demo, exact source retrieval through the three adapter registrations, rollback and reinstall. The live website deployment from `244670a` was verified to link directly to all three public archives and the checksum file. The published Windows ZIP and installer also passed fresh installations and CLI version, paths, doctor, and delivery demo checks in disposable profiles.

Windows real-host acceptance passed with the published binary. Codex initialized MCP, listed tools and called `project`. Claude Code and Gemini CLI listed tools and returned indexed evidence through MCP `search`. These two checks used synthetic responses on loopback for the model requests and made no paid model calls. The local retries ran the hosts sequentially and used the fixtures' indexed test data and isolated credentials after initial timeouts and incomplete fixture setup. The published macOS Arm64 archive matched the digest of the archive previously installed and tested in the native release workflow. No new macOS runtime test was needed to identify the published bytes.

The public install and MCP gate passed, clearing Phase 16 for maintainer approval.

## Phase 16 — PASS

The maintainer approved post-launch work. The first review found three maintainer starter issues and no independent issue or PR reports. The [Phase 16 evidence](phase16.md) records public download totals, the CLI and benchmark usability changes, Unicode inspection coverage, installation and adapter troubleshooting, and the measured exact-declaration selection change.

The implementation at `a10f3db1b5812c682bf835dff25db57662113bb0` passed the locked WSL workspace checks and tests, all 308 pinned benchmark trials, and five Linux release smoke tests. Native checks and dependency review passed. The candidate built and passed fresh install and adapter fixture checks on Windows x64, Ubuntu x64 and macOS Arm64. [Native CI](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49889388077) · [Candidate workflow](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49889388059)

The v0.1.0 tag and published artifacts were preserved. The production website checkout remains at `244670a`. Phase 17 remains deferred pending evidence of traction and separate maintainer approval.

## v0.1.1 patch release — PUBLISHED

The [v0.1.1 release](https://github.com/drannonymousxx/CodeSqueeze/releases/tag/v0.1.1) is published from `76dfe343fb665e36d89844b00aa860f06081258b`. [Rust CI](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49904253333), [CodeQL](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49904253263), and the [release candidate](https://github.com/drannonymousxx/CodeSqueeze/actions/runs/49904253517) passed, including dependency review, native packaging and installation on Windows x64, Ubuntu x64 and macOS Arm64.

The candidate ZIP matched GitHub's SHA-256 `d692f1a9b4ad8ede84a79d2c8c6029a3e39e3bd11313f26283c5bbc75ecade8b`. The package verifier checked all 12 manifest-listed assets with the project license required. All 13 published files were downloaded anonymously, matched the candidate digests, and passed the package verifier. The bundled provenance records are unsigned. The optional GitHub attestation and draft workflow jobs were skipped. The release was published after checking the uploaded asset digests.

The [production website](https://contextsqueeze.vercel.app/) serves the v0.1.1 archive, checksum and release links after website commit `35535ba63ec3282d5b8bee4ceeb0e6d781795bfe`. The v0.1.0 tag remains at `13a1d79737c929a85d545f3cf7506d886f2b5fa6`. Phase 17 remains deferred pending independent adoption evidence.
