# UGN Studios Microsoft/Minecraft application setup — owner only

Updated December 30, 2026 UTC. The existing UGN public registration is
`0e6147fc-b8bf-4c73-8c8a-49ca7aa7ddd2`, display name **UGN Rust Launcher**.
The latest read-only Entra Overview audit verified the expected application,
client/tenant identity and **Personal Microsoft account users** audience. No
registration, owner, permission, callback or secret was changed by that audit.

**Batch approval and this registration's current behavior are separate facts.**
The owner supplied a December 30 Mojang Enforcement email confirming that a batch
was approved and none in that batch were blocked. The email does not name a
client ID. It does not by itself establish that this exact registration is
approved/activated or explain its observed response. Final review-form values
were not re-read; this guide makes no legal/EULA attestation or timetable claim.

The latest narrow account-only diagnostic completed:

| Phase | Observed result |
| --- | --- |
| Microsoft device authorization and token exchange | HTTP 200 |
| Xbox Live | HTTP 200 |
| XSTS | HTTP 200 |
| Minecraft `launcher/login` | HTTP 403; no allowlisted reason captured |
| Minecraft `authentication/login_with_xbox` | HTTP 403, `InvalidAppRegistration` |
| Entitlements and matching Minecraft profile | Not requested; login did not complete |

Only that allowlisted error classifier and the presence of the service's
application-registration information link were retained. The specific
application/activation cause remains unresolved. No game resources were
downloaded and no owning profile, refresh, account switching or gameplay was
verified. This result does not establish a review rejection or lack of Java
Edition ownership. No user email, address, headers, device code, token or raw
response belongs in this public status record.

The December 30 read-only Authentication-page audit also verified **Allow public
client flows: On**, desktop callback
`http://localhost/ugn-worlds/microsoft/callback`, Android package
`com.ugnstudios.worlds` and its callback
`msauth://com.ugnstudios.worlds/aOh09IYPP%2BQVd4U42dxgYvDAAD8%3D`.
The UGN logo and launcher-site homepage were saved and verified on December 28
Pacific/December 29 UTC. The Live SDK label was visible, but its switch value and
raw manifest flags were not verified. See the [dated authentication record](ugn-auth-status-20261230.md)
for exact binary and diagnostic scope. No duplicate application is needed.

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

4. **Retain the review evidence and resolve this exact registration.** The user
   submitted the [AppID Review form](https://aka.ms/mce-reviewappid), observed the
   thank-you confirmation and later supplied the December 30 batch-approval email.
   Final submitted values were not re-read; the email names no client ID. Keep
   that evidence separate from the fresh `InvalidAppRegistration` result, and
   seek application-specific clarification through the owner's existing support
   path. Do not create a duplicate application or submit another request without
   an identified need. Do not infer a deadline, legal/EULA attestation, owning
   profile or gameplay pass from the batch email or Microsoft/Xbox success.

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

7. **Complete live acceptance before an accepted gameplay release.** With an authorized owning
   account, verify Microsoft consent, Xbox/XSTS, Minecraft login, entitlement and
   matching profile, refresh, logout and account switching. Then verify UGN-only
   resource installation/retry, native launch and authenticated multiplayer.
   A selected non-owner must remain refused even if another account owns the game.
   Follow [native-flow acceptance](ugn-native-flow-testing.md) and the
   [release acceptance gate](ugn-publish-accepted-candidate.md), tied to the new
   source and artifact hashes. Registration alone never marks these tests passed.
   Explicitly scoped interface-testing previews are separate and do not satisfy
   these owning-account or clean-device gates.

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
and approval timing are not UGN setup instructions. Application-specific
approval/activation remains unresolved despite the batch email; accepted-release
owning-account and clean-device checks remain unverified.
