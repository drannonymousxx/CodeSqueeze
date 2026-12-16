"""Build and verify the release files. Requires Python only on build machines."""
import argparse
import gzip
import hashlib
import io
import json
import os
import re
import subprocess
import sys
import tarfile
import tomllib
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TARGETS = {
    "x86_64-pc-windows-msvc": ("zip", "contextsqueeze.exe"),
    "x86_64-unknown-linux-gnu": ("tar.gz", "contextsqueeze"),
    "aarch64-apple-darwin": ("tar.gz", "contextsqueeze"),
}
INSTALLERS = ("install.ps1", "install.sh")
FORMULA = "contextsqueeze.rb"
NUMBER = r"(?:0|[1-9][0-9]*)"
SEMVER = re.compile(rf"{NUMBER}\.{NUMBER}\.{NUMBER}(?:-[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?")
COMMIT = re.compile(r"[0-9a-f]{40}")


def checked_version(value):
    if len(value) > 80 or not SEMVER.fullmatch(value):
        raise ValueError("expected a SemVer release or prerelease without build metadata")
    prerelease = value.partition("-")[2]
    if any(part.isdigit() and len(part) > 1 and part.startswith("0") for part in prerelease.split(".")):
        raise ValueError("numeric prerelease identifiers cannot have leading zeros")
    return value


def workspace_package():
    with (ROOT / "Cargo.toml").open("rb") as source:
        return tomllib.load(source)["workspace"]["package"]


def workspace_version():
    return checked_version(workspace_package()["version"])


def validate_tag(tag, version):
    if tag != f"v{checked_version(version)}":
        raise ValueError("tag must match the Cargo workspace version with a v prefix")


def names(version, target):
    archive, _ = TARGETS[target]
    stem = f"contextsqueeze-{checked_version(version)}-{target}"
    return (f"{stem}.{archive}", f"{stem}.cdx.json", f"{stem}.intoto.json")


def dump(path, document):
    path.write_bytes((json.dumps(document, indent=2, sort_keys=True) + "\n").encode())


def checksum(value):
    return hashlib.sha256(value).hexdigest()


def digest(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def lock_digest(path):
    return checksum(path.read_bytes().replace(b"\r\n", b"\n"))


def cargo_metadata(target):
    return json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target],
        cwd=ROOT, timeout=180,
    ))


def bill_of_materials(metadata, version):
    packages = {p["id"]: p for p in metadata["packages"]}
    nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}
    root, = (p["id"] for p in packages.values()
             if p["name"] == "cs-cli" and p["id"] in metadata["workspace_members"])
    if packages[root]["version"] != version:
        raise ValueError("CLI package version does not match the release")
    seen = set()
    pending = [root]
    dependencies = []

    def ref(key):
        p = packages[key]
        return f"pkg:cargo/{p['name']}@{p['version']}"

    while pending:
        key = pending.pop()
        if key in seen:
            continue
        seen.add(key)
        direct = {dep["pkg"] for dep in nodes[key]["deps"]
                  if any(kind["kind"] != "dev" for kind in dep["dep_kinds"])}
        dependencies.append({"ref": ref(key), "dependsOn": sorted(map(ref, direct))})
        pending.extend(direct - seen)

    def component(key):
        p = packages[key]
        row = {"type": "application" if key == root else "library",
               "name": "contextsqueeze" if key == root else p["name"],
               "version": p["version"], "bom-ref": ref(key), "purl": ref(key)}
        if p.get("license"):
            row["licenses"] = [{"expression": p["license"].replace("/", " OR ")}]
        return row

    result = {"bomFormat": "CycloneDX", "specVersion": "1.6", "version": 1,
              "metadata": {"component": component(root)},
              "components": [component(key) for key in sorted(seen - {root}, key=ref)],
              "dependencies": sorted(dependencies, key=lambda row: row["ref"])}
    return result, [packages[key] for key in seen if packages[key].get("source")]


