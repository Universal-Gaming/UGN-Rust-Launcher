# UGN Rust Launcher

<p align="center"><img src="docs/media/ugn-rust-launcher-banner.svg" alt="UGN Rust Launcher by UGN Studios, Universal Gaming Network" width="1000"></p>

<p align="center"><strong>Developed by UGN Studios | Universal Gaming Network</strong></p>

A Windows launcher project for UGN's native Rust Minecraft-compatible client. The goal is one UGN application for game-account sign-in, verified file installation, resource preparation, updates and native game launching.

[Universal Gaming Network](https://universalgaming.us/) | [Windows development branch](https://github.com/Universal-Gaming/UGN-Rust-Launcher/tree/codex/public-preview-5-20261228) | [Official release archive](https://github.com/Universal-Gaming/UGN-Launcher/releases) | [Report an issue](https://github.com/Universal-Gaming/UGN-Rust-Launcher/issues)

## Development status

**UGN Rust Launcher is under development. No verified release under this name is published.** The default branch preserves the upstream-derived source foundation. UGN's Windows integration is developed separately; this landing-page update does not merge or replace that runtime code.

| Area | Current status |
| --- | --- |
| Windows x64 | Primary development and acceptance target. |
| Single UGN application | Native account, installation and Play integration is being verified. A second game launcher is not the intended player workflow. |
| Microsoft game sign-in | UGN's public application registration is saved with device flow enabled. Minecraft service approval and real owning-account acceptance remain under test. |
| Game ownership | Minecraft: Java Edition ownership remains required. An optional UGN profile is not a game entitlement. |
| Public testing release | Requires matching source, complete installer/portable files, checksums and completed acceptance checks. |
| Android | Experimental work exists; no verified Android APK is offered here. |

Successful compilation, an earlier UGN Worlds build or upstream gameplay does not establish acceptance of the renamed application. No credentials, proprietary game assets or player worlds belong in a public package.

## Downloads and testing

Verified downloads will be announced in the [official release archive](https://github.com/Universal-Gaming/UGN-Launcher/releases), maintained separately from this source repository. Its earlier UGN Worlds assets are historical builds, not a verified UGN Rust Launcher release. No placeholder download or unverified installer is offered on this page. Development work and its current limitations are described on the [Windows branch](https://github.com/Universal-Gaming/UGN-Rust-Launcher/tree/codex/public-preview-5-20261228).

The intended first-run flow stays in UGN: sign in using Microsoft's normal browser/device-code page, verify the selected Minecraft account's ownership, install/prepare authorized resources, then launch the native client. The existing UGN public app has been renamed for UGN Rust Launcher and configured for public device flow. This does not establish Xbox/Minecraft approval, game ownership or a successful end-to-end game session; those checks remain pending. Never send passwords, access tokens, client secrets or account files in an issue.

Maintainers can use the [Windows candidate build guide](docs/ugn-build-candidate.md) to run the hosted workflow against the development branch and obtain review artifacts. This build path does not publish a release or replace account and clean Windows acceptance testing.

## Source and contributing

The existing source uses inherited technical crate and directory names. [Architecture](docs/architecture.md), [native build documentation](docs/native-client.md), [developer documentation](docs/README.md) and [contribution guidelines](CONTRIBUTING.md) describe that foundation; their upstream feature descriptions are not a verification claim for this fork.

UGN's launcher identity and workflow are developed by UGN Studios. The project is based on Horizon, whose authorship and license grants remain preserved. See [attribution and licenses](docs/ugn-rust-launcher-credits.md), [LICENSE](LICENSE), [earlier MIT grants](LICENSES/MIT.txt) and [third-party notices](THIRD_PARTY_NOTICES.md).

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft. Minecraft belongs to its respective owners.
