# 0003 — Read-only Git signals

## Context and choice

The ranking layer will need current checkout state and recent file relationships. Phase 4 supplies these observations independently of indexing. The CLI asks cs-core for a report. Core applies exact file filtering to a snapshot produced by cs-git. The git2 dependency uses libgit2 with default features disabled. Its local APIs avoid shell argument construction, Git executable discovery and parsing human-readable output. This choice adds native build work and a library dependency. The alternative Git subprocess design would require platform-specific process and output limits.

## Scope and privacy

The selected directory must contain a Git marker. Ordinary directories and subdirectories without that marker produce an absent result. The reader checks the canonical working directory and validates linked worktree backlinks. Bare repositories and other redirected Git layouts are unsupported. A missing initial commit and a detached HEAD are represented separately. The library uses local metadata and Git ignore rules. Repository scripts, hooks and build tools are never invoked by the implementation. No remote operation is requested. Names, commit IDs and timestamps are sensitive. The report omits author data, commit messages, file contents and patch text.

## Diff and history semantics

The current file-level diff compares HEAD to the index and the index to the working tree. Renames are represented as remove/add. Ignored paths and submodule details are excluded. UTF-8 keys use slash separators. The snapshot retains up to 1,024 status entries with keys up to 4,096 bytes. Libgit2 builds its status list before that limit applies, so worktree enumeration can still scale with checkout size. Cancellation is cooperative between observations and history entries. A HEAD change detected during collection invalidates the report. Concurrent edits to the working tree can still affect the observation.

History follows at most 32 first-parent revisions, comparing object IDs and file modes against the first parent. An initial commit compares against an empty tree. Equal subtrees are skipped. The traversal allows 50,000 tree entries across the window, 64 levels, 128 changed paths per revision and 4,096 bytes per key. Missing ancestry, unsupported names and exhausted budgets mark the relevant result partial. These are traversal and output limits. Native library allocation and individual object reads have no wall-clock deadline.

Each complete revision with at most 32 paths contributes one count per unordered pair. A sorted map caches counts for the lifetime of the snapshot. Each invocation reads fresh state. The CLI shows the top 20 pairs by count with lexical tie-breaking. Larger and partial revisions are excluded from pair counts. No persistent Git cache or schema migration is needed. A later cache would require measured reuse and invalidation on history changes.
