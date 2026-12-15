# 0001 — Local index lifecycle

## Context

Phase 2 needs repeatable lexical discovery, incremental changes and a durable snapshot for each checkout. The CLI selects its working directory explicitly. This works for Git worktrees and ordinary directories.

## Decision

The CLI calls `cs-core::project::Project`. Core canonicalizes the root and rejects overlap with application data. A BLAKE3 digest of the canonical native path names a database under the platform data directory. Every open checks the stored native root bytes. Windows uses UTF-16LE and Unix uses native bytes. Separate paths isolate worktrees and copies. A move selects a fresh identity. Reusing a directory reuses its last snapshot until refreshed. Users should index after replacing a checkout.

`cs-index` uses capability-relative directory handles and no-follow opens. It skips symlinks, Windows reparse points, nonregular files, non-UTF-8 names and text, NUL-containing files and common generated outputs. Each directory contributes Git-style rules from `.gitignore` then `.contextsqueezeignore`. The closest matching directory wins, with the last matching rule within it taking precedence. Pruned directories and built-in exclusions cannot be reopened by child rules. Application data and its ancestors must be trusted private user locations.

| Bound | Policy |
|---|---|
| Regular candidate | Skip above 1 MiB |
| Ignore file | 64 KiB each, 1,024 combined lines per directory, 4,096 bytes per line |
| Ignore inputs | 4 MiB total |
| Traversal | 64 directory levels, 250,000 entries, 4,096 encoded bytes per relative path |
| Candidate reads | 512 MiB total |
| Search | 512 query bytes, 50 sorted paths |

Traversal limits, unsafe rules, inaccessible entries and cancellation abort the update. The core checks cancellation between entries. The scanner reads one file at a time, computes BLAKE3 and streams it to `cs-storage`. Rehashing catches same-size edits even when timestamps are preserved. A live checkout can change during a scan. Rerun after edits for current results.

## Persistence and alternatives

Bundled SQLite through synchronous rusqlite supplies FTS5 without an external service or async runtime. Schema v1 records identity, initialization state, relative paths, sizes and content digests. Contentless FTS5 stores searchable tokens and positions. Search quotes the input as one parameterized phrase. A single immediate transaction owns the refresh. A temporary table tracks observed paths for deletion reconciliation. Readers see committed data, writers serialize and lock waits time out after five seconds. A failed first scan leaves an unready index. A later failure preserves the preceding snapshot. SQLite uses rollback journaling and a 4 MiB page-cache target. WAL would add persistent sidecars and requires performance evidence before adoption.

## Migration and recovery

Initialization sets the application ID, schema version and root in one transaction on an empty database. Unknown versions and foreign databases fail closed. Future versions require explicit transactional migration steps. Keep incompatible or damaged files for inspection. The application never resets them automatically. `clean` deletes derived records inside a transaction. `gc` runs FTS optimization then VACUUM, each safe to retry. Compaction requires temporary disk space. A logical clear does not guarantee secure erasure.
