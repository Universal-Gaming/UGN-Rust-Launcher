"""Behavioral tests of trusted-donor extraction and repeatable installer output."""
from pathlib import Path
import json
import tempfile
import unittest
from unittest.mock import patch

import assemble_ugn_candidate as candidate
import package_ugn_portable as portable
import ugn_public_capabilities as capability
from test_ugn_public_capabilities import synthetic_metadata
from test_package_ugn_portable import fixture, pe_x64


class CandidateTests(unittest.TestCase):
    def setUp(self):
        process = patch.object(capability, "_run_metadata", side_effect=synthetic_metadata)
        process.start()
        self.addCleanup(process.stop)

    def test_canonical_output_refuses_ungated_launcher_despite_matching_binary_hashes(self):
        for metadata in [{}, {"gameplay_requires_owner": False, "development_harness": True}]:
            with self.subTest(metadata=metadata), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                launcher = root / "launcher.exe"
                launcher.write_bytes(pe_x64())
                setup, _ = fixture(root)
                def process(command, *, cwd, env):
                    return (json.dumps(metadata).encode() if command[1:] == ["--json", "account"]
                            else synthetic_metadata(command, cwd=cwd, env=env))
                with patch.object(capability, "_run_metadata", side_effect=process), self.assertRaisesRegex(ValueError, "ownership gate"):
                    candidate.canonical_installer(setup, launcher, root / "out.exe")
                self.assertFalse((root / "out.exe").exists())

    def test_donor_requires_the_independent_release_pin_before_creating_output(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            setup, _ = fixture(root)
            with self.assertRaisesRegex(ValueError, "expected release SHA"):
                candidate.extract_donor(setup, root / "donor")
            self.assertFalse((root / "donor").exists())

    def test_donor_source_and_version_are_bound_to_the_verified_release(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            setup, checksum = fixture(root)
            for revision, version in [("b" * 40, "0.1.0-preview.4"), ("a" * 40, "0.1.0-preview.5")]:
                with self.assertRaisesRegex(ValueError, "source/version"):
                    candidate.extract_donor(setup, root / "donor", expected_sha256=checksum,
                                            expected_revision=revision, expected_version=version)
                self.assertFalse((root / "donor").exists())

    def test_donor_extracts_only_verified_inventory_and_preserves_native_bytes(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            setup, checksum = fixture(root)
            donor = root / "donor"
            manifest = candidate.extract_donor(setup, donor, expected_sha256=checksum,
                                               expected_revision="a" * 40)
            self.assertEqual((donor / "horizon-client.exe").read_bytes(), pe_x64())
            expected_names = set(manifest["files"]) | {"SHA256SUMS.txt"}
            self.assertEqual({path.relative_to(donor).as_posix() for path in donor.rglob("*") if path.is_file()}, expected_names)
            for line in (donor / "SHA256SUMS.txt").read_text().splitlines():
                expected, name = line.split("  ", 1)
                self.assertEqual(portable.file_digest(donor / name), expected)
            with self.assertRaisesRegex(ValueError, "fresh"):
                candidate.extract_donor(setup, donor, expected_sha256=checksum, expected_revision="a" * 40)

    def test_canonical_installer_is_repeatable_and_retains_every_verified_file(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            setup, checksum = fixture(root)
            launcher = root / "launcher.exe"
            launcher.write_bytes(pe_x64() + b"\0" * 4096)
            # A real installer embeds exactly its selected launcher's bytes in its inventory.
            setup, checksum = fixture(root, extra={"horizon-launcher.exe": launcher.read_bytes()})
            for name in ["first.exe", "second.exe"]:
                candidate.canonical_installer(setup, launcher, root / name)
            self.assertEqual(portable.file_digest(root / "first.exe"), portable.file_digest(root / "second.exe"))
            with portable.public_archive(setup, checksum) as baseline, portable.public_archive(root / "first.exe", portable.file_digest(root / "first.exe")) as result:
                before, _, _ = portable.verify_payload(baseline)
                after, _, _ = portable.verify_payload(result)
                self.assertEqual(before, after)
                for entry in result.infolist():
                    self.assertEqual(entry.date_time, (2020, 1, 1, 0, 0, 0))

    def test_donor_supports_windows_paths_beyond_max_path(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            setup, checksum = fixture(root)
            donor = root / ("a" * 120) / ("b" * 120) / "donor"
            self.assertGreater(len(str(donor)), 260)
            candidate.extract_donor(setup, donor, expected_sha256=checksum, expected_revision="a" * 40)
            self.assertEqual(candidate.physical(donor / "horizon-client.exe").read_bytes(), pe_x64())
            # Keep cleanup on extended Windows paths as well.
            import shutil
            shutil.rmtree(candidate.physical(root / ("a" * 120)))

    def test_canonical_installer_refuses_a_different_launcher(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            setup, _ = fixture(root)
            launcher = root / "launcher.exe"
            launcher.write_bytes(pe_x64() + b"different")
            with self.assertRaisesRegex(ValueError, "selected new launcher"):
                candidate.canonical_installer(setup, launcher, root / "out.exe")
            self.assertFalse((root / "out.exe").exists())

    def test_new_candidate_refuses_a_second_launcher_despite_valid_inventory_hashes(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            launcher = root / "launcher.exe"
            launcher.write_bytes(pe_x64())
            setup, _ = fixture(root, extra={
                "compatibility-provider/horizon-launcher.exe": pe_x64(),
                "compatibility-provider/SOURCE.txt": b"Historical provider provenance",
            })
            with self.assertRaisesRegex(ValueError, "must not contain a compatibility provider"):
                candidate.canonical_installer(setup, launcher, root / "out.exe")
            self.assertFalse((root / "out.exe").exists())

    def test_fresh_launcher_requires_the_recorded_hash_and_x64_architecture(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "launcher.exe"
            path.write_bytes(pe_x64())
            self.assertEqual(candidate.validate_launcher(path, portable.file_digest(path)), path)
            with self.assertRaisesRegex(ValueError, "checksum"):
                candidate.validate_launcher(path, "0" * 64)
            data = bytearray(pe_x64())
            data[0x84:0x86] = b"\x4c\x01"
            path.write_bytes(data)
            with self.assertRaisesRegex(ValueError, "Windows x64"):
                candidate.validate_launcher(path, portable.file_digest(path))


if __name__ == "__main__":
    unittest.main()
