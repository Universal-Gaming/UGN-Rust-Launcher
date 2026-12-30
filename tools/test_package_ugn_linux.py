"""Integrity boundaries for the Linux distribution; actual ELF/UI probes run separately."""
import hashlib
import copy
import io
import json
from pathlib import Path
import struct
import tarfile
import tempfile
import unittest
from unittest.mock import patch
from zipfile import ZipFile

import package_ugn_linux as package


class LinuxPackageTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)

    def test_only_executable_x64_elf_is_accepted(self):
        header = bytearray(64)
        header[:7] = b"\x7fELF\x02\x01\x01"
        path = self.root / "program"
        for kind, machine, accepted in [(2, 62, True), (3, 62, True), (1, 62, False),
                                         (2, 183, False), (2, 3, False)]:
            struct.pack_into("<HH", header, 16, kind, machine)
            path.write_bytes(header)
            if accepted:
                package.elf_x64(path)
            else:
                with self.assertRaises(ValueError):
                    package.elf_x64(path)
        path.write_bytes(b"MZ" + bytes(62))
        with self.assertRaises(ValueError):
            package.elf_x64(path)

    def source_archive(self, revision, extra=None):
        path = self.root / "source.tar.gz"
        names = ["Cargo.lock", "launcher/Cargo.lock", "research-lock.json", "LICENSE"]
        with tarfile.open(path, "w:gz", format=tarfile.PAX_FORMAT,
                          pax_headers={"comment": revision}) as archive:
            for name in names:
                data = (name + "\n").encode()
                source = self.root / "checkout" / name
                source.parent.mkdir(parents=True, exist_ok=True)
                source.write_bytes(data)
                entry = tarfile.TarInfo(name)
                entry.size = len(data)
                archive.addfile(entry, io.BytesIO(data))
            if extra:
                archive.addfile(extra)
        return path

    def test_source_commit_and_every_build_input_must_match(self):
        revision = "a" * 40
        path = self.source_archive(revision)
        checksum = package.digest(path)
        package.verify_source_archive(path, checksum, revision, self.root / "checkout")
        with self.assertRaisesRegex(ValueError, "annotation"):
            package.verify_source_archive(path, checksum, "b" * 40, self.root / "checkout")
        (self.root / "checkout/launcher/Cargo.lock").write_text("changed")
        with self.assertRaisesRegex(ValueError, "differs from archive"):
            package.verify_source_archive(path, checksum, revision, self.root / "checkout")
        with self.assertRaisesRegex(ValueError, "checksum"):
            package.verify_source_archive(path, "0" * 64, revision, self.root / "checkout")

    def test_unarchived_build_input_cannot_hide_behind_a_valid_source_archive(self):
        path = self.source_archive("a" * 40)
        (self.root / "checkout/untracked.rs").write_text("untracked build input")
        with self.assertRaisesRegex(ValueError, "extra or missing"):
            package.verify_source_archive(path, package.digest(path), "a" * 40, self.root / "checkout")

    def test_build_record_binds_compiler_outputs_source_and_public_flags(self):
        binaries = self.root / "binaries"
        binaries.mkdir()
        programs = {}
        for name in package.PROGRAMS:
            path = binaries / name
            path.write_bytes(("actual compiled fixture " + name).encode())
            programs[name] = {"sha256": package.digest(path), "size": path.stat().st_size}
        identity = {"source_tree": "b" * 40, "native_input_git_objects": {
            name: hashlib.sha1(name.encode()).hexdigest() for name in package.NATIVE_GIT_INPUTS}}
        record = {"schema_version": 1, "success": True, "source_revision": "a" * 40,
                  "source_archive_sha256": "c" * 64, **identity, "programs": programs,
                  "build_environment": dict(package.BUILD_ENVIRONMENT),
                  "toolchain": {"rustc": "rustc 1.100.1 (controlled fixture)", "cargo": "cargo 1.100.1 (controlled fixture)"},
                  "compilations": [
                      {"role": "native", "cwd": "source", "command": package.NATIVE_COMMAND, "exit_code": 0},
                      {"role": "launcher", "cwd": "source/launcher", "command": package.LAUNCHER_COMMAND, "exit_code": 0}]}
        path = self.root / "compiler-record.json"

        def check(value, pin=None):
            path.write_text(json.dumps(value))
            return package.verify_build_record(path, pin or package.digest(path), "a" * 40, "c" * 64,
                                               identity, binaries)

        check(record)
        for mutation in ("source_revision", "source_tree", "source_archive_sha256", "native_input_git_objects",
                         "programs", "build_environment", "compilations", "success"):
            invalid = copy.deepcopy(record)
            invalid[mutation] = False
            with self.subTest(mutation=mutation), self.assertRaises(ValueError):
                check(invalid)
        with self.assertRaisesRegex(ValueError, "checksum"):
            check(record, "0" * 64)
        (binaries / "horizon-client").write_bytes(b"old native binary relabeled with new source")
        with self.assertRaisesRegex(ValueError, "compiler output"):
            check(record)

    def test_source_traversal_and_unexpected_links_are_refused(self):
        for name, kind, target in [("../outside", tarfile.REGTYPE, ""),
                                    ("secret", tarfile.SYMTYPE, "../../elsewhere"),
                                    ("device", tarfile.FIFOTYPE, "")]:
            with self.subTest(name=name):
                entry = tarfile.TarInfo(name)
                entry.type, entry.linkname = kind, target
                path = self.source_archive("a" * 40, entry)
                with self.assertRaises(ValueError):
                    package.verify_source_archive(path, package.digest(path), "a" * 40,
                                                  self.root / "checkout")

    def exporter_archive(self, extra=None, checksum=None):
        content = b"original exporter fixture"
        name = "client/dev/horizonlab/parity/PrepareWorker.class"
        actual = hashlib.sha256(content).hexdigest()
        manifest = {"key": "f" * 64, "classes": {name: checksum or actual}}
        records = {"exporters/" + name: actual}
        raw = json.dumps(manifest).encode()
        records["exporters/manifest.json"] = hashlib.sha256(raw).hexdigest()
        path = self.root / "exporters.zip"
        with ZipFile(path, "w") as archive:
            archive.writestr("payload/exporters/manifest.json", raw)
            archive.writestr("payload/exporters/" + name, content)
            if extra:
                records["exporters/" + extra] = actual
                archive.writestr("payload/exporters/" + extra, content)
        return path, records, content

    def test_exporters_are_exact_and_only_original_classes_are_copied(self):
        path, records, expected = self.exporter_archive()
        with ZipFile(path) as archive:
            package.stage_exporters(archive, records, self.root / "valid", "f" * 64)
        self.assertEqual((self.root / "valid/exporters/client/dev/horizonlab/parity/PrepareWorker.class")
                         .read_bytes(), expected)
        for extra, checksum, key in [("game.jar", None, "f" * 64),
                                       (None, "0" * 64, "f" * 64), (None, None, "e" * 64)]:
            path, records, _ = self.exporter_archive(extra, checksum)
            rejected = self.root / "rejected"
            with ZipFile(path) as archive, self.assertRaises(ValueError):
                package.stage_exporters(archive, records, rejected, key)
            self.assertFalse(rejected.exists(), "Rejected inputs must not partially stage classes")

    def test_public_metadata_requires_real_boolean_owner_gate(self):
        package.validate_authorization({"ugn_authorization": {
            "required_for_gameplay": True, "development_harness": False}})
        for value in [None, {}, {"required_for_gameplay": 1, "development_harness": 0},
                      {"required_for_gameplay": False, "development_harness": False},
                      {"required_for_gameplay": True, "development_harness": True}]:
            with self.subTest(value=value), self.assertRaises(ValueError):
                package.validate_authorization({"ugn_authorization": value})

    def test_launcher_metadata_rejects_harness_missing_gate_or_missing_compiled_app_id(self):
        valid = {"gameplay_requires_owner": True, "development_harness": False, "sign_in_configured": True}
        package.validate_launcher_account(valid)
        for key in valid:
            for replacement in (None, not valid[key], int(valid[key])):
                value = dict(valid)
                value[key] = replacement
                with self.subTest(key=key, replacement=replacement), self.assertRaises(ValueError):
                    package.validate_launcher_account(value)
            value = dict(valid)
            value.pop(key)
            with self.assertRaises(ValueError):
                package.validate_launcher_account(value)

    def test_tar_preserves_executable_bytes_and_refuses_private_paths(self):
        payload = self.root / "payload"
        payload.mkdir()
        program = payload / "UGN-Rust-Launcher"
        program.write_bytes(b"genuine program fixture")
        program.chmod(0o755)
        archive_path = self.root / "bundle.tar.gz"
        package.write_tar(payload, archive_path)
        with tarfile.open(archive_path) as archive:
            entry = archive.getmember("UGN-Rust-Launcher/UGN-Rust-Launcher")
            self.assertEqual(archive.extractfile(entry).read(), b"genuine program fixture")
            self.assertEqual((entry.uid, entry.gid, entry.mtime), (0, 0, 0))
            self.assertFalse(entry.issym())
        private = payload / ".local/accounts.json"
        private.parent.mkdir()
        private.write_text("private sentinel")
        with self.assertRaises(ValueError):
            package.write_tar(payload, self.root / "bad.tar.gz")

    def test_legal_files_preserve_nested_notices_and_fail_unknown_or_missing_terms(self):
        source = self.root / "crate"
        source.mkdir()
        manifest = source / "Cargo.toml"
        manifest.write_text("fixture")
        legal = source / "vendor/LICENSE-MIT"
        legal.parent.mkdir()
        legal.write_bytes(b"Real upstream copyright and permission terms\n")
        info = {"name": "fixture", "manifest_path": str(manifest), "license": "MIT"}
        self.assertEqual(package.license_sources(info, source), [legal])
        with self.assertRaisesRegex(ValueError, "no declared license"):
            package.license_sources({**info, "license": None}, source)
        legal.unlink()
        with self.assertRaisesRegex(ValueError, "Missing"):
            package.license_sources(info, source)

    def test_reviewed_canonical_case_retains_complete_original_crate_and_has_no_general_fallback(self):
        source = self.root / "cms-0.2.3.crate"
        content = b"Exact published source archive fixture with original attribution"
        source.write_bytes(content)
        checksum = package.digest(source)
        metadata = {"name": "cms", "version": "0.2.3", "license": "Apache-2.0 OR MIT"}
        entry = {"canonical_terms_exception": True, "license": metadata["license"],
                 "published_crate_sha256": checksum,
                 "published_crate_source": "https://crates.io/api/v1/crates/cms/0.2.3/download"}
        payload = self.root / "legal"
        record = package.retain_reviewed_published_source(metadata, entry, source, checksum, payload, "cms-fixture")
        self.assertEqual((payload / record["path"]).read_bytes(), content)
        self.assertEqual(record["sha256"], checksum)
        for invalid in ({**metadata, "name": "unknown"}, {**metadata, "license": "MIT"},
                        {**metadata, "version": "0.2.4"}):
            with self.assertRaisesRegex(ValueError, "Unreviewed"):
                package.retain_reviewed_published_source(invalid, entry, source, checksum, payload, "refused")
        source.write_bytes(b"different crate archive")
        with self.assertRaisesRegex(ValueError, "checksum"):
            package.retain_reviewed_published_source(metadata, entry, source, checksum, payload, "refused")

    def test_selected_linux_dependency_union_copies_exact_legal_bytes_and_checks_archive_pin(self):
        root, cache, payload = self.root / "source", self.root / "cache", self.root / "payload"
        root.mkdir()
        (root / "launcher").mkdir()
        supplements = root / "packaging/ugn-auth-licenses"
        supplements.mkdir(parents=True)
        (supplements / "provenance.json").write_text('{"schema":1,"packages":{}}')
        (root / "LICENSE").write_text("Original project license text")
        crate = cache / "registry/src/index.crates.io-1949cf8c6b5b557f/public-math-1.0.0"
        crate.mkdir(parents=True)
        (crate / "Cargo.toml").write_text("Registry manifest fixture")
        (crate / "LICENSE-MIT").write_bytes(b"Original registry copyright\nPermission text retained verbatim\n")
        archive = cache / "registry/cache/index.crates.io-1949cf8c6b5b557f/public-math-1.0.0.crate"
        archive.parent.mkdir(parents=True)
        archive.write_bytes(b"Pinned public crate archive fixture")
        lock = ('[[package]]\nname="public-math"\nversion="1.0.0"\n'
                'source="registry+https://github.com/rust-lang/crates.io-index"\nchecksum="' + package.digest(archive) + '"\n')
        for directory in (root, root / "launcher"):
            (directory / "Cargo.lock").write_text(lock)
        dependency = {"id": "registry-public-math", "name": "public-math", "version": "1.0.0",
                      "source": "registry+https://github.com/rust-lang/crates.io-index", "license": "MIT",
                      "manifest_path": str(crate / "Cargo.toml")}

        def metadata(args, cwd):
            names = ["horizon-launcher"] if cwd == root / "launcher" else ["horizon-game", "horizon-prepare", "horizon-client-lib", "horizon-server"]
            packages, nodes = [dependency], [{"id": dependency["id"], "deps": []}]
            for name in names:
                path = (root / "launcher" if name == "horizon-launcher" else root / "crates" / name) / "Cargo.toml"
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text("Owned manifest fixture")
                packages.append({"id": name, "name": name, "version": "0.1.0", "source": None,
                                 "license": "MIT", "manifest_path": str(path)})
                nodes.append({"id": name, "deps": [{"pkg": dependency["id"], "dep_kinds": [{"kind": None}]},
                                                     {"pkg": "unbuilt-dev-only", "dep_kinds": [{"kind": "dev"}]}]})
            return json.dumps({"packages": packages, "resolve": {"nodes": nodes}})

        with patch.object(package, "ROOT", root), patch.object(package, "run", side_effect=metadata), \
                patch.dict(package.os.environ, {"CARGO_HOME": str(cache)}):
            result = package.collect_rust_licenses(payload, "a" * 64)
            index = json.loads((payload / "LICENSES/Rust-Dependencies.json").read_text())
            self.assertEqual(result["packages"], 6)
            external = next(item for item in index["packages"] if item["name"] == "public-math")
            self.assertEqual(external["source_archive_sha256"], package.digest(archive))
            self.assertEqual(external["spdx_expression"], "MIT")
            for name, checksum in external["files"].items():
                self.assertEqual((payload / name).read_bytes(), (crate / "LICENSE-MIT").read_bytes())
                self.assertEqual(package.digest(payload / name), checksum)
            # A reviewed supplement is valid only for this published package's
            # exact VCS identity and declaration, and must retain its real bytes.
            (crate / "LICENSE-MIT").unlink()
            vcs = crate / ".cargo_vcs_info.json"
            vcs.write_text(json.dumps({"git": {"sha1": "b" * 40}}))
            original = supplements / "public-math-source/LICENSE-MIT"
            original.parent.mkdir()
            original.write_bytes(b"Original upstream copyright and permission text fixture\n")
            entry = {"license": "MIT", "upstream_commit": "b" * 40,
                     "files": [{"path": "public-math-source/LICENSE-MIT", "sha256": package.digest(original)}]}
            (supplements / "provenance.json").write_text(json.dumps({"schema": 1, "packages": {"public-math@1.0.0": entry}}))
            with patch.object(package.published_notices, "SUPPLEMENTS", supplements):
                target = self.root / "supplemented"
                package.collect_rust_licenses(target, "a" * 64)
                index = json.loads((target / "LICENSES/Rust-Dependencies.json").read_text())
                external = next(item for item in index["packages"] if item["name"] == "public-math")
                self.assertEqual(external["license_supplement"], entry)
                copies = [target / name for name in external["files"] if "/UPSTREAM-LICENSES/" in name]
                self.assertEqual([path.read_bytes() for path in copies], [original.read_bytes()])
                vcs.write_text(json.dumps({"git": {"sha1": "c" * 40}}))
                with self.assertRaisesRegex(ValueError, "does not match"):
                    package.collect_rust_licenses(self.root / "wrong-revision", "a" * 64)
                vcs.write_text(json.dumps({"git": {"sha1": "b" * 40}}))
                original.write_bytes(b"tampered legal text")
                with self.assertRaisesRegex(ValueError, "Invalid license supplement"):
                    package.collect_rust_licenses(self.root / "wrong-legal-text", "a" * 64)
            archive.write_bytes(b"tampered archive")
            with self.assertRaisesRegex(ValueError, "archive differs"):
                package.collect_rust_licenses(self.root / "rejected", "a" * 64)


if __name__ == "__main__":
    unittest.main()
