"""Measure end-to-end Phase 5 retrieval against a disposable synthetic checkout."""

import math
import os
import platform
from pathlib import Path
import re
import statistics
import subprocess
import sys
import tempfile
import time


def main(executable, previous=None):
    binary = Path(executable).resolve(strict=True)
    previous = Path(previous).resolve(strict=True) if previous else None
    with tempfile.TemporaryDirectory() as temp:
        base = Path(temp)
        root = base / "checkout"
        root.mkdir()
        env = {**os.environ, "HOME": str(base), "APPDATA": str(base / "config"),
               "LOCALAPPDATA": str(base / "data"), "XDG_DATA_HOME": str(base / "data"),
               "XDG_CONFIG_HOME": str(base / "config")}
        definition = "export function reconcileLedger() { return normalize(1); }\n"
        (root / "ledger.ts").write_text(
            definition + "import { normalize } from './normalize';\n", encoding="utf-8", newline="\n")
        (root / "normalize.ts").write_text(
            "export function normalize(n: number) { return n + 1; }\n", encoding="utf-8", newline="\n")
        for i in range(126):
            (root / f"example{i:03}.ts").write_text(
                f"// {'reconcileLedger' if i < 24 else 'unrelated example'}\n"
                f"export function example{i}() {{ return {i}; }}\n"
                + "".join(f"export const value_{n} = {n};\n" for n in range(12)),
                encoding="utf-8", newline="\n")

        def run(*args, program=binary, settings=env):
            start = time.perf_counter()
            result = subprocess.run(
                [program, *args], cwd=root, env=settings, check=True,
                capture_output=True, encoding="utf-8",
            )
            return (time.perf_counter() - start) * 1000, result.stdout

        def verify(output):
            size = re.search(r"source_bytes=(\d+)", output)
            evidence = [line for line in output.splitlines() if line.startswith("evidence ")]
            if (not size or not 0 < int(size.group(1)) <= 512 or not evidence
                    or not evidence[0].startswith('evidence "ledger.ts" ')
                    or "syntax_boundary=true" not in evidence[0] or "continuation=" not in output
                    or len(evidence) > 8):
                raise ValueError("retrieval relevance or budget check failed")

        args = ("context", "reconcileLedger", "--budget", "512")
        cold_ms, baseline = run(*args)
        verify(baseline)
        samples = []
        refresh = []
        previous_samples = []
        past = base / "baseline"
        old_env = {**env, "HOME": str(past), "LOCALAPPDATA": str(past), "XDG_DATA_HOME": str(past)}
        if previous:
            run("index", program=previous, settings=old_env)
        for _ in range(11):
            refresh_ms, _ = run("index")
            elapsed, output = run(*args)
            if output != baseline:
                raise ValueError("retrieval changed across identical snapshots")
            samples.append(elapsed)
            refresh.append(refresh_ms)
            if previous:
                elapsed, _ = run("index", program=previous, settings=old_env)
                previous_samples.append(elapsed)
        handle = re.search(r"^continuation=(.+)$", baseline, re.MULTILINE).group(1)
        _, deeper = run(*args, "--continue", handle)
        if 'evidence "ledger.ts" ' in deeper or "evidence " not in deeper:
            raise ValueError("continuation did not advance")
        p95 = sorted(samples)[math.ceil(0.95 * len(samples)) - 1]
        source_bytes = sum(path.stat().st_size for path in root.iterdir())
        print(f"{platform.platform()} {platform.machine()}, {os.cpu_count()} logical CPUs")
        print(f"128 files, {source_bytes} checkout bytes, 11 warm samples")
        print(f"cold context {cold_ms:.2f} ms")
        print(f"warm context p50 {statistics.median(samples):.2f} ms, p95 {p95:.2f} ms")
        print(f"warm index p50 {statistics.median(refresh):.2f} ms")
        if previous_samples:
            print(f"baseline warm index p50 {statistics.median(previous_samples):.2f} ms")


if __name__ == "__main__":
    main(*sys.argv[1:])
