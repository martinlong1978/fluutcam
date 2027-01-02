<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/fluutcam-D-logo-dark.svg">
    <img src="assets/fluutcam-D-logo.svg" alt="FluutCAM" width="440">
  </picture>
</p>

<p align="center">
  <b>Free, open-source CAM for CNC routers and mills.</b><br>
  3D parts, 4th-axis rotary work and V-carving, from your model to G-code.
</p>

<p align="center">
  <a href="https://github.com/martinlong1978/fluutcam/releases/latest"><b>Download</b></a> ·
  <a href="https://github.com/martinlong1978/fluutcam/wiki">User guide</a> ·
  <a href="https://www.youtube.com/watch?v=XaU9CiS6_X8">Video</a> ·
  <a href="https://discord.gg/BpKxqV2vpz">Discord</a> ·
  <a href="https://github.com/martinlong1978/fluutcam/issues">Report a problem</a>
</p>

<p align="center">
  <a href="docs/photos/guitar-body-on-the-router.jpg"><img src="docs/photos/guitar-body-on-the-router.jpg" alt="An oak guitar body on the router, cut out but still held in the board by tabs" width="49%"></a>
  <a href="docs/photos/guitar-body-finished.jpg"><img src="docs/photos/guitar-body-finished.jpg" alt="The same oak guitar body, sanded, on a workbench" width="49%"></a>
  <br>
  <i>An oak guitar body cut with FluutCAM on a LinuxCNC router: on the machine, and after sanding.</i>
</p>

![The FluutCAM window after a simulation: the cut stock, the toolpath over it, and the settings of the toolpath](docs/wiki/images/simulated.png)

## Why FluutCAM?

- **The 4th axis is included.** Rotary roughing and finishing with the A axis moving, and indexed
  work with the part turned to an angle.
- **It cuts from the real shape.** FluutCAM works on the exact surfaces of a STEP file, not on a
  mesh made from them. STL files work too.
- **You see the cut first.** Simulate the job in its stock. Gouges, collisions and rapid moves
  through material are marked.
- **It is yours.** No account, no cloud, no subscription, no locked features. It runs on Windows,
  Linux and macOS, and the licence is MIT or Apache 2.0.

| 4th-axis rotary | V-carving and inlays | Pockets and contours |
|---|---|---|
| <a href="docs/wiki/images/rotary-project.png"><img src="docs/wiki/images/rotary-project.png" alt="A shaft with rotary toolpaths round it" width="270"></a> | <a href="docs/wiki/images/v-carve-raised.png"><img src="docs/wiki/images/v-carve-raised.png" alt="Raised letters in a V-carved border" width="270"></a> | <a href="docs/wiki/images/reference-project.png"><img src="docs/wiki/images/reference-project.png" alt="A block with a pocket and its toolpath" width="270"></a> |

