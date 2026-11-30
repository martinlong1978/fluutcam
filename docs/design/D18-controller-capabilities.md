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
| Axes supported; can A be rotary | yes LC1,LC5 | partial PP2 | partial GR2,GR3 | depends on build GH6,GH4 | depends on machine config FN1,FN4 | yes | yes | yes UC1 | depends on configuration RR1,RR5 | depends on firmware build MA1 | partial MS1 | partial CE1 | partial PL1 |
| Units words G20 / G21 | yes LC2,LC5 | yes PP1,PP2 | yes GR1,GR3 | yes GH5 | yes FN1 | yes | yes | not documented | yes RR1 | depends on build option INCH_MODE_SUPPORT MA8 | yes MS1 | yes CE1 | yes PL1 |
| Number format (decimals, leading zeros, case) | partial LC1 | not documented | not documented | not documented | not documented | partial | partial | not documented | not documented | not documented | not documented | partial CE1 | not documented |

### Motion

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Arcs G2/G3 in XY (G17) | yes LC2 | yes PP1 | yes GR1,GR2 | yes GH5 | yes FN1 | ? | yes | yes UC1 | yes RR1 | depends on build option ARC_SUPPORT MA1 | yes MS1 | yes CE1 | yes PL1 |
| Arcs in XZ and YZ (G18, G19) | yes LC2 | yes PP1 | yes GR1 | yes GH5 | yes FN1 | yes | yes | yes UC1 | yes RR1,RR2 | depends on build option CNC_WORKSPACE_PLANES MA1,MA8 | yes MS1 | yes CE1 | yes PL1 |
| Arc centre forms (IJK incremental, R) | yes LC2 | partial PP1,PP2 | yes GR2 | yes GH4,GH5 | yes FN1 | yes | yes | yes UC1 | yes RR2 | yes MA1 | partial MS1 | yes CE1 | yes PL1 |
| Arc centre IJK absolute (G90.1) | yes LC2 | partial PP2 | no GR3,GR1 | no GH5 | no FN1 | depends on the IJ mode set in Configure > State | yes | no UC1 | not documented | not documented | no MS1 | depends on parameter 2 bit 0 CE1 | yes PL1,PL3 |
| Helix (arc plus linear axis) | yes LC2 | partial PP2 | yes GR6 | yes GH1,GH5 | yes FN1 | yes | yes | yes UC1 | yes RR1 | yes MA1 | yes MS1 | yes CE1 | yes PL1 |
| Inverse time feed G93 | yes LC2 | yes PP1 | yes GR1,GR3 | yes GH1,GH5 | yes FN1 | yes | yes | yes UC1 | yes RR1 | no MA8 | yes MS1 | yes CE1 | yes PL1 |
| Units per minute feed G94 and feed limits | yes LC2,LC5 | yes PP1,PP2 | yes GR2 | yes GH5,GH7 | yes FN1,FN4 | yes | yes | yes UC1 | yes RR1 | not documented | yes MS1 | yes CE1 | yes PL1,PL3 |
| Path control G61, G61.1, G64 (P, Q) | yes LC2 | yes PP1,PP2 | partial GR3 | partial GH5,GH6 | partial FN1 | partial | partial | yes UC1 | no RR1 | no MA3 | no MS1 | partial CE1 | yes PL1,PL3 |
| Dwell G4 (word and units) | yes LC2 | yes PP1 | yes GR2 | yes GH4,GH5 | yes FN1 | depends on Config > Logic | yes | yes UC1 | yes RR2 | yes MA2 | yes MS1 | yes CE1 | yes PL1 |

### Cycles

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| G81 drill | yes LC2 | yes PP1,PP2 | no GR1,GR3 | yes GH1 | no FN1 | ? | ? | yes UC1 | no RR1 | no MA4 | yes MS1 | yes CE1 | yes PL1 |
| G82 drill with dwell | yes LC2 | yes PP1,PP2 | no GR1,GR3 | yes GH1 | no FN1 | ? | partial | yes UC1 | no RR1 | no MA4 | yes MS1 | yes CE1 | yes PL1 |
| G83 peck drill | yes LC2 | yes PP1,PP2 | no GR1,GR3 | yes GH1 | no FN1 | yes | ? | yes UC1 | no RR1 | no MA4 | yes MS1 | yes CE1 | yes PL1 |
| G73 chip break | yes LC2 | yes PP1,PP2 | no GR1,GR3 | yes GH1 | no FN1 | ? | yes | yes UC1 | no RR1 | no MA4 | yes MS1 | yes CE1 | yes PL1 |
| G84 tap | yes LC2 | yes PP1,PP2 | no GR1,GR3 | partial GH5 | no FN1 | yes | yes | yes UC1 | no RR1 | no MA4 | no MS1 | yes CE1 | yes PL1 |
| G85 bore, feed out | yes LC2 | yes PP1 | no GR1,GR3 | partial GH5 | no FN1 | ? | ? | yes UC1 | no RR1 | no MA4 | no MS1 | yes CE1 | yes PL1 |
| G86 bore, spindle stop | yes LC2 | yes PP1 | no GR1,GR3 | partial GH5 | no FN1 | ? | ? | yes UC1 | no RR1 | no MA4 | no MS1 | no CE1 | yes PL1 |
| G89 bore with dwell | yes LC2 | yes PP1 | no GR1,GR3 | partial GH5 | no FN1 | ? | ? | yes UC1 | no RR1 | no MA4 | no MS1 | yes CE1 | yes PL1 |
| G98 and G99 return level | yes LC2 | partial PP1 | no GR1,GR3 | yes GH1 | no FN1 | yes | yes | yes UC1 | no RR1 | no MA4 | yes MS1 | yes CE1 | yes PL1 |

### Compensation

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Cutter compensation G41, G42, G40 | yes LC2 | yes PP1 | partial GR1,GR3 | depends on build option CUTTER_COMP_ENABLE GH5,GH6 | partial FN1 | yes | yes | yes UC1 | no RR1 | no MA8 | yes MS1 | yes CE1 | yes PL1 |

### Tool

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Tool change M6 behaviour | depends on INI and HAL LC3,LC5 | yes PP2,PP3 | no GR1,GR3 | depends on setting $341 GH2,GH1 | depends on config FN1,FN3 | depends on Configure > Logic and macros | depends on the profile macro | depends on the setting for M6 UC1 | depends on tool setup RR2,RR1 | no MA8 | yes MS2,MS1 | depends on Parameter 6 CE1 | depends on the M6 script and tool change settings PL2 |
| Tool length offset G43 H and G49 | yes LC2,LC3 | yes PP1,PP2 | partial GR3 | depends on tool table support in the driver GH1,GH5 | partial FN1 | yes | yes | yes UC1 | no RR1 | no MA8 | no MS1 | yes CE1 | yes PL1 |
| Dynamic tool length G43.1 | yes LC2 | no PP1 | yes GR1,GR3 | yes GH5 | yes FN1 | no | no | no UC1 | no RR1 | no MA8 | no MS1 | no CE1 | yes PL1 |

### Offsets

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Work offsets available | yes LC2,LC4 | yes PP1 | partial GR1,GR2 | depends on COMPATIBILITY_LEVEL GH3,GH4 | yes FN1 | yes | yes | partial UC1 | yes RR1,RR4 | depends on build option CNC_COORDINATE_SYSTEMS MA3 | yes MS1 | yes CE1 | yes PL1 |
| Machine coordinate moves G53 | yes LC2,LC4 | yes PP1 | yes GR1 | yes GH5 | yes FN1 | yes | ? | yes UC1 | yes RR1 | depends on build option CNC_COORDINATE_SYSTEMS MA3 | yes MS1 | yes CE1 | yes PL1 |
| Park and home G28, G30 | yes LC2 | yes PP1,PP2 | yes GR1 | yes GH5 | yes FN1 | yes | yes | yes UC1 | partial RR1 | no MA8 | yes MS1 | yes CE1 | yes PL1 |

