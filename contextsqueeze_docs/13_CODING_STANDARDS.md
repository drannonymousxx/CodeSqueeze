# Coding Standards

## Rust
- `cargo fmt` required.
- `cargo clippy --all-targets --all-features` with warnings denied in CI after baseline cleanup.
- Avoid `unwrap`/`expect` in production paths unless invariant is locally proven and documented.
- Prefer typed errors in libraries.
- Public APIs documented.
- Minimize `unsafe`; any unsafe block requires justification, tests and review.
- No blocking I/O on async executor threads.
- No premature async where synchronous code is simpler.

## Function/module size
LOC is a smell, not a target. Do not game line counts. Guidelines:
- functions should usually remain focused and often <50 logical LOC;
- investigate files >500-700 logical LOC for mixed responsibilities;
- split crates/modules by domain, not arbitrary line limits;
- generated code/vendor code excluded from LOC quality metrics.

## Complexity
Prefer explicit state machines/domain types over boolean soups. Keep cyclomatic/cognitive complexity low. Deep nesting should be refactored.

## Comments
Explain why/invariants/tradeoffs, not obvious syntax. TODOs require issue/reference or clear owner/reason before release.

## APIs
Stable domain types, explicit units, bounded inputs, cancellation/timeouts where applicable. Avoid leaking storage/host-specific types across layers.

## Commits/PRs
Small coherent commits. Conventional-style prefixes are recommended. Every PR states behavior change, tests, benchmark impact and migration/security implications when applicable.
