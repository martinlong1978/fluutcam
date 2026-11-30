# D18: Controller capability table

Status: research for the built-in post library (tracking issue #34, this table is issue #35).
Design: `docs/superpowers/specs/2026-11-29-post-library-design.md`. Plan:
`docs/superpowers/plans/2026-11-29-post-library.md`, phase 1.

## Purpose

The built-in posts must say what each controller can do, and the post engine must make up for what
a controller cannot do (D10 §5, spec 05 §5.6). This page is the evidence: one row per capability,
one column per controller, each cell cited to the controller's own public documentation. The
engine gap list, the layer tree check and the interpreter notes at the end are designed against it.

## The controllers

| Column | Controller | What the cells cover |
|---|---|---|
| LinuxCNC | LinuxCNC | 2.9 documentation |
| PathPilot | Tormach PathPilot | Tormach's public G-code, M-code and post processor guideline pages, as of November 2026 (the pages carry no version) |
| grbl | grbl | 1.1, the `gnea/grbl` repository (wiki and parser source) |
| grblHAL | grblHAL | the `grblHAL/core` repository and wiki, build 20261129 (reports itself as 1.1f) |
| FluidNC | FluidNC | the `bdring/FluidNC` repository, main branch, November 2026 |
| Mach3 | Mach3 | the Mach3Mill R1.84 manual, chapter 10 |
| Mach4 | Mach4 | the Mach4 Mill Programming Guide 1.0 (2014) |
| UCCNC | UCCNC | the user's guide 1.0047, for software 1.2113 |
| RepRapFirmware | RepRapFirmware (Duet) | 3.x, the `Duet3D/RepRapFirmware` repository, November 2026 |
| Marlin | Marlin | 2.1.x, the Marlin documentation repository, November 2026 |
| Masso | Masso G3 | the Masso documentation site, November 2026 |
| Centroid | Centroid CNC12 | the CNC12 Mill Operator's Manual, CNC12 V.5.42 and later (Acorn, AcornSix, Hickory, Oak) |
| PlanetCNC | PlanetCNC TNG | the PlanetCNC documentation site, November 2026 |

Same name, different behaviour by version: grbl 0.9 and RepRapFirmware 2 are not covered. Mach3 and
Mach4 differ in several rows, and the Mach3 and Mach4 columns are separate for that reason.

## Cell rules

- A table cell is one of `yes`, `no`, `partial`, `depends on <setting>` or `not documented`,
  followed by the source ids that support it (for example `yes LC2`).
- `partial` means some forms work and some do not, or the documentation covers only part of it.
  The cell note says which.
- `depends on <setting>` is for behaviour that a controller setting, a build option, a macro or
  a machine configuration decides. These become post options. It is never written as a plain yes
  or no.
- `not documented` means the public documentation read for this table does not say. It is not a
  claim that the controller lacks the feature, and nothing is guessed. A `not documented` cell has
  no source, because there is nothing to cite.
- Every other cell cites at least one source id. The Cell notes section gives the detail and the
  section or page of each source. The Sources section lists the ids.
- Sources are the controllers' own manuals, documentation sites, wikis and source repositories.
  No other CAM product's post processor was used.
- Where a controller's source repository is the only readable source (grbl, grblHAL, FluidNC,
  RepRapFirmware), the cell says so by citing the source file. Where the maintained documentation
  site could not be read (FluidNC's wiki site, the Duet G-code dictionary), the cells cite the
  firmware source and the Sources section says so. Those cells are the ones most worth a second look.

## Inch machines and extra axes

The Machine rows record units words and number formats, so inch output is designed in. They also
record how many axes each controller supports and whether A can be rotary: stock grbl and grbl
1.1 have three axes only.


## The table

### Machine

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Axes supported; can A be rotary | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Units words G20 / G21 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Number format (decimals, leading zeros, case) | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |

### Motion

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Arcs G2/G3 in XY (G17) | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Arcs in XZ and YZ (G18, G19) | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Arc centre forms (IJK incremental, R) | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Arc centre IJK absolute (G90.1) | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Helix (arc plus linear axis) | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Inverse time feed G93 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Units per minute feed G94 and feed limits | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Path control G61, G61.1, G64 (P, Q) | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Dwell G4 (word and units) | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |

### Cycles

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| G81 drill | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| G82 drill with dwell | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| G83 peck drill | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| G73 chip break | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| G84 tap | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| G85 bore, feed out | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| G86 bore, spindle stop | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| G89 bore with dwell | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| G98 and G99 return level | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |

### Compensation

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Cutter compensation G41, G42, G40 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |

### Tool

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Tool change M6 behaviour | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Tool length offset G43 H and G49 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Dynamic tool length G43.1 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |

### Offsets

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Work offsets available | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Machine coordinate moves G53 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Park and home G28, G30 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |

### Spindle

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Spindle M3, M4, M5 and S | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Spindle speed range and start behaviour | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |

### Coolant

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Coolant M7, M8, M9 and air | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |

### Program

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Optional stop M1 and stop M0 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Program end M2, M30 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Program start and end: percent, O number | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Line numbers N | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Maximum line length | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Comment styles | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Allowed characters | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |

## Cell notes

The detail behind each cell, by capability. The source ids are listed in the Sources section.

### Axes supported; can A be rotary

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### Units words G20 / G21

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### Number format (decimals, leading zeros, case)

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### Arcs G2/G3 in XY (G17)

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### Arcs in XZ and YZ (G18, G19)

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### Arc centre forms (IJK incremental, R)

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### Arc centre IJK absolute (G90.1)

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### Helix (arc plus linear axis)

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### Inverse time feed G93

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### Units per minute feed G94 and feed limits

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### Path control G61, G61.1, G64 (P, Q)

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### Dwell G4 (word and units)

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### G81 drill

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### G82 drill with dwell

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### G83 peck drill

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### G73 chip break

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### G84 tap

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### G85 bore, feed out

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### G86 bore, spindle stop

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### G89 bore with dwell

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### G98 and G99 return level

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### Cutter compensation G41, G42, G40

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### Tool change M6 behaviour

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### Tool length offset G43 H and G49

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### Dynamic tool length G43.1

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### Work offsets available

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### Machine coordinate moves G53

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### Park and home G28, G30

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### Spindle M3, M4, M5 and S

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### Spindle speed range and start behaviour

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### Coolant M7, M8, M9 and air

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### Optional stop M1 and stop M0

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### Program end M2, M30

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### Program start and end: percent, O number

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### Line numbers N

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### Maximum line length

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### Comment styles

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

### Allowed characters

- **LinuxCNC**: TODO
- **Tormach PathPilot**: TODO
- **grbl**: TODO
- **grblHAL**: TODO
- **FluidNC**: TODO
- **Mach3**: TODO
- **Mach4**: TODO
- **UCCNC**: TODO
- **RepRapFirmware**: TODO
- **Marlin**: TODO
- **Masso**: TODO
- **Centroid CNC12**: TODO
- **PlanetCNC**: TODO

## Sources

Each source id is a controller prefix and a number. Every source is the controller's own public documentation, manual or source repository.

### LinuxCNC

- TODO

### Tormach PathPilot

- TODO

### grbl

- TODO

### grblHAL

- TODO

### FluidNC

- TODO

### Mach3

- TODO

### Mach4

- TODO

### UCCNC

- TODO

### RepRapFirmware

- TODO

### Marlin

- TODO

### Masso

- TODO

### Centroid CNC12

- TODO

### PlanetCNC

- TODO

