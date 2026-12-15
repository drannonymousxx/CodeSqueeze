use cs_compress::{Format, Options, compress};
use std::{hint::black_box, time::Instant};

fn main() {
    if cfg!(debug_assertions) {
        return;
    }
    let fixtures = [
        (
            "small_log",
            Format::Log,
            format!(
                "{}ERROR lease expired\n",
                "INFO refreshing lease\n".repeat(12)
            ),
        ),
        (
            "large_log",
            Format::Log,
            format!(
                "{}ERROR lease expired\n",
                "INFO refreshing lease\n".repeat(80_000)
            ),
        ),
        (
            "json",
            Format::Json,
            format!(
                "[{}{{\"status\":\"failed\",\"id\":\"bundle-42\",\"message\":\"checksum mismatch\"}}]",
                "{\"status\":\"ready\",\"size\":1920},".repeat(9_000)
            ),
        ),
        (
            "test",
            Format::Test,
            format!(
                "running tests\n{}test rotation ... FAILED\nexpected: 4\nactual: 3\ntest result: FAILED. 1 failed\n",
                (0..12_000)
                    .map(|n| format!("test record_{n} ... ok\n"))
                    .collect::<String>()
            ),
        ),
        (
            "stack",
            Format::StackTrace,
            format!(
                "RuntimeError: queue blocked\n    at app.process (app.js:21:2)\n{}Caused by: DeadlineError: timed out\n",
                "    at framework.poll (timer.js:7:3)\n".repeat(8_000)
            ),
        ),
    ];
    println!(
        "fixture,input_bytes,output_bytes,reduction_percent,median_ms,p95_ms,median_mib_per_s,critical_truncated"
    );
    for (name, format, input) in &fixtures {
        let options = Options {
            format: *format,
            budget: 4096,
        };
        let result = compress(input.as_bytes(), options).expect("valid fixture");
        let mut samples = Vec::with_capacity(21);
        for _ in 0..21 {
            let start = Instant::now();
            black_box(compress(black_box(input.as_bytes()), options).expect("valid fixture"));
            samples.push(start.elapsed());
        }
        samples.sort_unstable();
        let median = samples[10].as_secs_f64();
        let p95 = samples[19].as_secs_f64();
        let ratio = (1.0 - result.output_bytes() as f64 / input.len() as f64) * 100.0;
        println!(
            "{name},{},{},{ratio:.2},{:.4},{:.4},{:.1},{}",
            input.len(),
            result.output_bytes(),
            median * 1000.0,
            p95 * 1000.0,
            input.len() as f64 / (1024.0 * 1024.0) / median,
            result.critical_truncated
        );
    }
}
