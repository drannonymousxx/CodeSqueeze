"""Measure release host management in five isolated fixture runs."""

from pathlib import Path
import statistics
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
from codex_adapter_smoke import BASE, Fixture


def main(executable):
    binary = Path(executable).resolve(strict=True)
    measurements = {key: [] for key in ("detect", "setup", "repeat setup", "doctor", "uninstall")}
    with tempfile.TemporaryDirectory() as temp:
        base = Path(temp).resolve()
        for i in range(6):
            work = base / str(i)
            work.mkdir()
            fixture = Fixture(work, binary, None)
            fixture.home.mkdir(mode=0o700)
            fixture.config.write_bytes(BASE)
            for name, args, expected in [
                ("detect", ("detect", "codex"), "not-configured"),
                ("setup", ("setup", "codex"), "setup applied"),
                ("repeat setup", ("setup", "codex"), "setup unchanged"),
                ("doctor", ("doctor", "codex"), "integration=healthy"),
                ("uninstall", ("uninstall", "codex"), "removed the managed entry"),
            ]:
                start = time.perf_counter_ns()
                result = fixture.run(*args)
                elapsed = (time.perf_counter_ns() - start) / 1_000_000
                assert expected in result
                if i:
                    measurements[name].append(elapsed)
    for name, samples in measurements.items():
        print(f"{name}: p50 {statistics.median(samples):.2f} ms ({len(samples)} samples)")


if __name__ == "__main__":
    main(sys.argv[1])
