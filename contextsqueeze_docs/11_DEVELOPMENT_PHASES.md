# Development Phases

Each phase ends with tests, docs, benchmark evidence where relevant, and a gate. Do not begin dependent work while a gate is red unless explicitly recorded.

## Phase 0 — Foundation and competitor baseline
- finalize specs/ADRs
- initialize repo/workspace/CI
- capture competitor capabilities and reproducible baseline tasks
- define benchmark methodology
Gate: clean CI + documented baseline.

## Phase 1 — Core CLI/config/platform layer
- CLI skeleton
- platform paths
- config schema/versioning
- diagnostics/error model
- `version`, `paths`, `doctor` skeleton
Gate: builds/tests on Linux/macOS/Windows.

## Phase 2 — Storage/index foundation
- SQLite schema/migrations
- scanner/ignore rules
- fingerprints
- incremental index
- FTS5
- GC/clean
Gate: deterministic indexing and incremental-update tests.

## Phase 3 — Parsing and repository intelligence
- parser abstraction
- TS/JS, Python, Rust parsers
- symbols/imports/exports/tests
- graph model
Gate: golden parser fixtures and graceful unsupported-language fallback.

## Phase 4 — Git intelligence
- diff/branch/status/history signals
- co-change cache where useful
Gate: Git/non-Git repos both function; bounded history operations.

## Phase 5 — Retrieval/ranking/budget/provenance
- candidate generators
- scoring feature model
- chunking
- context budgeter
- provenance
- progressive retrieval handles
Gate: golden relevance tests + performance budgets.

## Phase 6 — MCP server
- protocol transport
- context/search/symbol/project tools
- validation/timeouts/cancellation
Gate: protocol tests + local E2E client.

## Phase 7 — Codex adapter
- detection/setup/backup/doctor/uninstall
- E2E acceptance
Gate: fresh machine-style setup test and rollback.

## Phase 8 — Claude Code adapter
Same quality bar as Phase 7.

## Phase 9 — Gemini CLI adapter
Same quality bar as Phase 7.

## Phase 10 — Session continuity and cross-agent local context
- bounded session state
- source-backed memory/provenance
- cross-adapter project identity
Gate: switching hosts does not corrupt state or treat stale summaries as source truth.

## Phase 11 — Deterministic output compression
- logs
- JSON
- test/lint output
- stack traces
Gate: preservation tests for errors/critical regions.

## Phase 12 — Benchmark platform
- baseline runner
- ContextSqueeze runner
- competitor runner where appropriate
- metrics schema
- export/share-safe reports
Gate: reproducible benchmark on multiple repos/tasks.

## Phase 13 — Hardening
- fuzz/property tests
- malicious repo fixtures
- concurrency
- crash recovery
- DB corruption/migration handling
- resource bounds
Gate: security/performance checklist green.

## Phase 14 — Packaging/release
- signed/checksummed release artifacts where feasible
- installers/package managers
- update strategy
- SBOM/provenance
Gate: clean-machine installation on supported OSes.

## Phase 15 — OSS launch readiness
- README/demo
- docs
- CONTRIBUTING/SECURITY
- issue templates
- good-first-issues
- public benchmark methodology
Gate: external developer can install and succeed without maintainer help.

## Phase 16 — Post-launch intelligence
Use real issues/benchmarks to improve ranking, adapters, languages and installation. Do not build Pro before usage data supports it.

## Phase 17 — Desktop/Pro decision
Only after explicit traction criteria. Tauri/React local dashboard, licensing/payment architecture separated from OSS core.
