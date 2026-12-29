"""Compiled capability probes; synthetic process replies never certify a real build."""
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from zipfile import ZipFile

import ugn_public_capabilities as capability


def synthetic_metadata(command, *, cwd, env):
    """Only the metadata process boundary is substituted in archive fixtures."""
    if command[1:] == ["--json", "account"]:
        data = {"accounts": [], "gameplay_requires_owner": True, "development_harness": False,
                "sign_in_configured": True}
    elif command[1:] == ["--launch-api"]:
        data = {"ugn_authorization": {"required_for_gameplay": True, "development_harness": False}}
    else:
        raise AssertionError("Unexpected executable action in synthetic fixture")
    return json.dumps(data).encode()


def payload(extra=None):
    files = {"horizon-launcher.exe": b"synthetic launcher", "horizon-client.exe": b"synthetic native"}
    files.update(extra or {})
    content = io.BytesIO()
    with ZipFile(content, "w") as archive:
        for name, data in files.items():
            archive.writestr("payload/" + name, data)
    return ZipFile(content), {name: hashlib.sha256(data).hexdigest() for name, data in files.items()}


class PublicCapabilityTests(unittest.TestCase):
    def test_exact_metadata_commands_run_hidden_with_separate_empty_homes(self):
        seen = []

        def execute(command, **options):
            program = Path(command[0])
            self.assertEqual(program.read_bytes(), b"synthetic launcher" if "launcher" in program.name else b"synthetic native")
            self.assertEqual(options["timeout"], 30)
            self.assertEqual(options["creationflags"] & 0x08000000, 0x08000000)
            self.assertEqual(options["stdin"], subprocess.DEVNULL)
            env = options["env"]
            self.assertNotIn("HORIZON_MSA_CLIENT_ID", env)
            self.assertNotIn("HORIZON_SESSION_FILE", env)
            self.assertNotIn("UGN_FAKE_OWNER", env)
            self.assertEqual(env["HORIZON_NO_KEYCHAIN"], "1")
            self.assertEqual(env["HORIZON_TELEMETRY_URL"], "off")
            self.assertEqual(env["HORIZON_LAUNCHER_NO_SELF_UPDATE"], "1")
            self.assertEqual(env["UGN_LAUNCHER_NO_UPDATE_CHECK"], "1")
            for key in ("HORIZON_HOME", "HORIZON_LAUNCHER_HOME", "APPDATA", "LOCALAPPDATA", "HOME"):
                directory = Path(env[key])
                self.assertTrue(str(directory).isascii())
                self.assertEqual(list(directory.iterdir()), [])
            self.assertEqual(list(Path(options["cwd"]).iterdir()), [])
            options["stdout"].write(synthetic_metadata(command, cwd=options["cwd"], env=env))
            seen.append((command[1:], env["HOME"]))
            return SimpleNamespace(returncode=0)

        archive, records = payload()
        with archive, patch.dict(os.environ, {"HORIZON_MSA_CLIENT_ID": "override", "HORIZON_SESSION_FILE": "private",
                                              "UGN_FAKE_OWNER": "true"}), patch.object(capability, "WINDOWS", True), patch.object(
                capability.subprocess, "run", side_effect=execute):
            capability.probe_payload(archive, records)
        self.assertEqual([args for args, _ in seen], [["--json", "account"], ["--launch-api"]])
        self.assertNotEqual(seen[0][1], seen[1][1])
        self.assertTrue(all(not Path(home).exists() for _, home in seen))

    def test_development_missing_false_and_non_boolean_contracts_are_refused(self):
        for program in capability.PROGRAMS:
            key = "required_for_gameplay" if program == "horizon-client.exe" else "gameplay_requires_owner"
            mutations = [{}, {key: True}, {"development_harness": False},
                         {key: False, "development_harness": True},
                         *({key: value, "development_harness": False} for value in (None, 1, "true", False)),
                         *({key: True, "development_harness": value} for value in (None, 0, "false", True))]
            for metadata in mutations:
                def execute(command, *, cwd, env):
                    if Path(command[0]).name != program:
                        return synthetic_metadata(command, cwd=cwd, env=env)
                    data = {"ugn_authorization": metadata} if program == "horizon-client.exe" else metadata
                    return json.dumps(data).encode()
                archive, records = payload()
                with self.subTest(program=program, metadata=metadata), archive, patch.object(
                        capability, "_run_metadata", side_effect=execute), self.assertRaisesRegex(ValueError, "ownership gate"):
                    capability.probe_payload(archive, records)

    def test_launcher_requires_compiled_publisher_configuration_as_a_boolean(self):
        for present, value in [(False, None), (True, False), (True, None), (True, 1), (True, "true")]:
            def execute(command, *, cwd, env):
                data = json.loads(synthetic_metadata(command, cwd=cwd, env=env))
                if command[1:] == ["--json", "account"]:
                    if present:
                        data["sign_in_configured"] = value
                    else:
                        del data["sign_in_configured"]
                return json.dumps(data).encode()
            archive, records = payload()
            with self.subTest(present=present, value=value), archive, patch.object(
                    capability, "_run_metadata", side_effect=execute), self.assertRaisesRegex(ValueError, "publisher sign-in configuration"):
                capability.probe_payload(archive, records)

    def test_non_json_duplicate_and_oversized_process_output_are_refused(self):
        for output in (b"not JSON", b"[]", b"{}", b'{"gameplay_requires_owner":true,"gameplay_requires_owner":false}',
                       b"x" * (capability.MAX_OUTPUT + 1)):
            archive, records = payload()
            with self.subTest(output=output[:50]), archive, patch.object(capability, "_run_metadata", return_value=output), self.assertRaises(ValueError):
                capability.probe_payload(archive, records)

    def test_changed_inventory_or_executable_is_refused(self):
        archive, records = payload()
        records["horizon-client.exe"] = "0" * 64
        with archive, patch.object(capability, "_run_metadata") as execute, self.assertRaisesRegex(ValueError, "checksum"):
            capability.probe_payload(archive, records)
        execute.assert_not_called()

        def mutate(command, *, cwd, env):
            Path(command[0]).write_bytes(b"changed while running")
            return synthetic_metadata(command, cwd=cwd, env=env)
        archive, records = payload()
        with archive, patch.object(capability, "_run_metadata", side_effect=mutate), self.assertRaisesRegex(ValueError, "changed during"):
            capability.probe_payload(archive, records)

    def test_only_verified_crt_is_staged_before_either_executable_runs(self):
        archive, records = payload({"README.md": b"not staged", "horizon-prepare.exe": b"not executed"})
        verified = []
        def check_runtime(path):
            self.assertEqual(path.name, "vcruntime140.dll")
            self.assertEqual(path.read_bytes(), b"verified runtime fixture")
            verified.append(path.name)
        def execute(command, *, cwd, env):
            self.assertEqual(verified, ["vcruntime140.dll"])
            self.assertEqual({p.name for p in Path(command[0]).parent.iterdir()},
                             {"horizon-launcher.exe", "horizon-client.exe", "vcruntime140.dll"})
            return synthetic_metadata(command, cwd=cwd, env=env)
        with archive, patch.object(capability, "_run_metadata", side_effect=execute):
            capability.probe_payload(archive, records, {"vcruntime140.dll": b"verified runtime fixture"}, verify_runtime=check_runtime)

        archive, records = payload()
        with archive, patch.object(capability, "_run_metadata") as execute, self.assertRaisesRegex(ValueError, "signature"):
            capability.probe_payload(archive, records, {"vcruntime140.dll": b"unverified"})
        execute.assert_not_called()

    def test_failed_timed_out_and_no_windows_processes_never_pass(self):
        with patch.object(capability, "WINDOWS", False), patch.object(capability.subprocess, "run") as execute, self.assertRaisesRegex(ValueError, "requires Windows"):
            capability._run_metadata(["unused.exe"], cwd=".", env={})
        execute.assert_not_called()
        for error in (subprocess.TimeoutExpired(["unused.exe"], 30), OSError("could not execute")):
            with self.subTest(error=type(error).__name__), patch.object(capability, "WINDOWS", True), patch.object(
                    capability.subprocess, "run", side_effect=error), self.assertRaises(ValueError):
                capability._run_metadata(["unused.exe"], cwd=".", env={})
        with patch.object(capability, "WINDOWS", True), patch.object(capability.subprocess, "run", return_value=SimpleNamespace(returncode=1)), self.assertRaisesRegex(ValueError, "unsuccessfully"):
            capability._run_metadata(["unused.exe"], cwd=".", env={})


if __name__ == "__main__":
    unittest.main()
