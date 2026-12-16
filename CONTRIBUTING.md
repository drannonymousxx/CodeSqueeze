# Contributing to ContextSqueeze

Check [existing issues](https://github.com/drannonymousxx/CodeSqueeze/issues) for related work. Use the [issue forms](https://github.com/drannonymousxx/CodeSqueeze/issues/new/choose) for reproducible bugs or feature requests, and use the [security policy](SECURITY.md) for sensitive reports. The [starter tasks](docs/development/starter-tasks.md) point to small changes with specific acceptance tests.

ContextSqueeze uses the [Apache License 2.0](LICENSE). Submit work you have permission to contribute and preserve any applicable third-party notices.

## Build from a checkout

Install stable Rust with rustfmt and Clippy, Git, and a native C toolchain for the bundled libraries. On Windows use the MSVC C++ build tools and a Windows SDK. On macOS install the Xcode Command Line Tools. On Ubuntu install a C compiler and build tools such as `build-essential`. Python 3.12 is used by the release smoke tests. A first Cargo build may download the locked dependencies.

```sh
rustup toolchain install stable --profile minimal --component rustfmt --component clippy
cargo run --locked -p cs-cli -- --version
```

The [workspace map](contextsqueeze_docs/04_REPOSITORY_STRUCTURE.md) and [architecture decisions](docs/adr) explain ownership. The CLI handles arguments and rendering. Core owns repository operations. Index, parser, retrieval, MCP and adapter changes belong at their respective boundaries. Use the [coding standards](contextsqueeze_docs/13_CODING_STANDARDS.md) and [Definition of Done](contextsqueeze_docs/19_DEFINITION_OF_DONE.md).

## Verify a change

```sh
cargo fmt --all -- --check
cargo check --locked --workspace --all-targets
cargo clippy --locked --workspace --all-features --all-targets -- -D warnings
cargo test --locked --workspace --all-features --all-targets
cargo doc --locked --workspace --no-deps
```

Start with the affected crate's tests. Use small synthetic fixtures for behavior changes and cover the boundary users actually call. For MCP, adapters or sessions, build with `cargo build --locked --workspace --release` and run the corresponding [end-to-end fixture](docs/README.md) against the release executable. On Windows append `.exe` to the binary path. For retrieval, compression or storage changes that affect performance, run the [offline benchmarks](docs/benchmarks/README.md) and give the command, platform, revision and observed outcome. Keep local profiles, logs, generated indexes, and private benchmark inputs out of Git.

## Open a pull request

Use a focused branch and explain the behavior change, reproduction, verification, and any effects on compatibility, security, or performance. Update user docs and the changelog when the change affects users. Link an issue if one exists. Include fixtures or sanitized summaries that a reviewer can reproduce. Treat contributors respectfully, give feedback about the work, and keep private information out of review threads. [Code of conduct](CODE_OF_CONDUCT.md)
