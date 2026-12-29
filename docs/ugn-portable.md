# UGN Rust Launcher Windows portable package

`UGN-Rust-Launcher-Portable.zip` contains the complete public Windows x64 program payload
from one independently verified UGN installer. Extract the entire `UGN-Rust-Launcher`
folder to a writable local directory and open `UGN-Rust-Launcher.exe`. Keep all
files and subfolders together. No Rust, Visual Studio, manual compilation or
separately installed Java is required.

The package includes the launcher, native game, preparer and server/control
helpers, graphics libraries, original compiled exporters and license notices.
New single-application candidates exclude the separate compatibility launcher.
Signed x64 Microsoft C/C++ runtime libraries are placed beside the native programs that require them, so those
programs can start without installing the VC prerequisite system-wide.

The current path keeps Microsoft game-account authentication, ownership checks,
required-file preparation and native Play in UGN. No second Horizon launcher is
included or opened. Normal Microsoft browser/device-code authentication still
requires internet access and an owning Minecraft: Java Edition account.

The existing UGN public Microsoft application is saved with device flow enabled.
Its Minecraft authorization and real owning-account acceptance remain unverified;
see [the submitted-review and live-probe status](ugn-microsoft-application.md).
A registered app or optional UGN identity does not grant game ownership.
Once authorized, missing licensed resources and managed Java are
obtained privately on the player's PC through UGN's own preparation controls.
No proprietary prepared data, credentials or worlds are redistributed. See
[the single-application acceptance checklist](ugn-native-flow-testing.md).

Public launcher/native gameplay requires verified entitlement and matching
identity. Account-free local-preview/developer switches and direct native
missing/fake-session gameplay are refused. Same-account cached offline play is
limited to recognized temporary transport/service outages with a matching
private owner record and no known revocation; it cannot authorize downloads.
Private `ugn-dev-harness` builds are test-only, rejected by public packaging and
excluded from authenticated public acceptance.

Settings, protected account data and saves use the Windows user profile. This
portable program archive does not transfer them to a different PC or Windows
account. Extract future portable versions into new directories to retain the old
program files; save and close the game before updating. The launcher's update
action opens the full installer, which installs through the normal Windows flow.

The preview is unsigned. Check its SHA-256 against the official release before
extracting it. A checksum detects corruption but is not a publisher signature.
Read [the installer guide](ugn-windows-installer.md) for first-run details,
account ownership boundaries and known verification limits. A successful package
verification does not establish a new player's successful sign-in or a clean
Windows acceptance-test result.

## Build from a verified public installer

Run on the licensed Windows build machine. Obtain the installer and its SHA-256
from the same exact official UGN-Launcher release, independently check its byte
count and checksum, then use a fresh output directory:

```powershell
python tools/package_ugn_portable.py `
  --installer PATH\UGN-Rust-Launcher-Setup-Windows-x64.exe `
  --installer-sha256 VERIFIED_64_CHARACTER_SHA256 `
  --vc-runtime-dir 'C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Redist\MSVC\14.51.36231\x64\Microsoft.VC145.CRT' `
  --out dist\portable-verified
```

The CRT path is an example from the development machine. Select the installed
licensed x64 release `Microsoft.VC*.CRT` REDIST directory appropriate to the
program's compiler version. Never use debug runtime directories. Microsoft lists
redistributable binaries and their conditions in its [Visual Studio redistribution
list](https://learn.microsoft.com/en-us/visualstudio/releases/2026/redistribution)
and [runtime deployment documentation](https://learn.microsoft.com/en-us/cpp/windows/redistributing-visual-cpp-files).

The script reads only the specified installer and required signed runtime DLLs.
It checks the complete installer hash, bounded payload footer, archive hash,
closed public inventory, every public file's SHA-256, Windows path safety, native
game alias consistency, PE architecture and transitive app-local dependencies.
The payload's original version and full source revision are retained. Historical
Preview 4/provider-bearing inventories remain readable for exact donor auditing;
this does not exempt their executables from the current public capability gate.
Public output probes the actual staged launcher/native metadata in fresh isolated
homes, requires compiled publisher configuration and ownership enforcement, and
rejects missing/development capabilities. Verified app-local CRT is staged before
probing. New candidate assembly also rejects the provider subtree.

The output is `UGN-Rust-Launcher-Portable.zip`, `SHA256SUMS.txt` and `portable.json`.
Inside the ZIP, `UGN-Public-Payload.json` retains the original installer inventory,
`UGN-Portable-Manifest.json` records added files and Microsoft runtime provenance,
and `SHA256SUMS.txt` covers every other file. ZIP timestamps and entry order are
fixed so identical verified inputs produce identical portable bytes. The final
ZIP is reopened and every file hash is checked before the output directory is
exposed. Existing output directories are never merged or overwritten.

Run the focused corruption and privacy regression checks with:

```powershell
python -m unittest discover -s tools -p test_package_ugn_portable.py -v
```