### Spindle

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Spindle M3, M4, M5 and S | yes LC3 | yes PP2,PP3 | yes GR1,GR3 | yes GH5 | yes FN1 | yes | yes | yes UC1 | yes RR1 | depends on build option SPINDLE_FEATURE MA7,MA6 | yes MS2,MS1 | yes CE1 | yes PL2,PL1 |
| Spindle speed range and start behaviour | depends on INI [SPINDLE_n] MIN_FORWARD_VELOCITY and MAX_ LC5 | not documented | yes GR2 | yes GH7 | depends on spindle config FN4 | depends on configuration | not documented | depends on spindle setup UC1 | depends on M453 spindle setup RR1 | depends on SPEED_POWER_MIN MA6 | not documented | depends on parameters CE1 | not documented |

### Coolant

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Coolant M7, M8, M9 and air | yes LC3 | yes PP2,PP3 | depends on build option GR2,GR3 | depends on driver GH5 | depends on config FN1 | ? | yes | yes UC1 | no RR1 | depends on build option COOLANT_CONTROL MA6,MA7 | yes MS2 | yes CE1 | yes PL2 |

### Program

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Optional stop M1 and stop M0 | yes LC3 | yes PP2,PP3 | partial GR3 | yes GH5 | partial FN1 | yes | yes | yes UC1 | partial RR1 | partial MA5 | yes MS2 | yes CE1 | yes PL2 |
| Program end M2, M30 | yes LC3 | yes PP2,PP3 | yes GR1,GR3 | yes GH5 | yes FN1 | yes | yes | yes UC1 | partial RR1 | no MA7 | yes MS2 | partial CE1 | yes PL2 |
| Program start and end: percent, O number | yes LC1 | partial PP2 | no GR3,GR4 | no GH5,GH6,GH1 | not documented | partial | partial | not documented | not documented | not documented | not documented | partial CE1 | not documented |
| Line numbers N | yes LC1 | not documented | yes GR2 | yes GH5 | not documented | yes | yes | not documented | yes RR3 | not documented | yes MS1 | yes CE1 | not documented |
| Maximum line length | yes LC1 | not documented | yes GR5,GR2 | yes GH6 | yes FN2 | yes | not documented | not documented | not documented | not documented | not documented | not documented | not documented |
| Comment styles | yes LC1 | not documented | yes GR4 | yes GH5 | yes FN1 | yes | partial | partial | yes RR3 | yes MA8 | yes MS1 | yes CE1 | not documented |
| Allowed characters | partial LC1 | not documented | partial GR2,GR4 | not documented | not documented | partial | not documented | not documented | not documented | not documented | partial MS1 | not documented | not documented |

## Cell notes

The detail behind each cell, by capability. The source ids are listed in the Sources section.

### Axes supported; can A be rotary

- **LinuxCNC**: yes: up to 9 (X Y Z A B C U V W); each axis is linear or angular by INI, so A can be rotary (LC1 ง2.3, LC5 ง2.10, ง2.12)
- **Tormach PathPilot**: partial: X Y Z A listed as axis words; rotary feed in degrees per minute; fourth-axis hardware not described (PP2 (Axes))
- **grbl**: partial: X Y Z only in stock firmware; A and B words are not parsed (GR2 (Axes), GR3)
- **grblHAL**: depends on build: N_AXIS defaults to 3 and can be raised to 6 (A B C); an axis can be set rotary (GH6 (config.h), GH4)
- **FluidNC**: depends on machine config: axes X Y Z and A B C (up to the firmware axis limit) are configured in the machine file; A rotary by config (FN1, FN4)
- **Mach3**: yes: X Y Z A B C (U V W are synonyms for A B C); which are rotary is set in configuration. M31 ง10.7
- **Mach4**: yes: X Y Z A B C words; rotary behaviour set in the machine profile (not described in the guide). M41 Ch.2 (note on rotational moves)
- **UCCNC**: yes: six axes X Y Z A B C; A, B and C can be set to rotary in the axis setup (UC1 ง2 (axis settings), ง4.1.1)
- **RepRapFirmware**: depends on configuration: M453 switches to CNC mode and the axes, including any rotary axis, are set up in the machine configuration (RR1 (case 453), RR5)
- **Marlin**: depends on firmware build: X Y Z plus extra named axes (A B C and more, since 2.0.9) when their drivers are defined; whether an axis is rotary: not documented (MA1 (parameters))
- **Masso**: partial: linear axes plus A and B words are named (G28 lists X Y Z A B); rotary behaviour is covered by a separate rotary quick start not read here (MS1 (G28))
- **Centroid CNC12**: partial: the manual lists the models and covers a fifth axis and rotary axis settings; the axis count depends on the model and parameters (CE1 Ch.12 (G43.3), Ch.15)
- **PlanetCNC**: partial: axis words X to W are accepted in the syntax; the number of driven axes and rotary configuration are not stated on the G-code pages (PL1 (G02, G28))

### Units words G20 / G21

- **LinuxCNC**: yes: G20 inch, G21 mm; INI LINEAR_UNITS is the machine unit (LC2 ง19, LC5 ง2.10)
- **Tormach PathPilot**: yes: G20, G21 (PP1, PP2 (Unit words))
- **grbl**: yes: G20, G21 (GR1, GR3)
- **grblHAL**: yes: G20, G21 (GH5)
- **FluidNC**: yes: G20, G21 (FN1)
- **Mach3**: yes: G20, G21. M31 ง10.7.9
- **Mach4**: yes: G20, G21. M41 Ch.2
- **UCCNC**: not documented
- **RepRapFirmware**: yes: G20, G21 (RR1 (case 20, 21))
- **Marlin**: depends on build option INCH_MODE_SUPPORT (G20); G21 mm (MA8)
- **Masso**: yes: G20, G21; the default is a machine setting (MS1 (G20))
- **Centroid CNC12**: yes: G20 inch, G21 metric (CE1 Ch.12 (table))
- **PlanetCNC**: yes: G20, G21 (and G70, G71) (PL1 (G20))

### Number format (decimals, leading zeros, case)

- **LinuxCNC**: partial: optional sign, digits, one decimal point; decimal count not documented (LC1 ง2.5)
- **Tormach PathPilot**: not documented
- **grbl**: not documented
- **grblHAL**: not documented
- **FluidNC**: not documented
- **Mach3**: partial: any number of digits, optional sign, one decimal point, leading and trailing zeros allowed; about 17 significant figures kept. M31 ง10.5.3.1
- **Mach4**: partial: leading zeros not needed; decimal point and trailing zero recommended; X1 equals X1.0. M41 Ch.1 (Format)
- **UCCNC**: not documented
- **RepRapFirmware**: not documented
- **Marlin**: not documented
- **Masso**: not documented
- **Centroid CNC12**: partial: inch mode is shown with four decimal places and metric with three in recorded output; input rules not stated (CE1 Ch.13 (M122))
- **PlanetCNC**: not documented

### Arcs G2/G3 in XY (G17)

- **LinuxCNC**: yes (LC2 ง5)
- **Tormach PathPilot**: yes: G2, G3 (PP1)
- **grbl**: yes (GR1, GR2 (arc errors 32 to 35))
- **grblHAL**: yes (GH5)
- **FluidNC**: yes (FN1)
- **Mach3**: ?
- **Mach4**: yes: G2, G3. M41 Ch.2
- **UCCNC**: yes (UC1 ง4.1.1 (G2 and G3))
- **RepRapFirmware**: yes: G2, G3 (RR1 (case 2, 3))
- **Marlin**: depends on build option ARC_SUPPORT (arcs become short lines of MM_PER_ARC_SEGMENT, default 1 mm) (MA1)
- **Masso**: yes (MS1 (G02))
- **Centroid CNC12**: yes (CE1 ง12.3)
- **PlanetCNC**: yes (PL1 (G02))

### Arcs in XZ and YZ (G18, G19)

- **LinuxCNC**: yes: G17, G18, G19 (LC2 ง5, ง18)
- **Tormach PathPilot**: yes: G17, G18, G19 plane select (PP1)
- **grbl**: yes: G17, G18, G19 (GR1)
- **grblHAL**: yes: G17, G18, G19 (GH5)
- **FluidNC**: yes: G17, G18, G19 (FN1)
- **Mach3**: yes: G17, G18, G19. M31 ง10.7.3, ง10.7.8
- **Mach4**: yes: G17, G18 (ZX), G19. M41 Ch.2
- **UCCNC**: yes: G17, G18, G19 (UC1 ง4.1.1)
- **RepRapFirmware**: yes: G17, G18, G19 select XY, ZX, YZ (RR1 (case 17 to 19), RR2)
- **Marlin**: depends on build option CNC_WORKSPACE_PLANES: G17, G18, G19 (MA1, MA8)
- **Masso**: yes: G17, G18, G19 (MS1 (G02))
- **Centroid CNC12**: yes: G17, G18, G19 (note that G2 in G18 turns counter-clockwise as seen in that plane, a documented viewing convention) (CE1 ง12.3, ง12.7)
- **PlanetCNC**: yes: G17, G18, G19 (PL1 (G02))

