#!/usr/bin/env python3
"""Validate a reviewed candidate and committed manual acceptance; never publish."""
import argparse
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]
SOURCE_REPOSITORY = "Universal-Gaming/UGN-Worlds"
RELEASE_REPOSITORY = "Universal-Gaming/UGN-Launcher"
INSTALLER = "UGN-Worlds-Setup-Windows-x64.exe"
INSTALLER_ALIAS = "UGN-Worlds-Setup.exe"
PORTABLE = "UGN-Worlds-Portable.zip"
CHECKS = (
    "clean_windows_installer", "clean_windows_portable",
    "authorized_minecraft_owner_sign_in", "account_refresh", "account_logout",
    "account_switching", "resource_install", "interrupted_download_recovery",
    "game_launch", "authenticated_multiplayer", "settings_persist", "existing_data_preserved",
)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, "Duplicate JSON field")
        result[key] = value
    return result


def read_json(path):
    require(path.stat().st_size <= 2 * 1024 * 1024, "Oversized release metadata")
    result = json.loads(path.read_text(encoding="utf-8-sig"), object_pairs_hook=unique_object)
    require(isinstance(result, dict), "Release metadata must be a JSON object")
    return result


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def text(value):
    return isinstance(value, str) and bool(value.strip())


def utc(value):
    require(isinstance(value, str) and value.endswith("Z"), "Acceptance timestamps must be UTC ending in Z")
    parsed = datetime.fromisoformat(value[:-1] + "+00:00")
    require(parsed.tzinfo is not None, "Missing timestamp timezone")
    return parsed


def validate_run(run, source_revision, repository):
    require(repository == SOURCE_REPOSITORY, "Candidates must originate in the official source repository")
    require(re.fullmatch(r"[0-9a-f]{40}", source_revision or ""), "Exact candidate source SHA is required")
    require(run.get("repository", {}).get("full_name") == repository
            and run.get("head_repository", {}).get("full_name") == repository, "Candidate run repository differs")
    require(run.get("head_sha") == source_revision, "Candidate run source SHA differs")
    require(run.get("status") == "completed" and run.get("conclusion") == "success",
            "Candidate run must be completed and successful")
    require(run.get("path") == ".github/workflows/ugn-public-release.yml"
            and run.get("event") == "workflow_dispatch", "Unexpected candidate workflow or event")
    require(type(run.get("id")) is int and run["id"] > 0
            and type(run.get("run_attempt")) is int and run["run_attempt"] > 0, "Invalid candidate run identity")
    utc(run.get("updated_at"))


def verify_candidate(directory, source_revision):
    require(not directory.is_symlink() and directory.is_dir(), "Candidate directory must be real")
    source_name = "UGN-Worlds-Source-" + source_revision[:10] + ".zip"
    expected = {INSTALLER, INSTALLER_ALIAS, PORTABLE, source_name, "candidate.json", "windows.json",
                "portable.json", "RELEASE-NOTES.md", "SHA256SUMS.txt"}
    entries = list(directory.iterdir())
    require({entry.name for entry in entries} == expected, "Candidate files differ from the complete release inventory")
    require(all(entry.is_file() and not entry.is_symlink()
                and not getattr(entry.lstat(), "st_file_attributes", 0) & 0x400 for entry in entries),
            "Linked or special release artifacts are refused")
    files = {entry.name: sha256(entry) for entry in entries}
    checksum_path = directory / "SHA256SUMS.txt"
    require(checksum_path.stat().st_size < 64 * 1024, "Oversized checksum inventory")
    listed = {}
    for line in checksum_path.read_text(encoding="utf-8").splitlines():
        match = re.fullmatch(r"([0-9a-f]{64})  ([A-Za-z0-9_.-]+)", line)
        require(match is not None and match[2] not in listed, "Invalid or duplicate artifact checksum")
        listed[match[2]] = match[1]
    require(listed == {name: digest for name, digest in files.items() if name != "SHA256SUMS.txt"},
            "An artifact differs from SHA256SUMS.txt")
    require(files[INSTALLER_ALIAS] == files[INSTALLER], "Installer alias differs from canonical installer")
    candidate = read_json(directory / "candidate.json")
    windows = read_json(directory / "windows.json")
    portable = read_json(directory / "portable.json")
    version = candidate.get("version")
    require(isinstance(version, str) and re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+(?:-preview\.[0-9]+)?", version),
            "Invalid candidate version")
    for metadata in [candidate, windows, portable]:
        require(type(metadata.get("schema_version")) is int and metadata["schema_version"] == 1 and metadata.get("version") == version
                and metadata.get("source_revision") == source_revision, "Release metadata version/source differs")
    require(candidate.get("publication_ready") is False, "Packaging must not assert manual acceptance")
    core = {name: files[name] for name in [INSTALLER, INSTALLER_ALIAS, PORTABLE, source_name]}
    require(candidate.get("artifacts") == core, "Candidate artifact binding differs")
    provenance = candidate.get("binary_provenance", {}).get("horizon-launcher.exe", {})
    require(provenance.get("source_revision") == source_revision and provenance.get("rebuilt") is True
            and re.fullmatch(r"[0-9a-f]{64}", provenance.get("sha256", "")), "Missing fresh launcher provenance")
    tag = candidate.get("release_tag")
    require(isinstance(tag, str), "Missing candidate release tag")
    dated_prefix = "ugn-worlds-preview-" + version.split("-preview.")[-1] + "-"
    if tag != "ugn-worlds-v" + version:
        require(version.startswith("0.1.0-preview.") and tag.startswith(dated_prefix)
                and re.fullmatch(r"[0-9]{8}", tag[len(dated_prefix):]), "Release tag does not match version")
        datetime.strptime(tag[len(dated_prefix):], "%Y%m%d")
    release_url = "https://github.com/" + RELEASE_REPOSITORY + "/releases/tag/" + tag
    downloads = "https://github.com/" + RELEASE_REPOSITORY + "/releases/download/" + tag + "/"
    require(windows.get("filename") == INSTALLER and windows.get("platform") == "windows-x64"
            and windows.get("sha256") == files[INSTALLER] and windows.get("bytes") == (directory / INSTALLER).stat().st_size
            and windows.get("download_url") == downloads + INSTALLER and windows.get("release_url") == release_url
            and windows.get("source_url") == "https://github.com/" + SOURCE_REPOSITORY + "/tree/" + source_revision
            and windows.get("source_download_url") == downloads + source_name, "Windows release metadata differs")
    require(portable.get("filename") == PORTABLE and portable.get("platform") == "windows-x64"
            and portable.get("sha256") == files[PORTABLE] and portable.get("bytes") == (directory / PORTABLE).stat().st_size
            and portable.get("installer_sha256") == files[INSTALLER]
            and portable.get("credentials_or_worlds_packaged") is False, "Portable metadata differs")
    return {"version": version, "source_revision": source_revision, "release_tag": tag,
            "release_url": release_url, "files": files}


