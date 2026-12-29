# UGN Rust Launcher — Preview 6 UI testing build

This experimental Windows x64 build is for reviewing UGN branding, launcher UI,
installation and packaging. It is not an accepted gameplay release. Minecraft
sign-in is currently blocked: the latest completed test reached Minecraft
Services after Microsoft/Xbox/XSTS and returned HTTP 403 before ownership checks.
UGN's Minecraft Services application review was submitted; approval has not been
confirmed. The exact reason for the HTTP 403 remains unknown.

## Changes

- UGN Rust Launcher branding on the launcher and bundled native client, including
  remaining data-folder, storage and renderer-message labels and Chinese text.
- One UGN application for the intended Microsoft sign-in, required-file setup
  and native game startup flow. There is no separate compatibility launcher.
- Windows distributions include the native runtime, UGN artwork and required
  licenses. Setup bundles the signed Microsoft runtime prerequisite, which can
  request administrator approval; portable packages include signed app-local
  runtime DLLs.
- Installer inventory files use canonical Windows paths for atomic writes,
  including installation folders whose full receipt path exceeds MAX_PATH.
- Windows shortcuts support long executable targets through Shell item IDs.
  Saved icon and working-directory fields are checked for truncation and fall
  back to the target's defaults when Windows cannot retain the full value.
- Product release notes are packaged separately from historical acceptance
  reports, so an earlier candidate's status is not presented as this build's test
  result.

## Testing limits

Use the published release's exact source revision, SHA256SUMS.txt and verification
record to identify the tested bytes. Build success and launcher UI checks do not
verify game-service authorization, ownership, licensed-file installation,
gameplay or multiplayer. Clean Windows acceptance and the full live owning-account
checks remain pending. Do not use earlier Preview 5 results as a pass for changed
Preview 6 binaries.

The launcher and native client retain ownership enforcement. The public build
refuses account-free/developer game sessions. No passwords, tokens, accounts,
worlds, Minecraft JARs or prepared licensed game assets are included. Existing
user files must be preserved during updates and uninstall.

The Windows binaries are unsigned. SHA-256 detects changed bytes; it does not
establish publisher identity. This experimental download is not offered as a
stable release or through the accepted-release automatic update feed.

## Install

Run UGN-Rust-Launcher-Setup.exe for the per-user installation, or extract the
entire portable ZIP before opening UGN-Rust-Launcher.exe. Ordinary players do not
need Rust or build tools. Review the current limitations before attempting sign-in.

Source: https://github.com/Universal-Gaming/UGN-Rust-Launcher

Website: https://launcher.universalgaming.us/

Upstream Horizon and third-party authorship, LGPL/MIT terms and notices are
preserved in the distribution. UGN branding does not imply Mojang or Microsoft
affiliation. The Android port is a separate build; this Windows package does not
establish Android support or verify an APK.
