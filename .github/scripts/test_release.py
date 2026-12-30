"""Offline checks for version gating and the per-target release manifest."""
import hashlib
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
from zipfile import ZipFile

import release


class ReleaseTests(unittest.TestCase):
    def test_repository_versions(self):
        release.version(Path(__file__).resolve().parents[2])

    def test_publication_gate(self):
        for responses, expected in [
            ([["current"], [], ["refs/tags/v0.1.01"]], True),
            ([["newer"]], False),
            ([["current"], ["v0.1.0\tfalse"]], False),
        ]:
            with self.subTest(responses=responses), patch.object(release, "api", side_effect=responses):
                self.assertEqual(release.should_publish("v0.1.0", "current"), expected)

    def test_draft_or_preexisting_tag_is_not_overwritten(self):
        for responses in [
            [["current"], ["v0.1.0\ttrue"]],
            [["current"], [], ["refs/tags/v0.1.0"]],
        ]:
            with patch.object(release, "api", side_effect=responses), self.assertRaises(RuntimeError):
                release.should_publish("v0.1.0", "current")

    def test_packages_are_separated_and_hashed(self):
        with tempfile.TemporaryDirectory() as tmp:
            source, output = Path(tmp) / "artifacts", Path(tmp) / "release"
            for target, patterns in release.PACKAGES.items():
                folder = source / f"hw-share-{target}" / "nested"
                folder.mkdir(parents=True)
                for pattern in patterns:
                    path = folder / pattern.replace("*", "HW Share")
                    if path.suffix in {".ipa", ".apk", ".zip"}:
                        with ZipFile(path, "w") as archive:
                            archive.writestr("target", target)
                    else:
                        path.write_bytes(target.encode())
            release.stage(source, output, "0.1.0")
            rows = (output / "SHA256SUMS.txt").read_text().splitlines()
            self.assertEqual(len(rows), 16)
            self.assertEqual(len(list(output.iterdir())), 17)
            for row in rows:
                digest, name = row.split("  ")
                self.assertEqual(digest, hashlib.sha256((output / name).read_bytes()).hexdigest())
            for arch, target in [("x64", "x86_64"), ("arm64", "aarch64")]:
                win = output / f"hw-share-0.1.0-windows-{arch}-setup.exe"
                self.assertEqual(win.read_bytes(), f"{target}-pc-windows-msvc".encode())
                with ZipFile(output / f"hw-share-0.1.0-windows-{arch}-portable.zip") as portable:
                    self.assertEqual(portable.read("target"), f"{target}-pc-windows-msvc".encode())
                with ZipFile(output / f"hw-share-0.1.0-macos-{arch}.zip") as mac:
                    self.assertEqual(mac.read("target"), f"{target}-apple-darwin".encode())
                for ext in ("deb", "AppImage"):
                    linux = output / f"hw-share-0.1.0-linux-{arch}.{ext}"
                    self.assertEqual(linux.read_bytes(), f"{target}-unknown-linux-gnu".encode())

            for arch, target in [("arm64", "aarch64"), ("x86", "i686"), ("x86_64", "x86_64")]:
                with ZipFile(output / f"hw-share-0.1.0-android-{arch}-unsigned.apk") as apk:
                    self.assertEqual(apk.read("target"), f"{target}-linux-android".encode())

    def test_missing_empty_or_ambiguous_package_stops_release(self):
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp) / "hw-share-x86_64-pc-windows-msvc"
            source.mkdir()
            for case in ("missing", "empty", "duplicate"):
                if case == "empty":
                    (source / "a-setup.exe").touch()
                if case == "duplicate":
                    for name in ("a", "b"):
                        (source / f"{name}-setup.exe").write_bytes(b"package")
                with self.subTest(case=case), self.assertRaisesRegex(ValueError, "setup.exe"):
                    release.stage(Path(tmp), Path(tmp) / case, "0.1.0")


if __name__ == "__main__":
    unittest.main()
