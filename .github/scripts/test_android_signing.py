"""Offline checks for the Android release signing policy."""
import os
from pathlib import Path
import unittest
from unittest.mock import patch

import android_signing as signing


class AndroidSigningTests(unittest.TestCase):
    def test_credentials_are_removed_from_child_process_environment(self):
        with patch.dict(os.environ, ANDROID_KEYSTORE_BASE64="key", ANDROID_KEYSTORE_PASSWORD="password"):
            self.assertEqual(signing.take_credentials(), ("key", "password"))
            self.assertNotIn("ANDROID_KEYSTORE_BASE64", os.environ)
            self.assertNotIn("ANDROID_KEYSTORE_PASSWORD", os.environ)
            self.assertEqual(signing.take_credentials(), ("", ""))

    def test_missing_credentials_never_fall_back_to_unsigned(self):
        for credentials in [("", ""), ("key", ""), ("", "pass")]:
            with self.subTest(credentials=credentials), self.assertRaisesRegex(RuntimeError, "Missing Android"):
                signing.sign_apk(Path("in.apk"), Path("out.apk"), "app.id", "1.2.3", "x86", credentials)

    def test_package_version_code_and_single_abi_must_match(self):
        manifest = ("package: name='app.id' versionCode='1002003' versionName='1.2.3'\n"
                    "sdkVersion:'24'\nnative-code: 'arm64-v8a'\n")
        expected = ("app.id", "1.2.3", "arm64-v8a")
        signing.check_manifest(manifest, *expected)
        for invalid in [
            manifest.replace("app.id", "app.other"),
            manifest.replace("1.2.3", "1.2.2"),
            manifest.replace("1002003", "1002002"),
            manifest.replace("arm64-v8a", "x86"),
            manifest.replace("'arm64-v8a'", "'arm64-v8a' 'x86'"),
            manifest + "native-code: 'x86'\n",
            "",
        ]:
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                signing.check_manifest(invalid, *expected)

    def test_exactly_one_expected_signing_certificate_is_required(self):
        line = "Signer #1 certificate SHA-256 digest: " + signing.CERT_SHA256.upper() + "\n"
        signing.check_certificate("Verifies\n" + line)
        for report in ["", line.replace(signing.CERT_SHA256.upper(), "0" * 64),
                       line + line.replace("#1", "#2"), line.replace("certificate", "public key")]:
            with self.subTest(report=report), self.assertRaises(ValueError):
                signing.check_certificate(report)


if __name__ == "__main__":
    unittest.main()
