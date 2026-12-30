"""Validate the release version and collect only the expected CI packages."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tomllib
import zipfile

# Each target has its own directory. Different architectures can use identical build filenames.
PACKAGES = {
    "x86_64-pc-windows-msvc": {
        "*-setup.exe": "windows-x64-setup.exe",
        "hw-share-windows-portable.zip": "windows-x64-portable.zip",
    },
    "aarch64-pc-windows-msvc": {
        "*-setup.exe": "windows-arm64-setup.exe",
        "hw-share-windows-portable.zip": "windows-arm64-portable.zip",
    },
    "x86_64-unknown-linux-gnu": {"*.deb": "linux-x64.deb", "*.AppImage": "linux-x64.AppImage"},
    "aarch64-unknown-linux-gnu": {"*.deb": "linux-arm64.deb", "*.AppImage": "linux-arm64.AppImage"},
    "x86_64-apple-darwin": {"*.dmg": "macos-x64.dmg", "hw-share-macos.zip": "macos-x64.zip"},
    "aarch64-apple-darwin": {"*.dmg": "macos-arm64.dmg", "hw-share-macos.zip": "macos-arm64.zip"},
    "aarch64-linux-android": {"*.apk": "android-arm64-unsigned.apk"},
    "i686-linux-android": {"*.apk": "android-x86-unsigned.apk"},
    "x86_64-linux-android": {"*.apk": "android-x86_64-unsigned.apk"},
    "aarch64-apple-ios": {"*.ipa": "ios-arm64-unsigned.ipa"},
}


def version(root: Path) -> str:
    tauri = root / "src-tauri"
    app = json.loads((root / "package.json").read_text(encoding="utf-8"))
    config = json.loads((tauri / "tauri.conf.json").read_text(encoding="utf-8"))
    cargo = tomllib.loads((tauri / "Cargo.toml").read_text(encoding="utf-8"))["package"]
    lock = tomllib.loads((tauri / "Cargo.lock").read_text(encoding="utf-8"))
    locked = [p["version"] for p in lock["package"] if p["name"] == cargo["name"]]
    value = config["version"]
    if not (app["version"] == cargo["version"] == value and locked == [value]):
        raise ValueError("Version mismatch in package.json, tauri.conf.json, Cargo.toml or Cargo.lock")
    if not re.fullmatch(r"(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}", value):
        raise ValueError("Expected a stable release version, e.g. 0.1.0")
    return value


def api(endpoint: str, query: str) -> list[str]:
    # API errors must stop the job, never be interpreted as a missing tag.
    return subprocess.check_output(
        ["gh", "api", "--paginate", f"repos/{os.environ['GITHUB_REPOSITORY']}/{endpoint}", "--jq", query],
        text=True,
    ).splitlines()


def should_publish(tag: str, sha: str) -> bool:
    if api("git/ref/heads/main", ".object.sha") != [sha]:
        print("A newer commit is on main. Skipping this build.")
        return False
    releases = api("releases?per_page=100", '.[] | [.tag_name, .draft] | @tsv')
    if f"{tag}\tfalse" in releases:
        print(f"{tag} is already published. Keeping its original assets.")
        return False
    if f"{tag}\ttrue" in releases:
        raise RuntimeError(f"Review the existing draft for {tag} before retrying.")
    refs = api(f"git/matching-refs/tags/{tag}", ".[].ref")
    if f"refs/tags/{tag}" in refs:
        raise RuntimeError(f"{tag} already exists without a release. Refusing to reuse it.")
    return True


def stage(artifacts: Path, output: Path, value: str) -> None:
    output.mkdir()  # Never include leftovers from a previous run.
    checksums = []
    for target, patterns in PACKAGES.items():
        folder = artifacts / f"hw-share-{target}"
        for pattern, suffix in patterns.items():
            items = list(folder.rglob(pattern))
            if len(items) != 1 or not items[0].is_file() or not items[0].stat().st_size:
                raise ValueError(f"Expected exactly one non-empty {pattern} for {target}, got {items}")
            src = items[0]
            if src.is_symlink() or not src.resolve().is_relative_to(folder.resolve()):
                raise ValueError(f"Invalid artifact path: {src}")
            if src.suffix in {".apk", ".ipa", ".zip"}:
                with zipfile.ZipFile(src) as archive:
                    if not archive.namelist() or archive.testzip() is not None:
                        raise ValueError(f"Damaged or empty archive: {src}")
            dest = output / f"hw-share-{value}-{suffix}"
            shutil.copyfile(src, dest)
            with dest.open("rb") as asset:
                digest = hashlib.file_digest(asset, "sha256").hexdigest()
            checksums.append(f"{digest}  {dest.name}\n")
    (output / "SHA256SUMS.txt").write_text("".join(sorted(checksums)), encoding="ascii", newline="\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=["plan", "stage"])
    command = parser.parse_args().command
    current = version(Path.cwd())
    if command == "plan":
        tag = f"v{current}"
        if should_publish(tag, os.environ["GITHUB_SHA"]):
            with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as outputs:
                print(f"tag={tag}", file=outputs)
    else:
        stage(Path("artifacts"), Path("release"), current)
