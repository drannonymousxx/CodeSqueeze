# 0005 — Local MCP over stdio

## Design

The executable binds one checkout selected at startup. The CLI resolves the existing application configuration and calls `cs-mcp`. That crate owns newline-delimited UTF-8 JSON-RPC, discovery, schemas, result encoding and request lifecycle. The core continues to own repository behavior. Context uses the Phase 5 pipeline. Search and symbol use the same committed SQLite reads as the CLI. Project status uses index readiness and a HEAD-only Git read, which avoids enumerating changes and history.

The server implements the [2026-07-28 stdio revision](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/stdio), with per-request metadata and `server/discover`, and the [2025-11-25 initialization flow](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle). It advertises tools. The already locked serde_json crate provides bounded-input JSON parsing and serialization. A small protocol implementation serves the four local tools without an async runtime or HTTP stack. SQLite's existing rusqlite dependency enables progress hooks.

## Lifecycle and bounds

A single stdin reader feeds a bounded eight-event channel. The coordinator owns stdout and admits one repository worker at a time. Ping, tool discovery and cancellation remain responsive during repository work. A second tool request receives `-32004` while the worker is active. The server admits up to 128 tool calls per one-second window. Input is capped at 16 KiB per frame and an oversized line is discarded through its newline. Responses are capped at 1 MiB before writing to avoid truncated JSON. EOF or a broken output pipe closes the process after active repository work is joined.

Tool timeouts default to 15 seconds and may be set between 1 and 30,000 milliseconds. At expiry the coordinator signals cancellation. It replies with `-32003` after the worker exits. An explicit `notifications/cancelled` for the active ID stops work and suppresses the tool reply. Unknown, completed and racing cancellations can be ignored. The optional MCP progress token receives a start notification. The flag propagates through scan, parser, Git and retrieval checkpoints and SQLite VM hooks. A scan that observes cancellation before commit rolls back. If a refresh commits before the signal, its complete snapshot may persist. Native file and Git calls and SQLite's five-second busy wait may delay cleanup beyond the requested deadline. The worker remains tracked until it exits.

## Trust boundaries

The client can access the checkout named when the process launches. Tool arguments cannot choose another root. A symbol path is a validated relative index key. Source excerpts keep Phase 5 capability-relative reads and hash verification. Search and symbol are explicitly labeled as committed snapshots and may be stale until a refresh. Context hashes the source again before returning it and checks continuations against the refreshed candidate set. Index opens keep SQLite's no-follow flag. The trusted application data directory remains outside the checkout.

Types, UTF-8 byte sizes, budgets, result counts and unknown tool arguments are checked before work. Tool failures give fixed protocol messages and omit raw inputs, OS paths and database errors. Request IDs are echoed only for correlation. The JSON encoder escapes control characters, and repository text remains untrusted data for the host to display or interpret. No repository code is executed. The server has no network listener, telemetry or credential input. A host receiving excerpts can still transmit them under its own policies. Launch the server only for checkouts the host is authorized to read. The process releases its pipes on exit; a client that stops draining stdout must close the pipe or terminate the child.

The [MCP guide](../integrations/mcp.md) documents the tool contract and the release client test.
