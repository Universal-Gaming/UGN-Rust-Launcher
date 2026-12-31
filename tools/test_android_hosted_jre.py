"""Original synthetic source/ELF fixtures only; no Docker/JVM/network acceptance."""
import copy
import hashlib
import json
from pathlib import Path
import subprocess
import tarfile
import tempfile
import unittest
from unittest.mock import patch

from android.hosted_jre import (Producer, RECIPE, SUPPORT, add_bytes, completed_receipt,
                               original_patch, source_offer, verify_exported_source,
                               verified_source_identity)
from android.jre_inventory import inspect
from test_android_jre import native, runtime


class HostedSourceBoundary(unittest.TestCase):
    def test_changed_exported_patch_index_or_count_cannot_claim_the_completed_source(self):
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            original_patch_bytes = b"original post-adaptation fixture patch\n"
            patch_path = work / "jdk25-ga-android.patch"
            index_path = work / "postpatch-source-inputs.json"
            patch_path.write_bytes(original_patch_bytes)
            patch_hash = hashlib.sha256(original_patch_bytes).hexdigest()
            value = {"schema_version": 1, "jdk_source": "1" * 40,
                     "adapted_patch_sha256": patch_hash, "files": [
                         {"path": "original/one.fixture", "kind": "file", "sha256": "2" * 64, "bytes": 4},
                         {"path": "original/two.fixture", "kind": "file", "sha256": "3" * 64, "bytes": 8}]}
            original_index = (json.dumps(value) + "\n").encode()
            index_path.write_bytes(original_index)
            evidence = {"jdk_source": "1" * 40, "adapted_patch_sha256": patch_hash,
                        "postpatch_source_inputs_sha256": hashlib.sha256(original_index).hexdigest(),
                        "postpatch_source_input_count": 2}
            verify_exported_source(work, evidence)
            patch_path.write_bytes(b"a different retained patch")
            with self.assertRaisesRegex(ValueError, "Adapted patch changed"):
                verify_exported_source(work, evidence)
            patch_path.write_bytes(original_patch_bytes)
            index_path.write_bytes(original_index + b"\n")
            with self.assertRaisesRegex(ValueError, "source index changed"):
                verify_exported_source(work, evidence)
            index_path.write_bytes(original_index)
            for wrong_count in (1, 3, True, 0):
                with self.subTest(count=wrong_count), self.assertRaisesRegex(ValueError, "input count differs"):
                    verify_exported_source(work, dict(evidence, postpatch_source_input_count=wrong_count))
            changed = dict(value, jdk_source="4" * 40)
            changed_index = json.dumps(changed).encode()
            index_path.write_bytes(changed_index)
            with self.assertRaisesRegex(ValueError, "index identity differs"):
                verify_exported_source(work, dict(evidence,
                    postpatch_source_inputs_sha256=hashlib.sha256(changed_index).hexdigest()))
            self.assertEqual(patch_path.read_bytes(), original_patch_bytes)
            self.assertEqual(index_path.read_bytes(), changed_index)

    def test_wrong_revision_cannot_relabel_the_original_recipe_snapshot(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            sources = {}
            for name in RECIPE + SUPPORT:
                path = root / "recipe" / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(b"original exact recipe fixture")
                sources["tools/android/" + name] = {"sha256": hashlib.sha256(path.read_bytes()).hexdigest()}
            envelope = {"schema_version": 1, "revision": "1" * 40, "recipe_inputs": sources}
            (root / "source-identity.json").write_text(json.dumps(envelope))
            self.assertEqual(verified_source_identity(root, "1" * 40), sources)
            with self.assertRaisesRegex(ValueError, "revision differs"):
                verified_source_identity(root, "2" * 40)
            (root / "recipe/build_jre.py").write_bytes(b"changed original fixture")
            with self.assertRaisesRegex(ValueError, "snapshot changed"):
                verified_source_identity(root, "1" * 40)

    def test_incomplete_wrong_source_abi_or_failed_elf_output_cannot_be_exported(self):
        recipe = {"tools/android/build_jre.py": {"sha256": "a" * 64},
                  "tools/android/jre-inputs.lock.json": {"sha256": "b" * 64}}
        evidence = {"completed": True, "exit_code": 0, "configure_passed": True,
                    "target_make_started": True, "abi": "x86_64", "builder_image": "sha256:" + "c" * 64,
                    "jobs": 1, "target_api": 26, "recipe_sha256": "a" * 64, "input_lock_sha256": "b" * 64}
        inventory = inspect(runtime(), {}, "x86_64")
        def validate(value, actual=inventory):
            completed_receipt(value, actual, abi="x86_64", image="sha256:" + "c" * 64, recipe=recipe)
        validate(evidence)
        for key, value in (("completed", False), ("exit_code", False), ("target_make_started", False),
                           ("abi", "arm64-v8a"), ("builder_image", "sha256:" + "d" * 64),
                           ("recipe_sha256", "e" * 64), ("input_lock_sha256", "f" * 64)):
            changed = dict(evidence, **{key: value})
            with self.assertRaises(ValueError):
                validate(changed)
        damaged = runtime()
        damaged["lib/server/libjvm.so"] = native(alignment=4096)
        with self.assertRaises(ValueError):
            validate(evidence, inspect(damaged, {}, "x86_64"))

    def test_corresponding_source_contains_used_patch_not_unused_fonts_boot_or_ndk(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            inputs, work, recipe = [root / name for name in ("inputs", "work", "recipe")]
            for folder in (inputs, work, recipe):
                folder.mkdir()
            original = b"original Android patch fixture\n"
            commit = "1" * 40
            lock = {"jdk": {"filename": "original-jdk-source.tar.gz", "source_date_epoch": 1},
                    "android_patch": {"filename": "fcl-source.tar.gz", "commit": commit,
                                      "repository": "https://github.com/FCL-Team/Android-OpenJDK-Build",
                                      "patch": "patches/jdk25u_android.diff",
                                      "patch_sha256": hashlib.sha256(original).hexdigest()}}
            (inputs / lock["jdk"]["filename"]).write_bytes(b"original complete source archive fixture")
            (inputs / "oracle-boot.tar.gz").write_bytes(b"must never be uploaded")
            (inputs / "ndk.zip").write_bytes(b"must never be uploaded")
            with tarfile.open(inputs / lock["android_patch"]["filename"], "w:gz") as archive:
                prefix = "Android-OpenJDK-Build-" + commit + "/"
                add_bytes(archive, prefix + "patches/jdk25u_android.diff", original, 1)
                add_bytes(archive, prefix + "unused/Lucida.ttf", b"original excluded font fixture", 1)
                add_bytes(archive, prefix + "unused/libawt_xawt.so", b"original excluded ELF fixture", 1)
            (work / "jdk25-ga-android.patch").write_bytes(b"reviewed original adaptation fixture")
            for name in RECIPE + SUPPORT:
                path = recipe / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(b"original recipe fixture")
            target = root / "offer.tar.xz"
            source_offer(target, work, inputs, recipe, {"legal/java.base/LICENSE": b"original license fixture"}, lock)
            with tarfile.open(target) as archive:
                names = archive.getnames()
                self.assertIn("upstream/original-jdk-source.tar.gz", names)
                self.assertIn("runtime/legal/java.base/LICENSE", names)
                self.assertEqual(archive.extractfile("fcl-original/jdk25u_android.diff").read(), original)
                self.assertFalse(any(term in name for name in names for term in
                                     ("Lucida", "libawt", "oracle", "ndk.zip", "fcl-source.tar.gz")))
                self.assertTrue(all(member.mtime == 1 for member in archive.getmembers()))
            changed = copy.deepcopy(lock)
            changed["android_patch"]["patch_sha256"] = "0" * 64
            with self.assertRaisesRegex(ValueError, "checksum"):
                original_patch(inputs, changed)

    def test_owned_stop_timeout_falls_back_and_unknown_identity_is_never_killed(self):
        with tempfile.TemporaryDirectory() as directory:
            producer = Producer(Path(directory))
            producer.id = "a" * 64
            with patch.object(producer, "owned_state", side_effect=[{"Running": True}, {"Running": True},
                                                                    {"Running": False}]), \
                 patch("android.hosted_jre.subprocess.run", side_effect=[subprocess.TimeoutExpired("stop", 25), None]) as run:
                producer.stop()
                self.assertEqual(run.call_args_list[0].args[0][-1], producer.id)
                self.assertEqual(run.call_args_list[1].args[0], ["docker", "kill", producer.id])
            with patch.object(producer, "owned_state", side_effect=ValueError("wrong label")), \
                 patch("android.hosted_jre.subprocess.run") as run:
                with self.assertRaises(ValueError):
                    producer.stop()
                run.assert_not_called()


if __name__ == "__main__":
    unittest.main()
