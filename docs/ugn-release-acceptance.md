# UGN Rust Launcher Windows candidate acceptance

Updated December 29, 2026 (Pacific time). The current source is the renamed,
single-application UGN Rust Launcher development candidate, version
`0.1.0-preview.5`. It is not a verified public release. Earlier UGN Worlds
Preview 4 and Preview 5 R1/R2 binaries, packages and test results are historical;
they do not verify this changed source or its new native build.

The immutable current candidate was built and packaged from
`9068477bf97914a7820d14cab21d00f8d577c3e8`. Its completed engineering checks,
exact hashes and development-host limitations are recorded in
[Preview 5 verification](ugn-preview-5-verification.md). The application remains
unpublished and all twelve real manual acceptance gates below remain pending.

## Current product and repository

The source repository is [Universal-Gaming/UGN-Rust-Launcher](https://github.com/Universal-Gaming/UGN-Rust-Launcher).
Distribution remains in the separate [UGN-Launcher release archive](https://github.com/Universal-Gaming/UGN-Launcher/releases).
The existing website and earlier UGN Worlds downloads are preserved. No new
UGN Rust Launcher download or successful publication is claimed by this record.
The canonical UGN runtime branch is `ugn-rust-launcher`, now the repository's
default branch. It was promoted at revision `b8fa20ec34` on December 29,
2026. The older `main` foundation, Android branches and their history remain
preserved. UGN workflow definitions are available on the canonical default branch
for manual dispatch. See the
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

Minecraft approval, a verified owning profile and authenticated installation or
gameplay remain unverified. The fresh live check using this candidate's actual
launcher reached Minecraft Services but ended with HTTP 403 before a validated
owning profile. No game resources were downloaded and the private scratch was
removed. The specific reason was not retained: this response does not establish
invalid registration, review rejection or lack of Java ownership. The flow has
ended; no sign-in prompt is awaiting completion. Refresh, switching, logout and
full end-to-end acceptance remain unverified. See the
[owner record](ugn-microsoft-application.md). The existing UGN registration is
configured and review was submitted; another application ID is not needed.

No other launcher's registration, account store or tokens may be substituted;
public desktop applications must not embed a client secret.

## Source, native build and packaging gates

Fresh Windows x64 launcher and native production binaries, assembly and isolated
development-host package QA completed for source
`9068477bf97914a7820d14cab21d00f8d577c3e8`. Successful hosted checks ran at
`b8fa20ec34bf6e2055a94187f8089e4acf893716`; six recorded Rust input object
identities are unchanged at the packaged source. Package-tool changes were
checked separately. The [verification report](ugn-preview-5-verification.md)
records these distinctions and exact binary/artifact hashes. No historical
gameplay or earlier UGN Worlds package result is reused as current acceptance.

| Engineering gate | Current status and required evidence |
| --- | --- |
| Launcher and native source | Hosted launcher suite: 1,569 passed, 36 ignored; shared ownership tests: 8 passed. Formatting, strict Clippy, player launcher build and imports passed. Fresh production launcher/native builds are bound to source `9068477bf9`. |
| Fresh native client | Newly rebuilt native SHA-256 `c3c8122b94b0cebef24399e38698615c1b772dcf9ffe8f32ab8ce4ccf9263335` and matching source verified; packaged aliases match. Nine actual public-native metadata/refusal cases passed. No authenticated native gameplay was tested. |
| Trusted historical inputs | Exact pinned Preview 4 donor validation passed before bounded helper selection. The retained preparer is not rebuilt: its source API is 0.1.1, separately preserved with exact donor source/provenance; current in-process preparation source is 0.1.2. Donor provenance is not an invented helper build revision. |
| One-application payload | New archives exclude the compatibility-provider subtree. Actual installer/portable startup remained in UGN; original licenses, credits and retained helper source are preserved. Older dormant files may remain on upgrade for data preservation. |
| Public authorization capabilities | Actual staged launcher/native metadata passed compiled publisher-configuration, owner-required and nondevelopment checks. Public no-account/developer and missing/unusable-session negatives refused. Real owning-account and cached-owner outage acceptance remain unverified. |
| Complete player distribution | Nine candidate outputs assembled and integrity checked, including identical setup aliases, portable ZIP, source ZIP and metadata/checksums. Thirty-six focused packaging checks passed. These are local candidate files, not a published download. |
| Portable dependencies | All 2,212 portable files verified, PE/import closure and two signed app-local Microsoft CRT DLLs checked. No compatibility provider, account stores, worlds, game JARs or prepared licensed resources found. This development-host result is not clean-Windows proof. |
| Ordinary first startup | Both complete portable launcher aliases passed no-argument startup, ordinary/minimum 976x608 window, welcome Continue, persistence and clean exit. Actual installed wizard Install/Done/Launch/welcome/Continue/Play/Accounts passed on the development host. Native game launch and required-file acquisition remain unverified. |
| Privacy and recovery | Isolated quiet installation verified 2,204 files; corrupt-input refusal, modified-update refusal, unchanged update, uninstall/data preservation and owned/retargeted shortcut handling passed. Registration restored. Live account handling and interrupted authorized-download recovery still require real acceptance. |
| Hosted candidate/publishing workflow | Canonical default-branch promotion and the cited hosted checks completed. The complete hosted candidate workflow for the final packaged source and all publication acceptance gates remain pending. Checks/default-branch settings do not authorize publication. |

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
