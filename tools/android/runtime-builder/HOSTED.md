# Hosted JRE source build (engineering artifacts)

The manual `ugn-android-jre.yml` workflow uses standard `ubuntu-24.04` runners.
It cross-compiles x86_64 and ARM64 sequentially (`max-parallel: 1`). It does not
use a paid, larger or self-hosted runner, create a release, sign an APK, submit
account requests, download game inputs, or manufacture Android smoke evidence.
The owner reviews and dispatches an exact committed branch revision. The existing
registered `ugn-android-login.yml` workflow also accepts `task=jre-source` and
calls this workflow from the same commit. Its ordinary Android app jobs stay
skipped for that explicit runtime-only task; no default-branch change is needed.

The dispatch requires an independently verified official
`ubuntu:24.04@sha256:<registry-manifest-digest>` reference. It refuses tag-only
images. The official registry was inspected on 2026-12-31 with
`docker buildx imagetools inspect docker.io/library/ubuntu:24.04`, without pulling
layers. Its observed OCI index was
`sha256:541f4bc68ba6724c7bbf055e3f8e9fd1be134f690a5521a22e7904249ed82f09`;
the Linux amd64 member was
`sha256:2cdbdced2e493da98397988c0b9d4da21e8d4e4294a9bda51ee17d2df95e246a`.
These identify the observed official image, not a claim that a future tag stays
unchanged. Dispatch supplies the index digest explicitly.
The first Dockerfile creates a minimal Linux build-tool base; the existing
`Dockerfile` adds the original JRE prerequisites. Package repositories can change:
these are bootstrap recipes, not a claim of bit-identical historical tool images.
The helper records the **actual completed image ID**, package inventory and exact
Git recipe blobs. That ID is not the earlier workstation image ID. The builder
image itself is not uploaded or distributed.

Before dispatch, confirm the chosen standard runner can satisfy these measured
requirements. Runner labels alone do not guarantee available capacity:

* At least 28 GiB free on the runner filesystem holding `RUNNER_TEMP`.
* At least 7 GiB `MemAvailable` on that runner.
* Docker with Linux amd64 images and Python 3.12 or newer.
* Enough standard-runner execution time: the entire job stops after 350 minutes.

If the runner cannot satisfy a gate, the job fails. It never deletes runner SDKs,
images, caches or containers to gain space, and never selects a larger runner.
The independent runner-side guard checks at phase boundaries and every 30 seconds
during child phases. The reserve is 5 GiB on the **runner's** output filesystem,
not Docker's internal `df` figure. Failure stops only the producer's recorded
full container ID after verifying its unique label, then reaps its own CLI child.
Logs, partial results and that ID remain in the temporary job directory; failed
work is not uploaded as a completed runtime.

The four input archives come exclusively from the committed
`jre-inputs.lock.json` HTTPS URLs, verified by exact size and checksum. Source,
FCL patch, NDK r28c and the Oracle Linux boot JDK are fetched before compilation.
The boot JDK is build-only. Neither it, its input cache nor its extracted tree is
an upload path. The tool image was completed before those archives were mounted;
`docker commit` is never used.

The existing source producer runs without network in an owned container, with
two CPUs, 6 GiB total memory/no swap and one make job. Its unchanged configure
policy specifies `--with-jobs=1` and `--with-memory-size=4096`; no caller environment
changes its JVM arguments or claims a different per-JVM heap cap. The existing
recipe pins the released OpenJDK source, strict Android patch adaptation, NDK,
boot JDK, all-target 16 KiB flags, source date and tools. No local continuation
state or stale configure receipt is reused.

Only an exit-zero completed producer, matching recipe/image identity and a fresh
full ELF ABI/dependency/16 KiB inspection may produce the source artifact:

* Actual `runtime.tar.xz`, including complete OpenJDK legal files and NDK NOTICE.
* A path-free build receipt and ELF inventory; `distribution_ready: false` and
  `android_smoke_verified: false` remain explicit.
* The complete postpatch relative source index and builder package inventory.
* Complete locked OpenJDK source archive, exact original FCL patch/attribution, actual adapted patch, recipes,
  Dockerfiles, instructions and runtime license files in corresponding-source.
* Exact SHA256 checksums of the artifact files.

The full FCL input archive contains unused Lucida fonts and a prebuilt AWT stub.
Those are not used or uploaded: only its exact checksum-verified Android patch
source is part of corresponding-source. The original complete input remains a
locked reproduction download. No unrelated overlay becomes runtime/source output.

Artifacts expire after 30 days, so preserve reviewed runtime/source copies
alongside any later approved runtime distribution. The tool-image digest and
package versions identify the actual new builder; they do not assert that a
later apt bootstrap will recreate the same image. A source URL alone is not the
corresponding-source offer supplied with these runtime artifacts.

To reproduce, verify checksums, extract the corresponding-source package, rebuild
the documented tool recipe and fetch the four locked inputs. Record the new image
ID and compare the package/tool versions against the receipt. Run the included
`build_jre.py` in a fresh no-network container using the actual completed image ID,
ABI and mounted input/recipe paths. Inspect every actual output. Keep the runtime,
raw build evidence and source correspondence together. This workflow records
reproducible source inputs; it does not promise identical binaries across different
host CPUs or uncaptured tool images.

A completed source build is **not** Android execution. The separate permissionless
offline Java25 fixture must still pass on the same ABI in an installed APK, using
read-only installed code, before the runtime can enter the UGN preparation app.
Owning-account authentication, resource preparation and gameplay remain separate
acceptance requirements. No workflow outcome automatically enables those paths.
