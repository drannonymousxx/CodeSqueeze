# Changelog

## 0.1.1

See the [v0.1.1 release notes](docs/releases/v0.1.1.md) for upgrade instructions.

- Showed the supported context byte budgets and default in CLI help.
- Added a standalone version check to the offline benchmark runner.
- Skipped lexical scanning during excerpt selection when an exact indexed declaration fits. The verified source range and ranking order are preserved.
- Clarified first-run installation and agent troubleshooting, and added CLI inspection coverage for Unicode filenames and directories containing spaces.

## 0.1.0

The [first release notes](docs/releases/v0.1.0.md) summarize the supported platforms and user-facing changes.

- Adopted Apache-2.0 for the project and recorded it in Cargo, release archives, SBOMs, and generated Homebrew metadata.
- Added a verified first-run guide, a reproducible delivery demo, and contributor, security, and benchmark documentation.

- Added native release archives, SHA-256 verification, dependency inventories, and per-user installers for Windows, Ubuntu and Apple Silicon macOS.

- Preserved matching declaration lines when a tight context budget could fit the declaration but deferred its full body.
- Kept mixed-case matches visible in long Unicode lines, and added checks for redirected index paths, adapter write conflicts, and incomplete benchmark exports.
- Updated the bundled SQLite and Git libraries after the dependency audit and added a locked advisory and license check in CI.

- Added an offline benchmark platform with pinned fixtures, objective evidence scoring, and share-safe JSON and Markdown output.

- Added deterministic output previews for logs, JSON, tests, lint diagnostics, and stack traces with explicit omission and critical-truncation reports.

- Added checkout-scoped session handoffs with source revalidation, revision checks, and local retention for Codex, Claude Code, and Gemini CLI.

- Added Gemini CLI setup, health checks and conflict-aware uninstall and restore for a user-scope MCP registration.

- Added Claude Code local MCP setup, health checks and conflict-aware uninstall and restore.

- Added Codex detection, MCP setup, health checks, uninstall and conflict-aware config restore.

- Added a local MCP stdio server for ranked context, indexed search, syntax facts and project status.

- Added `context` for ranked source with byte budgets, provenance and continuation across result pages.

- Added read-only Git change summaries, recent first-parent history and co-change counts via `contextsqueeze git [path]`.

- Added incremental Tree-sitter extraction, local module relationships, `inspect`, and schema v2 backfill for existing indexes.

- Added local incremental indexing, FTS5 phrase search, project-scoped cleanup and database compaction.

- Added read-only `paths` and `doctor` commands, platform-specific config discovery and validation of version-one TOML configuration.
