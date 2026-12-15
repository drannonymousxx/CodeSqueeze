# 0002 — Syntax facts and dependency edges

## Context

Phase 3 needs reproducible source ranges and local dependencies while preserving lexical retrieval for unrecognized or incomplete files. Source files may be edited between runs. The project index supplies the snapshot boundary.

## Decision

Core dispatches by extension to cs-parser-ts (ts, tsx, mts, cts, js, jsx, mjs, cjs), cs-parser-python (py, pyi) or cs-parser-rust (rs). The cs-parser adapter binds a compiled Tree-sitter grammar to a named-node visitor. Each new or changed file gets a fresh parser. Visitors use original UTF-8 byte offsets. The graph contains file nodes, file-owned declarations, tests, exports, and import edges with source spans.

- JS-family extraction recognizes named declarations, methods, variable and arrow bindings, ES imports and exports, string-literal require and dynamic imports, common CommonJS assignments and literal test/it calls.
- Python recognizes functions, classes, test_ functions, module imports and public top-level declarations. Literal list or tuple assignments to __all__ override implicit exports.
- Rust recognizes functions, types, traits, constants, modules, use declarations, unrestricted pub exports and common test attributes.

The cs-graph candidate generator operates on slash-separated index keys. It handles relative JS-family paths, Python dotted modules and common Rust crate, module, self and super paths. One read transaction resolves the first matching indexed candidate for each import. Missing targets remain unresolved. This avoids persistent stale links after additions and deletions. Grouped imports, shadowing, aliases, macros, dynamic exports and custom build layouts can require compiler-level resolution. Test markers indicate syntax conventions only.

## Limits and privacy

Parsing is local and never invokes the project's compiler, interpreter or tests. The grammars are native dependencies compiled during the build. Input is capped at 256 KiB, with 20,000 Tree-sitter progress callbacks, 100,000 traversal steps, depth 256, 2,048 facts and 512 bytes per name. Budget exhaustion and syntax errors discard partial results and preserve lexical indexing. Cancellation aborts the refresh. The database now includes names, module specifiers and test titles, which can be sensitive. The inspect command intentionally displays these escaped values. It reads indexed keys only.

## Alternatives and migration

Storing a full syntax tree would duplicate source-derived state and increase disk usage. Schema v2 stores per-file analysis status and normalized observations with foreign-key cleanup. Migration runs transactionally on index initialization after project identity validation. Existing v1 search remains readable before migration. Pending files are analyzed on refresh even when their content hashes match. Changes and removals reconcile facts in the same transaction as FTS. A failed backfill can be retried. Future extraction changes that invalidate cached facts require a migration that marks affected rows pending.
