"""Time adapter commands across five disposable local-scope fixtures."""

from pathlib import Path
import statistics
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
from claude_adapter_smoke import Fixture


def main(executable):
    binary = Path(executable).resolve(strict=True)
    cases = [
        ("detect", "detect", "not-configured"),
        ("setup", "setup", "setup applied"),
        ("repeat setup", "setup", "setup unchanged"),
        ("doctor", "doctor", "integration=healthy"),
        ("uninstall", "uninstall", "removed the managed entry"),
    ]
    measurements = {name: [] for name, _, _ in cases}
    with tempfile.TemporaryDirectory() as temp:
        base = Path(temp).resolve()
        for i in range(6):
            directory = base / str(i)
            directory.mkdir()
            fixture = Fixture(directory, binary)
            fixture.seed()
            for name, command, expected in cases:
                start = time.perf_counter_ns()
                result = fixture.run(command, "claude")
                elapsed = (time.perf_counter_ns() - start) / 1_000_000
                assert expected in result
                if i:
                    measurements[name].append(elapsed)
    for name, samples in measurements.items():
        print(f"{name}: p50 {statistics.median(samples):.2f} ms ({len(samples)} samples)")


if __name__ == "__main__":
    main(sys.argv[1])
