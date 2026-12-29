# Build a UGN Rust Launcher Windows candidate

The canonical UGN runtime branch is `ugn-rust-launcher`, now the repository's default branch. It was advanced to revision `b8fa20ec34` and promoted on December 29, 2026. The older `main` foundation, Android branches and their history remain preserved. This source-branch promotion does not publish or verify an application release.

UGN workflow definitions are available on the canonical default branch. GitHub requires a manually dispatched workflow to exist on the default branch, and `--ref` selects the branch to run. See [GitHub's manual workflow documentation](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/manually-run-a-workflow).

A maintainer with Actions access can request a candidate build from the canonical branch:

```sh
gh workflow run ugn-public-release.yml --repo Universal-Gaming/UGN-Rust-Launcher --ref ugn-rust-launcher
```

The repository variable `UGN_MINECRAFT_CLIENT_ID` is already configured with UGN's public application ID. The workflow supplies it when building the launcher. A public application registration is not a client secret and does not establish Microsoft/Xbox/Minecraft approval or game ownership.

UGN uses its own Windows checks and candidate workflows. Inherited issue/PR bots, scheduled launcher builds and shared PR checks are retained with job guards restricting them to `horizon-rust/horizon`; they are not UGN's release pipeline. Historical upstream ownership rules are commented out in `CODEOWNERS` until UGN configures its own reviewers.

The candidate workflow runs packaging tests, Windows launcher tests and strict lint checks, then builds the launcher and matching native client from the selected commit. It validates the pinned historical donor and assembles checksummed installer, portable and source files. Its repository permission is `contents: read`; it uploads a review artifact named `UGN-Rust-Launcher-Windows-candidate-<commit>` to that Actions run, retained for 30 days. It does not publish a GitHub release, update the website or certify interactive acceptance.

Open the resulting run in the [repository Actions page](https://github.com/Universal-Gaming/UGN-Rust-Launcher/actions/workflows/ugn-public-release.yml). Check its exact source commit and successful checks, download the candidate artifact, and verify `candidate.json`, provenance and `SHA256SUMS.txt` against the extracted files before testing.

A real Minecraft-owning account's sign-in, ownership check, authorized resource preparation and native gameplay still require acceptance testing. Installation, update and uninstall on a clean Windows x64 device also remain required. Hosted compilation and artifacts alone do not authorize publication. Follow the [release acceptance checklist](ugn-release-acceptance.md) before proposing a public release.

The companion [launcher checks workflow](../.github/workflows/ugn-launcher-checks.yml) can also be dispatched against the runtime branch. The [candidate workflow](../.github/workflows/ugn-public-release.yml) is the complete build-and-package path.
