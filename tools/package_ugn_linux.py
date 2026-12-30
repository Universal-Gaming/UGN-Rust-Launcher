#!/usr/bin/env python3
"""Package genuine Linux Rust programs and public preparation inputs, never player data."""
import argparse
import fnmatch
import gzip
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import shutil
import stat
import struct
import subprocess
import sys
import tarfile
import tempfile
import tomllib
from urllib.parse import urlsplit

sys.dont_write_bytecode = True
from package_ugn_portable import public_archive, verify_payload, unlinked, unique_object
import package_ugn_auth_launcher as published_notices

ROOT = Path(__file__).resolve().parents[1]
FOLDER = "UGN-Rust-Launcher"
ARTIFACT = "UGN-Rust-Launcher-Linux-x86_64.tar.gz"
PARITY = "mods/horizon/src/test/java/dev/horizonlab/parity"
PROGRAMS = ("horizon-launcher", "horizon-client", "horizon-prepare", "horizon-ctl", "horizon-server")
REVIEWED_PUBLISHED_LICENSES = {"cms@0.2.3": "Apache-2.0 OR MIT", "p12-keystore@0.2.1": "MIT/Apache-2.0",
                              "pathfinder_geometry@0.5.1": "MIT/Apache-2.0"}
NATIVE_GIT_INPUTS = ("Cargo.toml", "Cargo.lock", "crates", "mods", "third_party", "packaging", "research-lock.json")
NATIVE_COMMAND = ["cargo", "build", "--locked", "--offline", "--profile", "fast", "-p", "horizon-game",
                  "--bin", "horizon-client", "-p", "horizon-prepare", "--bin", "horizon-prepare",
                  "-p", "horizon-client-lib", "--bin", "horizon-ctl", "-p", "horizon-server", "--bin", "horizon-server", "-j1"]
LAUNCHER_COMMAND = ["cargo", "build", "--locked", "--offline", "--release", "--bin", "horizon-launcher", "-j1"]
BUILD_ENVIRONMENT = {
    "CARGO_BUILD_JOBS": "1", "CARGO_INCREMENTAL": "0", "RUSTFLAGS": "-C debuginfo=0",
    "CARGO_PROFILE_RELEASE_OPT_LEVEL": "1", "CARGO_PROFILE_RELEASE_LTO": "false",
    "CARGO_PROFILE_RELEASE_CODEGEN_UNITS": "16", "CARGO_PROFILE_FAST_OPT_LEVEL": "1",
    "CARGO_PROFILE_FAST_LTO": "false", "CARGO_PROFILE_FAST_CODEGEN_UNITS": "16",
    "HORIZON_MSA_CLIENT_ID": "0e6147fc-b8bf-4c73-8c8a-49ca7aa7ddd2",
}
SYSTEM = (
    "libc.so.*", "libm.so.*", "libpthread.so.*", "libdl.so.*", "librt.so.*", "libresolv.so.*",
    "libnss_*.so.*", "libutil.so.*", "libanl.so.*", "ld-linux*.so.*", "libgcc_s.so.*",
    "libGL.so.*", "libGLX.so.*", "libEGL.so.*", "libOpenGL.so.*", "libGLdispatch.so.*",
    "libglapi.so.*", "libvulkan.so.*", "libdrm.so.*", "libgbm.so.*", "libva.so.*",
    "libvdpau.so.*", "libdbus-1.so.*", "libsystemd.so.*", "libudev.so.*", "libasound.so.*",
)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(path):
    with Path(path).open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def json_read(data):
    return json.loads(data, object_pairs_hook=unique_object)


def public_path(name):
    require(isinstance(name, str) and 0 < len(name) <= 500, "Invalid public path")
    path = PurePosixPath(name)
    require(not path.is_absolute() and path.as_posix() == name
            and all(p not in {"", ".", "..", ".git", ".local"} for p in name.split("/"))
            and not any(ord(c) < 32 or c in "\\:" for c in name), "Unsafe public path")
    return name


def elf_x64(path):
    """Do not accept a PE, script, relocatable object or another ELF architecture."""
    with unlinked(path).open("rb") as stream:
        data = stream.read(64)
    require(len(data) == 64 and data[:7] == b"\x7fELF\x02\x01\x01"
            and struct.unpack_from("<HH", data, 16) in {(2, 62), (3, 62)},
            "Expected an executable Linux x86_64 ELF")


