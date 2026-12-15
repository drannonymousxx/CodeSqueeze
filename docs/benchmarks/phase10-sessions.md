# Phase 10 session handoff benchmark

The engineering blueprint assigns model task-quality and competitor benchmarking to Phase 12. This report measures whether a handoff returns the same verified source as a new retrieval for one small checkout, what each operation costs, and what happens when the saved evidence changes.

## Reproduction

From implementation commit `b3cdf0d269d8bf95cd0c99eddfa4010303621376`, build the locked release binary and run the harness with its commit.

```sh
cargo build --locked --workspace --release
python -B benchmarks/phase10_sessions.py target/release/contextsqueeze b3cdf0d269d8bf95cd0c99eddfa4010303621376
```

Use `contextsqueeze.exe` on Windows. The harness builds 41 deterministic Rust source files in an isolated checkout. It initializes an MCP author process, retrieves context with an empty index, saves a handoff and shuts down the author. A second process warms up both calls, then alternates their order across 21 paired trials. Timings include MCP stdio and client response parsing. They exclude process startup and initial fixture construction. The timeout is 15 seconds and the retrieval budget is 4,096 source bytes. The harness emits raw trial values, binary and fixture hashes, commit, platform, runtime and timestamp as schema 1 JSON.

The recorded runs used ContextSqueeze 0.1.0, Windows 11 build 26300 with Python 3.14.0 and Ubuntu 24.04 WSL2 with Python 3.12.3. Both ran on an AMD Ryzen 7 8840HS x86-64 host on December 15, 2026. The WSL2 kernel was 6.18.58.1 and exposed 15,627 MiB of memory. Fixture SHA-256 was `80f5de5e12af219b021c9879efde87aa7e5e35cdaf72255b4fce8c6e8d8a350c`.

## Measured results

| Host | Operation | Matches | Min | Median | p95 | Max |
|---|---|---:|---:|---:|---:|---:|
| Windows | Fresh context retrieval | 21/21 | 93.50 ms | 110.90 ms | 132.95 ms | 172.92 ms |
| Windows | Resume and verify | 21/21 | 14.15 ms | 17.50 ms | 24.64 ms | 24.93 ms |
| WSL2 | Fresh context retrieval | 21/21 | 3.42 ms | 4.54 ms | 5.26 ms | 5.29 ms |
| WSL2 | Resume and verify | 21/21 | 1.46 ms | 1.72 ms | 2.21 ms | 2.25 ms |

Both paths returned the same 35 source bytes in every warm trial. The structured JSON result was 631 bytes for fresh retrieval and 379 bytes for resume, a 39.9% reduction in structured response bytes for this fixture. This count excludes the JSON-RPC envelope and fallback text copy, and the benchmark has no provider token data.

The first context request took 205.80 ms on Windows and 102.55 ms on WSL2. The first save added 59.49 ms and 59.15 ms respectively. The fixture database occupied 53,248 bytes on both hosts. Resume saves warm retrieval work when the handoff already exists. A single-use handoff adds a write, and initial indexing is still required to save evidence.

After a source edit, resume returned `changed` without text on both hosts. It took 16.70 ms on Windows and 2.37 ms on WSL2. Fresh retrieval then returned the new source in 167.53 ms and 51.98 ms respectively. Resume correctly withholds stale evidence but cannot replace fresh retrieval when a task needs the edited code.

## Outside this measurement

Coding-task completion, tests on agent-written patches, model tokens, peak memory, CPU cost, large repositories and context-mode were not measured. These results support a local handoff latency and correctness claim limited to this fixture.
