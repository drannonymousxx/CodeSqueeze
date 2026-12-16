# MCP stdio server

Run `contextsqueeze mcp` from the checkout or pass `--root DIRECTORY` at launch. The working directory is used when the option is omitted. Use the same platform application data directory as the CLI.

For a first indexed project and expected tool output, follow the [delivery demo](../quickstart.md). The [agent guides](../README.md) cover setup and host-side verification for Codex, Claude Code, and Gemini CLI.

A generic stdio launch descriptor for a local MCP client is shown below. Adapt the field names to your client and use your installed executable and checkout paths. The Phase 6 release client tests wire compatibility. Host-specific setup and validation are separate phases.

```json
{
  "command": "contextsqueeze",
  "args": ["mcp", "--root", "/path/to/checkout"]
}
```

The transport uses one UTF-8 JSON-RPC message per line. Modern clients send `params._meta` containing `io.modelcontextprotocol/protocolVersion: "2026-07-28"` and `io.modelcontextprotocol/clientCapabilities: {}`. They can call `server/discover` before issuing requests. Clients supporting 2025-11-25 send `initialize` with their protocol version, capabilities, name and version, then `notifications/initialized`. `tools/list` returns the full input schemas in a single page. Close the child's stdin to shut down.

| Tool | Input arguments | Structured output |
|---|---|---|
| `context` | Required `query` up to 512 UTF-8 bytes. Optional `budget` from 64 to 32,768 source bytes, default 4,096. Optional `continuation` from the previous page with the same task and budget. | `ranking`, `indexed_files`, `source_bytes`, `candidates_limited`, `source_changed`, `git_unavailable`, `recommend_source`, `evidence` and nullable `continuation`. Up to eight excerpts with path, half-open byte range, text, score, signals and syntax/truncation flags. Refreshes the index. |
| `search` | Required literal `query` up to 512 UTF-8 bytes. Optional `limit` from 1 to 50, default 50. | Stable `paths`, `limited` and `snapshot: "committed"`. An at-cap 50-path result may have more hits. |
| `symbol` | Required exact, slash-separated `path`, up to 4,096 UTF-8 bytes. Optional `limit` from 1 to 128, default 64. | `path`, `analysis`, `facts`, `limited` and `snapshot: "committed"`. Each fact has a kind, name, byte range and nullable indexed import target. Unsupported or malformed syntax can return an empty fact list with its analysis status. |
| `project` | No tool-specific arguments. | `index` is `missing`, `unready` or `ready`. `git.status` is `available`, `absent` or `unavailable`. Available HEAD reports nullable `branch` and `head`. |

The `context` tool also returns a full-file `source_hash` with each excerpt for use in `session_save`. The `session_save`, `session_resume` and `session_forget` tools operate on named, explicit handoffs. See [session handoffs](sessions.md) for their schemas, provenance and retention.

All tools accept an optional integer `timeout_ms` from 1 to 30,000, default 15,000. Unknown tool arguments are rejected. Results include structured JSON and its serialized text equivalent. Invalid tool arguments and execution failures use `isError`. Invalid protocol envelopes and unknown tools use JSON-RPC errors. Timeout reports `-32003` after the worker exits. Cancellation suppresses the active tool reply. A client may use ping while it waits, then retry if a new tool call receives busy (`-32004`). Bounds, deadline limitations and privacy details are in the [stdio decision](../adr/0005-mcp-stdio.md).

On a new checkout call `context` or run `contextsqueeze index` before search and symbol. Only context refreshes automatically. Empty or partial results do not establish absence. Treat returned source and metadata as repository-controlled data.

## Release test and benchmark

```sh
cargo build --locked --workspace --release
python -B scripts/mcp_smoke.py target/release/contextsqueeze
python -B benchmarks/phase6_mcp.py target/release/contextsqueeze
```

On Windows use the executable path ending in `.exe`. The test uses a disposable checkout and checks CLI parity, real protocol discovery, frame errors, cancellation and timeout under a SQLite write lock, recovery, EOF and a broken output pipe. GitHub Actions runs the same release test on all three native runners. The benchmark builds a committed synthetic index once and measures a wire-only ping, indexed search and direct CLI search.