def notices(packages):
    chunks = ["Third-party package notices\n"]
    for package in sorted(packages, key=lambda p: (p["name"], p["version"])):
        directory = Path(package["manifest_path"]).parent
        paths = {p for p in directory.iterdir()
                 if p.is_file() and p.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT"))}
        if package.get("license_file"):
            path = (directory / package["license_file"]).resolve()
            if path.is_relative_to(directory.resolve()) and path.is_file():
                paths.add(path)
        chunks.append(f"\n=== {package['name']} {package['version']} | {package.get('license') or 'see license files'} ===\n")
        for path in sorted(paths):
            if path.stat().st_size > 256 * 1024:
                raise ValueError(f"oversized notice for {package['name']}")
            chunks.append(f"\n--- {path.name} ---\n{path.read_text(encoding='utf-8', errors='replace')}\n")
    return "".join(chunks).encode()


def write_archive(path, entries):
    if path.suffix == ".zip":
        with zipfile.ZipFile(path, "x", compression=zipfile.ZIP_DEFLATED) as archive:
            for name, body in sorted(entries.items()):
                info = zipfile.ZipInfo(name)
                info.create_system = 3
                info.external_attr = (0o100755 if name.endswith(".exe") else 0o100644) << 16
                archive.writestr(info, body, compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)
    else:
        with path.open("xb") as raw, gzip.GzipFile(fileobj=raw, filename="", mode="wb", mtime=0) as gz:
            with tarfile.open(fileobj=gz, mode="w", format=tarfile.USTAR_FORMAT) as archive:
                for name, body in sorted(entries.items()):
                    info = tarfile.TarInfo(name)
                    info.size = len(body)
                    info.mode = 0o755 if name == "contextsqueeze" else 0o644
                    archive.addfile(info, io.BytesIO(body))


def archive_binary(path, target, license_text=None):
    _, binary = TARGETS[target]
    required = {binary, "THIRD-PARTY-NOTICES.txt"}
    if license_text is not None:
        required.add("LICENSE")
    if path.suffix == ".zip":
        with zipfile.ZipFile(path) as archive:
            entries = archive.infolist()
            entries_ok = all((e.external_attr >> 16) & 0o170000 == 0o100000
                             and 0 < e.file_size < 64 * 1024 * 1024 for e in entries)
            validate_entries([e.filename for e in entries], required, entries_ok)
            if license_text is not None and (
                archive.getinfo("LICENSE").file_size != len(license_text)
                or archive.read("LICENSE") != license_text
            ):
                raise ValueError("archived LICENSE differs from the project LICENSE")
            return archive.read(binary)
    with tarfile.open(path, "r:gz") as archive:
        entries = archive.getmembers()
        entries_ok = all(e.isfile() and 0 < e.size < 64 * 1024 * 1024 for e in entries)
        validate_entries([e.name for e in entries], required, entries_ok)
        if archive.getmember(binary).mode != 0o755:
            raise ValueError("missing executable permission")
        if license_text is not None:
            with archive.extractfile("LICENSE") as source:
                if source.read(len(license_text) + 1) != license_text:
                    raise ValueError("archived LICENSE differs from the project LICENSE")
        with archive.extractfile(binary) as source:
            return source.read()


def validate_entries(actual, required, entries_ok):
    entries = set(actual)
    if not entries_ok or len(entries) != len(actual) or not required <= entries <= required | {"LICENSE"}:
        raise ValueError("unexpected archive contents")


def provenance(archive, binary, target, version, commit):
    repository = os.getenv("GITHUB_REPOSITORY")
    run = os.getenv("GITHUB_RUN_ID")
    workflow = os.getenv("GITHUB_WORKFLOW_REF")
    materials = [{"name": "source", "digest": {"gitCommit": commit}},
                 {"name": "Cargo.lock", "digest": {"sha256": lock_digest(ROOT / "Cargo.lock")}}]
    if repository:
        materials[0]["uri"] = f"https://github.com/{repository}"
    details = {"builder": {"id": f"https://github.com/{workflow}" if workflow else "local"}}
    if repository and run:
        details["metadata"] = {"invocationId": f"https://github.com/{repository}/actions/runs/{run}"}
    return {"_type": "https://in-toto.io/Statement/v1",
            "subject": [{"name": archive.name, "digest": {"sha256": digest(archive)}}],
            "predicateType": "https://slsa.dev/provenance/v1",
            "predicate": {"buildDefinition": {
                "buildType": "https://github.com/drannonymousxx/CodeSqueeze/.github/workflows/release.yml",
                "externalParameters": {"target": target, "version": version},
                "internalParameters": {"rustc": subprocess.check_output(["rustc", "--version"], text=True).strip()},
                "resolvedDependencies": materials},
                "runDetails": {**details, "byproducts": [{
                    "name": TARGETS[target][1], "digest": {"sha256": checksum(binary)}}]}}}


def build(args):
    if not COMMIT.fullmatch(args.commit):
        raise ValueError("expected a full source commit SHA")
    version = workspace_version()
    archive_name, sbom_name, provenance_name = names(version, args.target)
    _, binary_name = TARGETS[args.target]
    output = subprocess.check_output([str(args.binary.resolve(strict=True)), "--version"],
                                     text=True, timeout=15).strip()
    if output != f"contextsqueeze {version}":
        raise ValueError("built executable version does not match the release")
    bom, packages = bill_of_materials(cargo_metadata(args.target), version)
    entries = {
        binary_name: args.binary.read_bytes(),
        "THIRD-PARTY-NOTICES.txt": notices(packages),
        "LICENSE": (ROOT / "LICENSE").read_bytes(),
    }
    args.output.mkdir()
    archive = args.output / archive_name
    write_archive(archive, entries)
    dump(args.output / sbom_name, bom)
    dump(args.output / provenance_name, provenance(archive, entries[binary_name], args.target, version, args.commit))
    verify_payload(args.output, version, args.target, args.commit, require_license=True)
    print(f"{args.target}: {len(entries[binary_name])} binary bytes, {archive.stat().st_size} archive bytes")


def validate_bom(bom, version, license_id=None):
    root = bom["metadata"]["component"]
    components = bom["components"]
    refs = {p["bom-ref"] for p in [root, *components]}
    edges = bom["dependencies"]
    if (bom["bomFormat"] != "CycloneDX" or bom["specVersion"] != "1.6"
            or root["name"] != "contextsqueeze" or root["version"] != version
            or not components or len(refs) != len(components) + 1
            or {e["ref"] for e in edges} != refs or len(edges) != len(refs)
            or any(set(e["dependsOn"]) - refs for e in edges)
            or not {"rusqlite", "git2", "libsqlite3-sys"}.issubset({p["name"] for p in components})
            or "cs-benchmark" in {p["name"] for p in components}):
        raise ValueError("SBOM does not describe the locked CLI dependency graph")
    if license_id is not None and root.get("licenses") != [{"expression": license_id}]:
        raise ValueError("SBOM application license differs from the Cargo workspace license")


def verify_payload(folder, version, target, commit, require_license=False):
    archive_name, sbom_name, provenance_name = names(version, target)
    archive = folder / archive_name
    bom = json.loads((folder / sbom_name).read_bytes())
    # Historical candidates did not declare a project license.
    licensed = require_license or "licenses" in bom["metadata"]["component"]
    license_id = workspace_package()["license"] if licensed else None
    validate_bom(bom, version, license_id)
    binary = archive_binary(archive, target, (ROOT / "LICENSE").read_bytes() if licensed else None)
    doc = json.loads((folder / provenance_name).read_bytes())
    definition = doc["predicate"]["buildDefinition"]
    details = doc["predicate"]["runDetails"]
    if definition["resolvedDependencies"][1]["digest"] != {"sha256": lock_digest(ROOT / "Cargo.lock")}:
        raise ValueError(f"provenance lockfile digest differs for {target}")
    if (doc["_type"] != "https://in-toto.io/Statement/v1"
            or doc["predicateType"] != "https://slsa.dev/provenance/v1"
            or doc["subject"] != [{"name": archive_name, "digest": {"sha256": digest(archive)}}]
            or definition["externalParameters"] != {"target": target, "version": version}
            or definition["resolvedDependencies"][0]["digest"] != {"gitCommit": commit}
            or details["byproducts"] != [{"name": TARGETS[target][1], "digest": {"sha256": checksum(binary)}}]):
        raise ValueError(f"provenance does not bind source and artifact for {target}")
    return license_id


def homebrew_formula(folder, version, license_id=None):
    archive = names(version, "aarch64-apple-darwin")[0]
    repository = "https://github.com/drannonymousxx/CodeSqueeze"
    license_field = f"\n  license {json.dumps(license_id)}" if license_id is not None else ""
    license_install = "" if license_id is not None else ' if File.exist?("LICENSE")'
    return f'''class Contextsqueeze < Formula
  desc "Local repository context for coding agents"
  homepage "{repository}"
  url "{repository}/releases/download/v{version}/{archive}"
  version "{version}"
  sha256 "{digest(folder / archive)}"{license_field}

  depends_on arch: :arm64
  depends_on macos: :sequoia

  def install
    bin.install "contextsqueeze"
    pkgshare.install "THIRD-PARTY-NOTICES.txt"
    pkgshare.install "LICENSE"{license_install}
  end

  test do
    assert_equal "contextsqueeze {version}", shell_output("#{{bin}}/contextsqueeze --version").strip
  end
end
'''.encode()


def release_manifest(folder, version, commit, write=False, require_license=False):
    expected = sorted((*INSTALLERS, FORMULA, *(name for target in TARGETS for name in names(version, target))))
    path = folder / "SHA256SUMS"
    actual = {p.name for p in folder.iterdir()}
    if actual != set(expected) | (set() if write else {path.name}):
        raise ValueError("release assets are missing or unexpected")
    licenses = {verify_payload(folder, version, target, commit, write or require_license)
                for target in TARGETS}
    if len(licenses) != 1:
        raise ValueError("release targets declare different project licenses")
    license_id, = licenses
    if (folder / FORMULA).read_bytes() != homebrew_formula(folder, version, license_id):
        raise ValueError("Homebrew metadata does not match the archived macOS binary")
    manifest = "".join(f"{digest(folder / name)}  {name}\n" for name in expected).encode()
    if write:
        with path.open("xb") as output:
            output.write(manifest)
    elif path.read_bytes() != manifest:
        raise ValueError("release checksum manifest does not match")
    print(f"Verified {len(expected)} release assets")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    tag = commands.add_parser("tag")
    tag.add_argument("value")
    commands.add_parser("version")
    package = commands.add_parser("build")
    package.add_argument("--target", required=True, choices=TARGETS)
    package.add_argument("--binary", required=True, type=Path)
    package.add_argument("--output", required=True, type=Path)
    package.add_argument("--commit", required=True)
    for name in ("assemble", "verify"):
        command = commands.add_parser(name)
        command.add_argument("directory", type=Path)
        command.add_argument("--commit", required=True)
        command.add_argument("--require-license", action="store_true")
    args = parser.parse_args()
    version = workspace_version()
    if args.command == "tag":
        validate_tag(args.value, version)
    elif args.command == "version":
        print(version)
    elif args.command == "build":
        build(args)
    else:
        if args.command == "assemble":
            for name in INSTALLERS:
                with (args.directory / name).open("xb") as output:
                    output.write((ROOT / "scripts" / name).read_bytes())
            with (args.directory / FORMULA).open("xb") as output:
                output.write(homebrew_formula(args.directory, version, workspace_package()["license"]))
        release_manifest(args.directory, version, args.commit, args.command == "assemble", args.require_license)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, subprocess.SubprocessError, tarfile.TarError, zipfile.BadZipFile) as error:
        sys.exit(f"release packaging failed: {error}")
