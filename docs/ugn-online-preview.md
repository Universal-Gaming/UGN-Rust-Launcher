# UGN Rust Launcher online play

The current development candidate uses one UGN application for Minecraft account
sign-in, ownership checks, required-file setup and native game launching. It does
not install or open a second Horizon launcher. Earlier provider-based instructions
are superseded; their results remain in the [historical verification report](ugn-online-preview-verification.md).

UGN's public Microsoft registration and device flow are configured. The user
submitted AppID Review and observed a Mojang thank-you confirmation; final
submitted values were not re-read. This is not approval. The first live auth-only
probe passed Microsoft, Xbox Live and XSTS, then Minecraft Services returned
HTTP 403 before entitlement/profile checks. Its exact reason was not captured.
A later diagnostic stopped at Microsoft HTTP 400 before Xbox. Real owning-account
setup, ownership, profile and gameplay remain unverified. See the
[owner status](ugn-microsoft-application.md).

Public launcher and native gameplay require verified entitlement and matching
account identity. A missing/fake session, `--local-preview` or developer-offline
environment switch cannot authorize a public game. Same-account cached offline
play is restricted to recognized temporary transport/service outages and a
matching private owner record with no known revocation; denial or identity
mismatch refuses. Cached offline ownership cannot authorize new downloads.

## Normal setup and Play

1. Install the complete package or extract the entire portable folder. Open
   `UGN-Rust-Launcher.exe` or the installed **UGN Rust Launcher** shortcut and
   complete its appearance welcome.
2. Open **Accounts** and use **Sign in with Microsoft** under **Sign in to play UGN
   Rust Launcher**. Complete Microsoft's normal browser/device-code flow yourself.
   This is the game account, separate from **UGN identity (optional)**.
3. UGN must verify the selected account's Minecraft: Java Edition ownership and
   profile. A failed, canceled or refused sign-in must leave game access blocked.
   Refresh, switch and sign out through the Minecraft account controls in UGN.
4. On **Play**, choose **Install required files**, or **Verify and repair files**
   for an existing installation. UGN obtains authorized missing files, verifies
   checksums, manages Java and prepares the bundled native resources. The status
   and progress remain in UGN. Existing source installations remain unchanged.
5. Choose **Play** after the owning account and required files are ready. UGN
   starts its bundled native client with the selected authenticated game session.
6. In the native client's **Multiplayer**, add or select a compatible server. The
   optional UGN address is `play.universalgaming.us`. A status ping is not proof
   of authenticated multiplayer gameplay.

No account file, access token or refresh token should be copied from another
launcher. No other application's client registration is substituted. The launcher
passes a private game session through its existing protected handoff; credentials
must not appear in command lines, public logs or issue reports. No server-side
forwarding, whitelist or authentication requirement is weakened.

The separate [private development harness](ugn-local-preview.md) requires the
nondefault compile-time `ugn-dev-harness` feature. Public packaging rejects it.
Its account-free diagnostic gameplay does not count as authenticated public
acceptance, and it never authorizes normal Play, downloads or multiplayer.

Use [the installer guide](ugn-windows-installer.md) and
[current acceptance checklist](ugn-native-flow-testing.md) for exact package,
clean-Windows, recovery and data-preservation requirements. The old provider
profile and its configuration are not part of this normal flow. Preserve Horizon
and third-party license notices and credits in the complete distribution.
