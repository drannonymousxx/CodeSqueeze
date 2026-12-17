<p align="center">
  <img src="docs/media/contextsqueeze-logo.svg" alt="ContextSqueeze logo" width="96" height="96">
</p>

<h1 align="center">ContextSqueeze</h1>

<p align="center">Give coding agents the relevant source from your local checkout, with file paths and byte ranges you can verify.</p>

<p align="center">
  <a href="https://github.com/drannonymousxx/CodeSqueeze/releases/latest"><strong>Download</strong></a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="docs/README.md">Documentation</a> ·
  <a href="docs/benchmarks/README.md">Benchmarks</a> ·
  <a href="https://contextsqueeze.vercel.app/">Website</a>
</p>

<p align="center">
  <a href="LICENSE">Apache-2.0 license</a> ·
  <a href="https://github.com/drannonymousxx/CodeSqueeze/actions/workflows/ci.yml?query=branch%3Amain">CI runs</a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>

## Install

Download a prebuilt release for **Windows x64**, **Ubuntu 24.04 x64** (glibc 2.39), or **macOS 15 on Apple Silicon**. Packaged installs run without Rust. The [installation guide](docs/install.md) covers archive selection, SHA-256 verification, PATH setup, updates, and removal.

## Quick start

After installing, try the included Python sample. ContextSqueeze reads these files as source, so you can run the demo without a Python installation.

```sh
git clone https://github.com/drannonymousxx/CodeSqueeze.git
cd CodeSqueeze/examples/delivery
contextsqueeze index
contextsqueeze context "quote_delivery_fee" --budget 512
```

The result includes the definition in `delivery.py`, its byte range, and the returned source. The preview shows the first match from v0.1.1 with the source expanded for readability. For your own project, run the commands at the checkout root and use a symbol from your code. The [full walkthrough](docs/quickstart.md) adds search, file inspection, and troubleshooting.

<p align="center">
  <img src="docs/media/delivery-demo.png" alt="ContextSqueeze CLI output for quote_delivery_fee. The result identifies delivery.py at bytes 0–126 and shows the function returning 500 + 80 × distance_km." width="840">
</p>

## Connect your coding agent

Run the setup from the checkout you want the agent to use. Each guide shows how to preview the configuration change, verify tool discovery, and remove or restore the registration.

| Agent | Setup guide | Registration scope |
| --- | --- | --- |
| Codex | [Connect Codex](docs/integrations/codex.md) | Codex profile, one configured checkout |
| Claude Code | [Connect Claude Code](docs/integrations/claude.md) | Local to the user and project |
| Gemini CLI | [Connect Gemini CLI](docs/integrations/gemini.md) | Gemini profile, one configured checkout |

See the [MCP reference](docs/integrations/mcp.md) for other local stdio clients and [session handoffs](docs/integrations/sessions.md) to resume work across agents.

## Local data and benchmarks

ContextSqueeze indexes source locally without executing repository code, uploading source, or sending telemetry. Run `contextsqueeze paths` to locate its stored index and handoffs. An agent can send the excerpts it receives to its configured provider. The [security policy](SECURITY.md) describes those boundaries and how to report a vulnerability privately.

The [offline benchmarks](docs/benchmarks/README.md) report evidence recall, delivered source bytes, and latency on pinned synthetic fixtures. The lexical baseline was faster and used fewer bytes on the five original 1,024-byte retrieval tasks. The published measurements cover retrieval. Model-token use and live coding-task outcomes are unmeasured.

## Contribute

Start with the [contribution guide](CONTRIBUTING.md) for build and test commands or browse the [starter tasks](docs/development/starter-tasks.md). Use the [issue forms](https://github.com/drannonymousxx/CodeSqueeze/issues/new/choose) for bugs and feature requests. The [code of conduct](CODE_OF_CONDUCT.md) applies to project spaces.

ContextSqueeze is free and open source under the [Apache License 2.0](LICENSE).
