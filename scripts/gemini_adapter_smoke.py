"""Exercise the release adapter in a disposable home and optionally with Gemini CLI."""

import json
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import threading
import time

from mcp_smoke import Client, fixture_env, payload


BASE = b'''{
  // Unrelated user settings and numeric spelling must survive.
  "general": { "checkpointing": { "enabled": false } },
  "mcpServers": { "other": {"command":"fixture-only-other-server"} },
  "unrelated": 123456789012345678901234567890
}
'''
QUERY = "amberterminal"
TOOLS = {"context", "search", "symbol", "project"}


class Fixture:
    def __init__(self, base, binary, gemini_js=None, node=None):
        self.binary = binary
        self.home = base / "Gemini profile λ"
        self.home.mkdir()
        self.root = base / "checkout 漢"
        self.root.mkdir()
        scratch = base / "tmp"
        scratch.mkdir()
        self.config = self.home / ".gemini" / "settings.json"
        self.backup = self.config.with_name("contextsqueeze-gemini-backup.json")
        launcher = base / "fixture bin"
        launcher.mkdir()
        marker = launcher / ("gemini.cmd" if os.name == "nt" else "gemini")
        marker.write_bytes(b"PATH discovery fixture, never executed")
        marker.chmod(0o700)
        keep = {"SYSTEMROOT", "WINDIR", "SYSTEMDRIVE", "TEMP", "TMP", "APPDATA",
                "LOCALAPPDATA", "XDG_CONFIG_HOME", "XDG_DATA_HOME"}
        self.env = {k: v for k, v in fixture_env(base).items() if k.upper() in keep}
        self.env.update(
            HOME=str(self.home), USERPROFILE=str(self.home), GEMINI_CLI_HOME=str(self.home),
            TEMP=str(scratch), TMP=str(scratch), TMPDIR=str(scratch),
            GEMINI_CLI_SYSTEM_DEFAULTS_PATH=str(base / "no-defaults.json"),
            GEMINI_CLI_SYSTEM_SETTINGS_PATH=str(base / "no-system.json"),
            PATH=str(launcher) + os.pathsep + os.defpath,
            HTTP_PROXY="http://127.0.0.1:1", HTTPS_PROXY="http://127.0.0.1:1",
            NO_PROXY="127.0.0.1,localhost", GEMINI_CLI_TRUST_WORKSPACE="true",
            NO_COLOR="1", TERM="dumb", CI="true",
        )
        self.gemini_js = gemini_js
        self.node = node

    def run(self, *args, code=0, binary=None):
        run = subprocess.run([binary or self.binary, *args], cwd=self.root, env=self.env,
                             capture_output=True, encoding="utf-8", timeout=35)
        assert run.returncode == code, (args, run.returncode, run.stdout, run.stderr)
        assert "fixture-only-other-server" not in run.stdout + run.stderr
        return run.stdout + run.stderr

    def gemini(self, *args, overrides=None):
        assert self.gemini_js and self.node
        env = {**self.env, "PATH": str(self.node.parent) + os.pathsep + self.env["PATH"]}
        env.update(overrides or {})
        result = subprocess.run([self.node, self.gemini_js, *args], cwd=self.root, env=env,
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                encoding="utf-8", timeout=60, check=True)
        return result.stdout

    def seed(self, text=BASE):
        self.config.parent.mkdir(mode=0o700, exist_ok=True)
        self.config.write_bytes(text)

    def launch(self):
        lines = self.config.read_text(encoding="utf-8").splitlines()
        doc = json.loads("\n".join(line for line in lines if not line.lstrip().startswith("//")))
        return doc["mcpServers"]["contextsqueeze"]


