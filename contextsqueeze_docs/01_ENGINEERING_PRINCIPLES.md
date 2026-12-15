# Engineering Principles

1. Local-first by default.
2. Deterministic techniques before LLM-based techniques.
3. Never trade correctness for impressive compression numbers.
4. Progressive retrieval beats premature bulk context.
5. Every selected context item should be explainable.
6. Adapters isolate agent-specific behavior from the core engine.
7. Index incrementally; do not repeatedly rebuild unchanged repositories.
8. Bounded memory, CPU, disk and output sizes are mandatory.
9. Fail open safely: if ContextSqueeze cannot confidently help, allow the agent to retrieve original source rather than hallucinating missing context.
10. Preserve source fidelity: never silently alter code used as evidence.
11. Offline operation must remain a first-class path.
12. Public APIs and persisted schemas require explicit versioning/migrations.
13. Benchmark claims must be reproducible.
14. No hidden telemetry. Any future telemetry must be opt-in and documented.
15. Keep the core small. Features belong in modules/crates with clear ownership.

## Architecture decision records
Material architectural changes require an ADR under `docs/adr/`. Each ADR contains context, decision, alternatives, consequences and migration impact.

## Dependency policy
- Prefer mature, maintained dependencies.
- Avoid dependencies for trivial functionality.
- Pin lockfiles.
- Audit licenses and known vulnerabilities.
- No network dependency in the core execution path unless explicitly required by an agent adapter.
