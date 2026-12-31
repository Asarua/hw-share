"""Offline checks for version gating and the per-target release manifest."""
import hashlib
import io
import json
from pathlib import Path
import struct
import tempfile
import unittest
from unittest.mock import patch
from zipfile import ZipFile, ZipInfo

import app_version
import release

APP = {"bundleName": "com.asarua.hw_share", "versionName": "0.1.0", "versionCode": 100}
NOTICES = release.workspace_notices()


def write_notices(archive, prefix):
    for name, contents in NOTICES.items():
        if not prefix:  # Windows checkout and Compress-Archive path separators.
            contents = contents.replace("\n", "\r\n")
            name = name.replace("/", "\\")
        archive.writestr(prefix + name, contents)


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
            write_notices(archive, "resources/rawfile/notices/")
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
                            if path.suffix == ".apk":
                                write_notices(archive, "assets/")
                            elif target.endswith("-apple-darwin"):
                                prefix = f"{release.PRODUCT}.app/Contents/Resources/"
                                archive.writestr("__MACOSX/" + prefix + "._LICENSE", "metadata")
                                write_notices(archive, prefix)
                            elif target.endswith("-windows-msvc"):
                                write_notices(archive, "")
                    else:
                        path.write_bytes(target.encode())

            def sign_fixture(src, dest, package, version, abi, credentials):
                self.assertEqual((package, version, credentials), ("com.asarua.hw_share", "0.1.0", ("key", "pass")))
                with ZipFile(src) as before, ZipFile(dest, "w") as after:
                    after.writestr("target", before.read("target"))
                    after.writestr("test-signature", abi)

            with patch.object(release.android_signing, "sign_apk", side_effect=sign_fixture) as signer:
                release.stage(source, output, APP, ("key", "pass"))
            self.assertEqual(signer.call_count, 3)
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
                with ZipFile(output / f"hw-share-0.1.0-android-{arch}.apk") as apk:
                    self.assertEqual(apk.read("target"), f"{target}-linux-android".encode())
                    self.assertEqual(apk.read("test-signature"), b"arm64-v8a" if arch == "arm64" else arch.encode())
            with ZipFile(output / "hw-share-0.1.0-ios-arm64-unsigned.ipa") as ipa:
                self.assertEqual(ipa.namelist(), ["target"])

            for abi, *_ in HAPS.values():
                with ZipFile(output / f"hw-share-0.1.0-openharmony-{abi}-unsigned.hap") as hap:
                    self.assertIn(f"libs/{abi}/libhwshare.so", hap.namelist())

    def test_altered_notice_stops_release_for_every_archive_layout(self):
        for target, prefix in [
            ("x86_64-pc-windows-msvc", ""),
            ("aarch64-apple-darwin", f"{release.PRODUCT}.app/Contents/Resources/"),
            ("aarch64-linux-android", "assets/"),
            ("armv7-unknown-linux-ohos", "resources/rawfile/notices/"),
        ]:
            with self.subTest(target=target), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                folder = root / f"hw-share-{target}"
                folder.mkdir()
                patterns = {k: v for k, v in release.PACKAGES[target].items()
                            if k.endswith((".zip", ".apk", ".hap"))}
                pattern, = patterns
                with ZipFile(folder / pattern.replace("*", "app"), "w") as archive:
                    for name, data in NOTICES.items():
                        archive.writestr(prefix + name, data + ("!" if name == "LICENSE" else ""))
                with patch.object(release, "PACKAGES", {target: patterns}):
                    with self.assertRaisesRegex(ValueError, "Altered notice"):
                        release.stage(root, root / "release", APP)

    def test_notice_paths_must_be_exact_regular_files(self):
        expected = {"LICENSE": "测试\n"}
        link = ZipInfo("assets/LICENSE")
        link.external_attr = 0o120777 << 16
        parent = ZipInfo("assets")
        parent.external_attr = 0o120777 << 16
        correct = ("assets/LICENSE", "测试\n")
        for entries in [
            [("__MACOSX/assets/LICENSE", "测试\n")],
            [("fake/assets/LICENSE", "测试\n")],
            [("assets/LICENSE", b"\xff")],
            [(link, "测试\n")],
            [(parent, "elsewhere"), correct],
            [correct, ("assets/license", "duplicate")],
            [correct, ("fake/../assets/LICENSE", "fake")],
            [correct, ("/assets/LICENSE", "fake")],
        ]:
            with self.subTest(entries=entries), ZipFile(io.BytesIO(), "w") as archive:
                for name, contents in entries:
                    archive.writestr(name, contents)
                with self.assertRaises(ValueError):
                    release.verify_notices(archive, "assets/", expected)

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
