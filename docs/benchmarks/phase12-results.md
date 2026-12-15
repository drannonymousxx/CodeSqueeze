# Phase 12 initial benchmark results

The deterministic release run used corpus v1, benchmark implementation `8fd96ac1fa5293306c76993d59f3d05a52c936ca`, and Rust 1.100.1 on Ubuntu 24.04 WSL2 x86-64 on an AMD Ryzen 7 8840HS. Seven trials per workload and runner produced 308 observations. The corpus BLAKE3 was `823cbd9f3b34d338750a5e8a77b5ec6b415b0ca4b444a972da05c420ee095f7e`. Pinned fixture commits were `c52e26edaed233373874075944e649e018410a01` for delivery and `155153a670090a379a64b5a469f78b07a30f8151` for billing. Reproduction commands and all metric boundaries are in the [platform guide](phase12-platform.md).

## Compression and sessions

| Fixture | Baseline bytes | ContextSqueeze bytes | ContextSqueeze median / p95 | Validation, baseline / ContextSqueeze |
|---|---:|---:|---:|---:|
| Repeated log | 440,020 | 90 | 1.066 / 1.321 ms | 7/7 · 7/7 |
| JSON records | 279,068 | 452 | 4.348 / 4.980 ms | 7/7 · 7/7 |
| Test failure | 300,077 | 150 | 0.722 / 0.990 ms | 7/7 · 7/7 |
| Lint diagnostic | 49,115 | 278 | 0.502 / 0.540 ms | 7/7 · 7/7 |
| Recursive trace | 296,097 | 181 | 0.547 / 0.694 ms | 7/7 · 7/7 |
| Delivery handoff | 372 | 67 | 0.591 / 0.786 ms | 7/7 · 7/7 |
| Billing handoff | 367 | 54 | 0.629 / 0.706 ms | 7/7 · 7/7 |

Raw compression baseline returns the already captured output and takes a trivial reference, measured below timer resolution on WSL2. Fresh context for delivery took 3.250 / 3.973 ms. Fresh context for billing took 3.014 / 4.624 ms. The handoff checks verify the original source and handle a subsequent edit. Save costs belong to preparation and are available in the raw trial report.

The repeat on Windows x86-64 build 26300, using the same host and Rust toolchain, matched the WSL2 fixture commits, delivered byte counts and statuses. Windows delivery resume took 19.276 / 23.462 ms, down from 126.354 / 142.331 ms for a fresh request. Billing resume took 20.967 / 21.945 ms, down from 136.917 / 263.346 ms. The Windows compression medians and p95 values were 2.105 / 3.110 ms for the repeated log, 8.602 / 18.861 ms for JSON, 1.396 / 3.176 ms for test output, 2.029 / 2.571 ms for lint and 1.200 / 7.258 ms for the stack trace.

## Retrieval and competitor

| Task, 1,024 byte budget for local runners | Lexical evidence | ContextSqueeze evidence | context-mode evidence | Lexical / ContextSqueeze source bytes | context-mode display bytes |
|---|---:|---:|---:|---:|---:|
| Delivery symbol | 1/1 | 1/1 | 0/1 | 217 / 372 | 210 |
| Delivery dependency | 2/2 | 2/2 | 1/2 | 314 / 337 | 257 |
| Delivery test | 2/2 | 2/2 | 1/2 | 194 / 302 | 220 |
| Billing ambiguity | 2/2 | 2/2 | 1/2 | 328 / 367 | 267 |
| Billing edited source | 1/1 | 1/1 | 1/1 | 225 / 368 | 284 |

Counts were consistent in each set of seven trials. At 1,024 bytes both local runners had 100% path recall for all five tasks. ContextSqueeze put the relevant definition or edited source at rank 1 on the symbol and edited-source tasks, compared with rank 3 for the lexical baseline. The baseline used fewer bytes and less time on all five tasks at this budget. The retrieval medians ranged from 0.110 to 0.135 ms for lexical search and 3.192 to 4.201 ms for ContextSqueeze. At 256 bytes, ContextSqueeze retrieved both dependency excerpts using 180 bytes to the baseline's 256. On the ambiguous billing task it returned only one of two required excerpts in all seven trials. Recall there was 50%, compared with 100% for lexical search. The other narrow-budget tasks met their exact-excerpt checks.

The context-mode run used the official npm package `context-mode@2.2.20` with registry `gitHead` `9bfb7cee7bf5ebc8d83eab44e86b128666be2d0a` and bundled server SHA-256 `01534eaef4607be9aba435cd31b09d6a6d7cb25bf6482cfd678274ac49d0553e`. It ran with Node v24.19.0 on Windows AMD64 using the passive MCP tools in a fresh isolated profile. The published release tag and npm provenance refer to different repository objects. The npm version and bundled server hash pin the binary tested here. Search medians ranged from 39.872 to 63.061 ms and p95 from 65.222 to 138.453 ms. Displayed bytes include competitor headings and continuation hints. They cannot establish source-byte savings against the other runners. The competitor met all required evidence on the edited-source case and had seven misses and 21 partial results across the other four tasks. This is a first-page retrieval observation. A second page or an agent using alternative tools could change the outcome. [Official release](https://github.com/mksglu/context-mode/releases/tag/v2.2.20)

Each local suite had 301 successes and seven partial results. The partial results were the 256-byte billing ambiguity case above. The competitor recorded seven successes, 21 partial results and seven evidence misses. No timeout, product or infrastructure failures occurred in those runs.

## Limits and Phase 13 inputs

The most consistent improvements were synthetic output size and source reuse during session resume. On these small repositories, broad context at standard budgets added bytes and latency despite ranking the two target definitions earlier. The 256-byte ambiguity miss is a candidate for Phase 13 investigation. Larger repositories, peak memory, model tokens and live coding quality remain unmeasured. The model grading contract was exercised with synthetic observations for complete, partial, absent, timed-out and infrastructure-failed trials. No provider calls were placed.
