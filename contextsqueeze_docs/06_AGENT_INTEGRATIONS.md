# Agent Integrations

## Adapter contract
Every host adapter implements detection, installation/configuration, health check, uninstall/rollback and capability reporting.

Core adapter API conceptually exposes:
- `detect()`
- `install()`
- `doctor()`
- `uninstall()`
- `capabilities()`
- `config_backup()` / `restore()`

## Initial hosts
1. Codex
2. Claude Code
3. Gemini CLI

Do not assume identical MCP/hook semantics. Implement and test each independently.

## Setup UX
`contextsqueeze setup` detects supported hosts, displays proposed changes, backs up configuration, applies idempotently and verifies connectivity.

## Safety
- Never overwrite user configuration wholesale.
- Parse + patch minimally.
- Back up before mutation.
- Re-running setup must be safe.
- `contextsqueeze uninstall <host>` restores/removes only ContextSqueeze-owned entries.
- `doctor` identifies stale/broken config and proposes repair.

## Future adapters
Cursor, OpenCode, Copilot/VS Code, JetBrains and others only after stable adapter API. Community adapters require contract tests.
