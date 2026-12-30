# UGN Rust Launcher Android ? experimental Preview 6

This is a real Android launcher and native Rust game port, not a website wrapper.
The current integration targets `0.1.0-preview.6` / Android versionCode `10006`.
The rebuilt APK, its signing identity and fresh emulator results must be recorded
before presenting a download as tested. Minecraft application approval, owning-account
sign-in, resource import, gameplay and multiplayer are not established by compilation.

The old Preview 4 APK with SHA-256
`4e3f78fbebd5ed86a792fa04f71410bf9f2e4f9355c55d90e8b85fd30774dc4d`
remains withdrawn after a native-startup failure. Do not redistribute it as Preview 6.

## Implemented path

The Android framework launcher opens the actual `android_main(AndroidApp)` native
activity and existing wgpu/winit game. Touch, Back, lifecycle/surface handling,
AAudio and the private `:game` process are carried forward from the Android port.
Both Java and native code require the selected Minecraft session: Java verifies
entitlements/profile, then the native entry independently applies the current
UGN ownership gate before any native mod or gameplay startup. Public packages
have no account-free local-preview action. The nondefault private
`ugn-dev-harness` feature is not enabled by the Android build script.

Ordinary launcher startup also loads the actual packaged native library without
calling `android_main`, authentication or resource preparation. A load failure
keeps Play/Join/resume disabled in addition to the existing owner/resource checks
and shows a brief reinstall error. A fixed non-PII event allows exact-APK loader
verification; successful loading is not gameplay or ownership acceptance.

The primary account card signs in for Minecraft. The separate UGN profile card is
optional and collapsed; profile sign-in alone never grants game ownership.
UGN uses its own public application ID, not another launcher's registration or cache.
No live sign-in has been retried as part of this build. See
[Microsoft configuration and status](../docs/ugn-android-microsoft-auth.md).

Prepared game files must currently be imported privately from the player's PC
through Android's system document picker. Automatic Android preparation/download
is not implemented. The APK contains no licensed jars, prepared game resources,
worlds or account files. Import does not establish ownership or enable Play.

Application ID remains `com.ugnstudios.worlds` for update and callback continuity;
the visible product is UGN Rust Launcher. ARM64 is `arm64-v8a`, minimum API 26,
target/compile API 36. The public APK is universal and contains both ARM64 and
x86_64 native libraries so the exact same signed file can be installed in the
x86_64 emulator. ARM64 device gameplay remains a separate unverified check.
The owner authorized a new experimental signing identity
after confirming the withdrawn APK's old keystore is unavailable. Retain the new
identity for future compatible updates; it cannot update an old differently signed APK.
No private signing key or password belongs in source, commands, reports or the APK.

## Reproducible build

Use JDK 21, Rust with `aarch64-linux-android`, pinned NDK r28c
`28.2.13676358`, Android API 36, build-tools `35.0.0`, and the pinned Gradle 8.13 /
AGP 8.13.2 project. Build both native ABIs sequentially for the universal APK.
Native builds are serialized with one Cargo job and 16-KiB ELF alignment.

From the repository root, with `ANDROID_SDK_ROOT` set to the existing SDK:

```powershell
python tools/android/preflight.py --json
powershell -NoProfile -ExecutionPolicy Bypass -File tools/android/build_native.ps1 -Abi arm64-v8a -Profile fast -SdkRoot "$env:ANDROID_SDK_ROOT" -TargetDirectory .local/android-target
powershell -NoProfile -ExecutionPolicy Bypass -File tools/android/build_native.ps1 -Abi x86_64 -Profile fast -SdkRoot "$env:ANDROID_SDK_ROOT" -TargetDirectory .local/android-target
# Independently record each successful compiler run and its actual raw library hash.
python tools/android/prepare_native.py --abi arm64-v8a --build-metadata "$env:UGN_ARM64_BUILD_METADATA" --sdk-root "$env:ANDROID_SDK_ROOT" --record "$env:UGN_NATIVE_BUILD_RECORD"
python tools/android/prepare_native.py --abi x86_64 --build-metadata "$env:UGN_X86_64_BUILD_METADATA" --sdk-root "$env:ANDROID_SDK_ROOT" --record "$env:UGN_NATIVE_BUILD_RECORD"
.\android\gradlew.bat --no-daemon --max-workers=1 :app:testReleaseUnitTest :app:lintRelease :app:writeAndroidLicenseInputs
python tools/android/collect_notices.py --maven-input .local/ugn-auth/android-maven-license-inputs.json
python tools/android/export_native_proof.py --record "$env:UGN_NATIVE_BUILD_RECORD" --arm64-build-metadata "$env:UGN_ARM64_BUILD_METADATA" --x86-64-build-metadata "$env:UGN_X86_64_BUILD_METADATA" --sdk-root "$env:ANDROID_SDK_ROOT" --out .local/UGN-Rust-Launcher-Android-Native-Build-Proof.json
# Commit the reviewed package/source and complete notices before generating provenance.
python tools/android/write_build_manifest.py --native-build-record "$env:UGN_NATIVE_BUILD_RECORD"
.\android\gradlew.bat --no-daemon --max-workers=1 :app:assembleRelease
```

