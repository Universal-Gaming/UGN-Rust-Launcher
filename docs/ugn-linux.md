# UGN Rust Launcher for Linux

The Linux distribution is a writable x86_64 tar archive:
`UGN-Rust-Launcher-Linux-x86_64.tar.gz`. It contains the compiled Rust launcher,
native client, resource preparer and server/control helpers, original exporter
classes, public preparation inputs, source provenance and license notices. It
does not contain Minecraft jars, assets, prepared proprietary resources,
accounts or worlds. The intended player workflow uses managed Java and the
bundled exporters, without requiring Rust, Python or a locally installed JDK.
That complete gameplay workflow remains to be verified on Linux.

This Linux package is under construction. A completed build, archive checksum
and explicit Linux test report are required before advertising a download. An
AppImage is not currently offered. Historical Windows acceptance reports do not
establish Linux acceptance.

## Requirements and first start

Use Linux x86_64 with glibc 2.35 or newer, such as Ubuntu 22.04 or newer, a
working X11 or Wayland desktop and a Vulkan-capable graphics driver. Keep the
distribution's graphics/Vulkan, ALSA audio, udev, D-Bus and other session
libraries installed; these remain part of the operating system. Install a
normal font set if the desktop does not already provide one. The build uses
Ubuntu 22.04 as its compatibility baseline; other distributions and physical
GPU configurations require their own testing.

Check the published archive checksum, then extract the entire archive into a
directory owned by your user. Keep its files together and start its actual Rust
executable:

```sh
tar -xzf UGN-Rust-Launcher-Linux-x86_64.tar.gz
cd UGN-Rust-Launcher
./UGN-Rust-Launcher
```

The technical launcher/client names `horizon-launcher` and `horizon-client`
remain available for compatibility. The native game version slot remains
`v0.1.0-preview.1`; it is separate from the UGN package's release version.
Existing Horizon crate names, protocol identifiers and license credits are not
a second launcher.

Keep the extraction directory writable: bundled native preparation writes its
private `.local` resource tree beneath that root. Do not put the package in a
read-only mount or share a prepared resource tree between users. Extract an
update into a new directory, close the old application before switching, and
retain your user data and saves separately.

Sign in with a Microsoft account that owns Minecraft: Java Edition. Normal UGN
preparation requires a freshly verified selected owner before it downloads
missing licensed resources or managed Java. Downloaded resources stay on the
player's machine. Java is managed by UGN; the included original compiled
exporters avoid requiring a player-installed Java compiler.

Public gameplay requires verified ownership and a matching identity. Public
builds do not expose account-free local-preview or developer gameplay switches.
Recognized temporary service/transport outages can use a matching previously
verified private owner record, with no known revocation; cached offline play
does not authorize new downloads. An ordinary launcher sign-in or a Linux
package test does not by itself prove successful Minecraft service access.

## Building and checking a Linux candidate

Use the exact committed source revision recorded in the candidate, including
the standalone launcher lockfile and workspace lockfile. The public output must
exclude the nondefault `ugn-dev-harness` feature. Supply the UGN-owned public
Microsoft application ID through the normal build configuration, without
embedding private credentials.

`packaging/linux/Dockerfile.ugn` defines an Ubuntu 22.04 build environment with
Rust 1.100.1, Python 3.13.11 for build-time integrity checks, native development
dependencies, `patchelf`, Xvfb and Mesa software
Vulkan tools. Build from a clean commit-bound source archive. Give the container
its own registry/target caches; do not mount a host home, credential store,
complete Cargo configuration or the shared Git database. On a constrained host,
use one Rust job, at most 6 GiB of container memory, optimization level 1, no LTO
and no incremental compilation. These are candidate build settings, not a
claim of maximum runtime performance.

Package the genuine Linux ELF programs together with public inputs, original
exporters, applicable runtime libraries and their license notices. The package
must retain exact source and per-file checksum provenance. A Windows executable
or an unbuilt AppImage wrapper is not a Linux distribution.

`tools/package_ugn_linux.py` requires the exact Git source archive and checksum,
a separately produced successful compiler record and its independently pinned
checksum, the actual compiled programs, and the verified original exporter
donor. The compiler record binds source/tree identities, compiler commands and
flags, toolchain and raw program hashes. The package records modified ELF run
path hashes separately. It executes the staged launcher and native metadata
commands in isolated homes to verify public ownership gates and compiled UGN
sign-in configuration; caller-supplied capability JSON is not accepted.

Verify the actual packaged native `--launch-api` response requires gameplay
authorization and reports no development harness. Use fresh isolated homes for
CLI and Xvfb GUI checks, including `HORIZON_HOME`, `HORIZON_LAUNCHER_HOME`,
`XDG_DATA_HOME`, `XDG_CONFIG_HOME`, temporary files, desktop entries, clipboard
and trash. Disable audio, keychain access, telemetry and update checks for
unauthenticated package probes. Check that missing/malformed session gameplay
refuses before resources or worlds are opened. Do not download proprietary
resources or reuse a real account store for these probes.

Record the source revision, toolchain, binary/archive hashes, dependency checks,
actual CLI results and fresh welcome/Play/Accounts captures. Container tests
under Xvfb/llvmpipe demonstrate that environment only. They do not establish
clean desktop hardware compatibility, a real GPU pass, account ownership or
successful authorized gameplay. Those results must be reported separately.

The legal inventory preserves dependency SPDX declarations and original notices.
Three reviewed cases—`cms 0.2.3`, `p12-keystore 0.2.1` and
`pathfinder_geometry 0.5.1`—lack available standalone upstream license files.
Their declared license options are preserved with unmodified canonical SPDX
texts, explicitly labeled as canonical texts. The complete exact published
crate archives, original manifests, README files and attribution remain
included. `LICENSES/Rust-Dependencies.json` records the exceptions, source
archive checksums and notices; it does not claim these canonical texts were
upstream-authored files or assign a new copyright.

UGN Rust Launcher is based on Horizon. Preserve the included upstream and
third-party license notices; see [licensing](../LICENSE) and the source at
[Universal-Gaming/UGN-Rust-Launcher](https://github.com/Universal-Gaming/UGN-Rust-Launcher).
