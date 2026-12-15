# Product Vision

## Mission
Give coding agents the smallest sufficient, explainable context required to complete software-engineering tasks correctly.

## Product thesis
Coding agents waste context on duplicated logs, broad file reads, generated artifacts, irrelevant repository regions, repeated tool output, and context rediscovery. ContextSqueeze should create an agent-independent local context layer that understands repository structure and progressively supplies relevant evidence.

## Users
- Developers using Codex, Claude Code, Gemini CLI and other agentic coding tools.
- OSS maintainers and teams with large repositories/monorepos.
- Privacy-conscious developers who do not want an additional cloud copy of their source.

## V1 value proposition
- Local-first.
- One-command setup.
- Reduce unnecessary context consumption.
- Preserve task completion quality.
- Explain why context was selected.
- Provide reproducible before/after benchmarks.

## Non-goals for V1
- Building another LLM.
- Hosted source-code processing.
- Team SaaS administration.
- Cloud vector database.
- Mandatory authentication.
- Paid desktop dashboard before OSS demand is proven.

## North-star metric
Useful Context Efficiency: successful engineering outcomes per unit of context consumed. Token reduction alone is not success if task quality falls.

## Competitive objective
Do not clone context-mode. Compete on repository intelligence, native distribution, task-oriented context bundles, progressive retrieval, provenance, local cross-agent continuity, benchmark rigor, and installation quality.
