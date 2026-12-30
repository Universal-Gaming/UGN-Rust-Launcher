"""Behavioral checks for corruption, inventory safety and portable reproducibility."""
import hashlib
import io
import json
from pathlib import Path
import struct
import tempfile
import unittest
from unittest.mock import patch
from zipfile import ZipFile, ZipInfo, ZIP_DEFLATED

import package_ugn_portable as portable
import ugn_public_capabilities as capability
from test_ugn_public_capabilities import synthetic_metadata


def pe_x64():
    data = bytearray(512)
    data[:2] = b"MZ"
    struct.pack_into("<I", data, 0x3c, 0x80)
    data[0x80:0x84] = b"PE\0\0"
    struct.pack_into("<H", data, 0x84, 0x8664)
    struct.pack_into("<H", data, 0x94, 240)
    struct.pack_into("<H", data, 0x98, 0x20b)
    return bytes(data)


def fixture(directory, extra=None, checksum_error=False, zip_extra=None, raw_manifest=None, legacy_alias=False):
    files = {name: pe_x64() if name.endswith(".exe") else b"public" for name in portable.REQUIRED}
    files["UGN-LAUNCHER-VERSION.txt"] = b"0.1.0-preview.4\n"
    files.update(extra or {})
    if legacy_alias:
        files[portable.LEGACY_CLIENT_ALIAS] = files.pop(portable.CLIENT_ALIAS)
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
    def test_crt_probe_prefers_modern_shell_and_requires_valid_signature(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "vcruntime140.dll"
            path.write_bytes(b"test")
            with patch.object(portable, "unlinked", return_value=path), \
                 patch.object(portable, "pe_machine", return_value=0x8664), \
                 patch.object(portable.os, "name", "nt"), \
                 patch.object(portable.shutil, "which", side_effect=lambda name: name), \
                 patch.object(portable.subprocess, "check_output") as probe:
                result = dict(status="Valid", subject="CN=Microsoft Corporation, O=Microsoft Corporation, C=US",
                              version="14.51.36231.0")
                probe.return_value = json.dumps(result)
                self.assertEqual(portable.microsoft_runtime(path), result)
                command = probe.call_args.args[0]
                self.assertEqual(command[0], "pwsh.exe")
                self.assertIn("Get-AuthenticodeSignature", command[-1])
                probe.return_value = json.dumps(dict(result, status="NotSigned"))
                with self.assertRaisesRegex(ValueError, "signature verification failed"):
                    portable.microsoft_runtime(path)

    def setUp(self):
        process = patch.object(capability, "_run_metadata", side_effect=synthetic_metadata)
        process.start()
        self.addCleanup(process.stop)

    def test_missing_or_development_capability_refuses_portable_output(self):
        for metadata in [{}, {"ugn_authorization": {"required_for_gameplay": False, "development_harness": True}}]:
            with self.subTest(metadata=metadata), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                installer, checksum = fixture(root)
                def process(command, *, cwd, env):
                    return (json.dumps(metadata).encode() if command[1:] == ["--launch-api"]
                            else synthetic_metadata(command, cwd=cwd, env=env))
                with patch.object(capability, "_run_metadata", side_effect=process), self.assertRaisesRegex(ValueError, "ownership gate"):
                    portable.build(installer, checksum, root / "out")
                self.assertFalse((root / "out").exists())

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
                self.assertEqual(archive.read(prefix + "UGN-Rust-Launcher.exe"), pe_x64())
                self.assertFalse(any(name.startswith(prefix + "compatibility-provider/") for name in archive.namelist()))
                for line in archive.read(prefix + "SHA256SUMS.txt").decode().splitlines():
                    expected, name = line.split("  ", 1)
                    self.assertEqual(portable.digest(archive.read(prefix + name)), expected)
            with self.assertRaisesRegex(ValueError, "fresh"):
                portable.build(installer, checksum, root / "first")

    def test_native_only_and_historical_provider_imports_receive_their_own_crt(self):
        native, legacy, crt = pe_x64() + b"native", pe_x64() + b"legacy", pe_x64() + b"crt"
        for historical in [False, True]:
            with self.subTest(historical=historical), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                extra = {portable.CLIENT_ALIAS: native, "horizon-client.exe": native}
                if historical:
                    extra.update({"compatibility-provider/horizon-launcher.exe": legacy,
                                  "compatibility-provider/SOURCE.txt": b"Historical provider provenance"})
                installer, checksum = fixture(root, extra=extra, legacy_alias=historical)
                runtime = root / "redist"
                runtime.mkdir()
                (runtime / "vcruntime140.dll").write_bytes(crt)
                imports = lambda data: ["vcruntime140.dll"] if data in [native, legacy] else []
                with patch.object(portable, "pe_imports", side_effect=imports), patch.object(
                    portable, "microsoft_runtime", return_value={"status": "Valid", "version": "14.51.36231.0"}
                ):
                    portable.build(installer, checksum, root / "out", runtime)
                with ZipFile(root / "out" / portable.FILENAME) as archive:
                    prefix = portable.FOLDER + "/"
                    self.assertEqual(archive.read(prefix + "vcruntime140.dll"), crt)
                    provider_crt = prefix + "compatibility-provider/vcruntime140.dll"
                    self.assertEqual(provider_crt in archive.namelist(), historical)
                    if historical:
                        self.assertEqual(archive.read(provider_crt), crt)
                    else:
                        self.assertFalse(any("compatibility-provider/" in name for name in archive.namelist()))

    def test_incomplete_historical_provider_inventory_is_refused(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            installer, checksum = fixture(root, extra={"compatibility-provider/horizon-launcher.exe": pe_x64()})
            with self.assertRaisesRegex(ValueError, "Historical provider inventory is incomplete"):
                portable.build(installer, checksum, root / "out")
            self.assertFalse((root / "out").exists())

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
