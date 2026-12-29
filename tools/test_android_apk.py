"""Universal APK inventory regressions; real ELF parsing runs on the built APK."""
import hashlib
from io import BytesIO
import unittest
from zipfile import ZIP_DEFLATED, ZIP_STORED, ZipFile

from android.verify_apk import LIBRARY, native_libraries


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

    def test_one_abi_cannot_satisfy_the_other_abis_native_dependency(self):
        with self.assertRaisesRegex(ValueError, "dependency for x86_64"):
            inspect([entry("arm64-v8a"), entry("arm64-v8a", name="libarm-only.so"),
                     entry("x86_64", b"needs-arm-only")])

    def test_missing_session_entry_in_either_native_game_blocks_packaging(self):
        for abi in ("arm64-v8a", "x86_64"):
            entries = [entry(candidate, b"missing-jni" if candidate == abi else b"native-fixture")
                       for candidate in ("arm64-v8a", "x86_64")]
            with self.subTest(abi=abi), self.assertRaisesRegex(ValueError, "session JNI"):
                inspect(entries)


if __name__ == "__main__":
    unittest.main()
