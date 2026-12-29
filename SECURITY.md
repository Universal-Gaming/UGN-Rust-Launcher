# Security policy

UGN Worlds is an unsigned development preview. Report UGN launcher vulnerabilities through [GitHub private vulnerability reporting](https://github.com/Universal-Gaming/UGN-Worlds/security/advisories/new). Do not include passwords, access or refresh tokens, account stores, private game resources, personal worlds or signing keys in public issues. If private reporting is unavailable, open an issue requesting a private contact without disclosing the vulnerability.

Include the launcher version, Windows version, affected public file or component and a concise description of the impact. Share sanitized logs only. Upstream Horizon and dependency maintainers retain responsibility for their own projects; coordinate upstream defects through their documented private channels.

Download Windows previews only from [UGN-Launcher's official releases](https://github.com/Universal-Gaming/UGN-Launcher/releases), linked by [the official website](https://launcher.universalgaming.us/). Check file size and SHA-256 against the release metadata. A checksum detects corruption; these previews do not have a UGN publisher signature. Close the game and launcher before updating. The updater opens the complete official installer after the player's action; it does not silently run a downloaded program.

Microsoft profile identity and Minecraft ownership are separate. The unchanged compatibility provider performs its own Microsoft/Xbox/Minecraft authentication and ownership checks. UGN does not copy provider credentials or application registrations. Original UGN identity credentials use Windows Credential Manager; native game sessions use private, short-lived files. No desktop client secret is required.

Dependency advisories and remaining release gates are recorded in [the release acceptance record](docs/ugn-release-acceptance.md). No stable-support or complete security-audit claim is made for a preview.