def verify_source_archive(archive_path, expected_hash, revision, root):
    require(re.fullmatch(r"[0-9a-f]{40}", revision or ""), "Exact source revision required")
    require(re.fullmatch(r"[0-9a-f]{64}", expected_hash or "")
            and digest(unlinked(archive_path)) == expected_hash, "Source archive checksum differs")
    names, source_files, git_files, total = set(), set(), {}, 0
    with tarfile.open(archive_path, "r:*") as archive:
        require(archive.pax_headers.get("comment") == revision, "git archive commit annotation differs")
        for entry in archive:
            name = public_path(entry.name.rstrip("/"))
            require(name not in names and len(names) < 30000, "Duplicate or oversized source inventory")
            names.add(name)
            if entry.isdir():
                continue
            if entry.issym():
                # Git's AGENTS alias is public source, never followed while staging.
                require(name == "CLAUDE.md" and entry.linkname == "AGENTS.md", "Unexpected source link")
                require((root / name).is_symlink() and os.readlink(root / name) == entry.linkname,
                        "Build source link differs")
                source_files.add(name)
                git_files[name] = ("120000", git_object("blob", entry.linkname.encode()))
                continue
            require(entry.isfile() and entry.size <= 64 * 1024 * 1024, "Special or oversized source file")
            total += entry.size
            require(total <= 1024 * 1024 * 1024, "Source archive exceeds limit")
            with archive.extractfile(entry) as stream:
                data = stream.read()
            expected = hashlib.sha256(data).hexdigest()
            require(digest(unlinked(root / name)) == expected, "Build source differs from archive: " + name)
            source_files.add(name)
            git_files[name] = ("100755" if entry.mode & 0o111 else "100644", git_object("blob", data))
    require({"Cargo.lock", "launcher/Cargo.lock", "research-lock.json", "LICENSE"} <= names,
            "Incomplete public source archive")
    actual = {path.relative_to(root).as_posix() for path in root.rglob("*")
              if path.is_symlink() or not path.is_dir()}
    require(actual == source_files, "Build source has extra or missing files outside its commit archive")
    return source_git_identity(git_files)


def git_object(kind, data):
    return hashlib.sha1(kind.encode() + b" " + str(len(data)).encode() + b"\0" + data).hexdigest()


def source_git_identity(files):
    tree = {}
    for name, entry in files.items():
        node = tree
        parts = name.split("/")
        for part in parts[:-1]:
            node = node.setdefault(part, {})
        node[parts[-1]] = entry
    objects = {}

    def encode(node, prefix=""):
        data = b""
        for name, entry in sorted(node.items(), key=lambda item: item[0].encode() + (b"/" if isinstance(item[1], dict) else b"")):
            mode, checksum = ("40000", encode(entry, prefix + name + "/")) if isinstance(entry, dict) else entry
            data += mode.encode() + b" " + name.encode() + b"\0" + bytes.fromhex(checksum)
            objects[prefix + name] = checksum
        return git_object("tree", data)

    checksum = encode(tree)
    return {"source_tree": checksum, "native_input_git_objects": {name: objects[name]
            for name in NATIVE_GIT_INPUTS if name in objects}}


