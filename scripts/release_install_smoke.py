"""Install a verified release asset outside the checkout with a system-only PATH."""
import argparse
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import tempfile
import time

from mcp_smoke import Client, TOOLS, cli, exercise as mcp_regression, only_index, payload
from release_package import TARGETS, digest, names, verify_payload
from session_smoke import SOURCE, SOURCE_PATH, config_path, connected, handoff, reference, setup

DEMO = Path(__file__).resolve().parents[1] / "examples/delivery"
DEMO_QUERY = "quote_delivery_fee"


def profile(home):
    if os.name == "nt":
        system_root = Path(os.environ["SystemRoot"])
        env = {key: os.environ[key] for key in (
            "SystemRoot", "WINDIR", "ComSpec", "PATHEXT", "PROCESSOR_ARCHITECTURE",
            "PROCESSOR_ARCHITEW6432", "SystemDrive",
        ) if key in os.environ}
        env["PATH"] = os.pathsep.join(str(p) for p in (system_root / "System32", system_root))
    else:
        env = {"PATH": "/usr/bin:/bin"}
    return env | {"HOME": str(home), "USERPROFILE": str(home),
                  "APPDATA": str(home / "config"), "LOCALAPPDATA": str(home / "data"),
                  "XDG_CONFIG_HOME": str(home / "config"), "XDG_DATA_HOME": str(home / "data"),
                  "TMP": str(home), "TEMP": str(home), "TMPDIR": str(home)}


def install(folder, archive, sha, pin, env, replace=False, success=True):
    if os.name == "nt":
        powershell = Path(env["SystemRoot"]) / "System32/WindowsPowerShell/v1.0/powershell.exe"
        args = [powershell, "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass",
                "-File", folder / "install.ps1", "-Archive", archive, "-Sha256", sha,
                "-BinDirectory", pin]
        if replace:
            args.append("-Replace")
    else:
        args = ["/bin/sh", folder / "install.sh", archive, sha, pin]
        if replace:
            args.append("--replace")
    result = subprocess.run(args, cwd=pin.parent, env=env, capture_output=True,
                            encoding="utf-8", timeout=90)
    assert (result.returncode == 0) == success, (result.stdout, result.stderr)


def demo_index(binary, root, env):
    for name in ("delivery.py", "receipt.py"):
        shutil.copyfile(DEMO / name, root / name)
    assert cli(binary, root, env, "index")
    assert cli(binary, root, env, "search", DEMO_QUERY).splitlines() == [
        '"delivery.py"', '"receipt.py"',
    ]
    assert DEMO_QUERY in cli(binary, root, env, "inspect", "delivery.py")
    result = cli(binary, root, env, "context", DEMO_QUERY, "--budget", "512")
    assert 'evidence "delivery.py"' in result and "500 + 80 * distance_km" in result


def demo_tool(registrations, host, root, env):
    with connected(registrations, host, env, root) as client:
        client.initialize()
        assert {tool["name"] for tool in client.request("tools/list")["result"]["tools"]} == TOOLS
        result = payload(client.call("context", {"query": DEMO_QUERY, "budget": 512}))
        assert 0 < result["source_bytes"] <= 512
        entry = next(item for item in result["evidence"] if item["path"] == "delivery.py")
        source = (root / entry["path"]).read_bytes()
        assert source[entry["start_byte"]:entry["end_byte"]].decode("utf-8") == entry["text"]
        assert "500 + 80 * distance_km" in entry["text"]


