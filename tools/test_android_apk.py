"""Universal APK inventory regressions; real ELF parsing runs on the built APK."""
import hashlib
import copy
import json
from io import BytesIO
import unittest
from zipfile import ZIP_DEFLATED, ZIP_STORED, ZipFile

from android.verify_apk import LIBRARY, native_libraries
from android.provenance import (ABIS, NATIVE_INPUTS, NDK_VERSION, build_manifest,
                                public_native_record, verify_build_manifest)
from android.collect_notices import selected_cargo_packages


def inspected_fixture(data, machine):
    # Isolate ABI inventory/dependency checks from the unchanged ELF parser.
    return {"machine": machine, "activity_entry": True, "game_entry": True,
            "online_session_entry": data != b"missing-jni",
            "needed": ["libarm-only.so"] if data == b"needs-arm-only" else ["libc.so"]}


def inspect(entries):
    output = BytesIO()
    with ZipFile(output, "w") as archive:
        for name, data, compression in entries:
            archive.writestr(name, data, compress_type=compression)
    with ZipFile(BytesIO(output.getvalue())) as archive:
        return native_libraries(archive, ("arm64-v8a", "x86_64"), inspected_fixture)


def entry(abi, data=b"native-fixture", name=LIBRARY, compression=ZIP_STORED):
    return (f"lib/{abi}/{name}", data, compression)


class UniversalNativeInventory(unittest.TestCase):
    def test_both_actual_abi_payloads_have_independent_machine_and_hash_records(self):
        result = inspect([entry("arm64-v8a", b"arm-library"), entry("x86_64", b"x86-library")])
        self.assertEqual(set(result), {"arm64-v8a", "x86_64"})
        self.assertEqual(result["arm64-v8a"][LIBRARY]["machine"], 183)
        self.assertEqual(result["x86_64"][LIBRARY]["machine"], 62)
        self.assertEqual(result["arm64-v8a"][LIBRARY]["sha256"], hashlib.sha256(b"arm-library").hexdigest())
        self.assertEqual(result["x86_64"][LIBRARY]["sha256"], hashlib.sha256(b"x86-library").hexdigest())

    def test_a_missing_game_library_in_either_abi_blocks_a_universal_package(self):
        for abi in ("arm64-v8a", "x86_64"):
            with self.subTest(abi=abi), self.assertRaisesRegex(ValueError, "missing"):
                inspect([entry(abi)])

    def test_unexpected_abi_and_compressed_native_code_are_refused(self):
        for extra in (entry("armeabi-v7a"), entry("x86_64", compression=ZIP_DEFLATED)):
            with self.subTest(extra=extra[0]), self.assertRaisesRegex(ValueError, "Unexpected ABI or compressed"):
                inspect([entry("arm64-v8a"), extra])

    def test_extra_native_libraries_and_system_shadows_are_refused(self):
        for name in ("libextra.so", "libc.so", "libc++_shared.so", "libc.so.1", "extra.dat"):
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "Unexpected native library"):
                inspect([entry("arm64-v8a"), entry("x86_64"), entry("arm64-v8a", name=name)])

    def test_dependencies_cannot_be_satisfied_by_an_unbundled_library(self):
        with self.assertRaisesRegex(ValueError, "dependency for x86_64"):
            inspect([entry("arm64-v8a"), entry("x86_64", b"needs-arm-only")])

    def test_missing_session_entry_in_either_native_game_blocks_packaging(self):
        for abi in ("arm64-v8a", "x86_64"):
            entries = [entry(candidate, b"missing-jni" if candidate == abi else b"native-fixture")
                       for candidate in ("arm64-v8a", "x86_64")]
            with self.subTest(abi=abi), self.assertRaisesRegex(ValueError, "session JNI"):
                inspect(entries)


