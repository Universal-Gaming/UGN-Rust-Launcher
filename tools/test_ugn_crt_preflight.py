"""Original file/probe fixtures; no real security probe, build or network."""
import json
from types import SimpleNamespace
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import package_ugn_portable as portable
import ugn_crt_preflight as preflight
from test_package_ugn_portable import pe_x64


class MicrosoftRuntimePreflight(unittest.TestCase):
    def test_verified_microsoft_compatibility_publisher_is_exact_and_still_requires_trust(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "vcruntime140.dll"
            path.write_bytes(pe_x64())
            cn = "CN=Microsoft Windows Software Compatibility Publisher"
            subject = cn + ", O=Microsoft Corporation, L=Redmond, S=Washington, C=US"
            baseline = {"status": "Valid", "subject": subject, "version": "14.52.37029.0"}
            with patch.object(portable, "os", SimpleNamespace(name="nt", environ=portable.os.environ)), patch.object(portable, "unlinked", side_effect=lambda path: path), \
                 patch.object(portable.shutil, "which", return_value="pwsh.exe"), \
                 patch.object(portable.subprocess, "check_output", return_value=json.dumps(baseline)) as probe:
                self.assertEqual(portable.microsoft_runtime(path), baseline)
                for rejected in (dict(baseline, status="NotTrusted"),
                                 dict(baseline, subject=subject.replace("O=Microsoft Corporation,", "O=Another Publisher,")),
                                 dict(baseline, subject=subject.replace(cn, cn + " Suffix"))):
                    probe.reset_mock()
                    probe.return_value = json.dumps(rejected)
                    with self.assertRaisesRegex(ValueError, "signature verification failed"):
                        portable.microsoft_runtime(path)
                    probe.assert_called_once()

    def test_diagnostic_observer_cannot_promote_the_rejected_security_result(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "vcruntime140.dll"
            path.write_bytes(pe_x64())
            metadata = {"status": "NotTrusted", "subject": "CN=Microsoft Corporation, O=Microsoft Corporation, C=US",
                        "version": "14.52.37025.0"}
            with patch.object(portable, "os", SimpleNamespace(name="nt", environ=portable.os.environ)), patch.object(portable, "unlinked", side_effect=lambda path: path), \
                 patch.object(portable.shutil, "which", return_value="pwsh.exe"), \
                 patch.object(portable.subprocess, "check_output", return_value=json.dumps(metadata)) as probe:
                with self.assertRaisesRegex(ValueError, "signature verification failed"):
                    portable.microsoft_runtime(path, diagnostic=lambda value: value.update(status="Valid"))
                probe.assert_called_once()

    def test_same_rejected_signature_is_observed_once_and_remains_rejected(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            for name in ("vcruntime140.dll", "vcruntime140_1.dll"):
                (directory / name).write_bytes(pe_x64())
            metadata = {"status": "NotTrusted", "subject": "CN=Microsoft Corporation, O=Microsoft Corporation, C=US",
                        "status_message": "Original trust failure fixture", "version": "14.52.37025.0",
                        "shell_version": "7.5.0"}
            with patch.object(portable, "os", SimpleNamespace(name="nt", environ=portable.os.environ)), patch.object(portable, "unlinked", side_effect=lambda path: path), \
                 patch.object(portable.shutil, "which", return_value="pwsh.exe"), \
                 patch.object(portable.subprocess, "check_output", return_value=json.dumps(metadata)) as probe:
                report = preflight.examine(directory)
            self.assertEqual(probe.call_count, 2)  # Exactly once per distinct file, never a shell retry.
            self.assertTrue(all(not item["accepted"] and item["status"] == "NotTrusted" for item in report))
            self.assertTrue(all(item["version"] == "14.52.37025.0" and len(item["sha256"]) == 64 for item in report))

    def test_valid_status_with_wrong_publisher_or_old_version_never_authorizes_files(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            for name in ("vcruntime140.dll", "vcruntime140_1.dll"):
                (directory / name).write_bytes(pe_x64())
            for subject, version in (("CN=Another Publisher, O=Another Publisher, C=US", "14.52.37025.0"),
                                     ("CN=Microsoft Corporation, O=Microsoft Corporation, C=US", "14.50.1.0")):
                with patch.object(portable, "os", SimpleNamespace(name="nt", environ=portable.os.environ)), patch.object(portable, "unlinked", side_effect=lambda path: path), \
                     patch.object(portable.shutil, "which", return_value="pwsh.exe"), \
                     patch.object(portable.subprocess, "check_output", return_value=json.dumps(
                         {"status": "Valid", "subject": subject, "version": version})) as probe:
                    report = preflight.examine(directory)
                    self.assertEqual(probe.call_count, 2)
                    self.assertTrue(all(not item["accepted"] and item["status"] == "Valid"
                                        and item["subject"] == subject and item["version"] == version
                                        and len(item["sha256"]) == 64 for item in report))

    def test_preflight_binds_accepted_probe_to_the_same_file_bytes(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            for name in ("vcruntime140.dll", "vcruntime140_1.dll"):
                (directory / name).write_bytes(pe_x64())
            signature = {"status": "Valid",
                         "subject": "CN=Microsoft Windows Software Compatibility Publisher, O=Microsoft Corporation, C=US",
                         "version": "14.52.37029.0", "shell_version": "7.6.11"}
            with patch.object(portable, "os", SimpleNamespace(name="nt", environ=portable.os.environ)), \
                 patch.object(portable, "unlinked", side_effect=lambda path: path), \
                 patch.object(portable.shutil, "which", return_value="pwsh.exe"), \
                 patch.object(portable.subprocess, "check_output", return_value=json.dumps(signature)) as probe:
                report = preflight.examine(directory)
                self.assertEqual(probe.call_count, 2)
                self.assertTrue(all(item["accepted"] and item["status"] == "Valid"
                                    and item["sha256"] == portable.file_digest(directory / item["file"])
                                    for item in report))

                def change_after_probe(path, diagnostic):
                    portable.microsoft_runtime(path, diagnostic=diagnostic)
                    path.write_bytes(path.read_bytes() + b"changed")

                probe.reset_mock()
                report = preflight.examine(directory, verify=change_after_probe)
                self.assertEqual(probe.call_count, 2)
                self.assertTrue(all(not item["accepted"] and item["status"] == "Valid"
                                    and item["error_type"] == "ValueError" for item in report))

    def test_selected_newest_redist_is_not_replaced_after_its_probe_fails(self):
        with tempfile.TemporaryDirectory() as temporary:
            installation = Path(temporary)
            for version in ("14.51.36231", "14.52.37025"):
                folder = installation / "VC/Redist/MSVC" / version / "x64/Microsoft.VC145.CRT"
                folder.mkdir(parents=True)
                for name in ("vcruntime140.dll", "vcruntime140_1.dll"):
                    (folder / name).write_bytes(pe_x64())
            with patch.dict(preflight.os.environ, {"ProgramFiles(x86)": temporary}), \
                 patch.object(preflight.subprocess, "check_output", return_value=json.dumps(
                     [{"installationPath": str(installation), "installationVersion": "18.0"}])):
                selected, metadata = preflight.locate_runtime()
            self.assertEqual(metadata["crt_release"], "14.52.37025")
            seen = []
            def rejected(path, diagnostic):
                seen.append(path)
                diagnostic({"status": "NotTrusted"})
                raise ValueError("Original trust rejection fixture")
            self.assertTrue(all(not item["accepted"] for item in preflight.examine(selected, verify=rejected)))
            self.assertTrue(all("14.52.37025" in path.parts for path in seen))


if __name__ == "__main__":
    unittest.main()
