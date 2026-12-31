"""Validate the release version and collect only the expected CI packages."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import zipfile

import app_version
from build_matrix import check_openharmony, load_targets

ROOT = Path(__file__).resolve().parents[2]

BUILDS = load_targets()
OPENHARMONY = {row["target"]: row for row in BUILDS["openharmony"]}
PACKAGES = {row["target"]: row["packages"] for rows in BUILDS.values() for row in rows}


def api(endpoint: str, query: str) -> list[str]:
    # API errors must stop the job, never be interpreted as a missing tag.
    return subprocess.check_output(
        ["gh", "api", "--paginate", f"repos/{os.environ['GITHUB_REPOSITORY']}/{endpoint}", "--jq", query],
        text=True,
    ).splitlines()


def should_publish(tag: str, sha: str, app: dict) -> bool:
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
    published = [row.split("\t", 1)[0] for row in releases if row.endswith("\tfalse")]
    stable = [item for item in published if item.startswith("v") and app_version.STABLE.fullmatch(item[1:])]
    if stable:
        app_version.check_previous(app, max(stable, key=lambda v: app_version.semver(v[1:])))
    return True


def verify_hap(archive: zipfile.ZipFile, target: str, app: dict) -> None:
    files = archive.namelist()
    abi = OPENHARMONY[target]["abi"]
    library = f"libs/{abi}/libhwshare.so"
    if library not in files or "module.json" not in files:
        raise ValueError(f"Missing native library or manifest for {abi}")
    with archive.open(library) as source:
        payload = {"abi": abi, "files": files, "app": json.loads(archive.read("module.json"))["app"],
                   "expected": app, "header": source.read(64).hex()}
    check_openharmony(payload)


def stage(artifacts: Path, output: Path, app: dict) -> None:
    value = app["versionName"]
    output.mkdir()  # Never include leftovers from a previous run.
    checksums = []
    for target, patterns in PACKAGES.items():
        folder = artifacts / f"hw-share-{target}"
        if folder.is_symlink() or not folder.resolve().is_relative_to(artifacts.resolve()):
            raise ValueError(f"Invalid artifact directory: {folder}")
        for pattern, suffix in patterns.items():
            items = list(folder.rglob(pattern))
            if len(items) != 1 or not items[0].is_file() or not items[0].stat().st_size:
                raise ValueError(f"Expected exactly one non-empty {pattern} for {target}, got {items}")
            src = items[0]
            if src.is_symlink() or not src.resolve().is_relative_to(folder.resolve()):
                raise ValueError(f"Invalid artifact path: {src}")
            if src.suffix.lower() in {".apk", ".ipa", ".zip", ".hap"}:
                with zipfile.ZipFile(src) as archive:
                    if not archive.namelist() or archive.testzip() is not None:
                        raise ValueError(f"Damaged or empty archive: {src}")
                    if target in OPENHARMONY:
                        verify_hap(archive, target, app)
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
    app = app_version.validate(app_version.read_files(ROOT))
    if command == "plan":
        tag = "v" + app["versionName"]
        if should_publish(tag, os.environ["GITHUB_SHA"], app):
            with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as outputs:
                print(f"tag={tag}", file=outputs)
    else:
        stage(Path("artifacts"), Path("release"), app)
