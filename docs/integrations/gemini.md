# Gemini CLI adapter

With [ContextSqueeze installed](../install.md) and Gemini CLI on PATH, run these commands from the checkout you want ContextSqueeze to serve.

```sh
contextsqueeze detect gemini
contextsqueeze setup gemini --dry-run
contextsqueeze setup gemini
contextsqueeze doctor gemini
```

Look for `integration=healthy`. Run `gemini mcp list` in the trusted checkout and check that `contextsqueeze` is connected. Start a fresh Gemini session and try the [sample tool request](../quickstart.md#ask-an-agent-for-the-same-evidence).

Setup requires Gemini CLI on PATH. Pass `--root DIRECTORY` to setup to select another checkout. Dry-run shows the intended change. Setup verifies MCP initialization, tool discovery and the `project` response before writing. Running setup with the same executable and checkout leaves both the settings file and backup unchanged.

The adapter writes one `mcpServers.contextsqueeze` entry to the Gemini user settings at `~/.gemini/settings.json` or `$GEMINI_CLI_HOME/.gemini/settings.json`. The registration is visible across Gemini CLI sessions in that profile and the launched server always uses the checkout selected during setup. Use a separate absolute `GEMINI_CLI_HOME` if you want a profile dedicated to that checkout. Run setup again to point the profile to another checkout. Workspace settings, system settings, folder trust and permissions are left alone. Gemini applies its own configuration precedence and policies. [Gemini configuration reference](https://geminicli.com/docs/reference/configuration/)

Doctor checks ownership, executable and checkout paths, the user settings MCP allow and exclude lists, and MCP connectivity. It runs the ContextSqueeze binary directly. To verify the effective host connection, run `gemini mcp list` in the intended trusted workspace. Gemini may check other configured servers too. If a workspace override, organization policy or trust decision blocks the entry, resolve that in Gemini. [Gemini MCP status and troubleshooting](https://geminicli.com/docs/tools/mcp-server/#troubleshooting-and-diagnostics)

## Backups and rollback

Use `contextsqueeze uninstall gemini` to remove the registration or `contextsqueeze restore gemini` to undo the latest eligible change.

Setup and uninstall write one bounded private `contextsqueeze-gemini-backup.json` beside the settings. It includes the preceding settings, which may contain secrets, and the entry values needed to check ownership. Keep it private and out of source control. Entries created outside ContextSqueeze or edited after setup are left alone.

Uninstall removes only the owned member. Restore reverses the latest eligible adapter mutation. If the current settings match the recorded result, it restores the exact original bytes or restores the prior absent-file state. If newer unrelated settings exist, it only reverses the owned member. If the registration changed, it refuses. Restore immediately after setup to undo installation. Restore after uninstall can reinstate that entry.

For `recovery-required`, close programs editing the Gemini settings and privately preserve `settings.json` plus any `contextsqueeze-gemini-settings-recovery` and `contextsqueeze-gemini-backup-recovery` files. The recovery files may contain a displaced concurrent edit. Compare locally, reconcile the desired settings, then move the reviewed recovery files out of the profile directory before retrying. See the [architecture decision](../adr/0008-gemini-cli-adapter.md).

## Validation and timing

```sh
python -B scripts/gemini_adapter_smoke.py target/release/contextsqueeze
python -B scripts/gemini_adapter_smoke.py target/release/contextsqueeze /path/to/gemini-cli/bundle/gemini.js
python -B scripts/gemini_adapter_smoke.py target/release/contextsqueeze --benchmark
```

Use the `.exe` path on Windows. The first command runs in native CI and checks the release MCP process in an isolated profile. The optional second command uses Node and the official Gemini CLI package from an isolated installation. Pass the Node executable as the third argument to select a specific runtime. Its model endpoint is a local fixture with a synthetic key. Gemini CLI 0.73.0 with Node 22.16.0 passed this test on Windows and Ubuntu WSL2. On Windows, the same fixture returned both tool results on Node 24.14.1 and 24.19.0, then Gemini exited with a libuv assertion during shutdown. The timing mode measures process startup, file operations and the MCP probe against five disposable profiles after one warmup.