def validate_record(record, candidate, run):
    require(type(record.get("schema_version")) is int and record["schema_version"] == 1 and record.get("version") == candidate["version"]
            and record.get("source_revision") == candidate["source_revision"], "Acceptance version/source binding differs")
    require(type(record.get("candidate_run_id")) is int and record["candidate_run_id"] == run["id"]
            and type(record.get("candidate_run_attempt")) is int and record["candidate_run_attempt"] == run["run_attempt"],
            "Acceptance run binding differs")
    require(record.get("files") == candidate["files"], "Acceptance artifact hashes differ")
    require(text(record.get("tester")) and text(record.get("windows_environment")), "Missing actual tester/Windows environment")
    tested = utc(record.get("tested_at_utc"))
    require(utc(run["updated_at"]) <= tested <= datetime.now(timezone.utc), "Acceptance must follow the successful run and cannot be future-dated")
    checks = record.get("checks")
    require(isinstance(checks, dict) and set(checks) == set(CHECKS), "Mandatory acceptance checks are missing or unknown")
    for name in CHECKS:
        check = checks[name]
        require(isinstance(check, dict) and check.get("status") == "passed", "Manual acceptance is not passed: " + name)
        require(text(check.get("evidence")) and len(check["evidence"].strip()) >= 20, "Missing actual acceptance evidence: " + name)
        tested_artifacts = check.get("tested_artifacts")
        require(isinstance(tested_artifacts, list) and tested_artifacts
                and all(isinstance(item, str) for item in tested_artifacts)
                and len(set(tested_artifacts)) == len(tested_artifacts)
                and all(item in {INSTALLER, PORTABLE} for item in tested_artifacts), "Missing tested distribution binding: " + name)
        if name == "clean_windows_installer":
            require(INSTALLER in tested_artifacts, "Clean installer check must test the installer")
        if name == "clean_windows_portable":
            require(PORTABLE in tested_artifacts, "Clean portable check must test the portable ZIP")


def committed_record(path, source_revision, version):
    require(re.fullmatch(r"release-acceptance/[A-Za-z0-9_.-]+\.json", path)
            and PurePosixPath(path).as_posix() == path, "Use a committed release-acceptance/*.json record")
    raw = subprocess.check_output(["git", "show", "HEAD:" + path], cwd=ROOT)
    committed = json.loads(raw, object_pairs_hook=unique_object)
    require(committed == read_json(ROOT / path), "Acceptance record has uncommitted changes")
    subprocess.run(["git", "merge-base", "--is-ancestor", source_revision, "HEAD"], cwd=ROOT, check=True)
    recorded_version = subprocess.check_output(["git", "show", source_revision + ":packaging/ugn-worlds-version.txt"], cwd=ROOT, text=True).strip()
    require(recorded_version == version, "Candidate version differs from committed source")
    return committed


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--candidate", type=Path, required=True)
    parser.add_argument("--record", required=True)
    parser.add_argument("--run-metadata", type=Path, required=True)
    parser.add_argument("--source-revision", required=True)
    parser.add_argument("--repository", default=SOURCE_REPOSITORY)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    run = read_json(args.run_metadata)
    validate_run(run, args.source_revision, args.repository)
    candidate = verify_candidate(args.candidate, args.source_revision)
    record = committed_record(args.record, args.source_revision, candidate["version"])
    validate_record(record, candidate, run)
    result = dict(candidate, acceptance_record=args.record, candidate_run_id=run["id"],
                  candidate_run_attempt=run["run_attempt"], acceptance_record_validated=True)
    args.out.write_text(json.dumps(result, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    print("Validated committed acceptance for " + candidate["version"] + "; no publication performed.")


if __name__ == "__main__":
    main()
