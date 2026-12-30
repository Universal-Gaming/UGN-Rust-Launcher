#!/usr/bin/env python3
"""Read-only Android JRE archive inspection. This never accepts distribution provenance."""
import argparse
from datetime import date
import hashlib
import io
import json
from pathlib import Path, PurePosixPath
import posixpath
import re
import struct
import tarfile
from zipfile import ZipFile

SYSTEM = {"libc.so", "libdl.so", "libm.so", "liblog.so", "libandroid.so", "libz.so",
          "libvulkan.so", "libaaudio.so", "libOpenSLES.so", "libEGL.so", "libGLESv2.so",
          "libGLESv3.so", "libmediandk.so", "libnativewindow.so", "libjnigraphics.so"}
MACHINES = {"arm64-v8a": 183, "x86_64": 62}
MAX_TOTAL = 512 * 1024 * 1024
MAX_FILE = 256 * 1024 * 1024


def require(condition, message):
    if not condition:
        raise ValueError(message)


def relative(name):
    require(isinstance(name, str) and name and "\\" not in name and ":" not in name,
            "Unsafe runtime archive name")
    value = PurePosixPath(name)
    require(not value.is_absolute() and ".." not in value.parts, "Runtime archive escapes root")
    return value.as_posix().rstrip("/")


def read_archive(path):
    require(path.is_file() and 0 < path.stat().st_size <= 128 * 1024 * 1024,
            "Missing or oversized JRE archive")
    raw = path.read_bytes()
    digest = hashlib.sha256(raw).hexdigest()
    if raw.startswith(b"PK"):
        with ZipFile(io.BytesIO(raw)) as archive:
            files = [item for item in archive.infolist() if not item.is_dir()]
            require(len(files) == 1 and files[0].filename.endswith(".tar.xz")
                    and files[0].file_size <= 128 * 1024 * 1024,
                    "Expected one bounded JRE tarball in the workflow artifact")
            relative(files[0].filename)
            raw = archive.read(files[0])
    files, links, names, total = {}, {}, set(), 0
    with tarfile.open(fileobj=io.BytesIO(raw), mode="r:*") as archive:
        for member in archive:
            name = relative(member.name)
            if name == "." and member.isdir():
                continue
            require(name.casefold() not in names, "Duplicate runtime archive entry")
            names.add(name.casefold())
            require(len(names) <= 20000, "Too many runtime archive entries")
            if member.isdir():
                continue
            if member.issym() or member.islnk():
                require(not PurePosixPath(member.linkname).is_absolute()
                        and "\\" not in member.linkname and ":" not in member.linkname,
                        "Unsafe runtime link")
                target = posixpath.normpath(posixpath.join(posixpath.dirname(name), member.linkname)
                                            if member.issym() else member.linkname)
                links[name] = relative(target)
                continue
            require(member.isfile() and 0 <= member.size <= MAX_FILE, "Unsupported runtime entry")
            total += member.size
            require(total <= MAX_TOTAL, "Runtime archive expands beyond limit")
            stream = archive.extractfile(member)
            require(stream is not None, "Runtime file is unreadable")
            data = stream.read(MAX_FILE + 1)
            require(len(data) == member.size, "Runtime archive size differs")
            files[name] = data
    return files, links, digest


