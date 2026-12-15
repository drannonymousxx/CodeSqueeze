# Testing and Benchmarks

## Test pyramid
### Unit
Ranking features, budget packing, parsers, config validation, path safety, log compression, migrations.

### Integration
SQLite + FTS, incremental index, Git signals, MCP calls, adapter configuration patching.

### End-to-end
Fresh install/setup -> index repo -> host request -> retrieved context -> cleanup/rollback.

### Property/fuzz
Parsers, path handling, chunkers, JSON/log processors, MCP input boundaries where practical.

## Benchmark dimensions
Never publish token savings alone.

For controlled tasks record:
- baseline input/output tokens when host exposes reliable accounting
- returned bytes/chars as secondary metrics
- task success
- test pass/fail
- patch correctness
- tool-call count
- elapsed time
- retrieval latency
- indexing time
- peak memory/CPU where measurable
- context precision/recall on curated fixtures

## Competitive benchmark
Same model/version, repo commit, prompt, environment, tool permissions and task. Compare raw agent, target competitor where legally/technically practical, and ContextSqueeze. Run multiple trials when nondeterminism matters. Publish harness and methodology.

## Golden fixtures
Create small synthetic repos where the correct relevant files/symbols are known. Ranking changes must pass golden relevance expectations.

## No benchmark gaming
Do not hard-code benchmark repositories/tasks, special-case competitor outputs, or exclude failed trials without documented methodology.