def verify_build_record(path, expected_hash, revision, archive_hash, identity, binary_directory):
    require(re.fullmatch(r"[0-9a-f]{64}", expected_hash or "") and digest(unlinked(path)) == expected_hash,
            "Independent build record checksum differs")
    require(path.stat().st_size <= 2 * 1024 * 1024, "Oversized build record")
    record = json_read(path.read_bytes())
    require(isinstance(record, dict) and type(record.get("schema_version")) is int
            and record["schema_version"] == 1 and record.get("success") is True,
            "Successful controlled build record required")
    require(record.get("source_revision") == revision and record.get("source_archive_sha256") == archive_hash
            and record.get("source_tree") == identity["source_tree"]
            and set(identity["native_input_git_objects"]) == set(NATIVE_GIT_INPUTS)
            and record.get("native_input_git_objects") == identity["native_input_git_objects"],
            "Build record is from different source inputs")
    require(record.get("build_environment") == BUILD_ENVIRONMENT, "Controlled compiler flags differ")
    require(record.get("compilations") == [
        {"role": "native", "cwd": "source", "command": NATIVE_COMMAND, "exit_code": 0},
        {"role": "launcher", "cwd": "source/launcher", "command": LAUNCHER_COMMAND, "exit_code": 0}],
        "Successful exact compiler invocations required")
    toolchain = record.get("toolchain")
    require(isinstance(toolchain, dict) and set(toolchain) == {"rustc", "cargo"}
            and all(isinstance(toolchain[key], str) and toolchain[key].startswith(key + " 1.100.1 ")
                    and len(toolchain[key]) < 200 for key in toolchain), "Controlled toolchain differs")
    programs = record.get("programs")
    require(isinstance(programs, dict) and set(programs) == set(PROGRAMS), "Build program inventory differs")
    for name in PROGRAMS:
        program = unlinked(binary_directory / name)
        require(programs[name] == {"sha256": digest(program), "size": program.stat().st_size},
                "Binary differs from independently recorded compiler output: " + name)
    return record


def exporter_key(root):
    checksum = hashlib.sha256(b"exporters-v1 --release -proc:none -encoding UTF-8")
    checksum.update((root / "crates/horizon-prepare/src/exporters.rs").read_bytes().replace(b"\r", b""))
    paths = sorted((root / PARITY).rglob("*.java"), key=lambda p: p.as_posix())
    require(paths, "Missing original exporter sources")
    for path in paths + [root / "research-lock.json"]:
        data = unlinked(path).read_bytes().replace(b"\r", b"")
        checksum.update((path.relative_to(root).as_posix() + "\0" + str(len(data)) + "\0").encode())
        checksum.update(data)
    return checksum.hexdigest()


def stage_exporters(archive, files, target, key):
    """The whole donor is verified before selecting only original Java classes."""
    manifest = json_read(archive.read("payload/exporters/manifest.json"))
    require(isinstance(manifest, dict) and set(manifest) == {"key", "classes"}
            and manifest["key"] == key and isinstance(manifest["classes"], dict)
            and 0 < len(manifest["classes"]) <= 2000, "Exporter source key or inventory differs")
    selected = {"exporters/manifest.json"}
    for name, checksum in manifest["classes"].items():
        public_path(name)
        require(name.endswith(".class") and name.startswith(("server/dev/horizonlab/parity/",
                                                            "client/dev/horizonlab/parity/"))
                and re.fullmatch(r"[0-9a-f]{64}", checksum or ""), "Non-original exporter refused")
        full = "exporters/" + name
        require(files.get(full) == checksum, "Exporter and donor inventories differ")
        selected.add(full)
    require({name for name in files if name.startswith("exporters/")} == selected,
            "Unexpected exporter donor file")
    for name in sorted(selected):
        data = archive.read("payload/" + name)
        require(hashlib.sha256(data).hexdigest() == files[name], "Exporter checksum differs")
        path = target / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    return manifest


def run(args, **kwargs):
    return subprocess.check_output(args, text=True, encoding="utf-8", timeout=60, **kwargs).strip()


def dependencies(path):
    text = run(["ldd", str(path)])
    require("not found" not in text, "Unresolved ELF dependency: " + path.name)
    result = {}
    for line in text.splitlines():
        match = re.match(r"\s*(\S+) => (/\S+) \(0x[0-9a-f]+\)", line)
        if match:
            result[match[1]] = Path(match[2])
    return result


def system_library(name):
    return any(fnmatch.fnmatchcase(name, pattern) for pattern in SYSTEM)


def copy_public(source, target):
    source = unlinked(source)
    require(source.is_file(), "Missing public input")
    target.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(source, target)
    require(digest(source) == digest(target), "Public copy differs")


