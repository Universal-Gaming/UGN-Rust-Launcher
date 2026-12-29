# UGN Rust Launcher Android port status

Preview 6 integration, 2026-12-29. The Android port is being merged with the
current UGN native engine and production ownership gate. There is no newly
verified APK download at this source checkpoint. Build, package and emulator
results must identify their actual committed source and hashes before publication.
Package signing and exact-APK emulator checks happen after source freeze. Their
results belong in release-attached verification reports; pending package/runtime
entries below describe this source checkpoint.

## Implemented current source

- Java startup cold-loads the actual bundled native ELF without entering the game;
  failures only disable Play/Join/resume further. Exact-APK runtime QA must observe
  its fixed success event from the ordinary launcher PID, without auth/import/game.
- The actual Android framework launcher enters the Rust `android_main(AndroidApp)`
  bridge and existing wgpu/winit game; it is not a WebView or Windows-EXE wrapper.
- Existing touch/menu, Back, AAudio, window/surface lifecycle and dedicated
  `:game` process integration are retained. Device correctness remains a runtime test.
- Java signs in through UGN's own Microsoft registration and verifies Xbox/XSTS,
  Minecraft entitlement and the selected profile. Its one-use encrypted ticket
  supplies a bounded memory-only native session. The native entry independently
  applies the current official ownership/profile gate before mods or game state.
- The public Java local-preview action is removed. Native account-free diagnostics
  require the nondefault private `ugn-dev-harness` feature; public builds do not enable it.
- Visible branding is UGN Rust Launcher. The existing application ID
  `com.ugnstudios.worlds` is retained. The owner authorized a new experimental
  signing identity after confirming the old keystore is unavailable. Its public
  certificate/callback now replace the old pin consistently in this source.
  Version is `0.1.0-preview.6` / `10006`.
- The primary Minecraft account UI is separate from the collapsed optional UGN
  profile. A profile, resource folder, unavailable service or invented token grants no ownership.
- Resource support is private SAF import of compatible prepared desktop files.
  Automatic resource preparation/download on Android is not implemented. Imports
  validate pinned metadata/checksums and do not replace worlds or account storage.

## Current verification

| Check | Result for current integration |
| --- | --- |
| Java release unit tests | 13 passed: 7 identity/ticket/error, 3 updater, 3 resource/recovery |
| Android release lint | 0 errors; 10 warnings requiring the documented scope review |
| Public-source boundary | 3 tests passed |
| Universal APK inventory/provenance regressions | 19 tests passed; exact two libraries, completed public builds, independent raw/staged hashes, supported transform and distinct app/native source required |
| Rust formatting | Passed for explicitly changed Android/native integration files |
| ARM64 current native compilation/link | Passed, public fast profile, 45m19s; actual native source `5dad6a20020405eb5f55852751ce54717560983c` |
| x86_64 current native emulator library | Passed, public fast profile, 43m13s; same actual native source as ARM64 |
| Minimum-API native imports | Both actual libraries' strong imports are present in their declared API26 system stubs: 278 ARM64, 276 x86_64 |
| Complete dependency notices | Both ABI runtime closures: 337 Cargo packages, 80 Maven artifacts, 203 full license texts, no missing entries |
| Signed APK/certificate/package inspection | Pending current native/APK build, signing and inspection |
| Fresh ordinary-app install/startup and lifecycle | Pending exact universal APK/emulator run; ARM64 hardware untested |
| Entra Android platform/callback | Saved and verified after a fresh portal reload on 2026-12-29; existing desktop localhost callback preserved |
| Real authorized Microsoft/Minecraft sign-in and selected profile | Unverified; external application access remains unresolved |
| Resource import, title/world rendering and gameplay | Unverified for this rebuilt candidate |
| Multiplayer, refresh, account switching/logout | Unverified |
| Physical Galaxy Z Fold7 and update preserving data | Unverified |

