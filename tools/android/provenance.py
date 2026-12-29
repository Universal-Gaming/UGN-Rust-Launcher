"""Bind Android package bytes to independent native-build records; no account data."""
import json
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[2]
ABIS = ("arm64-v8a", "x86_64")
NATIVE_INPUTS = ("Cargo.toml", "Cargo.lock", ".cargo", "crates", "third_party",
                 "android/native", "packaging/ugn-worlds-version.txt",
                 "tools/android/build_native.ps1")
ASSET = "assets/ugn-build.json"
NDK_VERSION = "28.2.13676358"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def hex_value(value, length):
    return isinstance(value, str) and re.fullmatch(r"[a-f0-9]{" + str(length) + "}", value) and set(value) != {"0"}


def git_value(*arguments):
    result = subprocess.run(["git", *arguments], cwd=ROOT, capture_output=True, text=True,
                            timeout=20, check=True)
    value = result.stdout.strip()
    require(hex_value(value, 40), "Repository identity is not a full Git object ID")
    return value


def current_source():
    state = subprocess.run(["git", "status", "--porcelain", "--untracked-files=normal"],
                           cwd=ROOT, capture_output=True, text=True, timeout=20, check=True)
    require(not state.stdout.strip(), "Commit reviewed source before generating APK provenance")
    return git_value("rev-parse", "HEAD")


def native_inputs(source):
    require(hex_value(source, 40), "A full native source revision is required")
    return {name: git_value("rev-parse", source + ":" + name) for name in NATIVE_INPUTS}


def read_record(path):
    require(path.is_file() and path.stat().st_size <= 64 * 1024,
            "Missing or oversized independent native-build record")
    return json.loads(path.read_text(encoding="utf-8-sig"))


def strip_version(output):
    match = re.search(r"\bLLVM version ([0-9][A-Za-z0-9._+-]{0,63})(?:\s|$)", output)
    require(match is not None, "Cannot identify the pinned native strip tool")
    return match.group(1)


def public_transform(record):
    value = record.get("packaging_transform")
    require(isinstance(value, dict) and value.get("tool") == "llvm-strip"
            and value.get("ndk_version") == NDK_VERSION
            and value.get("arguments") == ["--strip-unneeded"],
            "Unsupported native packaging transformation")
    require(isinstance(value.get("tool_version"), str)
            and re.fullmatch(r"[0-9][A-Za-z0-9._+-]{0,63}", value["tool_version"])
            and hex_value(value.get("tool_sha256"), 64),
            "Native strip tool identity is missing")
    return {name: value[name] for name in
            ("tool", "ndk_version", "tool_version", "tool_sha256", "arguments")}


def build_manifest(app_source, version, current_inputs, record):
    require(hex_value(app_source, 40), "A full application source revision is required")
    require(record.get("schema_version") == 1 and record.get("version") == version,
            "Native-build record version is stale")
    source = record.get("native_build_source_revision")
    require(hex_value(source, 40), "Native-build source revision is missing")
    inputs = record.get("native_input_objects")
    require(isinstance(inputs, dict) and set(inputs) == set(NATIVE_INPUTS)
            and all(hex_value(v, 40) for v in inputs.values()), "Incomplete native-input identities")
    require(inputs == current_inputs, "Native Rust inputs differ from the recorded build")
    transform = public_transform(record)
    libraries = record.get("libraries")
    require(isinstance(libraries, dict) and set(libraries) == set(ABIS),
            "Both independent ABI build records are required")
    public = {}
    for abi, library in libraries.items():
        require(isinstance(library, dict) and library.get("source_revision") == source,
                "An ABI build record has a different source revision")
        require(library.get("completed") is True and library.get("exit_code") == 0
                and type(library.get("exit_code")) is int
                and library.get("private_harness") is False
                and library.get("development_harness") is False
                and library.get("profile") in {"fast", "release"},
                "A completed public native build is required")
        require(hex_value(library.get("sha256"), 64)
                and type(library.get("bytes")) is int and library["bytes"] > 0,
                "Native-build hash or size is missing")
        require(hex_value(library.get("raw_sha256"), 64)
                and type(library.get("raw_bytes")) is int
                and library["raw_bytes"] >= library["bytes"],
                "Raw native-build proof is missing")
        public[abi] = {"filename": "libugn_worlds.so", "sha256": library["sha256"],
                       "bytes": library["bytes"], "source_revision": source}
    return {"schema_version": 1, "application_id": "com.ugnstudios.worlds",
            "version": version, "app_source_revision": app_source,
            "native_build_source_revision": source, "native_input_objects": inputs,
            "native_packaging_transform": transform,
            "native_libraries": public}


def public_native_record(record, version):
    source = record.get("native_build_source_revision")
    build_manifest(source, version, record.get("native_input_objects"), record)
    fields = ("source_revision", "completed", "exit_code", "profile", "private_harness",
              "development_harness", "raw_sha256", "raw_bytes", "sha256", "bytes")
    return {"schema_version": 1, "version": version,
            "native_build_source_revision": source,
            "native_input_objects": dict(record["native_input_objects"]),
            "packaging_transform": public_transform(record),
            "libraries": {abi: {name: record["libraries"][abi][name] for name in fields}
                          for abi in ABIS}}


def verify_build_manifest(manifest, record, app_source, version, current_inputs, libraries):
    expected = build_manifest(app_source, version, current_inputs, record)
    require(manifest == expected, "APK build manifest differs from independent build evidence")
    require(set(libraries) == set(ABIS), "Public build provenance requires both native ABIs")
    for abi in ABIS:
        actual = libraries[abi]["libugn_worlds.so"]
        wanted = expected["native_libraries"][abi]
        require(actual["sha256"] == wanted["sha256"] and actual["bytes"] == wanted["bytes"],
                "Packaged native bytes differ from the recorded build for " + abi)
    return expected
