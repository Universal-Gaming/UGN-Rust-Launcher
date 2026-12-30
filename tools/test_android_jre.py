"""JRE archive refusal/inventory behavior; no JVM, accounts or game resources."""
from datetime import date
import io
from pathlib import Path
import struct
import tarfile
import tempfile
import unittest

from android.jre_inventory import elf_info, inspect, read_archive
from android.stage_jre_smoke import CLASS, resolve_files, stage
from android.build_jre import check_input, unpack
from android.adapt_jre_patch import adapt, SOUND, MEMORY, INTERFACES
import hashlib
import zipfile


def native(alignment=16384, dependency="libc.so", executable=False):
    data = bytearray(512)
    data[:7] = b"\x7fELF\x02\x01\x01"
    struct.pack_into("<HH", data, 16, 3, 62)
    struct.pack_into("<Q", data, 32, 64)
    struct.pack_into("<HH", data, 54, 56, 2)
    struct.pack_into("<IIQQQQQQ", data, 64, 1, 7 if executable else 5, 0, 0, 0, 512, 512, alignment)
    struct.pack_into("<IIQQQQQQ", data, 120, 2, 4, 192, 192, 0, 64, 64, 8)
    strings = b"\0" + dependency.encode() + b"\0"
    struct.pack_into("<qQ", data, 192, 5, 320)
    struct.pack_into("<qQ", data, 208, 10, len(strings))
    struct.pack_into("<qQ", data, 224, 1, 1)
    data[320:320 + len(strings)] = strings
    return bytes(data)


def runtime():
    return {"release": b'JAVA_VERSION="25.0.5.1"\nJAVA_VERSION_DATE="2026-11-17"\nOS_ARCH="x86_64"\n',
            "bin/java": native(), "lib/server/libjvm.so": native(),
            "lib/libjli.so": native(), "lib/modules": b"fixture module image"}


