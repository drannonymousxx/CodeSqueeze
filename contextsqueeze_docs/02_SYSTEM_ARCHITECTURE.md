# System Architecture

## High-level architecture

Developer -> Coding Agent -> Agent Adapter/MCP/Hooks -> ContextSqueeze Core -> Local Index/Repository/Git/Session Store -> Ranked Context -> Coding Agent.

## Major components

### CLI
Installation, setup, init, doctor, status, benchmark, configuration, index inspection and diagnostics.

### Core Orchestrator
Owns task-context requests, budgets, ranking, retrieval policy and result assembly. It must not contain agent-specific configuration logic.

### Repository Scanner
Discovers files while respecting `.gitignore`, ContextSqueeze ignore rules, binary/generated/vendor exclusions, file-size limits and symlink safety.

### Language Intelligence
Parses supported languages, extracts symbols/imports/exports/tests and builds relationships. Tree-sitter is the baseline parser; language-specific enrichment is optional behind interfaces.

### Git Intelligence
Current diff, branch, recent commits, co-change signals, tracked/untracked state and optional blame/history signals.

### Search/Index Layer
SQLite metadata + FTS5 textual retrieval. Abstract interfaces must allow future retrieval strategies without rewriting callers.

### Ranking Engine
Combines lexical relevance, symbol relationships, graph distance, git signals, task/session signals, test relationships and penalties for generated/noisy content.

### Context Budgeter
Allocates available context across task description, code, symbols, tests, git evidence and prior session evidence. Must support progressive expansion.

### Provenance Engine
For each returned chunk, records source file/range, reason for inclusion, scoring features and truncation status.

### Session Layer
Stores local, bounded project/session context useful for continuity. Never treat generated summaries as authoritative over source.

### Agent Adapter Layer
Codex, Claude Code, Gemini CLI and future integrations. Adapters translate host capabilities into stable core interfaces.

### Benchmark Harness
Runs controlled baseline vs ContextSqueeze experiments and records tokens/bytes, task outcome, tests, tool calls, latency and resource consumption.

## Boundaries
- `core` knows no host-specific config paths.
- adapters cannot bypass security/path validation.
- storage is accessed through repositories/interfaces, not raw SQL throughout the codebase.
- parsers cannot perform network operations.
- benchmark code cannot contaminate production ranking behavior.