def bundle_libraries(payload):
    todo = [payload / name for name in PROGRAMS]
    copied, system = {}, set()
    while todo:
        path = todo.pop()
        for name, source in dependencies(path).items():
            if system_library(name):
                system.add(name)
                continue
            original = digest(source)
            if name in copied:
                require(copied[name]["original_sha256"] == original, "Conflicting ELF library")
                continue
            require(re.fullmatch(r"[A-Za-z0-9_.+-]+", name), "Unsafe ELF library name")
            destination = payload / "lib" / name
            # The distribution's /lib and SONAME links are intentional OS
            # packaging; copy their resolved regular bytes, never the links.
            copy_public(source.resolve(strict=True), destination)
            package_line = run(["dpkg-query", "-S", str(source.resolve(strict=True))])
            require("\n" not in package_line and ": " in package_line, "Ambiguous library package owner")
            package = package_line.rsplit(": ", 1)[0]
            require(re.fullmatch(r"[a-z0-9+.-]+(?::[a-z0-9]+)?", package), "Invalid package owner")
            base = package.split(":")[0]
            copy_public((Path("/usr/share/doc") / base / "copyright").resolve(strict=True),
                        payload / "LICENSES/linux-runtime" / (package.replace(":", "_") + ".txt"))
            copied[name] = {"original_sha256": original, "debian_package": package,
                            "debian_version": run(["dpkg-query", "-W", "-f=${Version}", package])}
            todo.append(destination)
    for path in [payload / name for name in PROGRAMS] + sorted((payload / "lib").glob("*")):
        run(["patchelf", "--set-rpath", "$ORIGIN" if path.parent.name == "lib" else "$ORIGIN/lib", str(path)])
        if path.parent.name == "lib":
            copied[path.name]["sha256"] = digest(path)
    for name in PROGRAMS:
        resolved = dependencies(payload / name)
        for soname, path in resolved.items():
            require(system_library(soname) or path.resolve().parent == (payload / "lib").resolve(),
                    "ELF dependency escaped packaged libraries")
    # Debian package copyright notices refer to these full standard texts.
    for source in sorted(Path("/usr/share/common-licenses").iterdir()):
        require(re.fullmatch(r"[A-Za-z0-9_.+-]+", source.name), "Unsafe standard license name")
        if source.is_file():
            copy_public(source.resolve(strict=True), payload / "LICENSES/linux-runtime/common" / source.name)
    return {"bundled": copied, "system_sonames": sorted(system), "minimum_glibc": "2.35"}


def license_sources(package, allowed_root):
    """Preserve real legal files; never substitute a guessed license expression."""
    directory = unlinked(Path(package["manifest_path"])).parent
    require(directory.is_relative_to(allowed_root), "Dependency manifest escaped its public source")
    declared = package.get("license")
    require((isinstance(declared, str) and 0 < len(declared) <= 512) or package.get("license_file"),
            "Dependency has no declared license terms: " + package["name"])
    candidates = set()
    if package.get("license_file"):
        candidates.add((directory / package["license_file"]).resolve(strict=True))
    count = 0
    for entry in directory.rglob("*"):
        count += 1
        require(count <= 100000, "Oversized public dependency source")
        if entry.is_file() and any(entry.name.upper().startswith(prefix)
                                   for prefix in ("LICENSE", "LICENCE", "COPYING", "COPYRIGHT", "NOTICE", "OFL", "UNLICENSE")):
            candidates.add(entry.resolve(strict=True))
    for parent in [directory, *directory.parents]:
        if not parent.is_relative_to(allowed_root):
            break
        for entry in parent.iterdir():
            if entry.is_file() and any(entry.name.upper().startswith(prefix)
                                       for prefix in ("LICENSE", "LICENCE", "COPYING", "COPYRIGHT", "NOTICE", "OFL", "UNLICENSE")):
                candidates.add(entry.resolve(strict=True))
    require(0 < len(candidates) <= 100, "Missing or excessive dependency license files: " + package["name"])
    for path in candidates:
        require(path.is_relative_to(allowed_root), "Dependency legal file escaped public source")
        unlinked(path)
        require(0 < path.stat().st_size <= 2 * 1024 * 1024, "Invalid dependency license file")
    return sorted(candidates)