class AndroidJreInventory(unittest.TestCase):
    def test_complete_released_16k_runtime_is_smoke_only_not_distribution_proof(self):
        report = inspect(runtime(), {}, "x86_64", date(2026, 12, 30))
        self.assertTrue(report["acceptable_for_16k_compatibility_smoke"])
        self.assertFalse(report["distribution_ready"])
        self.assertEqual(len(report["native_files"]), 3)

    def test_one_unaligned_runtime_library_blocks_the_whole_inventory(self):
        files = runtime(); files["lib/server/libjvm.so"] = native(alignment=4096)
        report = inspect(files, {}, "x86_64", date(2026, 12, 30))
        self.assertFalse(report["acceptable_for_16k_compatibility_smoke"])
        self.assertIn("Non-16KiB ELF: lib/server/libjvm.so", report["failures"])
        self.assertEqual(elf_info(files["lib/server/libjvm.so"], 62)["page_alignments"], [4096])

    def test_missing_cpp_dependency_cannot_be_claimed_as_an_android_system_library(self):
        files = runtime(); files["lib/server/libjvm.so"] = native(dependency="libc++_shared.so")
        report = inspect(files, {}, "x86_64", date(2026, 12, 30))
        self.assertEqual(report["unbundled_non_system_dependencies"], ["libc++_shared.so"])
        self.assertFalse(report["acceptable_for_16k_compatibility_smoke"])

    def test_future_runtime_and_writable_executable_code_are_rejected(self):
        files = runtime(); files["release"] = b'JAVA_VERSION="25.0.6"\nJAVA_VERSION_DATE="2027-01-19"\n'
        files["bin/java"] = native(executable=True)
        report = inspect(files, {}, "x86_64", date(2026, 12, 30))
        self.assertIn("Runtime release date is in the future", report["failures"])
        self.assertIn("Executable writable segment/stack: bin/java", report["failures"])

    def test_wrong_abi_and_flat_native_name_collisions_are_refused(self):
        report = inspect(runtime(), {}, "arm64-v8a", date(2026, 12, 30))
        self.assertFalse(report["acceptable_for_16k_compatibility_smoke"])
        self.assertTrue(any("Wrong Android ELF" in failure for failure in report["failures"]))
        files = runtime(); files["another/libjli.so"] = native(dependency="libm.so")
        with self.assertRaisesRegex(ValueError, "Different code shares"):
            inspect(files, {}, "x86_64", date(2026, 12, 30))

    def test_parent_and_link_escape_cannot_be_extracted_or_inspected(self):
        for name, target in (("../escape", None), ("lib/link", "../../../outside")):
            output = io.BytesIO()
            with tarfile.open(fileobj=output, mode="w:xz") as archive:
                member = tarfile.TarInfo(name)
                if target is None:
                    member.size = 1; archive.addfile(member, io.BytesIO(b"x"))
                else:
                    member.type = tarfile.SYMTYPE; member.linkname = target; archive.addfile(member)
            with tempfile.TemporaryDirectory() as directory:
                path = Path(directory) / "fixture.tar.xz"; path.write_bytes(output.getvalue())
                with self.assertRaises(ValueError): read_archive(path)

    def test_staging_keeps_actual_native_bytes_out_of_writable_assets_and_deduplicates_aliases(self):
        fixture = b"\xca\xfe\xba\xbe\0\0\0Efixture"
        with tempfile.TemporaryDirectory() as directory:
            out = Path(directory) / "payload"
            manifest = stage(runtime(), {"lib/server/libjli.so": "lib/libjli.so"}, "x86_64", "a" * 64,
                             {CLASS: fixture, CLASS.replace(".class", "$Result.class"): fixture}, out)
            self.assertFalse(manifest["trusted_for_distribution"])
            self.assertTrue(manifest["compatibility_only"])
            self.assertEqual(manifest["launcher"], "libugn_jre_bin_java.so")
            self.assertEqual(len(manifest["fixture_files"]), 2)
            self.assertEqual(len(list((out / "jniLibs/x86_64").iterdir())), 3)
            self.assertEqual((out / "jniLibs/x86_64/libugn_jre_bin_java.so").read_bytes(), runtime()["bin/java"])
            self.assertFalse(any(path.read_bytes().startswith(b"\x7fELF") for path in (out / "assets").rglob("*") if path.is_file()))
            self.assertIn("lib/server/libjli.so", [item["path"] for item in manifest["native_files"]])
            with self.assertRaisesRegex(ValueError, "Preserve"):
                stage(runtime(), {}, "x86_64", "a" * 64, {CLASS: fixture}, out)

    def test_staging_rejects_bad_runtime_old_bytecode_and_links_before_output(self):
        fixture = b"\xca\xfe\xba\xbe\0\0\0Efixture"
        with tempfile.TemporaryDirectory() as directory:
            out = Path(directory) / "payload"
            files = runtime(); files["lib/libjli.so"] = native(alignment=4096)
            with self.assertRaisesRegex(ValueError, "Runtime failed"):
                stage(files, {}, "x86_64", "a" * 64, {CLASS: fixture}, out)
            with self.assertRaisesRegex(ValueError, "Java25"):
                stage(runtime(), {}, "x86_64", "a" * 64, {CLASS: fixture.replace(b"E", b"D", 1)}, out)
            with self.assertRaisesRegex(ValueError, "Cyclic"):
                stage(runtime(), {"a": "b", "b": "a"}, "x86_64", "a" * 64, {CLASS: fixture}, out)
            self.assertFalse(out.exists())

    def test_transitive_link_resolution_never_uses_host_filesystem(self):
        self.assertEqual(resolve_files({"data": b"original"}, {"second": "data", "first": "second"})["first"], b"original")
        with self.assertRaisesRegex(ValueError, "regular file"):
            resolve_files({}, {"data": "missing"})

    def test_pinned_build_input_rejects_tamper_and_zip_parent_before_extraction(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "source.tar.gz"; path.write_bytes(b"verified input")
            spec = {"sha256": hashlib.sha256(path.read_bytes()).hexdigest(), "bytes": path.stat().st_size}
            self.assertEqual(check_input(path, spec)["sha256"], spec["sha256"])
            path.write_bytes(b"tampered input")
            with self.assertRaisesRegex(ValueError, "checksum"):
                check_input(path, spec)
            archive = Path(directory) / "bad.zip"
            with zipfile.ZipFile(archive, "w") as output:
                output.writestr("../escape", b"untrusted")
            with self.assertRaisesRegex(ValueError, "escapes"):
                unpack(archive, Path(directory) / "staging")
            self.assertFalse((Path(directory) / "escape").exists())

    def test_ndk_links_cannot_escape_or_redirect_an_archive_write(self):
        for entries in (("../../outside", None), ("regular", "root/link/overwrite")):
            with tempfile.TemporaryDirectory() as directory:
                archive = Path(directory) / "bad.zip"
                with zipfile.ZipFile(archive, "w") as output:
                    link = zipfile.ZipInfo("root/link")
                    link.create_system = 3
                    link.external_attr = 0o120777 << 16
                    output.writestr(link, entries[0])
                    output.writestr("root/regular", b"kept")
                    if entries[1]:
                        output.writestr(entries[1], b"refused")
                with self.assertRaisesRegex(ValueError, "escapes|writes through"):
                    unpack(archive, Path(directory) / "staging")
                self.assertFalse((Path(directory) / "outside").exists())

    def test_reviewed_ga_adaptation_preserves_other_blocks_and_refuses_changed_context(self):
        def block(name, content):
            return "diff --git a/" + name + " b/" + name + "\n" + content
        unrelated = block("unchanged.cpp", "original unrelated hunk\n")
        memory = " // utility functions\n \n bool os::available_memory(physical_memory_size_type& value) {\n"
        original = (block(SOUND, "original pinned sound hunk\n") + block(MEMORY, memory)
                    + block(INTERFACES, "int getifaddrs(ifaddrs** out)\nvoid freeifaddrs(ifaddrs* list)\n")
                    + unrelated).encode()
        result = adapt(original, hashlib.sha256(original).hexdigest()).decode()
        self.assertTrue(result.endswith(unrelated))
        self.assertIn("julong os::Linux::available_memory_in_container()", result)
        self.assertNotIn("os_perf_linux.cpp", result)
        with self.assertRaisesRegex(ValueError, "checksum"):
            adapt(original + b"changed", hashlib.sha256(original).hexdigest())
        changed = original.replace(b"// utility functions", b"// changed context")
        with self.assertRaisesRegex(ValueError, "context"):
            adapt(changed, hashlib.sha256(changed).hexdigest())


if __name__ == "__main__":
    unittest.main()
