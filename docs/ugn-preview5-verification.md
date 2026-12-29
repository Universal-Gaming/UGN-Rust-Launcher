# Preview 5 R2 candidate verification

**Update after direct user testing:** the owner reported that a launch failed. The complete R2 portable was subsequently launched normally on this development PC, without route overrides or seeded welcome settings; both aliases opened the genuine first-run welcome and exited cleanly in isolated tests. A separate visible normal run reached the main launcher and opened the provider GUI; no active native game was observed in that snapshot. This does not resolve the owner's original failure. Actual no-argument Setup testing also found a clipped Install button at the default window height. R2 is retained as evidence while an R3 layout/status correction is prepared; it is not a release-ready delivery.

Verified December 28, 2026 (Pacific time; machine evidence uses UTC). **The R2 candidate passes local build, package and runtime checks. It is not a published or fully accepted public release.** Clean-Windows first-run and authorized-account acceptance remain pending. The owner has confirmed a clean Windows x64 PC or VM is available for that testing.

## Exact deliverables

The local delivery folder is `UGN-Worlds-Preview-5-r2` beside this checkout. Its nine files include both installer names, portable ZIP, matching source archive, release notes, SHA-256 inventory and three metadata files. `candidate.json` correctly retains `publication_ready: false`. Intended Preview 5 URLs in metadata are not live downloads; the website still links the existing published Preview 4 release.

| Artifact | Bytes | SHA-256 |
| --- | ---: | --- |
| `UGN-Worlds-Setup.exe` | 329,093,895 | `74c061a01d42542617ccdeb3cabe0936f2c89fc0dfb69a37a3ab4b2957d91d50` |
| `UGN-Worlds-Setup-Windows-x64.exe` | 329,093,895 | `74c061a01d42542617ccdeb3cabe0936f2c89fc0dfb69a37a3ab4b2957d91d50` |
| `UGN-Worlds-Portable.zip` | 272,963,926 | `6ef67c9a8c55eb33330d5abd3391fc712fdf0042c2b8e2f9dd9697066cc0e645` |
| `UGN-Worlds-Source-fd99033bd5.zip` | 81,526,889 | `2198a95cc07aef3f2a8a0136f578a95740b0f920951d29b30b3f1a7e0e6a0de7` |

The installer names are byte-identical. All nine artifact hashes and metadata were independently checked. The source ZIP's commit comment and version match packaging anchor `fd99033bd50bec4a766c0c797c91c8197a3b86f7`. This final report is a later documentation-only record; the accepted binary and archive inputs are not rebuilt merely to add their own test results.

## Binary provenance and completeness

The rebuilt launcher is 86,920,704 bytes, SHA-256 `fbda722202dc92a65bc3a7448f86ab3f3c892a62fcc9281d23a5189c781eeeb5`, compiled from `669143871ecf9dd00184b23775fd2fee062d7626`. Changes between that revision and the packaging anchor affect only README, changelog, screenshots and verification documentation. Release version is `0.1.0-preview.5`.

The checksum-verified public Preview 4 installer is the explicit runtime donor, SHA-256 `ed930a7d4cf8bb983596a696be1e81b251f40c7c69e26985844b597648628f22`. Existing binaries are preserved with their separate corresponding sources:

| Preserved binary | SHA-256 | Source revision |
| --- | --- | --- |
| Native game, both names | `fc85cdfdfab359dd836ecd71ed589429e08de36426b981960219bbc28b600517` | `9baefb5aecdc54175063ed35007d05df8f38a7e2` |
| Unchanged official Horizon provider 0.2.110 | `4fa633631efbe21919f08ef38f763fcaf2471095a2f4fc1227d3b8060cdc4d3c` | `8ac3dd0a8323ec54f484df08bb8affe2a60e5b4c` |

This is not a new native-game or provider compilation. The technical native slot remains `v0.1.0-preview.1`, separate from the launcher release. The complete public inventory also includes the preparer, control/server helpers, original compiled exporters, graphics support, Microsoft runtime prerequisite, configuration and attribution/license notices. Players need no Rust toolchain.

The portable ZIP contains **1,779 verified files**, 710,970,490 expanded bytes. It includes unmodified Microsoft-signed app-local `vcruntime140.dll` and `vcruntime140_1.dll` at the required locations. Both unique DLL signatures are Valid, version `14.51.36247.0`. PE architecture, import closure and loader policies were checked. The rebuilt launcher uses static CRT and imports allowed Windows system libraries. UGN executables are unsigned development builds.

No account stores, credentials, worlds, game JARs or proprietary prepared Minecraft resources are packaged. Authorized resources and managed Java are provisioned through the normal owning-account setup. Original Horizon LGPL/MIT grants, authorship and third-party notices remain; UGN branding does not override them.

## Observed results

| Check | Result |
| --- | --- |
| Full launcher library suite | 1,271 passed, 33 ignored, zero failures |
| Full UI/CLI suite | 251 passed, 1 ignored, zero failures |
| Integration suites | 27 passed, 2 ignored, zero failures |
| Packaging/publication behavioral tests | 22 passed |
| Formatting, strict Clippy, production x64 build/imports | Passed |
| Production GUI | All nine routes at default and minimum sizes; 18 captures, clean exits, unchanged foreground |
| Corrupted actual installer | Correctly refused before installation |
| Actual fresh installer | Exit 0; all 1,771 installed payload hashes verified |
| Modified-file update | Correctly refused without replacing the modified file |
| Unchanged-payload update | Passed |
| Actual installed normal MCP startup | Passed; unowned historical update/backup files retained |
| Actual uninstall | Passed; modified owned files, unowned backups, settings and save sentinels retained |
| Original Windows registration | Snapshot values, types, subkeys, DACLs and parent state restored and compared equal |
| Independent portable extraction | Every member, embedded inventory and checksum verified |
| Actual portable startup | Both launcher aliases report Preview 5; native, preparer and provider probes passed |
| Empty-account ownership enforcement | Play and native-resource download refused before session/download creation |
| Settings and canonical update GET | Persistence passed; HTTPS metadata check returned `up_to_date` for current Preview 5 |
| Source archive | Exact packaging commit and version verified |