class BuildProvenance(unittest.TestCase):
    def setUp(self):
        self.source = "a" * 40
        self.app_source = "b" * 40
        self.inputs = {name: "c" * 40 for name in NATIVE_INPUTS}
        self.record = {"schema_version": 1, "version": "0.1.0-preview.6",
                       "native_build_source_revision": self.source,
                       "native_input_objects": self.inputs.copy(),
                       "packaging_transform": {"tool": "llvm-strip", "ndk_version": NDK_VERSION,
                                               "tool_version": "20.0.0git", "tool_sha256": "9" * 64,
                                               "arguments": ["--strip-unneeded"]},
                       "libraries": {abi: {"source_revision": self.source,
                                           "completed": True, "exit_code": 0, "profile": "fast",
                                           "private_harness": False,
                                           "sha256": ("d" if abi == "arm64-v8a" else "e") * 64,
                                           "raw_sha256": ("1" if abi == "arm64-v8a" else "2") * 64,
                                           "raw_bytes": 120,
                                           "bytes": 100, "development_harness": False} for abi in ABIS}}
        self.libraries = {abi: {LIBRARY: {"sha256": self.record["libraries"][abi]["sha256"],
                                        "bytes": 100}} for abi in ABIS}
        self.manifest = build_manifest(self.app_source, "0.1.0-preview.6", self.inputs, self.record)

    def verify(self, manifest=None, record=None, libraries=None, inputs=None):
        return verify_build_manifest(self.manifest if manifest is None else manifest,
                                     self.record if record is None else record,
                                     self.app_source, "0.1.0-preview.6",
                                     self.inputs if inputs is None else inputs,
                                     self.libraries if libraries is None else libraries)

    def test_app_source_and_actual_native_build_source_remain_distinct(self):
        result = self.verify()
        self.assertEqual(result["app_source_revision"], self.app_source)
        self.assertEqual(result["native_build_source_revision"], self.source)

    def test_operational_paths_and_environment_are_excluded_from_public_asset(self):
        record = copy.deepcopy(self.record)
        record["target_directory"] = "C:/Users/PRIVATE_BUILDER/cache"
        record["environment"] = {"PRIVATE_SETTING": "PRIVATE_VALUE"}
        record["libraries"]["arm64-v8a"]["library_path"] = "C:/Users/PRIVATE_BUILDER/native.so"
        record["packaging_transform"]["tool_path"] = "C:/Users/PRIVATE_BUILDER/llvm-strip.exe"
        manifest = build_manifest(self.app_source, "0.1.0-preview.6", self.inputs, record)
        self.assertEqual(manifest, self.manifest)
        manifest["builder_path"] = record["target_directory"]
        with self.assertRaisesRegex(ValueError, "differs from independent"):
            self.verify(manifest=manifest)


    def test_wrong_native_hash_or_size_in_either_abi_is_refused(self):
        for abi in ABIS:
            for field, value in (("sha256", "f" * 64), ("bytes", 101),
                                 ("sha256", self.record["libraries"][abi]["raw_sha256"])):
                libraries = copy.deepcopy(self.libraries)
                libraries[abi][LIBRARY][field] = value
                with self.subTest(abi=abi, field=field), self.assertRaisesRegex(ValueError, "Packaged native bytes"):
                    self.verify(libraries=libraries)

    def test_unsupported_strip_commands_or_tool_identities_are_refused(self):
        for field, value in (("arguments", ["--strip-all"]), ("tool", "unreviewed-tool"),
                             ("ndk_version", "different-ndk"), ("tool_sha256", "0" * 64),
                             ("tool_version", "C:/PRIVATE_BUILDER/version")):
            record = copy.deepcopy(self.record)
            record["packaging_transform"][field] = value
            with self.subTest(field=field), self.assertRaises(ValueError):
                self.verify(record=record)

    def test_missing_or_inconsistent_raw_compiler_proof_is_refused(self):
        for field, value in (("raw_sha256", None), ("raw_bytes", 99)):
            record = copy.deepcopy(self.record)
            record["libraries"]["arm64-v8a"][field] = value
            with self.subTest(field=field), self.assertRaisesRegex(ValueError, "Raw native-build proof"):
                self.verify(record=record)

    def test_public_transform_cannot_be_relabelled_after_packaging(self):
        manifest = copy.deepcopy(self.manifest)
        manifest["native_packaging_transform"]["tool_sha256"] = "8" * 64
        with self.assertRaisesRegex(ValueError, "differs from independent"):
            self.verify(manifest=manifest)

    def test_external_proof_keeps_raw_and_staged_evidence_without_operational_paths(self):
        record = copy.deepcopy(self.record)
        record["target_directory"] = "C:/PRIVATE_BUILDER/cache"
        record["environment"] = {"PRIVATE_SETTING": "PRIVATE_VALUE"}
        record["packaging_transform"]["tool_path"] = "C:/PRIVATE_BUILDER/llvm-strip.exe"
        record["libraries"]["arm64-v8a"]["raw_path"] = "C:/PRIVATE_BUILDER/raw.so"
        public = public_native_record(record, "0.1.0-preview.6")
        self.assertNotIn("PRIVATE_", json.dumps(public))
        self.assertEqual(set(public), {"schema_version", "version", "native_build_source_revision",
                                      "native_input_objects", "packaging_transform", "libraries"})
        proof = public["libraries"]["arm64-v8a"]
        self.assertEqual(set(proof), {"source_revision", "completed", "exit_code", "profile",
                                     "private_harness", "development_harness", "raw_sha256",
                                     "raw_bytes", "sha256", "bytes"})
        self.assertEqual(proof["raw_sha256"], "1" * 64)
        self.assertEqual(proof["sha256"], "d" * 64)
        self.assertTrue(proof["completed"])
        self.assertIs(proof["development_harness"], False)
        self.assertEqual(self.verify(record=public), self.manifest)

    def test_incomplete_failed_or_private_compiler_runs_cannot_export_public_proof(self):
        for field, value in (("completed", False), ("exit_code", 1), ("profile", "qa"),
                             ("private_harness", True), ("development_harness", True)):
            record = copy.deepcopy(self.record)
            record["libraries"]["x86_64"][field] = value
            with self.subTest(field=field), self.assertRaisesRegex(ValueError, "completed public native"):
                public_native_record(record, "0.1.0-preview.6")

    def test_stale_native_input_proof_or_version_is_refused(self):
        record = copy.deepcopy(self.record)
        record["native_input_objects"]["crates"] = "f" * 40
        with self.assertRaisesRegex(ValueError, "Native Rust inputs differ"):
            self.verify(record=record)
        record = copy.deepcopy(self.record)
        record["version"] = "0.1.0-preview.5"
        with self.assertRaisesRegex(ValueError, "version is stale"):
            self.verify(record=record)

    def test_missing_abi_or_relabelled_build_source_is_refused(self):
        record = copy.deepcopy(self.record)
        del record["libraries"]["x86_64"]
        with self.assertRaisesRegex(ValueError, "Both independent ABI"):
            self.verify(record=record)
        manifest = copy.deepcopy(self.manifest)
        manifest["native_build_source_revision"] = self.app_source
        with self.assertRaisesRegex(ValueError, "differs from independent"):
            self.verify(manifest=manifest)


