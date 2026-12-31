"""Install the pinned OpenHarmony API 12 toolchain on an Ubuntu Actions runner."""
import argparse
import hashlib
import os
from pathlib import Path
import subprocess
import zipfile

# Source archives only. Verify restored cache files before running any SDK binary.
SDK = (
    "https://repo.huaweicloud.com/openharmony/os/5.0.0-Release/ohos-sdk-windows_linux-public.tar.gz",
    "f06a2a8ae38a3cf01c583557f5a4bb1e6e3626df975599aa71f4a59e9af70ecc",
)
OHPM = (
    "https://contentcenter-vali-drcn.dbankcdn.cn/pvt_2/DeveloperAlliance_package_901_9/94/v3/YAvJB7RcQg6sOu4z0eL0-g/"
    "ohcommandline-tools-linux-2.0.0.2.zip?HW-CC-KV=V1&HW-CC-Date=20230621T074901Z&HW-CC-Expire=315360000"
    "&HW-CC-Sign=8A0965E3B37FBA75D7FB8593DFE5B6537F4EA698467F3D0B5667D8AD360F7ACA",
    "063fbd346c27151f74d28024e7c89a839c34ad81c63219c5d939807ff5302df4",
)
RISCV = (
    "https://archive.spacemit.com/tools/openharmony/sdk/12/linux/linux-native-5.0.0.71.zip",
    "11ed9330c8f7f0cd2e78f2fb3707b9e3f55927059cdf4e150e17b1ccbb0f0169",
)
HVIGOR = {
    "hvigor": "a3629e32c7af3b7bbe43260a353d3b1151ff63fd62ccceee44e3f46aaa45deb4",
    "hvigor-ohos-plugin": "a2eaf1323a1faeacebef90287af393ab62f1dc66d1e8f429fdbbd7ff3aad7961",
}


def fetch(path: Path, url: str, expected: str) -> Path:
    if not path.is_file():
        path.parent.mkdir(parents=True, exist_ok=True)
        subprocess.run([
            "curl", "--fail", "--location", "--silent", "--show-error",
            "--retry", "3", "--connect-timeout", "30", "--max-time", "900",
            "--output", str(path), url,
        ], check=True)
    with path.open("rb") as source:
        if hashlib.file_digest(source, "sha256").hexdigest() != expected:
            raise ValueError(f"SHA-256 mismatch: {path.name}")
    print(f"Verified {path.name}", flush=True)
    return path


def unpack(archive: Path, destination: Path, *args: str) -> None:
    destination.mkdir(parents=True, exist_ok=True)
    subprocess.run(["tar", "-xzf", archive, "-C", destination, *args], check=True)


def install_ohpm(cache: Path, base: Path) -> Path:
    # Huawei's archived OpenHarmony command-line tools contain ohpm and its lockfile.
    archive = fetch(cache / "ohpm.zip", *OHPM)
    subprocess.run(["unzip", "-qo", archive, "-d", base], check=True)
    ohpm = base / "oh-command-line-tools/ohpm"
    (ohpm / "bin/ohpm").chmod(0o755)
    # Initialize ohpm using the lockfile provided in the CLI archive.
    config = Path.home() / ".ohpm/.ohpmrc"
    if not config.exists():
        config.parent.mkdir(parents=True, exist_ok=True)
        config.write_bytes((ohpm / "resources/.ohpmrc").read_bytes())
    subprocess.run([
        "npm", "ci", "--ignore-scripts", "--no-fund", "--no-audit",
        "--registry=https://registry.npmjs.org/",
    ], cwd=ohpm, check=True)
    return ohpm


def install(temp: Path, riscv: bool) -> dict[str, Path]:
    cache = temp / "oh-downloads"
    base = temp / "oh"
    sdk = base / "sdk/12"
    tools = base / "node_modules"
    # The upstream bundle contains both host platforms. Extract only the Linux SDK.
    archive = fetch(cache / "ohos-sdk.tar.gz", *SDK)
    unpack(archive, base, "--wildcards", "linux/*.zip")
    sdk.mkdir(parents=True, exist_ok=True)
    for component in ("native", "ets", "js", "toolchains", "previewer"):
        package = base / f"linux/{component}-linux-x64-5.0.0.71-Release.zip"
        # Preserve symlinks (clang, ld.lld, llvm-readelf) and executable modes.
        subprocess.run(["unzip", "-qo", package, "-d", sdk], check=True)
        package.unlink()

    for binary in ("clang", "ld.lld", "llvm-readelf"):
        subprocess.run([sdk / "native/llvm/bin" / binary, "--version"], check=True)

    # Both published tarballs include their dependencies. No global npm install required.
    for name, digest in HVIGOR.items():
        url = f"https://repo.harmonyos.com/npm/@ohos/{name}/-/@ohos/{name}-5.19.8.tgz"
        package = fetch(cache / f"{name}.tgz", url, digest)
        unpack(package, tools / "@ohos" / name, "--strip-components", "1")

    env = {
        "JAVA_HOME": Path(os.environ["JAVA_HOME_17_X64"]),
        "OHOS_BASE_SDK_HOME": sdk.parent,
        "OHOS_NDK_HOME": sdk / "native",
        "HVIGOR_JS": tools / "@ohos/hvigor/bin/hvigor.js",
        "NODE_PATH": tools,
        "OHPM_HOME": install_ohpm(cache, base),
    }
    if riscv:
        # Use only the vendor's RV64 target libraries, keeping the public SDK's host tools.
        vendor = fetch(temp / "oh-riscv/linux-native-5.0.0.71.zip", *RISCV)
        with zipfile.ZipFile(vendor) as z:
            for item in z.infolist():
                if item.filename.startswith(("native/sysroot/usr/lib/riscv64-linux-ohos/",
                                            "native/llvm/lib/riscv64-linux-ohos/")):
                    z.extract(item, base / "spacemit")
        env["OHOS_RISCV64_NDK_HOME"] = base / "spacemit/native"
    for name, path in env.items():
        if not path.exists():
            raise FileNotFoundError(f"{name}: {path}")
    return env


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--riscv64", action="store_true")
    settings = install(Path(os.environ["RUNNER_TEMP"]), parser.parse_args().riscv64)
    with open(os.environ["GITHUB_ENV"], "a", encoding="utf-8") as env_file:
        for key, value in settings.items():
            print(f"{key}={value}", file=env_file)
    with open(os.environ["GITHUB_PATH"], "a", encoding="utf-8") as path_file:
        print(settings["JAVA_HOME"] / "bin", file=path_file)
        print(settings["OHPM_HOME"] / "bin", file=path_file)
