"""Application version checks use disposable copies of the repository manifests."""
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import app_version as version

ROOT = Path(__file__).resolve().parents[2]


class VersionTests(unittest.TestCase):
    def test_repository_versions(self):
        files = version.read_files(ROOT)
        version.validate(files)
        for key, invalid in [("versionName", "stale"), ("versionCode", 0), ("versionCode", True), ("bundleName", "wrong")]:
            oh = json.loads(files[version.OH_APP])
            oh["app"][key] = invalid
            with self.subTest(key=key), self.assertRaises(ValueError):
                version.validate({**files, version.OH_APP: json.dumps(oh)})

    def test_bump_changes_only_application_versions_and_increments_code(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            original = version.read_files(ROOT)
            app = version.validate(original)
            for name, text in original.items():
                (root / name).parent.mkdir(exist_ok=True, parents=True)
                (root / name).write_bytes(text.encode("utf-8"))
            old = app["versionName"]
            for invalid in [old, "0.0.0", "1.0.0-beta", "01.2.3"]:
                with self.assertRaises(ValueError):
                    version.bump(root, invalid)
            self.assertEqual(original, version.read_files(root))
            new = f"{version.semver(old)[0] + 1}.0.0"
            updated = version.bump(root, new)
            files = version.read_files(root)
            self.assertEqual(version.validate(files), updated)
            self.assertEqual(updated["versionName"], new)
            self.assertEqual(updated["versionCode"], app["versionCode"] + 1)
            for name, text in files.items():
                self.assertEqual(text.count(f'"{old}"'), original[name].count(f'"{old}"') - 1)

    def test_previous_build_number_cannot_be_reused_or_decreased(self):
        previous = b'{"app":{"versionCode":101}}'
        for code in (100, 101, 102):
            with patch.object(version.subprocess, "check_output", side_effect=[b"manifest", previous]):
                if code > 101:
                    version.check_previous({"versionCode": code}, "v0.1.1")
                else:
                    with self.assertRaisesRegex(ValueError, "versionCode"):
                        version.check_previous({"versionCode": code}, "v0.1.1")
        with patch.object(version.subprocess, "check_output", return_value=b""):
            version.check_previous({"versionCode": 1}, "v0.1.0")
