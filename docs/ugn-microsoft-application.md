# UGN Studios Microsoft/Minecraft application setup — owner only

Checked December 28, 2026 (Pacific; December 29 UTC). **No Minecraft-approved UGN
application ID has been supplied.** Direct game sign-in remains unavailable in
the current candidate. An Entra registration, successful Microsoft profile
sign-in, or a passing mock test does not establish Minecraft Services approval.

This is publisher setup, performed once for UGN Studios and maintained for its
releases. Ordinary players install UGN Worlds, choose **Sign in with Microsoft**,
complete Microsoft's browser page, and use UGN's game installation controls.
They do not register applications, enter application IDs, or configure environment
variables. Until publisher setup and live acceptance succeed, retain the clear
unavailable state.

## Owner checklist

1. **Own the game application's registration.** Use a UGN-controlled Entra tenant
   and the owner/developer role required by Microsoft's current
   [registration guide](https://learn.microsoft.com/en-us/entra/identity-platform/quickstart-register-app).
   Give the registration a truthful UGN Worlds name and publisher/project details.
   Select **Personal accounts only**, matching this implementation's `consumers`
   authority. Record its **Application (client) ID**. Do not use Horizon's,
   Microsoft's launcher ID, or another launcher's registration.

2. **Configure a public desktop client for the implemented flow.** Under
   Authentication, enable **Allow public client flows** for device-code sign-in.
   Device-code flow does not require a redirect URI; this game flow does not use
   the optional profile integration's localhost callback. Microsoft's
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

4. **Resolve Minecraft Services authorization with the service owner.** The
   [Minecraft application-review link](https://aka.ms/mce-reviewappid) was checked
   with read-only HEAD/GET requests: it redirected through `forms.office.com` to
   `forms.cloud.microsoft` and returned HTTP 200. Its HTML title was **Microsoft
   Forms**; its questions and submission availability were not readable in this
   check. The owner must inspect the current form and its instructions before
   using it. The [application information link](https://aka.ms/AppRegInfo)
   redirected to a Minecraft Help article, whose substantive content could not
   be verified here. These checks establish link destinations, not eligibility,
   an accepted application, approval criteria, or an approval timetable. Preserve
   the service owner's response for the exact UGN application ID; do not infer
   approval from Microsoft/Xbox sign-in, a different program membership, or an
   unrelated application's success. No form was submitted or support message sent.

5. **Keep optional profile identity separate.** The public profile application
   `0e6147fc-b8bf-4c73-8c8a-49ca7aa7ddd2` in
   [ugn-microsoft-auth.md](ugn-microsoft-auth.md) uses authorization code + PKCE.
   Its existence does not prove Minecraft approval. A separate UGN-owned game
   registration avoids silently changing that profile flow's settings. Never
   substitute its ID, another application's ID, or copied account sessions to
   hide the missing game-application gate.

6. **Configure the approved public ID in the publisher's build.**
   `account::client_id()` reads `HORIZON_MSA_CLIENT_ID` at run time, then falls
   back to `option_env!("HORIZON_MSA_CLIENT_ID")` embedded at compilation. An
   explicitly blank/whitespace run-time value disables sign-in; an absent
   run-time value uses the compiled value. This historical variable name is an
   internal configuration interface, not permission to use Horizon's registration.
   The ID is public configuration; passwords, client secrets, access/refresh
   tokens and device codes are never required in developer chat or release files.

   The current [candidate workflow](../.github/workflows/ugn-public-release.yml)
   does **not** bind a repository application-ID variable into the build process.
   Merely creating a GitHub variable does not configure that workflow. After
   authorization, the owner must review explicit build-environment wiring (or
   provide the ID to a controlled local build), rebuild the static launcher, and
   assemble a new candidate. Do not change a prior candidate's acceptance record
   to describe different bytes.

7. **Complete live acceptance before publication.** With an authorized owning
   account, verify Microsoft consent, Xbox/XSTS, Minecraft login, entitlement and
   matching profile, refresh, logout and account switching. Then verify UGN-only
   resource installation/retry, native launch and authenticated multiplayer.
   A selected non-owner must remain refused even if another account owns the game.
   Follow [native-flow acceptance](ugn-native-flow-testing.md) and the
   [release acceptance gate](ugn-publish-accepted-candidate.md), tied to the new
   source and artifact hashes. Registration alone never marks these tests passed.

The inherited [Microsoft-account design](microsoft-account.md) remains useful
implementation background; its upstream registration name, release assumptions
and approval timing are not UGN setup instructions. Approval and release
acceptance remain pending until supported by actual owner evidence.
