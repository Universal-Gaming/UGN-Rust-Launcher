#!/usr/bin/env python3
"""Fetch only the public source/tool archives pinned in jre-inputs.lock.json.

The Oracle JDK is a build-only host tool; it is never a shipped Android runtime.
No accounts, game jars/assets, credentials or arbitrary download URLs are used.
"""
import argparse
import json
from pathlib import Path
import urllib.request

try:
    from .build_jre import LOCK, check_input
    from .jre_inventory import require
except ImportError:
    from build_jre import LOCK, check_input
    from jre_inventory import require


def fetch(output):
    lock = json.loads(LOCK.read_text())
    output.mkdir(parents=True, exist_ok=True)
    record = {}
    for name in ("jdk", "android_patch", "boot_jdk", "ndk"):
        spec = lock[name]
        target = output / spec["filename"]
        if not target.exists():
            partial = target.with_suffix(target.suffix + ".part")
            require(not partial.exists(), "Preserve prior incomplete download: " + partial.name)
            url = spec.get("archive", spec.get("url"))
            require(url.startswith("https://"), "Pinned HTTPS origin required")
            limit = spec.get("bytes", 512 * 1024 * 1024)
            total = 0
            with urllib.request.urlopen(url, timeout=90) as response, partial.open("xb") as stream:
                while block := response.read(1024 * 1024):
                    total += len(block)
                    require(total <= limit, "Pinned input exceeds expected size")
                    stream.write(block)
            check_input(partial, spec)
            partial.rename(target)
        record[name] = check_input(target, spec)
        (output / "verified-downloads.json").write_text(json.dumps(record, indent=2) + "\n")
        print(json.dumps({name: record[name]}), flush=True)
    return record


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", required=True, type=Path)
    fetch(parser.parse_args().out)
