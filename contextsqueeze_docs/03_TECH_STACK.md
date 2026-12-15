# Technical Stack

## Core language: Rust
Use stable Rust with a workspace. Reasons: native distribution, performance, memory safety, concurrency, strong CLI ecosystem and reuse with Tauri later.

Recommended baseline libraries (validate current maintenance before adoption):
- `clap`: CLI.
- `tokio`: async runtime where asynchronous I/O is justified.
- `serde` / `serde_json`: serialization.
- `rusqlite` or `sqlx` SQLite support: choose one after prototype benchmarking; prefer minimal operational complexity.
- SQLite FTS5: local full-text index.
- `tree-sitter` + language grammars: AST parsing.
- `git2` or bounded git subprocess wrapper: select through an ADR based on compatibility/performance.
- `tracing`: structured local diagnostics.
- `thiserror` / `anyhow`: typed library errors + application boundaries.
- `rayon`: only for proven CPU-parallel indexing workloads.
- `criterion`: microbenchmarks where useful.

## Protocols
- MCP for standardized agent tool integration where supported.
- Host hooks/configuration only inside adapters.
- JSON-RPC/stdio where required by MCP host implementation.

## Storage
- SQLite.
- FTS5.
- Explicit schema migrations.
- WAL only if benchmarks demonstrate a benefit and lifecycle is safe.
- No cloud DB in OSS core.

## Desktop, later
- Tauri 2.x + React + TypeScript.
- Reuse Rust core as library crates.
- Desktop reads local database/API; no separate hosted analytics backend required.

## Website, later
Static-first documentation/marketing site. Next.js/Astro/etc. is secondary and must not become a core dependency.

## CI/CD
GitHub Actions for formatting, lint, tests, security/license checks, multi-platform builds and release artifacts.

## Supported platforms target
- Linux x86_64 initially.
- macOS Apple Silicon + x86_64.
- Windows x86_64.
- ARM/Linux and Windows ARM after demand/CI feasibility.

## Language support sequence
Start with TypeScript/JavaScript, Python and Rust. Add Go/Java/C++/C#/Kotlin based on contributions and demand. Unsupported languages still receive safe lexical/file-level retrieval.