`fast` is the preview native profile; use `-Profile release` and its corresponding
library directory for an optimized release build. `UGN_ANDROID_BUILD_ROOT` can
place Gradle output in a short private build directory on Windows. The project
refuses default packaging unless actual ARM64 and x86_64 game libraries are both present.
The private per-ABI compiler metadata records the completed command's exit status,
actual source, eight native input Git IDs, version, ABI/profile, public-build flags,
target directory and raw library hash/size. It must come from the successful
compiler run, not be inferred from a preexisting file or an APK's own claims.
Keep the combined operational build record under `.local`.

`prepare_native.py` leaves the original compiler outputs untouched. It checks those
raw hashes and current source inputs, copies each library, and explicitly applies
the pinned NDK r28c `llvm-strip --strip-unneeded`. It records the raw and staged
hashes/sizes, tool version/SHA-256 and exact arguments, and rechecks required ELF
exports, imports and 16-KiB alignment. Gradle preserves these already-stripped game
library bytes rather than performing a second implicit transformation.

Align and sign the completed APK through the owner's private signing process.
The new experimental certificate and its MSAL callback must be verified consistently. `tools/android/verify_apk.py` requires the exact committed source revision
and checks the certificate, package/version, native entry/JNI symbols, both ABIs,
16-KiB alignment, permissions, backup policy, notices and private-file exclusion.
The verifier's expected certificate must match the actual experimental signing identity;
a debug-key or unsigned result must not be described as a release-signed APK.
Current public certificate SHA-256:
`7e43d04a9237037bd17e5c35b498124f1ead5387d97693dfe179e46c3a42ba43`.
The callback is `msauth://com.ugnstudios.worlds/aOh09IYPP%2BQVd4U42dxgYvDAAD8%3D`.
Its Android platform and exact callback were saved in the existing UGN-owned
Entra registration and verified after a fresh reload on 2026-12-29; the existing
desktop localhost callback was preserved. This confirms configuration only.
Live Android account access and Minecraft application approval remain unverified.
The final filename is `UGN-Rust-Launcher-Android.apk`; update metadata uses
`platform: android-universal`. The verifier defaults to both ABIs and records
separate native-library hashes and dependencies for each.
The independent native build record must come from the completed compiler runs,
with the real source commit, per-ABI SHA-256/size and eight native input Git IDs.
The generated `assets/ugn-build.json` is public, contains no builder paths or
environment, and records application source separately from native-build source.
It also declares the explicit pinned strip transformation and staged library hashes;
raw compiler hashes remain in the independent operational record.
A packaging-only descendant is accepted only when those native inputs match.
The verifier requires `--native-build-record` and checks the actual APK libraries
against that independent record; it does not relabel an older native build.
`export_native_proof.py` independently checks both actual raw/staged outputs
against their private completed compiler records, then exports only a closed
path-free proof. Attach that JSON to the release; it can be passed directly as
`--native-build-record` with a clean source clone, JDK and the matching Windows
SDK/NDK tools. Completed/public flags and raw/staged evidence are preserved;
operational paths and environment remain private. The package verification report
also contains no account or device identifiers.
Static verification does not establish Android runtime or authenticated gameplay.

## Transfer prepared files privately

Export the compatible prepared resource directory from your own desktop installation:

```powershell
python tools/android/export_resources.py --source "$env:UGN_PREPARED_RESOURCES" --out "$env:UGN_PRIVATE_RESOURCE_ZIP"
```

Copy that ZIP privately to the phone's Downloads folder, open **Import game files**,
and select it in the system picker. The importer validates pinned manifests,
core checksums, paths and archive limits before replacing only its resource folder.
When the document provider grants persistent read access, the launcher remembers
the selected private resource source. On subsequent opens, missing or invalid
resources trigger one automatic repair from that source, including cloud-backed
documents that Android can open. A failed attempt never enables Play; **Verify
game files** retries, or a player can select a replacement source. This does not
provide a first-time standalone download: the compatible Java 25 exporter/
preparation pipeline still needs an Android-supported runtime and an entitled
on-device input provider. No public resource bundle should be published.
Raw Java JARs, Windows installers, accounts and worlds are refused. Do not upload
the private ZIP or its game resources to GitHub, the website or public releases.

Once application access is available, sign in with an account that owns Minecraft:
Java Edition, confirm its profile, import the prepared files and select **Play**.
Missing ownership, a refused session or unavailable verification leaves Play blocked.
Android offline-owner cache support is not claimed by this experimental port.

## Evidence still required

Record exact source, native-library and APK hashes with each result. Test a freshly
installed ordinary app, invalid/missing session refusal, import/retry, native title,
touch/text/controller input, Back, pause/resume, surface recreation, audio,
save/reopen and a same-certificate update. Test real owning-account refresh,
switch/logout and multiplayer only with authorized service access. A physical
Galaxy Z Fold7 test is separate from emulator evidence. See
[the current status record](../docs/ugn-android-port-status.md).
