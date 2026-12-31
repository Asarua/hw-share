"""Offline checks for version gating and the per-target release manifest."""
import hashlib
import json
from pathlib import Path
import struct
import tempfile
import unittest
from unittest.mock import patch
from zipfile import ZipFile

import app_version
import release

APP = {"bundleName": "com.asarua.hw_share", "versionName": "0.1.0", "versionCode": 100}


# ABI, ELF class, machine and ABI flags expected from each build.
HAPS = {
    "aarch64": ("arm64-v8a", 2, 183, 0),
    "armv7": ("armeabi-v7a", 1, 40, 0x5000200),
    "x86_64": ("x86_64", 2, 62, 0),
    "riscv64": ("riscv64", 2, 243, 5),
    "loongarch64": ("loongarch64", 2, 258, 0x43),
}


def write_hap(path, abi, elf_class, machine, flags, version="0.1.0", code=100, extra=False, notices=True):
    header = bytearray(64)
    header[:6] = b"\x7fELF" + bytes((elf_class, 1))
    struct.pack_into("<HH", header, 16, 3, machine)
    struct.pack_into("<I", header, 36 if elf_class == 1 else 48, flags)
    with ZipFile(path, "w") as archive:
        app = {**APP, "versionName": version, "versionCode": code}
        archive.writestr("ets/modules.abc", "data")
        archive.writestr("resources/rawfile/web/index.html", "data")
        if notices:
            prefix = "resources/rawfile/notices/"
            archive.writestr(prefix + "LICENSE", "data")
            archive.writestr(prefix + "THIRD_PARTY_NOTICES.md", "data")
            for file in (release.ROOT / "LICENSES").rglob("*"):
                if file.is_file():
                    archive.writestr(prefix + file.relative_to(release.ROOT).as_posix(), "data")
        archive.writestr("module.json", json.dumps({"app": app}))
        archive.writestr(f"libs/{abi}/libhwshare.so", header)
        if extra:
            archive.writestr("libs/other/libhwshare.so", header)


class ReleaseTests(unittest.TestCase):
    def test_publication_gate(self):
        for responses, expected in [
            ([["current"], [], ["refs/tags/v0.1.01"]], True),
            ([["newer"]], False),
            ([["current"], ["v0.1.0\tfalse"]], False),
        ]:
            with self.subTest(responses=responses), patch.object(release, "api", side_effect=responses):
                self.assertEqual(release.should_publish("v0.1.0", "current", APP), expected)

    def test_release_checks_previous_published_build_number(self):
        responses = [["current"], ["v0.1.9\tfalse", "v0.1.10\tfalse", "v0.3.0\ttrue", "misc\tfalse"], []]
        with patch.object(release, "api", side_effect=responses), patch.object(app_version, "check_previous") as prior:
            self.assertTrue(release.should_publish("v0.2.0", "current", APP))
            prior.assert_called_once_with(APP, "v0.1.10")

    def test_draft_or_preexisting_tag_is_not_overwritten(self):
        for responses in [
            [["current"], ["v0.1.0\ttrue"]],
            [["current"], [], ["refs/tags/v0.1.0"]],
        ]:
            with patch.object(release, "api", side_effect=responses), self.assertRaises(RuntimeError):
                release.should_publish("v0.1.0", "current", APP)

    def test_packages_are_separated_and_hashed(self):
        with tempfile.TemporaryDirectory() as tmp:
            source, output = Path(tmp) / "artifacts", Path(tmp) / "release"
            for target, patterns in release.PACKAGES.items():
                folder = source / f"hw-share-{target}" / "nested"
                folder.mkdir(parents=True)
                for pattern in patterns:
                    path = folder / pattern.replace("*", "HW Share")
                    if path.suffix == ".hap":
                        write_hap(path, *HAPS[target.split("-")[0]])
                    elif path.suffix in {".ipa", ".apk", ".zip"}:
                        with ZipFile(path, "w") as archive:
                            archive.writestr("target", target)
                    else:
                        path.write_bytes(target.encode())
            release.stage(source, output, APP)
            rows = (output / "SHA256SUMS.txt").read_text().splitlines()
            self.assertEqual(len(rows), 21)
            self.assertEqual(len(list(output.iterdir())), 22)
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

            for abi, *_ in HAPS.values():
                with ZipFile(output / f"hw-share-0.1.0-openharmony-{abi}-unsigned.hap") as hap:
                    self.assertIn(f"libs/{abi}/libhwshare.so", hap.namelist())

    def test_wrong_hap_version_abi_or_native_library_stops_release(self):
        for arch, contents, options in [
            ("armv7", HAPS["aarch64"], {}),
            ("armv7", ("armeabi-v7a", 1, 40, 0x5000400), {}),
            ("aarch64", ("arm64-v8a", 2, 62, 0), {}),
            ("riscv64", ("riscv64", 2, 243, 1), {}),
            ("loongarch64", ("loongarch64", 2, 258, 0x41), {}),
            ("x86_64", HAPS["x86_64"], {"extra": True}),
            ("x86_64", HAPS["x86_64"], {"version": "0.0.9"}),
            ("x86_64", HAPS["x86_64"], {"code": 99}),
            ("x86_64", HAPS["x86_64"], {"notices": False}),
        ]:
            target = f"{arch}-unknown-linux-ohos"
            with self.subTest(arch=arch, contents=contents, options=options), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                folder = root / f"hw-share-{target}"
                folder.mkdir()
                write_hap(folder / "app.hap", *contents, **options)
                with patch.object(release, "PACKAGES", {target: release.PACKAGES[target]}):
                    with self.assertRaises(ValueError):
                        release.stage(root, root / "output", APP)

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
                    release.stage(Path(tmp), Path(tmp) / case, APP)


if __name__ == "__main__":
    unittest.main()