def exercise(folder, target, version, commit, previous=None, scratch=None):
    verify_payload(folder, version, target, commit)
    name = names(version, target)[0]
    archive = folder / name
    sha = digest(archive)
    if (folder / "SHA256SUMS").exists():
        assert f"{sha}  {name}" in (folder / "SHA256SUMS").read_text().splitlines()
    with tempfile.TemporaryDirectory(prefix="contextsqueeze-release-", dir=scratch) as temporary:
        home = Path(temporary).resolve()
        pin = home / "installed tools é"
        root = home / "fixture checkout"
        root.mkdir()
        env = profile(home)
        initial = previous.resolve(strict=True) if previous else archive
        install(folder, initial, digest(initial), pin, env)
        binary = pin / TARGETS[target][1]
        env["PATH"] = str(pin) + os.pathsep + env["PATH"]
        assert Path(shutil.which(binary.name, path=env["PATH"])).samefile(binary)
        for command in ("--version", "paths", "doctor"):
            timings = []
            for _ in range(5):
                start = time.perf_counter()
                assert cli(binary, root, env, command)
                timings.append((time.perf_counter() - start) * 1000)
            print(f"{command}: {statistics.median(timings):.2f} ms median, {max(timings):.2f} ms p95")
        (root / SOURCE_PATH).write_bytes(SOURCE.encode())
        for host in ("codex", "claude", "gemini"):
            assert cli(binary, root, env, "detect", host)
        with Client(binary, root, env) as client:
            client.initialize()
            assert {t["name"] for t in client.request("tools/list")["result"]["tools"]} == TOOLS
            assert payload(client.call("project"))["index"] == "missing"
            original_ref = reference(client)
            assert payload(client.call("search", {"query": "compute_delivery"}))["paths"] == [SOURCE_PATH]
            payload(client.call("session_save", {"id": "upgrade", "note": "fixture", "references": [original_ref]}))
            client.raw(b"{\n")
            assert client.receive()["error"]["code"] == -32700
        demo_index(binary, root, env)
        config = config_path(home, env)
        assert not config.exists()
        config.parent.mkdir(parents=True, exist_ok=True)
        config.write_text("schema_version=1\n", encoding="utf-8")
        installed = digest(binary)
        install(folder, archive, "0" * 64, pin, env, replace=True, success=False)
        assert digest(binary) == installed
        install(folder, archive, sha, pin, env, success=False)
        assert digest(binary) == installed
        if os.name == "nt":
            import _winapi

            # Keep the fixture open without delete sharing, as a running program may do.
            handle = _winapi.CreateFile(str(binary), 0x80000000, 1, 0, 3, 0, 0)
            try:
                install(folder, archive, sha, pin, env, replace=True, success=False)
                assert digest(binary) == installed
            finally:
                _winapi.CloseHandle(handle)
        registrations = setup(binary, root, home, env)
        assert all(Path(entry["command"]).samefile(binary) for entry in registrations.values())
        db = only_index(home)
        install(folder, archive, sha, pin, env, replace=True)
        assert cli(binary, root, env, "--version").strip() == f"contextsqueeze {version}"
        with Client(binary, root, env) as client:
            client.initialize()
            assert handoff(client, "upgrade")["sources"][0]["text"] == SOURCE
        for host in registrations:
            assert "integration=healthy" in cli(binary, root, env, "doctor", host)
            demo_tool(registrations, host, root, env)
            assert "removed the managed entry" in cli(binary, root, env, "uninstall", host)
            assert cli(binary, root, env, "restore", host)
            assert "integration=healthy" in cli(binary, root, env, "doctor", host)
            assert "removed the managed entry" in cli(binary, root, env, "uninstall", host)
        regression = home / "MCP regression fixture"
        regression.mkdir()
        mcp_regression(binary, regression)
        binary.unlink()
        assert db.is_file() and config.read_text() == "schema_version=1\n"
        install(folder, archive, sha, pin, env)
        assert cli(binary, root, env, "search", "compute_delivery")
        binary.unlink()
        assert not list(pin.iterdir())
    print(f"{target}: verified archive, delivery demo, installed MCP and adapters, rollback, replacement and reinstall")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("--target", required=True, choices=TARGETS)
    parser.add_argument("--version", required=True)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--previous", type=Path)
    parser.add_argument("--scratch", type=Path)
    args = parser.parse_args()
    exercise(args.folder.resolve(), args.target, args.version, args.commit, args.previous, args.scratch)