class UniversalLicenseCoverage(unittest.TestCase):
    def execute(self, arguments, missing_target=None, incomplete_metadata=False):
        target = arguments[arguments.index("--filter-platform") + 1] if arguments[1] == "metadata" else arguments[arguments.index("--target") + 1]
        architecture = "arm-only" if target.startswith("aarch64") else "x86-only"
        names = ["ugn-worlds-android", "common", architecture]
        if arguments[1] == "metadata":
            if incomplete_metadata and architecture == "x86-only":
                names.remove(architecture)
            return json.dumps({"packages": [{"id": name, "name": name, "version": "0.1.0"} for name in names]})
        return "" if target == missing_target else "\n".join(name + " v0.1.0" for name in names)

    def test_actual_both_architecture_closures_are_unioned_without_duplicates(self):
        result = selected_cargo_packages(self.execute)
        self.assertEqual({row["name"] for row in result}, {"ugn-worlds-android", "common", "arm-only", "x86-only"})
        self.assertEqual(len(result), 4)

    def test_a_missing_second_target_cannot_be_replaced_by_arm_coverage(self):
        with self.assertRaisesRegex(ValueError, "missing for x86_64"):
            selected_cargo_packages(lambda args: self.execute(args, missing_target="x86_64-linux-android"))

    def test_target_metadata_must_include_every_selected_runtime_dependency(self):
        with self.assertRaisesRegex(ValueError, "metadata differ for x86_64"):
            selected_cargo_packages(lambda args: self.execute(args, incomplete_metadata=True))



if __name__ == "__main__":
    unittest.main()
