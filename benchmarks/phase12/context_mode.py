"""Optional context-mode v2.2.20 passive retrieval comparison on the shipped corpus."""

import argparse
import datetime
import hashlib
import json
import os
from pathlib import Path
import platform
import queue
import re
import statistics
import subprocess
import tempfile
import threading
import time


VERSION = "2.2.20"
GIT_HEAD = "9bfb7cee7bf5ebc8d83eab44e86b128666be2d0a"
MAX_FRAME = 1024 * 1024
TIMEOUT = 30
CORPUS = Path(__file__).with_name("corpus.json")


class Client:
    def __init__(self, node, server, checkout, profile):
        env = {k: os.environ[k] for k in ("SystemRoot", "WINDIR") if k in os.environ}
        env.update(HOME=str(profile), USERPROFILE=str(profile), APPDATA=str(profile),
                   LOCALAPPDATA=str(profile), XDG_CACHE_HOME=str(profile / "cache"),
                   XDG_CONFIG_HOME=str(profile / "config"), TMP=str(profile), TEMP=str(profile),
                   TMPDIR=str(profile), CONTEXT_MODE_DATA_DIR=str(profile / "database"),
                   CLAUDE_PROJECT_DIR=str(checkout))
        self.child = subprocess.Popen([node, server], cwd=checkout, env=env,
                                      stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                      stderr=subprocess.DEVNULL)
        self.lines = queue.Queue(maxsize=1)
        self.thread = threading.Thread(target=self.read, daemon=True)
        self.thread.start()
        self.next_id = 0
        self.deadline = time.monotonic() + TIMEOUT

    def read(self):
        while True:
            raw = self.child.stdout.readline(MAX_FRAME + 1)
            # A queue flood is an invalid response and ends the trial.
            try:
                self.lines.put_nowait(raw)
            except queue.Full:
                return
            if not raw or len(raw) > MAX_FRAME:
                return

    def send(self, method, params, notification=False):
        message = {"jsonrpc": "2.0", "method": method, "params": params}
        if not notification:
            self.next_id += 1
            message["id"] = self.next_id
        self.child.stdin.write((json.dumps(message) + "\n").encode())
        self.child.stdin.flush()
        if notification:
            return None
        for _ in range(32):
            remain = self.deadline - time.monotonic()
            if remain <= 0:
                raise TimeoutError
            try:
                raw = self.lines.get(timeout=remain)
            except queue.Empty as error:
                raise TimeoutError from error
            if not raw or len(raw) > MAX_FRAME:
                raise ValueError("invalid response size")
            response = json.loads(raw)
            if response.get("id") == self.next_id:
                result = response.get("result")
                if not isinstance(result, dict) or result.get("isError"):
                    raise ProductError
                return result
        raise ValueError("invalid response sequence")

    def call(self, name, arguments):
        return self.send("tools/call", {"name": name, "arguments": arguments})

    def close(self):
        try:
            if self.child.poll() is None:
                # These two tool calls perform local reads and do not request execution.
                self.child.kill()
            self.child.wait(timeout=3)
        finally:
            self.child.stdin.close()
            self.child.stdout.close()
            self.thread.join(timeout=1)


class ProductError(Exception):
    pass