> [!WARNING]
> **FluutCAM is a beta.** Our tests check the G-code, but no built-in post processor has a
> confirmed run on a real machine yet. Simulate every program, run it above the part first, and
> keep a hand on the stop. Read the [known limits](https://github.com/martinlong1978/fluutcam/wiki/Known-Limits)
> before you cut. Did it work on your machine? [Tell us](https://github.com/martinlong1978/fluutcam/issues/new).

## Download

Get the file for your system from the
[latest release](https://github.com/martinlong1978/fluutcam/releases/latest), under **Assets**:

| System | File | Good to know |
|---|---|---|
| Windows | `…-windows-x86_64.msi` | Not signed yet, so Windows may warn you: choose **More info**, then **Run anyway**. There is a `.zip` too. |
| Linux | `…-linux-x86_64.AppImage` | Make it executable, then run it. There is a Flatpak bundle and a `.tar.gz` too. |
| macOS | `…-macos-universal.dmg` | New and little tested. macOS asks you to allow it the first time. |

[Installing](docs/install.md) has the steps for each system, and how to uninstall. Then follow
[Your first project](https://github.com/martinlong1978/fluutcam/wiki/Your-First-Project), from a
STEP file to G-code in ten steps.

## What it can do

- **Import** STEP, STL, DXF and SVG files, and tool libraries from Fusion.
- **2D:** contour, pocket, face, trace, chamfer, bore, drill, engrave and V-carve, and optimised
  load clearing.
- **3D:** pocket and optimised load roughing, then parallel, contour, horizontal, spiral, scallop,
  and steep and shallow finishing.
- **Rotary:** roughing, along X, around A, and spiral.
- **Flat work:** place and draw artwork on a sheet, cut parts out with tabs, and make V-carved
  inlays.
- **G-code** for LinuxCNC, PathPilot, Grbl, grblHAL, FluidNC, Mach3, Mach4, UCCNC, PlanetCNC,
  Masso, Centroid, RepRapFirmware and Marlin. You can
  [change a post processor or write your own](https://github.com/martinlong1978/fluutcam/wiki/Machines-and-Posts).
- **Scripts and a command line** for jobs that repeat.

Not yet: 3+2 and 5-axis work, lathes, and typing text in the program (import it as curves in a DXF
or SVG file).

## Ways you can help

- **Cut something and tell us.** Use FluutCAM for your own parts and
  [report what goes wrong](https://github.com/martinlong1978/fluutcam/issues/new), or work through the
  checks in [issue #7](https://github.com/martinlong1978/fluutcam/issues/7). Show what you made
  [on Discord](https://discord.gg/BpKxqV2vpz).
- **Contribute some AI time.** Let your coding agent work on a
  [good first issue](https://github.com/martinlong1978/fluutcam/labels/good%20first%20issue):
  [PROMPT.md](PROMPT.md) has a prompt to start from, and [CONTRIBUTING.md](CONTRIBUTING.md) the
  rules.
- **Review some [pull requests](https://github.com/martinlong1978/fluutcam/pulls).**
- **Contribute an [Azure Artifact Signing](https://learn.microsoft.com/azure/artifact-signing/overview)
  subscription**, about $10 a month, so that the Windows downloads carry a signature. Microsoft
  checks who owns the subscription, and Windows shows that name as the publisher. It is open to
  organisations in the countries that Microsoft lists, and to individuals in the USA and Canada.
  Talk to us on Discord first.
- **Contribute money** towards the web server, AI tokens and code signing:
  [GitHub Sponsors](https://github.com/sponsors/martinlong1978).
- **Star the project** if you like it. It helps other people to find it.

## For developers

FluutCAM is written in Rust, much of it with AI coding agents. It has an exact B-rep geometry core
and layered post-processors.

- Specification: [`docs/spec/`](docs/spec/README.md)
- Detailed design: [`docs/design/`](docs/design/README.md)
- Implementation roadmap: [`docs/plan/`](docs/plan/README.md)
- Brand assets: [`assets/`](assets/README.md)

Building requires the Rust toolchain pinned in `rust-toolchain.toml` (installed automatically by
`rustup`). On Windows, the MSVC C++ build tools are needed for linking.

```
cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo xtask check-layers
```

## Code signing policy

The Windows programs and installer are not code-signed yet. Free signing through the
[SignPath Foundation](https://signpath.org/) open-source programme needs a project with wider
use, so it is planned for when FluutCAM has it. Until then, every release file carries a GitHub
build provenance attestation, and the checksums and update lists are signed with minisign. What
is signed and how to check a download: [Code signing policy](docs/CODE_SIGNING.md).

## Privacy

FluutCAM sends nothing over the network unless you ask it to. The only network use is the
update check, which is off until you turn it on. See the [Privacy policy](PRIVACY.md).

## Licence

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT licence](LICENSE-MIT) at your option.

Contributions are welcome. Unless you state otherwise, a contribution you submit is licensed
under the same dual licence, with no additional terms. Each commit needs a `Signed-off-by`
line (Developer Certificate of Origin). Details are in [CONTRIBUTING.md](CONTRIBUTING.md).
