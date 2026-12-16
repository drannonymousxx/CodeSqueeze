import tempfile
import unittest
from pathlib import Path

from release_package import (
    TARGETS, archive_binary, checked_version, digest, homebrew_formula, lock_digest, names,
    validate_bom, validate_tag, write_archive,
)


class ReleaseTests(unittest.TestCase):
    def test_lock_provenance_is_stable_across_checkout_line_endings(self):
        with tempfile.TemporaryDirectory() as directory:
            lock = Path(directory) / "Cargo.lock"
            lock.write_bytes(b"version = 4\n\n[[package]]\n")
            expected = lock_digest(lock)
            lock.write_bytes(b"version = 4\r\n\r\n[[package]]\r\n")
            self.assertEqual(lock_digest(lock), expected)
            lock.write_bytes(b"version = 5\n\n[[package]]\n")
            self.assertNotEqual(lock_digest(lock), expected)

    def test_tag_and_safe_archive_names(self):
        validate_tag("v0.1.0-rc.1", "0.1.0-rc.1")
        self.assertRaises(ValueError, validate_tag, "v0.2.0", "0.1.0")
        for invalid in ("../0.1.0", "01.1.0", "0.1.0-01", "0.1.0\n", "0.1.0+meta"):
            self.assertRaises(ValueError, checked_version, invalid)

    def test_archives_are_deterministic_and_allowlisted(self):
        for target, (_, binary) in TARGETS.items():
            with self.subTest(target=target), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                name = names("0.1.0", target)[0]
                items = {binary: b"fixture binary", "THIRD-PARTY-NOTICES.txt": b"notices"}
                archive, second = root / name, root / f"repeat-{name}"
                write_archive(archive, items)
                write_archive(second, dict(reversed(list(items.items()))))
                self.assertEqual(digest(archive), digest(second))
                self.assertEqual(archive_binary(archive, target), items[binary])
                with self.assertRaisesRegex(ValueError, "unexpected archive contents"):
                    archive_binary(archive, target, b"license")
                licensed = root / f"licensed-{name}"
                write_archive(licensed, {**items, "LICENSE": b"license"})
                self.assertEqual(archive_binary(licensed, target, b"license"), items[binary])
                with self.assertRaisesRegex(ValueError, "archived LICENSE differs"):
                    archive_binary(licensed, target, b"changed")
                bad = root / f"invalid-{name}"
                write_archive(bad, {**items, "unexpected.txt": b"fixture"})
                self.assertRaises(ValueError, archive_binary, bad, target)

    def test_release_metadata_binds_version_graph_and_archive(self):
        components = [{"name": name, "bom-ref": name} for name in ("git2", "rusqlite", "libsqlite3-sys")]
        bom = {"bomFormat": "CycloneDX", "specVersion": "1.6",
               "metadata": {"component": {"name": "contextsqueeze", "version": "0.1.0", "bom-ref": "cli"}},
               "components": components,
               "dependencies": [{"ref": name, "dependsOn": []}
                                for name in ("cli", "git2", "rusqlite", "libsqlite3-sys")]}
        validate_bom(bom, "0.1.0")
        self.assertRaises(ValueError, validate_bom, bom, "0.2.0")
        with self.assertRaisesRegex(ValueError, "SBOM application license differs"):
            validate_bom(bom, "0.1.0", "Apache-2.0")
        bom["metadata"]["component"]["licenses"] = [{"expression": "Apache-2.0"}]
        validate_bom(bom, "0.1.0", "Apache-2.0")
        with self.assertRaisesRegex(ValueError, "SBOM application license differs"):
            validate_bom(bom, "0.1.0", "MIT")
        bom["dependencies"][0]["dependsOn"] = ["missing"]
        self.assertRaises(ValueError, validate_bom, bom, "0.1.0")
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            filename = names("0.1.0", "aarch64-apple-darwin")[0]
            archive = root / filename
            archive.write_bytes(b"installer fixture")
            formula = homebrew_formula(root, "0.1.0").decode()
            self.assertIn(filename, formula)
            self.assertIn(digest(archive), formula)
            self.assertIn("depends_on arch: :arm64", formula)
            self.assertIn('pkgshare.install "LICENSE" if File.exist?("LICENSE")', formula)
            licensed = homebrew_formula(root, "0.1.0", "Apache-2.0").decode()
            self.assertIn('license "Apache-2.0"', licensed)
            self.assertIn('    pkgshare.install "LICENSE"\n', licensed)
            archive.write_bytes(b"another installer fixture")
            self.assertNotEqual(formula.encode(), homebrew_formula(root, "0.1.0"))


if __name__ == "__main__":
    unittest.main()
