#!/usr/bin/env python3
"""Generate public APK provenance from the current commit and independent native builds."""
import argparse
import json
from pathlib import Path

from provenance import ROOT, build_manifest, current_source, native_inputs, read_record, require


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--native-build-record", type=Path, required=True)
    parser.add_argument("--out", type=Path,
                        default=ROOT / "android/app/src/main/assets/ugn-build.json")
    args = parser.parse_args()
    source = current_source()
    version = (ROOT / "packaging/ugn-worlds-version.txt").read_text(encoding="utf-8").strip()
    record = read_record(args.native_build_record)
    manifest = build_manifest(source, version, native_inputs(source), record)
    require(record["native_input_objects"] == native_inputs(record["native_build_source_revision"]),
            "Native-build record does not match its actual Git source inputs")
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(manifest, sort_keys=True, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({"app_source_revision": source,
                      "native_build_source_revision": manifest["native_build_source_revision"],
                      "abis": sorted(manifest["native_libraries"])}))


if __name__ == "__main__":
    main()
