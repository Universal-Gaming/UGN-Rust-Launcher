#!/usr/bin/env python3
"""Create a public portable ZIP from an independently verified UGN Windows installer.

Only the installer's exact public inventory and signed app-local Microsoft CRT
redistributables enter the ZIP. No installed profile or prepared game data is read.
"""
import argparse
import hashlib
import io
import json
import os
from pathlib import Path, PurePosixPath
import re
import shutil
import struct
import subprocess
import tempfile
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

from check_imports import pe_imports, windows_allowed
from check_pe_arch import pe_machine
from ugn_public_capabilities import probe_payload

MAGIC = b"UGN-WORLDS-SETUP-V1\0"
FOOTER = 48 + len(MAGIC)
MAX_ARCHIVE = 512 * 1024 * 1024
MAX_EXPANDED = 2 * 1024 * 1024 * 1024
# The pinned native game was compiled with MSVC 14.51.36231.
MIN_CRT_VERSION = (14, 51, 36231, 0)
FOLDER = "UGN-Rust-Launcher"
FILENAME = "UGN-Rust-Launcher-Portable.zip"
CLIENT_ALIAS = "UGN-Rust-Launcher-Client.exe"
LEGACY_CLIENT_ALIAS = "UGN-Worlds.exe"
REQUIRED = {
    "horizon-launcher.exe", CLIENT_ALIAS, "horizon-client.exe",
    "horizon-prepare.exe", "research-lock.json", "LICENSE",
    "UGN-LAUNCHER-VERSION.txt",
}
LEGACY_PROVIDER = {"compatibility-provider/horizon-launcher.exe", "compatibility-provider/SOURCE.txt"}
PRIVATE = {
    ".local", ".git", ".aws", ".secrets", ".env", ".msa-client-id",
    "accounts.json", "secrets.json", "credentials.json", "tokens.json",
    "saves", "worlds", "account-session.lock", "ugn-online-provider.json",
    "ugn-online-provider.template.json",
}
GENERATED = {"UGN-Public-Payload.json", "UGN-Portable-Manifest.json", "SHA256SUMS.txt", "README-PORTABLE.txt", "LICENSES/MICROSOFT-VC-RUNTIME.txt"}
CRT = re.compile(r"(?:vcruntime140(?:_1|_threads)?|msvcp140(?:_1|_2|_atomic_wait|_codecvt_ids)?|concrt140)\.dll", re.I)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def file_digest(path):
    with Path(path).open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def safe_name(name):
    require(isinstance(name, str) and 0 < len(name) <= 220, "Invalid public path")
    require(not any(c in name for c in "\\:\0<>\"|?*") and not any(ord(c) < 32 for c in name), "Unsafe public path")
    path = PurePosixPath(name)
    require(not path.is_absolute() and path.as_posix() == name, "Noncanonical public path")
    for part in name.split("/"):
        stem = part.lower().split(".")[0]
        require(part and part not in {".", ".."} and not part.endswith((" ", ".")), "Unsafe public path component")
        require(part.lower() not in PRIVATE, "Private state refused from public package")
        require(stem not in {"con", "prn", "aux", "nul"} and not re.fullmatch(r"(?:com|lpt)[1-9]", stem), "Reserved Windows path")
    return name


def unlinked(path):
    """Check existing ancestors before resolve() can hide a junction or symlink."""
    path = Path(os.path.abspath(path))
    for item in [path, *path.parents]:
        try:
            metadata = item.lstat()
        except FileNotFoundError:
            continue
        require(not item.is_symlink() and not getattr(metadata, "st_file_attributes", 0) & 0x400,
                "Linked package input/output refused")
    return path


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, "Duplicate JSON member in public inventory")
        result[key] = value
    return result


def public_archive(installer, expected_sha256):
    installer = unlinked(installer)
    require(re.fullmatch(r"[0-9a-f]{64}", expected_sha256 or ""), "Supply the independently verified installer SHA-256")
    require(file_digest(installer) == expected_sha256, "Installer differs from the expected release SHA-256")
    with installer.open("rb") as source:
        length = source.seek(0, io.SEEK_END)
        require(length >= FOOTER, "Installer is truncated")
        source.seek(-FOOTER, io.SEEK_END)
        footer = source.read(FOOTER)
        require(footer.endswith(MAGIC), "Installer has no supported public payload")
        offset, size = struct.unpack("<QQ", footer[:16])
        require(offset >= 4096 and 0 < size <= MAX_ARCHIVE and offset + size + FOOTER == length,
                "Installer payload footer is incomplete or oversized")
        source.seek(offset)
        data = source.read(size)
        require(len(data) == size and hashlib.sha256(data).digest() == footer[16:48], "Installer payload checksum failed")
    return ZipFile(io.BytesIO(data))


