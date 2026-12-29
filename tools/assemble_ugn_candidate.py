#!/usr/bin/env python3
"""Assemble an unpublished Windows candidate from a pinned public donor and new launcher."""
import argparse
from datetime import datetime
import json
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys
import tempfile
from zipfile import ZipFile, ZipInfo, ZIP_DEFLATED

from check_imports import pe_imports, windows_allowed
from check_pe_arch import pe_machine
import package_ugn_portable as portable
from package_ugn_complete_private import GAME_HASH, PROVIDER_HASH, physical
import package_ugn_windows_installer as installer_tool

ROOT = Path(__file__).resolve().parents[1]
BASELINE_TAG = "ugn-worlds-preview-4-20261215"
BASELINE_SHA256 = "ed930a7d4cf8bb983596a696be1e81b251f40c7c69e26985844b597648628f22"
BASELINE_REVISION = "bc71cb6d40a50dfc771f8c91b190cedaab5922f6"
BASELINE_VERSION = "0.1.0-preview.4"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def extract_donor(installer, out, *, expected_sha256=BASELINE_SHA256,
                  expected_revision=BASELINE_REVISION, expected_version=BASELINE_VERSION):
    """Materialize only a fully validated public inventory, atomically in a fresh directory."""
    out = portable.unlinked(out)
    require(not physical(out).exists(), "Select a fresh donor directory")
    with portable.public_archive(installer, expected_sha256) as archive:
        manifest, _, version = portable.verify_payload(archive)
        require(manifest["source_revision"] == expected_revision and version == expected_version,
                "Pinned public donor source/version differs")
        physical(out.parent).mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(prefix=".ugn-donor-", dir=physical(out.parent)) as temporary:
            stage = Path(temporary) / "donor"
            stage.mkdir()
            for name in sorted(manifest["files"]):
                target = stage / name
                target.parent.mkdir(parents=True, exist_ok=True)
                with archive.open("payload/" + name) as source, target.open("xb") as destination:
                    shutil.copyfileobj(source, destination)
            sums = "".join(f"{checksum}  {name}\n" for name, checksum in sorted(manifest["files"].items()))
            (stage / "SHA256SUMS.txt").write_text(sums, encoding="utf-8")
            stage.rename(physical(out))
    return manifest


def validate_launcher(path, expected_sha256):
    path = portable.unlinked(path)
    require(re.fullmatch(r"[0-9a-f]{64}", expected_sha256 or ""), "Supply the new launcher SHA-256")
    require(portable.file_digest(path) == expected_sha256, "Fresh launcher checksum differs")
    contents = physical(path).read_bytes()
    require(pe_machine(contents) == 0x8664, "Fresh launcher must be Windows x64")
    require(all(windows_allowed(name) for name in pe_imports(contents)),
            "Fresh launcher must use static CRT and only Windows system imports")
    return path


def canonical_installer(original, launcher, target, runtime_directory=None):
    """Reuse the audited packager payload with fixed ZIP metadata and sorted inventory."""
    target = portable.unlinked(target)
    require(not physical(target).exists(), "Select a fresh canonical installer filename")
    with portable.public_archive(original, portable.file_digest(original)) as archive:
        manifest, _, _ = portable.verify_payload(archive)
        require(not any(name.split('/')[0].lower() == 'compatibility-provider' for name in manifest['files']),
                "New UGN candidates must not contain a compatibility provider launcher")
        require(manifest["files"]["horizon-launcher.exe"] == portable.file_digest(launcher),
                "Installer payload does not contain the selected new launcher")
        installer_tool.verify_public_authorization(archive, manifest["files"], runtime_directory)
        payload = physical(target.with_suffix(".payload.zip"))
        with ZipFile(payload, "x", ZIP_DEFLATED, compresslevel=6) as output:
            names = ["UGN-Public-Payload.json", *("payload/" + name for name in sorted(manifest["files"]))]
            for name in names:
                entry = ZipInfo(name, date_time=(2020, 1, 1, 0, 0, 0))
                entry.compress_type = ZIP_DEFLATED
                entry.create_system = 3
                entry.external_attr = 0o100644 << 16
                with output.open(entry, "w", force_zip64=True) as destination:
                    if name == "UGN-Public-Payload.json":
                        destination.write((json.dumps(manifest, indent=2, sort_keys=True) + "\n").encode())
                    else:
                        with archive.open(name) as source:
                            shutil.copyfileobj(source, destination)
        with physical(target).open("xb") as destination:
            with physical(launcher).open("rb") as source:
                shutil.copyfileobj(source, destination)
            offset = destination.tell()
            with payload.open("rb") as source:
                shutil.copyfileobj(source, destination)
            destination.write(struct.pack("<QQ", offset, payload.stat().st_size))
            destination.write(bytes.fromhex(portable.file_digest(payload)))
            destination.write(portable.MAGIC)
        payload.unlink()
    with portable.public_archive(target, portable.file_digest(target)) as archive:
        portable.verify_payload(archive)


def checked_source(revision):
    head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT.resolve(), text=True).strip()
    require(re.fullmatch(r"[0-9a-f]{40}", revision or "") and revision == head,
            "Candidate must use the exact committed HEAD")
    require(not subprocess.check_output(["git", "status", "--porcelain", "--untracked-files=no"], cwd=ROOT),
            "Commit tested source before assembling a candidate")
    subprocess.run([sys.executable, str(ROOT / "tools/check_public_tree.py")], cwd=ROOT, check=True)


