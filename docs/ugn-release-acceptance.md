# UGN Rust Launcher Windows candidate acceptance

Updated December 28, 2026 (Pacific time). The current source is the renamed,
single-application UGN Rust Launcher development candidate, version
`0.1.0-preview.5`. It is not a verified public release. Earlier UGN Worlds
Preview 4 and Preview 5 R1/R2 binaries, packages and test results are historical;
they do not verify this changed source or its new native build.

## Current product and repository

The source repository is [Universal-Gaming/UGN-Rust-Launcher](https://github.com/Universal-Gaming/UGN-Rust-Launcher).
Distribution remains in the separate [UGN-Launcher release archive](https://github.com/Universal-Gaming/UGN-Launcher/releases).
The existing website and earlier UGN Worlds downloads are preserved. No new
UGN Rust Launcher download or successful publication is claimed by this record.
The older `main` foundation and Android branches remain preserved. The intended
canonical UGN runtime branch is `ugn-rust-launcher`; the owner will create it at
the exact tested revision and promote it to default only after final checks.
This record does not claim that promotion has happened. Minimal UGN workflow
definitions are available on `main` for manual dispatch. See the
[canonical-branch candidate build guide](ugn-build-candidate.md). A workflow
definition, default-branch setting or successful dispatch alone is not acceptance.

The normal player flow must remain in one UGN application: Microsoft game-account
sign-in, selected-account ownership verification, required-file installation and
native resource preparation, then native Play. Microsoft's browser/device-code
page is part of legitimate authentication. A second Horizon launcher is not part
of the new setup, Accounts, Play or optional server connection flow. Historical
provider APIs retained in source do not authorize a normal handoff.

The optional UGN identity is separate from the selected Minecraft game account.
Profile identity alone grants no Minecraft ownership or game-service access.
Public launcher and native gameplay require verified entitlement and matching
Minecraft identity. Account-free local-preview/developer switches and direct
native missing/fake sessions must refuse. Same-account cached offline play needs
a matching private owner record, no known revocation and a recognized temporary
transport/service outage; denial or mismatch refuses and cached offline never
authorizes downloads. The nondefault `ugn-dev-harness` feature is private test
tooling, rejected by public packaging; its gameplay does not count as
authenticated public acceptance.

## Registration and authorization status

UGN's existing public Microsoft application ID
`0e6147fc-b8bf-4c73-8c8a-49ca7aa7ddd2` is UGN-owned, renamed **UGN Rust Launcher**,
and saved with public-client/device-flow settings, UGN logo and homepage. The
user submitted AppID Review and observed Mojang's thank-you confirmation. Final
submitted values were not re-read. Submission is not approval, and this record
makes no EULA/legal-compliance attestation or review-timetable claim.

The first official auth-only probe passed Microsoft, Xbox Live and XSTS, then
Minecraft Services returned HTTP 403 before entitlement/profile checks. Its exact
reason was not captured. A fresh diagnostic stopped at Microsoft HTTP 400 before
Xbox and did not resolve that reason. No Minecraft approval, ownership, matching
profile or real owning-account game session is established by these results.
Refresh, switching, logout and full end-to-end acceptance remain unverified.
See the [owner record](ugn-microsoft-application.md).

No other launcher's registration, account store or tokens may be substituted;
public desktop applications must not embed a client secret.

## Source, native build and packaging gates

The renamed launcher and native client require fresh builds from the selected
committed candidate source. Current source build, full regression, lint and
packaged-runtime results are pending at this snapshot. Earlier passing test
counts, static-CRT binaries and native gameplay hashes are not carried forward as
results for the new candidate. Final source revisions, executable hashes and
package hashes must be recorded after the new builds and assembly complete.

| Engineering gate | Current status and required evidence |
| --- | --- |
| Launcher and native source | Pending fresh formatting, strict Clippy, relevant unit/UI/integration checks and Windows x64 production builds. Record the exact source revision and hashes. |
| Fresh native client | Required. Verify the explicitly supplied native client SHA-256 and matching source revision. Do not relabel the old donor game or its gameplay evidence as newly built. All packaged aliases must contain the selected new client bytes. |
| Trusted historical inputs | Candidate assembly must verify the complete exact published Preview 4 donor and its original bounded inventory before selecting retained helper files. Preserve each unchanged helper's own provenance. Donor verification does not establish new application acceptance. |
| One-application payload | New installer and portable inventories must omit the complete compatibility-provider subtree and its second launcher. Preserve native helpers, required licenses and credits. Dormant older files may remain on upgrade for data preservation; the application must not invoke them. |
| Public authorization capabilities | Source gates are implemented; final production-byte checks remain pending. Packaging must execute the staged launcher/native metadata, require compiled publisher configuration and owner enforcement, and reject development/missing capabilities. Public account-free/fake-session negatives and real cached-owner outage behavior require validation. |
| Complete player distribution | Pending assembly and actual checks of `UGN-Rust-Launcher-Setup.exe`, its byte-identical `UGN-Rust-Launcher-Setup-Windows-x64.exe` alias, `UGN-Rust-Launcher-Portable.zip`, matching source archive and checksum/metadata files. No Rust or development tools may be required by players. |
| Portable dependencies | Pending actual new-package verification. Resolve required signed Microsoft CRT files beside native programs, check PE/import closure and every inventoried file, and keep licensed resources, credentials and worlds out of the payload. |
| Ordinary first startup | Pending the new complete package's no-argument welcome, navigation, setup and native Play checks. Forced-page or seeded-onboarding captures from R1/R2 do not establish this path. |
| Privacy and recovery | Pending fresh regression and actual checks of private credential/session storage, cancellation, interrupted-download recovery, atomic installation/update, rollback and preservation of modified/unowned files. |
| Hosted candidate/publishing workflow | Pending an owner-reviewed rollout compatible with the preserved default branch and a successful exact-source candidate run. No workflow/default-branch decision or acceptance check may be bypassed to publish. |

The portable entrypoint is `UGN-Rust-Launcher.exe`; the branded native client is
`UGN-Rust-Launcher-Client.exe`. Technical crate names, existing data locations and
legacy read compatibility may remain unchanged. Packaging filenames or source
branding alone do not establish that those executables have been built or tested.

## Required real acceptance

Follow [the current single-application checklist](ugn-native-flow-testing.md) and
[installer guide](ugn-windows-installer.md). Test the exact new installer and
portable hashes on clean Windows x64, including a separate clean snapshot for
portable runtime checks. Testing on the development PC cannot establish either
clean-Windows gate. Record the actual tester, Windows/GPU environment and evidence;
do not include passwords, tokens or account files.

| Manual gate | Status |
| --- | --- |
| Clean Windows installer | Pending |
| Clean Windows portable | Pending |
| Authorized Minecraft owning-account sign-in and correct profile | Pending |
| Session refresh | Pending |
| Logout | Pending |
| Account switching and selected-account ownership enforcement | Pending |
| Authorized resource and managed-runtime installation | Pending |
| Interrupted-download recovery | Pending |
| Native game launch, disposable-world play and save/reopen | Pending |
| Authenticated compatible-server multiplayer | Pending |
| Settings persistence | Pending |
| Existing data preservation during update and uninstall | Pending |

The optional UGN server is `play.universalgaming.us`. A status ping or intentionally
offline LAN test is not authenticated multiplayer acceptance. The publication
verifier requires all twelve real manual gates, matching artifact hashes, exact
source/run bindings and a committed reviewed record. Candidate metadata must
retain `publication_ready: false`; the separate reviewed acceptance record is
required before publication. No such new acceptance record or public release is
claimed here.

Android remains separate experimental work; no verified Android APK is offered.
Horizon authorship, LGPL-3.0-or-later terms, earlier MIT grants and third-party
notices remain preserved. UGN branding does not replace those terms or imply
Mojang/Microsoft affiliation.

## Historical evidence, not current acceptance

- [Preview 5 R2 verification](ugn-preview5-verification.md) records the earlier artifact hashes, old native provenance, observed launcher behavior, installer findings and unresolved owner-reported launch failure.
- [R1/R2 GUI captures](ugn-preview5-gui-verification.md) identify their exact old launchers and distinguish startup route rendering from full package/authentication acceptance.
- [Earlier Windows installer checks](ugn-windows-installer-verification.md), [portable verification](ugn-portable-verification-2026-12-28.md) and [provider-assisted online verification](ugn-online-preview-verification.md) apply to their recorded earlier versions only.
- [Earlier native gameplay verification](ugn-preview-verification.md) and [Microsoft profile integration verification](ugn-microsoft-auth-verification.md) retain their original dates, binary hashes and limits; they are not a new direct-game-account pass.
- [The scoped dependency security audit](ugn-security-audit-20261228.md) records the reviewed dependency scope and maintenance findings, not a security certification of a newly rebuilt distribution.

The original worktrees and historical reports remain preserved. No pending check
is counted as passed, and no older hash is presented as the current native build.
