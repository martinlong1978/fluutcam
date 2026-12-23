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
record how many axes each controller supports and whether A can be rotary: stock grbl
1.1 has three axes only.


## The table

### Machine

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Axes supported; can A be rotary | yes LC1,LC5 | partial PP2,PP5 | partial GR2,GR3 | depends on build GH6,GH4 | depends on machine config FN1,FN4 | yes MX3,MX3b | yes MX4,MX5 | yes UC1 | depends on configuration RR1,RR5 | depends on firmware build MA1,MA9 | partial MS1 | partial CE1 | yes PL6 |
| Units words G20 / G21 | yes LC2,LC5 | yes PP1,PP2 | yes GR1,GR3 | yes GH5 | yes FN1 | yes MX3 | yes MX4 | no UC1,UC2 | yes RR5,RR1 | depends on build option INCH_MODE_SUPPORT MA8 | yes MS1 | yes CE1 | yes PL1 |
| Number format (decimals, leading zeros, case) | partial LC1 | not documented | not documented | not documented | not documented | partial MX3 | partial MX4 | not documented | not documented | not documented | not documented | partial CE1 | not documented |

### Motion

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Arcs G2/G3 in XY (G17) | yes LC2 | yes PP1 | yes GR1,GR2 | yes GH5 | yes FN1 | yes MX3 | yes MX4 | yes UC1 | yes RR5,RR1 | depends on build option ARC_SUPPORT MA1,MA9 | yes MS1 | yes CE1 | yes PL1 |
| Arcs in XZ and YZ (G18, G19) | yes LC2 | yes PP1 | yes GR1 | yes GH5 | yes FN1 | yes MX3 | yes MX4 | yes UC1 | yes RR1,RR2 | depends on build option CNC_WORKSPACE_PLANES MA1,MA8 | partial MS1 | yes CE1 | yes PL1 |
| Arc centre forms (IJK incremental, R) | yes LC2 | partial PP1,PP2 | yes GR2 | yes GH4,GH5 | yes FN1 | yes MX3 | yes MX4 | yes UC1 | yes RR2 | yes MA1 | partial MS1 | yes CE1 | yes PL1 |
| Arc centre IJK absolute (G90.1) | yes LC2 | partial PP2 | no GR3,GR1 | no GH5 | no FN1 | depends on IJ mode setting MX3 | yes MX4 | no UC1 | no RR1 | not documented | no MS1 | depends on parameter 2 bit 0 CE1 | yes PL1,PL3 |
| Helix (arc plus linear axis) | yes LC2 | partial PP2 | yes GR6 | yes GH1,GH5 | yes FN1 | yes MX3 | yes MX4 | yes UC1 | yes RR1 | yes MA1 | yes MS1 | yes CE1 | yes PL1 |
| Inverse time feed G93 | yes LC2 | yes PP1 | yes GR1,GR3 | yes GH1,GH5 | yes FN1 | yes MX3 | yes MX4 | yes UC1 | yes RR5 | no MA8 | yes MS1 | yes CE1 | yes PL1 |
| Units per minute feed G94 and feed limits | yes LC2,LC5 | yes PP1,PP2 | yes GR2 | yes GH5,GH7 | yes FN1,FN4 | yes MX3 | yes MX4 | yes UC1 | yes RR1 | not documented | yes MS1 | yes CE1 | yes PL1,PL3 |
| Path control G61, G61.1, G64 (P, Q) | yes LC2 | yes PP1,PP2 | partial GR3 | partial GH5,GH6 | partial FN1 | partial MX3 | partial MX4 | yes UC1 | no RR6 | no MA3 | no MS1 | partial CE1 | yes PL1,PL3 |
| Dwell G4 (word and units) | yes LC2 | yes PP1 | yes GR2 | yes GH4,GH5 | yes FN1 | depends on "G04 Dwell param in Milliseconds" MX3 | yes MX4,MX5 | depends on a general setting UC1 | yes RR5,RR2 | yes MA2 | yes MS1 | yes CE1 | yes PL1 |

### Cycles

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| G81 drill | yes LC2 | yes PP1,PP2 | no GR1,GR3 | yes GH1 | no FN1 | yes MX3 | yes MX4 | yes UC1 | no RR1 | no MA4 | yes MS1 | yes CE1 | yes PL1 |
| G82 drill with dwell | yes LC2 | yes PP1,PP2 | no GR1,GR3 | yes GH1 | no FN1 | yes MX3 | partial MX4 | yes UC1 | no RR1 | no MA4 | yes MS1 | yes CE1 | yes PL1 |
| G83 peck drill | yes LC2 | yes PP1,PP2 | no GR1,GR3 | yes GH1 | no FN1 | yes MX3 | yes MX4 | yes UC1 | no RR1 | no MA4 | yes MS1 | yes CE1 | yes PL1 |
| G73 chip break | yes LC2 | yes PP1,PP2 | no GR1,GR3 | yes GH1 | no FN1 | yes MX3 | yes MX4 | yes UC1 | no RR1 | no MA4 | yes MS1 | yes CE1 | yes PL1 |
| G84 tap | yes LC2 | yes PP1,PP2 | no GR1,GR3 | partial GH5 | no FN1 | yes MX3 | yes MX4 | yes UC1 | no RR1 | no MA4 | no MS1 | yes CE1 | yes PL1 |
| G85 bore, feed out | yes LC2 | yes PP1 | no GR1,GR3 | partial GH5 | no FN1 | yes MX3 | yes MX4 | yes UC1 | no RR1 | no MA4 | no MS1 | yes CE1 | yes PL1 |
| G86 bore, spindle stop | yes LC2 | partial PP1,PP4 | no GR1,GR3 | partial GH5 | no FN1 | yes MX3 | partial MX4,MX5 | yes UC1 | no RR1 | no MA4 | no MS1 | no CE1 | yes PL1 |
| G89 bore with dwell | yes LC2 | yes PP1 | no GR1,GR3 | partial GH5 | no FN1 | yes MX3 | yes MX4 | yes UC1 | no RR1 | no MA4 | no MS1 | yes CE1 | yes PL1 |
| G98 and G99 return level | yes LC2 | yes PP4 | no GR1,GR3 | yes GH1 | no FN1 | yes MX3 | yes MX4 | yes UC1 | no RR1 | no MA4 | yes MS1 | yes CE1 | yes PL1 |

### Compensation

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Cutter compensation G41, G42, G40 | yes LC2 | yes PP1 | partial GR1,GR3 | depends on build option CUTTER_COMP_ENABLE GH5,GH6 | partial FN1 | yes MX3 | yes MX4 | yes UC1 | no RR1 | no MA8 | yes MS1 | yes CE1 | yes PL1 |

### Tool

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Tool change M6 behaviour | depends on INI and HAL LC3,LC5 | yes PP2,PP3 | no GR1,GR3 | depends on setting $341 GH2,GH1 | depends on config FN1,FN3 | depends on Configure > Logic and macros MX3 | depends on the profile macro MX4,MX5 | depends on the setting for M6 UC1 | depends on tool setup RR5,RR6 | no MA8 | yes MS2,MS1 | depends on Parameter 6 CE1 | depends on the M6 script and tool change settings PL2 |
| Tool length offset G43 H and G49 | yes LC2,LC3 | yes PP1,PP2 | partial GR3 | depends on tool table support in the driver GH1,GH5 | partial FN1 | yes MX3 | yes MX4 | yes UC1 | no RR6 | no MA8 | no MS1 | yes CE1 | yes PL1 |
| Dynamic tool length G43.1 | yes LC2 | no PP1 | yes GR1,GR3 | yes GH5 | yes FN1 | no MX3 | no MX4 | no UC1 | no RR1 | no MA8 | no MS1 | no CE1 | yes PL1 |

### Offsets

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Work offsets available | yes LC2,LC4 | yes PP1 | partial GR1,GR2 | depends on COMPATIBILITY_LEVEL GH3,GH4 | yes FN1 | yes MX3 | yes MX4 | partial UC1 | yes RR5,RR4 | depends on build option CNC_COORDINATE_SYSTEMS MA3 | yes MS1 | yes CE1 | yes PL1 |
| Machine coordinate moves G53 | yes LC2,LC4 | yes PP1 | yes GR1 | yes GH5 | yes FN1 | yes MX3 | yes MX4 | yes UC1 | yes RR5 | depends on build option CNC_COORDINATE_SYSTEMS MA3 | yes MS1 | yes CE1 | yes PL1 |
| Park and home G28, G30 | yes LC2 | yes PP1,PP2 | yes GR1 | yes GH5 | yes FN1 | yes MX3 | yes MX4 | yes UC1 | partial RR5 | no MA8 | yes MS1 | yes CE1 | yes PL1 |

### Spindle

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Spindle M3, M4, M5 and S | yes LC3 | yes PP2,PP3 | yes GR1,GR3 | yes GH5 | yes FN1 | yes MX3 | yes MX4 | yes UC1 | yes RR5,RR1 | depends on build option SPINDLE_FEATURE MA7,MA6 | yes MS2,MS1 | yes CE1 | yes PL2,PL1 |
| Spindle speed range and start behaviour | depends on INI [SPINDLE_n] MIN_FORWARD_VELOCITY and MAX_ LC5 | not documented | yes GR2 | yes GH7 | depends on spindle config FN4 | depends on configuration MX3 | not documented | depends on spindle setup UC1 | depends on M453 spindle setup RR1 | depends on SPEED_POWER_MIN MA6 | not documented | depends on parameters CE1 | not documented |

### Coolant

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Coolant M7, M8, M9 and air | yes LC3 | yes PP2,PP3 | depends on build option GR2,GR3 | depends on driver GH5 | depends on config FN1 | partial MX3 | yes MX4 | yes UC1 | no RR5,RR6 | depends on build option COOLANT_CONTROL MA6,MA7 | yes MS2 | yes CE1 | yes PL2 |

### Program

| Capability | LinuxCNC 2.9 | Tormach PathPilot docs as of Nov 2026 | grbl 1.1 (repository master) | grblHAL core build 20261129 | FluidNC main, Nov 2026 | Mach3 Mill manual R1.84 | Mach4 Mill guide 1.0 | UCCNC manual 1.0047, software 1.2113 | RepRapFirmware 3.x main, Nov 2026 | Marlin 2.1.x docs, Nov 2026 | Masso G3 docs as of Nov 2026 | Centroid CNC12 5.42+ (Acorn, Hickory, Oak) | PlanetCNC TNG docs as of Nov 2026 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Optional stop M1 and stop M0 | yes LC3 | yes PP2,PP3 | partial GR3 | yes GH5 | partial FN1 | yes MX3 | yes MX4 | yes UC1 | partial RR5 | partial MA5,MA9 | yes MS2 | yes CE1 | yes PL2 |
| Program end M2, M30 | yes LC3 | yes PP2,PP3 | yes GR1,GR3 | yes GH5 | yes FN1 | yes MX3 | yes MX4 | yes UC1 | partial RR5 | no MA7 | yes MS2 | partial CE1 | yes PL2 |
| Program start and end: percent, O number | yes LC1 | partial PP2 | no GR3,GR4 | no GH5,GH6,GH1 | not documented | partial MX3 | partial MX4 | not documented | not documented | not documented | not documented | partial CE1 | not documented |
| Line numbers N | yes LC1 | yes PP4 | yes GR2 | yes GH5 | not documented | yes MX3 | yes MX4 | not documented | yes RR5,RR3 | partial MA9 | yes MS1 | yes CE1 | not documented |
| Maximum line length | yes LC1 | yes PP4 | yes GR5,GR2 | yes GH6 | yes FN2 | yes MX3 | not documented | not documented | yes RR5 | depends on build option MAX_CMD_SIZE MA9 | not documented | not documented | not documented |
| Comment styles | yes LC1 | yes PP4 | yes GR4 | yes GH5 | yes FN1 | yes MX3 | partial MX4 | partial UC1 | yes RR5,RR3 | yes MA8,MA9 | yes MS1 | yes CE1 | partial PL5 |
| Allowed characters | partial LC1 | not documented | partial GR2,GR4 | not documented | not documented | partial MX3 | not documented | not documented | not documented | not documented | partial MS1 | not documented | not documented |

## Cell notes

The detail behind each cell, by capability. The source ids are listed in the Sources section.

### Axes supported; can A be rotary

- **LinuxCNC**: yes: up to 9 (X Y Z A B C U V W); each axis is linear or angular by INI, so A can be rotary (LC1 §2.3, LC5 §2.10, §2.12)
- **Tormach PathPilot**: partial: X Y Z A listed as axis words; rotary feed in degrees per minute (PP2 (Axes)). The 4th axis is an A axis that is switched on in PathPilot (PP5)
- **grbl**: partial: X Y Z only in stock firmware; A and B words are not parsed (GR2 (Axes), GR3)
- **grblHAL**: depends on build: N_AXIS defaults to 3 and can be raised to 6 (A B C); an axis can be set rotary (GH6 (config.h), GH4)
- **FluidNC**: depends on machine config: axes X Y Z and A B C (up to the firmware axis limit) are configured in the machine file; A rotary by config (FN1, FN4)
- **Mach3**: yes: X Y Z A B C (U V W are synonyms for A B C); which are rotary is set in configuration (MX3 §10.7). An axis must be ticked under Angular properties, or G20 and G21 scale it. "Rot 360 rollover" counts it modulo 360, and "Ang Short Rot on G0" makes G0 take the short way (MX3b §5.6.6)
- **Mach4**: yes: X Y Z A B C words; rotary behaviour, such as a rollover, set in the machine profile (not described in the guides) (MX4 and MX5 Ch.2 (note on rotational moves))
- **UCCNC**: yes: six axes X Y Z A B C; A, B and C can be set to rotary in the axis setup, which leaves them out of the feed along the path. "Roll over on 360°" counts the axis from 0 to 360 and always takes the shorter way (UC1 §2 (axis settings), §4.1.1)
- **RepRapFirmware**: depends on configuration: axes X Y Z, and more made with M584 in config.g. A, B, C and D are rotational by default (R1 or S1 says otherwise), in degrees (RR1 (case 453), RR5 (M584))
- **Marlin**: depends on firmware build: X Y Z plus extra named axes (A B C and more, since 2.0.9) when their drivers are defined; whether an axis is rotary: not documented (MA1 (parameters)). The source has a build option for it, AXIS4_ROTATES (MA9)
- **Masso**: partial: linear axes plus A and B words are named (G28 lists X Y Z A B) (MS1 (G28)). An axis is rotary, in degrees, with the setting Angular Axis; a 4th axis gets large travel limits to go on turning (MS3)
- **Centroid CNC12**: partial: the manual lists the models and covers a fifth axis and rotary axis settings; the axis count depends on the model and parameters (CE1 Ch.12 (G43.3), Ch.15). Parameters 91 to 94 are the axes 1 to 4 and 166 to 169 the axes 5 to 8: bit 0 makes the axis rotary (CE2)
- **PlanetCNC**: yes: up to nine motors, each linear or rotational; A, B and C in degrees. A kinematics setting, such as a rotary 4th axis A, changes what the axis words mean (PL6)