def assemble(args):
    require(os.name == "nt", "Candidate assembly requires Windows for Microsoft signature checks")
    checked_source(args.source_revision)
    launcher = validate_launcher(args.launcher, args.launcher_sha256)
    native = installer_tool.validate_native_client(args.native_client, args.native_client_sha256,
                                                   args.native_source_revision, args.source_revision)
    version = (ROOT / "packaging/ugn-worlds-version.txt").read_text(encoding="utf-8").strip()
    require(re.fullmatch(r"\d+\.\d+\.\d+(?:-preview\.\d+)?", version), "Invalid committed release version")
    tag = args.release_tag or "ugn-worlds-v" + version
    dated_prefix = "ugn-worlds-preview-" + version.split("-preview.")[-1] + "-"
    if tag != "ugn-worlds-v" + version:
        require(version.startswith("0.1.0-preview.") and tag.startswith(dated_prefix)
                and re.fullmatch(r"\d{8}", tag[len(dated_prefix):]), "Release tag must match the committed version")
        datetime.strptime(tag[len(dated_prefix):], "%Y%m%d")
    out = portable.unlinked(args.out)
    require(not physical(out).exists(), "Select a fresh candidate output directory")
    physical(out.parent).mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".ugn-candidate-", dir=physical(out.parent)) as temporary:
        work = Path(temporary)
        donor = work / "donor"
        baseline = extract_donor(args.baseline_installer, donor)
        for name, checksum in {"UGN-Worlds.exe": GAME_HASH, "horizon-client.exe": GAME_HASH,
                               "compatibility-provider/horizon-launcher.exe": PROVIDER_HASH}.items():
            require(baseline["files"][name] == checksum, "Pinned native/provider binary differs: " + name)
        subprocess.run([
            sys.executable, str(ROOT / "tools/package_ugn_windows_installer.py"),
            "--launcher", str(launcher), "--public-launcher-root", str(donor),
            "--native-client", str(native), "--native-client-sha256", args.native_client_sha256,
            "--native-source-revision", args.native_source_revision,
            "--vc-runtime-dir", str(args.vc_runtime_dir),
            "--runtime-root", str(donor), "--runtime-manifest", str(donor / "SHA256SUMS.txt"),
            "--exporters", str(donor / "exporters"), "--source-revision", args.source_revision,
            "--release-tag", tag, "--out", str(work / "installer"),
        ], cwd=ROOT, check=True)
        release = work / "release"
        release.mkdir()
        setup = release / installer_tool.FILENAME
        canonical_installer(work / "installer" / installer_tool.FILENAME, launcher, setup, args.vc_runtime_dir)
        setup_alias = release / "UGN-Rust-Launcher-Setup.exe"
        shutil.copyfile(setup, setup_alias)
        setup_sha256 = portable.file_digest(setup)
        windows = json.loads((work / "installer/windows.json").read_text(encoding="utf-8"))
        windows.update(sha256=setup_sha256, bytes=setup.stat().st_size)
        (release / "windows.json").write_text(json.dumps(windows, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        portable.build(setup, setup_sha256, work / "portable", args.vc_runtime_dir)
        for name in [portable.FILENAME, "portable.json"]:
            shutil.copyfile(work / "portable" / name, release / name)
        source = release / ("UGN-Rust-Launcher-Source-" + args.source_revision[:10] + ".zip")
        with source.open("xb") as destination:
            subprocess.run(["git", "-c", "core.autocrlf=false", "-c", "core.eol=lf", "archive",
                            "--format=zip", "--prefix=UGN-Rust-Launcher-" + args.source_revision[:10] + "/",
                            args.source_revision], cwd=ROOT.resolve(), stdout=destination, check=True)
        shutil.copyfile(ROOT / "docs/ugn-release-acceptance.md", release / "RELEASE-NOTES.md")
        binaries = {
            "horizon-launcher.exe": {"sha256": args.launcher_sha256, "source_revision": args.source_revision, "rebuilt": True},
            "horizon-client.exe": {"sha256": args.native_client_sha256, "source_revision": args.native_source_revision, "rebuilt": True},
        }
        report = {"schema_version": 1, "version": version, "release_tag": tag,
                  "source_revision": args.source_revision, "publication_ready": False,
                  "manual_acceptance": "pending; packaging does not establish authorized-account or clean-Windows acceptance",
                  "baseline_release_tag": BASELINE_TAG, "baseline_installer_sha256": BASELINE_SHA256,
                  "baseline_source_revision": BASELINE_REVISION, "binary_provenance": binaries,
                  "artifacts": {path.name: portable.file_digest(path) for path in [setup, setup_alias, release / portable.FILENAME, source]}}
        (release / "candidate.json").write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        files = sorted(path for path in release.iterdir() if path.is_file())
        (release / "SHA256SUMS.txt").write_text("".join(portable.file_digest(path) + "  " + path.name + "\n" for path in files), encoding="utf-8")
        require(portable.file_digest(launcher) == args.launcher_sha256, "Launcher changed during candidate assembly")
        require(portable.file_digest(native) == args.native_client_sha256, "Native client changed during candidate assembly")
        require(not physical(out).exists(), "Candidate output appeared during assembly")
        release.rename(physical(out))
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline-installer", type=Path, required=True)
    parser.add_argument("--launcher", type=Path, required=True)
    parser.add_argument("--launcher-sha256", required=True)
    parser.add_argument("--native-client", type=Path, required=True)
    parser.add_argument("--native-client-sha256", required=True)
    parser.add_argument("--native-source-revision", required=True)
    parser.add_argument("--source-revision", required=True)
    parser.add_argument("--release-tag")
    parser.add_argument("--vc-runtime-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    print(json.dumps(assemble(parser.parse_args()), indent=2))


if __name__ == "__main__":
    main()
