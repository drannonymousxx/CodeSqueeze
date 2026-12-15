# Observability and Development Tracking

## Local diagnostics
Use structured `tracing` with levels. Default output concise. Debug mode may expose detailed timings but must redact secrets/source where possible.

## Internal metrics
Measure locally:
- index duration/files changed
- retrieval latency
- candidate counts
- ranking stages
- context budget utilization
- chunks selected/rejected
- DB size
- cache hit/miss
- errors/timeouts

No automatic upload.

## Development tracking
Maintain:
- GitHub Issues for bugs/features.
- Milestones matching development phases.
- Project board columns: Backlog, Ready, In Progress, Review, Blocked, Done.
- ADRs for architecture changes.
- `CHANGELOG.md` for user-facing changes.

## Issue requirements
Each engineering issue should include problem, scope, acceptance criteria, tests, dependencies and phase/milestone.

## Phase status
Maintain `docs/development/STATUS.md` with each phase: NOT STARTED / IN PROGRESS / BLOCKED / PARTIAL / PASSED, evidence links, remaining work and gate result.