def collect_rust_licenses(payload, source_archive_hash):
    """Union Linux-target dependency graphs for the actual selected native/launcher roots."""
    cache = unlinked(Path(os.environ["CARGO_HOME"]))
    supplement_manifest = ROOT / "packaging/ugn-auth-licenses/provenance.json"
    supplements = json_read(unlinked(supplement_manifest).read_bytes())
    require(supplements.get("schema") == 1, "Unsupported reviewed license supplements")
    locks = {}
    for directory in (ROOT, ROOT / "launcher"):
        for package in tomllib.loads((directory / "Cargo.lock").read_text())["package"]:
            key = (package["name"], package["version"], package.get("source"))
            if package.get("checksum"):
                require(key not in locks or locks[key] == package["checksum"], "Conflicting dependency archive pins")
                locks[key] = package["checksum"]
    selected = {}
    for directory, roots in ((ROOT, {"horizon-game", "horizon-prepare", "horizon-client-lib", "horizon-server"}),
                             (ROOT / "launcher", {"horizon-launcher"})):
        metadata = json_read(run(["cargo", "metadata", "--locked", "--offline", "--filter-platform",
                                  "x86_64-unknown-linux-gnu", "--format-version", "1"], cwd=directory))
        packages = {package["id"]: package for package in metadata["packages"]}
        nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
        todo = [key for key, package in packages.items() if not package.get("source") and package["name"] in roots]
        require({packages[key]["name"] for key in todo} == roots, "Missing selected compiler roots in metadata")
        seen = set()
        while todo:
            key = todo.pop()
            if key in seen:
                continue
            seen.add(key)
            package = packages[key]
            identity = (package["name"], package["version"], package.get("source"))
            require(identity not in selected or selected[identity] == package, "Conflicting resolved dependency metadata")
            selected[identity] = package
            todo.extend(dependency["pkg"] for dependency in nodes[key]["deps"]
                        if any(kind["kind"] != "dev" for kind in dependency["dep_kinds"]))
    require(0 < len(selected) <= 2000, "Unexpected Rust dependency count")
    notices, exceptions = [], []
    for (name, version, source), package in sorted(selected.items(), key=lambda item: str(item[0])):
        require(re.fullmatch(r"[A-Za-z0-9_-]+", name) and re.fullmatch(r"[A-Za-z0-9_.+-]+", version),
                "Unsafe dependency identity")
        manifest = unlinked(Path(package["manifest_path"]))
        record = {"name": name, "version": version, "spdx_expression": package.get("license"),
                  "manifest_sha256": digest(manifest)}
        if source is None:
            allowed = ROOT
            require(manifest.is_relative_to(ROOT), "Unarchived path dependency refused")
            record.update(source="bundled-source", source_path=manifest.parent.relative_to(ROOT).as_posix(),
                          source_archive_sha256=source_archive_hash)
        elif source == "registry+https://github.com/rust-lang/crates.io-index":
            parts = manifest.relative_to(cache).parts
            require(len(parts) >= 5 and parts[:2] == ("registry", "src")
                    and parts[2].startswith("index.crates.io-"), "Unexpected public registry location")
            allowed = cache.joinpath(*parts[:4])
            archive = cache / "registry/cache" / parts[2] / (name + "-" + version + ".crate")
            checksum = locks.get((name, version, source))
            require(checksum and digest(unlinked(archive)) == checksum, "Dependency archive differs from lockfile")
            record.update(source="https://crates.io/crates/" + name + "/" + version,
                          source_archive_sha256=checksum)
        else:
            require(isinstance(source, str) and source.startswith("git+https://"), "Non-public dependency source refused")
            url = urlsplit(source[4:])
            require(url.hostname == "github.com" and not url.username and not url.password
                    and re.fullmatch(r"[a-f0-9]{40}", url.fragment or "")
                    and (not url.query or re.fullmatch(r"(?:rev|tag|branch)=[A-Za-z0-9_.%/+-]+", url.query)),
                    "Unrecognized public Git dependency pin")
            parts = manifest.relative_to(cache).parts
            require(len(parts) >= 5 and parts[:2] == ("git", "checkouts"), "Unexpected Git dependency location")
            allowed = cache.joinpath(*parts[:4])
            require(run(["git", "rev-parse", "HEAD"], cwd=allowed) == url.fragment
                    and not run(["git", "status", "--porcelain", "--untracked-files=no"], cwd=allowed),
                    "Public Git dependency checkout differs from its pin")
            record.update(source="https://github.com" + url.path, source_revision=url.fragment)
        supplement_files = []
        if source is None:
            legal = license_sources(package, allowed)
        else:
            # Existing collector distinguishes a crate's own main grant from
            # notices belonging only to a nested component. Some published
            # crates omit that main grant; use only the reviewed, VCS- and
            # license-matched supplement already preserved by this project.
            _, legal, missing_main_grant = published_notices.license_files(package)
            if missing_main_grant:
                supplement_files = published_notices.supplemental_files(package, manifest.parent, supplements)
                record["license_supplement"] = supplements["packages"][name + "@" + version]
        require(0 < len(legal) + len(supplement_files) <= 100, "Missing or excessive dependency legal files")
        identifier = name + "-" + version + "-" + hashlib.sha256(str(source).encode()).hexdigest()[:10]
        record["files"] = {}
        for path in legal:
            legal_root = published_notices.physical(allowed) if source else allowed
            require(path.is_relative_to(legal_root) and 0 < unlinked(path).stat().st_size <= 2 * 1024 * 1024,
                    "Invalid public dependency legal file")
            relative = public_path(path.relative_to(legal_root).as_posix())
            target = payload / "LICENSES/rust" / identifier / relative
            copy_public(path, target)
            record["files"][target.relative_to(payload).as_posix()] = digest(target)
        for path in supplement_files:
            relative = public_path(path.relative_to(published_notices.physical(published_notices.SUPPLEMENTS)).as_posix())
            label = "CANONICAL-SPDX" if record["license_supplement"].get("canonical_terms_exception") is True else "UPSTREAM-LICENSES"
            target = payload / "LICENSES/rust" / identifier / label / relative
            copy_public(unlinked(path), target)
            record["files"][target.relative_to(payload).as_posix()] = digest(target)
        if record.get("license_supplement", {}).get("canonical_terms_exception") is not None:
            require(source == "registry+https://github.com/rust-lang/crates.io-index", "Canonical terms require an exact published crate")
            source_record = retain_reviewed_published_source(package, record["license_supplement"], archive,
                                                             checksum, payload, identifier)
            record["published_source_archive"] = source_record
            exceptions.append(name + "@" + version)
        notices.append(record)
    path = payload / "LICENSES/Rust-Dependencies.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps({"schema_version": 1, "scope": "Linux selected-root dependency union; development-only edges excluded",
                                "packages": notices}, indent=2, sort_keys=True) + "\n")
    return {"packages": len(notices), "inventory_sha256": digest(path),
            "reviewed_published_license_exceptions": sorted(exceptions)}