### Arc centre forms (IJK incremental, R)

- **LinuxCNC**: yes: IJK offsets or R; R not for full circles and poor near 180 (LC2 ง5.1, ง5.3)
- **Tormach PathPilot**: partial: G2/G3 and G90.1/G91.1 listed; IJK versus R not stated (PP1, PP2 (Arcs))
- **grbl**: yes: IJK offset or R; error 34 reports an R arc that cannot be solved (GR2 (error 34, 35))
- **grblHAL**: yes: IJK or R, inherited from grbl (GH4, GH5)
- **FluidNC**: yes: IJK and R, inherited from grbl (FN1)
- **Mach3**: yes: R format (positive R up to 180 degrees, negative R above) and IJK; error if start and end radii differ by more than 0.002 mm. M31 ง10.7.3.1, ง10.7.3.2
- **Mach4**: yes: R (positive under 180 degrees, negative over) or IJK, one or the other. M41 Ch.2 (G02/G03)
- **UCCNC**: yes: IJK (I J for XY, I K for XZ, J K for YZ) or R (positive up to 180 degrees) (UC1 ง4.1.1)
- **RepRapFirmware**: yes: R takes precedence over IJ; R too small is tolerated by up to 1 percent (RR2 (DoArcMove))
- **Marlin**: yes: IJ form or R form (not mixed); the given end point is not error-checked in IJ form (MA1)
- **Masso**: partial: IJK always incremental; R is limited to arcs up to 90 degrees (MS1 (G02))
- **Centroid CNC12**: yes: R (positive for the small arc, negative for the large) or IJK incremental from the start point (CE1 ง12.3)
- **PlanetCNC**: yes: IJK centre format, or R radius format, which the page calls deprecated for tolerance reasons (PL1 (G02))

### Arc centre IJK absolute (G90.1)

- **LinuxCNC**: yes: G90.1 absolute IJK, G91.1 incremental (LC2 ง55)
- **Tormach PathPilot**: partial: G90.1 and G91.1 named in PP2 but not in the PP1 list (PP2 (Arcs))
- **grbl**: no: G90.1 is rejected, IJK is always incremental; G91.1 is accepted (GR3 (G90/G91 case), GR1)
- **grblHAL**: no: G90.1 is rejected (GH5 (G90 case))
- **FluidNC**: no: G90.1 is rejected (FN1 (G90 case))
- **Mach3**: depends on the IJ mode set in Configure > State; G90.1 and G91.1 also exist. M31 ง10.7.3.2, ง10.7.26
- **Mach4**: yes: G90.1 absolute and G91.1 incremental arc centre. M41 Ch.2 (G90.1/G91.1)
- **UCCNC**: no: G90.1 is not in the supported list (UC1 ง4.1.1 (modal group table))
- **RepRapFirmware**: not documented
- **Marlin**: not documented
- **Masso**: no: IJK is always incremental (MS1 (G02))
- **Centroid CNC12**: depends on parameter 2 bit 0: IJK absolute when set; G90.1 is not in the G-code list (CE1 ง12.3, Ch.15)
- **PlanetCNC**: yes: G90.1 absolute and G91.1 incremental centre (PL1 (G02), PL3)

### Helix (arc plus linear axis)

- **LinuxCNC**: yes: axis word perpendicular to the plane; P gives extra turns (LC2 ง5)
- **Tormach PathPilot**: partial: G2/G3 described as helical or circular moves (PP2 (Arcs))
- **grbl**: yes: the arc routine is documented as helical travel (linear axis moves along the arc) (GR6)
- **grblHAL**: yes: inherited from grbl; also G5 cubic spline (GH1, GH5)
- **FluidNC**: yes: as grbl (FN1)
- **Mach3**: yes: circular or helical, axis parallel to X, Y or Z. M31 ง10.7.3
- **Mach4**: yes: a third axis on an arc gives helical interpolation. M41 Ch.2 (G02/G03)
- **UCCNC**: yes: a third axis on the arc gives a helix (UC1 ง4.1.1)
- **RepRapFirmware**: yes: an axis word outside the plane gives a corkscrew move (source comment) (RR1 (case 2, 3))
- **Marlin**: yes: other axes are interpolated linearly over the arc; P gives full circles with ARC_P_CIRCLES (MA1)
- **Masso**: yes: a Z value on the arc gives a spiral (MS1 (G02))
- **Centroid CNC12**: yes: axes outside the plane move along a straight line during the arc (CE1 ง12.3)
- **PlanetCNC**: yes: motion along the rotation axis of the plane gives a helix; P sets the number of full turns (PL1 (G02))

### Inverse time feed G93

- **LinuxCNC**: yes (LC2 ง59)
- **Tormach PathPilot**: yes: G93, G94, G95 (PP1)
- **grbl**: yes: G93, G94 listed as feed rate modes (GR1, GR3)
- **grblHAL**: yes: G93, G94, and G95 (units per revolution, lathe mode) (GH1, GH5)
- **FluidNC**: yes: G93, G94 (FN1)
- **Mach3**: yes: G93, G94, G95. M31 ง10.7.28
- **Mach4**: yes: G93 inverse time, G94, G95 (machine dependent). M41 Ch.2
- **UCCNC**: yes: G93 inverse time, G94 (UC1 ง4.1.1)
- **RepRapFirmware**: yes: G93 inverse time, G94 (RR1 (case 93, 94))
- **Marlin**: no: G93 is not in the G-code list (MA8 (command pages))
- **Masso**: yes: F required on every G1, G2, G3 while active (MS1 (G93))
- **Centroid CNC12**: yes: G93 inverse time on, G94 off; G93.1 for smoothed inverse time data (CE1 ง12.41, ง12.42)
- **PlanetCNC**: yes: F required on every motion line while active (PL1 (G93))

### Units per minute feed G94 and feed limits

- **LinuxCNC**: yes: G94 units per minute; no feed maximum documented on the page (axis and trajectory velocity limits are INI) (LC2 ง59, LC5 ง2.10)
- **Tormach PathPilot**: yes: G94 default feed mode; feed maximum not documented (PP1, PP2 (Unit words))
- **grbl**: yes: G94 default; per-axis maximum rate is setting $110 to $112, in mm/min (GR2 (Feed rate))
- **grblHAL**: yes: G94; per-axis maximum rates by setting (GH5, GH7)
- **FluidNC**: yes: G94; limits by per-axis max rate in config (FN1, FN4)
- **Mach3**: yes: G94; feed limits not documented there. M31 ง10.7.28
- **Mach4**: yes: G94 units per minute; feed limits not documented. M41 Ch.2
- **UCCNC**: yes: G94; per-axis velocity limits in the axis setup (UC1 ง4.1.1, ง2)
- **RepRapFirmware**: yes: G94; limits by M203 and M566 style settings, not checked (RR1)
- **Marlin**: not documented: (feed is set by F; no G94 page)
- **Masso**: yes: G94; axis maximum feed rates still apply and F does not override them (MS1 (F))
- **Centroid CNC12**: yes: G94 is the normal feed mode (it turns inverse time off); feed limits: not documented here (CE1 Ch.12 (table))
- **PlanetCNC**: yes: G94, G95; feed limits: not documented (PL1, PL3)

### Path control G61, G61.1, G64 (P, Q)

