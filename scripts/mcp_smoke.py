"""Exercise the release server as an external MCP client using disposable repositories."""

from contextlib import closing
import json
import os
from pathlib import Path
import queue
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time


MODERN = {
    "io.modelcontextprotocol/protocolVersion": "2026-07-28",
    "io.modelcontextprotocol/clientCapabilities": {},
}
TOOLS = {"context", "search", "symbol", "project", "session_save", "session_resume", "session_forget"}


class Client:
    def __init__(self, binary, root, env):
        self.process = subprocess.Popen(
            [binary, "mcp", "--root", root], executable=binary, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=subprocess.PIPE, cwd=root, env=env,
        )
        self.lines = queue.Queue()
        self.reader = threading.Thread(target=self.read, daemon=True)
        self.reader.start()
        self.next_id = 0

    def read(self):
        for line in self.process.stdout:
            self.lines.put(line)
        self.lines.put(None)

    def __enter__(self):
        return self

    def __exit__(self, exc_type, *_):
        self.process.stdin.close()
        try:
            code = self.process.wait(timeout=12)
            self.reader.join(timeout=2)
            stderr = self.process.stderr.read()
            if exc_type is None:
                assert code == 0 and not stderr, (code, stderr)
                assert self.lines.get(timeout=2) is None, "unexpected response at shutdown"
        finally:
            if self.process.poll() is None:
                self.process.kill()
                self.process.wait()
            self.process.stdout.close()
            self.process.stderr.close()

    def send(self, message):
        self.raw(json.dumps(message).encode("utf-8") + b"\n")

    def raw(self, data):
        self.process.stdin.write(data)
        self.process.stdin.flush()

    def receive(self):
        line = self.lines.get(timeout=40)
        assert line and len(line) <= 1024 * 1024 + 1, repr(line)
        message = json.loads(line)
        assert message["jsonrpc"] == "2.0", message
        return message

    def start(self, method, params=None):
        self.next_id += 1
        self.send({"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params or {}})
        return self.next_id

    def request(self, method, params=None):
        request_id = self.start(method, params)
        msg = self.receive()
        assert msg.get("id") == request_id, msg
        return msg

    def call(self, name, args=None, modern=False):
        params = {"name": name, "arguments": args or {}}
        if modern:
            params["_meta"] = MODERN
        return self.request("tools/call", params)

    def notify(self, method, params=None):
        self.send({"jsonrpc": "2.0", "method": method, "params": params or {}})

    def initialize(self, client_name="release-smoke"):
        result = self.request("initialize", {
            "protocolVersion": "2025-11-25", "capabilities": {},
            "clientInfo": {"name": client_name, "version": "1"},
        })["result"]
        assert result["protocolVersion"] == "2025-11-25"
        self.notify("notifications/initialized")


def payload(response):
    result = response["result"]
    assert not result["isError"], result
    structured = result["structuredContent"]
    assert json.loads(result["content"][0]["text"]) == structured
    return structured


def fixture_env(base):
    return {
        **os.environ, "HOME": str(base), "APPDATA": str(base / "config"),
        "LOCALAPPDATA": str(base / "data"), "XDG_DATA_HOME": str(base / "data"),
        "XDG_CONFIG_HOME": str(base / "config"),
    }


def cli(binary, root, env, *args):
    return subprocess.run(
        [binary, *args], executable=binary, cwd=root, env=env, capture_output=True, encoding="utf-8",
        errors="strict", check=True, timeout=40,
    ).stdout


def only_index(base):
    paths = list(base.rglob("*.sqlite"))
    assert len(paths) == 1, paths
    return paths[0]


def exercise(binary, base):
    root = base / "checkout λ"
    root.mkdir()
    env = fixture_env(base)
    with Client(binary, root, env) as c:
        assert c.request("tools/list")["error"]["code"] == -32000
        c.initialize()
        assert {t["name"] for t in c.request("tools/list")["result"]["tools"]} == TOOLS
        assert payload(c.call("project")) == {"index": "missing", "git": {"status": "absent"}}
        assert c.call("search", {"query": "ledger"})["result"]["isError"]
        assert payload(c.call("context", {"query": "ledger"}))["evidence"] == []
        assert payload(c.call("project"))["index"] == "ready"
        source = "fn ledger() { println!(\"λ ledger\"); }\n"
        (root / "λ receipt.rs").write_bytes(source.encode())
        (root / "note data.go").write_text("ledger " + "é" * 120, encoding="utf-8")
        marker = base / "ran"
        (root / "build.py").write_text(
            f"from pathlib import Path\nPath({str(marker)!r}).touch()\n", encoding="utf-8")
        if os.name == "nt":
            from _winapi import CreateJunction

            outside = base / "external directory"
            outside.mkdir()
            (outside / "external.rs").write_text("fn external_secret() {}\n", encoding="utf-8")
            CreateJunction(str(outside), str(root / "linked directory"))
        else:
            outside = base / "external.rs"
            outside.write_text("fn external_secret() {}\n", encoding="utf-8")
            (root / "linked.rs").symlink_to(outside)
        first_args = {"query": "ledger", "budget": 64}
        first = payload(c.call("context", first_args))
        assert first == payload(c.call("context", first_args))
        assert first["evidence"][0]["path"] == "λ receipt.rs"
        item = first["evidence"][0]
        assert source.encode()[item["start_byte"]:item["end_byte"]].decode() == item["text"]
        assert item["signals"]["exact_symbols"] == 1 and item["syntax_boundary"]
        assert 'evidence "λ receipt.rs" 0..' in cli(binary, root, env, "context", "ledger", "--budget", "64")
        assert first["continuation"] and first["source_bytes"] <= 64
        deeper = {**first_args, "continuation": first["continuation"]}
        assert payload(c.call("context", deeper))["evidence"][0]["path"] == "note data.go"
        search = payload(c.call("search", {"query": "ledger"}))
        assert search["paths"] == [json.loads(line) for line in cli(binary, root, env, "search", "ledger").splitlines()]
        assert payload(c.call("search", {"query": "ledger", "limit": 1}))["limited"]
        symbol = payload(c.call("symbol", {"path": "λ receipt.rs"}))
        fact = next(f for f in symbol["facts"] if f["name"] == "ledger")
        assert f'{fact["start_byte"]}..{fact["end_byte"]} function "ledger"' in cli(
            binary, root, env, "inspect", "λ receipt.rs")
        assert payload(c.call("symbol", {"path": "note data.go"}))["analysis"] == "unsupported"
        assert payload(c.call("search", {"query": "external_secret"}))["paths"] == []
        db = only_index(base)
        with closing(sqlite3.connect(db)) as locker:
            locker.execute("BEGIN IMMEDIATE")
            stale_id = c.start("tools/call", {
                "name": "context", "arguments": deeper,
                "_meta": {"progressToken": "stale"},
            })
            assert c.receive()["params"]["progressToken"] == "stale"
            (root / "λ receipt.rs").write_text(
                "fn ledger() { println!(\"changed\"); }\n", encoding="utf-8")
            locker.rollback()
        stale = c.receive()
        assert stale["id"] == stale_id and stale["result"]["isError"], stale
        assert "context changed" in stale["result"]["content"][0]["text"], stale
        assert c.call("symbol", {"path": "../external.rs"})["result"]["isError"]
        assert c.call("symbol", {"path": "C:/external.rs"})["result"]["isError"]
        assert c.call("search", {"query": "x", "limit": 51})["result"]["isError"]
        assert c.call("search", {"query": "x", "extra": True})["result"]["isError"]
        assert c.call("context", {"query": "x", "continuation": "tampered"})["result"]["isError"]
        assert c.call("missing")["error"]["code"] == -32602
        for raw, code in [(b'{\n', -32700), (b'[]\n', -32600), (b'{"a":"\\ud800"}\n', -32700),
                          (b'x' * 16385 + b'\n', -32001)]:
            c.raw(raw)
            assert c.receive()["error"]["code"] == code
        assert c.request("ping")["result"] == {}
        assert not marker.exists()

        # A real transaction holds the SQLite writer lock while the context call
        # tries to refresh it. Progress and a concurrent busy reply confirm an
        # active request before cancellation. A read after release proves recovery.
        with closing(sqlite3.connect(db)) as locker:
            locker.execute("BEGIN IMMEDIATE")
            cancel_id = c.start("tools/call", {
                "name": "context", "arguments": {"query": "ledger"},
                "_meta": {"progressToken": "active"},
            })
            assert c.receive()["params"]["progressToken"] == "active"
            assert c.call("project")["error"]["code"] == -32004
            c.notify("notifications/cancelled", {"requestId": cancel_id})
            assert c.request("ping")["result"] == {}
            locker.rollback()
        until = time.monotonic() + 12
        while True:
            response = c.call("search", {"query": "ledger"})
            if "error" not in response:
                assert payload(response)["paths"]
                break
            assert response["error"]["code"] == -32004 and time.monotonic() < until, response
            time.sleep(0.05)

        # Keep the index lock until the tool's configured deadline has elapsed.
        # SQLite's built-in busy wait can finish after the deadline.
        with closing(sqlite3.connect(db)) as locker:
            locker.execute("BEGIN IMMEDIATE")
            timeout_id = c.start("tools/call", {
                "name": "context", "arguments": {"query": "ledger", "timeout_ms": 50},
                "_meta": {"progressToken": "deadline"},
            })
            assert c.receive()["params"]["progressToken"] == "deadline"
            time.sleep(0.15)
            locker.rollback()
        response = c.receive()
        assert response["id"] == timeout_id and response["error"]["code"] == -32003, response
        assert payload(c.call("search", {"query": "ledger"}))["paths"]
        assert payload(c.call("context", {"query": "ledger"}))["evidence"]

    with Client(binary, root, env) as c:
        discover = c.request("server/discover", {"_meta": MODERN})["result"]
        assert discover["resultType"] == "complete" and "2026-07-28" in discover["supportedVersions"]
        assert c.request("tools/list", {"_meta": MODERN})["result"]["tools"]
        assert c.request("tools/list", {"_meta": {**MODERN, "io.modelcontextprotocol/protocolVersion": "2099-01-01"}})["error"]["code"] == -32022
        assert payload(c.call("project", modern=True))["index"] == "ready"
        assert payload(c.call("search", {"query": "changed"}, modern=True))["paths"] == ["λ receipt.rs"]

    git_env = {key: value for key, value in env.items() if not key.startswith("GIT_")}
    git_env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=str(base / "no-git-config"))
    subprocess.run(
        ["git", "init", "-b", "fixture"], cwd=root, env=git_env, capture_output=True,
        check=True, timeout=20,
    )
    with Client(binary, root, env) as c:
        c.initialize()
        assert payload(c.call("project"))["git"] == {
            "status": "available", "branch": "fixture", "head": None,
        }

    db.write_bytes(b"corrupted index")
    with Client(binary, root, env) as c:
        c.initialize()
        for tool, args in [("project", {}), ("search", {"query": "ledger"})]:
            reply = c.call(tool, args)
            assert reply["result"]["isError"] and str(base) not in str(reply), reply
        assert c.request("ping")["result"] == {}

    process = subprocess.Popen(
        [binary, "mcp", "--root", root], executable=binary, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
        stderr=subprocess.PIPE, env=env,
    )
    try:
        process.stdout.close()
        process.stdin.write(json.dumps({
            "jsonrpc": "2.0", "id": 1, "method": "server/discover", "params": {"_meta": MODERN},
        }).encode() + b"\n")
        process.stdin.flush()
        assert process.wait(timeout=12) == 0
        assert process.stderr.read() == b""
    finally:
        if process.poll() is None:
            process.kill()
            process.wait()
        process.stdin.close()
        process.stderr.close()


def main(executable):
    binary = Path(executable).resolve(strict=True)
    with tempfile.TemporaryDirectory() as temp:
        exercise(binary, Path(temp))
    print("MCP release smoke passed: legacy and modern lifecycle, tool discovery, parity, limits, cancellation, timeout, recovery, EOF and broken pipe")


if __name__ == "__main__":
    main(sys.argv[1])
