# UGN Rust Launcher Windows installer

`UGN-Rust-Launcher-Setup.exe` and `UGN-Rust-Launcher-Setup-Windows-x64.exe` contain identical bytes. The latter is a self-contained, per-user Windows x64
development installer. It opens the existing UGN setup wizard, installs every
checksum-verified public runtime file, creates Start menu and optional desktop
shortcuts, and registers an uninstall entry. The game installs per user. If the
required Microsoft Visual C++ runtime is missing or older, setup runs the included
Microsoft-signed runtime installer; Windows can request administrator approval
for that prerequisite. Existing unowned or modified files are preserved. Close
the game before updating.

The installer contains the UGN launcher, native UGN game, preparer, control and
server helpers, graphics runtime, original compiled resource exporters and license
notices. New candidate packages contain no separate Horizon launcher. They do not contain
Mojang game data, prepared licensed resources, credentials, account stores, worlds
or one particular user's paths. Internet access is needed for first-run setup.
This remains an unsigned development preview.

Public launcher/native gameplay requires verified entitlement and matching
identity. Account-free local-preview/developer switches and direct native
missing/fake-session gameplay are refused. Same-account cached offline play is
limited to recognized temporary transport/service outages with a matching
private owner record and no known revocation; it cannot authorize downloads.
Private `ugn-dev-harness` builds are test-only, rejected by public packaging and
excluded from authenticated public acceptance.

## First run

Open **UGN Rust Launcher** from the Start menu or desktop and complete its
appearance welcome. The current flow keeps game-account controls, required-file
preparation and native game launching in UGN. No second Horizon application is
opened for setup or Play.

**Current registration status:** UGN's own public Microsoft application has
been renamed for UGN Rust Launcher and saved with public device flow enabled.
Minecraft authorization and real owning-account acceptance remain unverified;
[the owner record](ugn-microsoft-application.md) records the submitted review and
incomplete live probes. A saved registration does not establish approval or
ownership. Game sign-in, required-file setup and normal Play must each succeed
through the selected game account before they can be described as verified.
**UGN identity (optional)** does not grant game access. Do not use another
launcher's client ID or import its account credentials.

Once game-service authorization is established, the acceptance path is:

1. In **Accounts**, use **Sign in to play UGN Rust Launcher** and **Sign in with Microsoft**
   for the account that owns Minecraft: Java Edition. Complete Microsoft's normal
   browser/device-code authentication yourself. No password is entered into UGN.
2. UGN verifies the selected Minecraft profile and ownership. Detect existing
   compatible files or select their folder. Detection does not prove ownership;
   only matching verified Minecraft Java 26.3 resources are reusable.
3. Prepare required files inside UGN. Downloads, managed Java and the native
   resource preparer use the launcher's progress/error/retry controls. Existing
   installations remain unchanged; private licensed data stays on the player's PC.
4. Start **Play** after ownership and preparation succeed. It launches
   the bundled UGN native client. Optional **Join UGN server** uses the same
   authenticated native session for `play.universalgaming.us`.
5. Refresh, switch or sign out of the Minecraft account in UGN's account controls.
   Optional UGN identity has its own independent sign-out state.

These are acceptance steps, not a claim that real-account or clean-PC testing has
passed. Follow [the current testing checklist](ugn-native-flow-testing.md).
The [private local harness](ugn-local-preview.md) is available only in explicit
nondefault development builds. It is not included in a public player package and
cannot replace an owning-account acceptance test.

Detection reads known installation locations and validated custom folders. It
does not scan entire drives, run programs from discovered folders, or copy accounts
or worlds. Original installations remain unchanged. Compatible partial installs
can supply verified files while missing or damaged ones are obtained normally.
Prepared-resource reuse excludes the cache bound to an older installation path.
Only public folder-selection metadata is retained by game-file detection.

For read-only diagnostics, run `horizon-launcher.exe --json game-files`.
`game-files --folder PATH` validates and remembers a custom folder. Neither
command signs in or grants online access.

## Launcher updates

