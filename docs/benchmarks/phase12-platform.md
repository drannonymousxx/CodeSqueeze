# Phase 12 benchmark platform

## Run and reproduce

From the repository root with stable Rust and a native C toolchain, build and run the suite. The offline build requires cached Cargo dependencies. If they are missing, run `cargo fetch --locked` once before you go offline. The suite itself needs no network or model credentials.

```sh
cargo build --locked --offline --release --workspace
mkdir -p benchmarks/results
./target/release/cs-benchmark run markdown --export benchmarks/results/phase12 --commit "$(git rev-parse HEAD)"
```

In PowerShell:

```powershell
cargo build --locked --offline --release --workspace
New-Item -ItemType Directory -Force benchmarks/results | Out-Null
.\target\release\cs-benchmark.exe run markdown --export benchmarks/results/phase12 --commit (git rev-parse HEAD)
```

Supply a new export directory for each run. Adjust the binary path if you set a custom Cargo target directory. On current builds, `cs-benchmark --version` prints the runner's package version without running a suite. Record the source commit too, since two builds can share a package version. `run json` writes the versioned trial data to stdout. Export writes JSON and Markdown from the same observations. `--quick` runs one trial per case and runner. Exit 3 means at least one infrastructure error, product error or timeout occurred. The report still includes all completed and failed trials. Evidence misses and partial results are valid outcomes.

On current builds, the exporter flushes both reports to temporary files and publishes `results.json` last. If an interruption leaves a directory without `results.json`, rerun with a fresh destination.

The shipped [version 1 manifest](../../benchmarks/phase12/corpus.json) pins two synthetic Python repositories through their file bytes, fixed Git metadata and a content digest. Both checkouts have an independent history and use new temporary directories. Ground truth and the program-output checks live in the manifest. Five retrieval tasks cover exact symbols, related files, cross-file dependencies, tests, ambiguity and a tracked working-tree edit. Two session tasks cover fresh retrieval, save, resume and stale-source checks. Five synthetic outputs cover logs, JSON, tests, lint and traces. Retrieval evaluates 256, 1,024 and 4,096 byte budgets.

## Runner contract

- Compression compares direct delivery of the same captured output with the production `cs-compress` preview under a 4,096 byte budget. Raw delivery has no artificial padding or filtering. Success requires every preregistered literal to survive.
- Retrieval compares case-insensitive literal term matching plus bounded file reads with the production context engine. Both runners see the same files, query, byte budget and eight-item cap. The lexical baseline sorts by distinct matching terms, then path. ContextSqueeze creates its index separately, then calls its normal refresh-and-rank path. This baseline represents a simple local search strategy.
- Sessions compare a fresh production context request with a production resume after seeding both strategies from the same initial retrieval. Save time and stale validation time are separate from resume time. After an edit, fresh retrieval must return updated source and resume must withhold the stale slice. Both are checked by the same two-column completion rule.
- Native CI runs the quick suite alongside the existing release MCP, adapter and handoff fixtures. The Rust suite measures library work. The separate Phase 6 benchmark covers MCP framing and process overhead.

Every trial starts a fresh subprocess and scratch directory. Runner order alternates by repetition. The default seven repetitions include no discarded trials. Retrieval and session timers run after setup and therefore describe warmed state; initial indexing, session preparation and save have distinct fields. The report uses median and nearest-rank p95. Shared CI asserts process correctness without imposing timing thresholds.

## Metrics and quality

Schema version 1 stores fixture hashes, version and commit, workload, runner, trial, output and source bytes, wall time in microseconds and validation status. Fixture identity, repository commit, platform, architecture, logical CPU count and timestamp accompany the run. If the caller omits the source SHA, `product_commit` is null. Keep build toolchain and hardware notes with shared results.

For retrieval, precision is relevant returned paths divided by unique returned paths. Recall is relevant returned paths divided by expected paths. Precision is null when no paths are returned. Rank is the first relevant item in the ordered results. Evidence success checks that the required text appears in each expected path. It is stricter than a path hit. Markdown shows observed success counts, timings, recall and delivered-byte medians. The paired percentage is `100 × (1 − ContextSqueeze median / baseline median)`. A zero or unavailable baseline yields a dash. Raw metrics remain in JSON.

