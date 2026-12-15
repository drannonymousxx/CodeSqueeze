# Definition of Done

A feature is done only when applicable conditions are satisfied:

## Correctness
- Acceptance criteria implemented.
- Unit/integration/E2E tests added as appropriate.
- Error/edge cases handled.

## Quality
- `cargo fmt` clean.
- Clippy clean under project policy.
- No unexplained TODOs, dead code or debug prints.
- Public behavior documented.

## Security/privacy
- Inputs bounded/validated.
- No new unintended network/data-upload path.
- Secrets not logged.
- Path/process behavior reviewed for untrusted repositories.

## Performance
- No known material regression.
- Relevant benchmarks run for hot-path changes.
- Resource usage remains bounded.

## Compatibility
- Migrations/config changes tested.
- Agent configuration changes are idempotent and reversible.
- Supported platforms considered.

## Evidence
- Commands/tests actually executed are recorded.
- Benchmark numbers are machine-generated, not estimated.
- Phase gate updated truthfully.

## Documentation
- User docs updated for user-visible changes.
- Architecture/ADR updated for architectural changes.
- CHANGELOG entry added when release-relevant.
