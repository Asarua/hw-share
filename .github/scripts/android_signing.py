"""Sign Android release APKs with the project's fixed signing key."""
import base64
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

import app_version

# SHA-256 of the public DER certificate. A different key breaks in-place updates.
CERT_SHA256 = "9078e8a5e42fbfeae95c541ecf0b89d4e4c8afd38c0e1d1f34ce20689b802f77"
ALIAS = "hw-share"


def take_credentials() -> tuple[str, str]:
    """Remove both secrets before spawning any build-matrix or packaging helpers."""
    return os.environ.pop("ANDROID_KEYSTORE_BASE64", ""), os.environ.pop("ANDROID_KEYSTORE_PASSWORD", "")


def build_tools() -> Path:
    sdk = os.environ.get("ANDROID_HOME") or os.environ.get("ANDROID_SDK_ROOT")
    if not sdk:
        raise RuntimeError("Android SDK is required to sign release APKs")
    return Path(sdk) / "build-tools" / "36.0.0"


def check_manifest(badging: str, package: str, version: str, abi: str) -> None:
    package_line = next((line for line in badging.splitlines() if line.startswith("package: ")), "")
    fields = dict(re.findall(r"(\w+)='([^']*)'", package_line))
    # The project uses Tauri's default Android versionCode derived from semver.
    major, minor, patch = app_version.semver(version)
    code = major * 1_000_000 + minor * 1_000 + patch
    if (fields.get("name") != package or fields.get("versionName") != version
            or fields.get("versionCode") != str(code)):
        raise ValueError("Android package name or version does not match the release")
    abis = [line for line in badging.splitlines() if line.startswith("native-code:")]
    if abis != [f"native-code: '{abi}'"]:
        raise ValueError(f"Expected only Android ABI {abi}")


def check_certificate(report: str) -> None:
    fingerprints = re.findall(r"^Signer #\d+ certificate SHA-256 digest: ([0-9a-fA-F]+)$", report, re.M)
    if [fp.lower() for fp in fingerprints] != [CERT_SHA256]:
        raise ValueError("Android release certificate mismatch; refusing to break updates")


def sign_apk(source: Path, dest: Path, package: str, version: str, abi: str,
             credentials: tuple[str, str]) -> None:
    encoded, password = credentials
    if not encoded or not password:
        raise RuntimeError("Missing Android release secrets; refusing to publish unsigned APKs")
    tools = build_tools()
    signer = ["java", "-jar", tools / "lib/apksigner.jar"]
    badging = subprocess.check_output([tools / "aapt2", "dump", "badging", source], encoding="utf-8")
    check_manifest(badging, package, version, abi)
    # Gradle aligns the APK before signing. Do not rewrite signed archives.
    subprocess.run([tools / "zipalign", "-c", "-P", "16", "4", source], check=True)

    with tempfile.TemporaryDirectory() as tmp:
        store = Path(tmp) / "release.p12"
        with store.open("xb") as fh:
            fh.write(base64.b64decode(encoded, validate=True))
        store.chmod(0o600)
        signed = Path(tmp) / "signed.apk"
        subprocess.run([
            *signer, "sign", "--ks", store, "--ks-type", "PKCS12", "--ks-key-alias", ALIAS,
            "--ks-pass", "env:APK_SIGN_PASSWORD", "--key-pass", "env:APK_SIGN_PASSWORD",
            "--v4-signing-enabled", "false", "--out", signed, source,
        ], check=True, env={**os.environ, "APK_SIGN_PASSWORD": password})
        report = subprocess.check_output([*signer, "verify", "--verbose", "--print-certs", signed],
                                         encoding="utf-8")
        check_certificate(report)
        subprocess.run([tools / "zipalign", "-c", "-P", "16", "4", signed], check=True)
        # The release directory must never contain the private key or a v4 sidecar.
        with signed.open("rb") as src, dest.open("xb") as dst:
            shutil.copyfileobj(src, dst)
        print(f"Verified Android release signature for {abi} ({version})")
