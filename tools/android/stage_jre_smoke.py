#!/usr/bin/env python3
"""Stage an inspected JRE for the disposable, offline Android runtime fixture.

This is deliberately separate from the player APK and never grants distribution
provenance. All ELF bytes go into APK-installed read-only jniLibs, not writable
assets. The runtime home contains only data and links to installed code.
"""
import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import struct
import subprocess
import tempfile

try:
    from .jre_inventory import inspect, read_archive, relative, require
except ImportError:  # Direct command-line invocation.
    from jre_inventory import inspect, read_archive, relative, require

ROOT = Path(__file__).resolve().parents[2]
FIXTURE = ROOT / "tools/android/runtime-smoke/fixture/UgnRuntimeFixture.java"
CLASS = "dev/ugnstudios/probe/UgnRuntimeFixture.class"


def resolve_files(files, links):
    """Resolve bounded archive links without following host filesystem links."""
    result = dict(files)
    for name in links:
        target, seen = name, set()
        while target in links:
            require(target not in seen and len(seen) < 64, "Cyclic or excessive runtime links")
            seen.add(target)
            target = links[target]
        require(target in files, "Runtime link does not name a regular file")
        result[name] = files[target]
    return result


def compile_fixture(javac, output):
    version = subprocess.run([str(javac), "-J-Xmx256m", "-version"], check=True, text=True,
                             capture_output=True, timeout=15)
    require(re.match(r"javac 25(?:[. +\-]|$)", version.stdout.strip()), "Use a real host JDK25 javac")
    subprocess.run([str(javac), "-J-Xmx256m", "--release", "25", "-encoding", "UTF-8", "-d", str(output), str(FIXTURE)],
                   check=True, capture_output=True, timeout=60)
    data = (output / CLASS).read_bytes()
    require(len(data) > 8 and data[:4] == b"\xca\xfe\xba\xbe"
            and struct.unpack_from(">H", data, 6)[0] == 69, "Fixture is not actual Java25 bytecode")
    # Nested record class files are needed by the real fixture too.
    classes = {path.relative_to(output).as_posix(): path.read_bytes() for path in output.rglob("*.class")}
    require(CLASS in classes and all(name.startswith("dev/ugnstudios/probe/") for name in classes),
            "Unexpected fixture compiler output")
    return classes


def stage(files, links, abi, archive_sha256, classes, output):
    require(not output.exists(), "Preserve existing smoke payload")
    report = inspect(files, links, abi)
    require(report["acceptable_for_16k_compatibility_smoke"],
            "Runtime failed the released/ABI/dependency/16KiB inspection")
    require(CLASS in classes and 0 < len(classes) <= 16
            and all(relative(name).startswith("dev/ugnstudios/probe/") and name.endswith(".class")
                    and 8 < len(data) <= 1024 * 1024 and data[:4] == b"\xca\xfe\xba\xbe"
                    and struct.unpack_from(">H", data, 6)[0] == 69 for name, data in classes.items()),
            "Invalid Java25 fixture inventory")
    all_files = resolve_files(files, links)
    for name in all_files:
        require(relative(name) == name, "Noncanonical runtime file name")
    native_names, installed_bytes = {}, {}
    data_entries, native_entries = [], []
    for name, data in sorted(all_files.items()):
        if data.startswith(b"\x7fELF"):
            base = PurePosixPath(name).name
            installed = base if re.fullmatch(r"lib[A-Za-z0-9_+.=-]+\.so", base) else (
                "libugn_jre_" + re.sub(r"[^A-Za-z0-9_]", "_", name) + ".so")
            require(installed not in installed_bytes or installed_bytes[installed] == data,
                    "Runtime native installation name collision")
            installed_bytes[installed] = data
            native_names[name] = installed
            native_entries.append({"path": name, "installed_name": installed,
                                   "sha256": hashlib.sha256(data).hexdigest(), "bytes": len(data)})
        else:
            data_entries.append({"path": name, "asset": "runtime-probe/data/" + name,
                                 "sha256": hashlib.sha256(data).hexdigest(), "bytes": len(data)})
    require("bin/java" in native_names, "Actual installed Java executable missing")
    # Preflight every output name before creating files; no partial payload on a refusal.
    require(not any(name.startswith("classes/") for name in all_files), "Runtime collides with fixture classes")
    for item in data_entries:
        destination = output / "assets" / item["asset"]
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_bytes(all_files[item["path"]])
    for name, data in installed_bytes.items():
        destination = output / "jniLibs" / abi / name
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_bytes(data)
    class_entries = []
    for name, data in sorted(classes.items()):
        asset = "runtime-probe/classes/" + name
        destination = output / "assets" / asset
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_bytes(data)
        class_entries.append({"path": "classes/" + name, "asset": asset,
                              "sha256": hashlib.sha256(data).hexdigest(), "bytes": len(data)})
    manifest = {"schema_version": 1, "compatibility_only": True, "trusted_for_distribution": False,
                "abi": abi, "archive_sha256": archive_sha256, "runtime_release": report["runtime_release"],
                "launcher": native_names["bin/java"], "data_files": data_entries,
                "native_files": native_entries, "fixture_files": class_entries,
                "authentication_requested": False, "game_assets_used": False}
    (output / "assets/runtime-probe/manifest.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    return manifest


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", type=Path, required=True)
    parser.add_argument("--abi", choices=("arm64-v8a", "x86_64"), required=True)
    parser.add_argument("--javac", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    files, links, digest = read_archive(args.archive)
    # Refuse unsupported binaries before even invoking host javac.
    require(inspect(files, links, args.abi)["acceptable_for_16k_compatibility_smoke"], "Runtime inspection failed")
    with tempfile.TemporaryDirectory(prefix="ugn-java25-fixture-") as directory:
        classes = compile_fixture(args.javac, Path(directory))
    manifest = stage(files, links, args.abi, digest, classes, args.out)
    print(json.dumps({key: manifest[key] for key in ("abi", "archive_sha256", "compatibility_only", "trusted_for_distribution")}))


if __name__ == "__main__":
    main()
