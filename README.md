# UGN Rust Launcher

**UGN Studios · Minecraft: Java Edition · Windows, Android and Linux development**

[Downloads](https://launcher.universalgaming.us/downloads/) · [Help](https://launcher.universalgaming.us/help/) · [UGN Studios](https://universalgaming.us/) · [Licensing & credits](docs/ugn-licensing.md) · [Security](SECURITY.md)

UGN Studios develops UGN Rust Launcher, its bundled native Rust Minecraft-compatible client and dedicated server. Preview 6 is for launcher-interface and package feedback; authenticated game installation and gameplay remain unverified. Download only the files actually offered on the official site and compare their SHA-256 checksums. Players do not need Rust or a development environment for a published player package.

The [experimental download policy](docs/ugn-experimental-preview.md) keeps UI testing separate from the full [acceptance gates](docs/ugn-publish-accepted-candidate.md). [Preview 5 verification](docs/ugn-preview-5-verification.md) records the previous renamed candidate's exact engineering results; it does not verify changed Preview 6 binaries. Each offered download needs its own source, hashes and observed test scope. No unperformed owning-account or clean-device gate is counted as passed.

<p align="center"><img src="docs/media/ugn-rust-launcher-banner.svg" width="1000" alt="UGN Rust Launcher by UGN Studios, Universal Gaming Network"></p>

The [UGN Studios launcher site](https://launcher.universalgaming.us/) now has dedicated Downloads, Help and Licensing pages. Its [genuine launcher gallery](https://launcher.universalgaming.us/#gallery) separates the published Android Preview 6 interface from earlier Windows Preview 5 and historical captures. [Earlier GUI evidence](docs/ugn-preview5-gui-verification.md) remains scoped to its exact binaries; none of these images verifies current gameplay.

Minecraft: Java Edition ownership is required. Proprietary Minecraft jars, game assets, account files and worlds are not distributed here.

| Platform | Actual availability |
| --- | --- |
| Windows x64 | The new installer and portable package are in validation; the older UGN Worlds Preview 4 archive is separate. |
| Android | [Signed Preview 6 UI-testing APK](https://github.com/Universal-Gaming/UGN-Launcher/releases/tag/ugn-worlds-android-preview-6-20261229) is public. It still requires a privately prepared resource ZIP. Automatic on-device setup, import, physical phones, sign-in and gameplay are unverified. |
| Linux x86_64 | A genuine native build is in progress. No verified Linux download is published yet. |

The exact published Android APK passed installation, native-library loading, launcher UI, rotation and resume checks in a fresh Android API 36 x86_64 emulator with 16 KiB pages. That does not establish an ARM64 device or a game session. Current Android automatic-preparation work is separate from this released APK.

The UGN launcher selects its matching bundled native client and preserves Microsoft authentication and ownership checks. UGN menu identity, cosmic purple/cyan colors, window titles, icons, Windows metadata, credits and diagnostic branding are implemented. Existing technical crate names and resource formats remain compatible. Remote upstream game, launcher and server updates are disabled for this preview.

The pinned game is **Minecraft Java Edition 26.3**, native protocol **777**, with **Java 25** for preparation. A JDK 25 is needed for the original exporters when no precompiled bundle is available. Windows source builds require Rust 1.95+ and Windows x64 MSVC tools.

The current development path uses one UGN application for game-account sign-in, ownership checks, required-file preparation and the bundled native client. New packages omit the separate compatibility launcher. Microsoft authentication still uses Microsoft's normal browser/device-code page; it does not open a second game launcher. Once configured and authorized, UGN prepares matching licensed resources and starts its native client. The optional featured server is `play.universalgaming.us`.

**Minecraft sign-in integration remains unresolved.** The owner received a December 30 Mojang Enforcement batch-approval email that does not name a client ID. A fresh diagnostic completed Microsoft, Xbox Live and XSTS, then both Minecraft login endpoints returned HTTP 403; `authentication/login_with_xbox` reported `InvalidAppRegistration`. No entitlement/profile request was made. The batch email and observed registration failure are separate facts; application-specific approval/activation, authenticated setup and gameplay remain unverified. See the [application status](docs/ugn-microsoft-application.md).

Public launcher and native gameplay require verified entitlement and matching identity. Account-free local-preview/developer switches and missing/fake native sessions refuse. Same-account cached offline play requires a matching private owner record, no known revocation and a recognized temporary outage; it never authorizes new downloads. Optional UGN identity, detected files and source/environment markers are not entitlement. Private nondefault `ugn-dev-harness` builds are test-only, rejected by public packaging and excluded from authenticated public acceptance.

See [the single-application acceptance checklist](docs/ugn-native-flow-testing.md) for the pending authorized-account and clean-Windows checks. Never send passwords, tokens or client secrets to developers.

Build the client, resource preparer, dedicated server, control tool and launcher:

```powershell
cargo build --locked --profile fast -p horizon-game -p horizon-prepare -p horizon-server -p horizon-client-lib --bin horizon-client --bin horizon-prepare --bin horizon-server --bin horizon-ctl
cargo build --locked --release --manifest-path launcher/Cargo.toml
```

The normal player flow is to sign in through UGN, select **Install required files**, then play. After fresh ownership verification, setup can obtain the matching official game inputs and Java runtime automatically, or reuse a compatible local installation. Players do not need to run the official launcher first. The complete package includes resource exporters; source builds may need a JDK. Live first-run acceptance is pending Minecraft Services access. See [installation and troubleshooting](docs/ugn-windows-installer.md).

Developer diagnostics are documented in the [private harness guide](docs/ugn-local-preview.md). Historical mechanics reports apply to their recorded binaries; they do not establish this candidate's authenticated gameplay or release acceptance.

New candidate filenames are `UGN-Rust-Launcher-Setup.exe`, `UGN-Rust-Launcher-Setup-Windows-x64.exe` (identical installer aliases) and `UGN-Rust-Launcher-Portable.zip`. The portable entrypoint is `UGN-Rust-Launcher.exe`; the branded native client is `UGN-Rust-Launcher-Client.exe`. These names do not imply the pending build has passed acceptance.

The complete installer and portable ZIP include the UGN launcher and native client built from matching committed source, resource exporters, verified runtime helpers, graphics support, dependency notices and the signed Microsoft runtime prerequisite. Packages verify every included file against their inventories. Licensed game resources are acquired separately; accounts, credentials and worlds are excluded. Runtime helper pins and corresponding sources are recorded in the package. See the [candidate build guide](docs/ugn-build-candidate.md).

The older Preview 1 workflow remains historical baseline tooling. See [the release acceptance record](docs/ugn-release-acceptance.md) for current test scope, dependency findings and outstanding gates. A successful compile or an uploaded diagnostic artifact does not establish a verified release.

[Release notes and limitations](docs/ugn-preview-release-notes.md) · [UGN website](https://universalgaming.us) · [Architecture](docs/architecture.md) · [Forking and services](docs/forking.md)

[Build a Windows candidate](docs/ugn-build-candidate.md) | [Contributing](CONTRIBUTING.md) | [Report an issue](https://github.com/Universal-Gaming/UGN-Rust-Launcher/issues) | [Installation and support](docs/ugn-windows-installer.md)

[Licensing & full upstream credits](docs/ugn-licensing.md) preserve the project history, named contributors and copyright. [LGPL-3.0-or-later](LICENSE), [historical MIT grants](LICENSES/MIT.txt), [third-party notices](THIRD_PARTY_NOTICES.md) and [GitLab-period credits](docs/gitlab-period-credits.md) remain unchanged and applicable.

Not an official Minecraft product. This independent UGN product is not affiliated with or endorsed by Mojang or Microsoft. Minecraft is a trademark of Mojang Synergies AB; its code and assets belong to Mojang and Microsoft under the [Minecraft EULA](https://www.minecraft.net/en-us/eula).