def run(node, server, fixture, case):
    with tempfile.TemporaryDirectory(prefix="context-mode benchmark ") as temporary:
        private = Path(temporary).resolve()
        checkout = private / "fixture résumé"
        profile = private / "profile"
        checkout.mkdir()
        profile.mkdir()
        files = {f["path"]: f["text"] for f in fixture["files"]}
        if case.get("git_edit"):
            files[fixture["edit"]["path"]] = fixture["edit"]["text"]
        # The corpus lives beside this harness. Never accept arbitrary source paths here.
        for path, contents in files.items():
            if not re.fullmatch(r"[\w -]+\.[a-z]+", path) or Path(path).name != path:
                raise ValueError("invalid fixture filename")
            (checkout / path).write_bytes(contents.encode())
        client = Client(node, server, checkout, profile)
        try:
            client.send("initialize", {"protocolVersion": "2025-11-25", "capabilities": {},
                                       "clientInfo": {"name": "cs-benchmark", "version": "1"}})
            client.send("notifications/initialized", {}, notification=True)
            discovered = {tool["name"] for tool in client.send("tools/list", {})["tools"]}
            if not {"ctx_index", "ctx_search"} <= discovered:
                raise ProductError
            begin = time.perf_counter_ns()
            index_bytes = 0
            for path in files:
                indexed = client.call("ctx_index", {"path": path})
                index_bytes += sum(len(item.get("text", "").encode()) for item in indexed.get("content", []))
            index_us = (time.perf_counter_ns() - begin) // 1000
            begin = time.perf_counter_ns()
            result = client.call("ctx_search", {"queries": [case["query"]]})
            search_us = (time.perf_counter_ns() - begin) // 1000
            display = "\n".join(item.get("text", "") for item in result.get("content", []))
            headings = list(re.finditer(r"^([^\r\n]+) #\d+: ", display, re.MULTILINE))
            excerpts = {path: [] for path in files}
            for offset, heading in enumerate(headings):
                path = heading.group(1)
                if path not in excerpts:
                    continue
                end = headings[offset + 1].start() if offset + 1 < len(headings) else len(display)
                excerpts[path].append(display[heading.end():end].split("\nMore:", 1)[0])
            found = sum(any(e["contains"] in snippet for snippet in excerpts[e["path"]])
                        for e in case["evidence"])
            expected = len(case["evidence"])
            return {"status": "success" if found == expected else ("partial" if found else "failure"),
                    "found_items": found, "expected_items": expected,
                    "display_bytes": len(display.encode()), "index_reply_bytes": index_bytes,
                    "index_time_us": index_us, "wall_time_us": search_us, "tool_calls": len(files) + 1,
                    "continuation_offered": "\nMore:" in display}
        except TimeoutError:
            return {"status": "timeout"}
        except ProductError:
            return {"status": "competitor_failure"}
        except (OSError, ValueError, TypeError, KeyError):
            return {"status": "infrastructure_failure"}
        finally:
            client.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("node", type=Path)
    parser.add_argument("package_directory", type=Path)
    parser.add_argument("--trials", type=int, default=3, choices=range(1, 8))
    args = parser.parse_args()
    raw = CORPUS.read_text(encoding="utf-8").encode()
    corpus = json.loads(raw)
    pkg = args.package_directory.resolve(strict=True)
    node = args.node.resolve(strict=True)
    env = {k: os.environ[k] for k in ("SystemRoot", "WINDIR") if k in os.environ}
    runtime = subprocess.check_output([node, "--version"], timeout=5, env=env, text=True).strip()
    if (json.loads((pkg / "package.json").read_bytes())["version"] != VERSION
            or not re.fullmatch(r"v\d+\.\d+\.\d+", runtime)
            or tuple(map(int, runtime[1:].split("."))) < (24, 15, 0)):
        parser.error("expected context-mode 2.2.20 and Node 24.15.0 or newer")
    server = (pkg / "server.mjs").resolve(strict=True)
    if server.parent != pkg:
        parser.error("invalid package server path")
    fixtures = {r["id"]: r for r in corpus["repositories"]}
    trials = []
    for case in corpus["retrieval"]:
        for number in range(1, args.trials + 1):
            try:
                row = run(node, server, fixtures[case["repository"]], case)
            except OSError:
                row = {"status": "infrastructure_failure"}
            trials.append({"task": case["id"], "repository": case["repository"], "trial": number, **row})
    print(json.dumps(dict(schema_version=1, benchmark_class="deterministic_competitor",
                          corpus_version=corpus["corpus_version"], corpus_sha256=hashlib.sha256(raw).hexdigest(),
                          package="context-mode", package_version=VERSION, package_git_head=GIT_HEAD,
                          server_sha256=hashlib.sha256(server.read_bytes()).hexdigest(), runtime=runtime,
                          os=platform.system(), arch=platform.machine(), timeout_ms=TIMEOUT * 1000,
                          timestamp_utc=datetime.datetime.now(datetime.timezone.utc).isoformat(), trials=trials),
                     indent=2))


if __name__ == "__main__":
    main()
