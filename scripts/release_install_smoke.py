"""Install a verified release asset outside the checkout with a system-only PATH."""
import argparse
import os
from pathlib import Path
import statistics
import subprocess
import tempfile
import time

from mcp_smoke import Client, TOOLS, cli, exercise as mcp_regression, only_index, payload
from release_package import TARGETS, digest, names, verify_payload
from session_smoke import SOURCE, SOURCE_PATH, config_path, handoff, reference, setup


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
        assert binary.is_file()
        config = config_path(home, env)
        config.parent.mkdir(parents=True)
        config.write_text("schema_version=1\n", encoding="utf-8")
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
            assert cli(binary, root, env, "uninstall", host)
        regression = home / "MCP regression fixture"
        regression.mkdir()
        mcp_regression(binary, regression)
        binary.unlink()
        assert db.is_file() and config.read_text() == "schema_version=1\n"
        install(folder, archive, sha, pin, env)
        assert cli(binary, root, env, "search", "compute_delivery")
        binary.unlink()
        assert not list(pin.iterdir())
    print(f"{target}: verified archive, isolated installation, MCP and adapters, rollback, replacement and reinstall")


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
