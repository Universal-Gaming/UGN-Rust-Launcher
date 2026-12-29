# UGN Rust Launcher private local harness

Public packages require a verified owning Minecraft account. They refuse
account-free `--local-preview`, the developer-offline environment switch and
direct native gameplay with a missing or fabricated session. A source-revision
file, optional UGN identity or an environment variable is not ownership proof.
Use the [normal UGN setup flow](ugn-online-preview.md) for player installations.

## Private development only

`ugn-dev-harness` is an explicit, nondefault compile-time feature for private
launcher/native testing. Both relevant test binaries must be built with that
feature; a debug build alone does not enable account-free play. Public packaging
runs the actual binaries' metadata commands and rejects harness builds. Do not
ship a private harness as an installer, portable package or accepted release.

Within such a private harness, the explicit diagnostic remains single-player
only and needs matching resources already prepared from a licensed installation.
It neither verifies ownership nor authorizes resource downloads or multiplayer.
For example, from a complete private test layout with the private launcher:

```powershell
.\horizon-launcher.exe --local-preview play --world UGNLocalTest --creative
```

The flag belongs before `play`; `--creative` affects a new world. Keep helper,
resource and source files consistent. Isolate game/launcher/location/XDG/trash/
clipboard/desktop homes, use disposable saves and retain the exact private
binary hashes. The technical `UGN_WORLDS_ROOT` name remains a compatibility
setting, not permission to bypass public ownership checks.

The diagnostic blocks external joins, LAN hosting, dedicated-server startup and
account/session inputs. It is not an operating-system sandbox for native code.
Normal Play must clear test intent and perform its own account checks.

## What counts as public acceptance

Private harness gameplay is a developer test, not authenticated public gameplay
acceptance. Production validation must use the actual public binaries, the
selected verified account and their exact package hashes. Previously verified
same-account cached offline play is a separate public feature: it is allowed
only during recognized temporary transport/service outages, with a matching
private owner record and no known sign-in revocation. A denial, identity mismatch
or missing owner cache must refuse. It cannot authorize new resource downloads.

See the [current acceptance checklist](ugn-native-flow-testing.md). Earlier
[local-preview checks](ugn-local-preview-verification.md) remain historical and
do not verify this public/private boundary or a new release.
