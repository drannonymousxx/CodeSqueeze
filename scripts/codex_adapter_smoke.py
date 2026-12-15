"""Release acceptance for a disposable Codex home. Python 3.11 or newer."""

import json
import os
from pathlib import Path
import queue
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import tomllib

from mcp_smoke import Client, fixture_env, payload


BASE = b"""# Preserve this comment and the spacing below.
model = "synthetic-model"

[mcp_servers.unrelated]
command = "unused-synthetic-server"
args = ["keep this"]
enabled = false

[mcp_servers.unrelated.env]
TOKEN = "synthetic-only"

[analytics]
enabled = false
"""
TOOLS = {"context", "search", "symbol", "project"}


class Fixture:
    def __init__(self, base, binary, codex):
        self.binary = binary
        self.home = base / "codex home λ"
        self.root = base / "checkout 漢"
        self.root.mkdir()
        self.config = self.home / "config.toml"
        self.backup = self.home / "contextsqueeze-codex-backup.json"
        bin_dir = base / "mock bin"
        bin_dir.mkdir()
        if not codex:
            marker = bin_dir / ("codex.exe" if os.name == "nt" else "codex")
            marker.write_bytes(b"unexecuted codex detection fixture")
            marker.chmod(0o700)
        allowed = {"SYSTEMROOT", "SYSTEMDRIVE", "WINDIR", "TEMP", "TMP", "HOME",
                   "APPDATA", "LOCALAPPDATA", "XDG_DATA_HOME", "XDG_CONFIG_HOME"}
        self.env = {k: v for k, v in fixture_env(base).items() if k.upper() in allowed}
        self.env.update(CODEX_HOME=str(self.home), USERPROFILE=str(base),
                        PATH=str(codex.parent if codex else bin_dir) + os.pathsep + os.defpath)
        self.codex = codex

    def run(self, *args, code=0, binary=None):
        result = subprocess.run([binary or self.binary, *args], cwd=self.root, env=self.env,
                                capture_output=True, encoding="utf-8", timeout=20)
        assert result.returncode == code, (args, result.returncode, result.stdout, result.stderr)
        assert "synthetic-only" not in result.stdout + result.stderr
        return result.stdout + result.stderr

    def current(self):
        return tomllib.loads(self.config.read_text(encoding="utf-8"))

    def setup(self, *args):
        return self.run("setup", "codex", "--root", str(self.root), *args)


