"""Full-donor verification and provider-free native installer staging."""
from pathlib import Path
import json
import tempfile
import unittest
from unittest.mock import patch

import package_ugn_windows_installer as installer
import package_ugn_portable as portable
import ugn_public_capabilities as capability
from test_ugn_public_capabilities import synthetic_metadata


def public_files(root, files):
    records = {}
    for name, content in files.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(content)
        records[name] = installer.digest(path)
    return records


class NativeInstallerStagingTests(unittest.TestCase):
    def test_public_installer_checks_actual_binary_capabilities_after_inventory_verification(self):
        from test_package_ugn_portable import fixture
        for allowed in [True, False, None]:
            with self.subTest(allowed=allowed), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                setup, checksum = fixture(root)
                def process(command, *, cwd, env):
                    if command[1:] == ["--launch-api"] and allowed is not True:
                        return json.dumps({} if allowed is None else {"ugn_authorization": {
                            "required_for_gameplay": False, "development_harness": True}}).encode()
                    return synthetic_metadata(command, cwd=cwd, env=env)
                with portable.public_archive(setup, checksum) as archive, patch.object(capability, "_run_metadata", side_effect=process):
                    inventory, _, _ = portable.verify_payload(archive)
                    if allowed:
                        installer.verify_public_authorization(archive, inventory["files"])
                    else:
                        with self.assertRaisesRegex(ValueError, "ownership gate"):
                            installer.verify_public_authorization(archive, inventory["files"])

    def test_rebuilt_native_requires_an_exact_hash_source_and_x64_binary(self):
        from test_package_ugn_portable import pe_x64
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / 'client.exe'
            path.write_bytes(pe_x64() + b'rebuilt fixture')
            checksum = installer.digest(path)
            self.assertEqual(installer.validate_native_client(path, checksum, 'a' * 40, 'a' * 40), path)
            with self.assertRaisesRegex(ValueError, 'source must match'):
                installer.validate_native_client(path, checksum, 'b' * 40, 'a' * 40)
            with self.assertRaisesRegex(ValueError, 'checksum differs'):
                installer.validate_native_client(path, '0' * 64, 'a' * 40, 'a' * 40)
            with self.assertRaisesRegex(ValueError, 'historical donor'):
                installer.validate_native_client(path, installer.GAME_HASH, 'a' * 40, 'a' * 40)
            data = bytearray(path.read_bytes())
            data[0x84:0x86] = b'\x4c\x01'
            path.write_bytes(data)
            with self.assertRaisesRegex(ValueError, 'Windows x64'):
                installer.validate_native_client(path, installer.digest(path), 'a' * 40, 'a' * 40)

    def test_full_verified_donor_retains_native_helpers_and_credits_without_provider(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            gui = public_files(root / "gui", {
                "LICENSE": b"Horizon LGPL grant", "THIRD_PARTY_NOTICES.md": b"Credits",
                "DXC-LICENSE-MS.txt": b"Graphics runtime license", "dxcompiler.dll": b"Graphics helper",
                "horizon-launcher.exe": b"Replaced old launcher",
                "compatibility-provider/horizon-launcher.exe": b"Historical second launcher",
                "compatibility-provider/SOURCE.txt": b"Historical provenance",
            })
            sdk = public_files(root / "sdk", {"horizon-prepare.exe": b"Native preparer"})
            installer.stage_runtime_files(root / "gui", gui, root / "sdk", sdk, root / "payload")
            actual = {p.relative_to(root / "payload").as_posix(): p.read_bytes()
                      for p in (root / "payload").rglob("*") if p.is_file()}
            self.assertEqual(actual, {
                "LICENSE": b"Horizon LGPL grant", "THIRD_PARTY_NOTICES.md": b"Credits",
                "DXC-LICENSE-MS.txt": b"Graphics runtime license", "dxcompiler.dll": b"Graphics helper",
                "horizon-prepare.exe": b"Native preparer",
            })

    def test_excluded_provider_corruption_still_rejects_entire_donor_before_copy(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            gui = public_files(root / "gui", {
                "LICENSE": b"Retained credit", "compatibility-provider/horizon-launcher.exe": b"Pinned provider",
            })
            (root / "gui/compatibility-provider/horizon-launcher.exe").write_bytes(b"Tampered provider")
            with self.assertRaisesRegex(ValueError, "donor checksum mismatch"):
                installer.stage_runtime_files(root / "gui", gui, root / "sdk", {}, root / "payload")
            self.assertFalse((root / "payload").exists())

    def test_provider_subtree_is_excluded_case_insensitively(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            gui = public_files(root / "gui", {"Compatibility-Provider/horizon-launcher.exe": b"Historical"})
            installer.stage_runtime_files(root / "gui", gui, root / "sdk", {}, root / "payload")
            self.assertFalse((root / "payload").exists())

    def test_private_donor_entries_are_rejected_even_when_their_hash_matches(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            gui = public_files(root / "gui", {"accounts.json": b"Private account store"})
            with self.assertRaisesRegex(ValueError, "Private state"):
                installer.stage_runtime_files(root / "gui", gui, root / "sdk", {}, root / "payload")
            self.assertFalse((root / "payload").exists())


if __name__ == "__main__":
    unittest.main()
