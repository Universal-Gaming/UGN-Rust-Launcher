# Experimental UI testing downloads

On December 29, 2026, the owner requested Windows and Android test downloads while
Minecraft Services approval remains unconfirmed. This is a separate, explicitly
limited UI testing distribution. It does not turn an incomplete application into
an accepted gameplay release or replace the existing
[accepted-release gate](ugn-publish-accepted-candidate.md).

Before attaching a Windows UI testing package, build and inspect its exact
committed source, run relevant regression checks, verify native ownership
refusals and complete installer/portable UI startup checks on the available
development host. Recheck the full package inventory, redistributable dependencies,
license/source contents and SHA-256 values. Record what actually ran and the
remaining environment limits. Do not convert unperformed clean-device or real
owning-account checks into passes.

Android requires a genuine native Android build and observed installation,
startup and appropriate UI/lifecycle checks. An APK archive inspection alone,
a web wrapper or a Windows executable inside an APK does not establish a working
Android port. Identify the signing certificate, ABI, minimum API and exact source;
keep private signing material out of source, logs and release files. If Android
runtime checks cannot be completed, show its status without a download button.

The current Android port uses a user-supplied private prepared-resource ZIP import;
it does not automatically provision mobile game resources. Do not bundle that ZIP
or imply that Windows automatic setup applies to Android. A working APK must state
this requirement before download, and its UI/startup checks do not establish
supported Android gameplay or successful game-service authorization.

Any experimental public download must:

- State before download that Minecraft Services sign-in returned HTTP 403,
  approval is unconfirmed, and full game acceptance remains incomplete. The
  HTTP response alone does not establish its specific cause.
- Be a GitHub **prerelease**, excluded from latest/stable and the accepted-release
  automatic update feed. Preserve historical releases and their metadata.
- Include exact source, corresponding source archive, checksums, honest test
  evidence and known limits. Preserve upstream and dependency licensing.
- Retain `publication_ready: false` in candidate metadata and all pending manual
  acceptance checks. Do not invoke the accepted-release publisher with invented
  evidence or weaken its verifier.
- Verify uploaded files by downloading and hashing them again before placing
  executable/APK links on the website. Link only files that actually exist.

The existing requirement for a successful official candidate run and all twelve
real manual gates still governs an **accepted** release. This UI testing channel
does not claim that those gates have passed. The website must distinguish the
experimental build, the older UGN Worlds archive and the current Android status.
