# UGN Rust Launcher candidate acceptance

This checklist applies to the provider-free development candidate. Earlier
UGN Worlds Preview 4 and Preview 5 R1/R2 packages used a separate compatibility launcher;
their authentication, setup and GUI evidence does not verify this changed flow.
Use the new build's exact checksums and `candidate.json`; no final new artifact
hash or real-account success is claimed here.

**Pending authorization prerequisite:** UGN's existing public application
registration is saved with device flow enabled. Its Xbox/Minecraft authorization
and real owning-account flow are still being tested. Registration alone is not
Minecraft approval or ownership. An unconfigured or refused game sign-in must
fail clearly; ownership-gated downloads and normal Play remain blocked without
a valid owning game account. Optional UGN identity is not a Minecraft entitlement.
Do not substitute another launcher's registration, credentials or session files.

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
   ordinary Play or account setup must not open another launcher or silently
   enable local test mode. Optional profile-only success must leave game access
   unavailable.

## Authorized game-account acceptance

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
| Local test boundary | Explicit local single-player testing never authorizes downloads or multiplayer. After it ends, normal Play still performs its own account/ownership checks. |
| Persistence | Game/launcher settings persist. Updates/uninstall preserve disposable saves, settings, modified program files and unrelated sentinels. Leave **Also delete the launcher's data** unchecked. |

Record pass, fail or pending with the tested binary/package hashes, Windows and
GPU/driver details, date and brief evidence. Keep unmet application approval,
authorized-account and clean-Windows gates pending. Compilation or previous
provider-assisted gameplay does not establish this release's acceptance.
