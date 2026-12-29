#!/usr/bin/env python3
"""Export path-free native proof after checking the independent compiler outputs."""
import argparse
import json
import os
from pathlib import Path
import subprocess

from prepare_native import TARGETS, digest, inspect
from provenance import (ABIS, NATIVE_INPUTS, NDK_VERSION, ROOT, git_value, native_inputs,
                        public_native_record, public_transform, read_record, require, strip_version)


def export(record_path, metadata_paths, sdk):
    record = read_record(record_path)
    version = (ROOT / "packaging/ugn-worlds-version.txt").read_text(encoding="utf-8").strip()
    result = public_native_record(record, version)
    source = result["native_build_source_revision"]
    inputs = result["native_input_objects"]
    require(inputs == native_inputs(source) == native_inputs(git_value("rev-parse", "HEAD")),
            "Native source inputs differ from the completed compiler evidence")
    state = subprocess.run(["git", "status", "--porcelain", "--untracked-files=normal", "--", *NATIVE_INPUTS],
                           cwd=ROOT, capture_output=True, text=True, timeout=20, check=True)
    require(not state.stdout.strip(), "Frozen native inputs have uncommitted changes")
    transform = public_transform(result)
    host = "windows-x86_64" if os.name == "nt" else "linux-x86_64"
    tool = sdk / "ndk" / NDK_VERSION / "toolchains/llvm/prebuilt" / host / "bin" / ("llvm-strip.exe" if os.name == "nt" else "llvm-strip")
    require(tool.is_file() and digest(tool) == transform["tool_sha256"],
            "Pinned native packaging tool differs from the independent evidence")
    completed = subprocess.run([str(tool), "--version"], capture_output=True, text=True, timeout=30, check=True)
    require(strip_version(completed.stdout) == transform["tool_version"], "Native strip tool version differs")
    for abi in ABIS:
        metadata = read_record(metadata_paths[abi])
        proof = result["libraries"][abi]
        require(metadata.get("completed") is True and metadata.get("exit_code") == 0
                and metadata.get("private_harness") is False and metadata.get("development_harness") is False
                and metadata.get("source_revision") == source and metadata.get("abi") == abi
                and metadata.get("version") == version and metadata.get("profile") == proof["profile"]
                and metadata.get("native_input_objects") == inputs,
                "Private compiler evidence differs for " + abi)
        raw = Path(metadata["target_directory"]) / TARGETS[abi] / proof["profile"] / "libugn_worlds.so"
        staged = ROOT / "android/app/src/main/jniLibs" / abi / "libugn_worlds.so"
        require(raw.is_file() and staged.is_file() and not raw.is_symlink() and not staged.is_symlink(),
                "Actual independent native outputs are missing")
        require(raw.stat().st_size == proof["raw_bytes"] == metadata.get("bytes")
                and digest(raw) == proof["raw_sha256"] == metadata.get("sha256"),
                "Raw output differs from the successful compiler run for " + abi)
        require(staged.stat().st_size == proof["bytes"] and digest(staged) == proof["sha256"],
                "Staged output differs from the declared native transform for " + abi)
        require(inspect(raw.read_bytes(), abi) == inspect(staged.read_bytes(), abi),
                "Native ELF properties changed for " + abi)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--record", type=Path, required=True)
    parser.add_argument("--arm64-build-metadata", type=Path, required=True)
    parser.add_argument("--x86-64-build-metadata", type=Path, required=True)
    parser.add_argument("--sdk-root", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    require(not args.out.exists(), "Preserve existing public build proof")
    result = export(args.record.resolve(), {"arm64-v8a": args.arm64_build_metadata.resolve(),
                                           "x86_64": args.x86_64_build_metadata.resolve()}, args.sdk_root.resolve())
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({"native_build_source_revision": result["native_build_source_revision"],
                      "abis": list(ABIS), "private_paths_exported": False}))


if __name__ == "__main__":
    main()
