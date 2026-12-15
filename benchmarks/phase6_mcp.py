"""Report transport floor, warm indexed search and direct CLI search separately."""

import math
from pathlib import Path
import statistics
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
from mcp_smoke import Client, cli, fixture_env, payload


def measure(operation, samples=31):
    for _ in range(3):
        operation()
    values = []
    for _ in range(samples):
        start = time.perf_counter_ns()
        operation()
        values.append((time.perf_counter_ns() - start) / 1_000_000)
    return statistics.median(values), sorted(values)[math.ceil(samples * 0.95) - 1]


def main(executable):
    binary = Path(executable).resolve(strict=True)
    with tempfile.TemporaryDirectory() as temp:
        base = Path(temp)
        root = base / "checkout"
        root.mkdir()
        env = fixture_env(base)
        for i in range(128):
            term = "warmneedle" if i % 8 == 0 else "filler"
            (root / f"f{i:03}.txt").write_text(f"{term} sample {i}\n", encoding="utf-8", newline="\n")
        cli(binary, root, env, "index")
        with Client(binary, root, env) as c:
            c.initialize()

            def ping():
                assert c.request("ping")["result"] == {}

            def search():
                assert len(payload(c.call("search", {"query": "warmneedle"}))["paths"]) == 16

            def direct():
                assert len(cli(binary, root, env, "search", "warmneedle").splitlines()) == 16

            for name, operation in [
                ("MCP ping (wire round trip)", ping),
                ("MCP search (warm index)", search),
                ("CLI search (includes process startup)", direct),
            ]:
                p50, p95 = measure(operation)
                print(f"{name}: p50 {p50:.3f} ms, p95 {p95:.3f} ms")


if __name__ == "__main__":
    main(sys.argv[1])
