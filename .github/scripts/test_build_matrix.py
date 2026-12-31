"""Offline checks for the GitHub matrix and shared package manifest."""
from copy import deepcopy
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

import build_matrix
import release


class MatrixTests(unittest.TestCase):
    def test_workflow_outputs_match_all_release_targets(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "output.txt"
            path.write_text("prior=unchanged\n", encoding="utf-8")
            subprocess.run(
                [sys.executable, "-B", str(Path(build_matrix.__file__).resolve())],
                env={**os.environ, "GITHUB_OUTPUT": str(path)}, cwd=directory, check=True,
            )
            first, *lines = path.read_text(encoding="utf-8").splitlines()
        self.assertEqual(first, "prior=unchanged")
        self.assertEqual(len(lines), 3)
        matrices = {name: json.loads(data)["include"] for name, data in (line.split("=", 1) for line in lines)}
        self.assertEqual({k: len(v) for k, v in matrices.items()}, {"desktop": 6, "mobile": 4, "openharmony": 5})
        targets = [row["target"] for rows in matrices.values() for row in rows]
        self.assertCountEqual(targets, list(release.PACKAGES))
        self.assertEqual(release.PACKAGES["aarch64-linux-android"], {"*.apk": "android-arm64.apk"})
        self.assertEqual(release.PACKAGES["i686-linux-android"], {"*.apk": "android-x86.apk"})
        self.assertEqual(release.PACKAGES["x86_64-linux-android"], {"*.apk": "android-x86_64.apk"})
        self.assertEqual(release.PACKAGES["aarch64-apple-ios"], {"*.ipa": "ios-arm64-unsigned.ipa"})
        self.assertEqual({row["abi"] for row in matrices["mobile"] if "abi" in row}, {"arm64-v8a", "x86", "x86_64"})
        self.assertEqual([row["abi"] for row in matrices["openharmony"] if row["nightly"]], ["riscv64", "loongarch64"])
        self.assertEqual([row["platform"] for row in matrices["mobile"]].count("android"), 3)
        self.assertEqual([row["target"] for row in matrices["mobile"] if row["platform"] == "ios"], ["aarch64-apple-ios"])
        for row in matrices["openharmony"]:
            self.assertEqual(set(row), {"target", "runner", "abi", "nightly"})
            self.assertEqual(row["runner"], "ubuntu-24.04")

    def test_android_architectures_cannot_be_swapped_even_when_unique(self):
        for field in ("abi", "packages"):
            with self.subTest(field=field):
                targets = deepcopy(release.BUILDS)
                rows = {row["target"]: row for row in targets["mobile"]}
                arm, x86 = rows["aarch64-linux-android"], rows["i686-linux-android"]
                arm[field], x86[field] = x86[field], arm[field]
                with self.assertRaises(ValueError):
                    build_matrix.validate(targets)

    def test_invalid_tokens_paths_and_collisions_are_rejected(self):
        for group, fields in [
            ("desktop", {"target": "bad\nrunner=self-hosted"}),
            ("desktop", {"runner": "self-hosted"}),
            ("desktop", {"target": "aarch64-apple-ios"}),
            ("desktop", {"packages": {"../*.zip": "example.zip"}}),
            ("desktop", {"packages": {"*.zip": "../../other.zip"}}),
            ("desktop", {"packages": {"*.zip": "windows-arm64-portable.zip"}}),
            ("mobile", {"abi": "x86"}),
            ("mobile", {"runner": "macos-15"}),
            ("mobile", {"packages": {"*.ipa": "android.ipa"}}),
            ("mobile", {"packages": {"*.apk": "android-arm64-unsigned.apk"}}),
            ("mobile", {"packages": {"*-signed.apk": "android-arm64.apk"}}),
            ("openharmony", {"nightly": "nightly"}),
            ("openharmony", {"abi": "../file"}),
            ("openharmony", {"bits": 16}),
            ("openharmony", {"machine": 0}),
            ("openharmony", {"machine": 40.5}),
            ("openharmony", {"target": "armv7-unknown-linux-gnu"}),
            ("openharmony", {"triple": "../outside"}),
            ("openharmony", {"packages": {"*.zip": "wrong.zip"}}),
        ]:
            with self.subTest(group=group, fields=fields):
                targets = deepcopy(release.BUILDS)
                targets[group][0].update(fields)
                with self.assertRaises(ValueError):
                    build_matrix.validate(targets)


if __name__ == "__main__":
    unittest.main()
