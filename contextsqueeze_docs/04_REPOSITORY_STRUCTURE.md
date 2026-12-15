# Repository Structure

Use a Rust workspace and keep public boundaries explicit.

```text
contextsqueeze/
├─ Cargo.toml
├─ Cargo.lock
├─ LICENSE
├─ README.md
├─ SECURITY.md
├─ CONTRIBUTING.md
├─ CHANGELOG.md
├─ .github/
│  ├─ workflows/
│  ├─ ISSUE_TEMPLATE/
│  └─ PULL_REQUEST_TEMPLATE.md
├─ crates/
│  ├─ cs-core/              # orchestration/domain types
│  ├─ cs-cli/               # CLI executable
│  ├─ cs-config/            # config + validation
│  ├─ cs-storage/           # SQLite/migrations/repositories
│  ├─ cs-index/             # scanning/index pipeline
│  ├─ cs-parser/            # parser abstractions
│  ├─ cs-parser-ts/
│  ├─ cs-parser-python/
│  ├─ cs-parser-rust/
│  ├─ cs-search/            # FTS/retrieval
│  ├─ cs-graph/             # symbols/dependency relationships
│  ├─ cs-git/               # git intelligence
│  ├─ cs-ranking/           # ranking/scoring
│  ├─ cs-budget/            # context budgets/packing
│  ├─ cs-provenance/        # why context was selected
│  ├─ cs-session/           # bounded local continuity
│  ├─ cs-mcp/               # MCP server/protocol
│  ├─ cs-adapter-api/       # stable host adapter contract
│  ├─ cs-adapter-codex/
│  ├─ cs-adapter-claude/
│  ├─ cs-adapter-gemini/
│  └─ cs-benchmark/         # benchmark harness
├─ benchmarks/
│  ├─ fixtures/
│  ├─ tasks/
│  └─ results/              # generated results excluded as appropriate
├─ tests/
│  ├─ integration/
│  ├─ e2e/
│  └─ fixtures/
├─ docs/
│  ├─ architecture/
│  ├─ adr/
│  ├─ development/
│  └─ benchmarks/
├─ scripts/
├─ packaging/
│  ├─ homebrew/
│  ├─ winget/
│  └─ installers/
└─ desktop/                 # add only when Pro/Desktop starts
```

## Rules
- No `utils` dumping ground. Name modules by domain responsibility.
- Cyclic crate dependencies are prohibited.
- `cs-core` should remain lightweight and depend on abstractions, not adapters.
- Generated benchmark artifacts, local databases and repositories must be ignored from git.
- Test fixtures must never contain real secrets/private repositories.
