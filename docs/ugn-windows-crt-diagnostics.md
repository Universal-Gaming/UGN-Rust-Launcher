# Windows CRT preflight

The manual **UGN Rust Launcher Windows release candidate** workflow has two
operations. `candidate` is the default. `crt-diagnostic` runs on a standard Windows
runner and performs no Rust, launcher or native build, game action, authentication,
release publication or signing. It uploads its diagnostic JSON even when trust
verification rejects a file.

Both operations select the latest installed licensed Visual Studio x64 release
CRT folder. The candidate validates every supported app-local runtime DLL in that
folder **before** installing the Rust toolchain or compiling, then reuses the
selected directory during final assembly. Required vcruntime140.dll and
vcruntime140_1.dll must be present. Final packaging still performs its own complete
import/dependency and signature checks.

The probe is the existing `package_ugn_portable.microsoft_runtime` function. It
still requires x64 code, `Valid` Authenticode status, the existing Microsoft
organization/common-name conditions and the minimum supported CRT version.
An observer records the **same single probe result** before rejection. There is
no retry in another shell, older-runtime fallback, trust-store modification,
revocation exception or acceptance of an unsigned/untrusted file.

The JSON contains the workflow source SHA, runner image identifiers, selected VS
and CRT versions and relative REDIST directory, plus each DLL filename, SHA256,
file version, signature status, public signer subject, status message, shell
version and acceptance result. It contains no account state, environment dump,
credential or private profile path. `all_valid: false` remains a failed job;
diagnostic mode never authorizes a candidate directory.

The earlier CRT 14.52.37025 failure had only a generic signature-rejection error.
Until this real diagnostic runs, its exact trust status and cause are unknown.
Success with a different local CRT version does not establish trust on the
hosted runner. Preserve the diagnostic artifact before deciding any next fix.
