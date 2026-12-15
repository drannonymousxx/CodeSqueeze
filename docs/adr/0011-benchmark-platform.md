# 0011 — Reproducible benchmark runners

Phase 12 adds a workspace-only benchmark package. It calls core retrieval and session APIs and the existing compressor. Measurements and fixture manifests have no dependency path back into production. Each workload chooses a baseline with the same input and evaluates preregistered evidence, independently of byte and timing measurements.

The local executable supervises the same binary in bounded per-trial workers over disposable fixtures. In-process timings exclude this isolation cost. Explicit export constructs JSON and Markdown from one run. The model grading command consumes observations from a separately managed experiment. A passive, pinned context-mode adapter uses its documented MCP tools and reports the different byte and timing boundaries.

Alternatives included making every trial an MCP end-to-end interaction or driving a paid model by default. Library-level measurements isolate repository, session and compression work. Existing MCP release tests cover transport and real-host launch, with a separate microbenchmark for wire overhead. The grader allows a model experiment without putting provider credentials or API calls in the core suite. Existing Phase 2–11 measurement scripts remain reproducible. There is no product database or configuration migration.