def retain_reviewed_published_source(package, entry, source, locked_checksum, payload, identifier):
    """Only three reviewed declarations use canonical terms; retain their complete source."""
    key = package["name"] + "@" + package["version"]
    require(entry.get("canonical_terms_exception") is True
            and REVIEWED_PUBLISHED_LICENSES.get(key) == package.get("license") == entry.get("license"),
            "Unreviewed canonical license exception")
    require(entry.get("published_crate_sha256") == locked_checksum == digest(unlinked(source)),
            "Reviewed published source archive checksum differs")
    expected_url = "https://crates.io/api/v1/crates/" + package["name"] + "/" + package["version"] + "/download"
    require(entry.get("published_crate_source") == expected_url, "Reviewed source identity differs")
    relative = "LICENSES/rust/" + identifier + "/PUBLISHED-SOURCE/" + source.name
    target = payload / public_path(relative)
    copy_public(source, target)
    return {"path": relative, "sha256": digest(target), "size": target.stat().st_size,
            "source": expected_url, "purpose": "Complete exact published source and original attribution; canonical terms are not claimed as upstream files"}


def isolated_environment(home):
    env = {key: value for key, value in os.environ.items()
           if not key.upper().startswith(("HORIZON_", "UGN_", "XDG_"))
           and key not in {"LD_LIBRARY_PATH", "LD_PRELOAD", "DBUS_SESSION_BUS_ADDRESS", "XAUTHORITY"}}
    for key in ("HOME", "HORIZON_HOME", "HORIZON_LAUNCHER_HOME", "XDG_DATA_HOME", "XDG_CONFIG_HOME",
                "XDG_CACHE_HOME", "XDG_RUNTIME_DIR", "TMPDIR", "HORIZON_LAUNCHER_TRASH",
                "HORIZON_LAUNCHER_CLIPBOARD", "HORIZON_LAUNCHER_DESKTOP"):
        path = home / key.lower()
        path.mkdir(parents=True, mode=0o700)
        env[key] = str(path)
    env.update(HORIZON_NO_KEYCHAIN="1", HORIZON_NO_AUDIO="1", HORIZON_TELEMETRY_URL="off",
               HORIZON_LAUNCHER_NO_SELF_UPDATE="1", UGN_LAUNCHER_NO_UPDATE_CHECK="1")
    return env