def verify_payload(archive):
    entries = archive.infolist()
    require(0 < len(entries) <= 10_000, "Unexpected public payload file count")
    names, expanded = {}, 0
    for entry in entries:
        name = safe_name(entry.filename)
        require(name == "UGN-Public-Payload.json" or name.startswith("payload/"), "Unexpected public payload entry")
        require(not entry.is_dir() and not entry.flag_bits & 1, "Directories/encrypted entries refused")
        mode = entry.external_attr >> 16
        require(mode & 0o170000 in {0, 0o100000}, "Linked or special ZIP entries refused")
        require(name.lower() not in names, "Duplicate/case-aliased ZIP entry")
        require(entry.file_size <= 256 * 1024 * 1024, "Oversized public payload file")
        expanded += entry.file_size
        require(expanded <= MAX_EXPANDED, "Public payload exceeds expanded size limit")
        names[name.lower()] = entry
    manifest_entry = names.get("ugn-public-payload.json")
    require(manifest_entry is not None and manifest_entry.file_size <= 2 * 1024 * 1024, "Missing or oversized public inventory")
    raw_manifest = archive.read(manifest_entry)
    manifest = json.loads(raw_manifest, object_pairs_hook=unique_object)
    require(isinstance(manifest, dict) and set(manifest) == {"version", "source_revision", "files"}
            and type(manifest["version"]) is int and manifest["version"] == 1, "Unsupported public inventory schema")
    require(isinstance(manifest["source_revision"], str) and re.fullmatch(r"[0-9a-f]{40}", manifest["source_revision"]), "Missing exact payload source revision")
    files = manifest["files"]
    require(isinstance(files, dict) and (REQUIRED - {CLIENT_ALIAS}) <= files.keys()
            and (CLIENT_ALIAS in files or LEGACY_CLIENT_ALIAS in files), "Public payload is incomplete")
    if any(name.split('/')[0].lower() == 'compatibility-provider' for name in files):
        require(LEGACY_PROVIDER <= files.keys(), "Historical provider inventory is incomplete")
    require(all(isinstance(v, str) and re.fullmatch(r"[0-9a-f]{64}", v) for v in files.values()), "Invalid public inventory checksum")
    require(len(files) + 1 == len(entries), "Public inventory and ZIP counts differ")
    normalized = set()
    for name, expected in files.items():
        safe_name(name)
        require(name.lower() not in normalized and name.lower() not in {v.lower() for v in GENERATED}, "Case-aliased or reserved public inventory entry")
        normalized.add(name.lower())
        entry = names.get(("payload/" + name).lower())
        require(entry is not None and entry.filename == "payload/" + name, "Public inventory file is absent or aliased")
        with archive.open(entry) as stream:
            actual = hashlib.file_digest(stream, "sha256").hexdigest()
        require(actual == expected, "Public payload file checksum failed: " + name)
    require(all(files[name] == files["horizon-client.exe"] for name in [CLIENT_ALIAS, LEGACY_CLIENT_ALIAS] if name in files),
            "Native game aliases differ")
    version = archive.read("payload/UGN-LAUNCHER-VERSION.txt").decode("utf-8").strip()
    require(re.fullmatch(r"\d+\.\d+\.\d+(?:-preview\.\d+)?", version), "Invalid payload release version")
    return manifest, raw_manifest, version


def microsoft_runtime(path, diagnostic=None):
    path = unlinked(path)
    require(os.name == "nt" and path.is_file(), "A Windows Microsoft CRT redistributable file is required")
    require(pe_machine(path.read_bytes()) == 0x8664, "Microsoft CRT must be x64")
    environment = dict(os.environ, UGN_CRT_PACKAGE_FILE=str(path))
    shell = shutil.which("pwsh.exe") or shutil.which("powershell.exe")
    require(shell, "PowerShell is required for Microsoft CRT verification")
    signature = json.loads(subprocess.check_output([
        shell, "-NoProfile", "-NonInteractive", "-Command",
        "$ErrorActionPreference='Stop'; $s=Get-AuthenticodeSignature -LiteralPath $env:UGN_CRT_PACKAGE_FILE; "
        "@{status=$s.Status.ToString();subject=$s.SignerCertificate.Subject;status_message=$s.StatusMessage;"
        "shell_version=$PSVersionTable.PSVersion.ToString();"
        "version=(Get-Item -LiteralPath $env:UGN_CRT_PACKAGE_FILE).VersionInfo.FileVersion} | ConvertTo-Json -Compress",
    ], env=environment, text=True))
    if diagnostic is not None:
        diagnostic(dict(signature))  # Observation cannot mutate the enforced result.
    require(signature["status"] == "Valid" and isinstance(signature["subject"], str)
            and "O=Microsoft Corporation," in signature["subject"]
            and any(publisher in signature["subject"] for publisher in [
                "CN=Microsoft Corporation,", "CN=Microsoft Windows,",
                "CN=Microsoft Windows Software Compatibility Publisher,",
            ]),
            "Microsoft CRT signature verification failed")
    require(re.fullmatch(r"\d+\.\d+\.\d+\.\d+", signature["version"])
            and tuple(map(int, signature["version"].split("."))) >= MIN_CRT_VERSION,
            "Microsoft CRT predates the verified native game compiler")
    return signature


