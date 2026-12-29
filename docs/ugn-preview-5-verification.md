# UGN Rust Launcher Preview 5 verification

Recorded December 29, 2026. This report covers the single-application Windows x64
candidate built and packaged from
[`9068477bf97914a7820d14cab21d00f8d577c3e8`](https://github.com/Universal-Gaming/UGN-Rust-Launcher/tree/9068477bf97914a7820d14cab21d00f8d577c3e8).
Its local revision label is **UGN Rust Launcher Preview 5 r1**. Earlier UGN Worlds
Preview 5 R1/R2 packages and reports describe different binaries.

**Engineering checks passed on the development Windows host. This is not clean-PC
or authenticated-gameplay acceptance.** The candidate remains unpublished with
`publication_ready: false`. All twelve real manual gates in the
[release acceptance record](ugn-release-acceptance.md#required-real-acceptance)
remain pending/unverified. No new public installer or portable download URL is
asserted here.

## Immutable source and hashes

The build and packaging source is `9068477bf97914a7820d14cab21d00f8d577c3e8`.
Later documentation-only commits do not change these already assembled artifacts,
their source archive or embedded `candidate.json`/`RELEASE-NOTES.md`. A newer
checkout HEAD must not be substituted as their built source.

| Artifact | SHA-256 |
| --- | --- |
| `UGN-Rust-Launcher-Setup.exe` | `d6e8c5aefc2873ae341662b52c9ef01096234a5bbce37a00c93354df35604988` |
| `UGN-Rust-Launcher-Setup-Windows-x64.exe` | `d6e8c5aefc2873ae341662b52c9ef01096234a5bbce37a00c93354df35604988` |
| `UGN-Rust-Launcher-Portable.zip` | `2a7c17584c05fc8ae165e7b816e2447f014362e58eb3b8dae319d99b447b29c3` |
| `UGN-Rust-Launcher-Source-9068477bf9.zip` | `5ae02a6b582ebd6845eff227e68940bc9c801ade4cfa3495d7a9d54f9ef090e8` |

The setup aliases contain identical bytes. The nine-output set also contains
`candidate.json`, `portable.json`, `windows.json`, `RELEASE-NOTES.md` and
`SHA256SUMS.txt`. All inventoried output checksums matched after QA.

| Rebuilt executable | SHA-256 |
| --- | --- |
| `horizon-launcher.exe` / `UGN-Rust-Launcher.exe` | `dfe748fbf4d052abe30b371b66f248af7841d78e52579a2d021df6d97d5aebcd` |
| `horizon-client.exe` / `UGN-Rust-Launcher-Client.exe` | `c3c8122b94b0cebef24399e38698615c1b772dcf9ffe8f32ab8ce4ccf9263335` |

Both rebuilt entries in candidate provenance identify source `9068477bf9`.
No old donor game or separate provider executable is presented as newly built.

## Software verification and its source binding

The successful [manual Windows checks run](https://github.com/Universal-Gaming/UGN-Rust-Launcher/actions/runs/52490014521)
and [canonical-branch checks run](https://github.com/Universal-Gaming/UGN-Rust-Launcher/actions/runs/52496109430)
both identify source `b8fa20ec34bf6e2055a94187f8089e4acf893716`.
The full launcher suite passed **1,569 tests**, with **36 ignored**; the separate
shared ownership suite passed **8 tests**. Formatting, strict launcher Clippy,
player launcher compilation and executable-import checks passed. Ignored tests
are not counted as passing, and a successful checks run is not a publication gate
or the complete final-source hosted candidate workflow.

The recorded Git object identities below are equal at the tested source and the
packaging source. They bind the Rust inputs without claiming the full suite was
rerun at a different revision. Package-tool changes were verified separately with
**36 focused packaging tests passing**; fresh production launcher/native binaries
were built for the packaged source.

| Rust input | Identical object ID at tested `b8fa20ec34` and packaged `9068477bf9` |
| --- | --- |
| `Cargo.toml` | `bdb10727c626febd2f6fbb6618e378eb0adef69e` |
| `Cargo.lock` | `37c7ea513d09dd584caf2377723383beb875d5ad` |
| `crates` | `165e4b776c4097666e30eb4d4cc04c116249f243` |
| `launcher` | `8b25d406f4334c8519af31865b0e26d2d956bff1` |
| `packaging` | `47ef454d78440ba7bf02ad36fb346703b86c3f11` |
| `.cargo` | `3404a2df9c2b6a059865d6591cbe3ab79cf8ec54` |

## Actual package checks on the development host

| Check | Observed result and limit |
| --- | --- |
| Public native executable | Nine cases passed against the exact `c3c8122b...` native binary: metadata; ordinary, offscreen/control and headless startup without a session; public developer flag; malformed file; stale/unusable file; malformed stdin; and metadata preserving a handoff. Gameplay refusals exited 2; metadata exited 0. No valid bearer, authorized account, game assets or gameplay was supplied. |
| Portable integrity | All **2,212 files** and hashes verified, source/alias provenance matched and PE/import closure passed. Two signed Microsoft CRT DLLs are app-local at the required native root. No compatibility provider, private account data, worlds, game JARs or prepared licensed resources were found. |
| Public capabilities and CLI | Actual staged binaries reported compiled sign-in configuration, owner-required gameplay and disabled development harness. Fresh-home missing-configuration/no-owner negatives refused setup/Play. Portable settings persistence passed. These negatives are not successful owning-account sign-in. |
| Complete portable first start | Both `UGN-Rust-Launcher.exe` and `horizon-launcher.exe` started with no arguments from the full extracted package, fresh homes and no seeded welcome or forced page/root. Ordinary and minimum tested **976x608** windows rendered; Continue persisted the welcome setting. Both owned processes closed normally with exit 0, without forced termination. |
| Quiet installer | All **2,204 installed files** verified. Corrupt-input refusal, modified-install update refusal, unchanged update, uninstall/data preservation, owned legacy shortcut retirement and retargeted-shortcut preservation passed. No preservation failures; isolated registration changes were restored. |
| Actual installer wizard | The ordinary wizard completed **Install -> Done -> Launch**. The installed launcher showed its first welcome; **Continue -> Play -> Accounts** succeeded without a seeded account or onboarding state. No second provider process or game launcher was opened. |

These runs used isolated data and owned-window captures on a private desktop;
they did not switch the person's desktop or send global pointer/keyboard input.
The development host already has software/runtime history, so it cannot establish
the clean Windows installer or portable gates. No actual authorized game-file
acquisition, authenticated native game/world/save test or multiplayer session was
completed. Real cached-owner offline acceptance is also unverified.

The [live candidate gallery](https://launcher.universalgaming.us/#candidate-screenshots)
contains unchanged actual installed welcome, signed-out Play and Accounts
captures. Its [capture provenance](https://launcher.universalgaming.us/screenshots/README.md)
identifies the exact source, launcher and PNG hashes. These images show launcher
startup/navigation, not a connected game account or gameplay. Website publication
does not publish this application; its Preview 4 download metadata remains
historical and unchanged.

## Retained helper and corresponding-source scope

Assembly first verified the pinned historical Preview 4 donor. The new launcher
and client are rebuilt; retained helper binaries and original exporters keep
their own inventory/provenance. In particular, `horizon-prepare.exe` is **not
rebuilt from `9068477bf9`**. Its retained source Launch API is **0.1.1**, while the
current launcher/native in-process preparation source is **0.1.2**.

The exact 436 retained source/provenance inputs are preserved separately under
`retained-helper-sources/`, with original paths/hashes in `SOURCE-PROVENANCE.json`.
They include donor preparer/exporter sources and the research lock; current active
source paths remain from the committed candidate. The recorded
`bc71cb6d40a50dfc771f8c91b190cedaab5922f6` is the donor payload revision, not an
invented build revision for a retained helper. Original licenses, copyrights and
third-party notices remain included. No new matching-helper compilation or legal
certification is inferred from successful packaging.

## Remaining public acceptance

UGN's own Microsoft application is configured and AppID Review was submitted.
Submission is not approval. Minecraft access approval, an actual owning profile,
authorized resource/runtime acquisition and authenticated gameplay remain
unverified; no new application registration is needed. Personal sign-in must be
performed by the user through **Accounts** in the actual launcher when testing
the complete account workflow.

The fresh live check with the exact `dfe748fb...` launcher completed the Microsoft
device-flow interaction and reached Minecraft Services, then ended with **HTTP
403 before a validated owning profile**. No game resources were downloaded and
its private scratch was removed. No specific reason was retained, so this is not
evidence of invalid registration, rejected review or no Java ownership. The flow
has ended; no Microsoft prompt is awaiting completion. Minecraft approval,
ownership/profile and gameplay acceptance remain unverified.

All twelve manual gates remain pending in the
[current acceptance record](ugn-release-acceptance.md#required-real-acceptance),
including clean Windows, real account/session controls, authorized downloads and
recovery, game/world/multiplayer behavior, settings and data preservation in the
real acceptance environment. Local persistence/update/uninstall checks do not
complete those broader gates. The public publication verifier still requires
matching artifact/source/run bindings and a committed, reviewed acceptance record
covering every gate. No such approval or new release is asserted here.
