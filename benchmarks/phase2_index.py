"""Measure release CLI wall time on an isolated, reproducible synthetic checkout."""
import os
import platform
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path


def main(binary, syntax=False):
    binary = Path(binary).resolve(strict=True)
    with tempfile.TemporaryDirectory() as temp:
        base = Path(temp)
        repo = base / "checkout"
        repo.mkdir()
        env = dict(os.environ, HOME=temp, APPDATA=str(base / "config"),
                   LOCALAPPDATA=str(base / "data"), XDG_CONFIG_HOME=str(base / "config"),
                   XDG_DATA_HOME=str(base / "data"))

        def run(*args):
            start = time.perf_counter()
            result = subprocess.run([binary, *args], cwd=repo, env=env, check=True,
                                    capture_output=True, text=True, encoding="utf-8")
            return (time.perf_counter() - start) * 1000, result.stdout.strip()

        print(platform.platform(), platform.machine(), "logical CPUs", os.cpu_count())
        print("initialization ms, counts", run("index"))
        def module(i):
            suffix = ("ts", "js", "py", "rs")[i % 4] if syntax else "txt"
            return repo / f"module_{i:03}.{suffix}"

        for i in range(256):
            if syntax:
                templates = ("export function f{}() {{}}", "export function f{}() {{}}",
                             "def f{}(): pass", "pub fn f{}() {{}}")
                source = "\n".join(templates[i % 4].format(j) for j in range(16))
                module(i).write_text(source, encoding="utf-8", newline="\n")
            else:
                module(i).write_bytes(f"module {i} lexical example\n".encode() * 32)
        print("cold index ms, counts", run("index"))
        print("unchanged index ms, counts", run("index"))
        module(100).write_bytes(b"// unique revised content\n" if syntax else b"unique revised content\n")
        print("one edit ms, counts", run("index"))
        samples = []
        for _ in range(11):
            ms, result = run("search", "unique revised")
            if result != f'"{module(100).name}"':
                raise ValueError("unexpected result")
            samples.append(ms)
        print("median query ms", round(statistics.median(samples), 2))
        if syntax:
            for i in range(4):
                _, facts = run("inspect", module(i).name)
                if facts.count(" function ") != 16 or facts.count(" export ") != 16:
                    raise ValueError("unexpected syntax results")
        print("database bytes", sum(p.stat().st_size for p in base.rglob("*.sqlite")))


if __name__ == "__main__":
    main(sys.argv[1], "--syntax" in sys.argv[2:])
