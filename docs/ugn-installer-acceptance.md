# Isolated Windows installer acceptance test

`tools/ugn_installer_acceptance.py` exercises the real, independently
checksum-verified Windows installer on the current host. It never starts the
game, account UI, compatibility provider or Microsoft runtime installer. It
refuses to proceed unless this PC already has the runtime version the installer
requires, so it does not test installing that system prerequisite or UAC consent.
This is not a clean-Windows acceptance claim.

Every filesystem write is confined to a fresh child directory beneath the
original checkout's `.local/release-audit/installer-qa/`. Explicit application,
game, settings, desktop, Start menu, XDG and temporary locations point there.
The installer receives an absolute `--dir` pointing into that same scratch tree.
No user account stores, existing program folders or worlds are copied or changed.

The real installer necessarily writes its public HKCU application-registration
and uninstall keys. The harness preflights restoration access, snapshots their
values, value types, subkeys and DACLs, and records the UGN parent key state.
It restores those exact snapshots in `finally` and verifies equality afterward.
Private recovery snapshots and process logs remain in the scratch directory.
Run only one acceptance harness at a time, and let it finish restoring its state.
An execution sandbox must permit these explicit temporary registration writes;
a denied registry write is a blocked test, not an installer success.

Example in the reviewed development workspace:

```powershell
python tools/ugn_installer_acceptance.py `
  --installer PATH\UGN-Worlds-Setup-Windows-x64.exe `
  --installer-sha256 VERIFIED_64_CHARACTER_SHA256 `
  --out '..\source\.local\release-audit\installer-qa\fresh-test-name'
```

The harness verifies these actual behaviors:

- A corrupted embedded payload is refused before installation or registration.
- Fresh setup installs every public payload file with its expected SHA-256 and
  creates the isolated Start menu and desktop shortcuts.
- Updating with a modified owned file fails without changing that file.
- Reinstalling an unchanged payload succeeds and retains unowned files.
- Uninstall removes unchanged owned runtime files while retaining modified
  program/notice files, an unowned launcher backup, unrelated files and isolated
  saved-settings/world sentinels.
- Setup/update/uninstall retain unowned technical-prefix backups in the isolated
  temporary directory and installation parent, without assuming that a name such
  as `horizon-launcher-uninstall-*.exe` establishes ownership.
- The installed launcher's normal MCP initialization crosses real startup while
  remaining open briefly, retaining unowned historical `.old-*` and `.update-*`
  backup files through the former background cleanup boundary.
- Original application registration is restored after success or failure.

For filesystem isolation, uninstall executes the same verified launcher image
from a separate scratch `bin/` folder. This exercises the registered installation's
real removal path without the running executable's `MoveFileEx` delayed-delete
handoff or changes to system pending-delete state. Self-moving uninstall and
fresh-machine system-runtime installation remain separate tests.

Self-uninstall may move its exact verified running launcher to a temporary
`horizon-launcher-uninstall-*.exe` image. Windows can remove that image at restart
when the account has permission. Otherwise that exact temporary file can remain
until it is manually removed after the process exits. Later setup does not scan
temporary directories and delete files by a matching prefix.

## December 28, 2026: existing Preview 4 regression

The published Preview 4 installer passed corruption refusal, fresh installation
with **1,771 payload hashes verified**, refusal to overwrite a modified owned
file, and unchanged-payload update. Its uninstall returned success but deleted
both a modified `horizon-launcher.exe` and an unowned
`horizon-launcher.exe.user-backup`. The manifest-aware removal had preserved the
changed launcher, then a legacy filename cleanup deleted it and the backup.
Unrelated files, the modified notice and saved-settings/world sentinels survived.
This is a recorded failure, not a completed acceptance pass. Original registration
was restored and compared equal afterward.

Private evidence: `.local/release-audit/installer-qa/preview4-native/report.json`.
The earlier sandboxed attempt reached denied HKCU writes and was retained
separately; its unchanged registration was also verified afterward.

A second Preview 4 scratch run placed unowned
`horizon-launcher-uninstall-user-backup.exe` files in both the isolated temporary
folder and installation parent. Fresh setup installed all 1,771 hashes but
deleted both backups during its prefix-based orphan scan. This separate failure
is recorded at `.local/release-audit/installer-qa/preview4-orphan/report.json`;
original registration was restored again.

The correction makes the installed-file inventory the sole authority for a
complete installation. A changed running launcher stays in place for checksum
preservation, and arbitrary launcher backup suffixes are not deleted. Older
launcher-only installations without a trustworthy file inventory retain their
programs with an explicit manual-removal notice. Separate Rust regressions cover
both ownership cases. Filename-based orphan scans are removed, and repeated
self-uninstall handoffs reserve different exclusively created temporary paths
so earlier images and user backups cannot be replaced by a recycled process ID.
Update staging and rollback backups also use exclusively created same-volume
temporary files, preserving existing legacy staging/backup names. The exact
previous program image is restored on a failed placement; if rollback itself
fails, its backup remains available. A running previous image
can remain until it exits and may require manual removal afterward.
Rebuilt installer acceptance results must be recorded
separately after running this harness against the new artifact.
