# Security and Privacy

## Threat model
ContextSqueeze processes untrusted repositories, filenames, symlinks, tool output, logs, Git metadata and agent requests. Treat all as hostile input.

## Requirements
- No source upload by the OSS core.
- No telemetry by default.
- Canonicalize and validate paths.
- Prevent path traversal and symlink escape.
- Never execute repository code merely to index it.
- Bound parser/file/input sizes.
- Avoid shell interpolation; prefer direct process arguments.
- Redact obvious secrets from diagnostics/benchmark exports.
- Never persist API keys/tokens in plaintext application logs.
- Config files containing secrets use restrictive permissions where applicable.
- MCP inputs validated and bounded.
- SQLite statements parameterized.
- Dependency/license/security scanning in CI.

## Repository trust
Opening/indexing a repository must not run build scripts, package scripts, Git hooks or arbitrary executables.

## Benchmark privacy
Share/export commands must default to aggregate metrics and sanitized repo identifiers. Source snippets require explicit opt-in.

## Security reporting
Maintain `SECURITY.md`, supported versions and private vulnerability reporting path.
