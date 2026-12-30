# Android exporter runtime engineering

This is unfinished developer tooling for standalone Android resource preparation.
It is separate from the UGN player APK. It contains no account flow, entitlement
grant, game jars, game assets, external music or prepared PC resource archive.
The current player APK still requires an imported resource archive until the
complete owner-gated preparation path passes its actual Android tests.

The chosen approach runs original Java exporters as child processes. Android's
UI and Rust game stay outside HotSpot; an exporter's `System.exit` terminates only
its worker. The runtime does not launch a Java edition game or another launcher.
The existing preparation worker JSON protocol and exporter output formats can
then be reused without replacing hundreds of game-specific exporter operations.

## Fixed inputs

[`../jre-inputs.lock.json`](../jre-inputs.lock.json) pins the actual released
OpenJDK `jdk-25.0.5.1-ga` source commit
`d748fac9683a445a8d76c40f132a83604df82efb`, source archive checksum,
FCL Android patch commit `e1f447b392150d1e2adeefb86e642c677246cbec` and checksum,
official Android NDK r28c, and the official build-only Linux boot JDK.
The Oracle boot JDK is never included in an Android APK or runtime archive.

The FCL scripts are reference material. This recipe does not execute their
floating clone, tolerant patch application, font/stub overlay, unpinned ELF
cleaner, four-job build, or dated packaging scripts. Both strict patch preflight
and application must succeed. The explicit GA adapter recontexts the sound and
available-memory hunks; API26 retains the GA use of NDK getifaddrs/freeifaddrs
instead of the obsolete local replacement. Original/adapted patch hashes and all
postpatch source-file hashes are recorded before configure. All target link
commands receive 16 KiB flags, and
all actual output ELF files must independently pass inspection. Binary padding
or realignment cannot turn a failed input into an accepted runtime.

The headless image uses the OpenJDK source's bundled FreeType. Any required
`libc++_shared.so` comes from the same pinned NDK and includes its NOTICE. FCL's
Lucida/font override and prebuilt `libawt_xawt.so` are excluded. Keep the complete
OpenJDK legal directory, notices and source licenses intact.

## Isolated builder and preflight

The Dockerfile is a bootstrap extension of the separately frozen UGN Linux
builder. Before use, verify that base's actual image ID; after extension, freeze
the resulting actual image ID, Dockerfile checksum and package inventory. Merely
rebuilding this bootstrap against today's package repositories is not evidence
of identical historical tools. Do not mount user homes, credentials, global
Cargo settings, unrelated Git worktrees, or existing VM/container state.

Fetch and verify the locked public archives into a private ignored input folder:

```sh
python tools/android/fetch_jre_inputs.py --out .local/android-runtime/inputs
```

In a fresh, no-network Linux x86_64 container with a dedicated work volume:

```sh
python /recipe/build_jre.py --inputs /inputs --work /work/preflight-x86 \
  --abi x86_64 --builder-image sha256:<actual-frozen-image-id> --configure-only
```

Configure-only evidence always retains `completed: false` and
`distribution_ready: false`. It is not a runtime test. A full build requires a
separately approved resource slot, a fresh work directory, and omission of
`--configure-only`. The recipe uses one job and an explicit 4096 MiB build-memory setting, identifies the genuine NDK
Clang19 compiler, passes archiver/strip/objcopy pins as command variables, fixes
the source date to the official source commit, retains failure logs, generates the
MethodHandle/JLI trace, builds a runtime from target modules, and records source,
tool and actual output hashes. It performs no resource or account downloads.

An operator can pre-extract and configure with `--wait-for-build-slot`. Immediately
before target `make`, the producer atomically saves `awaiting_build_slot: true`
and `target_make_started: false`, then accepts exactly one stdin line:
`UGN_JRE_BUILD_SLOT_GRANTED`. EOF, unexpected text or interrupted input refuses
target compilation. `--configure-only` still exits incomplete without waiting;
the ordinary fully authorized invocation retains its existing behavior.
This is a developer resource-queue control, never an account or entitlement grant.