- **LinuxCNC**: yes: G61, G61.1, G64 with P (tolerance) and Q (naive CAM tolerance); power-up default not documented (LC2 ง35-37)
- **Tormach PathPilot**: yes: G61, G61.1, G64; bare G64 equals G64 P0.005 and Q is the naive CAM tolerance; P in inches (PP1, PP2 (G64))
- **grbl**: partial: G61 is accepted and has no effect; G61.1 and G64 are rejected (GR3 (G61 case))
- **grblHAL**: partial: G61 accepted; G61.1 rejected; G64 only if built with ENABLE_PATH_BLENDING (off, marked unfinished) (GH5, GH6 (config.h))
- **FluidNC**: partial: G61 accepted; G61.1 rejected; G64 not parsed (FN1)
- **Mach3**: partial: G61 exact stop and G64 constant velocity; no P or Q words. M31 ง10.7.19
- **Mach4**: partial: G61 exact stop and G64 constant velocity; no P or Q. M41 Ch.2 (G61, G64)
- **UCCNC**: yes: G61 and G61.1 exact stop; G64 with D E H L P Q parameters from the screen settings (UC1 ง4.1.1 (G61, G64))
- **RepRapFirmware**: no: G61 and G64 are not in the dispatcher (RR1)
- **Marlin**: no: G61 in Marlin restores a saved position, and there is no G64 (MA3 (G61 page))
- **Masso**: no: G61 and G64 are not listed (MS1 (index))
- **Centroid CNC12**: partial: G61 modal decelerate and stop; G64 cancels it, and G64 ON or OFF sets smoothing mode with presets; no P and Q tolerance words (CE1 ง12.23, ง12.24)
- **PlanetCNC**: yes: G61 and G61.1; G64 with an optional P tolerance (PL1 (G64), PL3)

### Dwell G4 (word and units)

- **LinuxCNC**: yes: G4 P in seconds (LC2 ง6)
- **Tormach PathPilot**: yes: G4 listed; word and units not stated (PP1)
- **grbl**: yes: G4 P in seconds (GR2 (Dwell))
- **grblHAL**: yes: G4 P in seconds, as grbl (GH4, GH5)
- **FluidNC**: yes: G4, P in seconds as grbl (FN1)
- **Mach3**: depends on Config > Logic: G4 P is in seconds or milliseconds as configured. M31 ง10.7.4
- **Mach4**: yes: G4 P in seconds. M41 Ch.2 (G04)
- **UCCNC**: yes: G4 P in milliseconds (not seconds) (UC1 ง4.1.1 (G4))
- **RepRapFirmware**: yes: G4 with S in seconds or P in milliseconds (RR2 (DoDwell))
- **Marlin**: yes: G4 P in milliseconds, S in seconds (MA2)
- **Masso**: yes: G4 P in milliseconds, P required (MS1 (G04))
- **Centroid CNC12**: yes: G4 P in seconds, minimum 0.01 and maximum 327.67 seconds (CE1 ง12.4)
- **PlanetCNC**: yes: G4 P in seconds (PL1 (G04))

### G81 drill