def elf_info(data, machine):
    require(len(data) >= 64 and data[:7] == b"\x7fELF\x02\x01\x01", "Not ELF64 little-endian")
    elf_type, actual_machine = struct.unpack_from("<HH", data, 16)
    require(elf_type in {2, 3} and actual_machine == machine, "Wrong Android ELF type or ABI")
    start = struct.unpack_from("<Q", data, 32)[0]
    size, count = struct.unpack_from("<HH", data, 54)
    require(size >= 56 and 0 < count <= 1024 and start + size * count <= len(data),
            "Invalid ELF program table")
    parts = [struct.unpack_from("<IIQQQQQQ", data, start + index * size) for index in range(count)]
    loads = [part for part in parts if part[0] == 1]
    require(loads and all(part[2] + part[5] <= len(data) for part in loads), "Invalid ELF load segment")
    aligned = all(part[7] >= 16384 and part[2] % 16384 == part[3] % 16384 for part in loads)
    writable_executable = any(part[1] & 3 == 3 for part in loads)
    executable_stack = any(part[0] == 0x6474E551 and part[1] & 1 for part in parts)
    needed = []
    dynamic = next((part for part in parts if part[0] == 2), None)
    if dynamic:
        require(dynamic[2] + dynamic[5] <= len(data), "Invalid ELF dynamic section")
        entries = [struct.unpack_from("<qQ", data, pos)
                   for pos in range(dynamic[2], dynamic[2] + dynamic[5] - 15, 16)]
        address = next((value for tag, value in entries if tag == 5), None)
        length = next((value for tag, value in entries if tag == 10), None)
        require(address is not None and length and length <= len(data), "Invalid ELF string table")
        segment = next((part for part in loads if part[3] <= address < part[3] + part[5]), None)
        require(segment is not None, "Unmapped ELF string table")
        begin = segment[2] + address - segment[3]
        require(begin + length <= len(data), "ELF string table exceeds file")
        strings = data[begin:begin + length]
        for tag, value in entries:
            if tag == 1:
                require(value < len(strings), "Invalid ELF dependency offset")
                end = strings.find(b"\0", value)
                require(end >= value, "Unterminated ELF dependency")
                needed.append(strings[value:end].decode("ascii"))
    return {"machine": machine, "elf_type": elf_type, "position_independent": elf_type == 3,
            "page_alignments": [part[7] for part in loads],
            "supports_16k": aligned, "writable_executable": writable_executable,
            "executable_stack": executable_stack, "needed": needed}


def inspect(files, links, abi, today=None):
    require(abi in MACHINES, "Unsupported runtime ABI")
    require("release" in files and "bin/java" in files and "lib/modules" in files,
            "Runtime release, executable or module image missing")
    release = dict(re.findall(r'^([A-Z_]+)="([^"]*)"', files["release"].decode("utf-8"), re.M))
    public_release = {key: release.get(key) for key in ("JAVA_VERSION", "JAVA_VERSION_DATE", "SOURCE", "OS_ARCH")}
    require(re.fullmatch(r"25(?:\.[0-9]+){0,4}", release.get("JAVA_VERSION", "")), "Expected Java25 runtime")
    failures, native, basenames, dependencies = [], {}, {}, set()
    released = date.fromisoformat(release["JAVA_VERSION_DATE"]) <= (today or date.today())
    if not released:
        failures.append("Runtime release date is in the future")
    for name, data in files.items():
        if not data.startswith(b"\x7fELF"):
            continue
        basename = PurePosixPath(name).name
        require(basename not in basenames or files[basenames[basename]] == data,
                "Different code shares a native basename")
        basenames[basename] = name
        summary = {"bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()}
        try:
            info = elf_info(data, MACHINES[abi])
        except ValueError as error:
            failures.append("Invalid ELF: " + name + ": " + str(error))
            native[name] = {**summary, "inspection_error": str(error)}
            continue
        dependencies.update(info["needed"])
        if not info["position_independent"]:
            failures.append("Non-PIE executable: " + name)
        if not info["supports_16k"]:
            failures.append("Non-16KiB ELF: " + name)
        if info["writable_executable"] or info["executable_stack"]:
            failures.append("Executable writable segment/stack: " + name)
        native[name] = {**summary, **info}
    require("bin/java" in native and any(name.endswith("/libjvm.so") for name in native)
            and any(name.endswith("/libjli.so") for name in native), "Actual JDK launcher/VM/JLI code missing")
    for name, target in links.items():
        require(target in files or target in links, "Runtime link target missing")
    missing = sorted(dependencies - SYSTEM - basenames.keys())
    failures.extend("Unbundled non-system dependency: " + name for name in missing)
    return {"schema_version": 1, "abi": abi, "runtime_release": public_release,
            "native_files": native, "regular_file_count": len(files), "link_count": len(links),
            "unbundled_non_system_dependencies": missing, "failures": failures,
            "acceptable_for_16k_compatibility_smoke": not failures,
            "distribution_ready": False,
            "note": "Inspection alone is not completed pinned-source build/licensing proof."}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", type=Path, required=True)
    parser.add_argument("--abi", choices=tuple(MACHINES), required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    require(not args.out.exists(), "Preserve existing inspection evidence")
    files, links, digest = read_archive(args.archive)
    report = inspect(files, links, args.abi)
    report["archive_sha256"] = digest
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({key: report[key] for key in ("abi", "runtime_release", "failures",
                      "acceptable_for_16k_compatibility_smoke", "distribution_ready")}))
    return 0 if report["acceptable_for_16k_compatibility_smoke"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
