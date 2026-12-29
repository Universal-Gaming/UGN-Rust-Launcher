"""Full-donor verification and provider-free native installer staging."""
from pathlib import Path
import tempfile
import unittest

import package_ugn_windows_installer as installer


def public_files(root, files):
    records = {}
    for name, content in files.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(content)
        records[name] = installer.digest(path)
    return records


class NativeInstallerStagingTests(unittest.TestCase):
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
