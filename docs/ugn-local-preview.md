# UGN Rust Launcher local test mode

Local preview is an explicit single-player diagnostic for the bundled native
client. It needs compatible resources already prepared from a licensed local
installation. It does not authenticate, prove ownership, install missing game
files or provide online access. Ordinary player setup stays in the
[single UGN application](ugn-windows-installer.md).

The production GUI's normal **Play** remains ownership-gated. The optional
**Play local preview** GUI action is a developer/debug-build control, not the
normal release workflow or an automatic fallback for failed sign-in. Earlier
Preview 1 launcher-only ZIP names and process-wide opt-in instructions are
superseded; [historical checks](ugn-local-preview-verification.md) retain their
original version and limits.

## Explicit command-line diagnostic

Keep the complete portable folder together and use a disposable test world:

```powershell
.\UGN-Rust-Launcher.exe --local-preview play --world UGNLocalTest --creative
```

Place `--local-preview` before `play`. `--creative` affects a newly created world.
The command selects the bundled native client only; Java instances and unrelated
builds are not eligible. Missing provenance or prepared resources must stop the
command before game execution or resource download. The complete package keeps
`research-lock.json`, `SOURCE-REVISION.txt`, the client, helpers and notices together.

For automated diagnostics, isolate game/launcher/location/XDG/trash/clipboard/
desktop homes and use fresh saves. If the launcher is deliberately stored outside
the complete package, the existing technical `UGN_WORLDS_ROOT` setting may point
to that package; its legacy name is kept for compatibility. A copied launcher
executable alone is not a complete installation.

## Boundaries

The native single-player test mode refuses external server joins, LAN hosting,
dedicated-server startup and account/session inputs. Do not combine it with
account, join, server or resource-download options. An optional UGN identity does
not opt into local testing or establish Minecraft ownership.

Normal GUI Play clears diagnostic intent and performs its own game-account and
ownership checks. A local test must not leave later normal Play in an account-free
mode. Close the test game before returning to normal authorized play. This is a
core-game restriction, not an operating-system sandbox for native mods, hooks or
wrappers, which run with the player's rights.

These instructions do not establish a successful playthrough or new-build
acceptance. Follow the [current acceptance checklist](ugn-native-flow-testing.md)
and record the exact native/package hashes. Never use historical test results as
proof of the new build's authentication, multiplayer or clean-Windows operation.
