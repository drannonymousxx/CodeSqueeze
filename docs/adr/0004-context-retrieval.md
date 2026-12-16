# 0004 — Source-backed task context

## Request flow

The CLI adds `context` while preserving literal `search`. The core request accepts a task, a byte budget, optional continuation and ranking weights. Core refreshes the existing project index before retrieval. One SQLite read transaction supplies FTS hits, exact syntax names, indexed import targets, file hashes and syntax ranges. The Git reader supplies working-tree and recent history features when available. A Git error leaves lexical and syntax retrieval usable. Session signals arrive with the Phase 10 session store.

The first 12 distinct task terms drive lexical and exact-name generation. For each generator and term, the highest 16 matches are retained. FTS orders by relevance with a binary path tie-breaker. The top 24 seeds can yield up to 48 scored candidates. The six leading seeds expand imports one hop. Incoming expansion looks for filenames mentioned in candidate importers and confirms the edge against the indexed resolver. It is heuristic and can miss aliases or generic module stems. Recent Git co-changes propose up to 12 additional indexed paths. Git status, the eight newest revisions and test declarations also inform scoring. Generated paths and large files receive penalties.

The versioned default score sums weighted features. Integer weights and lexical path tie-breaking support reproducible results. Core clients can supply alternate weights for tuning. Source provenance carries the score, feature values, path, exact half-open UTF-8 byte range and boundary/truncation flags. The first returned chunk controls the low-confidence recommendation. An exact symbol or at least two matched terms avoids that recommendation unless source changed during the read.

## Source and budgets

The source reader reuses the scanner's capability-relative traversal and no-follow behavior. It only opens indexed keys, caps each read at one MiB, and verifies the result against the indexed hash before using syntax offsets. Unavailable or changed files are skipped and reported. Quoted CLI output escapes controls in names and source. Evidence is verbatim after decoding that quoting and may contain sensitive local content. The command sends no source over the network and stores no queries, snippets or continuation state. The existing SQLite schema and symlink protection stay in place.

Packing prefers complete matching declarations within the byte limit. The fallback returns up to 12 lines around a lexical hit, with a UTF-8 boundary cut only if a line exceeds the per-chunk limit. Identical file bodies are collapsed before pagination; repeated chunk bodies are suppressed within a page. Each page carries at most eight chunks, each at most 4,096 bytes. The default source budget is 4,096 bytes and the accepted range is 64 to 32,768. Diagnostic metadata and display quoting have their own structural limits outside the source-byte budget. Hosts can translate their allocation into this conservative byte budget.

A continuation binds the next position to the checkout, task, budget, ranking version, weights and candidate identities and features. Every page independently refreshes and verifies the current candidate list. When relevant inputs change, the caller must restart. A handle orders a bounded shortlist and conveys no permission to open arbitrary paths.

Ranking profile 2 keeps the original scoring weights. If a ranked chunk would exceed the remaining budget, a declaration whose name matches a task term can contribute its first line. The range remains byte-faithful and is marked truncated with no complete syntax boundary. The next page starts with the same candidate so its fuller excerpt stays available. Earlier continuation handles must be regenerated after upgrading.

When a fitting exact declaration is available, excerpt selection uses the indexed range directly after verifying the current source. The narrowest declaration and earliest byte offset still break ties. Excerpt selection scans lexical anchors when no fitting exact declaration exists. The scoring rules, source hash verification, and existing continuation fingerprints stay the same.

Context retrieval starts its read transaction on the connection that committed the refresh. This avoids a second open and schema check while keeping the ranking reads in one committed snapshot.

## Limits

No result proves that a repository lacks a symbol. Candidate windows, the index exclusion rules, lexical fallback, shallow history and bounded relationship discovery can omit hits. Whole-checkout refresh and Git status enumeration can dominate wall time, especially on Windows. Cancellation is cooperative around scans, candidate reads and packing. SQLite and individual native Git operations do not have a wall-clock deadline. There is no persistent ranking cache, schema migration or new runtime dependency.