The current PC already has JDK 21, both Android Rust targets, SDK API 35/36,
build-tools 35.0.0, NDK r28c `28.2.13676358`, Gradle 8.13 and isolated emulator
images/caches. No new game assets or credentials were downloaded for these checks.
Java tests use controlled protocol fixtures, not a real account or approval proof.
Both completed libraries passed actual ELF entry/JNI, allowed system dependency
and 16-KiB alignment inspection. Explicit NDK stripping preserved those properties
and the original raw compiler outputs. Staged payloads are 145,540,784 bytes for
ARM64 and 172,515,008 bytes for x86_64. The external native build proof was exported
only after matching both actual raw/staged files to their private compiler records.
This inspection does not establish execution on ARM64 hardware.

The owner authorized and generated a new experimental signing identity; its
private key/password remain outside Git. The application ID remains unchanged.
Current certificate SHA-256: `7e43d04a9237037bd17e5c35b498124f1ead5387d97693dfe179e46c3a42ba43`.
The corresponding new callback is applied in config, manifest, verifier and docs:
`msauth://com.ugnstudios.worlds/aOh09IYPP%2BQVd4U42dxgYvDAAD8%3D`.
The Android platform for package `com.ugnstudios.worlds` was saved in UGN's own
client `0e6147fc-b8bf-4c73-8c8a-49ca7aa7ddd2` and the exact callback was verified
after a fresh Entra reload on 2026-12-29. The existing desktop localhost callback
was preserved. This confirms configuration only; interactive Android consent,
Minecraft approval and real ownership/profile/gameplay remain unverified.
AppID Review submission is not approval.

## Historical Preview 4 ? withdrawn

The old signed APK SHA-256
`4e3f78fbebd5ed86a792fa04f71410bf9f2e4f9355c55d90e8b85fd30774dc4d`
was withdrawn after actual Android native startup rejected an unsupported
`--distance` argument and teardown caused a restart loop. Later Android source
uses `--render-distance`, consumes launch requests once and returns through the
normal NativeActivity cleanup path. Those fixes need fresh runtime proof in this build.
Old Java/package checks and old screenshots must not be presented as Preview 6 evidence.

The withdrawn APK's historical signing-certificate SHA-256 is
`fe5b4f66dd85fe87e30650b7f64f0a3a0267cdd5f14990004f8d60c992c332b2`.
This is public certificate metadata, not private signing material.

## Build and acceptance path

Use the [Android build/sign/verify instructions](../android/README.md) with one
native Cargo job at a time and the existing pinned toolchain. Build a genuine
ARM64 and x86_64 libraries sequentially, then one universal APK. The exact
signed download can then be tested in the existing x86_64 emulator; that does not
establish ARM64 hardware runtime compatibility.
The package verifier checks native entry/JNI symbols, ABI/dependencies, 16-KiB
alignment, permissions/backup, notices and exclusion of private/licensed content.
The verifier closes the native ZIP inventory to exactly the two game libraries,
checks their independent build SHA-256/size records, and verifies eight native Git
input identities between the actual native source and application source.
An explicit pinned NDK `llvm-strip --strip-unneeded` packaging step records both
raw and staged hashes/sizes and its tool version/hash/arguments. Gradle preserves
the already-stripped payload; verification compares the actual packaged bytes to
the staged proof rather than confusing them with the raw compiler hash.
Public `assets/ugn-build.json` contains only source/input IDs and ABI/hash/size
and strip-tool metadata. These are package checks, not gameplay acceptance.
The release can also attach a path-free external native build proof. Its exporter
checks both actual raw/staged files against the private successful compiler
records before projecting completed/public flags, hashes, source/input IDs and
tool identity. The same APK verifier accepts this public proof; no private paths,
environment or account/device identifiers are needed for package verification.

Install the current app normally in an isolated emulator, capture its actual
launcher and missing-owner/resource behavior, and check pause/resume, rotation,
Back and clean shutdown. Once authorized account access and a private compatible
resource import are available, separately test title/world rendering, touch/text/
controller input, audio, saves, real multiplayer and same-certificate upgrades.
Do not bypass ownership to obtain a screenshot or treat development diagnostics
as an authenticated public-client pass. Keep original Horizon/Starling and all
third-party licensing notices in source and APK.

Official build references: [NDK cross-compilation](https://developer.android.com/ndk/guides/other_build_systems),
[16-KiB pages](https://developer.android.com/guide/practices/page-sizes),
[app signing](https://developer.android.com/studio/publish/app-signing),
and [Android Microsoft configuration](ugn-android-microsoft-auth.md).
