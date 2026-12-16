# Post-launch evidence and improvements

## Public baseline

The first review after v0.1.0 found two stars, no forks, no pull requests, and three open starter issues filed by the maintainer. All three had zero comments. GitHub reported three downloads of the Windows archive, two of the Linux archive, and three of the macOS archive. These totals include launch verification traffic. They do not measure unique installs, independent adoption or retention. [Issues](https://github.com/drannonymousxx/CodeSqueeze/issues) · [Pull requests](https://github.com/drannonymousxx/CodeSqueeze/pulls) · [Release](https://github.com/drannonymousxx/CodeSqueeze/releases/tag/v0.1.0)

The first pass addresses the [context-budget help](https://github.com/drannonymousxx/CodeSqueeze/issues/1), [benchmark version](https://github.com/drannonymousxx/CodeSqueeze/issues/2) and [Unicode path coverage](https://github.com/drannonymousxx/CodeSqueeze/issues/3) issues. The Windows launch runs also exposed slow startup and ambiguous setup failures. The [installation guide](../install.md#verify-and-install) and [quick start](../quickstart.md#troubleshooting) now distinguish basic CLI checks, a stale adapter executable, and a registered MCP server that the agent cannot use.

## Retrieval evidence

The [Phase 13 benchmark](../benchmarks/phase13-results.md#generated-scale-fixture) found a large checkout refresh cost. Source is still read and hashed under the existing bounds. The Phase 16 change removes a smaller avoidable cost in excerpt selection. A verified source file with a fitting exact declaration can use the indexed range without scanning every line for a lexical anchor. Selection keeps the same size and offset tie breakers, fallback, source hash and continuation rules.

A Windows x64 microbenchmark compiled the old and new excerpt selector into one executable at Rust 1.100.1 optimization level 3. The fixture contained 22,000 repetitions of `// routine implementation notes\n` followed by a 34-byte `invoice_total` declaration and a newline. It passed one indexed function observation at byte offset 704,000 to both selectors, with a 4,096-byte chunk limit. After warmup, nine batches of 20 calls alternated which implementation ran first. The range and syntax-boundary flag agreed in both cases.

| Query | Previous median / p95 | Phase 16 median / p95 |
|---|---:|---:|
| Exact declaration `invoice_total` | 2,687 / 2,817 µs | 0.07 / 0.21 µs |
| Lexical fallback `routine` | 2,465 / 2,755 µs | 2,568 / 2,775 µs |

The small exact-selector timing is near the measurement floor. The measurement excludes parsing, refresh, Git, source reads and verification, MCP, and process startup. The fallback median was 4.2% slower in this sample. The full checkout refresh remains unchanged and is the major open large-checkout issue.

## Next evidence to collect

Review public issue and PR activity and per-platform release download totals at the next release decision. For actionable reports, record the version, platform, host or language, and a sanitized reproduction. Prefer a pinned fixture and verify the same case before and after a fix. Keep benchmark byte counts separate from provider-reported tokens and retain failed or partial trials. Report vulnerabilities through the [private reporting route](../../SECURITY.md).

The current evidence supports the existing TypeScript, JavaScript, Python and Rust extraction matrix. Keep Claude local scope restrictions for linked worktrees and submodules until there is a reproducible host-side check. The documented Gemini CLI Node 24 shutdown issue remains distinct from the passing Node 22 configuration. There is insufficient usage or retention evidence for a Desktop or Pro decision.
