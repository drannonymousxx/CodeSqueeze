# ContextSqueeze

ContextSqueeze gives coding agents targeted source excerpts from a local checkout. It indexes files and symbols, ranks evidence for a task, and shows the file and byte range behind each excerpt. Use it from the terminal or connect it to Codex, Claude Code, or Gemini CLI over local MCP.

[ContextSqueeze website](https://contextsqueeze.vercel.app/)

## Install

Verified targets are **Windows x64**, **Ubuntu 24.04 x64** (glibc 2.39), and **macOS 15 Apple Silicon**. Packaged installs run without Rust. The [installation guide](docs/install.md) covers artifact selection, SHA-256 verification, PATH, updates, and removal. Check [GitHub Releases](https://github.com/drannonymousxx/CodeSqueeze/releases/latest) for available downloads.

## Quick start

Run from the root of a checkout you want to index.

```sh
contextsqueeze --version
contextsqueeze paths
contextsqueeze doctor
contextsqueeze index
contextsqueeze search "quote_delivery_fee"
contextsqueeze context "quote_delivery_fee" --budget 512
```

`search` lists matches from the committed index. `context` refreshes that index and returns ranked source with relative paths and byte ranges within the requested source-byte budget. Substitute a symbol from your project, or use the [verifiable demo](docs/quickstart.md) with the included sample.

## Connect an agent

Choose your agent and run its detect → preview → setup → doctor sequence from the checkout. The guides show how to verify the connection in the agent and remove or restore the registration.

| Agent | Setup guide | Registration scope |
|---|---|---|
| Codex | [Connect Codex](docs/integrations/codex.md) | Codex profile, one configured checkout |
| Claude Code | [Connect Claude Code](docs/integrations/claude.md) | Local to the user and project |
| Gemini CLI | [Connect Gemini CLI](docs/integrations/gemini.md) | Gemini profile, one configured checkout |

Use the [MCP reference](docs/integrations/mcp.md) for other stdio clients and [session handoffs](docs/integrations/sessions.md) to continue work across agents. [Troubleshooting](docs/quickstart.md#troubleshooting) covers empty results, launch errors, and moved checkouts.

## Data and evidence

The core indexes files locally without executing repository code. It stores searchable data and handoffs in the application directory shown by `paths`. It does not send telemetry or upload source. Your agent may send excerpts it receives to its configured provider. See the [security policy](SECURITY.md) and [CLI reference](docs/cli.md#local-configuration) for trust boundaries and storage locations.

The [benchmark methodology and results](docs/benchmarks/README.md) cover evidence recall, delivered bytes, and latency on pinned synthetic fixtures. The lexical baseline was faster and used fewer bytes on the five original 1,024-byte retrieval tasks. Local benchmarks provide no model-token or live coding-task results.

## Project and contributions

- [Documentation index](docs/README.md) for CLI commands, compression, integrations, and architecture.
- [Contributing](CONTRIBUTING.md) for build and test commands, issue reporting, and starter tasks.
- [Security](SECURITY.md) for disclosure guidance and current reporting availability.
- [Changelog](CHANGELOG.md) and [development status](docs/development/STATUS.md) for release history and validation evidence.

ContextSqueeze is licensed under the [Apache License 2.0](LICENSE). See the [launch checklist](docs/development/launch.md) for current distribution status.
