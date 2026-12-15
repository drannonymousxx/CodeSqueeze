# 0010 — Bounded output previews

Phase 11 adds `cs-compress` as a library alongside the core. The library accepts already captured output and has no dependency on the project store, CLI, adapters, or MCP. Its result has a hard byte budget for the body and separate accounting for callers. The same API will be available to the benchmark platform. Source retrieval continues to return evidence through its existing path.

Recognized text blocks prioritize diagnostics, assertions, cause chains and frames. The planner considers bounded neighboring runs and chooses from both ends within a priority tier. It removes only exact duplicates as repeats. Other gaps get explicit markers and text provenance. Oversized critical regions set a flag even when they cannot be retained in full.

JSON uses Serde JSON to validate syntax and a depth-limited span scanner to avoid building a full tree for large arrays. Selected values are copied from normalized input, preserving duplicate keys and numeric spellings. The projected envelope labels sampled values and reports loss. Codec limits, preservation fixtures and the local microbenchmark are in the [compression guide](../architecture/output-compression.md).