### Rotary axis clamp

- **LinuxCNC**: no M10 or M11 in its list of M codes. Digital outputs switch a clamp: M64 P- (on) and M65 P- (off) act at once; M62 P- and M63 P- act with the next move, too late for an unclamp. M100 to M199 are programs of the user (LC3)
- **Tormach PathPilot**: no: M10 and M11 are the collet closer and the dust shoe, not a clamp. M64 P- and M65 P- switch the outputs of the USB I/O kit at once, P0 to P3 (PP4)
- **PlanetCNC**: no: M10 switches the motors and M11 the limits. M62 P- Q- switches a digital output, M63 one with PWM, M64 the ExtOut board; M65 and M66 are serial and I2C (PL7)
- **Mach3**: no built-in M10 or M11: an M code that Mach3 does not have runs a macro file of that name, if there is one (MX3 §10.9)
- **Mach4**: not documented; M codes of the user are macros of the profile (MX5 Ch.5)
- **UCCNC**: not documented as a clamp; M10 and M11 switch outputs in step with the motion on some of its motion controllers (UC1 §4)
- **Masso**: yes: M10 and M11 clamp and release a chuck or a rotary table. The clamp does not open while the spindle runs, and with it open the spindle does not start and the program goes on (MS2 (M10)). An index turn may come with the spindle on, so the post does not accept them (#40)
- **Centroid CNC12**: yes: M10 clamp on, M11 clamp off (CE2)
- The others: not looked up yet. M10 (clamp) and M11 (unclamp) are the common pair; a post accepts them only where its dialect lists them

### Rotary angles beyond 360 degrees and wrapped axes

Added with #120, for the four built-in posts of that time; #36 adds PathPilot and PlanetCNC, and grblHAL and FluidNC were read for #37 (below), and RepRapFirmware for #39. It is not a column of the table: the other controllers were not read for it. A rotary toolpath such as a spiral turns the axis many times, so the program writes `A31320`, and after it the post writes the next angle that is the same on the part and nearest to where the axis stands (`A31230`), where the machine's axis turns without limit and does not ask to be unwound. The post never wraps a value to 0 to 360 degrees; the controller must take A as written. How each built-in post stands:

- **`fluut/linuxcnc-4x`, and `fluut/linuxcnc` with `fluut/mixin/rotary-a`**: LinuxCNC reads A as an absolute angle in degrees. An axis with no `MAX_LIMIT` and no `MIN_LIMIT` in its INI section has the limits 1e99 and -1e99 (LC5), so `A31320` is a valid position. `WRAPPED_ROTARY = 1` makes the axis move 0 to 359.999 degrees, with the sense of the move taken from the sign of the number (LC5): the program would then not go where the post means, so the axis of such a machine must be left unwrapped, or the machine's axis must be set to unwind and the program checked on the controller. This is a machine requirement the wiki states; the post does not detect it.
- **`fluut/pathpilot-4x`**: Tormach does not say what PathPilot does with an A beyond 360 degrees (PP2, PP4, PP5). M29 is listed as "axis unwind" with no explanation. The post therefore sets `dialect.max_angle = 360`: posting stops at a larger angle, either way. A user who knows that their machine takes such angles as written sets it to 0 in a post of their own.
- **`fluut/reprap-4x`**: the dictionary says that A is an axis in degrees, but not what happens to an angle beyond 360 degrees, and M208 sets limits for each axis (RR5). The post sets `dialect.max_angle = 360`, as PathPilot's does.
- **Marlin** has no built-in post with a rotary axis: its documentation does not say that an extra axis can be rotary (MA1), and there is no G93.
- **PlanetCNC** has no built-in post with a rotary axis: the angle words are documented, but not large angles, nor a clamp, and the kinematics setting decides what the words mean (PL6).
- **`fluut/gcode`, and the posts that extend it with a rotary mixin**: the controller is not named. The post writes the same unwrapped angles, and the machine's own rotary settings decide what they mean. Which controllers read a large A or wrap an axis, besides LinuxCNC, is not documented in the sources read for this table.
- **`fluut/linuxcnc`, `fluut/pathpilot`, `fluut/planetcnc`, `fluut/grbl`, `fluut/grblhal` and `fluut/fluidnc` without a rotary mixin**: no A word is written (grbl does not parse A, GR2, GR3), so the setting changes nothing.
- **`fluut/grblhal-4x`** (#37): the parser stores A as written, with no range check (GH5); its rotary wrapping acts on incremental `G28` only (GH5). An axis is rotary by setting `$376`: in `G20` every axis that is not marked rotary is multiplied by 25.4, A included (GH5, GH8). A maximum travel of 0 switches soft limits off for a rotary axis (GH4). `G93` is applied by the planner to rotary moves, and a `G94` feed fix for rotary axes does not touch it (GH9). How large an angle may be is not documented.
- **`fluut/fluidnc-4x`** (#37): the parser stores A as written, with no range check, and `G20` scales the linear axes only (FN1); a rotary axis has the same steps per unit in `G20` and `G21` (FN5). `G93` needs an `F` on each cutting line, and `G94` after it keeps no feed (FN1). Soft limits are set per axis (FN5). How large an angle may be is not documented.

- **`fluut/mach3-4x`** (#38): two settings decide. With "Rot 360 rollover" off, the axis counts on past 360 degrees; with it on, it is measured from 0 to 360. "Ang Short Rot on G0" takes the angle of a G0 modulo 360 and turns the short way (MX3b §5.6.6). A program cannot set or see them, so the post sets `dialect.max_angle = 360`, names both in a comment, and a machine with both off lifts the limit in its overrides.
- **`fluut/mach4-4x`** (#38): the guides leave out rotary moves (MX4, MX5 Ch.2). The same limit and a comment.
- **`fluut/uccnc-4x`** (#38): with "Roll over on 360°" the axis stays within 0 to 360 and always turns the shorter way (UC1 §2). The same limit and a comment.
- **`fluut/masso-4x`** (#40): Masso's axis settings say to give a 4th axis large travel limits "to allow continuous rotation", and its G28 page warns of the many turns back from a large angle, so an angle counts on beyond 360 degrees and the post has no limit (MS3, MS1 (G28)). Angular Axis must be on, and a move beyond the travel limits is not run (MS3): both are comments in the header. `G93` with an A word and an F on each line is documented (MS1 (G93)).
- **`fluut/centroid-4x`** (#40): what was read does not say how CNC12 turns to an angle beyond 360 degrees. The release notes show a display that is set back to 0 to 360 with M151 and an axis that would else turn all the way back (CE3), which suggests that it counts on, but not that it always does. The post sets `dialect.max_angle = 360`, and a header comment names the parameter that makes the axis rotary.

Also read for #37: in a canned cycle grblHAL moves to the X and Y of each line (absolute mode) and refuses a cycle in `G93` or with a rotary axis word (GH5, GH9); `M6` with no changer and `$341 = 4` is silently ignored (GH5, GH2); `G43` without a tool table is an error (GH5). FluidNC's `M6` runs the spindle's `atc` section or `m6_macro`, and with neither only sets the tool number (FN6).

Work offsets (G54 to G59): the posts write A in the work coordinate system and never set an A offset, so a program writes the same A under every offset. Clamps (M10 and M11 or the machine's codes): the unclamp code stands before every turn, including the turn back or the short turn between two toolpaths, and the clamp code after it. Split files: each file writes the A of its first position as the axis stands (the turn, `wind`, stays through the files), so a later file never turns the axis back by the turns of the spiral before it.

### Units words G20 / G21

- **LinuxCNC**: yes: G20 inch, G21 mm; INI LINEAR_UNITS is the machine unit (LC2 §19, LC5 §2.10)
- **Tormach PathPilot**: yes: G20, G21 (PP1, PP2 (Unit words))
- **grbl**: yes: G20, G21 (GR1, GR3)
- **grblHAL**: yes: G20, G21 (GH5)
- **FluidNC**: yes: G20, G21 (FN1)
- **Mach3**: yes: G20, G21 (MX3 §10.7.9)
- **Mach4**: yes: G20, G21 (MX4 Ch.2)
- **UCCNC**: no: not in the manual's list of codes, and the vendor's forum says that UCCNC is unitless: a length is in the unit of the profile's steps per unit (UC1 §4.1.1, UC2)
- **RepRapFirmware**: yes: G20, G21 (RR5, RR1 (case 20, 21))
- **Marlin**: depends on build option INCH_MODE_SUPPORT (G20); G21 mm (MA8)
- **Masso**: yes: G20, G21; the default is a machine setting (MS1 (G20))
- **Centroid CNC12**: yes: G20 inch, G21 metric (CE1 Ch.12 (table))
- **PlanetCNC**: yes: G20, G21 (and G70, G71) (PL1 (G20))

### Number format (decimals, leading zeros, case)

- **LinuxCNC**: partial: optional sign, digits, one decimal point; decimal count not documented (LC1 §2.5)
- **Tormach PathPilot**: not documented
- **grbl**: not documented
- **grblHAL**: not documented
- **FluidNC**: not documented
- **Mach3**: partial: any number of digits, optional sign, one decimal point, leading and trailing zeros allowed; about 17 significant figures kept (MX3 §10.5.3.1)
- **Mach4**: partial: leading zeros not needed; decimal point and trailing zero recommended; X1 equals X1.0 (MX4 Ch.1 (Format))
- **UCCNC**: not documented
- **RepRapFirmware**: not documented
- **Marlin**: not documented
- **Masso**: not documented
- **Centroid CNC12**: partial: inch mode is shown with four decimal places and metric with three in recorded output; input rules not stated (CE1 Ch.13 (M122))
- **PlanetCNC**: not documented

### Arcs G2/G3 in XY (G17)

- **LinuxCNC**: yes (LC2 §5)
- **Tormach PathPilot**: yes: G2, G3 (PP1)
- **grbl**: yes (GR1, GR2 (arc errors 32 to 35))
- **grblHAL**: yes (GH5)
- **FluidNC**: yes (FN1)
- **Mach3**: yes (MX3 §10.7.3)
- **Mach4**: yes: G2, G3 (MX4 Ch.2)
- **UCCNC**: yes (UC1 §4.1.1 (G2 and G3))
- **RepRapFirmware**: yes: G2, G3. From 3.6.2, an arc whose start and end radius differ by more than 0.0022 mm (0.00022 in) in CNC mode is an error that ends the job (RR5 (G2, G3), RR1 (case 2, 3))
- **Marlin**: depends on build option ARC_SUPPORT, on in the default configuration (arcs become short lines of MM_PER_ARC_SEGMENT, default 1 mm). A build without it skips the code with a message (MA1, MA9)
- **Masso**: yes (MS1 (G02))
- **Centroid CNC12**: yes (CE1 §12.3)
- **PlanetCNC**: yes (PL1 (G02))

### Arcs in XZ and YZ (G18, G19)

- **LinuxCNC**: yes: G17, G18, G19 (LC2 §5, §18)
- **Tormach PathPilot**: yes: G17, G18, G19 plane select (PP1)
- **grbl**: yes: G17, G18, G19 (GR1)
- **grblHAL**: yes: G17, G18, G19 (GH5)
- **FluidNC**: yes: G17, G18, G19 (FN1)
- **Mach3**: yes: G17, G18, G19 (MX3 §10.7.3, §10.7.8)
- **Mach4**: yes: G17, G18 (ZX), G19 (MX4 Ch.2)
- **UCCNC**: yes: G17, G18, G19 (UC1 §4.1.1)
- **RepRapFirmware**: yes: G17, G18, G19 select XY, ZX, YZ (RR1 (case 17 to 19), RR2)
- **Marlin**: depends on build option CNC_WORKSPACE_PLANES: G17, G18, G19 (MA1, MA8)
- **Masso**: partial: G17, G18, G19 are listed (MS1 (G02)), but the pages do not say which way G2 turns in G18 and G19: the post writes these arcs as lines (#40)
- **Centroid CNC12**: yes: G17, G18, G19 (note that G2 in G18 turns counter-clockwise as seen in that plane, a documented viewing convention) (CE1 §12.3, §12.7)
- **PlanetCNC**: yes: G17, G18, G19 (PL1 (G02))

### Arc centre forms (IJK incremental, R)

- **LinuxCNC**: yes: IJK offsets or R; R not for full circles and poor near 180 (LC2 §5.1, §5.3)
- **Tormach PathPilot**: partial: G2/G3 and G90.1/G91.1 listed; IJK versus R not stated (PP1, PP2 (Arcs))
- **grbl**: yes: IJK offset or R; error 34 reports an R arc that cannot be solved (GR2 (error 34, 35))
- **grblHAL**: yes: IJK or R, inherited from grbl (GH4, GH5)
- **FluidNC**: yes: IJK and R, inherited from grbl (FN1)
- **Mach3**: yes: R format (positive R up to 180 degrees, negative R above) and IJK; error if start and end radii differ by more than 0.002 mm (MX3 §10.7.3.1, §10.7.3.2)
- **Mach4**: yes: R (positive under 180 degrees, negative over) or IJK, one or the other (MX4 Ch.2 (G02/G03))
- **UCCNC**: yes: IJK (I J for XY, I K for XZ, J K for YZ) or R (positive up to 180 degrees) (UC1 §4.1.1)
- **RepRapFirmware**: yes: R takes precedence over IJ; R too small is tolerated by up to 1 percent (RR2 (DoArcMove))
- **Marlin**: yes: IJ form or R form (not mixed); the given end point is not error-checked in IJ form (MA1)
- **Masso**: partial: IJK always incremental; R is limited to arcs up to 90 degrees (MS1 (G02)). A full circle and the tolerance of the end point are not documented: the post keeps to 180 degrees (#40)
- **Centroid CNC12**: yes: R (positive for the small arc, negative for the large) or IJK incremental from the start point (CE1 §12.3)
- **PlanetCNC**: yes: IJK centre format, or R radius format, which the page calls deprecated for tolerance reasons (PL1 (G02))

### Arc centre IJK absolute (G90.1)

- **LinuxCNC**: yes: G90.1 absolute IJK, G91.1 incremental (LC2 §55)
- **Tormach PathPilot**: partial: G90.1 and G91.1 named in PP2 but not in the PP1 list (PP2 (Arcs))
- **grbl**: no: G90.1 is rejected, IJK is always incremental; G91.1 is accepted (GR3 (G90/G91 case), GR1)
- **grblHAL**: no: G90.1 is rejected (GH5 (G90 case))
- **FluidNC**: no: G90.1 is rejected (FN1 (G90 case))
- **Mach3**: depends on IJ mode setting: the mode is set in Configure > State; G90.1 and G91.1 also exist (MX3 §10.7.3.2, §10.7.26)
- **Mach4**: yes: G90.1 absolute and G91.1 incremental arc centre (MX4 Ch.2 (G90.1/G91.1))
- **UCCNC**: no: G90.1 is not in the supported list (UC1 §4.1.1 (modal group table))
- **RepRapFirmware**: no: G90.1 is not in the dispatcher (RR1)
- **Marlin**: not documented
- **Masso**: no: IJK is always incremental (MS1 (G02))
- **Centroid CNC12**: depends on parameter 2 bit 0: IJK absolute when set; G90.1 is not in the G-code list (CE1 §12.3, Ch.15)
- **PlanetCNC**: yes: G90.1 absolute and G91.1 incremental centre (PL1 (G02), PL3)

### Helix (arc plus linear axis)

- **LinuxCNC**: yes: axis word perpendicular to the plane; P gives extra turns (LC2 §5)
- **Tormach PathPilot**: partial: G2/G3 described as helical or circular moves (PP2 (Arcs))
- **grbl**: yes: the arc routine is documented as helical travel (linear axis moves along the arc) (GR6)
- **grblHAL**: yes: inherited from grbl; also G5 cubic spline (GH1, GH5)
- **FluidNC**: yes: as grbl (FN1)
- **Mach3**: yes: circular or helical, axis parallel to X, Y or Z (MX3 §10.7.3)
- **Mach4**: yes: a third axis on an arc gives helical interpolation (MX4 Ch.2 (G02/G03))
- **UCCNC**: yes: a third axis on the arc gives a helix (UC1 §4.1.1)
- **RepRapFirmware**: yes: an axis word outside the plane gives a corkscrew move (source comment) (RR1 (case 2, 3))
- **Marlin**: yes: other axes are interpolated linearly over the arc; P gives full circles with ARC_P_CIRCLES (MA1)
- **Masso**: yes: a Z value on the arc gives a spiral (MS1 (G02))
- **Centroid CNC12**: yes: axes outside the plane move along a straight line during the arc (CE1 §12.3)
- **PlanetCNC**: yes: motion along the rotation axis of the plane gives a helix; P sets the number of full turns (PL1 (G02))

### Inverse time feed G93

- **LinuxCNC**: yes (LC2 §59)
- **Tormach PathPilot**: yes: G93, G94, G95 (PP1). G93 is for moves that mix a linear and a rotary axis; F stands on every line, and G94 needs a new F after it. Canned cycles are an error in G93 (PP4)
- **grbl**: yes: G93, G94 listed as feed rate modes (GR1, GR3)
- **grblHAL**: yes: G93, G94, and G95 (units per revolution, lathe mode) (GH1, GH5)
- **FluidNC**: yes: G93, G94 (FN1)
- **Mach3**: yes: G93, G94, G95 (MX3 §10.7.28)
- **Mach4**: yes: G93 inverse time, G94, G95 (machine dependent) (MX4 Ch.2)
- **UCCNC**: yes: G93 inverse time, G94 (UC1 §4.1.1)
- **RepRapFirmware**: yes, from 3.5: G93 inverse time with F on every line of a cut, G94 (RR5 (G93))
- **Marlin**: no: G93 is not in the G-code list (MA8 (command pages))
- **Masso**: yes: F required on every G1, G2, G3 while active, also with a rotary word (`G01 X1 A1 F30`); a move takes 1/F minutes (MS1 (G93))
- **Centroid CNC12**: yes: G93 inverse time on, G94 off; G93.1 for smoothed inverse time data (CE1 §12.41, §12.42)
- **PlanetCNC**: yes: F required on every motion line while active (PL1 (G93))

### Units per minute feed G94 and feed limits

- **LinuxCNC**: yes: G94 units per minute; no feed maximum documented on the page (axis and trajectory velocity limits are INI) (LC2 §59, LC5 §2.10)
- **Tormach PathPilot**: yes: G94 default feed mode; feed maximum not documented (PP1, PP2 (Unit words))
- **grbl**: yes: G94 default; per-axis maximum rate is setting $110 to $112, in mm/min (GR2 (Feed rate))
- **grblHAL**: yes: G94; per-axis maximum rates by setting (GH5, GH7)
- **FluidNC**: yes: G94; limits by per-axis max rate in config (FN1, FN4)
- **Mach3**: yes: G94; feed limits not documented there (MX3 §10.7.28)
- **Mach4**: yes: G94 units per minute; feed limits not documented (MX4 Ch.2)
- **UCCNC**: yes: G94; per-axis velocity limits in the axis setup (UC1 §4.1.1, §2)
- **RepRapFirmware**: yes: G94; limits by M203 and M566 style settings, not checked (RR1)
- **Marlin**: not documented: (feed is set by F; no G94 page)
- **Masso**: yes: G94; axis maximum feed rates still apply and F does not override them (MS1 (F))
- **Centroid CNC12**: yes: G94 is the normal feed mode (it turns inverse time off); feed limits: not documented here (CE1 Ch.12 (table))
- **PlanetCNC**: yes: G94, G95; feed limits: not documented (PL1, PL3)

### Path control G61, G61.1, G64 (P, Q)

- **LinuxCNC**: yes: G61, G61.1, G64 with P (tolerance) and Q (naive CAM tolerance); power-up default not documented (LC2 §35-37)
- **Tormach PathPilot**: yes: G61, G61.1, G64; bare G64 equals G64 P0.005 and Q is the naive CAM tolerance; P in inches (PP1, PP2 (G64))
- **grbl**: partial: G61 is accepted and has no effect; G61.1 and G64 are rejected (GR3 (G61 case))
- **grblHAL**: partial: G61 accepted; G61.1 rejected; G64 only if built with ENABLE_PATH_BLENDING (off, marked unfinished) (GH5, GH6 (config.h))
- **FluidNC**: partial: G61 accepted; G61.1 rejected; G64 not parsed (FN1)
- **Mach3**: partial: G61 exact stop and G64 constant velocity; no P or Q words (MX3 §10.7.19)
- **Mach4**: partial: G61 exact stop and G64 constant velocity; no P or Q (MX4 Ch.2 (G61, G64))
- **UCCNC**: yes: G61 and G61.1 exact stop; G64 with D E H L P Q parameters from the screen settings (UC1 §4.1.1 (G61, G64))
- **RepRapFirmware**: no: G61 and G64 are listed as not implemented (RR6)
- **Marlin**: no: G61 in Marlin restores a saved position, and there is no G64 (MA3 (G61 page))
- **Masso**: no: G61 and G64 are not listed (MS1 (index))
- **Centroid CNC12**: partial: G61 modal decelerate and stop; G64 cancels it, and G64 ON or OFF sets smoothing mode with presets; no P and Q tolerance words (CE1 §12.23, §12.24)
- **PlanetCNC**: yes: G61, which slows down to reach each point; G64 with an optional P tolerance, its unit not stated. G61.1 is named in the order of execution alone (PL1 (G64), PL3)

### Dwell G4 (word and units)

- **LinuxCNC**: yes: G4 P in seconds (LC2 §6)
- **Tormach PathPilot**: yes: G4 P in seconds (PP4)
- **grbl**: yes: G4 P in seconds (GR2 (Dwell))
- **grblHAL**: yes: G4 P in seconds, as grbl (GH4, GH5)
- **FluidNC**: yes: G4, P in seconds as grbl (FN1)
- **Mach3**: depends on "G04 Dwell param in Milliseconds": G4 P is in seconds or milliseconds as configured. The P of G82, G86, G88 and G89 is given in seconds, and whether the setting changes it is not said (MX3 §10.7.4, §10.7.24)
- **Mach4**: yes: the editions of the guide differ. 1.0: P in seconds. 1.1: a P without a decimal point is in milliseconds, one with it in seconds. A P with a decimal point is in seconds in both (MX4 Ch.2 (G04), MX5 Ch.1, Ch.2 (G04))
- **UCCNC**: yes: G4 P in milliseconds, or in seconds with a general setting; the P of G82 is given in milliseconds (UC1 §4.1.1 (G4, G82), §3)
- **RepRapFirmware**: yes: G4 with S in seconds or P in milliseconds (RR5, RR2 (DoDwell))
- **Marlin**: yes: G4 P in milliseconds, S in seconds (MA2)
- **Masso**: yes: G4 P in milliseconds, P required; a decimal is not documented (MS1 (G04))
- **Centroid CNC12**: yes: G4 P in seconds, minimum 0.01 and maximum 327.67 seconds (CE1 §12.4)
- **PlanetCNC**: yes: G4 P in seconds (PL1 (G04))

### G81 drill

- **LinuxCNC**: yes (LC2 #gcode:g81)
- **Tormach PathPilot**: yes (PP1, PP2 (Canned cycles))
- **grbl**: no: canned cycles are not parsed (GR1, GR3)
- **grblHAL**: yes (GH1)
- **FluidNC**: no: no canned cycle cases in the parser (FN1)
- **Mach3**: yes (MX3 §10.7.24.2)
- **Mach4**: yes (MX4 Ch.3)
- **UCCNC**: yes (UC1 §4.1.1 (group 1))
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
- **Mach3**: yes (MX3 §10.7.24.3)
- **Mach4**: partial: G82 is listed as spot face (dwell at the bottom) (MX4 Ch.3)
- **UCCNC**: yes (UC1 §4.1.1)
- **RepRapFirmware**: no (RR1)
- **Marlin**: no (MA4)
- **Masso**: yes: P in milliseconds (MS1 (G82))
- **Centroid CNC12**: yes (CE1 Ch.12)
- **PlanetCNC**: yes: P is a dwell; an F in the line holds for the cycle alone, as in the other cycles (PL4)

### G83 peck drill

- **LinuxCNC**: yes: retract always to R (LC2 #gcode:g83)
- **Tormach PathPilot**: yes (PP1, PP2)
- **grbl**: no (GR1, GR3)
- **grblHAL**: yes (GH1)
- **FluidNC**: no (FN1)
- **Mach3**: yes: Q is the peck step; Q must be above zero (MX3 §10.7.24.4)
- **Mach4**: yes (MX4 Ch.3)
- **UCCNC**: yes (UC1 §4.1.1)
- **RepRapFirmware**: no (RR1)
- **Marlin**: no (MA4)
- **Masso**: yes: R and Q required (MS1 (G83))
- **Centroid CNC12**: yes (CE1 Ch.12)
- **PlanetCNC**: yes: H first step, Q the next ones, D the way back (0.2 mm if left out), P dwell (PL1 (G83)). An F or S in the line of a drilling cycle holds for that cycle alone: TNG goes back to the feed before it (PL4)

### G73 chip break

- **LinuxCNC**: yes: Q per peck (LC2 §40)
- **Tormach PathPilot**: yes: mill only (PP1, PP2)
- **grbl**: no (GR1, GR3)
- **grblHAL**: yes (GH1)
- **FluidNC**: no (FN1)
- **Mach3**: yes (MX3 §10.7.22)
- **Mach4**: yes: high speed peck drilling (MX4 Ch.3)
- **UCCNC**: yes: back-off distance is a setting (UC1 §4.1.1, §3 (G73 back off))
- **RepRapFirmware**: no (RR1)
- **Marlin**: no (MA4)
- **Masso**: yes: Q required; fixed 1 mm retract between pecks (MS1 (G73))
- **Centroid CNC12**: yes (CE1 Ch.12)
- **PlanetCNC**: yes: H first step, Q peck, E clear distance, D chip break, P pause; the value of E when it is left out is not stated (PL1 (G73))

### G84 tap

- **LinuxCNC**: yes: G84 floating tap with dwell; G74 left-hand; G33.1 rigid tap needs spindle index (LC2 §23, #gcode:g84)
- **Tormach PathPilot**: yes: G84 on the mills (PP4), G33.1 rigid tap on the mills. G84 starts the spindle forward for each hole; without P, PathPilot works out the wait for the spindle itself. Which way the spindle turns afterwards is not stated. G74 is not supported
- **grbl**: no (GR1, GR3)
- **grblHAL**: partial: the parser has a G84 cycle; the wiki list does not name it (GH5)
- **FluidNC**: no (FN1)
- **Mach3**: yes: right-hand tapping; speed and feed must be matched by the programmer (MX3 §10.7.24.5)
- **Mach4**: yes: G84 right-hand tapping; G84.2 and G84.3 rigid tapping depend on machine and control configuration (MX4 Ch.3)
- **UCCNC**: yes: rigid peck tapping with K pitch, Q peck, H for left hand; XY plane only (UC1 §4.1.1 (G84))
- **RepRapFirmware**: no (RR1)
- **Marlin**: no (MA4)
- **Masso**: no: not listed (MS1 (index))
- **Centroid CNC12**: yes: G84 tapping, G74 counter-tapping (CE1 Ch.12). The spindle turns back at the bottom and forward again after the hole; F over S is the lead, and Q gives it in the line, which rigid tapping needs in each one (CE2)
- **PlanetCNC**: yes: right-hand tapping with K as the pitch and no F; the feed comes from the spindle speed, or from the spindle where synchronisation is on in the settings. The spindle is off after the cycle (PL1 (G84), PL4)

### G85 bore, feed out

- **LinuxCNC**: yes (LC2 #gcode:g85)
- **Tormach PathPilot**: yes (PP1)
- **grbl**: no (GR1, GR3)
- **grblHAL**: partial: in the parser; not in the wiki list (GH5)
- **FluidNC**: no (FN1)
- **Mach3**: yes (MX3 §10.7.24.6)
- **Mach4**: yes (MX4 Ch.3)
- **UCCNC**: yes (UC1 §4.1.1)
- **RepRapFirmware**: no (RR1)
- **Marlin**: no (MA4)
- **Masso**: no (MS1 (index))
- **Centroid CNC12**: yes (CE1 Ch.12)
- **PlanetCNC**: yes (PL1 (index), PL4)

### G86 bore, spindle stop

- **LinuxCNC**: yes (LC2 #gcode:g86)
- **Tormach PathPilot**: partial: listed (PP1). Tormach's page of the code ends the cycle with one more move down after the spindle has started again, which its other pages do not have (PP4)
- **grbl**: no (GR1, GR3)
- **grblHAL**: partial: in the parser (spindle stop, rapid out); not in the wiki list (GH5)
- **FluidNC**: no (FN1)
- **Mach3**: yes (MX3 §10.7.24.7)
- **Mach4**: partial: 1.0 gives it no P, 1.1 gives it one; neither says that the spindle starts again (MX4 Ch.3, MX5 Ch.3)
- **UCCNC**: yes (UC1 §4.1.1)
- **RepRapFirmware**: no (RR1)
- **Marlin**: no (MA4)
- **Masso**: no (MS1 (index))
- **Centroid CNC12**: no: not in the G-code list (G76 fine bore and G85, G89 are; G89 is G85 with a dwell) (CE1 Ch.12)
- **PlanetCNC**: yes: feed in, dwell with P, spindle off, rapid out, spindle on (PL4)

### G89 bore with dwell

- **LinuxCNC**: yes (LC2 #gcode:g89)
- **Tormach PathPilot**: yes (PP1)
- **grbl**: no (GR1, GR3)
- **grblHAL**: partial: in the parser; not in the wiki list (GH5)
- **FluidNC**: no (FN1)
- **Mach3**: yes (MX3 §10.7.24.10)
- **Mach4**: yes (MX4 Ch.3)
- **UCCNC**: yes (UC1 §4.1.1)
- **RepRapFirmware**: no (RR1)
- **Marlin**: no (MA4)
- **Masso**: no (MS1 (index))
- **Centroid CNC12**: yes (CE1 Ch.12)
- **PlanetCNC**: yes (PL1 (index))

### G98 and G99 return level

- **LinuxCNC**: yes (LC2 §61)
- **Tormach PathPilot**: yes: G98 and G99 (PP4); PP1 lists only G98
- **grbl**: no (GR1, GR3)
- **grblHAL**: yes: G98, G99 (GH1)
- **FluidNC**: no (FN1)
- **Mach3**: yes: G98, G99 (MX3 §10.7.29)
- **Mach4**: yes: G98 initial point, G99 R point (MX4 Ch.2)
- **UCCNC**: yes: G98, G99 (UC1 §4.1.1)
- **RepRapFirmware**: no (RR1 (G98 and G99 are not handled; M98 and M99 are macro calls))
- **Marlin**: no (MA4)
- **Masso**: yes: G98, G99 (MS1 (G98))
- **Centroid CNC12**: yes: G98, G99 (CE1 Ch.12)
- **PlanetCNC**: yes: G98, G99 (PL1 (G98))

### Cutter compensation G41, G42, G40

- **LinuxCNC**: yes: G41, G42, G40, plus G41.1 and G42.1 (dynamic diameter) (LC2 §25-27)
- **Tormach PathPilot**: yes: G40, G41, G42, G41.1, G42.1 (PP1)
- **grbl**: partial: only G40 is accepted (no effect); G41 and G42 are rejected (GR1, GR3 (case 40))
- **grblHAL**: depends on build option CUTTER_COMP_ENABLE (default off): G41, G42 and G40. G40 always accepted (GH5, GH6 (config.h))
- **FluidNC**: partial: G40 accepted; G41 and G42 not parsed (FN1)
- **Mach3**: yes: G40, G41, G42 with optional D and P; XY plane only (MX3 §10.7.13)
- **Mach4**: yes: G40, G41, G42 (chapter 4) (MX4 Ch.2, Ch.4)
- **UCCNC**: yes: G40, G41, G42, with a warning list for invalid entry moves (UC1 §4.1.1, cutter compensation warnings)
- **RepRapFirmware**: no: G40, G41, G42 not in the dispatcher (RR1)
- **Marlin**: no: there are no G40, G41, G42 pages (MA8)
- **Masso**: yes: G40, G41, G42 with the radius from the tool table (no D word), XY plane with linear lead in and out. An extra of Masso, with no Z move and no other code while it is on (MS1 (G41)): the post refuses it (#40)
- **Centroid CNC12**: yes: G40, G41, G42 (CE1 Ch.12)
- **PlanetCNC**: yes: G40, G41, G42, plus dynamic G41.1 and G42.1; D tool number or P diameter (PL1 (G41))

### Tool change M6 behaviour

- **LinuxCNC**: depends on INI and HAL: M6 uses the last T word; a manual change or an automatic one is configured, with TOOL_CHANGE_POSITION, TOOL_CHANGE_WITH_SPINDLE_ON, TOOL_CHANGE_QUILL_UP and TOOL_CHANGE_AT_G30; length offset not changed by M6 (LC3 §6, LC5 §2.15)
- **Tormach PathPilot**: yes: M6 with Txx on the same line or the line before; Tormach strongly recommends G30 before the change, and G43 on the M6 line, though a line of its own is shown as well; M6 is mill only (PP2 (Tool change), PP3, PP4)
- **grbl**: no: M6 is rejected as an unsupported command; T is accepted and stored (GR1, GR3 (M case))
- **grblHAL**: depends on setting $341 (tool change mode 0 to 4: manual without sender support, manual touch-off, touch-off at G59.3, automatic touch-off, ignore M6) and on the driver and plugins for automatic changers; the sender must support the tool change protocol for modes 1 to 3 (GH2, GH1)
- **FluidNC**: depends on config: M6 is parsed and runs the active spindle's tool_change hook, which uses an ATC section or an m6_macro in the machine config, and sets the current tool directly when neither exists (FN1, FN3)
- **Mach3**: depends on Configure > Logic and macros: M6 runs the M6Start macro, waits for Cycle Start, then runs M6End, or is ignored if configured so (MX3 §10.8.3)
- **Mach4**: depends on the profile macro: M6 needs T in the same block or earlier; a control parameter says whether a T in the block of M6 is the tool to use or the next tool, and a T on the line above with M6 alone is the tool to use in both (MX5 Ch.5); the work is done by an M6 macro written in Lua (M6.mcs) in the profile (MX4 Ch.5 (M06, Custom M Codes))
- **UCCNC**: depends on the setting for M6: ignore M6, stop and wait for the operator, or run the M6 macro (a text file in the profile; M6 T2 selects tool 2) (UC1 §3 (general settings), §4 (macros, Tool change M6))
- **RepRapFirmware**: depends on tool setup: T, alone on its line, selects a tool and runs the macros tfree, tpre and tpost for it. A tool that config.g does not define only deselects the one in use, and the job goes on. M6 is not implemented (RR5 (T), RR6)
- **Marlin**: no: M6: T selects a tool (physical or virtual) and the change is controlled by the tool change settings, which are aimed at extruders (MA8 (T page))
- **Masso**: yes: T before M06 (T5 M06); stop the spindle first; the tool numbers are T0 to T118 on G3; M06.1 unloads. M06 for the tool that is loaded already is ignored, and Masso remembers the tool when it is switched off (MS2 (M06)). T0 is the dry run laser, T1 to T100 the main spindle, T101 to T104 extra spindles, T111 to T118 lasers, torches and pens (MS1 (T)). A manual changer lifts Z, goes to the change position and waits for Cycle Start; Auto Tool Zero then measures the tool, and without it the length in the F4 table is used (MS4)
- **Centroid CNC12**: depends on Parameter 6: M6 moves Z to home, stops spindle and coolant, then either commands an automatic tool changer (Parameter 6 set to 1) or prompts the operator and waits for Cycle Start (set to 0); the T word only prompts or selects (CE1 §13.9, §11.2.11). A macro `mfunc6.mac` replaces this (CE2)
- **PlanetCNC**: depends on the M6 script and tool change settings: M6 sets the tool chosen by T as current, and the procedure can be customised in the M6.gcode script (PL2 (M6))

### Tool length offset G43 H and G49

- **LinuxCNC**: yes: G43 (with or without H), G49 cancels; the offset is not applied by M6 (LC2 §28, §31, LC3 §6)
- **Tormach PathPilot**: yes: G43, G49; the guidelines say to put G43 on the M6 line (PP1, PP2)
- **grbl**: partial: G49 accepted; G43 H is rejected (GR3 (case 43))
- **grblHAL**: depends on tool table support in the driver: G43, G10 L1 L10 L11, G43.2, M61; always G49 (GH1, GH5)
- **FluidNC**: partial: G43.1 and G49 only; G43 H not parsed (FN1 (case 43))
- **Mach3**: yes: G43 H, G44 for negative tables, G49 cancels (MX3 §10.7.14)
- **Mach4**: yes: G43 H, G44, G49 (MX4 Ch.2 (G43/G44))
- **UCCNC**: yes: G43 H, G44 H, G49 (UC1 §4.1.1 (G43))
- **RepRapFirmware**: no: G43 and G49 are not implemented (RR6). A tool's offsets (G10 L1) apply when T selects it (RR5 (G10))
- **Marlin**: no: G43 and G49 have no pages (MA8)
- **Masso**: no: G43 and G49 are not listed; tool lengths come from the tool table (MS1 (index))
- **Centroid CNC12**: yes: G43 and G44 with the offset number, G49 cancels (G43 H0 also cancels) (CE1 §12.16 (G43), Ch.12)
- **PlanetCNC**: yes: G43 H (current tool if no H), G44, G49 (PL1 (G43))

### Dynamic tool length G43.1

- **LinuxCNC**: yes (LC2 §29)
- **Tormach PathPilot**: no: G43.1 is not listed (PP1)
- **grbl**: yes: G43.1 sets a dynamic offset on the Z axis (GR1, GR3)
- **grblHAL**: yes: G43.1 (from grbl) (GH5)
- **FluidNC**: yes: G43.1 (FN1)
- **Mach3**: no: G43.1 is not listed (MX3 §10.7.14)
- **Mach4**: no: G43.1 is not listed (MX4 Ch.2)
- **UCCNC**: no: G43.1 is not listed (UC1 §4.1.1)
- **RepRapFirmware**: no (RR1)
- **Marlin**: no (MA8)
- **Masso**: no (MS1 (index))
- **Centroid CNC12**: no: G43.1 is not listed (G43.3 and G43.4 are for tilt compensation) (CE1 Ch.12)
- **PlanetCNC**: yes: G43.1 with axis offsets (PL1 (G43.1))

### Work offsets available

- **LinuxCNC**: yes: G54 to G59.3 (nine); G54.1 Pn not documented on the coordinates page (LC2 §34, LC4)
- **Tormach PathPilot**: yes: G54 to G59.3 (nine) and G54.1 P1 to P500, where P1 is G54. PP2 (Work offsets) (PP1 lists only G54 to G59). G10 L20 sets one: the pages give P0 to P9 and P1 to P500, and do not say what P0 means (PP2, PP4)
- **grbl**: partial: G54 to G59 (six); G59.1 to G59.3 are rejected (error 29). G10 L2 and L20 set them (GR1, GR2)
- **grblHAL**: depends on COMPATIBILITY_LEVEL (build option, default 0): G54 to G59 always; G59.1 to G59.3 at levels 0 and 1 only (GH3, GH4)
- **FluidNC**: yes: G54 to G59 and G59.1 to G59.3; G59.4 and up rejected (FN1 (case 59))
- **Mach3**: yes: G54 to G59 (six) and G59 P1 to P254 (MX3 §10.7.18)
- **Mach4**: yes: G54 to G59 and G54.1 P1 to P248 (G59 P7 and up are the legacy form) (MX4 Ch.2 (G54.1))
- **UCCNC**: partial: G54 to G59 (six); no G59.1 to G59.3 or G54.1 listed (UC1 §4.1.1)
- **RepRapFirmware**: yes: G54 to G59.3 (nine coordinate systems); G10 L2 and L20 set them, for the one in use where P is left out (RR5, RR4)
- **Marlin**: depends on build option CNC_COORDINATE_SYSTEMS: G54 to G59.3 (nine). Selecting one leaves the zero that G92 set before it (MA3)
- **Masso**: yes: G54 to G59 and G54.1 P1 to P100 on G3 (106 in all) (MS1 (G54 to G59, G54.1))
- **Centroid CNC12**: yes: G54 to G59 (six), and E1 to E18 select up to 18 coordinate systems; G54.1 is not listed (CE1 §11.2.2, §12.22 (G54 to G59)). The number depends on the licence: the free one has G54 alone (CE3)
- **PlanetCNC**: yes: G54 to G59.3 and G54.1 P (the page example uses P500) (PL1 (G54.1, index))

### Machine coordinate moves G53

- **LinuxCNC**: yes: non-modal, with G0 or G1 (LC2 §33, LC4)
- **Tormach PathPilot**: yes (PP1)
- **grbl**: yes (GR1)
- **grblHAL**: yes (GH5)
- **FluidNC**: yes (FN1)
- **Mach3**: yes: with G0 or G1; error under cutter compensation (MX3 §10.7.17)
- **Mach4**: yes (MX4 Ch.2 (G53))
- **UCCNC**: yes: needs G0 or G1 active (UC1 §4.1.1 (G53))
- **RepRapFirmware**: yes: G53, for its own line only (RR5). Where machine Z zero is depends on the configuration of the machine: it can be the table
- **Marlin**: depends on build option CNC_COORDINATE_SYSTEMS: G53 as a modifier or alone (MA3)
- **Masso**: yes: non-modal, with G0 or G1 (MS1 (G53)). Machine Z zero is usually the top, but is a setting (MS3)
- **Centroid CNC12**: yes: rapid position in machine coordinates, for one line and in G90 only; shown as `G53 X15 Y4 Z0`, with no G0 (CE1 Ch.12)
- **PlanetCNC**: yes: machine coordinate system (PL1 (index))

### Park and home G28, G30

- **LinuxCNC**: yes: G28 and G30 go to stored positions; G28.1 and G30.1 store them; error if cutter compensation is on (LC2 §20, §21)
- **Tormach PathPilot**: yes: G28, G30, G28.1; Tormach says G30 goes to a preset tool change position (PP1, PP2). G28 and G30 are not allowed in G91. What axis words in the line of G30 do differs between the pages; a G30 that was never set goes to the machine zeros (PP2, PP4)
- **grbl**: yes: G28, G30, G28.1, G30.1 (GR1)
- **grblHAL**: yes: G28, G30, G28.1, G30.1 as grbl (GH5)
- **FluidNC**: yes: G28, G30, G28.1, G30.1 (FN1)
- **Mach3**: yes: G28 and G30 go to the home position (parameters 5161 to 5166) through the programmed point; G28.1 references axes (MX3 §10.7.10, §10.7.11)
- **Mach4**: yes: G28 via an intermediate point, G30 for second, third and fourth positions (MX4 Ch.2)
- **UCCNC**: yes: G28 via an intermediate point to the set home coordinates; G28.1 sets it. G30 not listed (UC1 §4.1.1 (G28))
- **RepRapFirmware**: partial: G28 is homing, not a stored home; G30 probes, not a second home (RR5)
- **Marlin**: no: G28 is homing; no G30 home (MA8)
- **Masso**: yes: G28 returns to machine home (machine homed first); G30 goes to a parking position set on the F4 screen, and its move order changed at software 6.00 (MS1 (G28, G30))
- **Centroid CNC12**: yes: G28 reference point, G30 secondary reference point; G29 returns from it (CE1 §12.11, §12.13)
- **PlanetCNC**: yes: G28 goes to home position 1 and G30 to home 2; G28.1 and G30.1 set them (PL1 (G28, index))

### Spindle M3, M4, M5 and S

- **LinuxCNC**: yes: M3, M4, M5, S (LC3 §5)
- **Tormach PathPilot**: yes: M3, M4, M5, S in RPM (PP2, PP3)
- **grbl**: yes: M3, M4, M5, S; M3 without PWM-capable hardware depends on the build (GR1, GR3)
- **grblHAL**: yes: M3, M4, M5, S; extra spindles and sync by plugins (GH5)
- **FluidNC**: yes: M3, M5; M4 only if the spindle can reverse or laser mode is on (FN1)
- **Mach3**: yes: M3, M4, M5, S; PWM or step and direction spindles use S, on/off spindles use gearing (MX3 §10.8.2, §10.10.2)
- **Mach4**: yes: M3, M4, M5, S; last S used if none given (MX4 Ch.5)
- **UCCNC**: yes: M3, M4, M5 as macros; S in RPM (UC1 §4 (macros))
- **RepRapFirmware**: yes: M3 with S in rev/min and P for the spindle number. Without P it starts the spindle of the selected tool, and is an error where no tool is selected. The page of M5 gives no parameter; the source reads P there too (RR5 (M3, M5, M950), RR1 (case 3 to 5))
- **Marlin**: depends on build option SPINDLE_FEATURE, off in the default configuration: M3, M4, M5 with S (or O). The unit of S is CUTTER_POWER_UNIT: a PWM value from 0 to 255 by default, percent, rev/min or a servo angle (MA7, MA6)
- **Masso**: yes: M3, M4, M5, S in RPM; last S is used if omitted (MS2 (M03, M04), MS1 (S))
- **Centroid CNC12**: yes: M3, M4, M5 via the PLC; S is scaled by the maximum spindle speed when a VFD is used (CE1 §13.6 to §13.8, §11.2.10)
- **PlanetCNC**: yes: M3, M4, M5 with S; M3 can be customised in the M3.gcode script; G96 and G97 for surface speed (PL2 (M3), PL1)

### Spindle speed range and start behaviour

- **LinuxCNC**: depends on INI [SPINDLE_n] MIN_FORWARD_VELOCITY and MAX_FORWARD_VELOCITY (commands are raised or limited); start delay not documented in G-code pages (LC5 §2.14)
- **Tormach PathPilot**: not documented
- **grbl**: yes: $30 maximum RPM and $31 minimum RPM; handling of out-of-range S not described. Start delay: not documented (GR2 (Spindle speed))
- **grblHAL**: yes: settings $30 and $31 as grbl; start delay: depends on driver or plugin setting, not documented here (GH7)
- **FluidNC**: depends on spindle config (speed map, min and max RPM, spinup and spindown delays are config keys); exact keys not checked against a maintained doc (FN4)
- **Mach3**: depends on configuration (pulley and PWM setup); not in the code reference. Start delay: not documented in chapter 10 (MX3 §10.8.2)
- **Mach4**: not documented
- **UCCNC**: depends on spindle setup: pulley slots (up to 15, M215 P selects one) give the accepted minimum and maximum S; PWM and step spindle ranges follow their setup. Start delay: not documented in the pages read (UC1 §2 (spindle pulleys))
- **RepRapFirmware**: depends on M453 spindle setup (speed limits and PWM are set there); start delay: not documented in the source read (RR1 (case 453))
- **Marlin**: depends on SPEED_POWER_MIN, SPEED_POWER_MAX and SPEED_POWER_STARTUP; example defaults 5000 to 30000 RPM, S is clamped to that range; start delay: not documented (MA6)
- **Masso**: not documented
- **Centroid CNC12**: depends on parameters: maximum spindle speed and spindle ramp settings; exact keys not read (CE1 §11.2.10, Ch.15)
- **PlanetCNC**: not documented

### Coolant M7, M8, M9 and air

- **LinuxCNC**: yes: M7 mist, M8 flood, M9 off; air not documented; outputs must be wired in HAL (LC3 §7)
- **Tormach PathPilot**: yes: M7 (mill and router only), M8, M9; air blast not documented (PP2, PP3)
- **grbl**: depends on build option: M8 flood and M9 always; M7 mist only when the firmware is built with it (option code M reported in the OPT report). No air (GR2 (OPT field), GR3 (ENABLE_M7))
- **grblHAL**: depends on driver: M7 mist, M8 flood, M9; M7 is flagged on in the parser capabilities; air not documented (GH5)
- **FluidNC**: depends on config: M7 mist and M8 flood only act if the machine config defines that coolant pin; M7.1 and M8.1 also parsed; air not documented (FN1)
- **Mach3**: partial: the code table says M7 mist and M8 flood, while the prose in the same chapter says M7 flood and M8 mist; M9 off; air not documented (MX3 Figure 10.7, §10.8.4)
- **Mach4**: yes: M7 mist, M8 flood, M9 all off; air not documented (MX4 Ch.5)
- **UCCNC**: yes: M7 mist, M8 flood, M9 all off; air not documented (UC1 §4 (Coolant Control))
- **RepRapFirmware**: no: M7, M8 and M9 are not implemented; they run the macros M7.g, M8.g and M9.g where the board has them. M106 is a fan (RR5, RR6)
- **Marlin**: depends on build option COOLANT_CONTROL: M7 mist, M8 flood, M9 off; M8 and M9 also switch air assist (AIR_ASSIST) when enabled (MA6, MA7)
- **Masso**: yes: M7 mist and M8 flood each need an output assigned in setup; M9 off; M8 and M9 have laser air-assist variants; air for milling not documented (MS2 (M07, M08))
- **Centroid CNC12**: yes: M7 mist, M8 flood, M9 off; M39 air drill is separate; air blast not documented as coolant (CE1 §13.10 to §13.12, §13.22)
- **PlanetCNC**: yes: M7 mist, M8 flood, M9 both off; M17 and M18 are also listed; air not documented (PL2 (M7 to M9))

### Optional stop M1 and stop M0

- **LinuxCNC**: yes: M0 always pauses; M1 pauses only when the optional-stop switch is on (LC3 §2)
- **Tormach PathPilot**: yes: M0, M1 (PP2, PP3)
- **grbl**: partial: M0 pause is accepted; M1 is accepted and ignored (GR3 (M case))
- **grblHAL**: yes: M0 pause; M1 pauses only if the optional stop is enabled (control signal or sender flag) (GH5 (M1 case))
- **FluidNC**: partial: M0 pause; M1 accepted and ignored (optional stop not supported) (FN1)
- **Mach3**: yes: M0 always; M1 only if the optional stop switch is on (MX3 §10.8.1)
- **Mach4**: yes: M0 mandatory (spindle also stops), M1 the same with the optional stop switch on (MX4 Ch.5, MX5 Ch.5). The guides do not say that the spindle starts again, so the program starts it (`spindle.restart_after_stop`, #38)
- **UCCNC**: yes: M0, M1 and M60 all stop the program (M1 is not conditional on an optional-stop switch) (UC1 §4 (Program stop))
- **RepRapFirmware**: partial: M0, M1 and M2 all end the job; none is a pause. M291 S3 shows a message and waits for OK, or ends the job on Cancel; it needs Duet Web Control or a PanelDue, and does not wait for the moves before it, which M400 does. M226 pauses the job (RR5)
- **Marlin**: partial: M0 pauses and waits; M1 is a deprecated alias of M0, so it always stops. A build with neither a display controller nor EMERGENCY_PARSER ignores both. S and P are a time after which the program goes on, and the source finds them inside the message too (MA5, MA9)
- **Masso**: yes: M0 always; M1 only when Optional Stop is switched on (MS2 (M00, M01)). What the spindle does is not documented. Axes jogged in a pause go back to where they stood at Cycle Start (MS4)
- **Centroid CNC12**: yes: M0 stops for operator; M1 pauses only if optional stops are turned on (CE1 §13.3, §13.4). What the spindle does is not documented. Jogging in M0 needs bit 5 of parameter 10 (CE3)
- **PlanetCNC**: yes: M0 pause; M1 pause only if Optional Pause is enabled (PL2 (M0, M1))

### Program end M2, M30

- **LinuxCNC**: yes: M2 and M30 end the program and reset modal state (LC3 §3)
- **Tormach PathPilot**: yes: M2, M30 (PP2, PP3)
- **grbl**: yes: M2, M30 end and reset (GR1, GR3)
- **grblHAL**: yes: M2, M30 (and M60) (GH5)
- **FluidNC**: yes: M2, M30 (FN1)
- **Mach3**: yes: M2 (stay on the M2 line) and M30 (rewind); reset effects depend on Configure > Logic (MX3 §10.8.1)
- **Mach4**: yes: M2 (no rewind) and M30 (rewind), both reset defaults (MX4 Ch.5)
- **UCCNC**: yes: M2 end; M30 end and rewind (UC1 §4)
- **RepRapFirmware**: partial: M2 ends the job, from 3.5; M30 deletes a file (RR5)
- **Marlin**: no: M2 not listed and M30 deletes an SD card file (MA7)
- **Masso**: yes: M2 ends without rewind; M30 rewinds and takes an L repeat count (MS2 (M02, M30))
- **Centroid CNC12**: partial: M30 is posted at the end of a program and by default does nothing; M2 restarts the program from the first line after moving Z home (CE1 §13.19, §13.5)
- **PlanetCNC**: yes: M2 and M30 (PL2)

### Program start and end: percent, O number

- **LinuxCNC**: yes: percent lines are optional (a program ends at M2/M30 or a pair of percent lines); O words are flow control and subroutines (LC1 §21, §2.3.2)
- **Tormach PathPilot**: partial: Tormach says not to use percent signs at the program start or end; O words are used for subprograms (PP2 (Comments, line numbers, program numbers))
- **grbl**: no: percent lines are not accepted (the parser expects a letter); no O words (GR3, GR4)
- **grblHAL**: no: percent handling in the parser source; O words only via NGC expressions and macros (build option) (GH5, GH6, GH1)
- **FluidNC**: not documented: (a percent character is handled inside comments for message formatting only)
- **Mach3**: partial: a line starting with % is a comment; O is a subroutine label (1 to 5 digits) (MX3 §10.5.5, §10.5.2)
- **Mach4**: partial: a final % after M30 is suggested only so the last line has an end of block; O numbers label subprograms (MX4 Ch.1 (Format), Ch.5 (M98))
- **UCCNC**: not documented
- **RepRapFirmware**: not documented
- **Marlin**: not documented
- **Masso**: not documented
- **Centroid CNC12**: partial: no percent lines described; O is a program number, and numbers 9100 to 9999 extract subprograms (CE1 §11.2.6)
- **PlanetCNC**: not documented

### Line numbers N

- **LinuxCNC**: yes: optional N, may have a decimal part (LC1 §2.2)
- **Tormach PathPilot**: yes: N 0 to 99,999,999, not needed; a program has at most 999,999 lines (PP4)
- **grbl**: yes: N from 1 to 9999999 (error 27 otherwise) (GR2 (Line numbers))
- **grblHAL**: yes: N words parsed (GH5)
- **FluidNC**: not documented: in the parser pages checked
- **Mach3**: yes: N, 0 to 99999, at most five digits (MX3 §10.5.1)
- **Mach4**: yes: N sequence numbers (MX4 Ch.1 (Glossary))
- **UCCNC**: not documented
- **RepRapFirmware**: yes: N word parsed, with checksums (RR5, RR3)
- **Marlin**: partial: a line with N and no checksum is refused with an error (MA9)
- **Masso**: yes: N is optional and has no effect on execution (MS1 (N))
- **Centroid CNC12**: yes: N block numbers are optional (CE1 §11.2.5)
- **PlanetCNC**: not documented

### Maximum line length

- **LinuxCNC**: yes: 256 characters (LC1 §2)
- **Tormach PathPilot**: yes: 256 characters, spaces and comments counted (PP4)
- **grbl**: yes: 80 characters by default (LINE_BUFFER_SIZE, a build option), error 11 when exceeded (GR5, GR2)
- **grblHAL**: yes: 256 characters plus terminator by default (build option) (GH6 (protocol.h))
- **FluidNC**: yes: 256-character line buffer (FN2)
- **Mach3**: yes: 256 characters (MX3 §10.5)
- **Mach4**: not documented
- **UCCNC**: not documented
- **RepRapFirmware**: yes: 256 characters (RR5)
- **Marlin**: depends on build option MAX_CMD_SIZE: 96 by default, so 95 characters, comments not counted. The rest of a longer line is dropped with no message (MA9)
- **Masso**: not documented
- **Centroid CNC12**: not documented
- **PlanetCNC**: not documented

### Comment styles

- **LinuxCNC**: yes: parentheses, and semicolon to end of line; only the last comment on a line is used (LC1 §2.3.3, §14)
- **Tormach PathPilot**: yes: in parentheses, and from a semicolon to the end of the line (PP4). PP2 only warns against a semicolon as an end-of-block character
- **grbl**: yes: parentheses and semicolon to end of line; both removed before parsing (GR4)
- **grblHAL**: yes: parentheses and semicolon (GH5 (protocol.c, source repository))
- **FluidNC**: yes: parentheses and semicolon to end of line; text in parentheses can be shown as a message (FN1)
- **Mach3**: yes: parentheses, and // to end of line; (MSG, text) shows a message; only the last comment on a line is used (MX3 §10.5.5, §10.5.6)
- **Mach4**: partial: parentheses comments appear in examples; semicolon not documented (MX4 Ch.5 (examples))
- **UCCNC**: partial: round brackets are mentioned as comments only inside expressions; program comments are not described in the pages read (UC1 §4.2)
- **RepRapFirmware**: yes: semicolon to end of line in every mode, and parentheses in CNC mode (RR5, RR3). A whole-line comment that starts with some words a slicer writes is read for the job's progress (RR3)
- **Marlin**: yes: semicolon to end of line; parentheses with build option PAREN_COMMENTS (MA8 (G-code overview, Comments), MA9)
- **Masso**: yes: parentheses only (no nesting); semicolon, and a comment on a line of codes, not documented. MSG is a command, not a comment (MS1 (Comments, MSG))
- **Centroid CNC12**: yes: a colon as the first character makes a visible comment line shown on screen; a semicolon starts an internal comment; parentheses are not described (CE1 §11.2.12, §11.2.13)
- **PlanetCNC**: partial: the pages show text in parentheses, and commands that are written as such a comment, for example `(print,text)`, `(msg,text)` and `(clear)`; no other form is described (PL5)

### Allowed characters

- **LinuxCNC**: partial: letters (any case), digits, signs, one decimal point, whitespace and the comment and structure symbols; other input is an error (LC1 §2)
- **Tormach PathPilot**: not documented
- **grbl**: partial: letters are upper-cased, spaces and comments removed; each word must be a letter and a number (GR2, GR4)
- **grblHAL**: not documented: (letters are upper-cased and comments stripped as in grbl)
- **FluidNC**: not documented
- **Mach3**: partial: case-insensitive outside comments; spaces and tabs allowed anywhere outside comments; anything not allowed is an error or ignored line; slash block delete (MX3 §10.5)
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
- **PP4**: the per-code and format pages under https://tormach.com/machine-codes/ (g-code-formatting-reference, about-g-code-programming-language, dwell-g04, feed-rate-mode-g93-g94-and-g95, set-blended-path-control-mode-g64, tapping-cycle-g84, boring-cycle-g86, tool-change-m06, canned-cycles-reference, straight-probe-g38-x, set-coordinate-system-g10-l20, return-to-predefined-position-g30-and-g30-1, set-output-state-m64-and-m65, supported-m-codes-reference), read in December 2026
- **PP5**: https://knowledgebase.tormach.com/pcnc-770/pathpilot-interface-pcnc-770 (4th axis)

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
- **GH8**: https://github.com/grblHAL/core/blob/master/settings.c (source repository, rotary axis settings)
- **GH9**: https://github.com/grblHAL/core/blob/master/planner.c and motion_control.c (source repository)

### FluidNC

- **FN1**: https://github.com/bdring/FluidNC/blob/main/FluidNC/src/GCode.cpp (source repository, parser; checked at the November 2026 tip)
- **FN2**: https://github.com/bdring/FluidNC/blob/main/FluidNC/src/Protocol.h (source repository, LINE_BUFFER_SIZE)
- **FN3**: https://github.com/bdring/FluidNC/blob/main/FluidNC/src/Spindles/Spindle.h (source repository, tool change hooks)
- **FN4**: https://github.com/bdring/FluidNC/wiki (project wiki; the maintained wiki at wiki.fluidnc.com could not be reached when this table was written)
- **FN5**: https://github.com/bdring/FluidNC/blob/main/FluidNC/src/Machine/Axis.cpp (source repository, axis config keys)
- **FN6**: https://github.com/bdring/FluidNC/blob/main/FluidNC/src/Spindles/Spindle.cpp (source repository, tool change)

### Mach3

- **MX3**: https://www.machsupport.com/wp-content/uploads/2013/02/Mach3Mill_1.84.pdf (Using Mach3Mill, release 1.84, chapter 10 G and M-code reference)
- **MX3b**: https://www.machsupport.com/wp-content/uploads/2013/02/Mach3Mill_Install_Config.pdf (Mach3Mill install and configuration guide, version 3, November 2008, §5.6.6, the general settings)

### Mach4

- **MX4**: https://www.machsupport.com/wp-content/uploads/2014/05/Mach4%20Mill%20GCode%20Manual.pdf (Mach4 CNC Controller Mill Programming Guide, version 1.0, 2014)
- **MX5**: https://www.machsupport.com/wp-content/uploads/2014/05/Mill%20GCode%20Programming.pdf (the same guide, version 1.1, build 3775, 2014)

### UCCNC

- **UC1**: http://www.cncdrive.com/UCCNC/UCCNC_usersmanual.pdf (UCCNC software installation and user's guide, manual 1.0047 for software 1.2113)
- **UC2**: https://www.cncdrive.com/forum/viewtopic.php?f=2&t=3862 and https://cncdrive.com/forum/viewtopic.php?f=4&t=769 (the vendor's forum, on G20 and G21; read as extracts of a search engine)

### RepRapFirmware

- **RR1**: https://github.com/Duet3D/RepRapFirmware/blob/main/src/GCodes/GCodes2.cpp (source repository, G and M code dispatch; checked at the November 2026 tip)
- **RR2**: https://github.com/Duet3D/RepRapFirmware/blob/main/src/GCodes/GCodes.cpp (source repository, arc moves, dwell, tool change macro names)
- **RR3**: https://github.com/Duet3D/RepRapFirmware/blob/main/src/GCodes/GCodeBuffer/StringParser.cpp (source repository, line parser)
- **RR4**: https://github.com/Duet3D/RepRapFirmware/blob/main/src/RepRapFirmware.h (source repository, NumCoordinateSystems)
- **RR5**: https://docs.duet3d.com/en/User_manual/Reference/Gcodes (the Duet G-code dictionary), read in December 2026 for #39. The cells that name no page of it still cite the source
- **RR6**: https://docs.duet3d.com/en/User_manual/Reference/Gcodes_not_implemented (the codes that RepRapFirmware does not implement), read in December 2026

### Marlin

- **MA1**: https://marlinfw.org/docs/gcode/G002-G003.html (arcs, workspace planes, I J and R forms)
- **MA2**: https://marlinfw.org/docs/gcode/G004.html (dwell)
- **MA3**: https://marlinfw.org/docs/gcode/G054-G059.html and https://marlinfw.org/docs/gcode/G053.html (workspaces, machine coordinates)
- **MA4**: https://marlinfw.org/docs/gcode/G080.html (motion mode; no canned cycles)
- **MA5**: https://marlinfw.org/docs/gcode/M000-M001.html (M0 and M1)
- **MA6**: https://marlinfw.org/docs/features/laser_spindle.html (spindle speed range, coolant, air assist)
- **MA7**: https://marlinfw.org/docs/gcode/M003.html, M004.html, M005.html, M007-M009.html, M030.html (spindle, coolant, SD file delete)
- **MA8**: https://marlinfw.org/docs/gcode/index.html (G-code overview: comments) and https://marlinfw.org/docs/gcode/G020.html, G021.html, G017-G019.html, T.html
- **MA9**: https://github.com/MarlinFirmware/Marlin (source repository, branch bugfix-2.1.x: `Configuration.h`, `Configuration_adv.h`, `src/gcode/queue.cpp`, `src/gcode/parser.cpp`, `src/gcode/lcd/M0_M1.cpp`), read in December 2026

### Masso

- **MS1**: https://docs.masso.com.au/supported-g-codes (index and the per-code pages under it: g02, g04, g10, g28, g30, g41, g53, g54-to-g59, g54.1, g73, g81, g82, g83, g93, g98, g20, t-tool-number, s-speed, f-feed-rate, n-number, comments, invalid-gcodes)
- **MS2**: https://docs.masso.com.au/supported-m-codes (per-code pages under it: m00, m01, m02, m03, m04, m06-tool-change, m07, m08, m09, m10, m30, m98-and-m99), read again in December 2026 (#40)
- **MS3**: https://docs.masso.com.au/masso-settings/axis-settings and https://docs.masso.com.au/quick-start-guides/rotary-axis, read in December 2026
- **MS4**: https://docs.masso.com.au/wiring-and-setup/tool-changers/mill-tool-changers/manual-tool-changer, https://docs.masso.com.au/wiring-and-setup/automatic-tool-length-calibration and https://docs.masso.com.au/getting-started-guides/machining-with-masso/keyboard-and-key-shortcuts/jog-back, read in December 2026

### Centroid CNC12

- **CE1**: https://www.centroidcnc.com/centroid_diy/downloads/operator_manuals/centroid-cnc12-mill-operator-manual.pdf (CNC12 Mill Operator's Manual, CNC12 V.5.42 and later; models Acorn, AcornSix, Hickory, Oak, Allin1DC, MPU11, M400, M39). Chapter 11 (program codes), chapter 12 (G-codes), chapter 13 (M-codes), chapter 15 (parameters)
- **CE2**: extracts of the CNC12 mill operator's manuals 4.12 to 4.20 and of the macro guide on https://www.centroidcnc.com, as a search engine shows them, December 2026: the documents themselves are files, which were not downloaded for #40
- **CE3**: extracts of the CNC12 release notes (5.10, 5.42) and of the table of licences on https://www.centroidcnc.com, read in the same way

### PlanetCNC

- **PL1**: https://cnc.zone/gcode/gcodes/gcodes (PlanetCNC G-code reference index and the per-code pages under it: g02, g04, g28, g41, g43, g43.1, g54.1, g64, g73, g81, g83, g84, g93, g98)
- **PL2**: https://cnc.zone/gcode/mcodes/mcode-m6 and the other m-code pages under https://cnc.zone/gcode/mcodes/ (M0, M1, M2, M3, M6, M7, M8, M9, M30)
- **PL3**: https://cnc.zone/gcode/order_of_execution (order of execution and modal groups)
- **PL4**: https://cnc.zone/gcode/gcodes/gcode-g81 and the pages gcode-g82, gcode-g85, gcode-g86, gcode-g10, gcode-g38.2, gcode-g33.1 and gcode-g90.2 beside it, and https://cnc.zone/gcode/other/othr-f (F on a line of its own), read in December 2026
- **PL5**: https://cnc.zone/gcode/comments/comment-print and the pages beside it
- **PL6**: https://cnc.zone/tng/settings/settings-motors, settings-motors_steps_per_unit, settings-motion_kinematics, settings-program_options_tool_change and settings-inputoutput_spindle
- **PL7**: https://cnc.zone/gcode/mcodes/mcodes, mcode-m10, mcode-m11, mcode-m62 and mcode-m64


## Engine support

What `fluut-post` does today (`post.rs`, `emit.rs` and the posts in `crates/fluut-post/posts/fluut`),
what each capability needs, and the fallback from the design: **emulate** (the engine writes
equivalent moves), **refuse** (posting stops with a message naming the Setup, the toolpath and what
is missing) or **drop with a warning**. The "Engine today" column was checked against the code. The
other two columns are the recommendation.

How the engine works today, in short: the post declares `arcs`, `helix`, `rotary`, `spline`,
`cycles`, `feed.rotary_method`, `line_numbering` and `output` (units, line ending, decimal
character, comment start and end, text substitutions, file size split, longest move). Everything
else is a template block (`header`, `footer`, `tool_change`, `spindle_on` and so on) that the
emitter calls on an event. The only warnings the emitter writes are for a dwell and a manual NC
item that the post has no block for, plus the warnings found while compiling the post. The engine
does not know what the controller accepts, so it cannot check output against it. (Before #87;
since #87 every post declares its dialect and posting checks each line against it. Since #84 the
comment start and end are the `comments` section, and `output` adds the longest line and the
characters the controller reads.)

| Capability | Engine today | Needs | Fallback |
|---|---|---|---|
| Axes, rotary A | Done in #88: `dialect.axes` lists the axes of each post (grbl X, Y and Z); the mixins `rotary-a`, `rotary-b` and `rotary-c` add a rotary axis by its letter, which the machine's axis must have; a rotary Setup, or an indexed one at an angle, is refused on a post without it. The axis lies along X whatever its letter: the model has no rotary axis about Z, and posting refuses one about Y. Before: `rotary.enabled`, `max_angle_per_line`, the `rotary-a` mixin; A words only through that mixin | A `rotary-b` mixin and an axis list per post (grbl has three axes) | Refuse a rotary Setup on a post without rotary axes |
| Rotary clamp and direction | Done in #69: the machine's clamp and unclamp codes are written around each turn (the `rotary_clamp` and `rotary_unclamp` blocks, else the codes as they are) and checked by the dialect; `fluut/linuxcnc-4x` accepts M64 and M65; a left-hand axis gets A with the other sign. Before: stored in the machine, not written | Each controller's codes in its post's dialect | Refuse a code the dialect lacks |
| Units G20 and G21 | Done in #88: `output.units` converts every value, `[UNITS]` writes its word in the header, the mixin `inch` sets the unit and the decimals, and a line with the other word is refused. Before: the root `header` hard-coded `G21` | The unit word in the header comes from the post unit, not a literal (the `inch` mixin) | Convert |
| Number format | `words.*` set decimals, trailing zeros, leading zero and sign | Nothing new; record each post's decimals as the controller allows | Convert |
| Arcs, per plane | `arcs.enabled` and `arcs.planes`; an arc the post cannot write becomes lines silently | A warning in `PostOutput.warnings` whenever an arc becomes lines (the design says every fallback that changes the machine's work is reported) | Emulate, with a warning |
| Arc centre forms | Done in #85: `arcs.max_sweep_deg` is a table with a limit per form (`ijk_incremental`, `ijk_absolute`, `r`; 0 for a form the controller does not read, at most 180 for `r`); I, J, K and R follow the form, so the root's blocks write any of them; the option `arc_form` chooses the form where it is a controller setting; an R arc is split until each part, solved as a controller does, is within the tolerance, else refused. Before: `arcs.centre_mode` (`ijk_incremental`, `ijk_absolute`, `r`), `min_radius`, `max_radius`, `max_sweep_deg`; validation requires `max_sweep_deg <= 180` for `r` | A separate sweep limit per centre form: Masso accepts R only up to 90 degrees. `ijk_absolute` exists and is the right switch for Mach3 and Centroid, where it is a controller setting | Emulate: split sweeps (exists); refuse where splitting cannot meet the tolerance |
| Helix | Done in #85: the root's helix blocks write the centre words of each plane; the root declares XY, LinuxCNC and grbl all three; a block without a declared plane's words is an error. Before: `helix.enabled` and `helix.planes` (default XY only) | Planes per post | Emulate: lines (exists, silent; add a warning) |
| Inverse time | Done in #116: `feed.rotary_method = "inverse_time"` is the default of the engine and of the rotary mixins; it writes G93 for rotary cuts, with F from the way of the tool tip on the part and as many digits as 1 % needs, and G94 before anything else and at the start of each file. `degrees` is for a cut that only turns: a controller in G94 reads F along X, Y and Z where one of them moves, so a cut that does both is refused. `linear_only` (imported posts) refuses a toolpath with a cut more than 2 times too fast, and warns from 1 %. Before: `degrees` was the default and was written for every rotary cut | Nothing for the controllers that have it. Marlin has no G93: its post needs `degrees`, and cannot cut while the axis turns and another moves | Refuse the cut, or warn where it is a little too fast |
| Feed limits | Done in #83: `feed.max` (mm/min, 0 for none); a faster line, arc or cycle is written at it with the warning "feeds clamped"; rotary feeds are not checked. Before: none | `feed.max` per post (grbl `$110` to `$112`; Masso axis maxima apply) | Clamp with a warning |
| Path control | Done in #85: `path_control.codes` (the root and LinuxCNC G61, G61.1 and G64; grbl none, since its G61 does nothing), `path_control.tolerance` (`program`, `inch`, `none`), the options `path_control` (`none`, `exact_stop`, `blend`) and `blend_tolerance` (mm), and the `path_control` block after the header of each file; LinuxCNC's default is a blend within 0.01 mm. The Q word is not written. Before: not modelled; the LinuxCNC post writes `G64 P0.01` as a literal in its header | A `path_control` option: none, exact stop, blend with an optional tolerance; the unit of the tolerance varies (PathPilot wants inches) | Drop with a warning |
| Dwell | Done in #83: templates get `[DWELL]` (seconds) and `[DWELL_MS]`, `[CYCLE_P]` and `[CYCLE_P_MS]`; `dwell.min` and `dwell.max` clamp with the warning "dwells clamped"; the root's dwell lines have ids, so a millisecond controller patches them. Before: `dwell` block; `[DWELL]` is always seconds; a missing block skips the dwell with a warning | `dwell.units` (seconds or milliseconds: UCCNC, Masso, and Mach3 by a setting), a minimum and a maximum (Centroid 0.01 to 327.67 seconds) | Convert; clamp with a warning |
| Canned cycles | Done in #86: a `cycle_<kind>` block per kind (`cycle_drill`, `cycle_spot`, `cycle_peck`, `cycle_chip_break`, `cycle_tap`, `cycle_ream`, `cycle_bore`) holds the controller's words and declares the kind; the option `cycle_return` is G99 or G98 (its choices are what the controller has), with the toolpath's own heights between holes in both; `cycles.every_hole` for a code that is not modal (G33.1); `cycles.tap_feed` is F per minute or per revolution (G95, written by the engine), and `[CYCLE_PITCH]` a pitch word. A tap is refused without a block, a pitch, a spindle speed or a switched spindle, and above `feed.max`. LinuxCNC taps with G84 or, by the option `tapping`, G33.1. Left-hand tapping (G74) is not written: toolpaths only turn the spindle clockwise. Before: `cycles.supported` (drill, spot, peck, chip break, ream, bore); anything else is expanded into moves; tapping refuses | Per-kind templates for the controller's words (G84 differs in every dialect: floating, rigid, pitch word), G98 and G99 as an option | Emulate (exists); tapping: refuse (exists) |
| Cutter compensation | `cutter_comp_*` blocks; a missing block refuses | Per-post limits (Masso: XY plane, linear lead in and out, no D word) | Refuse (exists) |
| Tool change | Done in #80: the machine's `tool_changer.style` (`one_file_per_tool`, the default, `pause`, `m6_touch_off`, `m6_tool_table`; with no machine, M6 where the post has it, else a pause) and the post's `tool_change.styles` and `m6_note`; the pause writes the safe retract, park, `tool_pause`, and `tool_probe` or the touch plate's `tool_probe_cycle`. Before #80: the `tool_change` block runs after the engine stops the spindle and coolant; there is no method, no pause, no re-probe and no per-tool file; `machine.tool_changer` reaches templates but nothing branches on it | `tool_change.method` (`atc`, `m6_manual`, `pause`, `none`), the pause sequence and the one-file-per-tool split from the design; the engine must write the safe retract and park itself | Pause: spindle off, retract, park, M0 with a message. None: split by tool (default) or refuse |
| Tool length offset | Done in #81 and #80: `tool_length.method`, the `tool_length` block, `touch_off_g43` and `m6_applies_length`; the style decides where `G43 H` is written. Before: only the literal `G43 H[T]` that the LinuxCNC post adds after `M6` | `tool_length.method`: `g43_h`, `g43_1`, `none` (Masso, Marlin and RepRapFirmware have no G43; grbl has only G43.1) | None with several tools: a re-probe or one file per tool, else refuse |
| Work offsets | Done in #82: `work_offsets.codes` and `work_offsets.numbered` (a prefix and a range, such as `G54.1 P` 1 to 500 or `E` 1 to 18); posting refuses a Setup's offset the post does not list and writes it in the post's form; the Setup's list offers the offsets of the post chosen for Post; the dialect check takes G54 to G59.3 and G54.1 from the declaration. The root and LinuxCNC have nine, grbl six. Before: `[WORK_OFFSET]` was the Setup's free text, and nothing checked it | A list of available offsets per post and the code form (grbl six; Mach3 six and `G59 P`; Mach4 `G54.1 P` to 248; Masso `G54.1 P` to 100; Centroid six and `E1` to `E18`; PathPilot `G54.1 P` to 500; LinuxCNC nine) | Refuse a Setup whose offset the post cannot write |
| Machine moves G53 | Done in #80: `machine_moves.g53`, used by the pause's safe retract (`G53 G0 Z` to the top of the machine's Z travel). Before: no support | A `machine_moves` flag; the retract in the tool change sequence needs it | Emulate: retract to the safe Z in work coordinates, with a warning |
| Park and home | Done in #80 for the pause and, with the machine's `park.at_end`, the program end: `park.g28` (`stored`, `homing`, `none`), `park.g30` (`stored`, `none`), `park.method` and `park.position`. Before: no support; the root `footer` is only `M30` | `park.method` (`g28`, `g30`, `g53`, `none`) and a position option; the meaning differs (RepRapFirmware and Marlin G28 is homing; Masso G28 is machine home and G30 a parking table) | Drop with a warning |
| Probing cycle | Done in #80 for the re-probe of a pause: `probe.g38_2` and the `tool_probe_cycle` block, from the machine's `[touch_plate]`; LinuxCNC (`G38.2`, `G10 L20 P0`) and grbl 1.1 set it, the root does not, since this table has no probing row for the other controllers. Before: no support | Per-controller probing words (Mach3 `G31`) and the way each sets the work offset | Emulate: the `tool_probe` stop, with a warning |
| Spindle | Done in #83: `spindle.controlled` (false: the `spindle_prompt` block, else dropped with a warning; also dropped with a warning where `spindle_on` or `spindle_off` is unset), the root option `spindle_start_delay` (a dwell after each start). M4 is not declared: toolpaths never ask for it. Before: `spindle_on` and `spindle_off` blocks, written on a change | `spindle.start_delay`, `spindle.min_rpm`, `spindle.max_rpm`, `spindle.controlled` | Clamp with a warning; not controlled: an M0 prompt (option) or drop with a warning |
| Spindle range | Done in #83: `spindle.min_rpm` and `spindle.max_rpm` clamp with the warning "spindle speeds clamped" (0 rev/min is left alone). Before: none | As above | Clamp with a warning |
| Coolant | Done in #83: `coolant.kinds` (flood, mist; grbl flood only); the root's codes are the options `coolant_flood_code` and `coolant_mist_code`; another kind, or no `coolant_on` block, is dropped with the warning "coolant left out". Air is not a kind yet. Before: `Coolant` is off, flood or mist; `coolant_on` and `coolant_off` blocks with `state.coolant` | `coolant.kinds`; Mach3's manual contradicts itself on M7 and M8, so the code per kind must be an option; RepRapFirmware has none | Drop with a warning |
| Optional stop and stop | Done in #83: `optional_stop.method` (`native`, `stop` with the warning "optional stops written as stops", `drop` with "optional stops left out"); grbl uses `stop`, since it ignores M1. Before: `manual_nc` markers `stop` and `optional_stop` | A per-post mapping: where M1 always stops or is a sleep (Marlin, UCCNC, RepRapFirmware) the marker must become M0 or be dropped | Emulate with M0 and a warning, or drop |
| Program end | The root `footer` is `M30`; no per-post choice | A `program_end.code` option: M30 deletes a file on RepRapFirmware and Marlin, does nothing on Centroid, where M2 restarts the program | None is safe: refuse a post that does not declare an end code |
| Percent, O number | Line numbers are skipped on a line that starts with `%`; nothing else | `program.start` and `program.end` blocks and an `o_number` option | Emulate (strip or add) |
| Line numbers | Done in #84: `line_numbering.maximum` is the highest number the controller reads (the root 99999, grbl 9999999); numbering starts again after it with the warning "line numbers restarted", and `start` must be no higher. Before: `line_numbering` (start, increment, maximum, prefix), restarting without a word | A hard limit per post (grbl N up to 9999999; Mach3 99999) | Emulate: restart (exists) |
| Maximum line length | Done in #84: `output.max_line_length` (0 for none; the root 256, grbl 80): a longer comment is shortened from its end, or left out where not one character of it fits, with the warnings "comments shortened" and "comments left out"; FluutCAM's own comment lines (provenance, the tool of each file) are wrapped onto more lines instead; a line of codes still too long is refused by the dialect check, which lists every such line. Before: none | `output.max_line_length`; grbl is 80 by default (a build option), most others 256 | Emulate: shorten or drop comments; refuse a motion line that cannot fit |
| Comment styles | Done in #84: `comments.styles` lists the forms the controller reads (`parentheses`, `semicolon`, `colon_line`, and `apostrophe` for imported posts), and FluutCAM writes its own comments in the first; `comments.nesting` (false by default) says whether parentheses nest. The dialect check skips only declared forms and refuses any other, and a nested parenthesis where they do not nest. User text inside a comment in parentheses has its parentheses written as square brackets, with the warning "parentheses in comments written as brackets" (this replaces the root's `substitute_values` bracket swap of #87). The root lists parentheses; LinuxCNC and grbl add semicolon. Before: one `comment_start` and `comment_end`; a `comment` block | A set of styles (parentheses, semicolon, colon line) and which are legal; parentheses cannot nest (Mach3, Masso); Centroid has no parentheses | Emulate: reshape or strip comments |
| Allowed characters | Done in #84: `output.characters` (`ascii`, printable ASCII, the default and every built-in; or `unicode`, any but control characters). User text (tool, toolpath, Setup and machine names, the file notes, a manual NC comment, the date and time, the project name in the provenance) gets `output.substitute_values`, then each character outside the set is replaced from a built-in table (letters with marks by the letter, typographic punctuation by its plain form, line breaks and tabs by a space), with the warning "characters replaced". The dialect check refuses any line with a character outside the set, so a character with no replacement stops the post. Before: `output.substitute` and `substitute_values` | A per-post allowed set, applied to user text; Masso silently skips a whole line that holds an unprintable character | Emulate: replace; refuse a character with no replacement |
| Dialect check | Done in #87: every post declares `[dialect]` (`g_codes`, `m_codes`, `words`, `integer_words`, `max_digits`, `percent`; a child adds and removes codes with `add_<list>` and `remove_<list>`); the checker adds the codes the other declarations cover (`dialect::governed`: arcs, cycles, cutter compensation, tool length, G53, park, probe, inverse time, M6, rotary words, O and `%`) and reads every output line. Imported posts declare what their own lines write, as strictly: the importer warns of each `.pp` line the check will refuse (`import.pp.dialect`). Before: none | A checker generated from the declared capabilities that rejects any word, code or form the controller does not accept (design, Validation) | Refuse, in the app and on the command line as in tests (the maintainer's decision): posting stops and writes nothing, listing every such line by reason (ten per reason, then a count), each with its Setup, toolpath and line |

### Gap list for phase 2

In rough order of how much each protects the user from wrong output. Each can be one issue. The
controllers listed are the ones that need it.

1. **Safe program end.** RepRapFirmware and Marlin: M30 deletes a file. Centroid: M30 does nothing and M2 restarts the program. The root post must not write `M30` blindly. Every post declares `program_end.code`.
2. **Tool change methods, pause and one file per tool.** grbl, FluidNC, Marlin and RepRapFirmware; grblHAL by mode; Mach3, Mach4 and UCCNC by macro or setting; Centroid by parameter 6. This is the central piece of the design.
3. **Tool length offset method.** Masso, Marlin and RepRapFirmware have no G43; grbl has only G43.1; PathPilot and Centroid want G43 with the tool change. A literal `G43 H[T]` is wrong for these, and Masso would skip the line silently.
4. **Work offset validation and code form.** All controllers. Refuse a Setup the post cannot write. Done in #82.
5. **Dwell units and range.** UCCNC and Masso in milliseconds, Mach3 by setting, Centroid in a bounded range. Done in #83.
6. **Warnings for every fallback.** Arcs, helixes, dwell, coolant, park. The window must show them.
7. **Line length and comment styles.** grbl 80 characters, Masso and Centroid comment forms, Mach3 and Masso without nested parentheses. One program form model. Done in #84, with the allowed characters and the line number limit.
8. **Arc form limits per centre mode.** Masso R up to 90 degrees; Centroid and Mach3 IJK absolute as a controller setting. Split `max_sweep_deg` by centre form. Done in #85.
9. **Spindle: start delay, range, M4 availability.** FluidNC M4 only on reversible spindles; Marlin range clamp; UCCNC pulley range. Done in #83, except M4, which no toolpath asks for yet.
10. **Coolant kinds and the code per kind.** Mach3's manual is inconsistent; RepRapFirmware has no M7, M8 or M9. Done in #83.
11. **Park, home and G53.** The meaning differs between controllers; the tool change pause needs it.
12. **Optional stop mapping.** Marlin, UCCNC and RepRapFirmware. Done in #83 (grbl too, which ignores M1).
13. **Canned cycle word variants and tapping.** G84 in every dialect, G98 and G99, G86 absent on Centroid, Masso has only G73, G81, G82 and G83. Done in #86; the words of each controller come with its post.
14. **Path control option.** G61 and G64 with P and Q on some controllers only. Done in #85, without Q.
15. **Dialect check** generated from the declarations. It protects the user on controllers that silently skip a bad line (Masso) or that have no interpreter we can run in CI. Done in #87: a later issue that adds a declaration adds the codes it covers to `dialect::governed` and takes them out of the built-in `[dialect]` lists.
16. **The tree's other pieces:** rotary B and C mixins, axis lists, the inch mixin. Done in #88.

## Layer tree check

The design's tree, checked against the table. Each parent is confirmed or changed, with the reason
from the cells above.

```
fluut/gcode                RS-274/NGC core
├─ fluut/linuxcnc          confirmed
│  └─ fluut/pathpilot      confirmed (built in #36)
├─ fluut/planetcnc         at the root (built in #36)
├─ fluut/grbl              confirmed
│  ├─ fluut/grblhal        confirmed
│  └─ fluut/fluidnc        confirmed (parent stays grbl, not grblhal)
├─ fluut/mach3             confirmed (built in #38)
│  └─ fluut/mach4          confirmed (built in #38)
├─ fluut/uccnc             moved to the root: not under Mach3 (built in #38)
├─ fluut/reprap            confirmed, with a 4-axis version (built, #39)
├─ fluut/marlin            confirmed (built, #39)
├─ fluut/masso             confirmed, with a 4-axis version (built, #40)
└─ fluut/centroid          confirmed, with a 4-axis version (built, #40)
```

- **PathPilot under LinuxCNC: confirmed.** The supported lists match, and so does the G64 P and Q
  form. The differences are blocks to patch: no G43.1, G30 before M6, the G64 tolerance in inches,
  G54.1 P to 500. G43 stays on the line after M6, which Tormach's pages show as well.
- **grblHAL under grbl: confirmed.** The grblHAL parser is grbl's with additions (M6 modes, G43,
  G73 and G81 to G83, G98 and G99, G59.1 to G59.3, up to six axes, a 256-character line). Where the
  grbl post removes cycle and tool blocks, grblHAL puts them back by patch.
- **FluidNC under grbl, not grblHAL: confirmed.** Its parser has no canned cycles and no G43 H,
  like grbl, but adds G59.1 to G59.3, M6 through macros or an ATC section, and a 256-character line.
- **UCCNC: moved from Mach3 to the root.** UCCNC's own G-code descriptions follow the LinuxCNC and
  NIST wording, not Mach's. It differs from Mach3 in dwell units (milliseconds), no G90.1, G61.1 and
  G64 with its own parameters, M1 as a plain stop, six work offsets only, and a G84 with a pitch
  word. A child of Mach3 would patch most of what it inherits. The recommendation is a root child
  with a `dwell-ms` mixin. If the maintainer wants fewer layers, LinuxCNC is a closer second choice
  than Mach3.
- **Mach4 under Mach3: confirmed.** Mach4 adds G54.1 P1 to P248 (G59 P7 and up is the legacy form),
  explicit G90.1 and G91.1, rigid tapping codes G84.2 and G84.3, and a Lua macro for M6. Its code
  table agrees with Mach3's table on mist and flood, so the Mach3 contradiction needs its own
  option.
- **PlanetCNC: at the root.** Its reference lists the LinuxCNC set (G43.1, G54.1 P, G64 P, G90.1,
  G5, G33.1, G38.x), and this table first moved it under LinuxCNC for that. When the post was
  built (#36) it would have changed the comment forms, the path control default, the tapping
  option and block, the touch plate, the codes and every cycle, and kept only the helix planes and
  the `G43` line. It extends the root.
- **RepRapFirmware, Marlin, Masso, Centroid: confirmed under the root.** None shares a parent's
  dialect closely enough to inherit it. Their differences are large: no M30, no M7 to M9, no G43 and
  no cycles (RepRapFirmware, Marlin); skipped invalid lines, millisecond dwell, no G43 and four
  cycles (Masso); M2 restarts the program, `:` and `;` comments, E words (Centroid).

New shared mixins the table calls for, beyond the design's list: `dwell-ms`, `no-tool-length`,
`program-end-m2`, `comment-semicolon`, `comment-colon-line`, `line-length-80`, `no-percent`,
`workoffsets-6`, `workoffsets-extended-p`.

### Post options each controller needs

Every controller also takes the shared options: tool change style (`one_file_per_tool` or `pause`),
`spindle_start_delay`, `park_position`, `safe_z`, the available work offsets, units and decimals.
The names are sketches for the builder.

| Controller | Options the table says it needs |
|---|---|
| LinuxCNC | `tool_change_position` (an INI setting), `path_blend_tolerance`, `rigid_tap` (G33.1 or G84), coolant kinds wired in HAL, `spindle_range` (INI) |
| PathPilot | `clear_before_tool_change` (G30 before M6), `path_blend_tolerance_inch`, `extended_offsets` (G54.1 P to 500), `fourth_axis_a` |
| grbl | `tool_change_style` (default one file per tool), `mist_available` (build option M7), `max_line_length` (80 by default), `spindle_min_rpm`, `spindle_max_rpm`, `three_axes_only` |
| grblHAL | `tool_change_mode` (`$341`, 0 to 4), `compatibility_level` (G59.1 to G59.3), `tool_table_enabled` (G43), `cutter_comp_built_in`, `axes_count`, `rotary_axis_letter`, `max_line_length` (256) |
| FluidNC | `tool_change_macro_defined`, `coolant_available` (mist, flood), `spindle_reversible` (M4), `axes_count`, `max_line_length` (256) |
| Mach3 | `ij_mode` (incremental or absolute), `dwell_units`, `tool_change_macro`, `mist_flood_codes`, `g59_p_offsets`, `end_reset_options` (built in #38: `G91.1` in the header instead of `ij_mode`, `dwell_units`, `stop_after_m6`, the root's coolant codes) |
| Mach4 | `m6_macro`, `extended_offsets` (G54.1 P to 248), `rigid_tap_code`, `mist_flood_codes` (built in #38 with Mach3's options; its `dwell_units` has the one choice, seconds with a decimal point) |
| UCCNC | `m6_mode` (ignore, wait, macro), `spindle_pulley_range`, `g73_backoff`, `tap_pitch_word` (built in #38: `dwell_units`, which the manual has a setting for, and `stop_after_m6`) |
| RepRapFirmware | Built in #39: `cnc_mode` (M453 first), `spindle_number`, `stop_after_tool_change`. Coolant by macros is a machine override (`coolant.kinds` and `dialect.add_m_codes`); a stop is M291, since M0 and M1 end the job |
| Marlin | Built in #39: `rapid_feed` (the F of every G0), `spindle_control` (a prompt, or M3 S in rev/min), `work_offset_codes`. Each other build option is a machine override (`arcs.enabled`, `helix.enabled`, `coolant.kinds`, `work_offsets.codes`), all off by default. Percent and PWM units of S are not offered: a post cannot calculate them |
| Masso | Built in #40: `stop_after_m6`. The rest is fixed: IJK from the start, tool numbers 1 to 100 (`dialect.tool_numbers`), `G54.1 P` to 100, no tool length code, dwells in milliseconds, and each mode on a line of its own |
| Centroid | Built in #40: `arc_form` (parameter 2) and `stop_after_m6` (instead of one for parameter 6). The rest is fixed: E1 to E18, a dwell of 0.01 to 327.67 s, no end code, `;` and `:` comments |
| PlanetCNC | `m3_m6_scripts` (the controller's M3 and M6 script files), `extended_offsets` (G54.1 P), `rigid_tap_sync` (a setting), `peck_cycle_words` (H, Q, E, D, P) |

## Interpreters for CI

Phase 4 of the plan runs post output through a free interpreter. What was found, and what each
needs on a GitHub-hosted Linux runner. Nothing was built or run for this table: the notes come from
the projects' documentation, packaging files and build files. Each row says what must still be
confirmed.

| Interpreter | Checks | Headless | How to get it | To confirm |
|---|---|---|---|---|
| `rs274`, LinuxCNC's standalone interpreter | LinuxCNC, and as the closest free proxy for PathPilot (Tormach's pages read here do not say how related they are) | Yes. A command-line program: `rs274 -g file.ngc` runs a program in batch mode and prints the canonical machine calls (moves, offsets, tool changes) or the interpreter error. LinuxCNC's own packaging test does exactly this and compares the output with a stored result. `-t` takes a tool table and `-v` a parameter file | `apt install linuxcnc-uspace` ships `/usr/bin/rs274`. The package is in Debian 13 (2.9.4), in Debian 12 (a 2.9.0 pre-release snapshot) and in Ubuntu universe (2.9.4 for 26.04). Or build from source: `./configure --with-realtime=uspace` in the `src` folder, then `make ../bin/rs274` | That the runner image's Ubuntu release carries the package (24.04 not checked); otherwise a Debian 13 container, or the source build with its build dependencies |
| grbl simulator and its `gvalidate` | grbl 1.1 | Yes. `gvalidate GCODE_FILE` checks that grbl parses the file with no errors; the simulator takes G-code on its serial stream | Clone `grbl/grbl-sim` into the grbl source tree, then `make new` (Linux). The last commit is from 2018 and the README calls it experimental | That it builds against the 1.1h source with a current gcc; which grbl release to pin |
| grblHAL Simulator | grblHAL; grbl 1.1 only if it can be built at the grbl-compatible level | Yes. CMake builds `grblHAL_sim` and `grblHAL_validator`. The simulator takes G-code on its serial stream or a telnet port; `-t 0` runs as fast as possible and `-b` writes each executed block to a file. It needs the `core` and `Plugin_SD_card` submodules | `git clone --recurse-submodules https://github.com/grblHAL/Simulator`, then `cmake` and `make` | Whether it can be built with a chosen `COMPATIBILITY_LEVEL` and a multi-axis build, so one binary could check the grbl family |
| FluidNC native build | FluidNC | Possibly. The repository has a native Linux PlatformIO environment (`linux_x86_64`) that builds the firmware sources for a PC, and a `tests` environment. The repository's G-code fixture tests need real hardware | `pio run -e linux_x86_64` | Whether the native binary reads G-code from a pipe or file with no hardware; if not, grblHAL's validator is the nearest check |
| Marlin native build | Marlin (milling is secondary) | Possibly. `linux_native` builds a native executable; the simulator environments need SDL2 and OpenGL | `pio run -e linux_native` | Whether a CNC-configured build runs from a file. Low priority |
| none found | RepRapFirmware | The firmware has a simulation mode, but it runs on the board | | |
| closed controllers | Mach3, Mach4, UCCNC, Masso, Centroid, PlanetCNC, PathPilot | Not evaluated for any free headless interpreter | | Rely on the dialect check and maintainer UAT, as the design says |

Recommendation: run LinuxCNC's `rs274` for the LinuxCNC post and `gvalidate` or the grblHAL
validator for the grbl family first, as part of the first family that can use them (plan phase 4).
They give a real parse of the output, and `rs274` also gives a canonical move list that can be
compared with the toolpath. Treat the FluidNC and Marlin builds as later work. Everything else
depends on the dialect check generated by the engine.

### What CI runs (issue #130)

The `interpreters` job of `.github/workflows/ci.yml` posts the reference suite, runs the programs
and compares the path the interpreter reports with the toolpath
(`crates/fluut-post/tests/interpreters.rs`): ends of moves, arcs with their direction and plane,
feeds, units, spindle, coolant, tool changes and length offsets, drilling and tapping cycles and
the rotary axis, in millimetres and inches. Programs broken on purpose must be refused.

| Posts | Run through | Pinned | Licence |
|---|---|---|---|
| `fluut/gcode`, `fluut/linuxcnc`, `-4x`, `fluut/pathpilot`, `-4x` | LinuxCNC's `rs274` | Debian `linuxcnc-uspace` 2.9.4-2+deb13u1 from snapshot.debian.org, by SHA-256 | GPL-2.0-or-later |
| `fluut/grbl` | Grbl 1.1h's g-code parser | gnea/grbl commit `40eb439bf2afc4c6f3003836c396e183ba72c45b` | GPL-3.0 |
| `fluut/grblhal`, `-4x` | grblHAL's validator | grblHAL/Simulator commit `e95f5c0982898d501623046c4dbae8152d2c744a` with core `c08167df5d4482527ae7d855010e69193aec28bf` | GPL-3.0 |

`rs274` stands in for PathPilot, which is a fork of LinuxCNC: it is not Tormach's interpreter.

The licences allow running and building these programs. Nothing of them is in this repository or
in FluutCAM: no code, table or test program. CI downloads them, builds them together with the
small harness files of `tests/interpreters` (ours, MIT OR Apache-2.0), runs them and throws the
result away; nothing built from them is distributed.

## Cells least sure of

These are the cells most worth a second look before a post relies on them.

- **Mach3 coolant:** the code table and the prose in the same chapter disagree on whether M7 is
  mist or flood.
- **Marlin (partly), RepRapFirmware (partly), FluidNC, grbl, grblHAL:** many cells cite firmware
  source, not a maintained user manual, because the FluidNC wiki site could not be read. #39 has
  read the Duet G-code dictionary for the cells its posts use. Source can differ from documented behaviour. The Marlin cells cite the
  project's documentation repository.
- **grblHAL:** the wiki list of cycles names G73, G81, G82 and G83, while the parser also accepts
  G84, G85, G86 and G89; those cells are `partial`. Work offsets G59.1 to G59.3 depend on the
  compatibility level, and the wiki pages describe the levels differently.
- **PathPilot:** Tormach's G-code reference and its post processor guidelines differ in places
  (G59.3 and G99 are missing from one page, G54.1 P is on the other).
- **UCCNC:** G20 and G21 are not in the manual's G-code list. That UCCNC has no such codes is from
  its vendor's forum, not from the manual. What was added in #38 (the dwell setting, the rollover)
  was read as extracts of the manual, which was too large to fetch: what G84 and G86 do with the
  spindle, and how the rotary setting works with G93, should be read in it.
- **Mach4 dwells:** the two editions of the programming guide disagree on a P without a decimal
  point. No code or setting is named that chooses.
- **Masso:** what G2 does in G18 and G19, full circles, the spindle at M0 and the longest line are
  not documented (#40). The pages carry no
  firmware version except where a cell says so.
- **Centroid:** the M2 and M30 cell reads the manual literally (M2 restarts the program, M30 does
  nothing by default). It is the most surprising result and should be tested on the maintainer's
  machine before the post ships. The post writes neither code (#40). Its cells and what #40 added
  rest on extracts (CE2, CE3), not on the whole manual: angles beyond 360 degrees, a `G43 H` with
  no move, `Q` in a tap that is not rigid and the spindle at M0 should be read in it.
- **Not said for #39:** whether RepRapFirmware's M226 keeps a zero that is set while the job is
  paused (the post does not use M226); whether an M291 message shows where no screen is
  connected; what an axis does at an angle beyond 360 degrees; whether Marlin lets the operator
  move the machine and set a new zero during M0 (so it has no pause to change a tool).
- **PlanetCNC:** the wiki's comments, other codes and macro pages are empty stubs, so comments,
  line numbers, percent and line length are `not documented`.
