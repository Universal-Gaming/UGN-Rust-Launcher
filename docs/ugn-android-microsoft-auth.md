# UGN Rust Launcher Android Microsoft sign-in

## Current experimental-build status

The Android integration uses the existing UGN-owned app ID and package. The owner
authorized a new experimental signing identity after confirming the old keystore
is unavailable. The new public certificate/callback below is applied consistently
to this source. On 2026-12-29, the Android platform and exact new callback were
saved in the existing UGN-owned Entra registration and verified after a fresh
portal reload; the existing desktop localhost callback was preserved. This is
configuration evidence, not a successful interactive Android sign-in. No Android
browser consent or authentication retry was performed for this build. AppID
Review submission does not establish Minecraft approval; real Android
ownership/profile and multiplayer remain unverified. Never borrow an app ID or
copy desktop credentials.

The Android launcher uses Microsoft's supported MSAL Android SDK 8.7.1 with the
UGN-owned public client ID `0e6147fc-b8bf-4c73-8c8a-49ca7aa7ddd2`. It opens an
external browser, uses the SDK's authorization code/PKCE flow and supports
personal Microsoft accounts through the consumers authority. No client secret is
generated or embedded. The profile action requests the `email` identity scope
alongside MSAL's automatic `openid profile offline_access` scopes and requests
no Microsoft Graph API permissions. The separate online-game action explicitly
requests `XboxLive.signin`; profile sign-in alone does not request that consent
or enable multiplayer.

The SDK owns its encrypted app-local token cache using Android Keystore-backed
encryption. UGN supplies no predefined encryption key or plaintext persistence.
The application checks that Android Keystore is available before initializing
sign-in and disables Android backup. Tokens are not extracted into game launch
arguments, logs, the UI or resource archives. SDK logcat and PII logging are
disabled. The UI reads only the SDK's account/profile information. Sign-out uses
MSAL's account-removal API and reports deletion failures so the player can retry.

## Verified Microsoft Entra configuration

The Android platform registration is separate from the existing desktop callback.
The following configuration was saved and verified for this experimental signing
identity on 2026-12-29. An administrator can use these steps to review it without
creating a duplicate registration:

1. Open Microsoft Entra admin center, **App registrations**, and select the app
   whose application/client ID is `0e6147fc-b8bf-4c73-8c8a-49ca7aa7ddd2`.
2. Confirm **Supported account types** includes personal Microsoft accounts.
   The Android client intentionally uses the consumers authority.
3. Open **Authentication → Add a platform → Android**.
4. Enter package name **`com.ugnstudios.worlds`**.
5. Enter this release signing-certificate SHA-1 hash in Base64:
   **`aOh09IYPP+QVd4U42dxgYvDAAD8=`**.
6. Register the platform and confirm the generated redirect is:
   `msauth://com.ugnstudios.worlds/aOh09IYPP%2BQVd4U42dxgYvDAAD8%3D`.
7. Keep this a public mobile client. Never create a client secret for the APK.
   Retain the existing desktop redirect so Windows sign-in keeps working.

The manifest callback uses the decoded path
`/aOh09IYPP+QVd4U42dxgYvDAAD8=`. MSAL's JSON uses the URL-encoded path as shown
above. Both refer to the same public release certificate. The release certificate
SHA-256 fingerprint is
`7e43d04a9237037bd17e5c35b498124f1ead5387d97693dfe179e46c3a42ba43`.
These public identifiers can be committed; the signing key and its password
remain outside Git and public artifacts. A differently signed development build
needs its own registered Android platform/callback. Preserve the release signing
identity so existing players can install future updates.

## Player behavior and validation

Sign-in initialization, returning to the launcher, cancellation, failed network
requests, expired sessions, secure-storage failures and failed sign-out have
sanitized states. Account restoration performs a normal SDK silent request;
expired credentials require interactive sign-in again. An unavailable Microsoft
session does not grant game access. Public Android builds have no account-free local preview.
The optional UGN Microsoft profile is never passed as a compatible multiplayer
session or taken as proof of game ownership.

## Separate online-game authentication

The online-game action uses the same UGN-owned public client registration. It
does not reuse the Windows Horizon provider's application ID, credentials or
files. After the player's explicit Xbox consent, `AndroidGameIdentity` exchanges
the Microsoft token with Xbox Live and XSTS, checks the returned user hashes
and available XUIDs agree, and requests a Minecraft Services access token.
It then requires a successful Java Edition entitlement response and a valid
Minecraft profile. A profile sign-in, a previously cached claim, an unavailable
service, a canceled request or a rejected application cannot enable online play.
The current preview retains a Minecraft-compatible runtime and server protocol;
the independent UGN Microsoft profile does not replace their ownership checks.

