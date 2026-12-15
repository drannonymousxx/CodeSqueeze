"""Measure release CLI wall time on an isolated, reproducible synthetic checkout."""
import argparse
import math
import os
import platform
import statistics
import subprocess
import tempfile
import time
from pathlib import Path


def main(binary, syntax=False, file_count=256, context=False):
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
                                    capture_output=True, text=True, encoding="utf-8", timeout=300)
            return (time.perf_counter() - start) * 1000, result.stdout.strip()

        print(platform.platform(), platform.machine(), "logical CPUs", os.cpu_count())
        print("fixture files", file_count)
        if context:
            startup = [run("--version")[0] for _ in range(11)]
            print("version startup median / p95 ms", percentiles(startup))
        print("initialization ms, counts", run("index"))
        def module(i):
            suffix = ("ts", "js", "py", "rs")[i % 4] if syntax else "txt"
            return repo / f"module_{i:03}.{suffix}"

        for i in range(file_count):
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
        print("search median / p95 ms", percentiles(samples))
        if context:
            samples = []
            for _ in range(7):
                ms, result = run("context", "unique revised", "--budget", "256")
                if "unique revised content" not in result:
                    raise ValueError("expected source in context")
                samples.append(ms)
            print("context median / p95 ms", percentiles(samples))
        if syntax:
            for i in range(4):
                _, facts = run("inspect", module(i).name)
                if facts.count(" function ") != 16 or facts.count(" export ") != 16:
                    raise ValueError("unexpected syntax results")
        print("database bytes", sum(p.stat().st_size for p in base.rglob("*.sqlite")))


def percentiles(samples):
    p95 = sorted(samples)[math.ceil(0.95 * len(samples)) - 1]
    return round(statistics.median(samples), 2), round(p95, 2)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary")
    parser.add_argument("--syntax", action="store_true")
    parser.add_argument("--files", type=int, default=256, metavar="101..20000")
    parser.add_argument("--context", action="store_true")
    args = parser.parse_args()
    if not 101 <= args.files <= 20000:
        parser.error("--files must be between 101 and 20000")
    main(args.binary, args.syntax, args.files, args.context)
