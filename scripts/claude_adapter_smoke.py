"""Isolated release acceptance for the Claude adapter and an optional installed Claude CLI."""

from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import threading

from mcp_smoke import Client, fixture_env, payload


BASE = b'''{
  "theme": "dark",
  "synthetic": {"secret":"fixture-only", "counter":123456789012345678901234567890},
  "mcpServers": {"unrelated": {"type":"stdio","command":"unused"}},
  "projects": {}
}
'''
TOOLS = {"context", "search", "symbol", "project"}
QUERY = "terminalorchid"


class Fixture:
    def __init__(self, base, binary, claude=None):
        self.binary = binary
        self.claude = claude
        self.home = base / "Claude home λ"
        self.profile = base / "profile"
        self.profile.mkdir()
        self.root = base / "working tree 漢"
        self.root.mkdir()
        self.config = self.home / ".claude.json"
        self.backup = self.home / "contextsqueeze-claude-backup.json"
        launcher = base / "fixture bin"
        launcher.mkdir()
        if claude is None:
            marker = launcher / ("claude.exe" if os.name == "nt" else "claude")
            marker.write_bytes(b"read-only launcher discovery fixture")
            marker.chmod(0o700)
        system = {"SYSTEMROOT", "WINDIR", "SYSTEMDRIVE", "TEMP", "TMP", "APPDATA",
                  "LOCALAPPDATA", "XDG_CONFIG_HOME", "XDG_DATA_HOME"}
        self.env = {k: v for k, v in fixture_env(base).items() if k.upper() in system}
        self.env.update(
            HOME=str(self.profile), USERPROFILE=str(self.profile), CLAUDE_CONFIG_DIR=str(self.home),
            PATH=str(claude.parent if claude else launcher) + os.pathsep + os.defpath,
            CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC="1", DISABLE_TELEMETRY="1",
            DISABLE_AUTOUPDATER="1", CLAUDE_CODE_DISABLE_BACKGROUND_TASKS="1",
            CLAUDE_CODE_DISABLE_TERMINAL_TITLE="1",
            HTTP_PROXY="http://127.0.0.1:1", HTTPS_PROXY="http://127.0.0.1:1",
            NO_PROXY="127.0.0.1,localhost",
        )

    def run(self, *args, code=0, binary=None):
        proc = subprocess.run(
            [binary or self.binary, *args], cwd=self.root, env=self.env,
            capture_output=True, encoding="utf-8", timeout=25,
        )
        assert proc.returncode == code, (args, proc.returncode, proc.stdout, proc.stderr)
        assert "fixture-only" not in proc.stdout + proc.stderr
        return proc.stdout + proc.stderr

    def data(self):
        return json.loads(self.config.read_bytes())

    def entry(self):
        return next(iter(self.data()["projects"].values()))["mcpServers"]["contextsqueeze"]

    def seed(self, text=BASE):
        self.home.mkdir(mode=0o700, exist_ok=True)
        self.config.write_bytes(text)


def real_host(fixture):
    # Suppress other MCP servers during the CLI acceptance. The synthetic unrelated
    # server and user data are preserved in the core fixture, and a separate test
    # below starts the host using only the adapter-produced local registration.
    output = fixture.run("mcp", "get", "contextsqueeze", binary=fixture.claude)
    assert "Connected" in output, output
    call_through_host(fixture)
    print("Installed Claude recognized and connected to the local entry, listed the four MCP tools, and called project and search")


