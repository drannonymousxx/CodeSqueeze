# Codex Execution Protocol

This file governs autonomous implementation.

## Before coding
1. Read all source-of-truth docs.
2. Inspect current repository state; never assume files/features exist.
3. Identify active development phase and gate.
4. Produce a short implementation plan tied to acceptance criteria.
5. Do not silently change architecture; create/propose ADR for material deviations.

## During implementation
- Work phase-by-phase.
- Keep diffs scoped.
- Run formatter/linter/tests frequently.
- Add tests with behavior changes.
- Preserve backwards compatibility unless phase explicitly permits breakage.
- Never fabricate benchmark numbers or mark unexecuted tests as passed.
- Never add cloud services, telemetry or LLM APIs without explicit approval.
- Never expose secrets.

## Required phase completion report
For every phase output:
- status: PASSED / PARTIAL / BLOCKED
- implemented items
- files/modules changed
- tests run and exact results
- benchmark/performance results where applicable
- security/privacy impact
- known limitations
- manual actions required
- remaining gate failures
- recommended next phase

## Stop conditions
Stop and report BLOCKED when:
- required credentials/manual host action is unavailable;
- architecture decision conflicts with specs;
- a destructive migration is required without approval;
- tests reveal correctness regression that cannot be safely resolved within scope;
- benchmark methodology would require fabricated/unreliable data.

## Efficiency
Do not rewrite working modules for aesthetics. Prefer targeted changes. Avoid speculative abstractions until at least two concrete consumers justify them.
