# UGN Rust Launcher

**UGN Studios · Windows x64 · Preview 6 experimental UI testing build**

[Testing downloads](https://launcher.universalgaming.us/#download) · [UGN website](https://universalgaming.us/) · [Release archive](https://github.com/Universal-Gaming/UGN-Launcher/releases) · [Installation and troubleshooting](docs/ugn-windows-installer.md) · [Security](SECURITY.md)

Preview 6 is for UGN branding, launcher-interface and package feedback while Minecraft Services access remains unconfirmed. It is not an accepted gameplay release. Download only files actually offered by the official testing page and attached to official UGN-Launcher releases, and compare their SHA-256 checksums. Earlier UGN Worlds previews remain historical. Players do not need Rust or a development environment.

The [experimental download policy](docs/ugn-experimental-preview.md) keeps UI testing separate from the full [acceptance gates](docs/ugn-publish-accepted-candidate.md). [Preview 5 verification](docs/ugn-preview-5-verification.md) records the previous renamed candidate's exact engineering results; it does not verify changed Preview 6 binaries. Each offered download needs its own source, hashes and observed test scope. No unperformed owning-account or clean-device gate is counted as passed.

<p align="center"><img src="docs/media/ugn-rust-launcher-banner.svg" width="1000" alt="UGN Rust Launcher by UGN Studios, Universal Gaming Network"></p>

The [launcher website](https://launcher.universalgaming.us/#candidate-screenshots) includes genuine, source-pinned Preview 5 launcher captures. Historical [earlier GUI evidence](docs/ugn-preview5-gui-verification.md) is retained for its exact binaries. Neither gallery is a Preview 6 gameplay test.

UGN Studios develops a native Rust Minecraft-compatible client and dedicated server. Minecraft Java Edition ownership is required. No Minecraft files are distributed here.

Windows x64 is the current release target. Android development has a separate branch; no verified Android download is available.

The UGN launcher selects this fork's locally compiled client and preserves Microsoft authentication and ownership checks. UGN menu identity, cosmic purple/cyan colors, window titles, icons, Windows metadata, credits and diagnostic branding are implemented. Existing technical crate names and resource formats remain compatible. Remote upstream game, launcher and server updates are disabled for this preview.

The pinned game is **Minecraft Java Edition 26.3**, native protocol **777**, with **Java 25** for preparation. A JDK 25 is needed for the original exporters when no precompiled bundle is available. Builds require Rust 1.95+ and Windows x64 MSVC tools.

The current development path uses one UGN application for game-account sign-in, ownership checks, required-file preparation and the bundled native client. New packages omit the separate compatibility launcher. Microsoft authentication still uses Microsoft's normal browser/device-code page; it does not open a second game launcher. Once configured and authorized, UGN prepares matching licensed resources and starts its native client. The optional featured server is `play.universalgaming.us`.

**Minecraft Services access review is pending.** UGN's Microsoft application is configured and its AppID Review request has been submitted. The account test reached Microsoft/Xbox/XSTS, then Minecraft returned HTTP 403 before entitlement/profile checks; its exact reason was not captured. Authenticated installation and gameplay remain unverified. See the [application status](docs/ugn-microsoft-application.md).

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

UGN Rust Launcher is an independent UGN Studios fork based on [Horizon](https://github.com/horizon-rust/horizon), founded by Ludovic Marie and built by the Horizon Team and its contributors, including Kacper, Cosmic, levzzz, rdbt, Anthony S and Nikita. Upstream copyright (c) 2026 Ludovic Marie and the Horizon contributors. Original project work is released under the [GNU LGPL, version 3 or later](LICENSE); code merged before the move from MIT remains available under the [MIT license](LICENSES/MIT.txt). Dependencies retain their own licenses in [third-party notices](THIRD_PARTY_NOTICES.md); [GitLab-period credits](docs/gitlab-period-credits.md) are preserved.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft. Minecraft is a trademark of Mojang Synergies AB; its code and assets belong to Mojang and Microsoft under the [Minecraft EULA](https://www.minecraft.net/en-us/eula).