def call_through_host(fixture):
    # A loopback Messages API stand-in chooses deterministic MCP calls. Claude
    # Code still handles server discovery, initialization and actual tool calls.
    calls = []
    rejected = []
    traffic = []
    prefix = "mcp__contextsqueeze__"
    plan = [("project", {}), ("search", {"query": QUERY})]

    class Messages(BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def do_POST(self):
            try:
                size = int(self.headers["Content-Length"])
                assert 0 < size < 4 * 1024 * 1024
                request = json.loads(self.rfile.read(size))
                if self.path.split("?")[0].endswith("/count_tokens"):
                    return self.reply({"input_tokens": 10})
                assert self.path.split("?")[0] == "/v1/messages", self.path
                names = {tool["name"] for tool in request.get("tools", []) if tool["name"].startswith(prefix)}
                primary = "Run the fixture MCP checks." in json.dumps(request["messages"])
                traffic.append((primary, sorted(tool["name"] for tool in request.get("tools", [])), bool(request.get("stream"))))
                auxiliary = not names
                if not auxiliary:
                    assert names == {prefix + name for name in TOOLS}
                results = [block for turn in request["messages"] if isinstance(turn["content"], list)
                           for block in turn["content"] if block.get("type") == "tool_result"]
                step = len(results)
                assert step <= len(plan)
                for i, result in enumerate(results):
                    assert result["tool_use_id"] == f"toolu_phase8_{i}" and not result.get("is_error"), result
                    content = result["content"]
                    # Claude can append its own tool-output annotations after the JSON.
                    body = content[0]["text"] if isinstance(content, list) else content
                    data, _ = json.JSONDecoder().raw_decode(body.lstrip())
                    if i == 0:
                        assert data["index"] == "ready" and data["git"]["status"] == "absent", data
                    else:
                        assert data["paths"] == ["evidence.txt"], data
                if auxiliary:
                    # Claude can send a model-access probe or title request
                    # before or alongside the actual MCP conversation.
                    block = {"type": "text", "text": "OK"}
                    reason = "end_turn"
                elif step < len(plan):
                    tool, arguments = plan[step]
                    block = {"type": "tool_use", "id": f"toolu_phase8_{step}", "name": prefix + tool, "input": arguments}
                    reason = "tool_use"
                else:
                    block = {"type": "text", "text": "Fixture calls passed."}
                    reason = "end_turn"
                if not auxiliary:
                    calls.append(step)
                message = {"id": f"msg_phase8_{step}", "type": "message", "role": "assistant",
                           "model": "claude-sonnet-4-6", "content": [block], "stop_reason": reason,
                           "stop_sequence": None, "usage": {"input_tokens": 10, "output_tokens": 8}}
                if not request.get("stream"):
                    return self.reply(message)
                start = dict(message, content=[], stop_reason=None, usage={"input_tokens": 10, "output_tokens": 0})
                block_start = dict(block, **({"input": {}} if reason == "tool_use" else {"text": ""}))
                delta = ({"type": "input_json_delta", "partial_json": json.dumps(block["input"])}
                         if reason == "tool_use" else {"type": "text_delta", "text": block["text"]})
                events = [
                    {"type": "message_start", "message": start},
                    {"type": "content_block_start", "index": 0, "content_block": block_start},
                    {"type": "content_block_delta", "index": 0, "delta": delta},
                    {"type": "content_block_stop", "index": 0},
                    {"type": "message_delta", "delta": {"stop_reason": reason, "stop_sequence": None},
                     "usage": {"output_tokens": 8}},
                    {"type": "message_stop"},
                ]
                data = "".join(f"event: {e['type']}\ndata: {json.dumps(e)}\n\n" for e in events).encode()
                self.send_response(200)
                self.send_header("Content-Type", "text/event-stream")
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)
            except (AssertionError, KeyError, ValueError, TypeError) as error:
                rejected.append((self.path.split("?")[0], type(error).__name__, str(error)))
                self.send_error(400, "Unexpected fixture request")

        def reply(self, value):
            data = json.dumps(value).encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

    with ThreadingHTTPServer(("127.0.0.1", 0), Messages) as server:
        worker = threading.Thread(target=server.serve_forever, daemon=True)
        worker.start()
        env = {**fixture.env, "ANTHROPIC_BASE_URL": f"http://127.0.0.1:{server.server_port}",
               "ANTHROPIC_API_KEY": "synthetic-loopback-only", "MCP_TIMEOUT": "12000",
               "ENABLE_TOOL_SEARCH": "false"}
        try:
            # The explicit input uses the exact installed launch descriptor and
            # makes Claude wait for MCP discovery before the print-mode turn.
            # mcp get above independently verifies local-scope discovery.
            launch = fixture.home / "acceptance-mcp.json"
            launch.write_text(json.dumps({"mcpServers": {"contextsqueeze": fixture.entry()}}), encoding="utf-8")
            run = subprocess.run(
                [fixture.claude, "--print", "--no-session-persistence", "--model", "claude-sonnet-4-6",
                 "--strict-mcp-config", "--mcp-config", str(launch),
                 "--permission-mode", "dontAsk", "--allowedTools", prefix + "project",
                 prefix + "search", "--", "Run the fixture MCP checks."],
                cwd=fixture.root, env=env, capture_output=True, encoding="utf-8", timeout=45,
            )
        finally:
            server.shutdown()
            worker.join(timeout=3)
        assert run.returncode == 0 and calls == [0, 1, 2] and not rejected, (
            run.returncode, calls, traffic, rejected, run.stdout, run.stderr,
        )


