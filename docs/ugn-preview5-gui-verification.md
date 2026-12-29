# Preview 5 candidate Windows GUI verification

Verified December 28, 2026 (Pacific time; evidence timestamps use UTC). This checks the actual revision 2 (R2) production launcher's route rendering. Preview 5 remains an unpublished candidate; this is not clean-Windows, authentication, installation or gameplay acceptance.

## Executable and screenshot provenance

- Executable: Windows x64 `horizon-launcher.exe`, 86,920,704 bytes.
- SHA-256: `fbda722202dc92a65bc3a7448f86ab3f3c892a62fcc9281d23a5189c781eeeb5`.
- Compiled source: `669143871ecf9dd00184b23775fd2fee062d7626`.
- GUI checkout: `a1d4c49150b218662cb255ff17d31b4a8b9d06c4`; the intervening commit changes only documentation. Use the assembled `candidate.json` for the final packaging source anchor, including subsequent documentation-only commits.
- [Retained README screenshot](media/ugn-preview5-launcher.png): unchanged own-window Updates capture, 976 × 608 pixels, SHA-256 `d7b2e281988332893b2b53b00d51450d0b33ad6a1abb1e7653dea27ed68cf5c8`.

The executable's exact approved hash was checked before copying it to the isolated run directory, then checked again after copying. No development build was substituted. The README image was refreshed from the R2 capture; its bytes are identical to the earlier R1 image because this page's rendered content did not change. The screenshot contains no account identifiers, tokens or private filesystem paths.

## Actual route captures

Each route was opened through `HORIZON_LAUNCHER_PAGE` with fresh isolated homes, captured at its initial 1196 × 768 window size, then captured again at the supported minimum 960 × 600 client size (976 × 608 outer window). All 18 own-window `PrintWindow` captures passed the capture helper's verification and were visually inspected.

| Route | Initial window | Minimum client size | Process exit |
| --- | --- | --- | --- |
| Play | PASS | PASS | 0 |
| Installations | PASS | PASS | 0 |
| Servers | PASS | PASS | 0 |
| Accounts | PASS | PASS | 0 |
| Settings | PASS | PASS | 0 |
| Updates | PASS | PASS | 0 |
| News | PASS | PASS | 0 |
| Support | PASS | PASS | 0 |
| About | PASS | PASS | 0 |

All nine distinct views rendered without a crash. The glass navigation retained its visible overflow chevron. Settings used its stacked narrow layout at minimum width; lower settings and longer pages require vertical scrolling. These captures do not establish that all content is visible simultaneously or exercise scrolling. No Shop, Wardrobe or sponsor promotion was visible in the inspected UGN views.

## Isolation and limits

The launcher and capture helper ran on a private Win32 desktop. The test never switched desktops, captured the user's desktop or sent pointer/keyboard input. The user's foreground window remained unchanged before and after each run and at completion. Each launcher closed cleanly with exit code 0.

Fresh ASCII scratch paths isolated game, launcher, online setup, location, XDG, clipboard, trash, desktop and Windows application-data homes. Only scratch onboarding settings were seeded (`welcomed=true`, `ping_off=true`, `ping_notice_seen=true`); no account or provider configuration was supplied. Keychain access, both automatic update paths, audio and telemetry were disabled. The native root pointed to the independently verified public Preview 4 payload.

This was a standalone copied launcher, so its deliberately missing provider setup and disabled isolated sign-in do not validate the complete package's authentication or first-run preparation. No game was launched and no update request was made. Click/back navigation and both-theme viewport bounds have separate headless production-navigation tests; startup route captures are not an end-to-end click test. Required release gates remain in [the acceptance record](ugn-release-acceptance.md).

Private R2 evidence is retained in `.local/release-checks/final-production-gui-20261229T035400Z/report.json`, its 18 PNG captures and per-process logs. The repeat helper is `.local/release-checks/private_desktop_final.py`. These ignored diagnostic files are not part of the public runtime payload.

## Preserved revision 1 evidence

R1's production launcher was 86,905,856 bytes, SHA-256 `1cc964e66a224fc8efbef10052565ec4eb099383027787c11cb9019a60f4aa52`, compiled from `a0a2bd64241e6edb639abe8efda5325a3a4aa503` with documentation-only packaging anchor `009d5121b315319341a62d42e491156547026291`. Its separate 18 passing GUI captures remain in `.local/release-checks/final-production-gui-20261229T033734Z/`. R1 was superseded after a separate installer acceptance failure; those GUI results never established installer acceptance. The table above records the fresh R2 run against the new executable hash.