def real_codex(f, launch):
    command = [f.codex, "mcp", "get", "contextsqueeze", "--json"]
    result = subprocess.run(command, cwd=f.root, env=f.env, check=True,
                            capture_output=True, encoding="utf-8", timeout=20)
    registered = json.loads(result.stdout)
    transport = registered.get("transport", registered)
    assert transport["command"] == launch["command"] and transport["args"] == launch["args"]
    child = subprocess.Popen([f.codex, "app-server", "--stdio"], cwd=f.root, env=f.env,
                             stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    messages = queue.Queue()

    def read():
        for line in child.stdout:
            messages.put(json.loads(line))
        messages.put(None)

    reader = threading.Thread(target=read, daemon=True)
    reader.start()
    deadline = time.monotonic() + 35

    def send(method, params=None, id_=None):
        request = {"method": method, "params": params or {}}
        if id_ is not None:
            request["id"] = id_
        child.stdin.write(json.dumps(request).encode() + b"\n")
        child.stdin.flush()
        if id_ is None:
            return None
        for _ in range(100):
            frame = messages.get(timeout=max(0.1, deadline - time.monotonic()))
            assert frame is not None, f"Codex app-server closed during {method}"
            if frame.get("id") == id_:
                assert "result" in frame, (method, frame.get("error", {}).get("code"))
                return frame["result"]
        raise AssertionError(f"No Codex response to {method}")

    try:
        send("initialize", {
            "clientInfo": {"name": "contextsqueeze_test", "title": "ContextSqueeze test", "version": "1"},
            "capabilities": {"experimentalApi": True},
        }, 1)
        send("initialized")
        listed = send("mcpServerStatus/list", {"serverName": "contextsqueeze"}, 2)
        record = next(item for item in listed["data"] if item["name"] == "contextsqueeze")
        assert set(record["tools"]) == TOOLS
        thread = send("thread/start", {"cwd": str(f.root), "ephemeral": True,
                                      "approvalPolicy": "never", "sandbox": "read-only"}, 3)
        called = send("mcpServer/tool/call", {"threadId": thread["thread"]["id"],
                      "server": "contextsqueeze", "tool": "project", "arguments": {}}, 4)
        assert not called.get("isError") and called["structuredContent"]["git"]["status"] == "absent"
    finally:
        child.stdin.close()
        try:
            child.wait(timeout=8)
        except subprocess.TimeoutExpired:
            child.kill()
            child.wait(timeout=8)
        reader.join(timeout=2)
        child.stdout.close()
    print("Installed Codex parsed the entry, initialized MCP, listed four tools and called project")


def exercise(base, binary, codex):
    f = Fixture(base, binary, codex)
    assert "codex=available integration=not-configured" in f.run("detect", "codex")
    assert not f.home.exists()
    assert "will back up" in f.setup("--dry-run")
    assert not f.home.exists()
    if not codex:
        absent_path = base / "empty PATH"
        absent_path.mkdir()
        old_path = f.env["PATH"]
        f.env["PATH"] = str(absent_path)
        assert "codex=unavailable integration=not-configured" in f.run("detect", "codex")
        f.env["PATH"] = old_path
    f.home.mkdir(mode=0o700)
    original = BASE.replace(b"\n", b"\r\n")
    f.config.write_bytes(original)
    assert "setup applied" in f.setup()
    assert f.config.read_bytes().startswith(original)
    parsed = f.current()
    assert parsed["mcp_servers"]["unrelated"]["env"]["TOKEN"] == "synthetic-only"
    launch = parsed["mcp_servers"]["contextsqueeze"]
    assert Path(launch["command"]).samefile(binary)
    assert launch["args"][:2] == ["mcp", "--root"]
    assert Path(launch["args"][2]).samefile(f.root)
    with Client(Path(launch["command"]), Path(launch["args"][2]), f.env) as c:
        c.initialize()
        assert {t["name"] for t in c.request("tools/list")["result"]["tools"]} == TOOLS
        assert payload(c.call("project")) == {"index": "missing", "git": {"status": "absent"}}
    if codex:
        real_codex(f, launch)
    assert "integration=healthy" in f.run("doctor", "codex")
    installed = f.config.read_bytes()
    backup = f.backup.read_bytes()
    assert json.loads(backup)["before"].encode() == original
    if os.name != "nt":
        assert f.backup.stat().st_mode & 0o077 == 0
    for _ in range(2):
        assert "setup unchanged" in f.setup()
        assert f.config.read_bytes() == installed and f.backup.read_bytes() == backup
    # Move the checkout away, then repair the adapter to target its new location.
    prior = f.root
    renamed = base / "relocated checkout"
    f.root.rename(renamed)
    f.root = renamed
    assert "integration=invalid-root" in f.run("doctor", "codex")
    assert "setup applied" in f.setup()
    assert "integration=healthy" in f.run("doctor", "codex")
    assert Path(f.current()["mcp_servers"]["contextsqueeze"]["args"][2]).samefile(f.root)
    assert not prior.exists()
    after_repair = f.config.read_bytes()
    f.config.write_bytes(b"# Legitimate post-install edit\n" + after_repair)
    revised = f.config.read_bytes()
    assert "would discard edits" in f.run("restore", "codex", code=1)
    assert f.config.read_bytes() == revised
    assert "removed the managed entry" in f.run("uninstall", "codex")
    assert f.config.read_bytes() == b"# Legitimate post-install edit\n" + original
    assert "found no managed entry" in f.run("uninstall", "codex")
    assert "restored the preceding config" in f.run("restore", "codex")
    assert f.config.read_bytes() == revised

    # A manual edit inside the managed entry is never executed or overwritten.
    conflict = revised.replace(b'args = ["mcp", "--root",', b'args = ["not-mcp", "--root",')
    assert conflict != revised
    f.config.write_bytes(conflict)
    assert "integration=user-owned-or-edited" in f.run("doctor", "codex")
    f.run("uninstall", "codex", code=1)
    assert f.config.read_bytes() == conflict
    block = revised[revised.index(b"# BEGIN ContextSqueeze"):]
    f.config.write_bytes(revised + b"\n" + block)
    assert "integration=malformed-entry" in f.run("doctor", "codex")

    # A different installation can diagnose and replace a stale owned command.
    moved_binary = base / "second installation" / binary.name
    moved_binary.parent.mkdir()
    shutil.copy2(binary, moved_binary)
    f.config.write_bytes(revised)
    assert "integration=stale-executable" in f.run("doctor", "codex", binary=moved_binary)
    f.run("setup", "codex", binary=moved_binary)
    moved_binary.unlink()
    assert "integration=missing-executable" in f.run("doctor", "codex")
    assert "setup applied" in f.setup()

    # Broken ContextSqueeze settings make the actual MCP child fail to initialize.
    if sys.platform == "darwin":
        settings = base / "Library" / "Application Support" / "contextsqueeze"
    else:
        settings = base / "config" / "contextsqueeze"
    settings.mkdir(parents=True, exist_ok=True)
    app_config = settings / "config.toml"
    app_config.write_bytes(b"schema_version = [\n")
    before_failure = f.config.read_bytes(), f.backup.read_bytes()
    assert "integration=mcp-failed" in f.run("doctor", "codex")
    f.run("setup", "codex", code=1)
    assert (f.config.read_bytes(), f.backup.read_bytes()) == before_failure
    app_config.unlink()

    # Fresh second fixture proves exact rollback, including an originally absent file.
    second = base / "exact"
    second.mkdir()
    g = Fixture(second, binary, codex)
    assert "setup applied" in g.setup()
    assert "restored the preceding config" in g.run("restore", "codex")
    assert not g.config.exists()
    g.config.write_bytes(original)
    assert "setup applied" in g.setup()
    assert "restored the preceding config" in g.run("restore", "codex")
    assert g.config.read_bytes() == original

    # Valid TOML with inline MCP tables cannot be patched by an appended table.
    # Parse, semantic validation and unrelated journal failures leave bytes intact.
    for planted in [b"model = [\n", b"mcp_servers = { unrelated = { command = 'keep' } }\n",
                    b"[mcp_servers.contextsqueeze]\ncommand = 'user-owned'\n"]:
        g.config.write_bytes(planted)
        g.run("setup", "codex", code=1)
        assert g.config.read_bytes() == planted
    g.config.write_bytes(BASE)
    g.backup.write_bytes(b"unrelated data")
    assert "integration=invalid-backup" in g.run("detect", "codex")
    g.run("setup", "codex", code=1)
    assert g.backup.read_bytes() == b"unrelated data" and g.config.read_bytes() == BASE


def main(executable, codex=None):
    binary = Path(executable).resolve(strict=True)
    codex = Path(codex).absolute() if codex else None
    with tempfile.TemporaryDirectory() as tmp:
        exercise(Path(tmp).resolve(), binary, codex)
    print("Codex adapter release E2E passed: detection, dry-run, MCP, idempotency, stale root, conflict, uninstall and rollback")


if __name__ == "__main__":
    main(*sys.argv[1:])