def exercise(base, binary, claude):
    f = Fixture(base, binary, claude)
    assert "claude=available integration=not-configured" in f.run("detect", "claude")
    assert "will back up" in f.run("setup", "claude", "--dry-run")
    assert not f.home.exists()
    if claude is None:
        original_path = f.env["PATH"]
        f.env["PATH"] = str(base / "missing-bin")
        assert "claude=unavailable" in f.run("detect", "claude")
        f.run("setup", "claude", code=1)
        f.env["PATH"] = original_path
    f.seed()
    assert "setup applied" in f.run("setup", "claude")
    assert f.data()["mcpServers"] == json.loads(BASE)["mcpServers"]
    assert b'123456789012345678901234567890' in f.config.read_bytes()
    launch = f.entry()
    assert launch["type"] == "stdio"
    assert Path(launch["command"]).samefile(binary)
    assert launch["args"][:2] == ["mcp", "--root"] and Path(launch["args"][2]).samefile(f.root)
    assert not (f.root / ".mcp.json").exists()
    (f.root / "evidence.txt").write_text(QUERY, encoding="utf-8")
    f.run("index")
    with Client(Path(launch["command"]), Path(launch["args"][2]), f.env) as client:
        client.initialize()
        assert {t["name"] for t in client.request("tools/list")["result"]["tools"]} == TOOLS
        assert payload(client.call("project"))["index"] == "ready"
        assert payload(client.call("search", {"query": QUERY}))["paths"] == ["evidence.txt"]
    assert "integration=healthy" in f.run("doctor", "claude")
    installed, backup = f.config.read_bytes(), f.backup.read_bytes()
    assert json.loads(backup)["latest"]["source"].encode() == BASE
    if os.name != "nt":
        assert f.backup.stat().st_mode & 0o077 == 0
    for _ in range(2):
        assert "setup unchanged" in f.run("setup", "claude")
        assert (f.config.read_bytes(), f.backup.read_bytes()) == (installed, backup)
    if claude:
        data = f.data()
        data["mcpServers"]["unrelated"]["disabled"] = True
        del data["mcpServers"]["unrelated"]
        f.config.write_text(json.dumps(data), encoding="utf-8")
        real_host(f)
        f.config.write_bytes(installed)

    f.config.write_bytes(installed.replace(b'"dark"', b'"light"'))
    assert "restored the preceding MCP registration" in f.run("restore", "claude")
    assert f.data()["theme"] == "light" and "integration=not-configured" in f.run("detect", "claude")
    f.run("setup", "claude")
    relocated = base / "second install" / binary.name
    relocated.parent.mkdir()
    shutil.copy2(binary, relocated)
    assert "integration=stale-executable" in f.run("doctor", "claude", binary=relocated)
    f.run("setup", "claude", binary=relocated)
    relocated.unlink()
    assert "integration=missing-executable" in f.run("doctor", "claude")
    f.run("setup", "claude")
    good = f.config.read_bytes()
    altered = f.data()
    next(iter(altered["projects"].values()))["mcpServers"]["contextsqueeze"]["env"] = {"TOKEN": "fixture-only"}
    f.config.write_text(json.dumps(altered), encoding="utf-8")
    altered_bytes = f.config.read_bytes()
    assert "integration=user-owned-or-edited" in f.run("doctor", "claude")
    f.run("uninstall", "claude", code=1)
    f.run("restore", "claude", code=1)
    assert f.config.read_bytes() == altered_bytes
    f.config.write_bytes(good)
    f.run("uninstall", "claude")
    assert "found no managed entry" in f.run("uninstall", "claude")
    assert f.data()["theme"] == "light" and f.data()["mcpServers"] == json.loads(BASE)["mcpServers"]
    f.run("restore", "claude")
    assert f.entry()["type"] == "stdio"
    f.run("uninstall", "claude")

    # Validation and shadowing failures must leave the user's bytes unchanged.
    for before in (b'{"broken":', b'{"projects":{},"projects":{}}', b"x" * (1024 * 1024 + 1),
                   b'{"mcpServers":{"contextsqueeze":{"type":"stdio","command":"unmanaged"}}}'):
        f.config.write_bytes(before)
        f.run("setup", "claude", code=1)
        assert f.config.read_bytes() == before
    f.config.write_bytes(BASE)
    shared = f.root / ".mcp.json"
    shared.write_bytes(b'{"mcpServers":{"contextsqueeze":{"type":"stdio","command":"unmanaged"}}}')
    f.run("setup", "claude", code=1)
    assert f.config.read_bytes() == BASE
    shared.unlink()
    if os.name != "nt":
        target = f.home / "elsewhere"
        target.write_bytes(BASE)
        f.config.unlink()
        f.config.symlink_to(target)
        f.run("setup", "claude", code=1)
        assert target.read_bytes() == BASE
        f.config.unlink()
        f.config.symlink_to(f.home / "missing")
        f.run("setup", "claude", code=1)
        f.config.unlink()
        f.config.write_bytes(BASE)
        f.backup.unlink()
        f.backup.symlink_to(target)
        f.run("setup", "claude", code=1)
        assert target.read_bytes() == BASE

    # Claude local scope in a normal Git checkout uses the Git project root,
    # even when the configured source root is a nested directory.
    git = shutil.which("git")
    assert git, "Git required for the adapter acceptance checkout"
    nested_lab = base / "nested git fixture"
    nested_lab.mkdir()
    g = Fixture(nested_lab, binary, claude)
    g.seed(b"{}")
    subprocess.run([git, "init", "-b", "fixture"], cwd=g.root, env=g.env,
                   capture_output=True, check=True, timeout=20)
    nested = g.root / "inner scope"
    nested.mkdir()
    assert "setup applied" in g.run("setup", "claude", "--root", str(nested))
    key = next(iter(g.data()["projects"]))
    assert Path(key).samefile(g.root) and Path(g.entry()["args"][2]).samefile(nested)
    if claude:
        assert "Connected" in g.run("mcp", "get", "contextsqueeze", binary=claude)
    nested.rmdir()
    assert "integration=invalid-root" in g.run("doctor", "claude")
    assert "setup applied" in g.run("setup", "claude")
    assert "integration=healthy" in g.run("doctor", "claude")
    if sys.platform == "darwin":
        settings = g.profile / "Library" / "Application Support"
    else:
        settings = Path(g.env["APPDATA" if os.name == "nt" else "XDG_CONFIG_HOME"])
    config = settings / "contextsqueeze" / "config.toml"
    config.parent.mkdir(parents=True, exist_ok=True)
    config.write_bytes(b"schema_version = [")
    previous = g.config.read_bytes(), g.backup.read_bytes()
    assert "integration=mcp-failed" in g.run("doctor", "claude")
    g.run("setup", "claude", code=1)
    assert (g.config.read_bytes(), g.backup.read_bytes()) == previous


def main(executable, claude=None):
    binary = Path(executable).resolve(strict=True)
    claude = Path(claude).absolute() if claude else None
    with tempfile.TemporaryDirectory() as temp:
        exercise(Path(temp).resolve(), binary, claude)
    print("Claude adapter release E2E passed: detection, dry-run, MCP, idempotency, stale executable, conflicts, uninstall and restore")


if __name__ == "__main__":
    main(*sys.argv[1:])
