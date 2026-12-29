"""Synthetic in-memory acceptance fixtures never represent actual manual passes."""
import copy
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import verify_ugn_release_acceptance as gate

SOURCE = "a" * 40
VERSION = "0.1.0-preview.5"
TAG = "ugn-worlds-preview-5-20261228"


def write_json(path, data):
    path.write_text(json.dumps(data, sort_keys=True) + "\n", encoding="utf-8")


def checksums(directory):
    names = sorted(path for path in directory.iterdir() if path.name != "SHA256SUMS.txt")
    (directory / "SHA256SUMS.txt").write_text("".join(gate.sha256(path) + "  " + path.name + "\n" for path in names), encoding="utf-8")


def candidate_fixture(directory):
    source_name = "UGN-Worlds-Source-" + SOURCE[:10] + ".zip"
    for name, contents in {gate.INSTALLER: b"synthetic installer", gate.INSTALLER_ALIAS: b"synthetic installer",
                           gate.PORTABLE: b"synthetic portable", source_name: b"synthetic source",
                           "RELEASE-NOTES.md": b"Synthetic fixture; no real acceptance asserted."}.items():
        (directory / name).write_bytes(contents)
    files = {path.name: gate.sha256(path) for path in directory.iterdir()}
    common = {"schema_version": 1, "version": VERSION, "source_revision": SOURCE}
    downloads = "https://github.com/" + gate.RELEASE_REPOSITORY + "/releases/download/" + TAG + "/"
    write_json(directory / "windows.json", dict(common, filename=gate.INSTALLER, platform="windows-x64",
        sha256=files[gate.INSTALLER], bytes=(directory / gate.INSTALLER).stat().st_size,
        download_url=downloads + gate.INSTALLER,
        release_url="https://github.com/" + gate.RELEASE_REPOSITORY + "/releases/tag/" + TAG,
        source_url="https://github.com/" + gate.SOURCE_REPOSITORY + "/tree/" + SOURCE,
        source_download_url=downloads + source_name))
    write_json(directory / "portable.json", dict(common, filename=gate.PORTABLE, platform="windows-x64",
        sha256=files[gate.PORTABLE], bytes=(directory / gate.PORTABLE).stat().st_size,
        installer_sha256=files[gate.INSTALLER], credentials_or_worlds_packaged=False))
    write_json(directory / "candidate.json", dict(common, release_tag=TAG, publication_ready=False,
        artifacts={name: files[name] for name in [gate.INSTALLER, gate.INSTALLER_ALIAS, gate.PORTABLE, source_name]},
        binary_provenance={"horizon-launcher.exe": {"source_revision": SOURCE, "sha256": "9" * 64, "rebuilt": True}}))
    checksums(directory)
    return gate.verify_candidate(directory, SOURCE)


def run_fixture():
    return {"id": 123, "run_attempt": 1, "repository": {"full_name": gate.SOURCE_REPOSITORY},
            "head_repository": {"full_name": gate.SOURCE_REPOSITORY}, "head_sha": SOURCE,
            "path": ".github/workflows/ugn-public-release.yml", "event": "workflow_dispatch",
            "status": "completed", "conclusion": "success", "updated_at": "2026-01-01T00:00:00Z"}


def record_fixture(candidate):
    return {"schema_version": 1, "version": VERSION, "source_revision": SOURCE,
            "candidate_run_id": 123, "candidate_run_attempt": 1, "files": candidate["files"],
            "tester": "synthetic test fixture", "windows_environment": "Synthetic Windows environment fixture, not a real test",
            "tested_at_utc": "2026-01-02T00:00:00Z", "checks": {
                name: {"status": "passed", "evidence": "Synthetic unit-test fixture only; never a real manual acceptance claim.",
                       "tested_artifacts": [gate.INSTALLER, gate.PORTABLE]} for name in gate.CHECKS}}