def app_local_runtime(archive, files, runtime_directory):
    """Resolve non-system PE imports beside each binary, including CRT dependencies."""
    additions, runtime_metadata = {}, {}
    existing = {name.lower() for name in files}
    supplied = {} if runtime_directory is None else {
        item.name.lower(): item for item in unlinked(runtime_directory).iterdir()
        if item.is_file() and CRT.fullmatch(item.name)
    }
    queue = [name for name in files
             if name.lower().endswith((".exe", ".dll")) and not name.startswith("prerequisites/")]
    processed = set()
    while queue:
        name = queue.pop()
        if name.lower() in processed:
            continue
        processed.add(name.lower())
        data = additions[name] if name in additions else archive.read("payload/" + name)
        require(pe_machine(data) == 0x8664, "Portable program/runtime must be x64: " + name)
        directory = PurePosixPath(name).parent
        for dependency in pe_imports(data):
            if windows_allowed(dependency):
                continue
            dependency = dependency.lower()
            local = (directory / dependency).as_posix()
            if local in existing or local in additions:
                continue
            require(CRT.fullmatch(dependency) is not None and dependency in supplied,
                    "Missing app-local runtime: " + local + "; pass --vc-runtime-dir with the licensed x64 Microsoft.VC*.CRT redistributable folder")
            source = supplied[dependency]
            if dependency not in runtime_metadata:
                runtime_metadata[dependency] = microsoft_runtime(source)
            contents = source.read_bytes()
            additions[local] = contents
            queue.append(local)
    return additions, runtime_metadata


def zip_info(name):
    item = ZipInfo(FOLDER + "/" + name, date_time=(2020, 1, 1, 0, 0, 0))
    item.compress_type = ZIP_DEFLATED
    item.create_system = 3
    item.external_attr = 0o100644 << 16
    return item