def host_tools(f):
    """The real Gemini client connects via stdio. Only the model API is stubbed."""
    requests = []
    failures = []
    declarations = []

    class Model(BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def do_POST(self):
            try:
                length = int(self.headers["Content-Length"])
                assert 0 < length < 4 * 1024 * 1024
                request = json.loads(self.rfile.read(length))
                if ":countTokens" in self.path:
                    self.reply({"totalTokens": 30})
                elif ":streamGenerateContent" in self.path or ":generateContent" in self.path:
                    self.generate(request)
                else:
                    self.send_error(404)
            except (AssertionError, ValueError, KeyError, TypeError) as error:
                failures.append(str(error))
                self.send_error(400, "Unexpected synthetic model request")

        def generate(self, request):
            declared = {fn["name"] for tool in request.get("tools", [])
                        for fn in tool.get("functionDeclarations", [])}
            declarations.append(sorted(declared))
            # Gemini may probe a model separately from the tool conversation.
            prefix = "mcp_contextsqueeze_"
            names = {name.removeprefix(prefix): name for name in declared if name.startswith(prefix)}
            response = {"text": "Fixture completed."}
            if names:
                assert set(names) == TOOLS, sorted(names)
                results = [part["functionResponse"] for message in request["contents"]
                           for part in message.get("parts", []) if "functionResponse" in part
                           and part["functionResponse"]["name"] in names.values()]
                step = len(results)
                assert 0 <= step <= 2
                if step >= 1:
                    assert "ready" in json.dumps(results[0]["response"]), results
                if step >= 2:
                    assert "evidence.txt" in json.dumps(results[1]["response"]), results
                if step < 2:
                    name = names["project" if step == 0 else "search"]
                    response = {"functionCall": {"name": name,
                                "args": {} if step == 0 else {"query": QUERY}}}
                requests.append(step)
            self.reply({"candidates": [{"index": 0, "content": {"role": "model", "parts": [response]},
                                         "finishReason": "STOP"}],
                        "usageMetadata": {"promptTokenCount": 30, "candidatesTokenCount": 5,
                                          "totalTokenCount": 35}})

        def reply(self, payload):
            serialized = json.dumps(payload)
            stream = ":streamGenerateContent" in self.path
            data = (f"data: {serialized}\n\n" if stream else serialized).encode()
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream" if stream else "application/json")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

    with ThreadingHTTPServer(("127.0.0.1", 0), Model) as server:
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            output = f.gemini("--model", "gemini-2.5-flash",
                              "--allowed-mcp-server-names", "contextsqueeze",
                              "--allowed-tools", "mcp_contextsqueeze_project,mcp_contextsqueeze_search",
                              "--prompt", "Run the fixture MCP checks.",
                              overrides={
                                  "GEMINI_API_KEY": "synthetic-loopback-only",
                                  "GOOGLE_GEMINI_BASE_URL": f"http://127.0.0.1:{server.server_port}",
                              })
        except subprocess.CalledProcessError as error:
            raise AssertionError((requests, failures, error.stdout, error.stderr)) from error
        finally:
            server.shutdown()
            thread.join(timeout=3)
    assert requests == [0, 1, 2] and not failures and "Fixture completed" in output, (
        requests, failures, declarations, output,
    )


def exercise(f):
    assert "gemini=available integration=not-configured" in f.run("detect", "gemini")
    assert "user-scope" in f.run("setup", "gemini", "--dry-run")
    assert not f.config.parent.exists()
    original_path = f.env["PATH"]
    f.env["PATH"] = str(f.root / "missing-bin")
    assert "gemini=unavailable" in f.run("detect", "gemini")
    f.run("setup", "gemini", code=1)
    f.env["PATH"] = original_path

    assert "setup applied" in f.run("setup", "gemini")
    assert "restored the preceding" in f.run("restore", "gemini")
    assert not f.config.exists()
    f.seed()
    assert "setup applied" in f.run("setup", "gemini")
    configured = f.config.read_bytes()
    saved = f.backup.read_bytes()
    assert json.loads(saved)["source"].encode() == BASE
    if os.name != "nt":
        assert f.backup.stat().st_mode & 0o077 == 0
    assert b"// Unrelated user settings" in configured
    assert b"123456789012345678901234567890" in configured
    assert b'"other": {"command":"fixture-only-other-server"}' in configured
    assert not (f.root / ".gemini").exists()
    launch = f.launch()
    assert Path(launch["command"]).samefile(f.binary)
    assert launch["args"][:2] == ["mcp", "--root"]
    assert Path(launch["args"][2]).samefile(f.root)

    (f.root / "evidence.txt").write_text(QUERY, encoding="utf-8")
    f.run("index")
    with Client(Path(launch["command"]), Path(launch["args"][2]), f.env) as client:
        client.initialize()
        assert {tool["name"] for tool in client.request("tools/list")["result"]["tools"]} == TOOLS
        assert payload(client.call("project"))["index"] == "ready"
        assert payload(client.call("search", {"query": QUERY}))["paths"] == ["evidence.txt"]
    assert "integration=healthy" in f.run("doctor", "gemini")
    for _ in range(2):
        assert "setup unchanged" in f.run("setup", "gemini")
        assert (f.config.read_bytes(), f.backup.read_bytes()) == (configured, saved)

    if f.gemini_js:
        # Keep unrelated launchers out of the independent real-host fixture.
        f.config.write_text(json.dumps({"mcpServers": {"contextsqueeze": launch},
                                       "security": {"auth": {"selectedType": "gemini-api-key"}},
                                       "telemetry": {"enabled": False}}), encoding="utf-8")
        result = f.gemini("mcp", "list")
        assert any("contextsqueeze:" in line and " - Connected" in line for line in result.splitlines()), result
        print(f"Gemini CLI {f.gemini('--version').strip()} connected to the registered release MCP process")
        host_tools(f)
        print("Gemini CLI discovered all four tools and called project and search through the registration")
        f.config.write_bytes(configured)

    f.config.write_bytes(configured.replace(b'"enabled": false', b'"enabled": true'))
    f.run("restore", "gemini")
    assert b'"enabled": true' in f.config.read_bytes() and b'"contextsqueeze"' not in f.config.read_bytes()
    f.run("setup", "gemini")
    moved = f.root.parent / "relocated binary" / f.binary.name
    moved.parent.mkdir()
    shutil.copy2(f.binary, moved)
    assert "integration=stale-executable" in f.run("doctor", "gemini", binary=moved)
    f.run("setup", "gemini", binary=moved)
    moved.unlink()
    assert "integration=missing-executable" in f.run("doctor", "gemini")
    f.run("setup", "gemini")
    invalid_root = f.root.parent / "disappearing root"
    invalid_root.mkdir()
    f.run("setup", "gemini", "--root", str(invalid_root))
    invalid_root.rmdir()
    assert "integration=invalid-root" in f.run("doctor", "gemini")
    f.run("setup", "gemini")
    current = f.config.read_bytes()
    f.config.write_bytes(current.replace(b'"args":', b'"env":{"INJECTED":"fixture"},"args":'))
    changed = f.config.read_bytes()
    assert "integration=user-owned-or-edited" in f.run("doctor", "gemini")
    f.run("uninstall", "gemini", code=1)
    f.run("restore", "gemini", code=1)
    assert f.config.read_bytes() == changed
    f.config.write_bytes(current)
    assert "removed the managed entry" in f.run("uninstall", "gemini")
    assert "found no managed entry" in f.run("uninstall", "gemini")
    assert b'"enabled": true' in f.config.read_bytes()
    assert b'"other": {"command":"fixture-only-other-server"}' in f.config.read_bytes()
    f.run("restore", "gemini")
    assert f.config.read_bytes() == current

    for bad in (b'{"broken":', b'{"mcpServers":{},"mcpServers":{}}',
                b"x" * (1024 * 1024 + 1),
                b'{"mcp":{"excluded":["contextsqueeze"]}}',
                b'{"mcpServers":{"contextsqueeze":{"command":"user-managed"}}}'):
        f.config.write_bytes(bad)
        f.run("setup", "gemini", code=1)
        assert f.config.read_bytes() == bad
    f.config.write_bytes(BASE)
    f.backup.write_bytes(b"unrecognized backup")
    f.run("setup", "gemini", code=1)
    assert f.config.read_bytes() == BASE and f.backup.read_bytes() == b"unrecognized backup"
    if os.name != "nt":
        outside = f.home / "outside"
        outside.write_bytes(BASE)
        f.config.unlink()
        f.config.symlink_to(outside)
        f.run("setup", "gemini", code=1)
        assert outside.read_bytes() == BASE
        f.config.unlink()
        f.config.symlink_to(f.home / "missing")
        f.run("setup", "gemini", code=1)
        f.config.unlink()
        f.config.write_bytes(BASE)
        f.backup.unlink()
        f.backup.symlink_to(outside)
        f.run("setup", "gemini", code=1)
        assert outside.read_bytes() == BASE


def benchmark(binary):
    from statistics import median
    steps = [("detect", "detect"), ("setup", "setup"), ("repeat", "setup"),
             ("doctor", "doctor"), ("uninstall", "uninstall")]
    samples = {name: [] for name, _ in steps}
    for trial in range(6):
        with tempfile.TemporaryDirectory() as tmp:
            fixture = Fixture(Path(tmp).resolve(), binary)
            fixture.seed()
            for name, command in steps:
                start = time.perf_counter_ns()
                fixture.run(command, "gemini")
                if trial:
                    samples[name].append((time.perf_counter_ns() - start) / 1_000_000)
    print("Median ms over 5 isolated release runs")
    for name, values in samples.items():
        print(f"{name}: {median(values):.2f}")


def main(executable, host=None, node=None):
    binary = Path(executable).resolve(strict=True)
    if host == "--benchmark":
        return benchmark(binary)
    gemini_js = Path(host).resolve(strict=True) if host else None
    launcher = Path(node or shutil.which("node")).resolve(strict=True) if host else None
    with tempfile.TemporaryDirectory() as temp:
        exercise(Fixture(Path(temp).resolve(), binary, gemini_js, launcher))
    print("Gemini adapter release E2E passed: preview, setup, tools, idempotency, diagnostics, conflicts, uninstall and restore")


if __name__ == "__main__":
    main(*sys.argv[1:])
