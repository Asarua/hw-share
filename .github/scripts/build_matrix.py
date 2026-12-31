"""Load CI builds and release rules from the same target manifest as the local OH builder."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys


MANIFEST = Path(__file__).resolve().parents[2] / "config/build-targets.json"
GROUPS = ("desktop", "mobile", "openharmony")


def check_openharmony(payload: dict, *args: str) -> None:
    """Use the same ABI checks for the local build, CI matrix and produced packages."""
    checker = MANIFEST.parents[1] / "scripts/openharmony-abi.mjs"
    result = subprocess.run(["node", checker, *args], input=json.dumps(payload),
                            encoding="utf-8", capture_output=True)
    if result.returncode:
        raise ValueError(f"OpenHarmony validation failed: {result.stderr}")


def validate(groups: dict) -> None:
    """Reject ambiguous builds, unsafe matrix tokens and paths outside artifact directories."""
    if set(groups) != set(GROUPS) or not all(groups.values()):
        raise ValueError(f"Expected nonempty build groups: {GROUPS}")
    targets, assets = set(), set()
    for group, rows in groups.items():
        abis = set()
        for row in rows:
            target, runner, packages = row["target"], row["runner"], row["packages"]
            if not re.fullmatch(r"[a-z0-9_]+(?:-[a-z0-9_]+)+", target) or target in targets:
                raise ValueError(f"Invalid or duplicate Rust target: {target!r}")
            targets.add(target)
            if not re.fullmatch(r"(ubuntu|macos|windows)-[0-9]+(?:\.[0-9]+)?(?:-arm|-intel)?", runner):
                raise ValueError(f"Invalid hosted runner: {runner!r}")
            abi = row.get("abi", "")
            if group != "openharmony" and (target.endswith("-android") or "abi" in row):
                if not re.fullmatch(r"[a-z0-9][a-z0-9_-]*", abi) or abi in abis:
                    raise ValueError(f"Invalid or duplicate ABI: {abi!r}")
                abis.add(abi)
            if group == "mobile":
                if target.endswith("-linux-android"):
                    arch = "arm64" if abi == "arm64-v8a" else abi
                    if not runner.startswith("ubuntu-") or packages != {"*.apk": f"android-{arch}.apk"}:
                        raise ValueError(f"Invalid Android build or release package: {target}")
                elif not (target.endswith("-apple-ios") and runner.startswith("macos-")
                          and set(packages) == {"*.ipa"} and not abi):
                    raise ValueError(f"Invalid mobile build: {target}")
            if group == "openharmony" and (not runner.startswith("ubuntu-") or set(packages) != {"*.hap"}):
                raise ValueError(f"Invalid OpenHarmony build: {target}")
            if not packages:
                raise ValueError(f"Missing release package for {target}")
            for pattern, asset in packages.items():
                if (not re.fullmatch(r"[a-zA-Z0-9*][a-zA-Z0-9_-]*\.[a-zA-Z0-9]+", pattern)
                        or not re.fullmatch(r"[a-z0-9][a-z0-9_-]*\.[a-zA-Z0-9]+", asset)
                        or Path(pattern).suffix != Path(asset).suffix or asset.lower() in assets):
                    raise ValueError(f"Invalid or duplicate package: {pattern!r} -> {asset!r}")
                assets.add(asset.lower())
    check_openharmony(groups, '--matrix')


def load_targets() -> dict:
    groups = json.loads(MANIFEST.read_text(encoding="utf-8"))
    validate(groups)
    return groups


def emit(groups: dict, output) -> None:
    # Keep packaging and linker options out of workflow expressions.
    for group, rows in groups.items():
        include = []
        for row in rows:
            fields = {key: row[key] for key in ("runner", "target", "abi") if key in row}
            if group == "openharmony":
                fields["nightly"] = row.get("nightly", "")
            if group == "mobile":
                fields["platform"] = row["target"].rsplit("-", 1)[1]
            include.append(fields)
        matrix = json.dumps({"include": include}, separators=(",", ":"))
        print(f"{group}={matrix}", file=output)


if __name__ == "__main__":
    targets = load_targets()
    if "GITHUB_OUTPUT" in os.environ:
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
            emit(targets, output)
    else:
        emit(targets, sys.stdout)