def build(installer, expected_sha256, out, runtime_directory=None):
    out = unlinked(out)
    require(not out.exists(), "Select a fresh portable output directory")
    with public_archive(installer, expected_sha256) as source:
        manifest, raw_manifest, version = verify_payload(source)
        additions, runtime_metadata = app_local_runtime(source, manifest["files"], runtime_directory)
        probe_payload(source, manifest["files"], additions, verify_runtime=microsoft_runtime)
        files = dict(manifest["files"])
        alias = "UGN-Rust-Launcher.exe"
        require(all(name == alias or name.lower() != alias.lower() for name in files), "Case-aliased launcher filename")
        if alias in files:
            require(files[alias] == files["horizon-launcher.exe"], "Launcher aliases differ")
        else:
            additions[alias] = source.read("payload/horizon-launcher.exe")
        additions["UGN-Public-Payload.json"] = raw_manifest
        additions["LICENSES/MICROSOFT-VC-RUNTIME.txt"] = (
            "Microsoft Visual C++ runtime redistributable libraries\n\n"
            "Copyright Microsoft Corporation. All rights reserved.\n"
            "Unmodified x64 release runtime DLLs from the licensed Visual Studio REDIST\n"
            "directory are deployed app-locally beside UGN programs that require them.\n"
            "Microsoft Authenticode signatures and PE architecture are verified when packaging.\n"
            "DLL versions and publishers are recorded in UGN-Portable-Manifest.json.\n"
            "These files retain Microsoft's license terms, separately from UGN/Horizon's LGPL.\n"
            "Redistribution list and applicable Visual Studio license terms:\n"
            "https://learn.microsoft.com/en-us/visualstudio/releases/2026/redistribution\n"
            "https://visualstudio.microsoft.com/license-terms/\n"
            "Deployment documentation:\n"
            "https://learn.microsoft.com/en-us/cpp/windows/redistributing-visual-cpp-files\n"
        ).encode("utf-8")
        if LEGACY_PROVIDER <= manifest["files"].keys():
            setup_guidance = (
                "This is a historical installer-derived distribution. Its unchanged compatibility\n"
                "provider remains in the exact original public inventory. Follow this version's\n"
                "bundled installer guide; this is not the newer single-UGN application candidate.\n"
            )
        else:
            setup_guidance = (
                "UGN's game-account, required-file preparation and native Play flow stays in UGN.\n"
                "UGN's public application registration is configured; actual service approval and\n"
                "owning-account setup/Play remain under verification. Every game session requires\n"
                "verified ownership. Public packages refuse account-free development gameplay.\n"
                "Optional UGN identity grants no Minecraft ownership.\n"
            )
        additions["README-PORTABLE.txt"] = (
            "UGN Rust Launcher Windows x64 " + version + " - portable development preview\n\n"
            "Extract the complete UGN-Rust-Launcher folder to a writable local folder, then open\n"
            "UGN-Rust-Launcher.exe. Keep every file and subfolder together.\n"
            "Signed Microsoft C/C++ runtime DLLs are included beside programs that need them.\n"
            "You do not need Rust, Visual Studio or a separately installed Java runtime.\n"
            + setup_guidance +
            "Application settings, account credentials and worlds are stored in your Windows\n"
            "user profile, separately from this portable program folder. Moving this folder\n"
            "does not transfer protected accounts or save data to another Windows account.\n"
            "Updates use the complete installer offered by the launcher. Save/close your game\n"
            "before updating; extract a future portable ZIP into a new folder.\n"
            "This is an unsigned preview. Its SHA-256 detects corruption, not publisher identity.\n"
            "See docs/ugn-windows-installer.md and LICENSE/THIRD_PARTY_NOTICES.md.\n"
            "No account stores, worlds or proprietary prepared game assets are included.\n"
            "Not an official Minecraft product. Not affiliated with Mojang or Microsoft.\n"
        ).encode("utf-8")
        for name, contents in additions.items():
            files[name] = digest(contents)
        portable_manifest = {
            "schema_version": 1, "version": version, "platform": "windows-x64",
            "source_revision": manifest["source_revision"], "installer_sha256": expected_sha256,
            "microsoft_app_local_runtime": runtime_metadata, "files": dict(sorted(files.items())),
        }
        additions["UGN-Portable-Manifest.json"] = (json.dumps(portable_manifest, indent=2, sort_keys=True) + "\n").encode("utf-8")
        files["UGN-Portable-Manifest.json"] = digest(additions["UGN-Portable-Manifest.json"])
        sums = "".join(f"{checksum}  {name}\n" for name, checksum in sorted(files.items()))
        additions["SHA256SUMS.txt"] = sums.encode("utf-8")
        files["SHA256SUMS.txt"] = digest(additions["SHA256SUMS.txt"])
        out.parent.mkdir(parents=True, exist_ok=True)
        # Tempfile cleanup is limited to the newly created staging directory.
        with tempfile.TemporaryDirectory(prefix=".ugn-portable-", dir=out.parent) as temporary:
            stage = Path(temporary)
            target = stage / FILENAME
            with ZipFile(target, "x", ZIP_DEFLATED, compresslevel=6) as zipped:
                for name in sorted(files):
                    with zipped.open(zip_info(name), "w", force_zip64=True) as output:
                        if name in additions:
                            output.write(additions[name])
                        else:
                            with source.open("payload/" + name) as stream:
                                while chunk := stream.read(1024 * 1024):
                                    output.write(chunk)
            with ZipFile(target) as zipped:
                require(len(zipped.infolist()) == len(files), "Portable ZIP file count differs")
                for name, expected in files.items():
                    with zipped.open(FOLDER + "/" + name) as stream:
                        require(hashlib.file_digest(stream, "sha256").hexdigest() == expected, "Portable ZIP checksum failed: " + name)
            checksum = file_digest(target)
            report = {key: value for key, value in portable_manifest.items() if key != "files"}
            report.update(filename=FILENAME, bytes=target.stat().st_size, sha256=checksum,
                          file_count=len(files), unsigned=True, credentials_or_worlds_packaged=False)
            (stage / "portable.json").write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
            (stage / "SHA256SUMS.txt").write_text(checksum + "  " + FILENAME + "\n", encoding="utf-8")
            require(not out.exists(), "Portable output directory appeared during packaging")
            stage.rename(out)
        return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--installer", type=Path, required=True)
    parser.add_argument("--installer-sha256", required=True, help="Independently verified SHA-256 from the official release")
    parser.add_argument("--vc-runtime-dir", type=Path, help="Licensed x64 Microsoft.VC*.CRT REDIST directory for app-local DLLs")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    print(json.dumps(build(args.installer, args.installer_sha256, args.out, args.vc_runtime_dir), indent=2))


if __name__ == "__main__":
    main()
