"""Regression checks for release archive contents and timestamp limits."""

from contextlib import redirect_stderr
from datetime import datetime, timezone
import hashlib
import io
import json
import os
from pathlib import Path
import tempfile
import time
import unittest
from unittest.mock import patch
import zipfile

from licenses import collect_rust_licenses
from package_release import create_archive


class ReleaseArchiveTests(unittest.TestCase):
    def test_zip_bounds_notice_dates_without_changing_contents_or_source_dates(self):
        regular = datetime(2000, 1, 1, 12, tzinfo=timezone.utc).timestamp()
        future = datetime(2200, 1, 1, 12, tzinfo=timezone.utc).timestamp()
        cases = [
            (0, (1980, 1, 1)),
            (regular, time.localtime(regular)[:3]),
            (future, (2107, 12, 31)),
        ]

        for timestamp, expected_date in cases:
            with self.subTest(timestamp=timestamp), tempfile.TemporaryDirectory(prefix="cwolf-zip-test-") as temporary:
                root = Path(temporary)
                package = root / "package"
                package.mkdir()
                notice = package / "LICENSE"
                contents = b"Original notice contents\n"
                notice.write_bytes(contents)
                os.utime(notice, (timestamp, timestamp))
                source_date = notice.stat().st_mtime

                # Exercise the ZIP branch on every native CI platform.
                with patch("package_release.sys.platform", "win32"):
                    archive = create_archive(package, root)

                with zipfile.ZipFile(archive) as stream:
                    self.assertEqual(stream.namelist(), ["package/LICENSE"])
                    self.assertEqual(stream.read("package/LICENSE"), contents)
                    self.assertEqual(stream.getinfo("package/LICENSE").date_time[:3], expected_date)
                self.assertEqual(notice.read_bytes(), contents)
                self.assertEqual(notice.stat().st_mtime, source_date)


class RustNoticeTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix="cwolf-notices-")
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.destination = self.root / "Licenses" / "Rust"
        self.packages = []

    def add_crate(
        self, name, version, license_id="MIT", notice=None, source="registry+https://github.com/rust-lang/crates.io-index"
    ):
        directory = self.root / f"{name}-{version}"
        directory.mkdir()
        if notice is not None:
            (directory / "LICENSE").write_bytes(notice)

        self.packages.append({
            "id": directory.name, "name": name, "version": version, "license": license_id,
            "source": source, "manifest_path": str(directory / "Cargo.toml"),
        })

    def collect(self):
        metadata = self.root / "metadata.json"
        metadata.write_text(json.dumps({
            "packages": self.packages,
            "resolve": {"nodes": [{"id": package["id"]} for package in self.packages]},
        }), encoding="utf-8")
        with redirect_stderr(io.StringIO()) as warnings:
            collect_rust_licenses(metadata, self.destination)

        inventory = json.loads((self.destination / "dependencies.json").read_text(encoding="utf-8"))
        return {entry["name"]: entry for entry in inventory}, warnings.getvalue()

    def test_whatlang_includes_the_original_upstream_notice(self):
        self.add_crate("whatlang", "0.18.0")
        inventory, warnings = self.collect()

        self.assertEqual(warnings, "")
        self.assertEqual(inventory["whatlang"]["notice_files"], ["LICENSE"])
        self.assertIn("584009bbdbd715681fc1c144ac986814104bedbc", inventory["whatlang"]["notice_source"])
        notice = self.destination / "whatlang-0.18.0/LICENSE"
        self.assertEqual(
            hashlib.sha256(notice.read_bytes()).hexdigest(),
            "9fb62b415784b27e358a03677cac6b56de73425f4fdbb5f4ecf19650af5dfe0c",
        )

    def test_objc2_uses_workspace_notice_instead_of_copying_rust_modules(self):
        self.add_crate("objc2-foundation", "0.3.2")
        self.add_crate("dispatch2", "0.3.1", "Zlib OR Apache-2.0 OR MIT")
        source = self.root / "objc2-foundation-0.3.2/src"
        source.mkdir()
        (source / "copying.rs").write_bytes(b"pub trait Copying {}\n")
        inventory, warnings = self.collect()

        self.assertEqual(warnings, "")
        for name in ("objc2-foundation", "dispatch2"):
            entry = inventory[name]
            self.assertEqual(entry["notice_files"], ["LICENSE.md"])
            self.assertTrue(entry["notice_source"].endswith("/LICENSE.md"))
            directory = self.destination / f"{name}-{entry['version']}"
            self.assertFalse((directory / "src/copying.rs").exists())
            self.assertEqual(
                hashlib.sha256((directory / "LICENSE.md").read_bytes()).hexdigest(),
                "7f976f7e9cb2d87df7230606feb932c3f21ac0e664045a775b600046ff850c54",
            )

    def test_shared_notice_works_before_and_after_provider_and_preserves_own_notices(self):
        self.add_crate("djvu-bzz", "0.30.1")
        self.add_crate("djvu-rs", "0.30.1", notice=b"Workspace notice\n")
        self.add_crate("djvu-iff", "0.30.1", notice=b"Crate notice\n")
        self.add_crate("djvu-zp", "0.30.1")
        inventory, warnings = self.collect()

        self.assertEqual(warnings, "")
        for name in ("djvu-bzz", "djvu-zp"):
            self.assertEqual(inventory[name]["notice_files"], ["LICENSE"])
            self.assertEqual(inventory[name]["notice_source"], "djvu-rs-0.30.1/LICENSE")
            self.assertEqual((self.destination / f"{name}-0.30.1/LICENSE").read_bytes(), b"Workspace notice\n")
        self.assertNotIn("notice_source", inventory["djvu-iff"])
        self.assertEqual((self.destination / "djvu-iff-0.30.1/LICENSE").read_bytes(), b"Crate notice\n")

    def test_unreviewed_or_unavailable_notices_still_warn(self):
        self.add_crate("unrelated", "1.0.0")
        self.add_crate("whatlang", "0.18.1")
        self.add_crate("mlua", "0.11.7", notice=b"New version\n")
        self.add_crate("mlua-sys", "0.10.0")
        self.add_crate("djvu-rs", "0.30.1", notice=b"Workspace notice\n")
        self.add_crate("djvu-bzz", "0.30.2")
        self.add_crate("djvu-iff", "0.30.1", license_id="ISC")
        self.add_crate("djvu-zp", "0.30.1", source="registry+https://example.org/index")
        self.add_crate("clipboard-win", "5.4.1", license_id="BSL-1.0")
        inventory, warnings = self.collect()

        for name in ("unrelated", "whatlang", "mlua-sys", "djvu-bzz", "djvu-iff", "djvu-zp", "clipboard-win"):
            self.assertIn(f"{name} {inventory[name]['version']}", warnings)
            self.assertEqual(inventory[name]["notice_files"], [])
            self.assertNotIn("notice_source", inventory[name])


if __name__ == "__main__":
    unittest.main()
