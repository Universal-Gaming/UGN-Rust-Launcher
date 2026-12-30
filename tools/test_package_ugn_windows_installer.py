"""Full-donor verification and provider-free native installer staging."""
from pathlib import Path
from contextlib import contextmanager
import json
import shutil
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
        path = installer.physical(root / name)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(content)
        records[name] = installer.digest(path)
    return records


def preparer_source_fixture(api='0.1.1', compiler=b'original exporter compiler'):
    return {
        'crates/horizon-prepare/Cargo.toml': b'[package]\nname="horizon-prepare"\n',
        'crates/horizon-prepare/build.rs': b'original source identity builder',
        'crates/horizon-prepare/src/lib.rs': b'pub const OUTPUT_VERSION: u32 = 5;\n',
        'crates/horizon-prepare/src/launch_api.rs': ('pub const VERSION: &str = "' + api + '";\n').encode(),
        'crates/horizon-prepare/src/exporters.rs': compiler,
        installer.PARITY + '/OriginalExporter.java': b'original public Java source',
    }


@contextmanager
def source_tree():
    with tempfile.TemporaryDirectory() as temporary:
        root = installer.physical(Path(temporary))
        try:
            yield root
        finally:
            # The test's own freshly allocated tree can exceed MAX_PATH. Remove
            # only that exact tree using its Windows extended path spelling.
            if root.exists():
                assert root.samefile(temporary)
                shutil.rmtree(root)


class PowerShellSignatureTests(unittest.TestCase):
    def test_prefers_powershell7_and_drops_inherited_module_search_path(self):
        with patch.object(installer.shutil, 'which', return_value='pwsh.exe') as which, patch.object(
                installer.subprocess, 'check_output', return_value='{"status":"Valid"}') as run:
            self.assertEqual(installer.powershell_json('probe', {
                'PSModulePath': 'wrong-version-modules', 'UGN_VC_PACKAGE_FILE': 'signed.exe',
            }), {'status': 'Valid'})
        which.assert_called_once_with('pwsh.exe')
        args, kwargs = run.call_args
        self.assertEqual(args[0][0], 'pwsh.exe')
        self.assertIn("Import-Module Microsoft.PowerShell.Security -ErrorAction Stop", args[0][-1])
        self.assertIn("$ErrorActionPreference='Stop'", args[0][-1])
        self.assertEqual(kwargs['env'], {'UGN_VC_PACKAGE_FILE': 'signed.exe'})

    def test_legacy_fallback_only_when_modern_shell_is_absent(self):
        with patch.object(installer.shutil, 'which', side_effect=[None, 'powershell.exe']), patch.object(
                installer.subprocess, 'check_output', return_value='{"status":"NotSigned"}') as run:
            self.assertEqual(installer.powershell_json('probe', {'PSMODULEPATH': 'wrong'}), {'status': 'NotSigned'})
        self.assertEqual(run.call_args.args[0][0], 'powershell.exe')
        self.assertEqual(run.call_args.kwargs['env'], {})

    def test_failed_security_probe_is_not_retried_or_accepted(self):
        failure = installer.subprocess.CalledProcessError(1, 'pwsh.exe')
        with patch.object(installer.shutil, 'which', return_value='pwsh.exe'), patch.object(
                installer.subprocess, 'check_output', side_effect=failure) as run:
            with self.assertRaises(installer.subprocess.CalledProcessError):
                installer.powershell_json('probe', {})
        run.assert_called_once()

    @unittest.skipUnless(installer.os.name == 'nt', 'Windows Authenticode integration')
    def test_real_windows_security_module_and_signature_probe(self):
        # Check that the actual cmdlet works before the expensive native build.
        # The installer separately requires a valid Microsoft signature and pinned version.
        result = installer.powershell_json(
            "$file=Join-Path $env:SystemRoot 'System32\\kernel32.dll'; "
            "$s=Get-AuthenticodeSignature -LiteralPath $file; "
            "@{status=$s.Status.ToString();version=(Get-Item -LiteralPath $file).VersionInfo.FileVersion} "
            "| ConvertTo-Json -Compress", dict(installer.os.environ))
        self.assertEqual(result['status'], 'Valid')
        self.assertTrue(result['version'])


