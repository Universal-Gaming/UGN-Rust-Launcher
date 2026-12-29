# UGN Studios Microsoft/Minecraft application setup — owner only

Rechecked December 29, 2026 UTC in the owner's authenticated Entra session.
UGN's existing public registration `0e6147fc-b8bf-4c73-8c8a-49ca7aa7ddd2`
still has display name **UGN Rust Launcher**, audience **Personal Microsoft
account users**, and **Allow public client flows: On**. Its existing desktop
callback `http://localhost/ugn-worlds/microsoft/callback` is present. The API
permissions view also contains Microsoft Graph / User.Read entries; this was
not an exhaustive inventory of permission rows. These observed audience and
public-client settings match the implemented game device-code flow. No
registration, setting, permission, consent, owner or secret was changed during
this read-only audit.

The Live SDK switch's state and raw manifest flags were not reverified in this
audit. The UGN logo and `https://launcher.universalgaming.us/` homepage were saved
and verified after reload on December 28 (Pacific; December 29 UTC), and were
not rechecked in the December 29 audit. No duplicate registration was created.

**Review submission is not approval.** The user submitted AppID Review and
observed a Mojang thank-you confirmation. The final submitted values were not
re-read; this document does not attest their final contents, EULA acceptance,
legal compliance or a review timetable.

**Minecraft Services access and live owning-account acceptance remain unverified.**
The latest completed auth-only probe of the packaged Preview 5 candidate
(launcher SHA-256
`dfe748fbf4d052abe30b371b66f248af7841d78e52579a2d021df6d97d5aebcd`)
reached Minecraft Services after Microsoft, Xbox Live and XSTS. Minecraft
Services returned HTTP 403 before entitlement/profile checks. No game resources
were downloaded, and the probe's private scratch files were removed. Its
specific refusal reason was not retained; the Entra audit does not establish
that cause. Earlier probes had also stopped at Minecraft HTTP 403 or Microsoft
HTTP 400. These results do not prove that the account lacks the game, that
approval was refused, or that Minecraft ownership, profile, refresh or gameplay
succeeded.

This is publisher setup, performed once for UGN Studios and maintained for its
releases. Ordinary players install UGN Rust Launcher, choose **Sign in with Microsoft**,
complete Microsoft's browser page, and use UGN's game installation controls.
They do not register applications, enter application IDs, or configure environment
variables. Service failures and unmet ownership requirements must remain explicit
until live acceptance succeeds.

## Owner checklist

