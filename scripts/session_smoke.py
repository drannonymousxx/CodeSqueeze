"""Exercise one handoff across all three generated host registrations."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib

from mcp_smoke import Client, cli, fixture_env, only_index, payload

SOURCE_PATH = "λ delivery.rs"
SOURCE = "fn compute_delivery() -> u32 { 12 }"
QUERY = "compute_delivery"
NOTE = "Check how delivery fees are calculated."
FIELDS = ("path", "start_byte", "end_byte", "source_hash")


def reference(client):
    result = payload(client.call("context", {"query": QUERY, "budget": 512}))
    evidence = next(item for item in result["evidence"] if item["path"] == SOURCE_PATH)
    assert evidence["text"] == SOURCE
    return {name: evidence[name] for name in FIELDS}


def config_path(base, env):
    if os.name == "nt":
        directory = Path(env["APPDATA"])
    elif sys.platform == "darwin":
        directory = base / "Library" / "Application Support"
    else:
        directory = Path(env["XDG_CONFIG_HOME"])
    return directory / "contextsqueeze" / "config.toml"


def handoff(client, name):
    return payload(client.call("session_resume", {"id": name}))["handoff"]


def error(client, tool, arguments):
    result = client.call(tool, arguments)["result"]
    assert result["isError"], result
    return result["content"][0]["text"]


def setup(binary, root, base, env):
    launchers = base / "fixture launchers"
    launchers.mkdir()
    windows_names = ("codex.exe", "claude.exe", "gemini.cmd")
    for name in windows_names if os.name == "nt" else ("codex", "claude", "gemini"):
        marker = launchers / name
        marker.write_text("Detection fixture. Never executed.", encoding="utf-8")
        marker.chmod(0o700)
    env.update(
        PATH=str(launchers) + os.pathsep + os.defpath,
        CODEX_HOME=str(base / "Codex profile"),
        CLAUDE_CONFIG_DIR=str(base / "Claude profile"),
        GEMINI_CLI_HOME=str(base / "Gemini profile"),
        USERPROFILE=str(base),
    )
    Path(env["GEMINI_CLI_HOME"]).mkdir()
    codex_path = Path(env["CODEX_HOME"]) / "config.toml"
    claude_path = Path(env["CLAUDE_CONFIG_DIR"]) / ".claude.json"
    gemini_path = Path(env["GEMINI_CLI_HOME"]) / ".gemini/settings.json"
    for host, config in (("codex", codex_path), ("claude", claude_path), ("gemini", gemini_path)):
        assert f"{host}=available" in cli(binary, root, env, "detect", host)
        assert "setup will back up" in cli(binary, root, env, "setup", host, "--dry-run")
        assert not config.exists()
        assert "setup applied" in cli(binary, root, env, "setup", host)
    codex = tomllib.loads(codex_path.read_text(encoding="utf-8"))
    claude = json.loads(claude_path.read_bytes())
    gemini = json.loads(gemini_path.read_bytes())
    return {
        "codex": codex["mcp_servers"]["contextsqueeze"],
        "claude": next(iter(claude["projects"].values()))["mcpServers"]["contextsqueeze"],
        "gemini": gemini["mcpServers"]["contextsqueeze"],
    }


def connected(registrations, host, env, expected_root):
    entry = registrations[host]
    assert entry["args"][:2] == ["mcp", "--root"] and len(entry["args"]) == 3
    root = Path(entry["args"][2])
    assert root.samefile(expected_root)
    return Client(Path(entry["command"]), root, env)


def exercise(binary, base):
    root = base / "checkout 漢"
    root.mkdir()
    source = root / SOURCE_PATH
    source.write_bytes(SOURCE.encode())
    env = fixture_env(base)
    settings = config_path(base, env)
    settings.parent.mkdir(parents=True)
    settings.write_text("schema_version=1\nsession_max_age_days=1\nsession_max_entries=2\n")
    registrations = setup(binary, root, base, env)
    assert not list(base.rglob("*.sqlite")), "setup probes must remain read-only"
    with connected(registrations, "codex", env, root) as writer:
        writer.initialize("codex-fixture")
        assert handoff(writer, "delivery") is None
        assert not list(base.rglob("*.sqlite")), "resume must remain read-only"
        ref = reference(writer)
        data = {"id": "delivery", "note": NOTE, "references": [ref]}
        for bad in [
            {**data, "id": "../../escape"},
            {**data, "note": "é" * 1025},
            {**data, "references": [ref] * 5},
            {**data, "references": [{**ref, "path": "../private"}]},
            {**data, "references": [{**ref, "end_byte": 999999}]},
            {**data, "references": [{**ref, "source_hash": "0" * 64}]},
            {**data, "references": [{**ref, "text": "untrusted input"}]},
        ]:
            error(writer, "session_save", bad)
        first = payload(writer.call("session_save", data))["revision"]
        assert len(first) == 32
        assert "revision changed" in error(writer, "session_save", data)

    other = base / "another checkout"
    other.mkdir()
    (other / SOURCE_PATH).write_bytes(SOURCE.encode())
    with Client(binary, other, env) as outsider:
        outsider.initialize()
        assert handoff(outsider, "delivery") is None

    with connected(registrations, "claude", env, root) as reader:
        reader.initialize("claude-fixture")
        current = handoff(reader, "delivery")
        assert current["revision"] == first and current["unverified_note"] == NOTE
        assert current["sources"] == [{**ref, "text": SOURCE, "state": "verified"}]
        second = payload(reader.call("session_save", {**data, "revision": first}))["revision"]
        assert first != second
        source.write_bytes(SOURCE.replace("12", "24").encode())
        changed = handoff(reader, "delivery")
        assert changed["sources"] == [{**ref, "state": "changed"}]
        assert error(reader, "session_save", {**data, "revision": second})
        source.write_bytes(SOURCE.encode())
        (root / ".contextsqueezeignore").write_text(SOURCE_PATH + "\n", encoding="utf-8")
        assert handoff(reader, "delivery")["sources"] == [{**ref, "state": "unavailable"}]
        (root / ".contextsqueezeignore").unlink()

    with connected(registrations, "gemini", env, root) as reader:
        reader.initialize("gemini-fixture")
        assert handoff(reader, "delivery")["sources"][0]["state"] == "verified"
        source.unlink()
        if os.name != "nt":
            outside = base / "outside.rs"
            outside.write_bytes(SOURCE.encode())
            source.symlink_to(outside)
        assert handoff(reader, "delivery")["sources"] == [{**ref, "state": "unavailable"}]
        source.unlink(missing_ok=True)
        source.write_bytes(SOURCE.encode())
        error(reader, "session_forget", {"id": "delivery", "revision": first})
        assert payload(reader.call("session_forget", {"id": "delivery", "revision": second}))["removed"]
        assert handoff(reader, "delivery") is None
        for name in ("one", "two", "three"):
            payload(reader.call("session_save", {**data, "id": name}))
        assert handoff(reader, "one") is None
        assert handoff(reader, "two") and handoff(reader, "three")
        cli(binary, root, env, "gc")
        assert handoff(reader, "two")
        cli(binary, root, env, "clean")
        assert handoff(reader, "two") is None
        assert only_index(base).is_file()

    for command in ("--help", "--version", "version", "paths", "doctor"):
        assert cli(binary, root, env, command)
    for host in registrations:
        process = subprocess.run([binary, "doctor", host], cwd=root, env=env,
                                 capture_output=True, encoding="utf-8", check=True, timeout=25)
        assert "integration=healthy" in process.stdout, process.stdout


if __name__ == "__main__":
    executable = Path(sys.argv[1]).resolve(strict=True)
    with tempfile.TemporaryDirectory() as directory:
        exercise(executable, Path(directory).resolve())
    print("Session release E2E passed: Codex to Claude to Gemini, verified/stale evidence, conflicts, isolation, retention and cleanup")
