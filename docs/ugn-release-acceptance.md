# Windows public preview acceptance

This branch continues the published Windows Preview 4 source, `bc71cb6d40a50dfc771f8c91b190cedaab5922f6`, as a Preview 5 candidate. It does not replace the original working checkout or its uncommitted visual work. Android development remains on its existing separate branch. Preview 5 is not a verified public release yet.

## Repository and release audit, December 28, 2026

The UGN-Worlds repository has `main`, `development/preview-1`, `development/android`, `android-compatibility-test`, `codex/ugn-worlds-microsoft-auth-20261215` and `codex/ugn-worlds-android-20261215` branches. The newest Android branch is 30 commits ahead of the older Windows baseline. Its unverified Android changes were not merged into this Windows candidate. The original local checkout is preserved separately.

Windows distribution and the live website use the separate [UGN-Launcher repository](https://github.com/Universal-Gaming/UGN-Launcher). Its published Windows previews are 2, 3 and 4; the newest is [Preview 4](https://github.com/Universal-Gaming/UGN-Launcher/releases/tag/ugn-worlds-preview-4-20261215). UGN-Worlds itself currently has no releases. The live site is [launcher.universalgaming.us](https://launcher.universalgaming.us/), rather than the organization homepage.

The existing Preview 4 installer is 329,130,266 bytes with SHA-256 `ed930a7d4cf8bb983596a696be1e81b251f40c7c69e26985844b597648628f22`. Its complete download was verified against GitHub's published digest before extracting its explicit public inventory. The preserved native game and unchanged official provider have separate source revisions and checksums; a new launcher build must not claim that those older binaries were rebuilt from this branch.

The original LGPL-3.0-or-later license, earlier MIT grants, Horizon authorship and dependency notices remain. Original UGN code changes use the repository's existing LGPL terms. UGN branding does not replace upstream license grants or imply Mojang/Microsoft affiliation.

## Acceptance boundaries

| Gate | Evidence and status |
| --- | --- |
| Complete public runtime | Published installer has explicit bounded payload, native client, preparer, control/server helpers, original compiled exporters, graphics runtime, unchanged provider and notices. Rechecked portable integrity and startup results are recorded in the portable verification document. |
| Account ownership | Unchanged official provider performs Microsoft/Xbox/Minecraft authentication, entitlement and profile checks. Earlier authorized account and online-server tests are recorded in the Windows and online verification documents. They do not substitute for a fresh player's interactive sign-in. |
| Direct UGN Minecraft application | Owner confirmed December 28 that no approved application ID is available. Direct UGN Minecraft sign-in remains unavailable; no provider registration or credentials are copied. |
| UGN Microsoft identity | Separate PKCE profile identity, not a game entitlement. Mock-provider and unique Credential Manager tests are available; real registration/consent/MFA acceptance remains a manual gate. |
| Windows private session files | Files now receive a protected current-user ACL before any secret bytes are written. A focused actual-Windows ACL regression and Clippy check passed; rebuilt integration results are recorded below when available. |
| Downloads and resource preparation | Existing checksum verification, managed Java, interrupted download retry and repair paths are preserved. Public packages contain no licensed resources or per-user profile. Complete download on a new Windows computer still requires authorized first-run testing. |
| Game and settings | Historical gameplay tests are kept separately. Fresh tests must identify the packaged binary hash and isolated saves; current results are recorded below when available. |
| Dependency security | [Scoped December 28 audit](ugn-security-audit-20261228.md), with official advisory URLs, feature reachability and maintenance recommendations. This is not a comprehensive security certification. |
| Clean Windows installation | Not established by tests on the development computer. Requires a clean x64 Windows VM or physical computer, including first-run sign-in and private resource preparation. No clean-PC pass is claimed. |
| Android | Latest candidate was withdrawn after startup/lifecycle failures. Source fixes require rebuilt native libraries and actual device gameplay acceptance. No verified APK is published. |
| New public release | Pending required acceptance. Existing Preview 4 download links remain intact. Candidate binaries or successful CI compilation must not be described as a verified Preview 5 release. |

## Changes in this candidate

- Create Windows account session/fallback-secret files with private ACLs at creation, including fail-closed handling when filesystem permissions cannot protect them.
- Correct obsolete fork-specific unit fixtures without changing the behavior being tested; preserve optional server choice and existing server-list data.
- Derive a complete portable distribution from the checksum-verified public installer, with licensed app-local Microsoft runtime DLLs, per-file checksums and provenance.
- Add portable corruption/path/inventory tests and a separate Windows launcher formatting, test, lint and compilation workflow. The historical baseline workflow remains available.
- Refresh repository download/build guidance, security reporting and issue forms while preserving upstream credits and notices.
- Review website requirements, support, changelog, source/download links and genuine historical screenshots at desktop and mobile widths.

## Fresh verification

The native game extracted from the public Preview 4 installer and complete portable package was tested again on December 28 (Pacific time). Its SHA-256 is `fc85cdfdfab359dd836ecd71ed589429e08de36426b981960219bbc28b600517`, 178,319,872 bytes, corresponding to the separately pinned native build `9baefb5aecdc54175063ed35007d05df8f38a7e2`. This is a fresh test of the existing packaged native binary, not a new native compilation.

| Fresh native check | Result | Scope |
| --- | --- | --- |
| Survival | PASS, 89.71 seconds | Menu creation, mining/pickup, inventory crafting, actual plank placement and save/reopen. |
| Creative | PASS, 24.00 seconds | Generated world, movement/jump, placement/mining and save/reopen. |
| Local multiplayer | PASS, 20.05 seconds | Two intentionally offline local LAN clients; player list, block/inventory/chat/entity updates and reconnect state. |
| Settings | PASS, 8.31 seconds | Actual About/Settings widgets and FOV/render-distance/cloud persistence across restart. |

All test processes exited cleanly. Tests rendered offscreen at 960 × 540 with a 60 FPS cap, explicitly selected private prepared resources and unique isolated saves; audio was disabled. The survival harness retained a failed nearby-placement search in dense vegetation, then used its documented explicit stone-floor/clear-air fixture in that scratch world. Actual survival placement subsequently consumed a crafted plank. This fallback does not claim the original placement heuristic or optional item-drop step passed. Screenshots were produced by the renderer; the survival image was visually inspected.

Evidence is retained in `.local/release-gameplay-qa/20261229T022405.466537Z/report.json`, scenario transcripts, logs and PNG captures in this worktree. The harness's optional Git HEAD probe returned no value; that field is not used as binary provenance. The public package inventory and native pin above identify the executable. No profile, account store, token or player world entered the public package.

The portable builder's seven corruption/inventory/entry-type/reproducibility checks and four isolated actual executable startup probes passed. The Preview 4 portable ZIP is 272,606,849 bytes, SHA-256 `f0346ef4beecc6454ee3dc95d48264c2254ff6e913f770b0827123ae77156303`, with 1,779 files. See [portable verification](ugn-portable-verification-2026-12-28.md). It includes unmodified Microsoft-signed app-local runtime DLLs from the licensed Visual Studio redistributables.

The revised changed-launcher suites pass: **1,271 library tests, 251 UI/CLI tests and 27 integration tests**, with 36 explicitly ignored tests. The UI suite exercises all nine product destinations through visible navigation controls, including bounded narrow-width navigation and both themes. The integration suite crosses normal startup and preserves unowned update/backup files. The Windows private-file ACL, exclusive update staging, rollback and uninstall ownership regressions pass. Twenty-two portable, candidate-assembly and publication-gate tests also pass.

Strict launcher Clippy with warnings denied, formatting and the production static-CRT Windows x64 build pass. The production executable imports only allowed Windows system libraries. Compilation and dependency inspection on this development PC do not establish clean-Windows acceptance. Actual packaged Preview 5 installer, portable and final GUI checks are recorded separately after assembly; they are pending at this source snapshot. The unchanged native client tested above remains pinned separately.

Actual revision 1 installer acceptance exposed a long-path failure during fresh installation, despite its portable and GUI checks passing. Windows' raw temporary-file persistence API rejected a staging path beyond the traditional path limit. Revision 2 canonicalizes the existing destination parent and uses extended Windows paths for both the staging and final names. Its new real deep-path installation/update regression verifies exact bytes and normal final file attributes. The failed revision 1 artifacts and original registration-restoration evidence remain preserved separately; no revision 1 release was published.

The tested source is available on `codex/public-preview-5-20261228`. GitHub launcher checks have started for the corrected source; no hosted pass is claimed here. The new manual candidate workflow cannot be dispatched until its definition is reviewed onto the repository's default branch: GitHub returned HTTP 404 for a branch-only workflow. The heavily diverged default branch remains preserved. Workflow activation needs an owner-reviewed compatible rollout or explicit release/default-branch decision; wholesale merging this older fork branch is not recommended. No default branch or release has been changed to bypass that requirement.

Prior December 15 reports remain historical evidence for their exact binary hashes. No pending check is counted as a pass.