Fresh native survival, creative, two-client local LAN and settings scenarios also passed on the unchanged packaged game. See [the acceptance record](ugn-release-acceptance.md) for timings, isolated saves, exact native hash and the documented survival placement fixture. These local LAN checks do not establish fresh authenticated online multiplayer. Audio was disabled; this is not audio or full gameplay-parity certification.

The [GUI report](ugn-preview5-gui-verification.md) includes a genuine screenshot and precise capture limits. Route rendering and separate headless navigation tests do not establish real account authorization or first-run resource installation.

## Failure caught before delivery

The first Preview 5 candidate passed portable checks but failed actual fresh installation when a temporary staging path exceeded Windows' traditional path limit. A direct WinAPI probe reproduced failure for the normal long path and success for its extended form. R2 canonicalizes the existing parent and uses extended paths for both temporary and final persistence. A real deep-path installation/update regression now verifies bytes and final file attributes, and the actual complete R2 installer subsequently passed.

R1 artifacts are retained in `UGN-Worlds-Preview-5-failed-r1` and are not the delivery candidate. Their failure and earlier Preview 4 uninstall/startup failures remain recorded. No failed candidate was published. R2 also fixes the confirmed Preview 4 redirected updater URL and filename-based cleanup that could remove modified programs or unrelated backups.

## Website, source and hosted automation

The owner-approved website commit `6aed2e7a8d3ade949547541d81c7bd74b994ff7f` is published at [launcher.universalgaming.us](https://launcher.universalgaming.us/). GitHub Pages deployment succeeded. Live browser checks at 1,365, 390 and 320 pixel widths verified navigation, help, genuine historical screenshots, downloads and absence of horizontal overflow or JavaScript/network errors. Preview 4 download links remain intact; no unverified Preview 5 download button was added.

Source changes are on [the isolated review branch](https://github.com/Universal-Gaming/UGN-Worlds/tree/codex/public-preview-5-20261228). Original local uncommitted visual work is preserved. [Hosted launcher checks for corrected code](https://github.com/Universal-Gaming/UGN-Worlds/actions/runs/52443298451) are still running at the time of this record; no hosted pass is claimed. The earlier superseded run was cancelled, not passed.

Manual candidate and publishing workflows are supplied, with exact source/hash verification and twelve required real acceptance checks. GitHub rejected a branch-only dispatch because their definitions are absent from the default branch. The heavily diverged main branch was preserved; activation requires an owner-reviewed compatible workflow rollout or explicit release/default-branch decision, rather than wholesale merging this fork. See [GitHub's manual-workflow prerequisite](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/manually-run-a-workflow) and [the publication guide](ugn-publish-accepted-candidate.md).

## Remaining acceptance

The development computer has build tools, a preinstalled system runtime, GPU drivers and prepared private resources. Its successful tests do not establish first-run behavior on a clean Windows system, Microsoft prerequisite installation/UAC, fresh owning-account sign-in, refresh/logout/switching, a complete authorized resource download/recovery or authenticated online play. The owner has a clean Windows x64 device and has been given `UGN-Worlds-Preview-5-TESTING.md` with the exact R2 files and twelve pending checks. A device being available is not a test pass.

Use **Set up UGN Worlds** / **Sign in for online play** to reach the bundled unchanged provider. The separate UGN Microsoft profile identity grants no game entitlement. The owner confirmed no Minecraft-approved UGN application ID is available, so direct UGN Minecraft sign-in remains unavailable; no other application's registration or credentials are substituted. Live UGN profile registration/consent/MFA acceptance is also separate from mock-provider tests.

Android's previously withdrawn candidate still lacks verified device startup/gameplay. No APK is delivered or advertised. The [scoped dependency audit](ugn-security-audit-20261228.md) documents advisory reachability and maintenance recommendations; it is not comprehensive security certification.

No public Preview 5 release or fabricated acceptance record has been created. Publication remains pending actual required acceptance.

## Retained local evidence

- `.local/release-checks/r2-verification-results.json`, `r2-installer-focused.log`, `r2-main-tests.log`, `r2-complete-suites.json` and `r2-complete-suite-*.log`.
- `.local/release-checks/r2-assembly-result.json` and assembly log.
- `.local/release-checks/final-production-gui-20261229T035400Z/report.json` and 18 original captures.
- `.local/portable-qa-r2/independent-portable-report.json` and actual CLI logs.
- Original checkout: `.local/release-audit/installer-qa/preview5-r2/report.json` and step logs; R1 failure and `longpath-repro/result.txt` remain alongside it.
- `.local/release-checks/website-live-20261228/report.json` and native-game scenario report identified in the acceptance record.

These private diagnostic directories are excluded from public source and runtime packages. Artifact checksums identify the delivered bytes; this report does not turn pending manual checks into passes.
