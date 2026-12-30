# UGN game-account authentication — December 30, 2026

The owner supplied a December 30 Mojang Enforcement email confirming that a
batch of applications met its criteria and was approved for the API allowlist.
That message does not identify an individual application/client ID. UGN keeps
its existing public ID: `0e6147fc-b8bf-4c73-8c8a-49ca7aa7ddd2`.

Two authorized, account-only tests were completed after that report. No game
resources were downloaded, and no account name, UUID, password, device code,
token or raw authentication response is included in this record.

| Official stage | Observed response |
| --- | --- |
| Microsoft device-code request | HTTP 200 |
| Microsoft token exchange after browser consent | HTTP 200 |
| Xbox Live authentication | HTTP 200 |
| XSTS authorization | HTTP 200 |
| Minecraft `launcher/login` | HTTP 403 |
| Minecraft `authentication/login_with_xbox` | HTTP 403; `InvalidAppRegistration`; registration-information link present |
| Java Edition entitlement and selected Minecraft profile | Not reached |

The ordinary compiled launcher's sign-in ended at Minecraft Services HTTP 403.
Its source was `7901fef6bb2b9e86030a857c53cb37c548f7ab6e`, executable SHA-256
`751cfb62928b380f551a9036f79f6b9df08c9e20eac80cf8fd0fb0bc9e049b95`.
The authentication implementation is unchanged in Windows source
`92a4ee068b9befc0fb4dc3482ce37090a40f531f`; that newer build still requires its
own complete package and gameplay checks. A separate narrow official-endpoint
diagnostic recorded the response classifications above without persisting its
tokens. This diagnostic is not a Windows GUI or Android sign-in acceptance test.

The registration was also inspected read-only through the owner's exact Entra
application URL. These observed fields match the UGN configuration:

- Application display name: **UGN Rust Launcher**; exact existing client ID.
- Supported account type: **Personal Microsoft account users**.
- **Allow public client flows: On**.
- Desktop callback: `http://localhost/ugn-worlds/microsoft/callback`.
- Android callback: `msauth://com.ugnstudios.worlds/aOh09IYPP%2BQVd4U42dxgYvDAAD8%3D`.
- Android package marker: `com.ugnstudios.worlds`.

No registration settings, permissions, owners, client secrets or signing keys
were changed. The Live SDK support label was visible; its current toggle state
was not established by the bounded read. The portal URL's `isMSAApp/false`
segment alone is not a supported-account-type verification.

The batch approval message and the live service rejection remain separate
facts. The response does not establish that the account lacks Minecraft, nor
does it identify why the reported approval is not reflected in this request.
Do not substitute another launcher's registration, weaken ownership checks,
duplicate an approval application or invent a waiting period as a fix.

Authenticated first installation, session persistence, game launch and
multiplayer remain unverified. Platform compilation, dependency checks,
installer testing and the standalone Android preparation work can continue
without marking those gameplay gates passed.
