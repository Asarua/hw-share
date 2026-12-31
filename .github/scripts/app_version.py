"""Keep the application version and OpenHarmony build number in sync, offline."""
import argparse
import json
from pathlib import Path
import re
import subprocess
import tomllib

OH_APP = "src-openharmony/AppScope/app.json5"
FILES = ("package.json", "src-tauri/tauri.conf.json", "src-tauri/Cargo.toml", "src-tauri/Cargo.lock", OH_APP)
STABLE = re.compile(r"(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2}")


def semver(value: str) -> tuple[int, ...]:
    if not STABLE.fullmatch(value):
        raise ValueError("Expected a stable release version, e.g. 0.1.0")
    return tuple(map(int, value.split(".")))


def validate(files: dict[str, str]) -> dict:
    package, tauri, cargo, lock, manifest = (files[name] for name in FILES)
    app = json.loads(manifest)["app"]
    config = json.loads(tauri)
    value = config["version"]
    semver(value)
    if app["versionName"] != value:
        raise ValueError("Version mismatch in OpenHarmony AppScope/app.json5")
    if app["bundleName"] != config["identifier"].replace("-", "_"):
        raise ValueError("OpenHarmony bundleName does not match the Tauri identifier")
    if type(app["versionCode"]) is not int or not 0 < app["versionCode"] < 2**53:
        raise ValueError("Expected a positive safe integer versionCode")
    crate = tomllib.loads(cargo)["package"]
    locked = [p["version"] for p in tomllib.loads(lock)["package"] if p["name"] == crate["name"]]
    if not (json.loads(package)["version"] == crate["version"] == value and locked == [value]):
        raise ValueError("Version mismatch in package.json, tauri.conf.json, Cargo.toml or Cargo.lock")
    return app


def read_files(root: Path) -> dict[str, str]:
    return {name: (root / name).read_bytes().decode("utf-8") for name in FILES}


def check_previous(app: dict, tag: str) -> None:
    # Older releases do not have an OpenHarmony application yet. Missing tags
    # or broken repository access must fail rather than disable this check.
    ref = f"refs/tags/{tag}"
    if subprocess.check_output(["git", "ls-tree", "--name-only", ref, "--", OH_APP]).strip():
        previous = json.loads(subprocess.check_output(["git", "show", f"{ref}:{OH_APP}"]))["app"]
        if app["versionCode"] <= previous["versionCode"]:
            raise ValueError(f"OpenHarmony versionCode must increase from {tag} ({previous['versionCode']})")


def bump(root: Path, value: str) -> dict:
    original = read_files(root)
    current = validate(original)
    files = original.copy()
    old = current["versionName"]
    if semver(value) <= semver(old):
        raise ValueError(f"New version must be greater than {old}")
    code = current["versionCode"]
    package, tauri, cargo, lock, oh = FILES
    crate = tomllib.loads(files[cargo])["package"]["name"]

    # Keep comments, unrelated dependency versions and existing line endings.
    def replace(path: str, prefix: str, before: str, after: str):
        text, count = re.subn(f"({prefix}){re.escape(before)}", lambda m: m[1] + after, files[path], flags=re.M)
        if count != 1:
            raise ValueError(f"Expected exactly one matching version in {path}")
        files[path] = text

    for path in (package, tauri):
        replace(path, r'^\s*"version"\s*:\s*', json.dumps(old), json.dumps(value))
    replace(oh, r'^\s*"versionName"\s*:\s*', json.dumps(old), json.dumps(value))
    replace(oh, r'^\s*"versionCode"\s*:\s*', str(code), str(code + 1))
    replace(cargo, r'^\[package\]\s+name\s*=\s*"' + re.escape(crate) + r'"\s+version\s*=\s*',
            json.dumps(old), json.dumps(value))
    replace(lock, r'^\[\[package\]\]\s+name\s*=\s*"' + re.escape(crate) + r'"\s+version\s*=\s*',
            json.dumps(old), json.dumps(value))

    updated = validate(files)
    written = []
    try:
        for name, text in files.items():
            (root / name).write_bytes(text.encode("utf-8"))
            written.append(name)
    except OSError:
        for name in written:
            (root / name).write_bytes(original[name].encode("utf-8"))
        raise
    return updated


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("version", nargs="?", help="New major.minor.patch. Omit to check the current files.")
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[2]
    app = bump(root, args.version) if args.version else validate(read_files(root))
    print(f"HW Share {app['versionName']} (OpenHarmony versionCode {app['versionCode']})")
