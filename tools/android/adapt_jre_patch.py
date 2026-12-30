#!/usr/bin/env python3
"""Exact, reviewed adaptation of FCL's Android patch to released OpenJDK25 GA.

Original Android port: FCL-Team/Android-OpenJDK-Build e1f447b392150d1e2adeefb86e642c677246cbec.
Original OpenJDK and included Android copyright/license notices are retained in
the generated patch/source. This adapter changes three explicitly named blocks;
all other upstream patch bytes are preserved. It never performs fuzzy matching.
"""
import hashlib

try:
    from .jre_inventory import require
except ImportError:
    from jre_inventory import require

SOUND = "make/modules/java.desktop/Lib.gmk"
MEMORY = "src/hotspot/os/linux/os_linux.cpp"
INTERFACES = "src/hotspot/os/linux/os_perf_linux.cpp"
SOUND_GA = """diff --git a/make/modules/java.desktop/Lib.gmk b/make/modules/java.desktop/Lib.gmk
--- a/make/modules/java.desktop/Lib.gmk
+++ b/make/modules/java.desktop/Lib.gmk
@@ -79,8 +79,8 @@
       LIBS_windows := advapi32.lib dsound.lib ole32.lib user32.lib winmm.lib, \\
   ))
 
-  TARGETS += $(BUILD_LIBJSOUND)
+  # TARGETS += $(BUILD_LIBJSOUND)
 endif
 
 ifeq ($(call isTargetOs, macosx), true)
   ##############################################################################
"""


def adapt(original, expected_original_sha256):
    require(hashlib.sha256(original).hexdigest() == expected_original_sha256,
            "Original FCL patch checksum differs")
    text = original.decode("utf-8")
    require(text.startswith("diff --git ") and "\r" not in text, "Unexpected original patch encoding")
    blocks = text.split("diff --git ")
    require(blocks.pop(0) == "", "Unexpected patch prefix")
    seen, output = set(), []
    for block in blocks:
        name = block.split(" b/", 1)[0].removeprefix("a/")
        require(name not in seen, "Duplicate patch block")
        seen.add(name)
        if name == SOUND:
            # GA has one less enclosing conditional and two-space indentation.
            # Preserve the upstream intent to omit Java sound for this runtime.
            output.append(SOUND_GA)
        elif name == MEMORY:
            old = " // utility functions\n \n bool os::available_memory(physical_memory_size_type& value) {\n"
            new = " // utility functions\n \n julong os::Linux::available_memory_in_container() {\n"
            require(block.count(old) == 1, "GA memory declaration context differs")
            output.append("diff --git " + block.replace(old, new, 1))
        elif name == INTERFACES:
            # Android's supported getifaddrs/freeifaddrs are public since API24.
            # This API26+ build must keep the GA implementation using them,
            # rather than installing an old local replacement unnecessarily.
            require(block.count("int getifaddrs(ifaddrs** out)") == 1
                    and block.count("void freeifaddrs(ifaddrs* list)") == 1,
                    "Upstream interface replacement differs")
        else:
            output.append("diff --git " + block)
    require({SOUND, MEMORY, INTERFACES}.issubset(seen), "Required GA adaptation block missing")
    return "".join(output).encode("utf-8")
