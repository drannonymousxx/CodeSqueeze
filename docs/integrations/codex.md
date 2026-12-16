# Codex adapter

With [ContextSqueeze installed](../install.md) and Codex on PATH, run these commands from the checkout you want Codex to use.

```sh
contextsqueeze detect codex
contextsqueeze setup codex --dry-run
contextsqueeze setup codex
contextsqueeze doctor codex
```

Look for `integration=healthy`. Run `codex mcp list` to check that the host sees the `contextsqueeze` registration. Restart Codex, then use the [sample tool request](../quickstart.md#ask-an-agent-for-the-same-evidence) to verify retrieval. [Codex MCP documentation](https://developers.openai.com/resources/docs-mcp)

`setup` defaults to Codex and the current checkout. Detection reports whether a Codex launcher is on PATH, the selected home and the integration status. Dry-run prints the proposed action without creating files. Setup verifies MCP initialization, tool discovery and a read-only project call before applying changes. Running setup again with the same installation and root preserves the existing config and backup. To move the checkout or replace a stale executable, run setup again with the current executable and new root.

The adapter uses the user-level `config.toml` in an absolute `CODEX_HOME`, or `~/.codex/config.toml` by default. On Windows the default home is the user's profile and device or UNC paths are unsupported. Only the managed `[mcp_servers.contextsqueeze]` block is edited. It holds the absolute installed executable and an argument array that invokes `mcp --root`. Other settings and comments retain their bytes. An existing entry of the same name is left alone if the adapter cannot establish ownership. An inline TOML MCP table that cannot accept a separate block is also left alone. The supported keys come from the [Codex configuration reference](https://learn.chatgpt.com/docs/config-file/config-reference).

Doctor makes no configuration changes. A healthy result means the owned executable matches the current installation, the root is valid, and the configured launch answered an MCP request. It reports missing and stale binaries, wrong roots, edited entries, duplicate managed blocks, invalid TOML, inaccessible files, and failed MCP startup. A manually edited block requires manual review. Doctor avoids launching executables from user-owned entries. The existing `contextsqueeze doctor` continues to check ContextSqueeze settings.

## Backups and recovery

Use `contextsqueeze uninstall codex` to remove the registration or `contextsqueeze restore codex` to undo the latest eligible change.

The adapter keeps one sensitive `contextsqueeze-codex-backup.json` in Codex home. It contains the exact config bytes from before the most recent mutation, or records that the file was absent. It also records which block the adapter owns. Keep it private and keep it paired with its original Codex home. A persistent `contextsqueeze-codex.lock` serializes adapter mutations.

Uninstall removes only the unchanged managed block. It preserves edits elsewhere in the config and succeeds when the block is already absent. Restore undoes the latest successful mutation only when the current config still matches the expected result. Consequently, restore after uninstall can restore the removed integration. To undo setup exactly, run restore before uninstalling. A newer user edit causes restore to refuse.

If doctor reports `recovery-required`, close editors and adapter processes that may be writing the config. Preserve the current file and any `contextsqueeze-config-recovery` or `contextsqueeze-backup-recovery` file privately. Compare their contents locally and keep any changes you need. Return the chosen config to `config.toml`, then move the reviewed recovery files out of Codex home before retrying. The adapter stops on these files so a later run cannot discard them. Interrupted writes may also leave a private `.contextsqueeze-codex-*.tmp` sibling. Do not publish these files or paste their contents into a support request. See the [adapter decision](../adr/0006-codex-adapter.md) for limits and filesystem behavior.

## Release acceptance

With Python 3.11 or later, run the fixture against the release executable. Pass an installed Codex CLI as the optional second argument to additionally test the real host through its app-server. The test uses disposable homes and an allowlisted environment. It starts no model turn.

```sh
python -B scripts/codex_adapter_smoke.py target/release/contextsqueeze
python -B scripts/codex_adapter_smoke.py target/release/contextsqueeze /path/to/codex
python -B benchmarks/phase7_codex.py target/release/contextsqueeze
```

On Windows append `.exe` to the ContextSqueeze executable path. Native CI runs the fixture and the Phase 6 protocol smoke on every supported OS.