class NativeInstallerStagingTests(unittest.TestCase):
    def test_current_preparer_source_and_exact_retained_helper_provenance_are_separate(self):
        with source_tree() as root:
            old = {**preparer_source_fixture(), 'horizon-prepare.exe': b'unchanged donor preparer API0.1.1',
                   'research-lock.json': b'{"original":"public pins"}',
                   'SOURCE-REVISION.txt': ('b' * 40 + '\r\n').encode()}
            gui = public_files(root / 'gui', old)
            sdk = public_files(root / 'sdk', old)
            fresh = preparer_source_fixture('0.1.2')
            fresh['crates/horizon-prepare/src/new_current.rs'] = b'new source absent from the old inventory'
            current = public_files(root / 'current', fresh)
            payload = root / 'payload'
            with patch.object(installer, 'ROOT', root / 'current'), patch.object(
                    installer.subprocess, 'check_output', return_value='\n'.join(sorted(current))):
                installer.stage_runtime_files(root / 'gui', gui, root / 'sdk', sdk, payload)
            self.assertEqual((payload / 'horizon-prepare.exe').read_bytes(), old['horizon-prepare.exe'])
            for name, content in fresh.items():
                self.assertEqual((payload / name).read_bytes(), content, name)
            snapshot = payload / installer.RETAINED_SOURCES
            original = {name: checksum for name, checksum in gui.items()
                        if installer.runtime_source(name) or name in {'research-lock.json', 'SOURCE-REVISION.txt'}}
            for name in original:
                self.assertEqual((snapshot / name).read_bytes(), old[name], name)
            provenance = json.loads((snapshot / 'SOURCE-PROVENANCE.json').read_text())
            self.assertEqual(provenance['original_files'], original)
            self.assertEqual(provenance['current_runtime_sources'], current)
            self.assertEqual(provenance['unchanged_helper_binaries'], {'horizon-prepare.exe': gui['horizon-prepare.exe']})
            self.assertEqual(provenance['donor_payload_source_revision'], 'b' * 40)
            self.assertIs(provenance['retained_preparer_rebuilt'], False)
            self.assertEqual(provenance['retained_preparer_launch_api_from_source'], '0.1.1')
            self.assertEqual(provenance['current_preparer_launch_api_from_source'], '0.1.2')
            self.assertIn('not rebuilt from the current source', (snapshot / 'README.txt').read_text())

    def test_conflicting_original_source_inventories_reject_before_any_copy(self):
        with source_tree() as root:
            gui = public_files(root / 'gui', {'LICENSE': b'retained credit', **preparer_source_fixture()})
            sdk = public_files(root / 'sdk', preparer_source_fixture('0.1.0'))
            with patch.object(installer, 'current_runtime_sources', side_effect=AssertionError('source selected before validation')):
                with self.assertRaisesRegex(ValueError, 'Overlapping public inventories differ: crates/horizon-prepare/src/launch_api.rs'):
                    installer.stage_runtime_files(root / 'gui', gui, root / 'sdk', sdk, root / 'payload')
            self.assertFalse((root / 'payload').exists())

    def test_changed_exporter_inputs_still_reject_the_original_compiled_bundle(self):
        with source_tree() as root:
            old = {**preparer_source_fixture(), 'horizon-prepare.exe': b'unchanged donor preparer',
                   'research-lock.json': b'{"original":"public pins"}'}
            gui = public_files(root / 'gui', old)
            fresh = preparer_source_fixture('0.1.2')
            current = public_files(root / 'current', fresh)
            payload = root / 'payload'
            with patch.object(installer, 'ROOT', root / 'current'), patch.object(
                    installer.subprocess, 'check_output', return_value='\n'.join(sorted(current))):
                installer.stage_runtime_files(root / 'gui', gui, root / 'sdk', {}, payload)
            # main supplies the current pins after staging, as it does for real packages.
            (payload / 'research-lock.json').write_bytes(old['research-lock.json'])
            bundle = {'key': installer.exporter_key(payload / installer.RETAINED_SOURCES)}
            installer.verify_exporter_sources(payload, bundle)
            (payload / (installer.PARITY + '/OriginalExporter.java')).write_bytes(b'changed exporter implementation')
            with self.assertRaisesRegex(ValueError, 'current source key mismatch'):
                installer.verify_exporter_sources(payload, bundle)
            (payload / installer.RETAINED_SOURCES / 'crates/horizon-prepare/src/exporters.rs').write_bytes(b'changed retained input')
            with self.assertRaisesRegex(ValueError, 'donor source key mismatch'):
                installer.verify_exporter_sources(payload, bundle)

    def test_donor_cannot_occupy_the_generated_retained_source_namespace(self):
        with source_tree() as root:
            gui = public_files(root / 'gui', {installer.RETAINED_SOURCES + '/README.txt': b'unowned collision'})
            with self.assertRaisesRegex(ValueError, 'reserved retained-source namespace'):
                installer.stage_runtime_files(root / 'gui', gui, root / 'sdk', {}, root / 'payload')
            self.assertFalse((root / 'payload').exists())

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
