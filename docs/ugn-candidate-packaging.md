# Assemble a Windows candidate

The separate **UGN Windows release candidate** workflow builds and tests the
committed launcher, then creates review artifacts. It does not publish a GitHub
release or update website downloads. Historical workflows remain unchanged.

The public donor is fixed to [Windows Preview 4](https://github.com/Universal-Gaming/UGN-Launcher/releases/tag/ugn-worlds-preview-4-20261215),
source `bc71cb6d40a50dfc771f8c91b190cedaab5922f6`, installer SHA-256
`ed930a7d4cf8bb983596a696be1e81b251f40c7c69e26985844b597648628f22`.
The assembler verifies the complete bounded public inventory before extraction.
It reads no installed accounts, prepared resources, saves or private profile.

Only the newly compiled static launcher replaces a native executable. The
existing installer packager regenerates the version, source manifest and
installer using the donor's original game, preparer, provider, exporters,
graphics runtime and license files. Their original provenance remains explicit;
the older game and provider are not represented as rebuilt from the new commit.

## Local assembly

Use Windows x64, Python 3.12 or later, stable Rust 1.100.1, MSVC, and the licensed
x64 release `Microsoft.VC*.CRT` REDIST folder. Commit and test the source first.
Build the launcher with `-C target-feature=+crt-static`; supply its exact SHA-256.
The compiled product version must match `packaging/ugn-worlds-version.txt`.

```powershell
$revision = git rev-parse HEAD
$launcher = 'launcher/target/x86_64-pc-windows-msvc/release/horizon-launcher.exe'
$checksum = (Get-FileHash -LiteralPath $launcher -Algorithm SHA256).Hash.ToLowerInvariant()
python tools/assemble_ugn_candidate.py `
  --baseline-installer '<verified Preview 4 installer>' `
  --launcher $launcher --launcher-sha256 $checksum --source-revision $revision `
  --vc-runtime-dir '<licensed x64 Microsoft.VC*.CRT REDIST folder>' `
  --release-tag ugn-worlds-preview-5-20261228 --out dist/candidate
```

Use a fresh output directory. The helper reuses
`package_ugn_windows_installer.py`, verifies the resulting payload, rewrites its
ZIP metadata in canonical order with fixed timestamps, and uses
`package_ugn_portable.build()` for signed app-local CRT provisioning and final
file verification. Microsoft runtime signature/version checks fail closed.
No binary build, source update or publication is performed by this helper.

Output includes `UGN-Worlds-Setup-Windows-x64.exe` and its same-byte
`UGN-Worlds-Setup.exe` alias, `UGN-Worlds-Portable.zip`, committed
source ZIP, `windows.json`, `portable.json`, release acceptance notes,
`candidate.json` with mixed-binary provenance, and `SHA256SUMS.txt` for every
other output file. SHA-256 is integrity evidence, not a publisher signature.
Candidate metadata always records `publication_ready: false`.

Given the same source commit, launcher bytes and redistributable inputs, the
packaging ZIP metadata is deterministic. This does not claim that Rust/MSVC
compilation is byte-identical across different Windows/SDK installations.
Keep the exact toolchain, input CRT files and all artifact hashes with evidence.

## Verification and publication boundary

The workflow runs formatting, Clippy with warnings denied, launcher unit and
integration tests, and the candidate/portable packaging regressions before
uploading review artifacts. Local developer checks are:

```powershell
python -m unittest discover -s tools -p test_assemble_ugn_candidate.py -v
python -m unittest discover -s tools -p test_package_ugn_portable.py -v
```

CI compilation and packaging cannot establish authorized-account login,
ownership, first-run resource installation, multiplayer, saved-data preservation
or installer/portable operation on clean Windows. Record those actual outcomes
against the exact candidate source revision and tested binary/artifact hashes,
as required by [release acceptance](ugn-release-acceptance.md), before an owner
publishes the candidate. Keep existing website links until the newly uploaded
release assets have been verified independently.

This workflow deliberately has no publish option or release credentials. Any
future automated cross-repository publisher must require explicit dispatch,
validate committed mandatory acceptance tied to the exact source and tested
hashes, and use a dedicated `UGN_RELEASE_TOKEN` with the required
`UGN-Launcher` repository rights. Packaging must never generate manual-pass
claims or treat a timeout as acceptance.
