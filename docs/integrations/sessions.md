# Continue a task in another agent

Configure both agents with the same checkout and platform data directory. Choose a handoff ID you can give to the next agent. In Codex, Claude Code or Gemini CLI, ask the agent to retrieve source using `context` and save a brief note with references copied from the returned evidence. In the next agent, ask it to resume that ID and verify any changed source before editing.

## MCP calls

- `session_save` takes `id`, `note` and `references`. Each reference contains `path`, `start_byte`, `end_byte` and `source_hash` from `context`. Omit `revision` on creation. On replacement, pass the revision from a fresh resume. Returns `id` and the new `revision`.
- `session_resume` takes `id`. Returns `id` and either a null `handoff` or its `revision`, `updated_unix_ms`, `unverified_note` and `sources`. Only sources marked `verified` carry an excerpt. A `changed` source has a different hash. An `unavailable` source may be missing, ignored, inaccessible, linked or otherwise unsafe to read. Retrieve current context again if the task depends on either kind.
- `session_forget` takes `id` and the current `revision`. Returns `removed`, which is false if the ID is already absent. An old revision cannot remove a newer handoff.

IDs accept 1–48 ASCII letters, digits, hyphens or underscores and are case-sensitive. Notes accept up to 2,048 UTF-8 bytes. References are limited to four distinct ranges of up to 4,096 bytes each, with a 512-byte relative path and a source file up to one MiB. The same MCP frame and timeout limits apply. Notes are author-supplied leads, even when their references still match. A verified excerpt shows matching source bytes rather than verifying any statement in the note.

## Retention

Handoffs are stored in the same per-checkout database as the index. Save retains the latest 16 handoffs per checkout by default and expires them 14 days after the last save. Resume never extends retention. To adjust the limits, add these optional fields to the global settings shown by `contextsqueeze paths`. Restart running MCP servers to pick up an edit.

```toml
schema_version = 1
session_max_age_days = 14
session_max_entries = 16
```

Age can be set from 1 to 90 days and count from 1 to 32. Expired notes disappear from resume immediately. Next save or `contextsqueeze gc` removes expired and excess rows. `contextsqueeze clean` removes all handoffs and indexed data for the selected checkout. A new database or an existing schema 1/2 database upgrades on the next `index` or MCP `context` refresh. Refer to the [storage decision](../adr/0009-session-handoffs.md) for the identity, concurrency and privacy details.

## Release verification

```sh
python -B scripts/session_smoke.py target/release/contextsqueeze
python -B benchmarks/phase10_sessions.py target/release/contextsqueeze "$(git rev-parse HEAD)"
```

Use the `.exe` path on Windows. The release smoke uses isolated profiles and the command and root written by each actual adapter. It talks to the release MCP server with fixture clients. The benchmark prints versioned JSON for the session path and requires no external host or model. See [measured results](../benchmarks/phase10-sessions.md).
