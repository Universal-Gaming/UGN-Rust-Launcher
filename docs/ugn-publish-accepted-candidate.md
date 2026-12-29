# Publish an accepted Windows candidate

The **UGN accepted Windows prerelease** workflow is manually dispatched and
defaults to verification only (`publish: false`). It never constructs a passing
manual acceptance record, changes website downloads or publishes a stable release.
No candidate has passed the manual gates merely because this workflow exists.

First build a candidate with the separate **UGN Windows release candidate**
workflow. That exact run must complete successfully in `Universal-Gaming/UGN-Rust-Launcher`.
Download and test its exact installer and portable ZIP on clean Windows without
development tools. Use authorized Microsoft/Minecraft account flows and verify
ownership. Separate UGN profile identity alone is not game ownership.

After actual testing, copy the [pending example](ugn-release-acceptance.example.json)
to `release-acceptance/VERSION.json`, fill in real results, and commit the record
on a branch descending from the candidate source commit. The record is a later
commit: its `source_revision` remains the exact earlier candidate source SHA.
It must bind the candidate run ID and attempt, version, and SHA-256 of **every**
candidate output file, including `SHA256SUMS.txt`. Record actual tester, UTC test
time, Windows environment and useful evidence for every mandatory check.

All checks must say `passed`: clean Windows installer and portable operation,
authorized owning-account sign-in, refresh, logout, account switching, resource
installation, interrupted download recovery, game launch, authenticated
multiplayer, persisted settings and preservation of existing data. Each check
identifies the exact tested installer or portable filename. The clean installer
and portable checks must each cover their respective distribution. Missing,
pending, failed, wrong-source or wrong-hash records block publication.

Evidence must describe performed tests; do not turn assumptions, historical
results for other bytes, unavailable devices or CI mocks into a pass. Keep
passwords, tokens, authorization codes and private account identity out of the
public record. A tester label can be used instead of a person's full name.

Dispatch the publication workflow with the candidate run ID, exact source SHA
and committed record path. Leave `publish` false to validate it without target
repository mutations. Validation checks the official successful run, committed
source version, all artifact bytes/checksums and release metadata, and the
record's exact bindings. It does not independently prove the truth of a human's
test description or replace a wider security review.

To publish after review, an owner must configure the dedicated `UGN_RELEASE_TOKEN`
Actions secret with write access to `Universal-Gaming/UGN-Launcher`, then
explicitly dispatch with `publish: true`. Never send this token in chat or add it
to source. The workflow refuses existing releases/tags and upload overwrites,
creates a **draft prerelease**, uploads exactly the reviewed files, downloads
them again and compares every byte hash, and only then makes the prerelease
public. It does not mark the prerelease as latest.

A failure after creating a tag/draft leaves it for owner inspection and blocks
a retry from silently overwriting it. Investigate the exact created objects
before any deliberate cleanup or new publication. The current website remains
unchanged; update links only after independently checking the public release.

The verifier can also run locally from the committed source checkout with the
candidate files and the run JSON returned by GitHub's Actions run API:

```powershell
python tools/verify_ugn_release_acceptance.py --candidate '<downloaded candidate>' `
  --record release-acceptance/VERSION.json --run-metadata candidate-run.json `
  --source-revision '<40-character candidate SHA>' --out validated-release.json
python -m unittest discover -s tools -p test_verify_ugn_release_acceptance.py -v
```
