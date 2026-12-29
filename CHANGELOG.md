# UGN Worlds changelog

## 0.1.0-preview.5 — candidate, unpublished

- Protect new Windows account/session files with current-user permissions before writing secrets.
- Add complete, checksum-verified public portable packaging with signed app-local Microsoft runtime libraries.
- Correct fork-specific test fixtures and add independent current launcher checks without replacing the historical baseline workflow.
- Refresh repository security reporting, issue forms, release acceptance documentation and website help.

Tests, UI completion and fresh-player/clean-Windows acceptance remain gates. Do not treat this entry as a published release announcement.

## 0.1.0-preview.4 — December 15, 2026

The launcher checks official UGN release metadata at startup, offers the complete newer installer, supports deferral/retry and keeps Play available after check failures. [Release and exact artifacts](https://github.com/Universal-Gaming/UGN-Launcher/releases/tag/ugn-worlds-preview-4-20261215).

## 0.1.0-preview.3 — December 15, 2026

Detect compatible game installations automatically or through folder selection; validate and reuse compatible prepared resources and official files while preserving original installations, accounts and worlds. [Release and exact artifacts](https://github.com/Universal-Gaming/UGN-Launcher/releases/tag/ugn-worlds-preview-3-20261215).

## Windows Preview 2 — December 15, 2026

Provide the complete per-user Windows installer, normal authenticated title and Multiplayer entry, optional direct UGN server connection, original resource exporters and unchanged ownership-verifying compatibility provider. Keep the restricted singleplayer local preview separate. [Release and exact artifacts](https://github.com/Universal-Gaming/UGN-Launcher/releases/tag/ugn-worlds-preview-2-20261215).

## Preview 1 — local development baseline

Brand the Horizon native client, launcher and server, isolate UGN data, guard upstream replacement updates, prepare authorized local resources and establish automated creative, survival, LAN and settings smoke tests. See the historical [verification report](docs/ugn-preview-verification.md) for exact tested binary hashes and limitations.
