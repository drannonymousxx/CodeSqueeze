# Phase 11 output compression measurements

This microbenchmark measures the in-process Rust compressor on five synthetic fixtures at commit `ba2786e5539a527991f9faf0f2723c09d43d984f`. It ran on an eight-core AMD Ryzen 7 8840HS x86-64 host with Rust 1.100.1, native Windows build 26300 and Ubuntu WSL2 kernel 6.18.58.1.

```sh
cargo bench --locked -p cs-compress --bench phase11
```

Each format uses a 4,096-byte budget. The benchmark constructs its input once, runs one untimed compression, then records 21 timed calls. Median and nearest-rank p95 include report creation and disposal. Timing excludes input generation, process startup, command execution and model calls. Throughput uses original input bytes divided by median elapsed time.

| Fixture | Input bytes | Output bytes | Reduction | Windows median / p95 | Windows MiB/s | WSL2 median / p95 | WSL2 MiB/s |
|---|---:|---:|---:|---:|---:|---:|---:|
| Small log | 284 | 284 | 0.00% | 0.0011 / 0.0014 ms | 246.2 | 0.0007 / 0.0009 ms | 375.6 |
| Repeated log | 1,760,020 | 90 | 99.99% | 5.0400 / 5.6676 ms | 333.0 | 3.3673 / 4.2405 ms | 498.5 |
| JSON records | 279,068 | 452 | 99.84% | 4.9629 / 5.4063 ms | 53.6 | 2.7769 / 3.9151 ms | 95.8 |
| Test output | 288,981 | 4,038 | 98.60% | 3.6880 / 4.2666 ms | 74.7 | 1.8219 / 2.2716 ms | 151.3 |
| Repeated stack frames | 296,097 | 181 | 99.94% | 0.7395 / 0.7694 ms | 381.9 | 0.5113 / 0.7060 ms | 552.3 |

The small log fit unchanged. The four larger fixtures reported no recognized critical truncation. The JSON projection retained the failure record, and the repeated-frame fixture retained the application frame and cause. Preservation is checked separately by the golden suite, including diagnostic floods that do set the critical-truncation flag.

The large reductions describe these intentionally repetitive fixtures. Peak memory, provider tokens, agent task completion and competitor behavior were outside the measurement. The harness emits only aggregate fixture statistics and reads no real command logs.