For the Windows-hosted producer, keep an independent host disk guard active:
at least 5 GiB free before starting/resuming and a check every 30 seconds. Capture
the full container ID from this producer's own successful `docker create`, bind
it to a unique run label, and stop only that ID on reserve failure or operator
abort. Preserve all source/tool archives, build evidence and failed work. While
another heavy build owns the queue, keep this container at one CPU/1536 MiB and
withhold stdin acknowledgement. Raise only this container's limit after the
operator grants the slot; no file disappearance or automatic lock release grants it.

## Offline Android fixture

Only a released runtime passing complete ABI/dependency/16 KiB inspection can
be staged with `stage_jre_smoke.py`. Its output is ignored developer payload for
`tools/android/runtime-smoke`, package `com.ugnstudios.runtimeprobe`.
It cannot be substituted for the player APK or published as a working game.

The fixture is original Java 25 classfile version 69. It exercises ScopedValue,
record/MethodHandle linkage, generated headless PNG pixels, generated UTF-8 ZIP
data, private file output, and child-only `System.exit`. No licensed inputs or
credentials are needed. Compile it using a genuine host JDK 25:

```sh
python tools/android/stage_jre_smoke.py --archive runtime.tar.xz --abi x86_64 \
  --javac /host-jdk-25/bin/javac --out tools/android/runtime-smoke/payload
```

All ELF bytes are staged exclusively under APK `jniLibs`; AGP extracts them to
the installed read-only native library directory. Writable runtime assets contain
only data/classfiles. Private home links point to the verified installed code;
the child command uses that installed executable's absolute path. This follows
[Android's writable-home execution restriction](https://developer.android.com/about/versions/10/behavior-changes-10#execute-permission).
Global environment, signals and the player's app state are untouched.

The smoke APK has no network or account permission. A fresh isolated 16 KiB
x86_64 emulator must prove child exit/result and continued Android activity life.
ARM64 compilation and actual ARM64 device execution remain separate evidence.
Host fixture success alone is never an Android pass.

For a separate host-only fixture check, use an installed host JDK25 and a fresh
absolute scratch folder. Both Java properties must name the output file's parent;
the fixture verifies this before generating its original PNG/ZIP data. Setting
only `HOME`/`TMPDIR` is insufficient for OpenJDK's Unix defaults.

```sh
UGN_JRE_HOST_JDK=/host-jdk-25
UGN_JRE_FIXTURE_ROOT=$(mktemp -d)
mkdir "$UGN_JRE_FIXTURE_ROOT/classes"
"$UGN_JRE_HOST_JDK/bin/javac" -J-Xmx256m --release 25 \
  -d "$UGN_JRE_FIXTURE_ROOT/classes" tools/android/runtime-smoke/fixture/UgnRuntimeFixture.java
"$UGN_JRE_HOST_JDK/bin/java" -Xmx128m -Djava.awt.headless=true \
  "-Duser.home=$UGN_JRE_FIXTURE_ROOT" "-Djava.io.tmpdir=$UGN_JRE_FIXTURE_ROOT" \
  -cp "$UGN_JRE_FIXTURE_ROOT/classes" dev.ugnstudios.probe.UgnRuntimeFixture \
  "$UGN_JRE_FIXTURE_ROOT/fixture-output.txt"
```

## Distribution boundary

Inspection deliberately returns `distribution_ready: false`. Before shipping a
runtime, require completed pinned-source builds for both shipped ABIs, exact APK
code inventory and hashes, actual runtime tests, full licensing review, and the
complete corresponding OpenJDK source plus Android patch/build instructions
available with the release. An upstream binary or a source URL alone cannot
satisfy that build/source proof.

After runtime compatibility is proven, the remaining player work is fresh
selected-owner authorization, official pinned input acquisition without music,
Android preparation control/progress/cancellation, bounded serial workers,
transactional resource validation, and final-spawn game session minting. Existing
ownership, session, private-cache and public-build gates must remain enforced.