- **LinuxCNC**: yes (LC2 #gcode:g81)
- **Tormach PathPilot**: yes (PP1, PP2 (Canned cycles))
- **grbl**: no: canned cycles are not parsed (GR1, GR3)
- **grblHAL**: yes (GH1)
- **FluidNC**: no: no canned cycle cases in the parser (FN1)
- **Mach3**: ?
- **Mach4**: ?
- **UCCNC**: yes (UC1 ง4.1.1 (group 1))
- **RepRapFirmware**: no: no canned cycle codes in the dispatcher (RR1)
- **Marlin**: no: Marlin does not implement canned cycles (MA4)
- **Masso**: yes (MS1 (G81))
- **Centroid CNC12**: yes (CE1 Ch.12 (table))
- **PlanetCNC**: yes (PL1 (G81))

### G82 drill with dwell

- **LinuxCNC**: yes (LC2 #gcode:g82)
- **Tormach PathPilot**: yes (PP1, PP2)
- **grbl**: no (GR1, GR3)
- **grblHAL**: yes (GH1)
- **FluidNC**: no (FN1)
- **Mach3**: ?
- **Mach4**: partial: G82 is listed as spot face (dwell at the bottom). M41 Ch.3
- **UCCNC**: yes (UC1 ง4.1.1)
- **RepRapFirmware**: no (RR1)
- **Marlin**: no (MA4)
- **Masso**: yes: P in milliseconds (MS1 (G82))
- **Centroid CNC12**: yes (CE1 Ch.12)
- **PlanetCNC**: yes (PL1 (index))

### G83 peck drill

- **LinuxCNC**: yes: retract always to R (LC2 #gcode:g83)
- **Tormach PathPilot**: yes (PP1, PP2)
- **grbl**: no (GR1, GR3)
- **grblHAL**: yes (GH1)
- **FluidNC**: no (FN1)
- **Mach3**: yes: Q is the peck step; Q must be above zero. M31 ง10.7.24.4
- **Mach4**: ?
- **UCCNC**: yes (UC1 ง4.1.1)
- **RepRapFirmware**: no (RR1)
- **Marlin**: no (MA4)
- **Masso**: yes: R and Q required (MS1 (G83))
- **Centroid CNC12**: yes (CE1 Ch.12)
- **PlanetCNC**: yes: peck with dwell (PL1 (G83))

### G73 chip break

- **LinuxCNC**: yes: Q per peck (LC2 ง40)
- **Tormach PathPilot**: yes: mill only (PP1, PP2)
- **grbl**: no (GR1, GR3)
- **grblHAL**: yes (GH1)
- **FluidNC**: no (FN1)
- **Mach3**: ?
- **Mach4**: yes: high speed peck drilling. M41 Ch.3
- **UCCNC**: yes: back-off distance is a setting (UC1 ง4.1.1, ง3 (G73 back off))
- **RepRapFirmware**: no (RR1)
- **Marlin**: no (MA4)
- **Masso**: yes: Q required; fixed 1 mm retract between pecks (MS1 (G73))
- **Centroid CNC12**: yes (CE1 Ch.12)
- **PlanetCNC**: yes: H first step, Q peck, E clear distance, D chip break, P pause (PL1 (G73))

### G84 tap

- **LinuxCNC**: yes: G84 floating tap with dwell; G74 left-hand; G33.1 rigid tap needs spindle index (LC2 ง23, #gcode:g84)
- **Tormach PathPilot**: yes: on mill and router per PP2; PP1 shows G84 only in navigation; G33.1 rigid tap is listed (PP1, PP2)
- **grbl**: no (GR1, GR3)
- **grblHAL**: partial: the parser has a G84 cycle; the wiki list does not name it (GH5)
- **FluidNC**: no (FN1)
- **Mach3**: yes: right-hand tapping; speed and feed must be matched by the programmer. M31 ง10.7.24.5
- **Mach4**: yes: G84 right-hand tapping; G84.2 and G84.3 rigid tapping depend on machine and control configuration. M41 Ch.3
- **UCCNC**: yes: rigid peck tapping with K pitch, Q peck, H for left hand; XY plane only (UC1 ง4.1.1 (G84))
- **RepRapFirmware**: no (RR1)
- **Marlin**: no (MA4)
- **Masso**: no: not listed (MS1 (index))
- **Centroid CNC12**: yes: G84 tapping, G74 counter-tapping (CE1 Ch.12)
- **PlanetCNC**: yes: right-hand tapping with optional spindle synchronisation enabled in settings; G74 left-hand (PL1 (G84))

### G85 bore, feed out

- **LinuxCNC**: yes (LC2 #gcode:g85)
- **Tormach PathPilot**: yes (PP1)
- **grbl**: no (GR1, GR3)
- **grblHAL**: partial: in the parser; not in the wiki list (GH5)
- **FluidNC**: no (FN1)
- **Mach3**: ?
- **Mach4**: ?
- **UCCNC**: yes (UC1 ง4.1.1)
- **RepRapFirmware**: no (RR1)
- **Marlin**: no (MA4)
- **Masso**: no (MS1 (index))
- **Centroid CNC12**: yes (CE1 Ch.12)
- **PlanetCNC**: yes (PL1 (index))

### G86 bore, spindle stop

- **LinuxCNC**: yes (LC2 #gcode:g86)
- **Tormach PathPilot**: yes (PP1)
- **grbl**: no (GR1, GR3)
- **grblHAL**: partial: in the parser (spindle stop, rapid out); not in the wiki list (GH5)
- **FluidNC**: no (FN1)
- **Mach3**: ?
- **Mach4**: ?
- **UCCNC**: yes (UC1 ง4.1.1)
- **RepRapFirmware**: no (RR1)
- **Marlin**: no (MA4)
- **Masso**: no (MS1 (index))
- **Centroid CNC12**: no: not in the G-code list (G76 fine bore and G85, G89 are) (CE1 Ch.12)
- **PlanetCNC**: yes (PL1 (index))

### G89 bore with dwell

- **LinuxCNC**: yes (LC2 #gcode:g89)
- **Tormach PathPilot**: yes (PP1)
- **grbl**: no (GR1, GR3)
- **grblHAL**: partial: in the parser; not in the wiki list (GH5)
- **FluidNC**: no (FN1)
- **Mach3**: ?
- **Mach4**: ?
- **UCCNC**: yes (UC1 ง4.1.1)
- **RepRapFirmware**: no (RR1)
- **Marlin**: no (MA4)
- **Masso**: no (MS1 (index))
- **Centroid CNC12**: yes (CE1 Ch.12)
- **PlanetCNC**: yes (PL1 (index))

### G98 and G99 return level

- **LinuxCNC**: yes (LC2 ง61)
- **Tormach PathPilot**: partial: G98 listed; G99 not listed on PP1 (PP1)
- **grbl**: no (GR1, GR3)
- **grblHAL**: yes: G98, G99 (GH1)
- **FluidNC**: no (FN1)
- **Mach3**: yes: G98, G99. M31 ง10.7.29
- **Mach4**: yes: G98 initial point, G99 R point. M41 Ch.2
- **UCCNC**: yes: G98, G99 (UC1 ง4.1.1)
- **RepRapFirmware**: no (RR1 (G98 and G99 are not handled; M98 and M99 are macro calls))
- **Marlin**: no (MA4)
- **Masso**: yes: G98, G99 (MS1 (G98))
- **Centroid CNC12**: yes: G98, G99 (CE1 Ch.12)
- **PlanetCNC**: yes: G98, G99 (PL1 (G98))

### Cutter compensation G41, G42, G40

- **LinuxCNC**: yes: G41, G42, G40, plus G41.1 and G42.1 (dynamic diameter) (LC2 ง25-27)
- **Tormach PathPilot**: yes: G40, G41, G42, G41.1, G42.1 (PP1)
- **grbl**: partial: only G40 is accepted (no effect); G41 and G42 are rejected (GR1, GR3 (case 40))
- **grblHAL**: depends on build option CUTTER_COMP_ENABLE (default off): G41, G42 and G40. G40 always accepted (GH5, GH6 (config.h))
- **FluidNC**: partial: G40 accepted; G41 and G42 not parsed (FN1)
- **Mach3**: yes: G40, G41, G42 with optional D and P; XY plane only. M31 ง10.7.13
- **Mach4**: yes: G40, G41, G42 (chapter 4). M41 Ch.2, Ch.4
- **UCCNC**: yes: G40, G41, G42, with a warning list for invalid entry moves (UC1 ง4.1.1, cutter compensation warnings)
- **RepRapFirmware**: no: G40, G41, G42 not in the dispatcher (RR1)
- **Marlin**: no: there are no G40, G41, G42 pages (MA8)
- **Masso**: yes: G40, G41, G42 with the radius from the tool table (no D word), XY plane with linear lead in and out (MS1 (G41))
- **Centroid CNC12**: yes: G40, G41, G42 (CE1 Ch.12)
- **PlanetCNC**: yes: G40, G41, G42, plus dynamic G41.1 and G42.1; D tool number or P diameter (PL1 (G41))

### Tool change M6 behaviour

- **LinuxCNC**: depends on INI and HAL: M6 uses the last T word; a manual change or an automatic one is configured, with TOOL_CHANGE_POSITION, TOOL_CHANGE_WITH_SPINDLE_ON, TOOL_CHANGE_QUILL_UP and TOOL_CHANGE_AT_G30; length offset not changed by M6 (LC3 ง6, LC5 ง2.15)
- **Tormach PathPilot**: yes: M6 with Txx on the same line or the line before; Tormach strongly recommends G30 before the change and G43 on the M6 line; M6 is mill only (PP2 (Tool change), PP3)
- **grbl**: no: M6 is rejected as an unsupported command; T is accepted and stored (GR1, GR3 (M case))
- **grblHAL**: depends on setting $341 (tool change mode 0 to 4: manual without sender support, manual touch-off, touch-off at G59.3, automatic touch-off, ignore M6) and on the driver and plugins for automatic changers; the sender must support the tool change protocol for modes 1 to 3 (GH2, GH1)
- **FluidNC**: depends on config: M6 is parsed and runs the active spindle's tool_change hook, which uses an ATC section or an m6_macro in the machine config, and sets the current tool directly when neither exists (FN1, FN3)
- **Mach3**: depends on Configure > Logic and macros: M6 runs the M6Start macro, waits for Cycle Start, then runs M6End, or is ignored if configured so. M31 ง10.8.3
- **Mach4**: depends on the profile macro: M6 needs T in the same block or earlier; the work is done by an M6 macro written in Lua (M6.mcs) in the profile. M41 Ch.5 (M06, Custom M Codes)
- **UCCNC**: depends on the setting for M6: ignore M6, stop and wait for the operator, or run the M6 macro (a text file in the profile; M6 T2 selects tool 2) (UC1 ง3 (general settings), ง4 (macros, Tool change M6))
- **RepRapFirmware**: depends on tool setup: T selects a tool and runs the macros tfree, tpre and tpost for it; M6 has no built-in handler (an M-code with no handler looks for a macro file of that number) (RR2 (macro names), RR1)
- **Marlin**: no: M6: T selects a tool (physical or virtual) and the change is controlled by the tool change settings, which are aimed at extruders (MA8 (T page))
- **Masso**: yes: T before M06 (T5 M06); stop the spindle first; the tool numbers are T0 to T118 on G3; M06.1 unloads. How it moves to a change position is set in tool changer settings not read here (MS2 (M06), MS1 (T))
- **Centroid CNC12**: depends on Parameter 6: M6 moves Z to home, stops spindle and coolant, then either commands an automatic tool changer (Parameter 6 set to 1) or prompts the operator and waits for Cycle Start (set to 0); the T word only prompts or selects (CE1 ง13.9, ง11.2.11)
- **PlanetCNC**: depends on the M6 script and tool change settings: M6 sets the tool chosen by T as current, and the procedure can be customised in the M6.gcode script (PL2 (M6))

### Tool length offset G43 H and G49

- **LinuxCNC**: yes: G43 (with or without H), G49 cancels; the offset is not applied by M6 (LC2 ง28, ง31, LC3 ง6)
- **Tormach PathPilot**: yes: G43, G49; the guidelines say to put G43 on the M6 line (PP1, PP2)
- **grbl**: partial: G49 accepted; G43 H is rejected (GR3 (case 43))
- **grblHAL**: depends on tool table support in the driver: G43, G10 L1 L10 L11, G43.2, M61; always G49 (GH1, GH5)
- **FluidNC**: partial: G43.1 and G49 only; G43 H not parsed (FN1 (case 43))
- **Mach3**: yes: G43 H, G44 for negative tables, G49 cancels. M31 ง10.7.14
- **Mach4**: yes: G43 H, G44, G49. M41 Ch.2 (G43/G44)
- **UCCNC**: yes: G43 H, G44 H, G49 (UC1 ง4.1.1 (G43))
- **RepRapFirmware**: no: G43 and G49 not in the dispatcher (RR1)
- **Marlin**: no: G43 and G49 have no pages (MA8)
- **Masso**: no: G43 and G49 are not listed; tool lengths come from the tool table (MS1 (index))
- **Centroid CNC12**: yes: G43 and G44 with the offset number, G49 cancels (G43 H0 also cancels) (CE1 ง12.16 (G43), Ch.12)
- **PlanetCNC**: yes: G43 H (current tool if no H), G44, G49 (PL1 (G43))

### Dynamic tool length G43.1

- **LinuxCNC**: yes (LC2 ง29)
- **Tormach PathPilot**: no: G43.1 is not listed (PP1)
- **grbl**: yes: G43.1 sets a dynamic offset on the Z axis (GR1, GR3)
- **grblHAL**: yes: G43.1 (from grbl) (GH5)
- **FluidNC**: yes: G43.1 (FN1)
- **Mach3**: no: G43.1 is not listed. M31 ง10.7.14
- **Mach4**: no: G43.1 is not listed. M41 Ch.2
- **UCCNC**: no: G43.1 is not listed (UC1 ง4.1.1)
- **RepRapFirmware**: no (RR1)
- **Marlin**: no (MA8)
- **Masso**: no (MS1 (index))
- **Centroid CNC12**: no: G43.1 is not listed (G43.3 and G43.4 are for tilt compensation) (CE1 Ch.12)
- **PlanetCNC**: yes: G43.1 with axis offsets (PL1 (G43.1))

### Work offsets available

- **LinuxCNC**: yes: G54 to G59.3 (nine); G54.1 Pn not documented on the coordinates page (LC2 ง34, LC4)
- **Tormach PathPilot**: yes: G54 to G59.3 (nine) and G54.1 P1 to P500. PP2 (Work offsets) (PP1 lists only G54 to G59)
- **grbl**: partial: G54 to G59 (six); G59.1 to G59.3 are rejected (error 29). G10 L2 and L20 set them (GR1, GR2)
- **grblHAL**: depends on COMPATIBILITY_LEVEL (build option, default 0): G54 to G59 always; G59.1 to G59.3 at levels 0 and 1 only (GH3, GH4)
- **FluidNC**: yes: G54 to G59 and G59.1 to G59.3; G59.4 and up rejected (FN1 (case 59))
- **Mach3**: yes: G54 to G59 (six) and G59 P1 to P254. M31 ง10.7.18
- **Mach4**: yes: G54 to G59 and G54.1 P1 to P248 (G59 P7 and up are the legacy form). M41 Ch.2 (G54.1)
- **UCCNC**: partial: G54 to G59 (six); no G59.1 to G59.3 or G54.1 listed (UC1 ง4.1.1)
- **RepRapFirmware**: yes: G54 to G59.3 (nine coordinate systems) (RR1 (case 54 to 59), RR4)
- **Marlin**: depends on build option CNC_COORDINATE_SYSTEMS: G54 to G59.3 (nine) (MA3)
- **Masso**: yes: G54 to G59 and G54.1 P1 to P100 on G3 (106 in all) (MS1 (G54 to G59, G54.1))
- **Centroid CNC12**: yes: G54 to G59 (six), and E1 to E18 select up to 18 coordinate systems; G54.1 is not listed (CE1 ง11.2.2, ง12.22 (G54 to G59))
- **PlanetCNC**: yes: G54 to G59.3 and G54.1 P (the page example uses P500) (PL1 (G54.1, index))

### Machine coordinate moves G53

- **LinuxCNC**: yes: non-modal, with G0 or G1 (LC2 ง33, LC4)
- **Tormach PathPilot**: yes (PP1)
- **grbl**: yes (GR1)
- **grblHAL**: yes (GH5)
- **FluidNC**: yes (FN1)
- **Mach3**: yes: with G0 or G1; error under cutter compensation. M31 ง10.7.17
- **Mach4**: ?
- **UCCNC**: yes: needs G0 or G1 active (UC1 ง4.1.1 (G53))
- **RepRapFirmware**: yes (RR1 (case 53))
- **Marlin**: depends on build option CNC_COORDINATE_SYSTEMS: G53 as a modifier or alone (MA3)
- **Masso**: yes: non-modal, with G0 or G1 (MS1 (G53))
- **Centroid CNC12**: yes: rapid position in machine coordinates (CE1 Ch.12)
- **PlanetCNC**: yes: machine coordinate system (PL1 (index))

### Park and home G28, G30

- **LinuxCNC**: yes: G28 and G30 go to stored positions; G28.1 and G30.1 store them; error if cutter compensation is on (LC2 ง20, ง21)
- **Tormach PathPilot**: yes: G28, G30, G28.1; Tormach says G30 goes to a preset tool change position (PP1, PP2)
- **grbl**: yes: G28, G30, G28.1, G30.1 (GR1)
- **grblHAL**: yes: G28, G30, G28.1, G30.1 as grbl (GH5)
- **FluidNC**: yes: G28, G30, G28.1, G30.1 (FN1)
- **Mach3**: yes: G28 and G30 go to the home position (parameters 5161 to 5166) through the programmed point; G28.1 references axes. M31 ง10.7.10, ง10.7.11
- **Mach4**: yes: G28 via an intermediate point, G30 for second, third and fourth positions. M41 Ch.2
- **UCCNC**: yes: G28 via an intermediate point to the set home coordinates; G28.1 sets it. G30 not listed (UC1 ง4.1.1 (G28))
- **RepRapFirmware**: partial: G28 is homing, not a stored home; G30 is probe-point setting, not a second home (RR1 (case 28, 30))
- **Marlin**: no: G28 is homing; no G30 home (MA8)
- **Masso**: yes: G28 returns to machine home (machine homed first); G30 goes to a parking position set on the F4 screen, and its move order changed at software 6.00 (MS1 (G28, G30))
- **Centroid CNC12**: yes: G28 reference point, G30 secondary reference point; G29 returns from it (CE1 ง12.11, ง12.13)
- **PlanetCNC**: yes: G28 goes to home position 1 and G30 to home 2; G28.1 and G30.1 set them (PL1 (G28, index))

### Spindle M3, M4, M5 and S

- **LinuxCNC**: yes: M3, M4, M5, S (LC3 ง5)
- **Tormach PathPilot**: yes: M3, M4, M5, S in RPM (PP2, PP3)
- **grbl**: yes: M3, M4, M5, S; M3 without PWM-capable hardware depends on the build (GR1, GR3)
- **grblHAL**: yes: M3, M4, M5, S; extra spindles and sync by plugins (GH5)
- **FluidNC**: yes: M3, M5; M4 only if the spindle can reverse or laser mode is on (FN1)
- **Mach3**: yes: M3, M4, M5, S; PWM or step and direction spindles use S, on/off spindles use gearing. M31 ง10.8.2, ง10.10.2
- **Mach4**: yes: M3, M4, M5, S; last S used if none given. M41 Ch.5
- **UCCNC**: yes: M3, M4, M5 as macros; S in RPM (UC1 ง4 (macros))
- **RepRapFirmware**: yes: M3, M4, M5 with S and optional P for spindle number once M453 has defined spindles (RR1 (case 3 to 5))
- **Marlin**: depends on build option SPINDLE_FEATURE: M3, M4, M5 with S (or O) (MA7, MA6)
- **Masso**: yes: M3, M4, M5, S in RPM; last S is used if omitted (MS2 (M03, M04), MS1 (S))
- **Centroid CNC12**: yes: M3, M4, M5 via the PLC; S is scaled by the maximum spindle speed when a VFD is used (CE1 ง13.6 to ง13.8, ง11.2.10)
- **PlanetCNC**: yes: M3, M4, M5 with S; M3 can be customised in the M3.gcode script; G96 and G97 for surface speed (PL2 (M3), PL1)

### Spindle speed range and start behaviour

- **LinuxCNC**: depends on INI [SPINDLE_n] MIN_FORWARD_VELOCITY and MAX_FORWARD_VELOCITY (commands are raised or limited); start delay not documented in G-code pages (LC5 ง2.14)
- **Tormach PathPilot**: not documented
- **grbl**: yes: $30 maximum RPM and $31 minimum RPM; handling of out-of-range S not described. Start delay: not documented (GR2 (Spindle speed))
- **grblHAL**: yes: settings $30 and $31 as grbl; start delay: depends on driver or plugin setting, not documented here (GH7)
- **FluidNC**: depends on spindle config (speed map, min and max RPM, spinup and spindown delays are config keys); exact keys not checked against a maintained doc (FN4)
- **Mach3**: depends on configuration (pulley and PWM setup); not in the code reference. Start delay: not documented in chapter 10. M31 ง10.8.2
- **Mach4**: not documented
- **UCCNC**: depends on spindle setup: pulley slots (up to 15, M215 P selects one) give the accepted minimum and maximum S; PWM and step spindle ranges follow their setup. Start delay: not documented in the pages read (UC1 ง2 (spindle pulleys))
- **RepRapFirmware**: depends on M453 spindle setup (speed limits and PWM are set there); start delay: not documented in the source read (RR1 (case 453))
- **Marlin**: depends on SPEED_POWER_MIN, SPEED_POWER_MAX and SPEED_POWER_STARTUP; example defaults 5000 to 30000 RPM, S is clamped to that range; start delay: not documented (MA6)
- **Masso**: not documented
- **Centroid CNC12**: depends on parameters: maximum spindle speed and spindle ramp settings; exact keys not read (CE1 ง11.2.10, Ch.15)
- **PlanetCNC**: not documented

### Coolant M7, M8, M9 and air

- **LinuxCNC**: yes: M7 mist, M8 flood, M9 off; air not documented; outputs must be wired in HAL (LC3 ง7)
- **Tormach PathPilot**: yes: M7 (mill and router only), M8, M9; air blast not documented (PP2, PP3)
- **grbl**: depends on build option: M8 flood and M9 always; M7 mist only when the firmware is built with it (option code M reported in the OPT report). No air (GR2 (OPT field), GR3 (ENABLE_M7))
- **grblHAL**: depends on driver: M7 mist, M8 flood, M9; M7 is flagged on in the parser capabilities; air not documented (GH5)
- **FluidNC**: depends on config: M7 mist and M8 flood only act if the machine config defines that coolant pin; M7.1 and M8.1 also parsed; air not documented (FN1)
- **Mach3**: ?
- **Mach4**: yes: M7 mist, M8 flood, M9 all off; air not documented. M41 Ch.5
- **UCCNC**: yes: M7 mist, M8 flood, M9 all off; air not documented (UC1 ง4 (Coolant Control))
- **RepRapFirmware**: no: M7, M8, M9 are not built in; coolant is a pin or fan switched with M42 or M106, or a user macro (RR1 (case 42, 106))
- **Marlin**: depends on build option COOLANT_CONTROL: M7 mist, M8 flood, M9 off; M8 and M9 also switch air assist (AIR_ASSIST) when enabled (MA6, MA7)
- **Masso**: yes: M7 mist and M8 flood each need an output assigned in setup; M9 off; M8 and M9 have laser air-assist variants; air for milling not documented (MS2 (M07, M08))
- **Centroid CNC12**: yes: M7 mist, M8 flood, M9 off; M39 air drill is separate; air blast not documented as coolant (CE1 ง13.10 to ง13.12, ง13.22)
- **PlanetCNC**: yes: M7 mist, M8 flood, M9 both off; M17 and M18 are also listed; air not documented (PL2 (M7 to M9))

### Optional stop M1 and stop M0

- **LinuxCNC**: yes: M0 always pauses; M1 pauses only when the optional-stop switch is on (LC3 ง2)
- **Tormach PathPilot**: yes: M0, M1 (PP2, PP3)
- **grbl**: partial: M0 pause is accepted; M1 is accepted and ignored (GR3 (M case))
- **grblHAL**: yes: M0 pause; M1 pauses only if the optional stop is enabled (control signal or sender flag) (GH5 (M1 case))
- **FluidNC**: partial: M0 pause; M1 accepted and ignored (optional stop not supported) (FN1)
- **Mach3**: yes: M0 always; M1 only if the optional stop switch is on. M31 ง10.8.1
- **Mach4**: yes: M0 mandatory (spindle also stops), M1 optional. M41 Ch.5
- **UCCNC**: yes: M0, M1 and M60 all stop the program (M1 is not conditional on an optional-stop switch) (UC1 ง4 (Program stop))
- **RepRapFirmware**: partial: M0 stops, M1 is sleep and not an optional stop, M2 stops (RR1 (case 0 to 2))
- **Marlin**: partial: M0 pauses and waits; M1 is a deprecated alias of M0, so it always stops (MA5)
- **Masso**: yes: M0 always; M1 only when Optional Stop is switched on (MS2 (M00, M01))
- **Centroid CNC12**: yes: M0 stops for operator; M1 pauses only if optional stops are turned on (CE1 ง13.3, ง13.4)
- **PlanetCNC**: yes: M0 pause; M1 pause only if Optional Pause is enabled (PL2 (M0, M1))

### Program end M2, M30

- **LinuxCNC**: yes: M2 and M30 end the program and reset modal state (LC3 ง3)
- **Tormach PathPilot**: yes: M2, M30 (PP2, PP3)
- **grbl**: yes: M2, M30 end and reset (GR1, GR3)
- **grblHAL**: yes: M2, M30 (and M60) (GH5)
- **FluidNC**: yes: M2, M30 (FN1)
- **Mach3**: yes: M2 (stay on the M2 line) and M30 (rewind); reset effects depend on Configure > Logic. M31 ง10.8.1
- **Mach4**: yes: M2 (no rewind) and M30 (rewind), both reset defaults. M41 Ch.5
- **UCCNC**: yes: M2 end; M30 end and rewind (UC1 ง4)
- **RepRapFirmware**: partial: M2 stops the job; M30 is not a program end here (it deletes a file) (RR1 (case 2, case 30))
- **Marlin**: no: M2 not listed and M30 deletes an SD card file (MA7)
- **Masso**: yes: M2 ends without rewind; M30 rewinds and takes an L repeat count (MS2 (M02, M30))
- **Centroid CNC12**: partial: M30 is posted at the end of a program and by default does nothing; M2 restarts the program from the first line after moving Z home (CE1 ง13.19, ง13.5)
- **PlanetCNC**: yes: M2 and M30 (PL2)

### Program start and end: percent, O number

- **LinuxCNC**: yes: percent lines are optional (a program ends at M2/M30 or a pair of percent lines); O words are flow control and subroutines (LC1 ง21, ง2.3.2)
- **Tormach PathPilot**: partial: Tormach says not to use percent signs at the program start or end; O words are used for subprograms (PP2 (Comments, line numbers, program numbers))
- **grbl**: no: percent lines are not accepted (the parser expects a letter); no O words (GR3, GR4)
- **grblHAL**: no: percent handling in the parser source; O words only via NGC expressions and macros (build option) (GH5, GH6, GH1)
- **FluidNC**: not documented: (a percent character is handled inside comments for message formatting only)
- **Mach3**: partial: a line starting with % is a comment; O is a subroutine label (1 to 5 digits). M31 ง10.5.5, ง10.5.2
- **Mach4**: partial: a final % after M30 is suggested only so the last line has an end of block; O numbers label subprograms. M41 Ch.1 (Format), Ch.5 (M98)
- **UCCNC**: not documented
- **RepRapFirmware**: not documented
- **Marlin**: not documented
- **Masso**: not documented
- **Centroid CNC12**: partial: no percent lines described; O is a program number, and numbers 9100 to 9999 extract subprograms (CE1 ง11.2.6)
- **PlanetCNC**: not documented

### Line numbers N

- **LinuxCNC**: yes: optional N, may have a decimal part (LC1 ง2.2)
- **Tormach PathPilot**: not documented: on PP2
- **grbl**: yes: N from 1 to 9999999 (error 27 otherwise) (GR2 (Line numbers))
- **grblHAL**: yes: N words parsed (GH5)
- **FluidNC**: not documented: in the parser pages checked
- **Mach3**: yes: N, 0 to 99999, at most five digits. M31 ง10.5.1
- **Mach4**: yes: N sequence numbers. M41 Ch.1 (Glossary)
- **UCCNC**: not documented
- **RepRapFirmware**: yes: N word parsed (and checksums) (RR3)
- **Marlin**: not documented
- **Masso**: yes: N is optional and has no effect on execution (MS1 (N))
- **Centroid CNC12**: yes: N block numbers are optional (CE1 ง11.2.5)
- **PlanetCNC**: not documented

### Maximum line length

- **LinuxCNC**: yes: 256 characters (LC1 ง2)
- **Tormach PathPilot**: not documented
- **grbl**: yes: 80 characters by default (LINE_BUFFER_SIZE, a build option), error 11 when exceeded (GR5, GR2)
- **grblHAL**: yes: 256 characters plus terminator by default (build option) (GH6 (protocol.h))
- **FluidNC**: yes: 256-character line buffer (FN2)
- **Mach3**: yes: 256 characters. M31 ง10.5
- **Mach4**: not documented
- **UCCNC**: not documented
- **RepRapFirmware**: not documented
- **Marlin**: not documented
- **Masso**: not documented
- **Centroid CNC12**: not documented
- **PlanetCNC**: not documented

### Comment styles

- **LinuxCNC**: yes: parentheses, and semicolon to end of line; only the last comment on a line is used (LC1 ง2.3.3, ง14)
- **Tormach PathPilot**: not documented: on PP2 (semicolon must not be used as an end-of-block character)
- **grbl**: yes: parentheses and semicolon to end of line; both removed before parsing (GR4)
- **grblHAL**: yes: parentheses and semicolon (GH5 (protocol.c, source repository))
- **FluidNC**: yes: parentheses and semicolon to end of line; text in parentheses can be shown as a message (FN1)
- **Mach3**: yes: parentheses, and // to end of line; (MSG, text) shows a message; only the last comment on a line is used. M31 ง10.5.5, ง10.5.6
- **Mach4**: partial: parentheses comments appear in examples; semicolon not documented. M41 Ch.5 (examples)
- **UCCNC**: partial: round brackets are mentioned only inside expressions; program comments not described in the pages read
- **RepRapFirmware**: yes: semicolon to end of line, and parentheses (RR3)
- **Marlin**: yes: semicolon to end of line (MA8 (G-code overview, Comments))
- **Masso**: yes: parentheses only (no nesting); semicolon not documented (MS1 (Comments))
- **Centroid CNC12**: yes: a colon as the first character makes a visible comment line shown on screen; a semicolon starts an internal comment; parentheses are not described (CE1 ง11.2.12, ง11.2.13)
- **PlanetCNC**: not documented

### Allowed characters

- **LinuxCNC**: partial: letters (any case), digits, signs, one decimal point, whitespace and the comment and structure symbols; other input is an error (LC1 ง2)
- **Tormach PathPilot**: not documented
- **grbl**: partial: letters are upper-cased, spaces and comments removed; each word must be a letter and a number (GR2, GR4)
- **grblHAL**: not documented: (letters are upper-cased and comments stripped as in grbl)
- **FluidNC**: not documented
- **Mach3**: partial: case-insensitive outside comments; spaces and tabs allowed anywhere outside comments; anything not allowed is an error or ignored line; slash block delete. M31 ง10.5
- **Mach4**: not documented
- **UCCNC**: not documented
- **RepRapFirmware**: not documented
- **Marlin**: not documented
- **Masso**: partial: a line that cannot be run (unsupported command, bad syntax, hidden or unprintable characters) is skipped whole, with no stop (MS1 (Invalid Gcode))
- **Centroid CNC12**: not documented
- **PlanetCNC**: not documented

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

- **GR1**: https://github.com/gnea/grbl/wiki/Grbl-v1.1-Commands
- **GR2**: https://github.com/gnea/grbl/wiki/Grbl-v1.1-Interface
- **GR3**: https://github.com/gnea/grbl/blob/master/grbl/gcode.c (source repository, parser)
- **GR4**: https://github.com/gnea/grbl/blob/master/grbl/protocol.c (source repository, line reader)
- **GR6**: https://github.com/gnea/grbl/blob/master/grbl/motion_control.c (source repository, arc routine)
- **GR5**: https://github.com/gnea/grbl/blob/master/grbl/protocol.h (source repository, LINE_BUFFER_SIZE)

### grblHAL

- **GH1**: https://github.com/grblHAL/core/wiki/Additional-G--and-M-codes
- **GH2**: https://github.com/grblHAL/core/wiki/Manual,-semi-automatic-and-automatic-tool-change
- **GH3**: https://github.com/grblHAL/core/wiki/Compatibility-level
- **GH4**: https://github.com/grblHAL/core/wiki/Changes-from-grbl-1.1
- **GH5**: https://github.com/grblHAL/core/blob/master/gcode.c (source repository, parser, build 20261129)
- **GH6**: https://github.com/grblHAL/core/blob/master/config.h and protocol.h (source repository)
- **GH7**: https://github.com/grblHAL/core/wiki/Additional-or-extended-settings

### FluidNC

- **FN1**: https://github.com/bdring/FluidNC/blob/main/FluidNC/src/GCode.cpp (source repository, parser; checked at the November 2026 tip)
- **FN2**: https://github.com/bdring/FluidNC/blob/main/FluidNC/src/Protocol.h (source repository, LINE_BUFFER_SIZE)
- **FN3**: https://github.com/bdring/FluidNC/blob/main/FluidNC/src/Spindles/Spindle.h (source repository, tool change hooks)
- **FN4**: https://github.com/bdring/FluidNC/wiki (project wiki; the maintained wiki at wiki.fluidnc.com could not be reached when this table was written)

### Mach3

- **M31**: https://www.machsupport.com/wp-content/uploads/2013/02/Mach3Mill_1.84.pdf (Using Mach3Mill, release 1.84, chapter 10 G and M-code reference)

### Mach4

- **M41**: https://www.machsupport.com/wp-content/uploads/2014/05/Mach4%20Mill%20GCode%20Manual.pdf (Mach4 CNC Controller Mill Programming Guide, version 1.0, 2014)

### UCCNC

- **UC1**: http://www.cncdrive.com/UCCNC/UCCNC_usersmanual.pdf (UCCNC software installation and user's guide, manual 1.0047 for software 1.2113)

### RepRapFirmware

- **RR1**: https://github.com/Duet3D/RepRapFirmware/blob/main/src/GCodes/GCodes2.cpp (source repository, G and M code dispatch; checked at the November 2026 tip)
- **RR2**: https://github.com/Duet3D/RepRapFirmware/blob/main/src/GCodes/GCodes.cpp (source repository, arc moves, dwell, tool change macro names)
- **RR3**: https://github.com/Duet3D/RepRapFirmware/blob/main/src/GCodes/GCodeBuffer/StringParser.cpp (source repository, line parser)
- **RR4**: https://github.com/Duet3D/RepRapFirmware/blob/main/src/RepRapFirmware.h (source repository, NumCoordinateSystems)
- **RR5**: https://docs.duet3d.com/en/User_manual/Reference/Gcodes (the Duet G-code dictionary; its page could not be read by the tools used, so the cells cite the firmware source instead)

### Marlin

- **MA1**: https://marlinfw.org/docs/gcode/G002-G003.html (arcs, workspace planes, I J and R forms)
- **MA2**: https://marlinfw.org/docs/gcode/G004.html (dwell)
- **MA3**: https://marlinfw.org/docs/gcode/G054-G059.html and https://marlinfw.org/docs/gcode/G053.html (workspaces, machine coordinates)
- **MA4**: https://marlinfw.org/docs/gcode/G080.html (motion mode; no canned cycles)
- **MA5**: https://marlinfw.org/docs/gcode/M000-M001.html (M0 and M1)
- **MA6**: https://marlinfw.org/docs/features/laser_spindle.html (spindle speed range, coolant, air assist)
- **MA7**: https://marlinfw.org/docs/gcode/M003.html, M004.html, M005.html, M007-M009.html, M030.html (spindle, coolant, SD file delete)
- **MA8**: https://marlinfw.org/docs/gcode/index.html (G-code overview: comments) and https://marlinfw.org/docs/gcode/G020.html, G021.html, G017-G019.html, T.html

### Masso

- **MS1**: https://docs.masso.com.au/supported-g-codes (index and the per-code pages under it: g02, g04, g10, g28, g30, g41, g53, g54-to-g59, g54.1, g73, g81, g82, g83, g93, g98, g20, t-tool-number, s-speed, f-feed-rate, n-number, comments, invalid-gcodes)
- **MS2**: https://docs.masso.com.au/supported-m-codes (per-code pages under it: m00, m01, m02, m03, m04, m06-tool-change, m07, m08, m09, m30, m98-and-m99)

### Centroid CNC12

- **CE1**: https://www.centroidcnc.com/centroid_diy/downloads/operator_manuals/centroid-cnc12-mill-operator-manual.pdf (CNC12 Mill Operator's Manual, CNC12 V.5.42 and later; models Acorn, AcornSix, Hickory, Oak, Allin1DC, MPU11, M400, M39). Chapter 11 (program codes), chapter 12 (G-codes), chapter 13 (M-codes), chapter 15 (parameters)

### PlanetCNC

- **PL1**: https://cnc.zone/gcode/gcodes/gcodes (PlanetCNC G-code reference index and the per-code pages under it: g02, g04, g28, g41, g43, g43.1, g54.1, g64, g73, g81, g83, g84, g93, g98)
- **PL2**: https://cnc.zone/gcode/mcodes/mcode-m6 and the other m-code pages under https://cnc.zone/gcode/mcodes/ (M0, M1, M2, M3, M6, M7, M8, M9, M30)
- **PL3**: https://cnc.zone/gcode/order_of_execution (order of execution and modal groups)

