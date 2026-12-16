# Claude Code adapter

With [ContextSqueeze installed](../install.md) and Claude Code on PATH, run these commands from your project. The adapter targets Claude's local MCP scope for the current user and project.

```sh
contextsqueeze detect claude
contextsqueeze setup claude --dry-run
contextsqueeze setup claude
contextsqueeze doctor claude
```

Look for `integration=healthy`. Run `claude mcp get contextsqueeze` from the same project and check that Claude reports a connection. Open a fresh Claude Code session and try the [sample tool request](../quickstart.md#ask-an-agent-for-the-same-evidence).

Pass `--root DIRECTORY` to any of these commands to select another checkout. A normal Git checkout uses the repository root as the Claude project key. The MCP argument still points to the exact directory you selected. For a non-Git project, start Claude in that same directory. The adapter rejects `.git` file layouts such as linked worktrees and submodules because their Claude scope keys have not been verified. Use an absolute `CLAUDE_CONFIG_DIR` to select an isolated profile.

Setup installs one `contextsqueeze` entry that runs the existing executable with separate `mcp`, `--root`, and checkout arguments over stdio. It changes `.claude.json` in your home or in the explicit configuration directory. It leaves repository `.mcp.json`, settings, hooks, permissions and authentication files alone. An existing entry in user or project scope is reported as a conflict before first installation. A manually created local entry of the same name is preserved. Anthropic documents local, project and user precedence. Organization policies and Claude session flags can still affect the effective connection. [Claude Code MCP configuration](https://code.claude.com/docs/en/mcp#scope-hierarchy-and-precedence)

Dry-run reads config and prints the intended change. Setup probes ContextSqueeze initialization, tool discovery and the `project` response before replacing the file. Repeating setup with identical settings leaves config and backup bytes unchanged. Doctor checks the recorded command, root and ownership. It probes ContextSqueeze directly, without starting Claude or applying host policies. To verify the effective registration in Claude itself, run `claude mcp get contextsqueeze` from the project. If doctor flags a moved executable or invalid root, rerun setup from the current installation with the correct root. If it reports a user-owned or edited entry, review it in Claude before retrying.

## Backups, uninstall and restore

Use `contextsqueeze uninstall claude` to remove the registration or `contextsqueeze restore claude` to undo the latest eligible change. Run them from the same project.

One private `contextsqueeze-claude-backup.json` file stores the previous `.claude.json` snapshot and ownership information for up to 128 projects. The adapter reads config up to one MiB. Treat the backup as sensitive because the prior file may contain private account details. A cooperating writer lock and checked atomic publication protect against races. If a race lands during publication, a recovery file preserves the displaced contents and stops further mutations.

Uninstall removes only the owned local entry. It leaves other servers, unrelated JSON bytes and any empty parent containers intact. Restore reverses the most recent eligible operation for the selected project by changing that entry only. It preserves newer unrelated edits and refuses to overwrite a changed registration. Restore immediately after setup to undo setup. Restore after uninstall reinstates the removed registration. An initially absent config may remain as valid JSON after removing its last entry.

For `recovery-required`, close active config writers and privately preserve `.claude.json`, `contextsqueeze-claude-config-recovery` and any `contextsqueeze-claude-backup-recovery`. Review the displaced version for edits worth retaining, put the intended configuration back in place, and move reviewed recovery files out of the configuration directory before retrying. Private staging files left after interruption use the prefix `.contextsqueeze-claude-`. Keep all these files out of source control and support logs.

## Release acceptance and benchmark

```sh
python -B scripts/claude_adapter_smoke.py target/release/contextsqueeze
python -B scripts/claude_adapter_smoke.py target/release/contextsqueeze /path/to/claude
python -B benchmarks/phase8_claude.py target/release/contextsqueeze
```

Use the `.exe` paths on Windows. The first command runs on every native CI runner with isolated fixtures and actual release MCP pipes. The optional installed-Claude check uses an isolated profile, a local test-only Messages endpoint and a synthetic credential. `claude mcp get` starts the local registration and reports its connection. A separate print-mode check passes the exact registered launch descriptor through `--mcp-config` to wait for discovery, then verifies four tools and successful project and search calls. No live model service is needed. The benchmark includes executable startup and uses a small synthetic configuration.
