# Benchmark methodology

Use the [reproduction guide](phase12-platform.md) to build the locked runner, inspect the pinned corpus, and export JSON and Markdown. Use `--quick` to check correctness on a new machine. Omit it for the full seven trials per case and runner.

| Workload | Baseline and comparison | What counts as success |
|---|---|---|
| Output compression | Deliver the original captured bytes or use the production compressed preview | Every predeclared error or diagnostic literal survives |
| Source retrieval | Bounded literal search or the production ranker on the same synthetic repository, query, and budget | Expected paths and excerpts are present. The report also records precision, recall, and first relevant rank |
| Session resume | Retrieve fresh source or resume and verify saved references from the same initial request | Required source is verified, and stale references withhold superseded text |
| Optional context-mode | Pinned passive MCP indexing and one native search page with the same fixture files and query | The same required text appears in returned sections. Its displayed MCP bytes have a different measurement boundary |
| Model tasks | Run separately with the same agent, model, prompt, repository commit and permissions across strategies | Objective navigation and behavior answers, graded from an external observation file |

Each deterministic trial runs in an isolated worker with its own scratch directory. Repository workloads use pinned fixture checkouts. Runner order alternates. Retrieval and resume time the warm operation after setup and record preparation separately. Median is the middle of the sample and p95 is the nearest-rank 95th percentile. Compare timings on the same hardware, OS, filesystem and build when possible. CI checks correctness and records results without hard timing thresholds.

The reports retain partial evidence, misses, timeouts, product failures, and infrastructure failures. Unavailable metrics remain null. Bytes count delivered data. The deterministic suite has no provider-reported token usage or tokenizer estimates. Model experiments can supply provider counts or estimates from an identified tokenizer in distinct fields. The current model grader measures objective answers. There are no published live coding-task or patch-quality results.

## Read the results

- [Initial controlled comparison](phase12-results.md) includes the 256-byte ambiguity miss, where lexical recall was higher, and the five 1,024-byte tasks, where lexical search used fewer bytes and less time. ContextSqueeze ranked the target earlier on two of those tasks. The pinned context-mode first page matched the local runners on edited-source evidence and missed some or all required evidence in the other tasks. This experiment does not cover an agent following a continuation.
- [Hardening rerun](phase13-results.md) includes the corrected narrow-budget evidence, a retained timeout, the successful repeat, and the 10,000-file Windows latency measurements.
- [Compression microbenchmarks](phase11-compression.md) include both the unchanged small fixture and large reductions on synthetic repeating outputs. [Session measurements](phase10-sessions.md) record verified resume and stale-source withholding.

The runner can reproduce versioned per-trial JSON from the [shipped manifest](../../benchmarks/phase12/corpus.json). Its deterministic exports include workload IDs, digests, statuses, and numeric measurements. Keep private experiment metadata, source, prompts, and transcripts outside shared reports. See [report fields, isolation and privacy](phase12-platform.md).
