# UGN Rust Launcher candidate acceptance

This checklist applies to the provider-free development candidate. Earlier
UGN Worlds Preview 4 and Preview 5 R1/R2 packages used a separate compatibility launcher;
their authentication, setup and GUI evidence does not verify this changed flow.
Use the new build's exact checksums and `candidate.json`; no final new artifact
hash or real-account success is claimed here.

**Authorization remains unverified:** UGN's public registration/device flow,
logo and homepage are configured. The user submitted AppID Review and observed
Mojang's thank-you confirmation; final submitted values were not re-read.
Submission is not approval. A first auth-only probe passed Microsoft/Xbox/XSTS,
then stopped at Minecraft HTTP 403 before entitlement/profile checks; its exact
reason was not captured. A fresh diagnostic stopped at Microsoft HTTP 400 before
Xbox. No ownership or public gameplay pass follows from either result.

Public binaries must require verified entitlement and matching identity. They
refuse account-free local-preview/developer switches and direct native gameplay
with missing or fake sessions. Same-account cached offline play requires a
matching private owner record, no known revocation and a recognized temporary
transport/service outage. It never authorizes resource downloads. Optional UGN
identity grants no game entitlement. Private nondefault `ugn-dev-harness` builds
are rejected by public packaging and cannot supply public acceptance evidence.

## Package and default startup

1. Verify the installer/portable SHA-256 and matching source revision. Inspect the
   complete public inventory: no `compatibility-provider/` executable or second
   Horizon application may be shipped. Retain required Horizon and native-helper
   copyrights and license texts.
2. On a clean Windows x64 PC/VM without Rust or Visual Studio, install normally.
   Allow the signed Microsoft VC prerequisite if needed. For portable testing,
   restore a separate clean snapshot, extract the whole ZIP and open
   `UGN-Rust-Launcher.exe`; do not let the installer test mask missing DLLs.
3. Exercise the actual no-argument first start with fresh settings. Complete the
   welcome and visit Play, Installations, Servers, Accounts, Settings, Updates,
   News, Support and About. Forced-page or preseeded-onboarding captures alone do
   not prove first-run behavior. Check ordinary and minimum window sizes.
4. When game authorization is unavailable or refused, test its explicit error state. Clicking
   ordinary Play or account setup must not open another launcher. Public local-
   preview/developer switches and direct native no/fake-session gameplay must
   refuse; optional profile-only success must leave game access unavailable.

## Authorized game-account acceptance

The normal first resource preparation finishes before the launcher captures the
verified account handoff. The selected UUID/token and eligible split-account
handoffs then remain in memory through profile/jar preparation and GUI consent.
On Windows, pre-launch hooks also finish before fresh private session files are
issued immediately before the owned spawn. The launcher does not reselect an
account at that point. Cancellation, failure or a dropped launch removes that
launch's issued files; successful spawn retains the existing unread-file cleanup.

The native client's 120-second file-age limit is unchanged. This does not renew
expired tokens or allow an arbitrary delay after spawn: external wrappers, or
Unix post-spawn shell hooks that postpone native execution beyond that limit,
still fail closed. The new handoff timing regressions await the final root-run
test suite; they do not establish authorized gameplay acceptance.

Use an authorized owning account and complete Microsoft's browser/device-code
flow yourself. Keep passwords, tokens and account files private. Test:

| Check | Required result |
| --- | --- |
| Game sign-in | UGN displays the correct selected Minecraft profile after ownership verification. No second game launcher opens. |
| Cancellation/errors | Cancel, timeout, network error and browser return remain recoverable without false success. |
| Session/account controls | Refresh, restart, switch between authorized accounts and sign out preserve the correct game profile and ownership boundary. A non-owning account cannot play. |
| Required files | UGN obtains permitted missing files from authorized sources, verifies hashes, manages Java and prepares the native resources with progress and understandable errors. |
| Recovery | Interrupt a real resource download, restore connectivity and retry. Corrupt/incomplete data must not become ready. |
| Native Play | The packaged UGN client reaches its normal title; create a disposable world, play, save and reopen it. |
| Multiplayer | Join a compatible server with the authenticated owning session. A status ping is insufficient. The optional UGN server is `play.universalgaming.us`. |
| Public/private boundary | Public account-free switches and missing/fake native sessions refuse. Private harness gameplay is excluded from public acceptance. A matching previously verified owner can play offline only during a recognized temporary outage; revoked, denied, mismatched or missing cache refuses, and cached offline never authorizes downloads. |
| Persistence | Game/launcher settings persist. Updates/uninstall preserve disposable saves, settings, modified program files and unrelated sentinels. Leave **Also delete the launcher's data** unchecked. |

Record pass, fail or pending with the tested binary/package hashes, Windows and
GPU/driver details, date and brief evidence. Keep unmet application approval,
authorized-account and clean-Windows gates pending. Compilation or previous
provider-assisted gameplay does not establish this release's acceptance.
