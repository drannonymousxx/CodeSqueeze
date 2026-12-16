# Quick start and delivery demo

Follow the [installation guide](install.md). Keep the executable on PATH or substitute its full path for `contextsqueeze` throughout this guide.

## Retrieve source from the sample

Open a terminal in [`examples/delivery`](../examples/delivery) from a copy of this repository. This sample requires neither Python nor Git to index. For your own project, use the checkout root and substitute a symbol from its source.

```sh
contextsqueeze --version
contextsqueeze paths
contextsqueeze doctor
contextsqueeze index
contextsqueeze search "quote_delivery_fee"
contextsqueeze inspect delivery.py
contextsqueeze context "quote_delivery_fee" --budget 512
```

Search lists `delivery.py` and `receipt.py`. Inspect shows the definition in `delivery.py`. In the context result, look for `evidence "delivery.py"` followed by a byte range and a `source` line containing the definition. The definition returns `500 + 80 * distance_km`. The byte range points into the UTF-8 file, starts at zero, and excludes the end offset. The `source_bytes` count covers the returned source excerpts. Metadata takes additional space.

## Ask an agent for the same evidence

Choose [Codex](integrations/codex.md), [Claude Code](integrations/claude.md), or [Gemini CLI](integrations/gemini.md). Follow that guide from the sample directory to detect the host, preview setup, apply it, and run doctor. Use an isolated host profile if you want to keep a current registration pointing at another checkout. Open a new host session from the sample directory and ask:

> Use the ContextSqueeze `context` tool with query `quote_delivery_fee` and budget 512. Show the file and byte range that define how the delivery fee is calculated.

Inspect the tool result for the `delivery.py` excerpt. The setup and doctor probes work offline. A model turn uses the agent's own service and account. Keep the sample synthetic or review what your host can send before using it with private code.

For a local client, see the [stdio launch command and MCP tool inputs](integrations/mcp.md). To carry evidence into another configured agent, see [session handoffs](integrations/sessions.md).

## Troubleshooting

For a failed agent setup, first run `contextsqueeze --version` and `contextsqueeze doctor` in the agent's terminal environment. Then run `contextsqueeze doctor codex`, `contextsqueeze doctor claude`, or `contextsqueeze doctor gemini` for your integration. A stale executable registration can follow a reinstall to a different path. Rerun the matching setup from the intended checkout after checking its dry-run output. If doctor reports an MCP failure with an existing executable, run the documented host discovery check and include the CLI version, agent version, OS and redacted doctor status in a bug report.

| Symptom | Check |
|---|---|
| Command is missing | Add the installation directory to PATH or use the full executable path. [Installation](install.md#verify-and-install) |
| Base doctor reports a configuration error | Check the file reported by `contextsqueeze paths`. A missing config is normal. [Config schema](cli.md#local-configuration) |
| Search is empty or stale | Run `contextsqueeze index` from the intended checkout root. Check ignore rules and the last committed snapshot. [Indexing](cli.md#index-a-checkout) |
| A context page omits a result | Refine the query or pass its continuation handle with the same query and byte budget. Reissue the query if the handle is stale. [Ranked context](cli.md#ranked-task-context) |
| Adapter doctor says the executable or root is stale | Preview and rerun setup with the intended executable and checkout, then restart the agent. Read the guide before touching a conflicting or edited entry. |
| Adapter doctor is healthy but the agent has no tools | Run the integration guide's host-side check. Workspace trust, host policy, and a higher-priority registration can affect discovery. |

## Clean up

Use the selected integration guide to uninstall its registration or undo the setup, then use the [installation guide](install.md#upgrade-rollback-and-remove) if you also want to remove the binary. To discard just the sample's stored index and handoffs, run `contextsqueeze clean` from the sample directory after confirming that is the checkout you intend to clear.