Byte counts do not measure model tokens. Provider-reported and tokenizer-estimated input and output fields are distinct. The deterministic suite leaves both kinds null. CPU time and peak memory are also null. The suite records partial evidence, evidence misses, timeouts, product failures and infrastructure failures independently.

## Grade a separately run model experiment

```sh
target/release/cs-benchmark prepare delivery-trace benchmarks/results/agent-trial
target/release/cs-benchmark grade markdown observations.json
```

Prepare creates a Git checkout and prints its prompt and commit. The agent should see that prompt and checkout. The manifest includes the answer key for the grader, so keep it and the benchmark runner outside the agent's allowed workspace. Prepare a separate checkout for every trial. Use the same agent, pinned model and settings, prompt, time budget and tool permissions across runners. Install and configure each strategy through its normal isolated host workflow. Use `baseline`, `contextsqueeze` and `competitor` to label results.

The grade command reads a JSON object with `schema_version: 1`, the shipped `corpus_blake3`, an `experiment_blake3` digest of your private execution metadata, and `trials`. Keep the agent, agent version, model, settings, provider, evaluator version, exact checkout commit and effective configurations with that private metadata. Each trial takes `task`, `mode`, `trial` from 1 through 25 and `outcome` chosen from `answered`, `no_answer`, `timeout` and `infrastructure_failure`. An answered trial supplies `answer: {"source":"relative/path.py","value":123}`. Grade scores the two objective assertions separately. Numeric usage fields are optional and supplied by the external observer. Populate the reported fields only from provider usage. Use the estimated fields only with a recorded tokenizer/version in the private metadata. Retain failed and timed-out trials for all strategies.

This path runs no agents or provider APIs. It grades navigation and behavior tracing. Patch execution and agent test repair are future corpus extensions.

## Optional context-mode comparison

```sh
npm install --prefix target/phase12-competitor --ignore-scripts --no-audit --no-fund --save-exact context-mode@2.2.20
python -B benchmarks/phase12/context_mode.py /absolute/path/to/node target/phase12-competitor/node_modules/context-mode --trials 7
```

The competitor harness checks the pinned npm version and invokes its packaged `server.mjs` under Node 24.15.0 or newer. It passes a synthetic checkout with byte-identical input files, including the changed billing file where applicable, and uses a temporary profile and data directory. It calls official tools `ctx_index` for each fixture file and `ctx_search` once with the same query as the other runners. It does not install host hooks or invoke code execution tools. The competitor receives its native first-page policy and no artificial budget or result override. Match exact required excerpts within the file sections actually returned. Continuations are recorded and available in the product. This experiment scores one page from each strategy. The competitor harness uses an exported file tree, so the edited task compares source evidence rather than Git signal quality. Its displayed MCP text bytes and initialization costs have different boundaries from production in-process source bytes. Compare exact evidence checks and interpret latency and bytes with their own boundaries. [Official context-mode release](https://github.com/mksglu/context-mode/releases/tag/v2.2.20) · [Tool reference](https://github.com/mksglu/context-mode/blob/v2.2.20/docs/tools.md)

## Privacy and execution boundary

The deterministic manifest is embedded at build time. It contains no commands, executable paths, network URLs or host credentials. Every worker launches the same binary with a fixed argument structure, a cleared environment, null stderr, bounded result capture and a kill-and-reap deadline. Workers operate on generated source and never execute fixture code. JSON and Markdown contain fixed workload and runner labels, numeric observations and digests. The model grader discards submitted answers after evaluation. Reports do not contain absolute paths, prompts, transcripts, commands, source text or logs. The optional third-party process is a separate explicit command. Run it with the pinned package in an environment approved for third-party tooling.

The [initial measured results](phase12-results.md) record both local platforms and the pinned competitor comparison.
