# Windows preview dependency and credential-file review — 2026-12-28

This is a scoped dependency and file-permission review, not a comprehensive
security clearance. The audited Windows configuration has no identified active
feature path for the high-severity advisories below. Vulnerable package versions
remain in the lockfiles, and monitoring and maintenance are still required.
No dependency versions were changed by this review.

## Inputs and method

- RustSec database: [revision `488409539a41dad06af92ce9b896740d80d25e19`](https://github.com/RustSec/advisory-db/commit/488409539a41dad06af92ce9b896740d80d25e19),
  dated December 28, 2026, 22:38:23 UTC.
- Root `Cargo.lock`: 832 packages; SHA-256
  `dfa02abdc168db36f85ce6086a5f4f5786cd019f572365a49e67777c626cacb1`.
- `launcher/Cargo.lock`: 976 packages; SHA-256
  `5b0748f560f10aa35ccb434aad702e4bc6940ed63dbdcdaaf5aeb682a92f9d0a`.
- Compiler examined: stable `rustc 1.100.1 (20ddd0171 2026-11-25)`;
  target `x86_64-pc-windows-msvc`.

`cargo-audit` was unavailable on the host. A read-only scan compared each locked
package with every active RustSec advisory for that package, using Rust's
`semver 1.0.28` requirement matcher for the database's patched and unaffected
ranges. Withdrawn advisories were excluded; informational notices were counted
separately. The scan included all target and development dependencies. The
Windows dependency paths and features were then checked with `cargo tree
--locked --offline --target x86_64-pc-windows-msvc` and source manifests.

The root lockfile matched four vulnerability advisories and three maintenance
notices. The launcher lockfile matched four vulnerability entries and seven
maintenance notices. These are version matches, not proof of affected runtime
behavior. The full JSON report and scanner remain in the ignored
`.local/security-audit/` directory of the verification checkout.

## Findings and maintenance

| Package and path | Advisory | Windows assessment and next step |
| --- | --- | --- |
| `wasmtime 50.0.4` → `horizon-mod-wasm` → game/mod host | [RUSTSEC-2026-0691](https://rustsec.org/advisories/RUSTSEC-2026-0691.html), medium 6.0; [RUSTSEC-2026-0692](https://rustsec.org/advisories/RUSTSEC-2026-0692.html), high 7.7; [RUSTSEC-2026-0693](https://rustsec.org/advisories/RUSTSEC-2026-0693.html), unscored | The affected features are async fibers, the Winch compiler and GC, respectively. The current runtime disables default features and enables Cranelift, runtime, std, parallel compilation, Pulley and threads; async, Winch and GC are absent from the actual Windows game feature tree. Schedule the official `50.0.5` patch update and a full native game rebuild/test. Reassess before enabling another engine feature. |
| `curve25519-dalek 4.1.3` → `spake2 0.4.0` → `horizon-friends` → launcher/game | [RUSTSEC-2026-0620](https://rustsec.org/advisories/RUSTSEC-2026-0620.html), unscored | The advisory's affected configuration for `4.1.3` requires a nightly compiler and its AVX-512 backend. This build uses stable Rust; the dependency build script explicitly checks the compiler's `Channel::Nightly`. Preserve the stable build requirement or use the upstream-documented serial-backend workaround. A future compatible SPAKE2 dependency update should move this path to patched `curve25519-dalek >=5.1.0`; do not force a major transitive update without integration testing. The separate OIDC path already uses `ed25519-dalek 3.0.0` and `curve25519-dalek 5.1.0`. |
| `rsa 0.9.10` → `openidconnect 4.1.0` → launcher; also a test dependency | [RUSTSEC-2023-0071](https://rustsec.org/advisories/RUSTSEC-2023-0071.html), medium 5.9 | The advisory concerns private-key operations. Production UGN OIDC verifies Microsoft's signatures using public keys; it does not run an RSA private-key service. The authentication fixtures create test-only signing keys. Track an OIDC release compatible with patched `rsa >=0.10.0`, retaining the existing protocol verification tests. |
| `zbus 5.19.0` and `6.6.0` in the launcher lockfile | [RUSTSEC-2026-0724](https://rustsec.org/advisories/RUSTSEC-2026-0724.html), medium 5.5 | Neither version appears in the active Windows target tree. Before a Linux release, update the corresponding dependency paths to `5.19.1` and `6.9.0` or newer compatible patched versions and test D-Bus/keychain behavior. |

Maintenance notices affect `chrono`, `rustls-pemfile` and `ttf-parser` in the
root graph, and `chrono`, `paste`, `rustybuzz`, `ttf-parser`, `zbus_names`,
`zvariant` and `zvariant_derive` in the launcher graph. These are upstream
maintenance notices, not additional demonstrated vulnerabilities. Track their
replacements through the libraries that select them.

This assessment covers the listed configuration and source, not every existing
binary. Record actual build flags and hashes with a release, recheck advisories
before publication, and rerun the review whenever dependencies, platforms,
compiler channels or Wasmtime features change. It does not inspect proprietary
game assets, Microsoft account configuration or a live online session.

## Windows credential-file change

Commit `97adf91b414932c1e978231123201d668d94fc08` creates new session-token
files and newly written fallback secret/key files with a protected DACL granting
access to the current process user's SID. The descriptor is supplied to
`CreateFileW` before any secret bytes are written; parent-directory grants are
not inherited. The created file's protected descriptor is read back before
returning a writable file. Failure returns an error and removes the empty file.
Filesystems that do not retain the protected descriptor fail before a secret is
written. Unix retains its existing `0600` creation mode.

The Windows test verified the actual file has one current-user allow entry, no
inherited grants, and a protected DACL, and that a second create preserves the
existing file. The isolated test passed (one test, zero failures), and its focused
Clippy run passed with warnings denied. Whole-launcher integration and packaged
runtime checks must be recorded separately.

The launcher is a normal desktop process and does not impersonate another user.
OS administrators and privileged backup tools retain their normal platform
authority. This change does not rewrite permissions on pre-existing fallback
files in a user-selected shared directory. The separate UGN Microsoft identity
cache uses Windows Credential Manager directly and has no persistent plaintext
file fallback; its process-lock file contains no credential.
