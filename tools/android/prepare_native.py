#!/usr/bin/env python3
"""Stage a completed native build using the pinned strip tool; preserve raw bytes."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

from provenance import (ABIS, NATIVE_INPUTS, NDK_VERSION, ROOT, git_value,
                        native_inputs, public_transform, read_record, require, strip_version)
from verify_apk import SYSTEM_LIBRARIES, elf

TARGETS = {"arm64-v8a": "aarch64-linux-android", "x86_64": "x86_64-linux-android"}


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def inspect(data, abi):
    result = elf(data, 183 if abi == "arm64-v8a" else 62)
    require(result["activity_entry"] and result["game_entry"] and result["online_session_entry"],
            "Actual native game/session entries are missing")
    require(not set(result["needed"]) - SYSTEM_LIBRARIES,
            "Native game requires an unpackaged dependency")
    return result


def prepare(abi, metadata_path, sdk, record_path):
    metadata = read_record(metadata_path)
    require(metadata.get("abi") == abi and metadata.get("completed") is True
            and metadata.get("exit_code") == 0 and metadata.get("profile") in {"fast", "release"}
            and metadata.get("private_harness") is False
            and metadata.get("development_harness") is False,
            "A completed public native compiler record is required")
    version = (ROOT / "packaging/ugn-worlds-version.txt").read_text(encoding="utf-8").strip()
    source = metadata.get("source_revision")
    inputs = native_inputs(source)
    require(metadata.get("version") == version and metadata.get("native_input_objects") == inputs,
            "Native compiler record has stale version or source inputs")
    require(inputs == native_inputs(git_value("rev-parse", "HEAD")),
            "Current native inputs differ from the completed compiler run")
    state = subprocess.run(["git", "status", "--porcelain", "--untracked-files=normal", "--", *NATIVE_INPUTS],
                           cwd=ROOT, capture_output=True, text=True, timeout=20, check=True)
    require(not state.stdout.strip(), "Frozen native inputs have uncommitted changes")
    raw = Path(metadata["target_directory"]) / TARGETS[abi] / metadata["profile"] / "libugn_worlds.so"
    require(raw.is_file() and not raw.is_symlink() and 0 < raw.stat().st_size <= 1024 * 1024 * 1024,
            "Actual completed native library is missing or oversized")
    raw_data = raw.read_bytes()
    raw_hash = hashlib.sha256(raw_data).hexdigest()
    require(raw_hash == metadata.get("sha256") and len(raw_data) == metadata.get("bytes"),
            "Raw library differs from the completed compiler record")
    raw_inspection = inspect(raw_data, abi)
    host = "windows-x86_64" if os.name == "nt" else "linux-x86_64"
    tool = sdk / "ndk" / NDK_VERSION / "toolchains/llvm/prebuilt" / host / "bin" / ("llvm-strip.exe" if os.name == "nt" else "llvm-strip")
    require(tool.is_file(), "Pinned NDK strip tool is missing")
    completed = subprocess.run([str(tool), "--version"], capture_output=True, text=True, timeout=30, check=True)
    transform = {"tool": "llvm-strip", "ndk_version": NDK_VERSION,
                 "tool_version": strip_version(completed.stdout), "tool_sha256": digest(tool),
                 "arguments": ["--strip-unneeded"]}
    public_transform({"packaging_transform": transform})
    if record_path.exists():
        record = read_record(record_path)
        require(record.get("schema_version") == 1 and record.get("version") == version
                and record.get("native_build_source_revision") == source
                and record.get("native_input_objects") == inputs
                and record.get("packaging_transform") == transform,
                "Existing native packaging record belongs to a different build or tool")
        require(abi not in record.get("libraries", {}), "Preserve the existing ABI packaging evidence")
    else:
        record = {"schema_version": 1, "version": version, "native_build_source_revision": source,
                  "native_input_objects": inputs, "packaging_transform": transform, "libraries": {}}
    destination = ROOT / "android/app/src/main/jniLibs" / abi / "libugn_worlds.so"
    destination.parent.mkdir(parents=True, exist_ok=True)
    handle, name = tempfile.mkstemp(prefix=".ugn-stage-", suffix=".so", dir=destination.parent)
    os.close(handle)
    staged = Path(name)
    try:
        shutil.copyfile(raw, staged)
        subprocess.run([str(tool), "--strip-unneeded", str(staged)], capture_output=True,
                       timeout=180, check=True)
        data = staged.read_bytes()
        inspection = inspect(data, abi)
        require(inspection == raw_inspection, "Stripping changed required native ELF properties")
        require(digest(raw) == raw_hash and raw.stat().st_size == len(raw_data),
                "Raw native library changed during packaging")
        packaged = {"source_revision": source, "completed": True, "exit_code": 0,
                    "profile": metadata["profile"], "private_harness": False,
                    "development_harness": False,
                    "raw_sha256": raw_hash, "raw_bytes": len(raw_data),
                    "sha256": hashlib.sha256(data).hexdigest(), "bytes": len(data)}
        require(packaged["bytes"] <= packaged["raw_bytes"], "Native strip output unexpectedly grew")
        record["libraries"][abi] = packaged
        staged.replace(destination)
        record_path.parent.mkdir(parents=True, exist_ok=True)
        handle, name = tempfile.mkstemp(prefix=".ugn-record-", suffix=".json", dir=record_path.parent)
        os.close(handle)
        temporary_record = Path(name)
        try:
            temporary_record.write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
            temporary_record.replace(record_path)
        finally:
            temporary_record.unlink(missing_ok=True)
        return {"abi": abi, **packaged, "packaging_transform": transform}
    finally:
        staged.unlink(missing_ok=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--abi", choices=ABIS, required=True)
    parser.add_argument("--build-metadata", type=Path, required=True)
    parser.add_argument("--sdk-root", type=Path, required=True)
    parser.add_argument("--record", type=Path, required=True)
    args = parser.parse_args()
    record = args.record.resolve()
    require(record.is_relative_to(ROOT / ".local"), "Keep operational native-build evidence in .local")
    print(json.dumps(prepare(args.abi, args.build_metadata.resolve(), args.sdk_root.resolve(), record)))


if __name__ == "__main__":
    main()
