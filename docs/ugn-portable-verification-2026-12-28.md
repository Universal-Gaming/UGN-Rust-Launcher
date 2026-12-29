# Windows portable packaging verification — December 28, 2026

This report covers the public **Preview 4** payload and the portable packaging
tool. It does not claim a new native game build, a completed Preview 5 release,
a clean Windows installation test or a new player's completed sign-in.

## Verified inputs and artifact

The public [Preview 4 release](https://github.com/Universal-Gaming/UGN-Launcher/releases/tag/ugn-worlds-preview-4-20261215)
installer was downloaded and independently matched to its GitHub release asset
size and SHA-256 before its embedded payload was opened:

| Input | Verified value |
| --- | --- |
| Installer filename | `UGN-Worlds-Setup-Windows-x64.exe` |
| Installer bytes | 329,130,266 |
| Installer SHA-256 | `ed930a7d4cf8bb983596a696be1e81b251f40c7c69e26985844b597648628f22` |
| Embedded public payload source | `bc71cb6d40a50dfc771f8c91b190cedaab5922f6` |
| Embedded launcher version | `0.1.0-preview.4` |

The complete portable package was generated from that exact public inventory.
The packager checked the installer footer and archive checksum, every payload
file SHA-256, paths, entry types, inventory completeness, x64 PE architecture,
transitive imports and the finished portable ZIP's per-file SHA-256 values.

| Output | Observed value |
| --- | --- |
| Portable filename | `UGN-Worlds-Portable.zip` |
| Portable bytes | 272,606,849 |
| Portable SHA-256 | `f0346ef4beecc6454ee3dc95d48264c2254ff6e913f770b0827123ae77156303` |
| Complete ZIP file count | 1,779 |
| Publisher signature | Unsigned development preview |

App-local `vcruntime140.dll` and `vcruntime140_1.dll` were supplied at the program
root and beneath `compatibility-provider/`. Both are unmodified x64 release DLLs
from the licensed Visual Studio REDIST directory. Windows Authenticode reported
**Valid**, publisher **Microsoft Windows / Microsoft Corporation**, file version
**14.51.36247.0**, for both. They satisfy the pinned game's MSVC compiler version.
The portable manifest records their file checksums and publisher metadata.

## Actual tests

Seven focused behavioral tests pass. They verify deterministic complete ZIP
output, corrupt installer/footer/archive refusal, bad file checksum refusal,
private state and Windows path refusal, unlisted/case-aliased entry refusal,
symbolic-link entry refusal, and ambiguous/incomplete inventory refusal. A
failed validation leaves no exposed output directory. Existing output is refused.

The ZIP was extracted into a fresh local QA directory. With isolated game,
launcher, online, XDG, trash, clipboard and desktop locations, audio/telemetry
disabled and automatic updates disabled, these real executable probes exited 0:

| Probe | Result |
| --- | --- |
| `UGN-Worlds-Launcher.exe --version` | Reports `0.1.0-preview.4` |
| `horizon-launcher.exe --json versions` | Bundled native Preview 1 slot is available and installed |
| `horizon-client.exe --help` | Native client command-line help loads |
| `horizon-prepare.exe --help` | Resource preparer command-line help loads |

The native slot name predates the launcher version; these are separate version
identifiers. These probes establish program startup on this development PC.
They do not establish first-run interactive setup, GUI navigation, authenticated
multiplayer or game rendering on a computer without development tools.

Private local evidence is under the original checkout's
`.local/release-audit/portable-preview4/portable.json` and
`.local/release-audit/portable-cli-qa/report.json`, with individual stdout/stderr
logs. These private QA paths are not package inputs. No profiles, accounts,
credentials, worlds or proprietary prepared game data were read into the ZIP.

Clean Windows testing and authorized account interaction remain release
acceptance gates. This report's portable checksum applies to this exact Preview
4 artifact; any later installer or changed input requires new packaging and
verification.