Preview 5 uses the canonical official website's `downloads/windows.json`
over HTTPS in the background at startup. Preview 4's older GitHub Pages URL
now redirects to the custom domain; its strict checker refuses that redirect.
Preview 4 users must install a later verified setup manually from the official
website when one is published. This candidate is not a published update yet.
The status bar shows **Up to date**,
offers a newer version with **Update launcher** and **Not now**, or shows a
retryable connection error. **Check for updates** checks again. A failed check
does not stop play. **Update launcher** opens the complete Windows installer in
the default browser. Save and quit the game, close the launcher, then run setup
to update the existing installation. Existing worlds and protected sign-in data
are retained. Older previews require the complete setup once to gain the
corrected startup checker.

The launcher validates the release schema, semantic version, platform, installer
filename, checksum, size, source revision and exact official GitHub URLs. It does
not silently download or execute an installer, nor replace UGN with an upstream
Horizon build. The published SHA-256 is available for manual verification; merely
checking metadata does not verify downloaded installer bytes. This remains an
unsigned preview. `horizon-launcher.exe --json check-updates` (or `update --check`)
provides the same read-only check. `UGN_LAUNCHER_NO_UPDATE_CHECK=1` disables the
automatic check for isolated/offline testing; manual checking remains available.

## Publishing an update

Set the next launcher version in `packaging/ugn-worlds-version.txt`. Build, test
and commit the launcher, then package the matching full installer. Upload the
installer, corresponding tracked-source ZIP, checksums and canonical Windows
metadata to a new UGN-Launcher release before updating the website. Update
`downloads/windows.json` and the download card together only after all release
assets are publicly available and their hashes match. Keep the v1 metadata fields
stable so installed launchers can read future releases. Android must use the same
release version when a functioning, tested Android port becomes available.

## Packaging and source

Build the launcher with the existing x64 MSVC build and static CRT. Run the strict
compiler checks and targeted launcher tests, then commit the verified source.
`tools/package_ugn_windows_installer.py` stages only explicit public inventories
and verifies binary architecture, dependency names, native game pins, original
exporter classes, every file SHA-256 and the payload ZIP CRCs. A full 40-character
source revision and a clean tracked working tree are required. Supply the freshly built native client with `--native-client`, its verified `--native-client-sha256` and the matching `--native-source-revision`; the candidate may not relabel an older game binary as newly built. The branded game entrypoint is `UGN-Rust-Launcher-Client.exe`. Candidate assembly
first verifies the entire exact Preview 4 donor, including its historical provider
pin, before selecting native runtime files. No `compatibility-provider/` file is
allowed in a newly assembled candidate. App-local portable CRT files are resolved
beside the native programs that actually need them.

The payload layout is `payload/` plus `UGN-Public-Payload.json`, whose schema is
`{version:1, source_revision:COMMIT, files:{RELATIVE_PATH:SHA256}}`. The installer
appends that ZIP to the launcher and adds a bounded offset/size/SHA-256 footer.
The Rust entrypoint verifies and extracts it into a fresh temporary directory,
starts the setup wizard from its bare executable prefix, forwards arguments and
returns the child's exit code. Paths, file types, size limits and inventory
hashes are checked before installation. The checksum detects corruption; this
unsigned preview does not claim publisher-signature verification.

An installed-file inventory limits uninstall to unchanged files owned by this
installation. World and account data are preserved by default. Runtime/profile
configuration is public metadata generated separately on each PC; it never
belongs in the release payload.

An upgrade may retain dormant older files from an earlier installation to protect
modified or unowned data. Their presence is not a setup/Play handoff: the new
application does not invoke the former compatibility launcher. No old provider
account profile is imported into UGN.

Publish the verified installer, checksum list, release metadata and corresponding
source archive as UGN-Launcher release assets. Keep its website's download URL,
byte count, SHA-256 and source revision synchronized with those exact artifacts.
Retain Horizon authorship, LGPL/MIT grants and all required native/helper notices.

## Owner-only application configuration

UGN needs its own approved Microsoft public desktop application for Xbox and
Minecraft services. The existing technical configuration key is
`HORIZON_MSA_CLIENT_ID` at build time or in the process environment. A public
application ID is not a client secret; a desktop client must not embed a secret.
The optional profile-only OIDC sign-in does not prove Minecraft service
authorization. The existing UGN public registration has public device flow enabled;
its Minecraft service approval is still being tested. Merely saving a public ID
or supplying an arbitrary one is not approval. Keep this configuration out of the
ordinary player setup flow.
