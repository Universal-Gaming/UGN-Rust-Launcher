# Contributing to UGN Worlds

Read [AGENTS.md](AGENTS.md), the upstream [contribution guide](CONTRIBUTING.md) and [architecture](docs/architecture.md). UGN is a Horizon fork: preserve functioning Rust components, vanilla compatibility, upstream credits and all license notices. New UGN Rust code uses the repository's LGPL-3.0-or-later terms; dependencies retain their own licenses.

Use a topic branch and describe the concrete player problem, final behavior and validation in your pull request. Keep changes focused. Report public bugs with the issue form; report vulnerabilities through [SECURITY.md](SECURITY.md). Do not attach credentials, licensed game data or personal worlds.

The game workspace and `launcher/` are separate Cargo workspaces. Run formatting, strict lint and relevant behavior tests for changed crates; launcher navigation uses its existing headless GPUI tests. Keep automated game runs offscreen with isolated game/launcher/XDG/trash/clipboard/desktop directories. Preserve existing saves and settings, including on failed updates.

Player releases must include the complete explicit public runtime inventory, integrity checks, corresponding source and license notices. Do not substitute unrelated upstream binaries or credentials, disable entitlement checks, redistribute Mojang assets or advertise unverified Android support. Reuse the unchanged approved provider only through its supported public commands and normal account flow.

Follow [the release acceptance record](docs/ugn-release-acceptance.md). Candidate builds and diagnostic CI artifacts remain distinct from verified public releases. A clean-PC installation and authorized account test require a real user or clean test device; never relabel an unperformed check as a pass.
