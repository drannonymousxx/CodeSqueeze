# Performance Engineering

## Principle
Performance budgets are product requirements, not cleanup work.

## Initial budgets (validate on representative hardware)
- Warm CLI startup: target <100 ms for lightweight commands.
- MCP request overhead excluding indexing: p50 <50 ms, p95 <200 ms for indexed repos where retrieval is local and bounded.
- Incremental refresh for one small changed file: target <100 ms.
- Idle memory: target <100 MB for typical repositories.
- Indexing must remain bounded and stream work rather than loading entire repos into memory.

These are targets, not claims; benchmark before publication.

## Large repository strategy
- incremental indexing
- bounded worker pool
- streaming file reads
- skip binary/vendor/generated content
- lazy deep analysis
- cache parsed metadata
- batch SQLite writes in transactions
- avoid N+1 SQL patterns
- indexes on hot query paths

## Profiling
Use release builds and platform-appropriate profilers. Optimize only measured hotspots. Record benchmark baselines before large performance changes.

## Regression gates
CI should track deterministic micro/integration performance tests where stable enough. Major regressions require justification.
