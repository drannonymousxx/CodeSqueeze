import tempfile
import unittest
from pathlib import Path

from release_package import TARGETS, archive_binary, checked_version, digest, names, validate_tag, write_archive


class ReleaseTests(unittest.TestCase):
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
                self.assertRaises(ValueError, archive_binary, archive, target, require_license=True)
                bad = root / f"invalid-{name}"
                write_archive(bad, {**items, "unexpected.txt": b"fixture"})
                self.assertRaises(ValueError, archive_binary, bad, target)


if __name__ == "__main__":
    unittest.main()