Microsoft's Minecraft Services application approval is separate from the Entra
Android callback registration. A service refusal is shown without treating it
as valid authentication or falling back to another application's credentials.
An administrator must obtain any required approval for UGN's own client ID.
That external approval and successful real-account/server connection are not
established by a passing build or mocked protocol tests.

Only the verified game-service session is saved in the app's no-backup private
directory, encrypted with AES-256-GCM using a non-exportable Android Keystore
key. Restore and launch recheck ownership and the same profile online; expired
sessions use MSAL's normal silent refresh or require interactive consent again.
HTTPS endpoints are fixed, redirects disabled, responses bounded and errors
sanitized. Tokens never enter an Intent, launch URL, command line or log.

The native game receives the verified session through a bounded, memory-only
JNI handoff. A random ticket ID crosses the Activity boundary; its encrypted
payload is deleted before use and expires after 120 seconds. A dedicated,
non-exported launch Activity stages that one-use session before starting the
native runtime. The native entry independently verifies that selected UUID/token through the
current official ownership/profile verifier before loading any mod. A missing,
refused or unverified handoff fails closed. Account-free diagnostic modes require
the nondefault private `ugn-dev-harness` feature and are absent from public APKs.

Every sign-out action first invalidates outstanding game requests, records a
pending-logout marker, serializes deletion behind any in-progress vault write,
and purges the game cache, tickets and game encryption key. It then asks MSAL
to remove the account after any pending SDK operation. The marker is removed
only after confirmed SDK deletion; failures remain visible and retryable.
Account identity and generation checks prevent a late authentication result
from recreating credentials after sign-out.

The exact Preview 6 Android callback above was observed after a fresh Entra
reload on 2026-12-29, together with the existing desktop localhost callback.
Interactive consent and a real personal Microsoft account test still require
separate evidence. Build and offline tests must not mark those actions completed.
The withdrawn Preview 4 APK used a different certificate; its historical callback
and screenshots do not establish live authentication for this new signing identity.

## Surface Duo compile-time stub

The pinned MSAL common 25.1.1 dependency references Microsoft's `display-mask`
0.3.0 SDK stub only in `DualScreenActivity`. Its hinge lookup is gated by the
Surface Duo-specific `com.microsoft.device.display.displaymask` system feature,
and the lookup also catches unsupported runtime failures. The ordinary Android
browser sign-in path does not need that stub bundled in the APK.

The project excludes this stub from the APK runtime dependency set. The current
app compiles without bundling or adding a compile-only copy. Its POM and JAR provide
no license text; UGN does not assign it an invented license or redistribute it.
The actual remaining runtime Maven artifacts and selected Android Cargo closure
have their license/NOTICE texts in `assets/third-party-notices`, with a path-free
coordinate/checksum/source manifest generated by `tools/android/collect_notices.py`.
Surface Duo-specific behavior is not claimed as tested. The MSAL initialization
and browser activity must still be checked on the target ordinary Android device.

Evidence: the [pinned SDK implementation](https://github.com/AzureAD/microsoft-authentication-library-common-for-android/blob/v25.1.1/common/src/main/java/com/microsoft/identity/common/internal/ui/DualScreenActivity.java)
and the [upstream compile-only discussion](https://github.com/AzureAD/microsoft-authentication-library-common-for-android/issues/2899).

References: [MSAL Android configuration](https://learn.microsoft.com/en-us/entra/msal/android/msal-configuration),
[Android redirect encoding](https://learn.microsoft.com/en-us/entra/msal/android/frequently-asked-questions),
[supported MSAL release](https://github.com/AzureAD/microsoft-authentication-library-for-android/releases/tag/v8.7.1),
[SDK cache encryption implementation](https://github.com/AzureAD/microsoft-authentication-library-common-for-android/blob/v25.1.1/common/src/main/java/com/microsoft/identity/common/crypto/AndroidAuthSdkStorageEncryptionManager.java),
[Xbox User Token and XSTS exchange](https://docs.xbox.com/services/xbox-services/fundamentals/s2s-auth-calls/service-authentication/live-website-authentication).
The Xbox exchange reference's confidential website example does not change this
Android client's public PKCE flow: the APK has no client secret.
