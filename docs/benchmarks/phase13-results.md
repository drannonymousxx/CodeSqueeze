# Phase 13 benchmark regression

The comparison reruns the unchanged Phase 12 corpus v1, BLAKE3 `823cbd9f3b34d338750a5e8a77b5ec6b415b0ca4b444a972da05c420ee095f7e`. The [original Phase 12 report](phase12-results.md) records the pinned fixture commits. The rerun used Rust 1.100.1, Windows x86-64 and Ubuntu 24.04 WSL2 on the same Ryzen 7 8840HS host. The [reproduction guide](phase12-platform.md) gives the locked build and export commands. These are seven-trial samples per workload and runner. Timings are observational and include variation from host scheduling and filesystem activity.

## Corpus outcomes

| Platform and source | Trials | Success | Partial | Failure, timeout or infrastructure error |
|---|---:|---:|---:|---:|
| Windows baseline `05771d0` | 308 | 301 | 7 | 0 |
| WSL2 baseline `05771d0` | 308 | 301 | 7 | 0 |
| Windows hardening `daa89f2` | 308 | 308 | 0 | 0 |
| WSL2 hardening and connection reuse `0686d69` | 308 | 308 | 0 | 0 |
| WSL2 with audited dependencies `d5a5b94` | 308 | 308 | 0 | 0 |
| Windows with audited dependencies `d5a5b94`, first run | 308 | 307 | 0 | 1 timeout |
| Windows with audited dependencies `d5a5b94`, repeat | 308 | 308 | 0 | 0 |

The 256-byte billing request returned two definitions and a test excerpt before reaching the invoice file. Those chunks used 212 bytes. The candidate's normal 114-byte excerpt did not fit in the remaining 44. The engine now retains the exact 32-byte matching declaration and defers the full candidate to the next page. The first page uses 244 bytes, exact evidence improves from one of two required regions to two of two, and the relative candidate ordering stays the same. The complete successful Windows and WSL2 runs found the same quality and byte counts for every other workload.

| ContextSqueeze workload | Windows baseline median / p95 | Windows hardening median / p95 | WSL2 baseline median / p95 | WSL2 with connection reuse median / p95 |
|---|---:|---:|---:|---:|
| Billing ambiguity, 256 B | 308.548 / 486.064 ms | 132.081 / 160.430 ms | 3.952 / 4.211 ms | 3.264 / 4.282 ms |
| Billing ambiguity, 1,024 B | 115.189 / 338.865 ms | 119.274 / 145.483 ms | 3.801 / 4.239 ms | 3.288 / 4.328 ms |
| Delivery session resume | 41.939 / 77.904 ms | 19.559 / 24.010 ms | 0.662 / 0.757 ms | 0.725 / 0.857 ms |

The connection reuse removes a second SQLite open and schema check from the context path. Context ranking still includes refresh, Git status and history, lexical and syntax candidates, source hashing, and budgeted assembly. The Phase 12 lexical control excluded those stages. It remains faster and uses fewer bytes on the five 1,024-byte tasks. For example, lexical billing used 328 bytes and measured 6.727/7.863 ms on Windows and 0.145/0.217 ms on WSL2, compared with 367 bytes for ContextSqueeze. After the audited dependency update, WSL2 measured median/p95 of 4.229/4.639 ms for narrow billing, 3.853/4.827 ms for standard billing, and 0.881/2.101 ms for delivery resume. The final WSL2 billing medians were close to the pre-hardening ContextSqueeze medians. The Windows samples also have high variance. These paired runs establish quality and size effects more precisely than speedup.

The first audited Windows run had one timeout in trial 7 of the delivery handoff's fresh-retrieval baseline. The worker had a 30-second deadline. Every narrow billing trial still passed. The complete repeat passed all 308 trials and retained the same fixture identity. Median/p95 on the repeat was 102.732/119.522 ms for narrow billing, 106.486/111.879 ms for standard billing, 94.029/102.038 ms for fresh delivery retrieval, and 9.215/16.415 ms for delivery resume. The timed-out trial is retained in the original raw report. Its cause remains unverified.

Compression retained the same required evidence and output sizes for logs, JSON, tests, lint and stack traces. The log remained 440,020 → 90 bytes. Delivery and billing resume remained 372 → 67 and 367 → 54 bytes, respectively, with stale evidence withheld. No new competitor trials or live model trials were run.

## Windows CLI profile

The `d5a5b94` release ran from the initialized `billing-trace` synthetic Git fixture with an isolated application directory. After one warm-up call per command, 11 interleaved direct invocations gave the following wall-clock samples. Every command includes a new process start. Subtracting these distributions would not isolate the in-process stages.

| Command | Median / p95 |
|---|---:|
| `--version` | 344.71 / 489.74 ms |
| `index` on an unchanged checkout | 385.48 / 420.63 ms |
| `git` snapshot | 479.89 / 525.60 ms |
| `search taxable_amount` | 351.04 / 408.17 ms |
| `context "taxable_amount invoice" --budget 1024` | 541.78 / 583.34 ms |

Lightweight process startup accounted for a large share of the observed CLI wall time. This host missed the warm startup target under the measured load. The offline runner times operation bodies inside each worker and excludes worker launch.

## Generated scale fixture

On WSL2, `benchmarks/phase2_index.py --syntax --files 10000 --context` generated 3,170,000 bytes of mixed TypeScript, JavaScript, Python and Rust. The `0686d69` release built an 18,903,040-byte index in 7.60 s. An unchanged refresh took 279 ms and a one-edit refresh took 1.16 s. Only one file was analyzed after the edit. CLI startup median/p95 was 3.88/4.44 ms, search was 5.18/7.40 ms, and ranked context was 359.68/478.88 ms. GNU time reported maximum process RSS of 17,944 KiB for the diagnostic command and its measured children. This covers a synthetic non-Git checkout. The 100 ms incremental target was missed at this scale, and the results say nothing about a production-scale Git history or macOS latency.

The initial hardened Windows release indexed the same fixture into 18,878,464 bytes in 70.87 s. An unchanged refresh took 72.65 s and a one-edit refresh took 58.65 s, with one analyzed file. Indexed search took 304.70/328.75 ms median/p95 and ranked context took 69.15/136.46 s. This workload makes the whole-checkout validation cost visible even when only one file needs parsing. The Windows result leaves large-checkout interactive context latency well beyond the current startup and incremental targets.

The Windows Phase 12 binary took 158.49 s to create the index, 54.47 s to refresh it unchanged, and 54.39 s for one edit. Indexed search was 294.82/313.21 ms median/p95. Both builds produced the same index size and analyzed exactly one file on the edit. Refresh already took roughly a minute with the Phase 12 binary. The initial hardening sample was faster cold and slower on both refreshes. Each indexing sample was a single observation under different system load, so these measurements leave the size of any relative performance change uncertain.
