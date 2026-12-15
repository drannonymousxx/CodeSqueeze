# Context Intelligence Engine

## Pipeline
1. Accept task/query + host capabilities + token/context budget.
2. Resolve repository/project identity.
3. Incrementally refresh changed-file metadata.
4. Generate candidates using FTS, symbols, graph edges, git and session signals.
5. Score candidates.
6. Expand high-value relationships (definitions, callers/imports, tests) within bounded depth.
7. Chunk source using syntax-aware boundaries when available.
8. Deduplicate/penalize repeated or generated content.
9. Pack evidence into budget.
10. Attach provenance.
11. Return context plus continuation handles for progressive retrieval.

## Ranking
Implement scoring as configurable features rather than one opaque algorithm. Initial features:
- lexical/task similarity
- exact symbol match
- definition/reference relationship
- import/dependency graph distance
- current diff membership
- recent related commit
- co-change frequency
- test relationship
- session recency/relevance
- generated/vendor penalty
- oversized-file penalty

Weights must be benchmark-tunable and versioned.

## Chunking
Prefer AST/symbol boundaries. Fall back to line windows. Always preserve file path and exact source range. Do not return malformed code fragments when a nearby syntactic boundary fits budget.

## Compression
Use deterministic transformations for logs/JSON/tool output: dedupe repeated lines, collapse repeated stack frames, retain first/last/error regions, structural JSON projection, bounded sampling. Never modify source-code evidence semantically.

## Progressive retrieval
Every response may include continuation/search identifiers so an agent can request deeper evidence. Initial context should be conservative; retrieval should expand when uncertainty rises.

## Quality safeguards
- Confidence threshold below which raw/source retrieval is recommended.
- Never claim absence based solely on a partial index.
- Index status included in diagnostics.
- Detect stale index and refresh before authoritative retrieval.
