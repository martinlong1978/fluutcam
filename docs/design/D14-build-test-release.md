# D14 — Build, Test and Release

Implements: [S 01 §1.8, §1.8.1], [S 06 §6.1–6.3], OQ-10 (Windows, macOS, Linux).

## 1. Repository layout

```
(repository root)
├─ Cargo.toml                 workspace; shared lints, profiles, dependency versions
├─ rust-toolchain.toml        pinned stable toolchain
├─ deny.toml                  cargo-deny: licences (S 06 §6.1), advisories, bans, sources
├─ crates/                    one folder per crate (D01 §1)
├─ xtask/                     dev tasks: check-layers, golden update, release packaging
├─ defs/                      built-in posts, machines, tools, templates (embedded at build)
├─ testdata/                  small fixtures in git; large STEP corpus via Git LFS
├─ fuzz/                      cargo-fuzz targets
├─ docs/                      spec, design, plans; user and API docs (generated parts from D12 §5)
├─ assets/                    brand: logos and app icons as SVG masters (assets/README.md)
└─ packaging/                 WiX, AppImage and Flatpak packaging (§5.2)
```

Every source file carries `SPDX-License-Identifier: MIT OR Apache-2.0`.

## 2. Build configuration

- Workspace lints: `unsafe_code = "forbid"` (exceptions per crate with a comment, S 01 §1.8.1),
  `clippy::all` and selected pedantic lints as warnings, CI with `-D warnings`.
- Profiles: `release` with `lto = "thin"`, `codegen-units = 1`, `panic = "unwind"` (crash
  reporter needs unwinding to capture state); `bench` inherits release with debug info.
- Windows: `-C control-flow-guard` [S 06 §6.3]. All platforms: PIE/ASLR, NX defaults.
  The release flags (CFG, path remapping) come from one place, `cargo xtask rustflags`; the
  release workflow and `cargo xtask repro-check` both use it. Ordinary development builds do
  not set them.
- Determinism: no `-C target-cpu=native` in release builds (CH-01).

## 3. CI pipeline (GitHub Actions)

| Job | Platforms | Runs |
|---|---|---|
| lint | Linux | `cargo fmt --check`, `clippy -D warnings`, `xtask check-layers`, `cargo deny check` |
| docs | Linux | `cargo doc --workspace --no-deps` (warnings do not fail it yet) |
| repro | Linux | `xtask repro-check`: two clean release builds of `fluut`, equal hashes (§5.4); on main and on request |
| test | Windows, macOS (arm64), Linux | `cargo nextest run` (unit, property, integration), golden posts, D08 endpoint/stepover/invariance tests; the macOS job runs only when CI is started by hand (§5) |
| determinism | all three | calculate reference projects with 1 and N threads; result hashes must be identical across all platforms (CH-01, required) |
| bench | Linux (dedicated runner) | `criterion` targets of D02 §8, D07 §8, D11 §7; fail on > 10 % regression |
| fuzz | Linux, nightly toolchain | each fuzz target 10 min nightly; corpus cached |
| audit | Linux, daily | `cargo audit` (`.github/workflows/audit.yml`; the ignore list in `.cargo/audit.toml` mirrors `deny.toml`) |
| ui | Linux (headless GPU via lavapipe) | view-model tests, screenshot tests (D13 §10) |