class AcceptanceTests(unittest.TestCase):
    def test_matching_record_binds_every_artifact_and_successful_run(self):
        with tempfile.TemporaryDirectory() as temporary:
            candidate = candidate_fixture(Path(temporary))
            run = run_fixture()
            gate.validate_run(run, SOURCE, gate.SOURCE_REPOSITORY)
            gate.validate_record(record_fixture(candidate), candidate, run)

    def test_wrong_source_repository_or_unsuccessful_workflow_is_refused(self):
        for key, value in [("head_sha", "b" * 40), ("conclusion", "failure"), ("status", "in_progress"),
                           ("event", "pull_request"), ("path", ".github/workflows/other.yml"),
                           ("head_repository", {"full_name": "other/fork"})]:
            run = run_fixture()
            run[key] = value
            with self.subTest(key=key), self.assertRaises(ValueError):
                gate.validate_run(run, SOURCE, gate.SOURCE_REPOSITORY)

    def test_tampered_artifact_is_refused_even_with_coherently_rewritten_checksums(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            candidate = candidate_fixture(root)
            record = record_fixture(candidate)
            (root / "RELEASE-NOTES.md").write_text("tampered notes")
            with self.assertRaisesRegex(ValueError, "SHA256SUMS"):
                gate.verify_candidate(root, SOURCE)
            checksums(root)
            changed = gate.verify_candidate(root, SOURCE)
            with self.assertRaisesRegex(ValueError, "artifact hashes"):
                gate.validate_record(record, changed, run_fixture())

    def test_download_metadata_cannot_redirect_to_another_release_or_source(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            candidate_fixture(root)
            original = gate.read_json(root / "windows.json")
            for key, value in [("download_url", "https://example.invalid/other.exe"), ("source_revision", "b" * 40)]:
                changed = dict(original, **{key: value})
                write_json(root / "windows.json", changed)
                checksums(root)
                with self.subTest(key=key), self.assertRaises(ValueError):
                    gate.verify_candidate(root, SOURCE)

    def test_each_missing_pending_or_failed_manual_gate_blocks_publication(self):
        with tempfile.TemporaryDirectory() as temporary:
            candidate = candidate_fixture(Path(temporary))
            original = record_fixture(candidate)
            for name in gate.CHECKS:
                for state in [None, "pending", "failed", True]:
                    record = copy.deepcopy(original)
                    if state is None:
                        del record["checks"][name]
                    else:
                        record["checks"][name]["status"] = state
                    with self.subTest(name=name, state=state), self.assertRaises(ValueError):
                        gate.validate_record(record, candidate, run_fixture())

    def test_acceptance_cannot_be_reused_for_another_version_source_or_run_attempt(self):
        with tempfile.TemporaryDirectory() as temporary:
            candidate = candidate_fixture(Path(temporary))
            for key, value in [("version", "0.1.0-preview.4"), ("source_revision", "b" * 40),
                               ("candidate_run_id", 456), ("candidate_run_attempt", 2)]:
                record = dict(record_fixture(candidate), **{key: value})
                with self.subTest(key=key), self.assertRaises(ValueError):
                    gate.validate_record(record, candidate, run_fixture())

    def test_empty_evidence_or_wrong_tested_distribution_is_not_acceptance(self):
        with tempfile.TemporaryDirectory() as temporary:
            candidate = candidate_fixture(Path(temporary))
            for name, key, value in [("game_launch", "evidence", ""),
                                     ("game_launch", "tested_artifacts", []),
                                     ("clean_windows_portable", "tested_artifacts", [gate.INSTALLER]),
                                     ("clean_windows_installer", "tested_artifacts", [gate.PORTABLE])]:
                record = record_fixture(candidate)
                record["checks"][name][key] = value
                with self.subTest(name=name, key=key), self.assertRaises(ValueError):
                    gate.validate_record(record, candidate, run_fixture())

    def test_committed_record_is_required_and_working_copy_changes_are_refused(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "packaging").mkdir()
            (root / "packaging/ugn-worlds-version.txt").write_text(VERSION + "\n")
            def git(*args):
                return subprocess.check_output(["git", *args], cwd=root, stderr=subprocess.DEVNULL, text=True).strip()
            git("init", "-q")
            git("add", "packaging")
            git("-c", "user.name=Acceptance Test", "-c", "user.email=test@example.invalid", "commit", "-qm", "source fixture")
            source = git("rev-parse", "HEAD")
            (root / "release-acceptance").mkdir()
            path = root / "release-acceptance/test.json"
            write_json(path, {"fixture": True})
            git("add", "release-acceptance")
            git("-c", "user.name=Acceptance Test", "-c", "user.email=test@example.invalid", "commit", "-qm", "record fixture")
            with patch.object(gate, "ROOT", root):
                self.assertEqual(gate.committed_record("release-acceptance/test.json", source, VERSION), {"fixture": True})
                write_json(path, {"fixture": False})
                with self.assertRaisesRegex(ValueError, "uncommitted"):
                    gate.committed_record("release-acceptance/test.json", source, VERSION)


if __name__ == "__main__":
    unittest.main()
