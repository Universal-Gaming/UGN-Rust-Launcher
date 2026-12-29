# UGN Worlds Windows portable package

`UGN-Worlds-Portable.zip` contains the complete public Windows x64 program payload
from one independently verified UGN installer. Extract the entire `UGN-Worlds`
folder to a writable local directory and open `UGN-Worlds-Launcher.exe`. Keep all
files and subfolders together. No Rust, Visual Studio, manual compilation or
separately installed Java is required.

The package includes the launcher, native game, preparer and server/control
helpers, graphics libraries, original compiled exporters, unchanged compatibility
provider and license notices. Signed x64 Microsoft C/C++ runtime libraries are
placed beside the programs that require them, including the provider, so those
programs can start without installing the VC prerequisite system-wide.

First-run account setup still requires internet access and an account that owns
Minecraft: Java Edition. Choose **Set up UGN Worlds**, sign in through the
unchanged compatibility provider, close its window, then choose **Finish online
setup**. The provider obtains licensed game data and managed Java privately on
the player's PC. No prepared proprietary game data, credentials or worlds are
redistributed. UGN profile identity does not establish Minecraft ownership.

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
  --installer PATH\UGN-Worlds-Setup-Windows-x64.exe `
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
The payload's original version and full source revision are retained. Packaging
an existing Preview 4 installer remains Preview 4; it does not become a newly
built or newly tested release.

The output is `UGN-Worlds-Portable.zip`, `SHA256SUMS.txt` and `portable.json`.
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
