#!/usr/bin/env python3
"""Observe the real packaging CRT trust decision before expensive compilation.

This never installs software, fetches a DLL, changes trust, selects an older
version after rejection, or retries a failed security probe in another shell.
Only public Microsoft file/certificate and hosted-runner build metadata is output.
"""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess

import package_ugn_portable as portable


def locate_runtime():
    vswhere = Path(os.environ["ProgramFiles(x86)"]) / "Microsoft Visual Studio/Installer/vswhere.exe"
    instances = json.loads(subprocess.check_output([
        str(vswhere), "-latest", "-products", "*", "-requires",
        "Microsoft.VisualStudio.Component.VC.Tools.x86.x64", "-format", "json", "-utf8",
    ], encoding="utf-8"))
    portable.require(len(instances) == 1, "One latest licensed Visual Studio installation is required")
    instance = instances[0]
    installation = portable.unlinked(instance["installationPath"])
    redist = installation / "VC/Redist/MSVC"
    versions = sorted((path for path in redist.iterdir()
                       if path.is_dir() and re.fullmatch(r"\d+\.\d+\.\d+", path.name)),
                      key=lambda path: tuple(map(int, path.name.split("."))), reverse=True)
    for version in versions:
        x64 = version / "x64"
        if not x64.is_dir():
            continue
        candidates = sorted(path for path in x64.glob("Microsoft.VC*.CRT") if path.is_dir())
        if candidates:
            selected = portable.unlinked(candidates[0])
            return selected, {"visual_studio_version": instance.get("installationVersion"),
                              "crt_release": version.name,
                              "redist_relative_directory": selected.relative_to(installation).as_posix()}
    raise ValueError("Licensed x64 Microsoft.VC*.CRT redistributable directory is unavailable")


def examine(directory, *, verify=None):
    verify = portable.microsoft_runtime if verify is None else verify
    files = sorted((path for path in directory.iterdir() if path.is_file() and portable.CRT.fullmatch(path.name)),
                   key=lambda path: path.name.lower())
    names = [path.name.lower() for path in files]
    portable.require(len(set(names)) == len(names) and {"vcruntime140.dll", "vcruntime140_1.dll"} <= set(names),
                     "The selected x64 runtime directory lacks the required runtime files")
    records = []
    for path in files:
        record = {"file": path.name, "accepted": False}
        def observed(signature):
            # Project known public fields only; no environment or shell dump.
            record.update({key: signature.get(key) for key in
                           ("status", "subject", "status_message", "version", "shell_version")})
        try:
            record["sha256"] = portable.file_digest(path)
            verify(path, diagnostic=observed)
            portable.require(portable.file_digest(path) == record["sha256"], "Runtime file changed during verification")
            record["accepted"] = True
        except (ValueError, OSError, subprocess.SubprocessError, KeyError, TypeError) as error:
            record["error_type"] = type(error).__name__
        records.append(record)
    return records


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--diagnostic", action="store_true",
                        help="Record the same enforced trust checks, without authorizing a candidate directory")
    parser.add_argument("--github-env", type=Path)
    args = parser.parse_args()
    portable.require(os.name == "nt", "The actual CRT probe requires Windows")
    portable.require(not args.out.exists(), "Preserve the earlier signature report")
    report = {"schema_version": 1, "probe_completed": False, "all_valid": False,
              "source_revision": os.environ.get("GITHUB_SHA"),
              "mode": "diagnostic" if args.diagnostic else "candidate-preflight",
              "runner_image": {key: os.environ.get(key) for key in ("ImageOS", "ImageVersion")},
              "files": [], "candidate_directory_authorized": False}
    try:
        directory, selection = locate_runtime()
        report["selection"] = selection
        report["files"] = examine(directory)
        report["probe_completed"] = True
        report["all_valid"] = all(record["accepted"] for record in report["files"])
        if report["all_valid"] and not args.diagnostic and args.github_env is not None:
            value = str(directory)
            portable.require("\n" not in value and "\r" not in value, "Invalid Actions environment value")
            with args.github_env.open("a", encoding="utf-8") as stream:
                stream.write("UGN_CRT_DIRECTORY=" + value + "\n")
            report["candidate_directory_authorized"] = True
    except (ValueError, OSError, subprocess.SubprocessError, KeyError, TypeError) as error:
        report["error_type"] = type(error).__name__
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    print(json.dumps(report, sort_keys=True))
    # A diagnostic never turns a rejected signature into a successful trust gate.
    return 0 if report["probe_completed"] and report["all_valid"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
