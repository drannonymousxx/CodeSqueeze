# CLI reference

Running the CLI without arguments, or with `help`, `-h` or `--help`, prints usage. Both `version` and `--version` print the package version. Success returns 0, operational errors return 1, and invalid usage returns 2. Errors go to stderr.

## Index a checkout

Run the built executable from the directory you want to treat as the project root. For example, with the executable on your PATH:

```sh
contextsqueeze index
contextsqueeze search "refresh token"
```

`index` creates or refreshes a per-directory database under the data location shown by `paths`. It reports eligible files, changes, removals, visited entries and bytes read from candidates. It hashes eligible files on each pass and updates the full-text index only for changed, added or removed paths. Rerun it after edits. If a refresh fails, search continues to use the last committed snapshot.

`search` accepts one nonblank UTF-8 phrase up to 512 bytes. It uses SQLite FTS5 tokenization and returns at most 50 matching relative paths in sorted order with control characters escaped. A search with zero matches prints nothing. Results cover only the last indexed files. Running from a subdirectory selects a different project.

`clean` clears the current project's indexed rows. The database retains its project identity. `gc` merges search segments and compacts the database. Both require an existing index. To retire a checkout, clean and compact it before moving it. A relocated checkout gets a new index.

The scanner applies nested `.gitignore` and `.contextsqueezeignore` rules. Use Git-style patterns to exclude private files. Built-in exclusions include VCS metadata, common dependency and build directories, `.env`, links, malformed UTF-8, NUL-containing content and files larger than 1 MiB. The index contains searchable terms and filenames, so treat the local data directory as sensitive. See the [storage decision](adr/0001-local-index.md) for limits and recovery behavior.

## Inspect code structure

The `analyzed` count includes files classified for lexical fallback. Unchanged files with completed analysis skip parsing.

```sh
contextsqueeze index
contextsqueeze inspect src/main.ts
```

Use the exact indexed path with forward slashes, without a leading `./`. The first line reports `analysis=parsed` or a fallback reason. Each following line contains a zero-based byte range (exclusive end), a category and a quoted name. An arrow indicates a matching indexed module. Ranges refer to the last indexed UTF-8 source. Refresh after editing.

Tree-sitter handles TypeScript, TSX, JavaScript, JSX, Python and Rust. The index records declarations, imports, exports and recognizable tests. Import targets are static candidates. Package aliases, dynamic code, compiler configuration and runtime test discovery can change actual behavior.

Eligible files remain searchable when their language is unsupported (`unsupported`), their syntax is incomplete (`syntax`), parsing exceeds a budget (`limit`) or a grammar cannot load (`grammar`). The syntax budget is 256 KiB per file. See the [parser and graph decision](adr/0002-repository-intelligence.md) for coverage and limits.

## Inspect Git activity

Run these commands at the root of a checkout or linked worktree. Git inspection works independently of the SQLite index.

```sh
contextsqueeze git
contextsqueeze git src/main.ts
```

The report shows the branch and HEAD, staged and unstaged changes, conflicts, untracked paths, recent commit IDs and timestamps, and up to 20 pairs of files frequently changed together. Use an exact slash-separated relative path to filter changes, revisions and pairs. Each commit's path count describes the whole commit. Changes are file-level signals. A rename appears as deletion and addition.

The history window covers up to 32 first-parent commits. Check `partial_history` and `partial_status` before interpreting missing results. `broad_changes` counts complete revisions omitted from co-change counts because they touched more than 32 paths. Git uses its own ignore rules, so the report can include names excluded from the text index. A directory without a `.git` marker prints `git=absent` and exits successfully. Invalid metadata returns an error.

The [Git decision](adr/0003-git-signals.md) describes bounds, supported layouts and privacy. The application uses a linked Git library. The CLI integration fixture and Git benchmark require the Git executable.

## Ranked task context

```text
contextsqueeze context "reconcileLedger" --budget 2048
contextsqueeze context "reconcileLedger" --budget 2048 --continue HANDLE
```

This command refreshes the local index and returns ranked source with the path, half-open UTF-8 byte range, scoring features and truncation status for each chunk. It prefers matching declarations and uses line windows when syntax is unavailable or too large. Source is printed as a quoted, escaped string.

The budget counts source bytes and defaults to 4,096. When only a matching declaration line fits, the response can include that exact range and defer the full excerpt to the next page. Use the same task and budget with the returned handle. Start a fresh request if the candidate list changes. When `recommend_source=true`, inspect the original files or refine the task. Empty results and `candidates_limited=true` leave open the possibility of other matches.

The [retrieval decision](adr/0004-context-retrieval.md) describes limits, privacy, ranking and the source-read boundary.

## Compress captured tool output

The `cs-compress` Rust library builds deterministic, byte-bounded previews of logs, JSON, test and lint output, and stack traces. It prioritizes errors and identifies any omitted critical evidence. See the [compression guide](architecture/output-compression.md) for the API, limits and preservation tests.

## Local configuration

`paths` prints the config file and data directory as quoted, escaped paths. Each base below contains a `contextsqueeze` subdirectory. The config file is named `config.toml`.

| Platform | Configuration base | Data base |
|---|---|---|
| Windows | `%APPDATA%` | `%LOCALAPPDATA%` |
| macOS | `$HOME/Library/Application Support` | Same |
| Linux | `$XDG_CONFIG_HOME`, default `$HOME/.config` | `$XDG_DATA_HOME`, default `$HOME/.local/share` |

Locations must be absolute and free of parent-directory components. On Linux, invalid XDG values select the home-based defaults. The working directory has no role in discovery.

`doctor` validates an optional global config and reports whether the data directory exists. Missing config selects built-in defaults. To supply a file, use UTF-8 TOML with this schema:

```toml
schema_version = 1
```

Version 1 requires this field and limits the file to 16 KiB. See [session handoffs](integrations/sessions.md#retention) for the optional retention settings. Unknown keys, unsupported versions and invalid files produce a diagnostic. The config file must be a regular file, and the data directory, when present, must be a directory. Both leaf locations exclude symbolic links.
