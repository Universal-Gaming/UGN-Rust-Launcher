#!/usr/bin/env python3
"""Standard Linux Actions producer; no publication or Android acceptance claim.

Network access is limited to building the tool image and fetching the four
locked source/build archives. The actual JDK producer is an unchanged committed
recipe in an owned no-network container. Never invoke this on the low-space
local workstation: its intended entry point is the reviewed manual workflow.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import signal
import shutil
import stat
import subprocess
import sys
import tarfile
import uuid

try:
    from .build_jre import check_input
    from .jre_inventory import inspect, read_archive, require
except ImportError:
    from build_jre import check_input
    from jre_inventory import inspect, read_archive, require

ROOT = Path(__file__).resolve().parents[2]
GIB = 1024 ** 3
RESERVE = 5 * GIB
DIAGNOSTIC_TAIL = 16 * 1024
RECIPE = ("build_jre.py", "jre_inventory.py", "adapt_jre_patch.py", "jre-inputs.lock.json")
SUPPORT = ("hosted_jre.py", "fetch_jre_inputs.py", "runtime-builder/Dockerfile",
           "runtime-builder/Dockerfile.hosted-base", "runtime-builder/HOSTED.md")
LABEL = "us.universalgaming.ugn-jre-hosted-run"


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def write(path, value):
    temporary = path.with_suffix(".tmp")
    temporary.write_text(json.dumps(value, indent=2, sort_keys=True) + "\n")
    temporary.replace(path)


def capacity(out, *, initial=False):
    require(shutil.disk_usage(out).free >= (28 * GIB if initial else RESERVE),
            "Insufficient free disk; no runner cleanup or larger-runner fallback is authorized")
    if initial:
        memory = dict(re.findall(r"^(\w+):\s+(\d+) kB$", Path("/proc/meminfo").read_text(), re.M))
        require(int(memory.get("MemAvailable", 0)) * 1024 >= 7 * GIB,
                "This standard runner has insufficient available RAM")


def source_snapshot(root, revision, out):
    require(re.fullmatch(r"[0-9a-f]{40}", revision or ""), "Exact source commit required")
    head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=root, text=True).strip()
    require(head == revision, "Checkout must match the requested source revision")
    require(not subprocess.check_output(["git", "status", "--porcelain", "--untracked-files=no"], cwd=root),
            "Commit tested source before dispatch")
    recipe = out / "recipe"
    recipe.mkdir()
    record = {}
    for name in RECIPE + SUPPORT:
        source = "tools/android/" + name
        blob = subprocess.check_output(["git", "show", revision + ":" + source], cwd=root)
        require((root / source).read_bytes().replace(b"\r\n", b"\n") == blob,
                "Working recipe differs from committed bytes")
        path = recipe / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(blob)
        record[source] = {"git_blob": subprocess.check_output(
            ["git", "rev-parse", revision + ":" + source], cwd=root, text=True).strip(),
            "sha256": hashlib.sha256(blob).hexdigest()}
    return recipe, record


def verified_source_identity(out, revision):
    envelope = json.loads((out / "source-identity.json").read_text())
    require(set(envelope) == {"schema_version", "revision", "recipe_inputs"}
            and envelope["schema_version"] == 1
            and re.fullmatch(r"[0-9a-f]{40}", envelope.get("revision", ""))
            and envelope["revision"] == revision,
            "Export revision differs from the original source snapshot")
    source = envelope["recipe_inputs"]
    require(isinstance(source, dict)
            and set(source) == {"tools/android/" + name for name in RECIPE + SUPPORT},
            "Closed recipe snapshot required")
    for name, identity in source.items():
        relative = name.removeprefix("tools/android/")
        require(digest(out / "recipe" / relative) == identity["sha256"],
                "Export recipe snapshot changed")
    return source


class Producer:
    def __init__(self, out):
        self.out, self.id, self.label = out, None, uuid.uuid4().hex
        self.phase, self.phases = None, []

    def owned_state(self):
        value = json.loads(subprocess.check_output(["docker", "inspect", self.id], text=True))[0]
        require(value["Id"] == self.id and value["Config"]["Labels"].get(LABEL) == self.label,
                "Owned producer identity changed")
        return value["State"]

    def stop(self):
        if self.id is None:
            return
        if self.owned_state()["Running"]:
            try:
                subprocess.run(["docker", "stop", "--time", "10", self.id], check=False,
                               stdout=subprocess.DEVNULL, timeout=25)
            except (OSError, subprocess.TimeoutExpired):
                pass
        if self.owned_state()["Running"]:
            try:
                subprocess.run(["docker", "kill", self.id], check=False,
                               stdout=subprocess.DEVNULL, timeout=15)
            except (OSError, subprocess.TimeoutExpired):
                pass
        require(not self.owned_state()["Running"], "Owned container cleanup failed; stop exact ID " + self.id)

    def step(self, arguments, name):
        require(re.fullmatch(r"[a-z0-9-]{1,64}", name), "Invalid producer phase name")
        self.phase = name
        self.phases.append({"phase": name, "state": "started"})
        print("UGN Java source phase started: " + name, flush=True)
        capacity(self.out)
        with (self.out / (name + ".log")).open("wb") as log:
            process = subprocess.Popen(arguments, stdout=log, stderr=subprocess.STDOUT)
            try:
                while True:
                    try:
                        code = process.wait(timeout=30)
                        break
                    except subprocess.TimeoutExpired:
                        capacity(self.out)
                if code != 0:
                    log.flush()
                    with (self.out / (name + ".log")).open("rb") as failure:
                        failure.seek(0, os.SEEK_END)
                        failure.seek(max(0, failure.tell() - 16 * 1024))
                        print(failure.read().decode("utf-8", errors="replace"), file=sys.stderr)
                require(code == 0, name + " failed; preserve its operational log")
                self.phases.append({"phase": name, "state": "completed"})
                print("UGN Java source phase completed: " + name, flush=True)
            except BaseException:
                self.phases.append({"phase": name, "state": "failed"})
                print("UGN Java source phase failed: " + name, flush=True)
                try:
                    self.stop()
                finally:
                    if process.poll() is None:
                        process.terminate()
                        try:
                            process.wait(timeout=15)
                        except subprocess.TimeoutExpired:
                            process.kill()
                            process.wait()
                raise


def diagnostic_path(path, root):
    try:
        relative = path.relative_to(root)
        current = root
        if current.is_symlink():
            return False
        for part in relative.parts:
            current /= part
            if current.is_symlink():
                return False
        return path.resolve().is_relative_to(root.resolve())
    except (OSError, ValueError):
        return False


def bounded_diagnostic(path, root, limit):
    """Only a bounded regular log/metadata file inside this run; never follow links."""
    try:
        if not diagnostic_path(path, root) or not stat.S_ISREG(path.stat().st_mode):
            return None
        with path.open("rb") as stream:
            stream.seek(0, os.SEEK_END)
            size = stream.tell()
            stream.seek(max(0, size - limit))
            return stream.read(limit), size
    except (OSError, ValueError):
        return None


def failure_diagnostics(out, *, abi, revision, error_type, phase=None, phases=()):
    """Distinct failed-run output: bounded text tails and closed metadata only."""
    require(abi in {"x86_64", "arm64-v8a"} and re.fullmatch(r"[0-9a-f]{40}", revision),
            "Diagnostic source/ABI required")
    target = out / "failure-diagnostics"
    require(not target.exists(), "Preserve prior failure diagnostics")
    target.mkdir()
    work = out / "container-output/work"
    candidates = [("producer-build-tail.log", work / "build.log")]
    sources = work / "jdk-source"
    if diagnostic_path(sources, out) and sources.is_dir():
        with os.scandir(sources) as entries:
            roots = []
            for entry in entries:
                roots.append(Path(entry.path))
                if len(roots) > 1:
                    break
        if len(roots) == 1 and diagnostic_path(roots[0], out) and roots[0].is_dir():
            source = roots[0]
            configured = source / "build" / ("ugn-android-" + abi)
            candidates += [("configure-tail.log", configured / "configure.log"),
                           ("configure-support-tail.log", configured / "configure-support/config.log"),
                           ("source-configure-tail.log", source / "configure.log"),
                           ("source-config-tail.log", source / "config.log")]
    logs = {}
    for name, path in candidates:
        value = bounded_diagnostic(path, out, DIAGNOSTIC_TAIL)
        if value is None:
            continue
        raw, original_bytes = value
        # Keep the actual published UTF-8 text within the bound even for invalid
        # input bytes. Do not copy arbitrary binary/archives or complete logs.
        text = raw.decode("utf-8", errors="replace")
        text = "".join(c for c in text if c in "\n\r\t" or ord(c) >= 32)
        tail = text.encode("utf-8")[-DIAGNOSTIC_TAIL:].decode("utf-8", errors="ignore").encode("utf-8")
        (target / name).write_bytes(tail)
        logs[name] = {"bytes": len(tail), "original_bytes": original_bytes,
                      "tail_only": True, "sha256": hashlib.sha256(tail).hexdigest()}
    producer = {}
    value = bounded_diagnostic(work / "build-evidence.json", out, 1024 * 1024)
    if value is not None and value[1] <= 1024 * 1024:
        try:
            evidence = json.loads(value[0])
        except (ValueError, UnicodeError):
            evidence = {}
        if isinstance(evidence, dict):
            if isinstance(evidence.get("abi"), str) and evidence["abi"] in {"x86_64", "arm64-v8a"}:
                producer["abi"] = evidence["abi"]
            if isinstance(evidence.get("builder_image"), str) and re.fullmatch(r"sha256:[0-9a-f]{64}", evidence["builder_image"]):
                producer["builder_image"] = evidence["builder_image"]
            for name in ("completed", "configure_passed", "target_make_started"):
                if type(evidence.get(name)) is bool:
                    producer[name] = evidence[name]
            for name in ("jdk_source", "android_patch_source"):
                if isinstance(evidence.get(name), str) and re.fullmatch(r"[0-9a-f]{40}", evidence[name]):
                    producer[name] = evidence[name]
            for name in ("recipe_sha256", "input_lock_sha256", "adapted_patch_sha256"):
                if isinstance(evidence.get(name), str) and re.fullmatch(r"[0-9a-f]{64}", evidence[name]):
                    producer[name] = evidence[name]
            if isinstance(evidence.get("error_type"), str) and re.fullmatch(r"[A-Za-z][A-Za-z0-9_]{0,63}", evidence["error_type"]):
                producer["error_type"] = evidence["error_type"]
    events = [{"phase": event["phase"], "state": event["state"]} for event in list(phases)[-32:]
              if isinstance(event, dict) and isinstance(event.get("phase"), str)
              and re.fullmatch(r"[a-z0-9-]{1,64}", event["phase"])
              and event.get("state") in {"started", "completed", "failed"}]
    record = {"schema_version": 1, "kind": "failed-run-diagnostics", "completed": False,
              "distribution_ready": False, "android_smoke_verified": False,
              "authentication_requested": False, "game_assets_used": False,
              "ugn_source_revision": revision, "abi": abi, "producer_evidence": producer,
              "phase": phase if isinstance(phase, str) and re.fullmatch(r"[a-z0-9-]{1,64}", phase) else None,
              "error_type": error_type if isinstance(error_type, str) and re.fullmatch(r"[A-Za-z][A-Za-z0-9_]{0,63}", error_type) else "ProducerFailure",
              "phases": events, "logs": logs,
              "note": "Failure diagnostics only. No completed runtime, source archive or Android acceptance artifact."}
    write(target / "failure.json", record)
    return record


def completed_receipt(evidence, inventory, *, abi, image, recipe):
    require(evidence.get("completed") is True and type(evidence.get("exit_code")) is int
            and evidence["exit_code"] == 0
            and evidence.get("configure_passed") is True and evidence.get("target_make_started") is True,
            "Incomplete producer output cannot become an artifact")
    require(evidence.get("abi") == abi and evidence.get("builder_image") == image
            and evidence.get("jobs") == 1 and evidence.get("target_api") == 26
            and evidence.get("recipe_sha256") == recipe["tools/android/build_jre.py"]["sha256"]
            and evidence.get("input_lock_sha256") == recipe["tools/android/jre-inputs.lock.json"]["sha256"],
            "Producer recipe/build identity differs")
    require(inventory["abi"] == abi and inventory["acceptable_for_16k_compatibility_smoke"] is True
            and not inventory["failures"] and not inventory["unbundled_non_system_dependencies"],
            "Real runtime output failed complete ELF inspection")


def verify_exported_source(work, evidence):
    patch = work / "jdk25-ga-android.patch"
    index = work / "postpatch-source-inputs.json"
    require(patch.is_file() and not patch.is_symlink()
            and digest(patch) == evidence.get("adapted_patch_sha256"),
            "Adapted patch changed after producer completion")
    require(index.is_file() and not index.is_symlink()
            and digest(index) == evidence.get("postpatch_source_inputs_sha256"),
            "Postpatch source index changed after producer completion")
    value = json.loads(index.read_text())
    count = evidence.get("postpatch_source_input_count")
    require(type(value) is dict and value.get("schema_version") == 1
            and value.get("jdk_source") == evidence.get("jdk_source")
            and value.get("adapted_patch_sha256") == evidence.get("adapted_patch_sha256"),
            "Postpatch source index identity differs from the completed producer")
    require(type(count) is int and count > 0 and type(value.get("files")) is list
            and len(value["files"]) == count,
            "Postpatch source input count differs from the completed producer")


def export(out, work, inputs, recipe, source, revision, image, bootstrap, abi):
    evidence = json.loads((work / "build-evidence.json").read_text())
    files, links, archive_sha = read_archive(work / "runtime.tar.xz")
    inventory = inspect(files, links, evidence["abi"])
    completed_receipt(evidence, inventory, abi=abi, image=image, recipe=source)
    require(archive_sha == evidence["runtime_archive_sha256"], "Runtime archive changed after producer completion")
    verify_exported_source(work, evidence)
    lock = json.loads((recipe / "jre-inputs.lock.json").read_text())
    for name in ("jdk", "android_patch", "boot_jdk", "ndk"):
        require(check_input(inputs / lock[name]["filename"], lock[name]) == evidence["inputs"][name],
                "Pinned archive identity changed")
    require(any(name.startswith("legal/java.base/") for name in files)
            and "legal/ugn-ndk/NOTICE" in files, "Actual runtime licenses/notices missing")
    public = out / "public"
    public.mkdir()
    shutil.copyfile(work / "runtime.tar.xz", public / "runtime.tar.xz")
    write(public / "elf-inventory.json", inventory)
    # This explicit projection never publishes configure paths, environment or
    # raw operational logs. It deliberately contains no invented smoke fields.
    receipt = {key: evidence[key] for key in (
        "abi", "completed", "exit_code", "jdk_source", "android_patch_source", "builder_image",
        "inputs", "recipe_sha256", "input_lock_sha256", "original_patch_sha256",
        "adapted_patch_sha256", "patch_adapter_sha256", "postpatch_source_inputs_sha256",
        "postpatch_source_input_count", "target_api", "jobs", "target_link_flags", "ndk_tools", "headers",
        "runtime_archive_sha256", "runtime_archive_bytes")}
    receipt.update(schema_version=1, ugn_source_revision=revision, recipe_inputs=source,
                   bootstrap_base_image=bootstrap, distribution_ready=False, android_smoke_verified=False,
                   builder_packages_sha256=digest(out / "builder-packages.tsv"),
                   game_assets_used=False, authentication_requested=False,
                   files=[{"path": name, "sha256": hashlib.sha256(data).hexdigest(), "bytes": len(data)}
                          for name, data in sorted(files.items())], links=links)
    write(public / "source-build-receipt.json", receipt)
    shutil.copyfile(work / "postpatch-source-inputs.json", public / "postpatch-source-inputs.json")
    shutil.copyfile(out / "builder-packages.tsv", public / "builder-packages.tsv")
    source_offer(public / "corresponding-source.tar.xz", work, inputs, recipe, files, lock)
    (public / "README.txt").write_text(
        "Completed pinned-source compilation and ABI/dependency/16KiB inspection only.\n"
        "No Android runtime smoke, player authorization, resource preparation or gameplay pass.\n"
        "distribution_ready remains false. Review licensing before any distribution.\n"
        "corresponding-source.tar.xz contains full OpenJDK source, used original FCL patch, adapted patch and recipes.\n"
        "The receipt identifies the actual completed Docker image and its package inventory; the image is not uploaded.\n"
        "The locked Oracle boot JDK is build-only: fetch it separately; it is not an artifact.\n")
    checksums = "".join(digest(path) + "  " + path.name + "\n" for path in sorted(public.iterdir()))
    (public / "SHA256SUMS").write_text(checksums)


def source_offer(destination, work, inputs, recipe, files, lock):
    epoch = lock["jdk"]["source_date_epoch"]
    def source_metadata(info):
        info.uid = info.gid = 0
        info.uname = info.gname = ""
        info.mtime = epoch
        info.mode = 0o644
        return info
    with tarfile.open(destination, "w:xz") as archive:
        # Complete OpenJDK source plus the exact FCL source actually used.
        # The unused FCL ELF/font overlays, boot JDK and NDK are NOT exported.
        path = inputs / lock["jdk"]["filename"]
        archive.add(path, arcname="upstream/" + path.name, recursive=False, filter=source_metadata)
        original = original_patch(inputs, lock)
        add_bytes(archive, "fcl-original/jdk25u_android.diff", original, epoch)
        add_bytes(archive, "fcl-original/ATTRIBUTION.txt", (
            "Android port patch from " + lock["android_patch"]["repository"] + "\nCommit: "
            + lock["android_patch"]["commit"] + "\nOriginal patch SHA256: "
            + lock["android_patch"]["patch_sha256"]
            + "\nOnly this patch is used. Unused font/ELF overrides are excluded.\n").encode(), epoch)
        archive.add(work / "jdk25-ga-android.patch", arcname="jdk25-ga-android.patch", recursive=False, filter=source_metadata)
        for name in RECIPE + SUPPORT:
            archive.add(recipe / name, arcname="tools/android/" + name, recursive=False, filter=source_metadata)
        for name, data in files.items():
            if name.startswith("legal/"):
                add_bytes(archive, "runtime/" + name, data, epoch)


def add_bytes(archive, name, data, epoch):
    import io
    member = tarfile.TarInfo(name)
    member.size, member.mode, member.mtime = len(data), 0o644, epoch
    archive.addfile(member, io.BytesIO(data))


def original_patch(inputs, lock):
    spec = lock["android_patch"]
    name = "Android-OpenJDK-Build-" + spec["commit"] + "/" + spec["patch"]
    with tarfile.open(inputs / spec["filename"]) as archive:
        member = archive.getmember(name)
        require(member.isfile() and 0 < member.size < 4 * 1024 * 1024, "Original patch unavailable")
        with archive.extractfile(member) as stream:
            data = stream.read()
    require(hashlib.sha256(data).hexdigest() == spec["patch_sha256"], "Original patch checksum differs")
    return data


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--revision", required=True)
    parser.add_argument("--abi", choices=("x86_64", "arm64-v8a"), required=True)
    parser.add_argument("--base-image", required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--export-only", action="store_true", help=argparse.SUPPRESS)
    parser.add_argument("--image", help=argparse.SUPPRESS)
    args = parser.parse_args()
    def interrupted(_number, _frame):
        raise KeyboardInterrupt("Hosted producer interrupted")
    signal.signal(signal.SIGTERM, interrupted)
    require(os.environ.get("GITHUB_ACTIONS") == "true" and os.name == "posix", "Hosted Actions runner only")
    require(re.fullmatch(r"ubuntu:24\.04@sha256:[0-9a-f]{64}", args.base_image),
            "Pin the verified official Ubuntu24.04 registry manifest")
    if args.export_only:
        require(re.fullmatch(r"sha256:[0-9a-f]{64}", args.image or ""), "Actual completed image ID required")
        out = args.out.resolve()
        source = verified_source_identity(out, args.revision)
        export(out, out / "container-output/work", out / "inputs", out / "recipe", source,
               args.revision, args.image, args.base_image, args.abi)
        return
    require(not args.out.exists(), "Use a new runner-private output directory")
    args.out.mkdir()
    out = args.out.resolve()
    capacity(out, initial=True)
    producer = Producer(out)
    recipe, sources = source_snapshot(ROOT, args.revision, out)
    write(out / "source-identity.json", {"schema_version": 1, "revision": args.revision,
                                         "recipe_inputs": sources})
    context = recipe / "runtime-builder"
    def retain_failure(error):
        if (out / "failure-diagnostics").exists():
            return
        try:
            failure_diagnostics(out, abi=args.abi, revision=args.revision,
                                error_type=type(error).__name__, phase=producer.phase,
                                phases=producer.phases)
            print("UGN Java failed-run diagnostics saved separately", file=sys.stderr, flush=True)
        except BaseException as diagnostic_error:
            # Failure to write a diagnostic must never bypass owned cleanup.
            print("UGN Java failure diagnostics unavailable: " + type(diagnostic_error).__name__,
                  file=sys.stderr, flush=True)
    try:
        base_tag = "ugn-jre-bootstrap:" + producer.label
        producer.step(["docker", "build", "--iidfile", str(out / "base.iid"), "--build-arg",
                       "BASE_IMAGE=" + args.base_image, "--file", str(context / "Dockerfile.hosted-base"),
                       "--tag", base_tag, str(context)], "bootstrap-image")
        base = (out / "base.iid").read_text().strip()
        require(re.fullmatch(r"sha256:[0-9a-f]{64}", base), "Completed bootstrap image ID missing")
        require(subprocess.check_output(["docker", "image", "inspect", "--format={{.Id}}", base_tag],
                                        text=True).strip() == base, "Unique local bootstrap tag changed")
        producer.step(["docker", "build", "--iidfile", str(out / "builder.iid"), "--build-arg",
                       "BASE_IMAGE=" + base_tag, "--pull=false", "--file", str(context / "Dockerfile"), str(context)], "builder-image")
        image = (out / "builder.iid").read_text().strip()
        require(re.fullmatch(r"sha256:[0-9a-f]{64}", image), "Completed builder image ID missing")
        actual = json.loads(subprocess.check_output(["docker", "image", "inspect", image], text=True))[0]
        require(actual["Id"] == image and actual["Os"] == "linux" and actual["Architecture"] == "amd64",
                "Completed builder architecture/identity differs")
        inputs = out / "inputs"
        # Fetch from the committed snapshot, not ambient worktree code/URLs.
        producer.step(["python3", str(recipe / "fetch_jre_inputs.py"), "--out", str(inputs)], "locked-inputs")
        container_output = out / "container-output"
        container_output.mkdir()
        arguments = ["docker", "create", "--network=none", "--cpus=2", "--memory=6g", "--memory-swap=6g",
                     "--user", str(os.getuid()) + ":" + str(os.getgid()),
                     "--pids-limit=512", "--cap-drop=ALL", "--security-opt=no-new-privileges",
                     "--label", LABEL + "=" + producer.label,
                     "--mount", "type=bind,source=" + str(recipe) + ",target=/recipe,readonly",
                     "--mount", "type=bind,source=" + str(inputs) + ",target=/inputs,readonly",
                     "--mount", "type=bind,source=" + str(container_output) + ",target=/output", image,
                     "python3", "/recipe/build_jre.py", "--inputs", "/inputs", "--work", "/output/work",
                     "--abi", args.abi, "--builder-image", image]
        identifier = subprocess.check_output(arguments, text=True).strip()
        require(re.fullmatch(r"[0-9a-f]{64}", identifier), "Owned producer ID missing")
        producer.id = identifier
        write(out / "owned-producer.json", {"container_id": identifier, "label": producer.label})
        producer.owned_state()
        producer.step(["docker", "start", "--attach", identifier], "source-build")
        require(producer.owned_state()["ExitCode"] == 0 and not producer.owned_state()["Running"],
                "Producer did not complete successfully")
        capacity(out)
        producer.step(["docker", "cp", identifier + ":/opt/ugn-jre-builder/packages.tsv",
                       str(out / "builder-packages.tsv")], "copy-package-inventory")
        producer.step(["python3", str(recipe / "hosted_jre.py"), "--export-only", "--image", image,
                       "--revision", args.revision, "--abi", args.abi, "--base-image", args.base_image,
                       "--out", str(out)], "export-completed-source")
    except BaseException as error:
        retain_failure(error)
        raise
    finally:
        try:
            producer.stop()  # Evidence/storage failures must never bypass owned cleanup.
        except BaseException as cleanup_error:
            retain_failure(cleanup_error)
            raise


if __name__ == "__main__":
    main()
