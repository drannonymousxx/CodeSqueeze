"""Time the release Git command against a disposable checkout with known co-changes."""
import os
import platform
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile
import time


def main(executable):
    binary = Path(executable).resolve(strict=True)
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        env = {key: value for key, value in os.environ.items() if not key.startswith("GIT_")}
        env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=str(root / "absent"),
                   GIT_AUTHOR_NAME="Fixture", GIT_COMMITTER_NAME="Fixture",
                   GIT_AUTHOR_EMAIL="fixture@example.invalid", GIT_COMMITTER_EMAIL="fixture@example.invalid")

        def run(*args):
            return subprocess.run(args, cwd=root, env=env, check=True,
                                  capture_output=True, text=True).stdout

        run("git", "init", "-b", "fixture")
        for i in range(40):
            for name in ("a.py", "b.py"):
                (root / name).write_text(f"value = {i}\n", encoding="utf-8")
            run("git", "add", "a.py", "b.py")
            run("git", "commit", "-m", "fixture")
        (root / "a.py").write_text("value = 42\n", encoding="utf-8")
        timings = []
        for _ in range(12):
            start = time.perf_counter()
            output = run(binary, "git", "a.py")
            timings.append((time.perf_counter() - start) * 1000)
            for signal in ('together 32 "a.py" "b.py"', "unstaged=modified",
                           "revisions=32 partial_history=true"):
                if signal not in output:
                    raise ValueError(f"missing signal {signal}")
        print(platform.platform(), platform.machine(), "logical CPUs", os.cpu_count())
        print("median ms (11 warm runs)", round(statistics.median(timings[1:]), 2))


if __name__ == "__main__":
    main(sys.argv[1])