1. **Maintain the existing UGN registration.** The verified public ID above is
   the project's existing registration, previously named **Minecraft launcher**.
   The user explicitly authorized its reuse and configuration for UGN Rust
   Launcher; creating another application is unnecessary. Use the UGN owner/admin
   account and role required by Microsoft's current
   [registration guide](https://learn.microsoft.com/en-us/entra/identity-platform/quickstart-register-app).
   Preserve truthful UGN publisher/project details and **Personal accounts only**,
   matching this implementation's `consumers` authority. Do not use Horizon's,
   Microsoft's launcher ID, or another launcher's registration.

2. **Configure a public desktop client for the implemented flow.** Under
   Authentication, **Allow public client flows** has been enabled for device-code
   sign-in. Device-code flow does not require a redirect URI. The existing
   **Mobile and desktop applications** callback
   `http://localhost/ugn-worlds/microsoft/callback` remains unchanged for the
   optional profile flow. Microsoft's
   [desktop configuration guide](https://learn.microsoft.com/en-us/entra/identity-platform/scenario-desktop-app-configuration#enable-public-client-flow)
   describes this toggle. Create no client secret or client certificate for the
   shipped launcher: desktop applications cannot safely keep application secrets.
   See [public-client guidance](https://learn.microsoft.com/en-us/entra/identity-platform/msal-client-applications).

3. **Keep the game-flow request contract explicit.**

   | Implemented setting | Value |
   | --- | --- |
   | Authority | `https://login.microsoftonline.com/consumers/oauth2/v2.0` |
   | Initial request | `POST /devicecode`, form-encoded `client_id` and `scope` |
   | Requested scopes | `XboxLive.signin offline_access` |
   | Token polling | `POST /token`, device-code grant |
   | Renewal | `POST /token`, refresh-token grant |

   These are the settings in [account.rs](../launcher/src/account.rs), aligned
   with Microsoft's [device authorization protocol](https://learn.microsoft.com/en-us/entra/identity-platform/v2-oauth2-device-code).
   `offline_access` requests refresh capability; Microsoft's
   [scope documentation](https://learn.microsoft.com/en-us/entra/identity-platform/scopes-oidc#the-offline_access-scope)
   explains that purpose. It does not grant Minecraft ownership. The game flow
   does not request Microsoft Graph or the optional profile's OIDC scopes. Adding
   unrelated permissions is not evidence of Minecraft authorization.

4. **Track the submitted Minecraft Services review.** The user submitted the
   [AppID Review form](https://aka.ms/mce-reviewappid) and observed Mojang's
   thank-you confirmation. Final submitted values were not re-read. Keep the
   service owner's response for this exact UGN application ID; confirmation is
   not approval or a completed entitlement check. Do not infer a deadline,
   acceptance criteria or legal/EULA attestation from this guide, Microsoft/Xbox
   sign-in, another membership or another application's success.

5. **Keep the two flows' purposes separate within the shared UGN registration.**
   The optional profile integration in [ugn-microsoft-auth.md](ugn-microsoft-auth.md)
   uses authorization code + PKCE with the same UGN-owned public ID. Shared
   registration is intentional and owner-authorized; preserve its callback while
   supporting the game's device-code flow. Earlier code-only advice to leave
   public-client fallback disabled is superseded for this shared configuration.
   Profile identity still does not prove Minecraft approval or game ownership.
   Never copy another launcher's registration or account sessions to bypass those
   separate checks.

6. **Keep the verified public ID in the publisher's build configuration.**
   `account::client_id()` reads `HORIZON_MSA_CLIENT_ID` at run time, then falls
   back to `option_env!("HORIZON_MSA_CLIENT_ID")` embedded at compilation. An
   explicitly blank/whitespace run-time value disables sign-in; an absent
   run-time value uses the compiled value. This historical variable name is an
   internal configuration interface, not permission to use Horizon's registration.
   The ID is public configuration; passwords, client secrets, access/refresh
   tokens and device codes are never required in developer chat or release files.

   The repository variable **UGN_MINECRAFT_CLIENT_ID** now contains this verified
   public ID. The [launcher checks](../.github/workflows/ugn-launcher-checks.yml)
   and [candidate workflow](../.github/workflows/ugn-public-release.yml) explicitly
   expose it as `HORIZON_MSA_CLIENT_ID`; controlled local builds use the same
   value. This configures sign-in attempts, not Minecraft approval. A changed
   build configuration requires a rebuilt/repackaged candidate and fresh
   acceptance tied to its bytes. Do not change a prior candidate's acceptance
   record to describe different artifacts.

7. **Complete live acceptance before publication.** With an authorized owning
   account, verify Microsoft consent, Xbox/XSTS, Minecraft login, entitlement and
   matching profile, refresh, logout and account switching. Then verify UGN-only
   resource installation/retry, native launch and authenticated multiplayer.
   A selected non-owner must remain refused even if another account owns the game.
   Follow [native-flow acceptance](ugn-native-flow-testing.md) and the
   [release acceptance gate](ugn-publish-accepted-candidate.md), tied to the new
   source and artifact hashes. Registration alone never marks these tests passed.

Public binaries require verified entitlement and matching Minecraft identity.
A direct native missing/fake session or account-free local-preview/developer
switch must refuse. Same-account cached offline play is allowed only during
recognized temporary transport/service outages with a matching private owner
record and no known revocation; a denial or mismatch refuses, and cached offline
never authorizes downloads. The nondefault `ugn-dev-harness` feature is private
test tooling; public packaging rejects it and its gameplay is not authenticated
public acceptance. Optional profile identity is not game authorization.

The inherited [Microsoft-account design](microsoft-account.md) remains useful
implementation background; its upstream registration name, release assumptions
and approval timing are not UGN setup instructions. Approval and release
acceptance remain pending until supported by actual owner evidence.