def verify_capability(binary, environment, cwd):
    reply = json_read(run([str(binary), "--launch-api"], env=environment, cwd=cwd))
    validate_authorization(reply)
    return reply


def validate_authorization(reply):
    require(isinstance(reply, dict), "Invalid native metadata")
    require(reply.get("ugn_authorization") == {"required_for_gameplay": True, "development_harness": False}
            and all(type(reply["ugn_authorization"][key]) is bool
                    for key in ("required_for_gameplay", "development_harness")),
            "Native public ownership gate is missing or disabled")


def validate_launcher_account(reply):
    require(isinstance(reply, dict) and reply.get("gameplay_requires_owner") is True
            and reply.get("development_harness") is False and reply.get("sign_in_configured") is True,
            "Launcher is missing the public owner gate or configured UGN sign-in")


def write_tar(payload, output):
    """No links, special files, mutable player files or machine paths in the archive."""
    paths = sorted(payload.rglob("*"))
    require(len(paths) <= 15000, "Oversized Linux inventory")
    with output.open("xb") as stream, gzip.GzipFile(filename="", mode="wb", fileobj=stream, mtime=0) as zipped:
        with tarfile.open(fileobj=zipped, mode="w|", format=tarfile.PAX_FORMAT) as archive:
            for path in paths:
                unlinked(path)
                if path.is_dir():
                    continue
                name = public_path(path.relative_to(payload).as_posix())
                require(path.is_file(), "Special package file refused")
                entry = archive.gettarinfo(str(path), FOLDER + "/" + name)
                entry.uid = entry.gid = entry.mtime = 0
                entry.uname = entry.gname = ""
                entry.mode = 0o755 if path.stat().st_mode & stat.S_IXUSR else 0o644
                with path.open("rb") as content:
                    archive.addfile(entry, content)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary-dir", required=True, type=Path)
    parser.add_argument("--source-revision", required=True)
    parser.add_argument("--source-archive", required=True, type=Path)
    parser.add_argument("--source-archive-sha256", required=True)
    parser.add_argument("--build-record", required=True, type=Path)
    parser.add_argument("--build-record-sha256", required=True,
                        help="Independent pin from the successful controlled compiler driver")
    parser.add_argument("--exporters-from-installer", required=True, type=Path)
    parser.add_argument("--installer-sha256", required=True)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    require(os.name == "posix" and os.uname().machine == "x86_64", "Package on Linux x86_64")
    identity = verify_source_archive(args.source_archive, args.source_archive_sha256, args.source_revision, ROOT)
    build = verify_build_record(args.build_record, args.build_record_sha256, args.source_revision,
                                args.source_archive_sha256, identity, args.binary_dir)
    output = unlinked(args.out)
    require(not output.exists(), "Select a fresh output directory")
    version = (ROOT / "packaging/ugn-worlds-version.txt").read_text().strip()
    require(re.fullmatch(r"\d+\.\d+\.\d+(?:-preview\.\d+)?", version), "Invalid release version")
    with public_archive(args.exporters_from_installer, args.installer_sha256) as donor:
        donor_manifest, _, _ = verify_payload(donor)
        with tempfile.TemporaryDirectory(prefix="ugn-linux-package-", dir=output.parent) as temporary:
            work = Path(temporary)
            payload = work / FOLDER
            payload.mkdir()
            programs = {}
            for name in PROGRAMS:
                source = args.binary_dir / name
                elf_x64(source)
                copy_public(source, payload / name)
                (payload / name).chmod(0o755)
                programs[name] = {"build_sha256": digest(source), "build_size": source.stat().st_size}
            exporters = stage_exporters(donor, donor_manifest["files"], payload, exporter_key(ROOT))
            for name in ("research-lock.json", "LICENSE", "THIRD_PARTY_NOTICES.md", "docs/ugn-linux.md"):
                copy_public(ROOT / name, payload / name)
            for directory in ("crates/horizon-prepare", PARITY, "packaging/ugn-auth-licenses"):
                for path in sorted((ROOT / directory).rglob("*")):
                    if path.is_file():
                        copy_public(path, payload / path.relative_to(ROOT))
            copy_public(args.source_archive, payload / "source" / (args.source_revision + ".tar.gz"))
            libraries = bundle_libraries(payload)
            rust_licenses = collect_rust_licenses(payload, args.source_archive_sha256)
            for name in PROGRAMS:
                programs[name]["sha256"] = digest(payload / name)
                programs[name]["size"] = (payload / name).stat().st_size
            for source, alias in (("horizon-launcher", "UGN-Rust-Launcher"),
                                  ("horizon-client", "ugn-rust-launcher-client")):
                copy_public(payload / source, payload / alias)
                (payload / alias).chmod(0o755)
            environment = isolated_environment(work / "probe")
            capability = verify_capability(payload / "horizon-client", environment, work / "probe")
            account = json_read(run([str(payload / "horizon-launcher"), "--json", "account"],
                                    env=environment, cwd=work / "probe"))
            validate_launcher_account(account)
            preparer = json_read(run([str(payload / "horizon-prepare"), "--launch-api", "--root", str(payload)],
                                     env=environment, cwd=work / "probe"))
            require(preparer.get("launch_api") == "0.1.2", "Built preparer API differs")
            (payload / "SOURCE-REVISION.txt").write_text(args.source_revision + "\n")
            (payload / "UGN-LAUNCHER-VERSION.txt").write_text(version + "\n")
            (payload / "README.txt").write_text(
                "UGN Rust Launcher — Linux x86_64 " + version + "\n\n"
                "Extract the entire archive into a writable user-owned directory.\n"
                "Start ./UGN-Rust-Launcher. See docs/ugn-linux.md for requirements.\n"
                "Minecraft Java Edition ownership is required. No game jars/assets/accounts are bundled.\n"
                "Based on Horizon; source and license notices are included.\n", encoding="utf-8")
            provenance = {"schema_version": 1, "source_revision": args.source_revision, "version": version,
                          "source_archive_sha256": args.source_archive_sha256, "programs": programs,
                          "build_record_sha256": args.build_record_sha256,
                          "source_tree": build["source_tree"], "native_input_git_objects": build["native_input_git_objects"],
                          "toolchain": build["toolchain"], "build_environment": build["build_environment"],
                          "compilations": build["compilations"],
                          "exporter_donor": {"installer_sha256": args.installer_sha256,
                                             "source_revision": donor_manifest["source_revision"], "key": exporters["key"]},
                          "native_authorization": capability["ugn_authorization"],
                          "launcher_authorization": {key: account[key] for key in
                              ("gameplay_requires_owner", "development_harness", "sign_in_configured")}, "libraries": libraries,
                          "rust_licenses": rust_licenses,
                          "scope": "Linux x86_64 build/package probes; hardware, account and gameplay acceptance separate"}
            (payload / "UGN-Linux-Provenance.json").write_text(json.dumps(provenance, indent=2, sort_keys=True) + "\n")
            records = {path.relative_to(payload).as_posix(): digest(path)
                       for path in sorted(payload.rglob("*")) if path.is_file()}
            (payload / "SHA256SUMS.txt").write_text("".join(value + "  " + name + "\n" for name, value in records.items()))
            result = work / "output"
            result.mkdir()
            write_tar(payload, result / ARTIFACT)
            (result / "SHA256SUMS.txt").write_text(digest(result / ARTIFACT) + "  " + ARTIFACT + "\n")
            (result / "provenance.json").write_text(json.dumps(provenance, indent=2, sort_keys=True) + "\n")
            result.rename(output)
    print(json.dumps({"artifact": ARTIFACT, "sha256": digest(output / ARTIFACT), "source": args.source_revision}))


if __name__ == "__main__":
    main()
