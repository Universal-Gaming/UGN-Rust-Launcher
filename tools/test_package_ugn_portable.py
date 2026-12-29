"""Behavioral checks for corruption, inventory safety and portable reproducibility."""
import hashlib
import io
import json
from pathlib import Path
import struct
import tempfile
import unittest
from zipfile import ZipFile, ZipInfo, ZIP_DEFLATED

import package_ugn_portable as portable


def pe_x64():
    data = bytearray(512)
    data[:2] = b"MZ"
    struct.pack_into("<I", data, 0x3c, 0x80)
    data[0x80:0x84] = b"PE\0\0"
    struct.pack_into("<H", data, 0x84, 0x8664)
    struct.pack_into("<H", data, 0x94, 240)
    struct.pack_into("<H", data, 0x98, 0x20b)
    return bytes(data)


def fixture(directory, extra=None, checksum_error=False, zip_extra=None, raw_manifest=None):
    files = {name: pe_x64() if name.endswith(".exe") else b"public" for name in portable.REQUIRED}
    files["UGN-LAUNCHER-VERSION.txt"] = b"0.1.0-preview.4\n"
    files.update(extra or {})
    sums = {name: portable.digest(data) for name, data in files.items()}
    if checksum_error:
        sums["LICENSE"] = "0" * 64
    manifest = {"version": 1, "source_revision": "a" * 40, "files": sums}
    archive = io.BytesIO()
    with ZipFile(archive, "w", ZIP_DEFLATED) as zipped:
        zipped.writestr("UGN-Public-Payload.json", json.dumps(manifest) if raw_manifest is None else raw_manifest)
        for name, data in files.items():
            zipped.writestr("payload/" + name, data)
        for name, data in zip_extra or []:
            zipped.writestr(name, data)
    payload = archive.getvalue()
    installer = directory / "setup.exe"
    installer.write_bytes(b"MZ" + b"\0" * 4094 + payload + struct.pack("<QQ", 4096, len(payload))
                          + hashlib.sha256(payload).digest() + portable.MAGIC)
    return installer, portable.file_digest(installer)


class PortableTests(unittest.TestCase):
    def test_public_payload_becomes_a_complete_deterministic_portable_package(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            installer, checksum = fixture(root)
            first = portable.build(installer, checksum, root / "first")
            second = portable.build(installer, checksum, root / "second")
            self.assertEqual(first["sha256"], second["sha256"])
            self.assertEqual(first["source_revision"], "a" * 40)
            self.assertEqual(first["version"], "0.1.0-preview.4")
            with ZipFile(root / "first" / portable.FILENAME) as archive:
                prefix = portable.FOLDER + "/"
                self.assertEqual(archive.read(prefix + "UGN-Worlds-Launcher.exe"), pe_x64())
                self.assertIn(prefix + "compatibility-provider/horizon-launcher.exe", archive.namelist())
                for line in archive.read(prefix + "SHA256SUMS.txt").decode().splitlines():
                    expected, name = line.split("  ", 1)
                    self.assertEqual(portable.digest(archive.read(prefix + name)), expected)
            with self.assertRaisesRegex(ValueError, "fresh"):
                portable.build(installer, checksum, root / "first")

    def test_corrupt_installer_or_footer_never_creates_output(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            installer, checksum = fixture(root)
            original = installer.read_bytes()
            mutations = [original[:-1], original[:-portable.FOOTER] + b"\0" * portable.FOOTER,
                         original[:4100] + b"bad" + original[4103:]]
            for altered in mutations:
                installer.write_bytes(altered)
                with self.assertRaises(ValueError):
                    portable.build(installer, checksum, root / "out")
                with self.assertRaises(ValueError):
                    portable.build(installer, portable.file_digest(installer), root / "out")
                self.assertFalse((root / "out").exists())

    def test_bad_file_checksum_is_refused_despite_a_valid_archive_footer(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            installer, checksum = fixture(root, checksum_error=True)
            with self.assertRaisesRegex(ValueError, "checksum failed"):
                portable.build(installer, checksum, root / "out")
            self.assertFalse((root / "out").exists())

    def test_private_state_and_windows_escapes_are_refused(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for name in ["../outside", ".local/assets", "saves/world.dat", "accounts.json", ".env",
                         "nested/UGN-Online-Provider.json", "NUL.txt", "CON/file", "a:stream",
                         "a\\b", "a.", "a ", "a<", "a/../b", "/absolute"]:
                with self.subTest(name=name):
                    installer, checksum = fixture(root, extra={name: b"private"})
                    with self.assertRaises(ValueError):
                        portable.build(installer, checksum, root / "out")
                    self.assertFalse((root / "out").exists())
                    self.assertFalse((root / "outside").exists())

    def test_unlisted_and_case_aliased_zip_files_are_refused(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for name in ["payload/unlisted.txt", "payload/license"]:
                installer, checksum = fixture(root, zip_extra=[(name, b"unlisted")])
                with self.assertRaises(ValueError):
                    portable.build(installer, checksum, root / "out")
                self.assertFalse((root / "out").exists())

    def test_symbolic_link_entry_is_refused_without_reading_its_target(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            link = ZipInfo("payload/link.txt")
            link.create_system = 3
            link.external_attr = 0o120777 << 16
            installer, checksum = fixture(root, zip_extra=[(link, b"../../private")])
            with self.assertRaisesRegex(ValueError, "Linked or special"):
                portable.build(installer, checksum, root / "out")
            self.assertFalse((root / "out").exists())

    def test_ambiguous_or_incomplete_public_inventory_is_refused(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for manifest in ['{"version":1,"version":1}', '{"version":true}',
                             '{"version":1,"source_revision":"' + "a" * 40 + '","files":{}}']:
                installer, checksum = fixture(root, raw_manifest=manifest)
                with self.assertRaises(ValueError):
                    portable.build(installer, checksum, root / "out")
                self.assertFalse((root / "out").exists())


if __name__ == "__main__":
    unittest.main()
