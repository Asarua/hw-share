"""Offline regression checks for the cross-platform inventory."""

from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from scripts import dependency_notices as notices


class NoticeTests(unittest.TestCase):
    def test_same_text_is_grouped_but_all_owners_are_preserved(self):
        with tempfile.TemporaryDirectory() as tmp:
            rust = Path(tmp) / "rust"
            js = Path(tmp) / "js"
            rust.mkdir()
            js.mkdir()
            (rust / "LICENSE-MIT").write_bytes(b"Common terms. \r\n")
            (js / "LICENSE").write_bytes(b"Common terms.\n")
            (js / "NOTICE").write_bytes(b"Additional attribution.\n")
            items = {"npm/demo@1": ("MIT", js), "cargo/example@2": ("MIT", rust)}
            text = notices.render(items)
            self.assertEqual(text, notices.render(dict(reversed(list(items.items())))))
            self.assertEqual(text.count("Common terms."), 1)
            self.assertIn("cargo/example@2\nnpm/demo@1\n\nCommon terms.", text)
            self.assertIn("npm/demo@1\n\nAdditional attribution.", text)

    def test_unreviewed_or_empty_license_fails(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            package = {"cargo/example@1": ("MIT", folder)}
            with self.assertRaisesRegex(ValueError, "No license text"):
                notices.render(package)
            (folder / "COPYING").write_bytes(b" \n")
            with self.assertRaisesRegex(ValueError, "Empty license"):
                notices.render(package)
            with self.assertRaisesRegex(ValueError, "No declared license"):
                notices.render({"npm/example@1": (None, folder)})

    def test_unexpected_source_revision_needs_review(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            (folder / ".cargo_vcs_info.json").write_text('{"git":{"sha1":"new-commit"}}')
            with self.assertRaisesRegex(ValueError, "Review its upstream license"):
                notices.fallback(folder)

    def test_missing_platform_notices_stop_packaging(self):
        with patch.object(notices, "run", return_value='["LICENSE", "THIRD_PARTY_NOTICES.md"]'):
            with self.assertRaisesRegex(ValueError, "LICENSES/dependencies.txt"):
                notices.check_packaging({"LICENSE", "THIRD_PARTY_NOTICES.md"})


if __name__ == "__main__":
    unittest.main()
