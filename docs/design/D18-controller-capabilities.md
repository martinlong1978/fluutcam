# D18: Controller capability table

Status: research for the built-in post library (tracking issue #34, this table is issue #35).
Design: `docs/superpowers/specs/2026-11-29-post-library-design.md`. Plan:
`docs/superpowers/plans/2026-11-29-post-library.md`, phase 1.

## Purpose

The built-in posts must say what each controller can do, and the post engine must make up for what
a controller cannot do (D10 ยง5, spec 05 ยง5.6). This page is the evidence: one row per capability,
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
record how many axes each controller supports and whether A can be rotary: stock grbl
1.1 has three axes only.


## The table

### Machine

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Axes supported; can A be rotary | yes LC1,LC5 | partial PP2 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Units words G20 / G21 | yes LC2,LC5 | yes PP1,PP2 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Number format (decimals, leading zeros, case) | partial LC1 | not documented | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |

### Motion

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Arcs G2/G3 in XY (G17) | yes LC2 | yes PP1 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Arcs in XZ and YZ (G18, G19) | yes LC2 | yes PP1 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Arc centre forms (IJK incremental, R) | yes LC2 | partial PP1,PP2 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Arc centre IJK absolute (G90.1) | yes LC2 | partial PP2 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Helix (arc plus linear axis) | yes LC2 | partial PP2 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Inverse time feed G93 | yes LC2 | yes PP1 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Units per minute feed G94 and feed limits | yes LC2,LC5 | yes PP1,PP2 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Path control G61, G61.1, G64 (P, Q) | yes LC2 | yes PP1,PP2 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Dwell G4 (word and units) | yes LC2 | yes PP1 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |

### Cycles

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| G81 drill | yes LC2 | yes PP1,PP2 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| G82 drill with dwell | yes LC2 | yes PP1,PP2 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| G83 peck drill | yes LC2 | yes PP1,PP2 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| G73 chip break | yes LC2 | yes PP1,PP2 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| G84 tap | yes LC2 | yes PP1,PP2 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| G85 bore, feed out | yes LC2 | yes PP1 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| G86 bore, spindle stop | yes LC2 | yes PP1 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| G89 bore with dwell | yes LC2 | yes PP1 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| G98 and G99 return level | yes LC2 | partial PP1 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |

### Compensation

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Cutter compensation G41, G42, G40 | yes LC2 | yes PP1 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |

### Tool

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Tool change M6 behaviour | depends on INI and HAL LC3,LC5 | yes PP2,PP3 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Tool length offset G43 H and G49 | yes LC2,LC3 | yes PP1,PP2 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Dynamic tool length G43.1 | yes LC2 | no PP1 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |

### Offsets

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Work offsets available | yes LC2,LC4 | yes PP1 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Machine coordinate moves G53 | yes LC2,LC4 | yes PP1 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Park and home G28, G30 | yes LC2 | yes PP1,PP2 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |

### Spindle

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Spindle M3, M4, M5 and S | yes LC3 | yes PP2,PP3 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Spindle speed range and start behaviour | depends on INI [SPINDLE_n] MIN_FORWARD_VELOCITY and MAX_ LC5 | not documented | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |

### Coolant

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Coolant M7, M8, M9 and air | yes LC3 | yes PP2,PP3 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |

### Program

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Optional stop M1 and stop M0 | yes LC3 | yes PP2,PP3 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Program end M2, M30 | yes LC3 | yes PP2,PP3 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Program start and end: percent, O number | yes LC1 | partial PP2 | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Line numbers N | yes LC1 | not documented | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Maximum line length | yes LC1 | not documented | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Comment styles | yes LC1 | not documented | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |
| Allowed characters | partial LC1 | not documented | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO | TODO |

## Cell notes

The detail behind each cell, by capability. The source ids are listed in the Sources section.

### Axes supported; can A be rotary

- **LinuxCNC**: yes: up to 9 (X Y Z A B C U V W); each axis is linear or angular by INI, so A can be rotary (LC1 ง2.3, LC5 ง2.10, ง2.12)
- **Tormach PathPilot**: partial: X Y Z A listed as axis words; rotary feed in degrees per minute; fourth-axis hardware not described (PP2 (Axes))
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

- **LinuxCNC**: yes: G20 inch, G21 mm; INI LINEAR_UNITS is the machine unit (LC2 ง19, LC5 ง2.10)
- **Tormach PathPilot**: yes: G20, G21 (PP1, PP2 (Unit words))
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

- **LinuxCNC**: partial: optional sign, digits, one decimal point; decimal count not documented (LC1 ง2.5)
- **Tormach PathPilot**: not documented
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

- **LinuxCNC**: yes (LC2 ง5)
- **Tormach PathPilot**: yes: G2, G3 (PP1)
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

- **LinuxCNC**: yes: G17, G18, G19 (LC2 ง5, ง18)
- **Tormach PathPilot**: yes: G17, G18, G19 plane select (PP1)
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

- **LinuxCNC**: yes: IJK offsets or R; R not for full circles and poor near 180 (LC2 ง5.1, ง5.3)
- **Tormach PathPilot**: partial: G2/G3 and G90.1/G91.1 listed; IJK versus R not stated (PP1, PP2 (Arcs))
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

- **LinuxCNC**: yes: G90.1 absolute IJK, G91.1 incremental (LC2 ง55)
- **Tormach PathPilot**: partial: G90.1 and G91.1 named in PP2 but not in the PP1 list (PP2 (Arcs))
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

- **LinuxCNC**: yes: axis word perpendicular to the plane; P gives extra turns (LC2 ง5)
- **Tormach PathPilot**: partial: G2/G3 described as helical or circular moves (PP2 (Arcs))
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

- **LinuxCNC**: yes (LC2 ง59)
- **Tormach PathPilot**: yes: G93, G94, G95 (PP1)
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

- **LinuxCNC**: yes: G94 units per minute; no feed maximum documented on the page (axis and trajectory velocity limits are INI) (LC2 ง59, LC5 ง2.10)
- **Tormach PathPilot**: yes: G94 default feed mode; feed maximum not documented (PP1, PP2 (Unit words))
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

- **LinuxCNC**: yes: G61, G61.1, G64 with P (tolerance) and Q (naive CAM tolerance); power-up default not documented (LC2 ง35-37)
- **Tormach PathPilot**: yes: G61, G61.1, G64; bare G64 equals G64 P0.005 and Q is the naive CAM tolerance; P in inches (PP1, PP2 (G64))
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

- **LinuxCNC**: yes: G4 P in seconds (LC2 ง6)
- **Tormach PathPilot**: yes: G4 listed; word and units not stated (PP1)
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

- **LinuxCNC**: yes (LC2 #gcode:g81)
- **Tormach PathPilot**: yes (PP1, PP2 (Canned cycles))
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

- **LinuxCNC**: yes (LC2 #gcode:g82)
- **Tormach PathPilot**: yes (PP1, PP2)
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

- **LinuxCNC**: yes: retract always to R (LC2 #gcode:g83)
- **Tormach PathPilot**: yes (PP1, PP2)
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

- **LinuxCNC**: yes: Q per peck (LC2 ง40)
- **Tormach PathPilot**: yes: mill only (PP1, PP2)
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

- **LinuxCNC**: yes: G84 floating tap with dwell; G74 left-hand; G33.1 rigid tap needs spindle index (LC2 ง23, #gcode:g84)
- **Tormach PathPilot**: yes: on mill and router per PP2; PP1 shows G84 only in navigation; G33.1 rigid tap is listed (PP1, PP2)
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

- **LinuxCNC**: yes (LC2 #gcode:g85)
- **Tormach PathPilot**: yes (PP1)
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

- **LinuxCNC**: yes (LC2 #gcode:g86)
- **Tormach PathPilot**: yes (PP1)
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

- **LinuxCNC**: yes (LC2 #gcode:g89)
- **Tormach PathPilot**: yes (PP1)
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

- **LinuxCNC**: yes (LC2 ง61)
- **Tormach PathPilot**: partial: G98 listed; G99 not listed on PP1 (PP1)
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

- **LinuxCNC**: yes: G41, G42, G40, plus G41.1 and G42.1 (dynamic diameter) (LC2 ง25-27)
- **Tormach PathPilot**: yes: G40, G41, G42, G41.1, G42.1 (PP1)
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

- **LinuxCNC**: depends on INI and HAL: M6 uses the last T word; a manual change or an automatic one is configured, with TOOL_CHANGE_POSITION, TOOL_CHANGE_WITH_SPINDLE_ON, TOOL_CHANGE_QUILL_UP and TOOL_CHANGE_AT_G30; length offset not changed by M6 (LC3 ง6, LC5 ง2.15)
- **Tormach PathPilot**: yes: M6 with Txx on the same line or the line before; Tormach strongly recommends G30 before the change and G43 on the M6 line; M6 is mill only (PP2 (Tool change), PP3)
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

- **LinuxCNC**: yes: G43 (with or without H), G49 cancels; the offset is not applied by M6 (LC2 ง28, ง31, LC3 ง6)
- **Tormach PathPilot**: yes: G43, G49; the guidelines say to put G43 on the M6 line (PP1, PP2)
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

- **LinuxCNC**: yes (LC2 ง29)
- **Tormach PathPilot**: no: G43.1 is not listed (PP1)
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

- **LinuxCNC**: yes: G54 to G59.3 (nine); G54.1 Pn not documented on the coordinates page (LC2 ง34, LC4)
- **Tormach PathPilot**: yes: G54 to G59.3 (nine) and G54.1 P1 to P500. PP2 (Work offsets) (PP1 lists only G54 to G59)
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

- **LinuxCNC**: yes: non-modal, with G0 or G1 (LC2 ง33, LC4)
- **Tormach PathPilot**: yes (PP1)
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

- **LinuxCNC**: yes: G28 and G30 go to stored positions; G28.1 and G30.1 store them; error if cutter compensation is on (LC2 ง20, ง21)
- **Tormach PathPilot**: yes: G28, G30, G28.1; Tormach says G30 goes to a preset tool change position (PP1, PP2)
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

- **LinuxCNC**: yes: M3, M4, M5, S (LC3 ง5)
- **Tormach PathPilot**: yes: M3, M4, M5, S in RPM (PP2, PP3)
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

- **LinuxCNC**: depends on INI [SPINDLE_n] MIN_FORWARD_VELOCITY and MAX_FORWARD_VELOCITY (commands are raised or limited); start delay not documented in G-code pages (LC5 ง2.14)
- **Tormach PathPilot**: not documented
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

- **LinuxCNC**: yes: M7 mist, M8 flood, M9 off; air not documented; outputs must be wired in HAL (LC3 ง7)
- **Tormach PathPilot**: yes: M7 (mill and router only), M8, M9; air blast not documented (PP2, PP3)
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

- **LinuxCNC**: yes: M0 always pauses; M1 pauses only when the optional-stop switch is on (LC3 ง2)
- **Tormach PathPilot**: yes: M0, M1 (PP2, PP3)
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

- **LinuxCNC**: yes: M2 and M30 end the program and reset modal state (LC3 ง3)
- **Tormach PathPilot**: yes: M2, M30 (PP2, PP3)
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

- **LinuxCNC**: yes: percent lines are optional (a program ends at M2/M30 or a pair of percent lines); O words are flow control and subroutines (LC1 ง21, ง2.3.2)
- **Tormach PathPilot**: partial: Tormach says not to use percent signs at the program start or end; O words are used for subprograms (PP2 (Comments, line numbers, program numbers))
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

- **LinuxCNC**: yes: optional N, may have a decimal part (LC1 ง2.2)
- **Tormach PathPilot**: not documented: on PP2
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

- **LinuxCNC**: yes: 256 characters (LC1 ง2)
- **Tormach PathPilot**: not documented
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

- **LinuxCNC**: yes: parentheses, and semicolon to end of line; only the last comment on a line is used (LC1 ง2.3.3, ง14)
- **Tormach PathPilot**: not documented: on PP2 (semicolon must not be used as an end-of-block character)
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

- **LinuxCNC**: partial: letters (any case), digits, signs, one decimal point, whitespace and the comment and structure symbols; other input is an error (LC1 ง2)
- **Tormach PathPilot**: not documented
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

- **LC1**: https://linuxcnc.org/docs/2.9/html/gcode/overview.html
- **LC2**: https://linuxcnc.org/docs/2.9/html/gcode/g-code.html
- **LC3**: https://linuxcnc.org/docs/2.9/html/gcode/m-code.html
- **LC4**: https://linuxcnc.org/docs/2.9/html/gcode/coordinates.html
- **LC5**: https://linuxcnc.org/docs/2.9/html/config/ini-config.html

### Tormach PathPilot

- **PP1**: https://tormach.com/supported-g-codes-reference
- **PP2**: https://knowledgebase.tormach.com/8l/pathpilot-post-processor-guidelines
- **PP3**: https://tormach.com/machine-codes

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

