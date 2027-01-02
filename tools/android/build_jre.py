#!/usr/bin/env python3
"""Pinned Linux-only Android Java25 source build. Run only in an approved build slot.

No network access is performed. Supply the exact archives from jre-inputs.lock.json
and a frozen builder image containing the documented host tools/headers. Evidence
is operational/private until separately projected for a public release.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import posixpath
import re
import shutil
import subprocess
import sys
import tarfile
import zipfile

try:
    from .jre_inventory import inspect, relative, require
    from .adapt_jre_patch import adapt
except ImportError:
    from jre_inventory import inspect, relative, require
    from adapt_jre_patch import adapt

LOCK = Path(__file__).with_name("jre-inputs.lock.json")
TARGETS = {"arm64-v8a": "aarch64-linux-android", "x86_64": "x86_64-linux-android"}
BUILD_SLOT_ACK = "UGN_JRE_BUILD_SLOT_GRANTED"


def save_evidence(record, evidence):
    temporary = record.with_suffix(".tmp")
    temporary.write_text(json.dumps(evidence, indent=2) + "\n")
    temporary.replace(record)


def begin_target_build(evidence, record, *, configure_only=False, wait_for_slot=False, stream=None):
    """Persist configure state, optionally await one exact developer acknowledgement."""
    require(evidence.get("configure_passed") is True, "Configure must succeed before target make")
    require(evidence.get("target_make_started") is False, "Target make already started")
    save_evidence(record, evidence)
    if configure_only:
        evidence["note"] = "Configure-only preflight; no target make, runtime, Android execution or distribution acceptance."
        save_evidence(record, evidence)
        return False
    if wait_for_slot:
        evidence["awaiting_build_slot"] = True
        save_evidence(record, evidence)
        print(json.dumps({"awaiting_build_slot": True, "target_make_started": False}), flush=True)
        try:
            value = (stream if stream is not None else sys.stdin).readline(len(BUILD_SLOT_ACK) + 2)
            require(value == BUILD_SLOT_ACK + "\n", "Target build slot was not acknowledged; refusing make")
            evidence["build_slot_acknowledged"] = True
        finally:
            evidence["awaiting_build_slot"] = False
            save_evidence(record, evidence)
    evidence["target_make_started"] = True
    save_evidence(record, evidence)
    return True


def digest(path, algorithm="sha256"):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, algorithm).hexdigest()


def check_input(path, spec):
    require(path.is_file() and not path.is_symlink(), "Missing pinned input: " + path.name)
    if "bytes" in spec:
        require(path.stat().st_size == spec["bytes"], "Pinned archive size differs: " + path.name)
    actual_sha256 = digest(path)
    matches = actual_sha256 == spec["sha256"] if "sha256" in spec else digest(path, "sha1") == spec["published_sha1"]
    require(matches, "Pinned archive checksum differs: " + path.name)
    return {"filename": path.name, "sha256": actual_sha256, "bytes": path.stat().st_size}


def unpack(path, destination):
    require(not destination.exists(), "Preserve prior source/build output")
    destination.mkdir(parents=True)
    if path.suffix == ".zip":
        with zipfile.ZipFile(path) as archive:
            links, names = {}, set()
            for item in archive.infolist():
                name = relative(item.filename)
                require(name not in names, "Duplicate NDK archive entry")
                names.add(name)
                if (item.external_attr >> 16) & 0o170000 == 0o120000:
                    require(0 < item.file_size < 4096, "Oversized NDK link")
                    value = archive.read(item).decode("utf-8")
                    require(not value.startswith("/") and "\\" not in value and ":" not in value,
                            "Unsafe NDK link")
                    target = relative(posixpath.normpath(posixpath.join(posixpath.dirname(name), value)))
                    links[name] = (value, target)
            for name in names:
                require(not any(name.startswith(link + "/") for link in links), "NDK archive writes through a link")
            for name, (_, target) in links.items():
                seen = {name}
                while target in links:
                    require(target not in seen and len(seen) < 64, "Cyclic NDK link")
                    seen.add(target)
                    target = links[target][1]
                require(target in names, "NDK link target missing")
            for item in archive.infolist():
                name = relative(item.filename)
                mode = item.external_attr >> 16
                if name in links:
                    continue
                target = destination / name
                if item.is_dir():
                    target.mkdir(parents=True, exist_ok=True)
                else:
                    target.parent.mkdir(parents=True, exist_ok=True)
                    with archive.open(item) as source, target.open("wb") as output:
                        shutil.copyfileobj(source, output)
                    target.chmod(mode & 0o777 or 0o644)
            for name, (value, _) in links.items():
                target = destination / name
                target.parent.mkdir(parents=True, exist_ok=True)
                target.symlink_to(value)
    else:
        with tarfile.open(path) as archive:
            archive.extractall(destination, filter="data")
    roots = list(destination.iterdir())
    require(len(roots) == 1 and roots[0].is_dir(), "Expected one archive root")
    return roots[0]


def run(arguments, cwd, env, log):
    with log.open("ab") as output:
        subprocess.run([str(arg) for arg in arguments], cwd=cwd, env=env,
                       stdout=output, stderr=subprocess.STDOUT, check=True)


def build(args):
    require(platform.system() == "Linux" and platform.machine() in {"x86_64", "AMD64"},
            "Use the isolated Linux x86_64 builder")
    require(re.fullmatch(r"sha256:[0-9a-f]{64}", args.builder_image), "Pin the actual completed builder image")
    require(not args.work.exists(), "Use a fresh work directory; preserve failed builds")
    lock = json.loads(LOCK.read_text())
    inputs = {name: check_input(args.inputs / lock[name]["filename"], lock[name])
              for name in ("jdk", "android_patch", "boot_jdk", "ndk")}
    for command in ("bash", "git", "make", "autoconf", "file", "zip", "unzip", "clang", "clang++"):
        require(shutil.which(command), "Missing frozen builder tool: " + command)
    for header in ("cups/cups.h", "cups/ppd.h", "fontconfig/fontconfig.h"):
        require((args.headers / header).is_file(), "Missing frozen image header: " + header)
    args.work.mkdir(parents=True)
    evidence = {"schema_version": 1, "completed": False, "distribution_ready": False,
                "abi": args.abi, "jdk_source": lock["jdk"]["commit"],
                "android_patch_source": lock["android_patch"]["commit"],
                "builder_image": args.builder_image, "inputs": inputs,
                "recipe_sha256": digest(Path(__file__)), "input_lock_sha256": digest(LOCK),
                "target_api": 26, "jobs": 1, "target_link_flags": lock["build_policy"]["all_target_linker_flags"],
                "awaiting_build_slot": False, "target_make_started": False,
                "build_slot_acknowledged": False, "build_slot_gate_enabled": args.wait_for_build_slot}
    record = args.work / "build-evidence.json"
    save_evidence(record, evidence)
    try:
        source = unpack(args.inputs / lock["jdk"]["filename"], args.work / "jdk-source")
        patch_source = unpack(args.inputs / lock["android_patch"]["filename"], args.work / "patch-source")
        boot = unpack(args.inputs / lock["boot_jdk"]["filename"], args.work / "boot-jdk")
        ndk = unpack(args.inputs / lock["ndk"]["filename"], args.work / "ndk")
        require("Pkg.Revision = " + lock["ndk"]["version"] in (ndk / "source.properties").read_text(),
                "NDK package revision differs")
        original_patch = patch_source / lock["android_patch"]["patch"]
        adapted = adapt(original_patch.read_bytes(), lock["android_patch"]["patch_sha256"])
        require(hashlib.sha256(adapted).hexdigest() == lock["android_patch"]["adapted_patch_sha256"],
                "Reviewed GA adaptation checksum differs")
        patch = args.work / "jdk25-ga-android.patch"
        patch.write_bytes(adapted)
        evidence["original_patch_sha256"] = digest(original_patch)
        evidence["adapted_patch_sha256"] = digest(patch)
        evidence["patch_adapter_sha256"] = digest(Path(__file__).with_name("adapt_jre_patch.py"))
        env = dict(os.environ)
        for name in ("JAVA_HOME", "JDK_JAVA_OPTIONS", "JAVA_TOOL_OPTIONS", "_JAVA_OPTIONS", "LD_PRELOAD",
                     "CC", "CXX", "CPPFLAGS", "CFLAGS", "CXXFLAGS", "LDFLAGS", "MAKEFLAGS", "CONFIG_SITE"):
            env.pop(name, None)
        env.update(HOME=str(args.work / "home"), TMPDIR=str(args.work / "tmp"), LANG="C.UTF-8", LC_ALL="C.UTF-8",
                   SOURCE_DATE_EPOCH=str(lock["jdk"]["source_date_epoch"]))
        Path(env["HOME"]).mkdir(); Path(env["TMPDIR"]).mkdir()
        log = args.work / "build.log"
        # --check and actual application must both succeed. No rejects, partial
        # application, reset, floating checkout, or ignored patch error.
        run(["git", "apply", "--check", "--whitespace=error-all", patch], source, env, log)
        run(["git", "apply", "--whitespace=error-all", patch], source, env, log)
        source_files = []
        for path in sorted(source.rglob("*")):
            name = path.relative_to(source).as_posix()
            if path.is_symlink():
                source_files.append({"path": name, "kind": "link", "target": os.readlink(path)})
            elif path.is_file():
                source_files.append({"path": name, "kind": "file", "sha256": digest(path), "bytes": path.stat().st_size})
        postpatch = args.work / "postpatch-source-inputs.json"
        postpatch.write_text(json.dumps({"schema_version": 1, "jdk_source": lock["jdk"]["commit"],
                                         "adapted_patch_sha256": digest(patch), "files": source_files},
                                        sort_keys=True, separators=(",", ":")) + "\n")
        evidence["postpatch_source_inputs_sha256"] = digest(postpatch)
        evidence["postpatch_source_input_count"] = len(source_files)
        toolchain = ndk / "toolchains/llvm/prebuilt/linux-x86_64"
        target = TARGETS[args.abi]
        tools = toolchain / "bin"
        # Use the genuine supported Clang identity; no legacy fake-GCC wrappers.
        env.update(CC=str(tools / (target + "26-clang")), CXX=str(tools / (target + "26-clang++")))
        dummy = args.work / "dummy-libs"; dummy.mkdir()
        for name in ("pthread", "rt", "thread_db"):
            run([tools / "llvm-ar", "cr", dummy / ("lib" + name + ".a")], source, env, log)
        flags = "-O3 -DANDROID -D__ANDROID__=1 -DLE_STANDALONE -Wno-int-conversion -Wno-error=implicit-function-declaration"
        ldflags = " ".join(lock["build_policy"]["all_target_linker_flags"]) + " -L" + str(dummy)
        configure = ["bash", "./configure", "--with-conf-name=ugn-android-" + args.abi,
                     "--with-boot-jdk=" + str(boot), "--openjdk-target=" + target,
                     "--with-toolchain-type=clang", "--with-devkit=" + str(toolchain),
                     "--build=x86_64-unknown-linux-gnu", "--with-build-user=ugn-build",
                     "--with-extra-cflags=" + flags,
                     "--with-extra-cxxflags=" + flags, "--with-extra-ldflags=" + ldflags,
                     "--disable-precompiled-headers", "--disable-warnings-as-errors",
                     "--enable-option-checking=fatal", "--enable-headless-only=yes",
                     "--with-jvm-variants=server", "--with-jvm-features=-dtrace,-zero,-vm-structs,-epsilongc",
                     "--with-freetype=bundled", "--with-cups-include=" + str(args.headers),
                     "--with-fontconfig-include=" + str(args.headers),
                     "--with-debug-level=release", "--with-native-debug-symbols=external",
                     "--with-version-string=25.0.5.1+2", "--with-jobs=1", "--with-memory-size=4096",
                     "AR=" + str(tools / "llvm-ar"), "NM=" + str(tools / "llvm-nm"),
                     "OBJCOPY=" + str(tools / "llvm-objcopy"), "STRIP=" + str(tools / "llvm-strip")]
        evidence["configure_arguments"] = configure
        evidence["ndk_tools"] = {name: digest(tools / name) for name in
                                 ("clang", "ld.lld", "llvm-ar", "llvm-nm", "llvm-objcopy", "llvm-strip")}
        evidence["headers"] = {name: digest(args.headers / name) for name in
                               ("cups/cups.h", "cups/ppd.h", "fontconfig/fontconfig.h")}
        run(configure, source, env, log)
        evidence["configure_passed"] = True
        if not begin_target_build(evidence, record, configure_only=args.configure_only,
                                  wait_for_slot=args.wait_for_build_slot):
            return evidence
        run(["make", "CONF=ugn-android-" + args.abi, "JOBS=1", "images"], source, env, log)
        compiled = source / ("build/ugn-android-" + args.abi)
        image = compiled / "images/jdk"
        trace = compiled / "support/link_opt/default_jli_trace.txt"
        require(trace.is_file(), "Generated MethodHandle/JLI trace missing")
        output = args.work / "runtime"
        run([compiled / "buildjdk/jdk/bin/jlink", "--generate-jli-classes=@" + str(trace),
             "--module-path=" + str(image / "jmods"), "--add-modules=ALL-MODULE-PATH",
             "--output=" + str(output), "--no-man-pages", "--no-header-files",
             "--release-info=" + str(image / "release"), "--compress=0"], source, env, log)
        cpp = toolchain / ("sysroot/usr/lib/" + target + "/libc++_shared.so")
        require(cpp.is_file(), "Pinned NDK C++ runtime missing")
        shutil.copyfile(cpp, output / "lib/libc++_shared.so")
        legal = output / "legal/ugn-ndk"; legal.mkdir(parents=True)
        shutil.copyfile(ndk / "NOTICE", legal / "NOTICE")
        # No awt_xawt stub, bundled third-party font, termux ELF cleaner or
        # realignment is copied/applied. Inspect every actual linked output.
        files, links = {}, {}
        for path in output.rglob("*"):
            if path.is_symlink():
                require(path.resolve().is_relative_to(output.resolve()), "Runtime image link escapes")
                files[path.relative_to(output).as_posix()] = path.resolve().read_bytes()
            elif path.is_file():
                files[path.relative_to(output).as_posix()] = path.read_bytes()
        inventory = inspect(files, links, args.abi)
        (args.work / "inventory.json").write_text(json.dumps(inventory, indent=2) + "\n")
        require(inventory["acceptable_for_16k_compatibility_smoke"], "Built runtime failed full ELF inspection")
        with tarfile.open(args.work / "runtime.tar.xz", "w:xz") as archive:
            for path in sorted(output.iterdir()):
                archive.add(path, arcname=path.name)
        evidence.update(completed=True, exit_code=0, runtime_archive_sha256=digest(args.work / "runtime.tar.xz"),
                        runtime_archive_bytes=(args.work / "runtime.tar.xz").stat().st_size,
                        note="Source build and ELF inspection only; real Android Java25 smoke and licensing review still required.")
    except Exception as error:
        evidence.update(completed=False, error_type=type(error).__name__)
        raise
    finally:
        save_evidence(record, evidence)
    return evidence


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--inputs", type=Path, required=True)
    parser.add_argument("--work", type=Path, required=True)
    parser.add_argument("--abi", choices=tuple(TARGETS), required=True)
    parser.add_argument("--headers", type=Path, default=Path("/usr/include"))
    parser.add_argument("--builder-image", required=True)
    parser.add_argument("--configure-only", action="store_true", help="Stop before any target compilation; evidence stays incomplete")
    parser.add_argument("--wait-for-build-slot", action="store_true", help="Developer producer: after configure, require one exact stdin acknowledgement before make")
    args = parser.parse_args()
    args.inputs = args.inputs.resolve(); args.work = args.work.resolve(); args.headers = args.headers.resolve()
    result = build(args)
    print(json.dumps({key: result[key] for key in ("abi", "completed", "configure_passed", "distribution_ready", "runtime_archive_sha256") if key in result}))


if __name__ == "__main__":
    main()