**No files are tested twice** (#233). CI runs on pushes to branches, not on tags. A push
whose files have a green run already, as the same commit on another branch or as the branch
that a merge took over unchanged, skips the test jobs (job `tested`). A new push to a branch
ends the older run of that branch; on `main` every commit keeps its own. Pull requests and
runs on request always test. A green run on request counts like that of a push: the commit of the
nightly on `main` has no other. The release workflow has no tests: tag only a commit whose CI
run is green.

Pull requests run lint + test + determinism; nightly runs everything. Tests run with
`cargo test`, not `nextest`. The determinism, bench, fuzz and ui jobs are not set up yet.
`rust-version` is the oldest Rust that builds the workspace, not the pinned toolchain: the
Flathub source build uses the `rust-stable` SDK extension of its runtime, which can be a
release behind (26.08 ships 1.98 while the pin is 1.99.1). The `msrv` job checks the
workspace with that version; raise both together, and only when the extension has caught up.

## 4. Test data

| Set | Content | Storage |
|---|---|---|
| Geometry | STEP corpus (CAx-IF, CAD exports), STL, DXF, SVG, images | Git LFS; reference fixtures per CH-07 |
| Reference projects | prismatic block, pocketed plate, mould cavity, relief, rotary shaft, rotary-then-indexed (spec example) | git |
| Post reference suite | synthetic results (D10 §8) | generated in code |
| Golden outputs | G-code per built-in post × suite; toolpath geometry summaries | git; updated only via `xtask golden --accept` with review |

## 5. Release

### 5.1 Versioning

Semantic versioning for the application. Format versions (`fluut.project/1` etc.) and the
scripting API version follow [S 02 §2.0] and [S 09 §9.6] independently.

There is one version for the whole workspace: `[workspace.package] version` in the root
`Cargo.toml`, which every crate inherits. `fluut --version` prints it with the short git commit
(`fluut 0.1.0 (d4af3c037012)`), and so does the About dialog. `fluut_core::build_info` holds both;
its build script reads the commit from git, or from `FLUUT_GIT_COMMIT` when building from a
source archive. A release is a tag `vX.Y.Z`; the release workflow stops if the tag and the
workspace version differ.

`main` carries the version of the next beta. The nightly tags it and, after the release, raises it
in a commit of its own (`cargo xtask next-version` does the raising: `Cargo.toml`, the lock files,
the golden files and the metainfo; [D17](D17-telemetry-and-channels.md) §3.7).

### 5.2 Packaging and signing [S 06 §6.2]

| Platform | Artefact | Tooling |
|---|---|---|
| Windows | MSI + portable zip | WiX v5 (`wix` .NET tool, hand-written source); Authenticode signing through SignPath |
| macOS | universal DMG | `lipo`; ad-hoc `codesign` |
| Linux | tarball, AppImage, Flatpak | `appimagetool` (pinned by version and SHA-256); `flatpak-builder` in the `flathub-infra/flatpak-github-actions` container (freedesktop 26.08), a second, from-source manifest for Flathub. AppImages are not GPG-signed; the minisign, checksum and attestation steps cover them |

Built so far (`.github/workflows/release.yml`, `cargo xtask package`):

| Platform | Artefact | Notes |
|---|---|---|
| Windows x86-64 | `fluutcam-<v>-windows-x86_64.zip` | `fluutcam.exe`, `fluut.exe`, icon, licences. Executables signed through SignPath when its settings exist |
| Windows x86-64 | `fluutcam-<v>-windows-x86_64.msi` | Per-user installer built by `packaging/wix/build-msi.ps1` from the signed executables; Start menu shortcut, licences, optional `PATH` entry (`ADDTOPATH=1`). Stable UpgradeCode, so a newer MSI replaces an older one. Signed itself by a second SignPath request. Uninstall leaves `%LOCALAPPDATA%\FluutCAM` alone |
| Linux x86-64 | `fluutcam-<v>-linux-x86_64.tar.gz` | `bin/`, `.desktop` file, hicolor icons, licences, built on Ubuntu 22.04 (glibc 2.35) |
| Linux x86-64 | `fluutcam-<v>-linux-x86_64.AppImage` | Made from the tarball by `packaging/appimage/build-appimage.sh` with appimagetool 1.9.1 and type2 runtime 20251108 (pinned; `fetch-tools.sh` checks their SHA-256). No zsync update information |
| Linux x86-64 | `fluutcam-<v>-linux-x86_64.flatpak` | Single-file bundle (`flatpak build-bundle`) of app `io.github.martinlong1978.FluutCAM`, made from the tarball's prebuilt binaries by `packaging/flatpak/` on the freedesktop 26.08 runtime. Permissions: Wayland, X11 fallback, DRI; no network, no filesystem (file dialogs go through the portal). Not signed by us (no Flatpak GPG key); minisign, checksums and attestation cover the file. Not in `releases.json` (kind `flatpak` unknown to `cargo xtask manifest`; Flatpak updates itself). Flathub needs a build from source with vendored crates: a second manifest, `io.github.martinlong1978.FluutCAM.flathub.yml` (rust-stable SDK extension, `git` source pinned to a release tag and commit, `cargo-sources.json` made from `Cargo.lock` by `update-cargo-sources.sh`; same permissions), dry-run in CI and submitted to Flathub by the maintainer (`packaging/flatpak/FLATHUB.md`). The bundle above is not built from it |
| macOS | `fluutcam-<v>-macos-universal.dmg`, `…-macos-universal-cli.tar.gz` | `lipo` of the arm64 and x86-64 builds in `FluutCAM.app`; ad-hoc signing (no Developer ID, by decision) |

The MSI, the AppImage and the Flatpak bundle are not byte-reproducible (MSI time stamps and identifiers; squashfs and the runtime are not compared). The archives are written by `cargo xtask package` (sorted entries, fixed time stamp, no
owners), so they are reproducible and need no platform tools. Every signing and
verification step is skipped when its secrets are missing, so unsigned builds still work. The
workflow makes a draft release. For a tag that a person pushed, a person publishes it. The
nightly beta ([D17](D17-telemetry-and-channels.md) §3.7) starts the workflow with `publish`,
which checks the draft and publishes it. The text of the draft is
`docs/releases/<version>.md`, or else `docs/releases/next.md` without its markers
(`cargo xtask release-notes`), then "Code signing policy" with the privacy and install
links, then GitHub's generated list of merged pull requests and link to all changes.
A tag with neither file fails in the first job.

**macOS does not hold a release back** (GitHub can be short of macOS runners). It is built by
`macos.yml`, which `release.yml` calls for a tag a person pushed. A nightly starts it as a run
of its own and waits at most an hour; it starts the run again when GitHub cancelled it for want
of a runner. One job builds both processors, joins them and makes the package, so one runner is
enough (#282). The `release` job runs when `check` and the
Windows and Linux package jobs all succeeded, whatever became of macOS. Without a
macOS package in `dist`, the SBOM, checksums and manifests are made from the other files, and
the notes say "This release has no macOS package." The update check on macOS does not offer
such a release. The repository variable `SKIP_MACOS` set to `true` (Settings, Secrets and
variables, Actions, Variables) skips macOS in `release.yml` and the macOS test job
of `ci.yml` at once. With any other value, or none, a tag builds the macOS packages. The
macOS tests do not run on a push or a pull request in either case: only when CI is started by
hand (Actions, CI, Run workflow), for example before a release.

App and installer icons (ICO, ICNS, PNG at the sizes each platform needs) are generated from the
SVG masters in `assets/` during packaging; generated rasters are not committed.
`cargo xtask icons <out-dir>` renders `fluut-D-icon-stock.svg` with `resvg` and writes
`windows/fluutcam.ico` (16–256 px), `macos/fluutcam.icns` (16–1024 px) and
`linux/hicolor/<N>x<N>/apps/fluutcam.png` (16–512 px). The window icon and the About logos are
rendered from the same SVGs by `fluut-app`'s build script. The `.exe` file icon is not set
yet.

**Windows version resource.** The build scripts of `fluut-cli` and `fluut-app` give both
executables a version resource through `winresource` (Windows hosts only): product name
`FluutCAM`, product and file version the workspace version, a file description and the
original file name. SignPath checks the product name and version before it signs, and the
release workflow checks them on the built files first.

**Signing** (decided 2026-11-01; public policy in [`docs/CODE_SIGNING.md`](../CODE_SIGNING.md)):

| What | How | Cost |
|---|---|---|
| Windows `.exe` | Authenticode through the SignPath Foundation open-source programme. `release.yml` uploads the unsigned executables as a GitHub artifact, submits it with `signpath/github-action-submit-signing-request@v3`, waits for an approver (up to 2 h) and takes the signed files back. The certificate's publisher is SignPath Foundation | free |
| Windows `.msi` | Built from the signed executables, then submitted in a second request with its own artifact configuration ([`artifact-configuration-msi.xml`](../../packaging/signpath/artifact-configuration-msi.xml)). SignPath is not asked to sign files inside the MSI, which would repack it. CI checks the MSI and, by an administrative install, the two executables in it | free |
| Linux AppImage | No platform signature (no GPG); checksum, minisign and attestation | free |
| macOS app and DMG | Ad hoc only. Apple has no free programme for open-source projects, so there is no Developer ID or notarisation. Users open the app once with right-click → Open ([`docs/install.md`](../install.md)). Homebrew's main cask repository will not take it | free |
| Every release file | GitHub build provenance attestation (`actions/attest-build-provenance@v2`, Sigstore keyless) in the `release` job | free |
| `releases.json`, `releases-beta.json`, `SHA256SUMS` | minisign (one key for every channel) | free |

The artifact configurations that SignPath applies are kept in
[`packaging/signpath/artifact-configuration.xml`](../../packaging/signpath/artifact-configuration.xml)
and `artifact-configuration-msi.xml`, and pasted into the SignPath project, so changes to it are reviewed like code.

Repository settings for the release workflow (each group is optional; without it that step is
skipped):
- SignPath: secret `SIGNPATH_API_TOKEN` (a CI user with submitter rights); variables
  `SIGNPATH_ORGANIZATION_ID`, `SIGNPATH_PROJECT_SLUG`, `SIGNPATH_SIGNING_POLICY_SLUG`
  (`test-signing` until the Foundation approves the project, then `release-signing`) and
  `SIGNPATH_ARTIFACT_CONFIGURATION_SLUG` (executables) and `SIGNPATH_MSI_ARTIFACT_CONFIGURATION_SLUG` (installer, a second artifact configuration in the same SignPath project; without the variable the MSI holds signed executables but is not signed itself).
- minisign: secrets `MINISIGN_SECRET_KEY`, `MINISIGN_PASSWORD`, `MINISIGN_PUBLIC_KEY`.

SignPath Foundation terms that shape the project (listed in full on signpath.org): an OSI
licence and no proprietary components; the project already released in the form to be
signed; builds from this repository on GitHub-hosted runners; build scripts reviewed as
source; every release approved by a person; MFA for every team member; a code signing policy
page linked from the home page; uninstall instructions; and no network transfer unless the
user asks, which is why the update check is opt-in [S 06 §6.4].

CI verifies every signature after signing; a failed check stops the release [S 06 §6.2].

`.github/workflows/packaging.yml` is a dry run: on pull requests that touch `packaging/`, `xtask/` or the workflows (and on demand) it builds the MSI, the AppImage and the Flatpak bundle unsigned and uploads them as short-lived artefacts; its `flathub-source` job also builds the Flathub (from source, offline) manifest, lints it and smoke-tests the result, and uploads nothing. `ci.yml` fails when `packaging/flatpak/cargo-sources.json` is out of date with `Cargo.lock`. It uses no secret and publishes nothing.

### 5.3 Update manifest

`releases.json` with versions, URLs, SHA-256 and minimum OS, signed with minisign (Ed25519). The
public key is compiled into the app. Published with each release alongside checksums and a
CycloneDX SBOM (`cargo-cyclonedx`).

There is one manifest per release channel ([D17](D17-telemetry-and-channels.md) §3): `releases.json` lists stable releases (`"channel": "stable"`), `releases-beta.json` lists every release, pre-releases included (`"channel": "beta"`). The text below describes the format and the stable check; the beta check differs only in its two URLs.

Format `fluut.releases/1`, written by `cargo xtask manifest --channel stable|beta`:

```json
{
  "format": "fluut.releases/1",
  "channel": "stable",
  "releases": [
    {
      "version": "0.1.0",
      "date": "2026-11-01",
      "artefacts": [
        { "platform": "linux-x86_64", "kind": "tar.gz",
          "name": "fluutcam-0.1.0-linux-x86_64.tar.gz",
          "url": "https://…/fluutcam-0.1.0-linux-x86_64.tar.gz",
          "sha256": "…", "size": 123456, "min_os": "glibc-2.35" }
      ]
    }
  ]
}
```

Releases are newest first; a new manifest is the old one (downloaded from the latest release)
plus the new release. `min_os` is `windows-10`, `macos-11.0` or `glibc-2.35`. The signature is
`releases.json.minisig`. The release workflow also signs `SHA256SUMS`.

The update check (`fluut-core::update`, plan [2026-11-03](../plan/2026-11-03-update-check.md)):

1. It runs only after the user said yes on first start (stored in `<data dir>/settings.toml`, at most once a day), or when the user asks: "Check now" in Settings, or `fluut update-check`.
2. Two HTTPS GETs: `https://github.com/martinlong1978/fluutcam/releases/latest/download/releases.json` and the same with `.minisig`. For the beta channel they are `https://github.com/martinlong1978/fluutcam/releases/download/update-channels/releases-beta.json` and `.minisig` (the rolling pre-release `update-channels`, refreshed by `channels.yml` after a person publishes a release; D17 §3.3). A timeout, a size limit (1 MiB, 4 KiB), a fixed User-Agent (`FluutCAM-update-check`), no cookies, redirects only to HTTPS, certificates checked by the operating system. Nothing else is sent.
3. The signature is checked against the key in `packaging/minisign.pub` before the manifest is read. Both minisign signature forms (prehashed, and the older direct one) are accepted.
4. The list's `channel` must equal the channel asked for (the user's setting `update.channel`, default `stable`). The newest release with a higher semantic version and a file for the platform is offered; a pre-release only on the beta channel. The offer shows the version, the date, a link to the release notes (the tag page, built from the version) and the download page. `min_os` is not checked.
5. The app never downloads or installs an update. `update::verify_package` checks a downloaded file's size and SHA-256 against the manifest; no installer calls it yet.

Without a key in `packaging/minisign.pub` the check says "no update key in this build" and does nothing (the first-start question is not asked either).

**Adding the key (once, by the maintainer).** Generate the key pair with `minisign -G`. Put the secret key and its password in the repository secrets `MINISIGN_SECRET_KEY` and `MINISIGN_PASSWORD`, and the public key line (the one that starts with `RW`) in `MINISIGN_PUBLIC_KEY`. Then replace the contents of `packaging/minisign.pub` with the public key file written by `minisign -G` (the `untrusted comment:` line and the `RW…` line). It must be the same key as the secret. The next release build compiles it in; a unit test fails if the file holds something that is not a minisign public key. Never commit the secret key. Changing the key later means shipping a release that carries the new one, signed with the old.


### 5.4 Reproducibility

Builds use pinned toolchain, `--locked`, `SOURCE_DATE_EPOCH`, and path remapping
(`--remap-path-prefix`). A second CI job rebuilds Linux artefacts and compares hashes.

`cargo xtask repro-check` builds `fluut` twice from scratch in the same directory with
`--locked`, `SOURCE_DATE_EPOCH` and the flags of `cargo xtask rustflags`, and compares SHA-256.
The release workflow sets `SOURCE_DATE_EPOCH` to the commit time and builds on a fixed runner
image. Archives made by `cargo xtask package` are byte-reproducible given the same binaries.
`ahash` (through `rhai`) draws constants at compile time with `const-random`; the builds set
`CONST_RANDOM_SEED` to a fixed value, or every build differs. On Windows two builds still differ in 20 bytes (the PE time stamp and
the PDB GUID, both derived from the PDB); the check is meant for Linux and has not yet run there.
The git commit in the binary is
the same for the same commit; a build from a source archive
has none unless `FLUUT_GIT_COMMIT` is set, so it differs.

## 6. Crash reporting [S 06 §6.4]

Panic hook and native crash handler write a minidump-free report (backtrace, versions, OS, last
log lines; no project data, and the user's home folder masked) to the data dir. On next start the
user is shown it and may send it. Sending is the user's own GitHub issue, filed from the browser
with the report on the clipboard (D17 §2.5); FluutCAM runs no endpoint and sends nothing itself.

Built so far (`fluut_core::crash`, issue #67): both programs install a panic hook that writes
`crash-<time>-<pid>.txt` (program, version with commit, OS and architecture, a `Crash:` line
with the kind of crash, panic message and location, thread, backtrace, and the last 60 lines
of the log) to `<data dir>/crashes`. Before a report is written, the user's home folder
(`std::env::home_dir`) becomes `~` everywhere in it, in the panic message and the log lines too;
on Windows the match ignores case and takes `/` and `\` as the same, and it must end a folder
name. The data dir is `%LOCALAPPDATA%\FluutCAM`,
`~/Library/Application Support/FluutCAM` or `$XDG_DATA_HOME/fluutcam`; `FLUUT_DATA_DIR`
overrides it. The log tail is read from the end of the window's `logs/fluutcam.log`; `fluut`
keeps no log, so its reports say so.

**Native crashes** (`crash::native`). The workspace forbids `unsafe`, and an access violation
or a stack overflow cannot be handled safely inside the process that has it. So `fluutcam`
watches itself from outside: the process the user starts runs the same program again as a
child (marked by `FLUUT_CRASH_WATCH=child`) and only waits for it. When the child ends with a
crash status (a Windows exception code with error severity other than Ctrl+C, such as
`0xC0000005`, `0xC00000FD` or the fail-fast `0xC0000409` of `abort`; on Unix `SIGSEGV`,
`SIGBUS`, `SIGILL`, `SIGFPE`, `SIGABRT` or `SIGTRAP`), the watcher writes the report: the
kind, the exit status and the log tail, and no backtrace. If the child had written a panic
report first (a panic that then aborted), the watcher adds how it ended to that report
instead. The watcher exits with the child's status (on Unix, 128 plus the signal). Stops the
user asks for (`kill`, Task Manager, Ctrl+C) are not crashes. `FLUUT_CRASH_WATCH=0` turns
the watcher off; `FLUUT_TEST_CRASH` (`panic`, `abort`, `stack-overflow`) crashes the window
just after its start, for tests and UAT. `fluut` has no watcher: a script or a CI job that
kills it after a timeout would leave the child running, and std has no way to tie the
child's life to its parent's without `unsafe`.

**After a restart.** `fluut` says that the last run crashed, where the report is, and that
nothing was sent, and when run in a terminal offers to print it; a report is then renamed to
`….seen.txt`. The window shows a dialog instead (`vm::crash`): what happened in plain words,
the whole report (selectable), Copy report, Open folder, Send… and Dismiss (or Esc), which
renames the reports to `….seen.txt`. It shows the newest unseen report and counts the
others. The recovery question of an opened project waits until it is closed.

**Sending.** FluutCAM sends nothing and has no endpoint. Send… copies the report to the
clipboard and opens `github.com/…/issues/new` in the browser (`crash::issue`), with the label
`bug`, a title and a short text that hold only the program, version, OS and kind of crash,
never the report itself, the panic message or the log lines. The user pastes the report,
reads it and submits it from their own account (D17 §2.5). Uploading from the program stays
in issue #10.

## 7. Open-source project setup

Public repository; contribution guide; code of conduct; issue templates for bugs, posts
(machine requests) and strategy requests; Developer Certificate of Origin sign-off for
contributions (keeps the MIT/Apache licence clean).

## 8. Challenges

- None new. CH-01 (determinism) and CH-07 (reference fixtures) apply.
