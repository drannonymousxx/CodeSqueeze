# First contributions

Ask on the linked GitHub issue before starting so two people do not pick up the same task. Candidate descriptions live here until they have a tracker issue.

## Show the supported context budgets in CLI help

A user can discover `--budget` in `contextsqueeze --help`, but the text provides no valid range or default. Update the help in [`cs-cli`](../../crates/cs-cli/src/cli.rs) using the [retrieval bounds](../../crates/cs-core/src/retrieval.rs).

- Show the default of 4,096 source bytes and inclusive limits of 64 and 32,768 bytes.
- Extend [the CLI help test](../../crates/cs-cli/tests/commands.rs) to check that the bounds agree with core.
- Keep argument handling and retrieval behavior as they are. Run `cargo test --locked -p cs-cli`.

## Make benchmark version checks possible without running a suite

The benchmark report records a product version, but `cs-benchmark --version` currently exits with usage. Add the option in [the benchmark entry point](../../crates/cs-benchmark/src/main.rs).

- Print the package name and Cargo version, then exit successfully without running workers.
- Cover the public process entry point and verify an unknown flag still exits with usage. Run `cargo test --locked -p cs-benchmark`.
- Keep the manifest, metrics schema and measurement logic as they are.

## Cover an exact indexed path containing Unicode and spaces

The [inspect CLI test](../../crates/cs-cli/tests/commands.rs) checks a simple file key and lexical fallback. Extend it to cover a parsed file under a directory with a space and a Unicode filename.

- Index a tiny fixture, then inspect the exact slash-separated relative path and assert the expected symbol and analysis status.
- Drive the public CLI through the existing test helper so the fixture runs on Windows, macOS and Linux. Run `cargo test --locked -p cs-cli`.
- Keep the work limited to fixture coverage.
