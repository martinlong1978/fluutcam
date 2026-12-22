# Built-in hobby controller posts: design

Date: 2026-11-29. Status: approved by the maintainer on 2026-11-29.

## Intent

FluutCAM should ship really good posts for the controllers hobby and small-shop machines use.
Imported posts from other products are too thin for advanced milling: a typical grbl post has no
arcs, no helixes and no tool change handling. The built-in posts are written from the ground up,
from each controller's public documentation, and use the layered post format (`extends` and
`mixins`, spec 05 §5.2). Each post is as complete as its controller allows.

Every post declares what its controller can do. Where a controller cannot do something, the engine
makes up for it (for example, arcs become short lines), refuses with a clear message, or drops it
with a warning. A toolpath never turns into wrong G-code silently.

## Goals

- A capability model: every feature a post may lack is a declared capability, with a defined engine
  fallback when it is missing.
- Built-in posts for LinuxCNC, Tormach PathPilot, grbl 1.1, grblHAL, FluidNC, Mach3, Mach4, UCCNC,
  RepRapFirmware (Duet), Marlin, Masso, Centroid (Acorn, CNC12) and PlanetCNC.
- One layer tree, with shared behaviour in parents and mixins, never copied between siblings.
- User-set post options (for example the tool change style or the spindle start delay) that the
  machine and the user can override through the existing layering.
- Output checked by the controllers' own interpreters wherever a free one exists.

## Non-goals

- Laser, plasma, drag-knife and 3D printing modes. Marlin and RepRapFirmware are posted for milling
  only. (My call; they can come later as mixins.)
- Industrial dialects (Fanuc, Haas, Siemens, Heidenhain). The tree leaves room for `fluut/fanuc`.
- Probing routines other than a tool length re-probe at a tool change.
- Spline output (spec 05 OQ-07).
- Changes to the post importers. Imported posts keep working as they do.

## Anti-goals

- Wrong output without a word: any fallback that changes what the machine does must be reported.
- Content taken from other products' posts. Sources are the controllers' public documentation only,
  cited in the capability table.
- A post that works only on one machine because of hidden assumptions (fixed park position, fixed
  spindle delay). Those are options.
- Copying blocks between sibling posts instead of layering them.

## Constraints

- Posts use the `fluut.post/1` TOML format, `extends` and `mixins`. Built-in layers are never
  edited by users; a change ships as a new version (spec 05 §5.2.1).
- The toolpath stays exact and machine-independent. All fallbacks happen in the post engine, so
  switching posts never needs a recalculation (spec 05 §5.6).
- The post engine stays in `fluut-post` and keeps its layer position (`cargo xtask check-layers`).

## Approaches

- **A. Engine first, then posts.** Build every engine feature first, then write all posts. Each post
  is complete when it lands, but nothing usable arrives for a long time, and engine features are
  designed without a real post using them.
- **B. One post at a time.** Finish LinuxCNC, extending the engine as needed, then grbl, and so on.
  Usable posts arrive early, but later controllers force rework of features built for earlier ones.
- **C. Capability table first, then the engine against the whole table, then posts family by
  family.** Chosen by the maintainer. The table is cheap research that shows every engine gap
  before anything is designed, so the engine features are right the first time, and posts still
  arrive one family at a time.

## The capability model

Today a post already declares `arcs`, `helix`, `rotary`, `spline`, `cycles`, `feed.rotary_method`,
`line_numbering` and the `output` limits, and the engine linearizes arcs and expands canned cycles
it cannot post. This design widens that into one model. Each capability has:

- a declaration in the post (a section or key, inherited and overridable like any other key);
- a fallback, one of: **emulate** (the engine produces equivalent moves), **refuse** (posting stops
  with a message naming the Setup, the toolpath and what is missing), or **drop with a warning**;
- a warning in the post output (`PostOutput.warnings`, which exists) whenever a fallback changes
  what the machine does. The window must show these warnings after posting; if it does not yet,
  that is part of step 2.

| Capability | Declared as (sketch) | When missing |
|---|---|---|
| Arcs, per plane | `arcs.enabled`, `arcs.planes` (exists) | Emulate: lines within the toolpath tolerance (exists) |
| Arc form | `arcs.centre_mode`, radius limits, `max_sweep_deg` (exists) | Emulate: R form and sweep splitting (exist); add IJK absolute if missing |
| Helixes | `helix.enabled`, `helix.planes` (exists) | Emulate: lines (exists) |
| Canned cycles, per kind | `cycles.supported` (exists) | Emulate: moves and dwells (exists). Tapping: refuse, never emulate |
| Cutter compensation | the `cutter_comp_*` blocks (exist) | Refuse (exists) |
| Tool change | `tool_change.method`: `atc`, `m6_manual`, `pause`, `none` | `pause`: the engine writes spindle off, safe retract, park, M0 with a message, optional re-probe. `none`: refuse a multi-tool program, or split it into one file per tool (option) |
| Tool length offset | `tool_length.method`: `g43_h`, `g43_1`, `none` | `none` with several tools: needs a re-probe or one file per tool, else refuse |
| Work offsets | `work_offsets`: the list available (G54-G59, G59.1-G59.3, G54.1 Pn) | Refuse a Setup whose offset is not available |
| Machine-coordinate moves | `machine_moves` (G53) | Emulate: retract to the safe Z in work coordinates, with a warning |
| Park and home | `park.method`: `g28`, `g30`, `g53`, `none`, and a position option | Drop with a warning |
| Spindle | directions, speed range, `spindle.start_delay`, `spindle.controlled` | Clamp speed with a warning. Not controlled: M0 "start the spindle" prompt (option) or drop with a warning |
| Coolant | `coolant.kinds`: flood, mist, air | Drop with a warning |
| Dwell | `dwell.units`: seconds or milliseconds | Convert |
| Feed | max feed, `feed.rotary_method` (exists) | Clamp with a warning; rotary feed as spec 05 §5.7 |
| Rotary axis | the rotary mixins, continuous or index only, `max_angle_per_line` (exists) | Refuse a continuous rotary Setup on an index-only post |
| Path control | blending (G64 P Q), exact stop (G61) | Drop with a warning |
| Program form | `%`, O-number, line numbers (exist), max line length, comment style or none, allowed characters, file size split (exists) | Emulate: strip or reshape comments, split lines and files |
| Units | G20 or G21 output (exists) | Convert |

Exact key names are for the builder. The table is a sketch of what must be expressible, not the
final schema.

## Post options

A post declares named options with a type, a default and a help text, for example
`tool_change_style`, `spindle_start_delay`, `park_position`, `one_file_per_tool`. Machine
definitions and user posts override them through the existing layering (spec 05 §5.2.3).
Templates and the engine read them like other values. Showing and editing them in the Machines
window is a separate, later issue.

## Tool change default

The tool change style is a machine setting with four choices (the maintainer's decisions after
D18):

1. **One file per tool.** Each file starts with its tool's name and the tool it follows, and the
   user zeroes each tool. The default for a new machine.
2. **One file with pauses.** Spindle off, safe retract, park, M0 with a message naming the next
   tool, a Z re-probe, then carry on. The re-probe is optional where the post has a tool length
   offset, and always included where it has none (RepRapFirmware). Marlin, Masso and Centroid
   offer no pause: see "Decisions after the capability table".
3. **M6, semi-automatic with touch off.** One file with M6; the operator changes the tool and
   touches it off, so the length comes from the touch off, not from stored lengths.
4. **M6, automatic with a tool table.** One file with M6, and the controller applies the tool's
   stored length (G43 H with the tool number where the controller needs it; Masso applies it on
   M6 by itself and is trusted, with no re-probe).

The post declares which choices its controller can do, and the machine setting offers only
those; posting refuses a style the post cannot write. A controller with no tool table never
offers the automatic choice: grbl and FluidNC have only G43.1, and FluutCAM does not write
G43.1 from its own tool library. grbl 1.1 has no M6 at all, so it offers choices 1 and 2. Where M6
needs a user macro or setting (Mach3, Mach4, UCCNC, grblHAL by `$341`), the setting shows a note
that it must be configured.

## The layer tree

```
fluut/gcode                RS-274/NGC core (exists)
├─ fluut/linuxcnc          (exists; deepened)
│  └─ fluut/pathpilot      Tormach (built, with a 4-axis version, #36)
├─ fluut/planetcnc         at the root: under LinuxCNC it patched more than it kept (D18, #36)
├─ fluut/grbl              grbl 1.1 (exists; deepened)
│  ├─ fluut/grblhal
│  └─ fluut/fluidnc
├─ fluut/mach3             (built, with a 4-axis version, #38)
│  └─ fluut/mach4          (built, with a 4-axis version, #38)
├─ fluut/uccnc             at the root, not under Mach3 (D18; built, with a 4-axis version, #38)
├─ fluut/reprap            RepRapFirmware 3 (Duet) (built, with a 4-axis version, #39)
├─ fluut/marlin            Marlin 2 (built, #39)
├─ fluut/masso             Masso G3 (built, with a 4-axis version, #40)
└─ fluut/centroid          Acorn, CNC12 (built, with a 4-axis version, #40)

mixins: rotary-a (exists), rotary-b, toolchange-pause, toolchange-reprobe, inverse-time-feed,
        no-arcs, line-numbers, inch
```

Only current major firmware versions get their own post. Where a family member differs only in a
few blocks, it extends its parent and patches those blocks. The tree may change where the
capability table shows a better parent (for example, if UCCNC turns out closer to Mach4 than to
Mach3).

## Validation

- Every post has golden tests on the reference toolpath suite (spec 05 §5.11), covering every
  capability it declares and every fallback it relies on.
- A dialect check per post, generated from its declared capabilities, rejects any word, code or
  form the controller does not accept.
- Where a free interpreter exists, CI runs the output through it: LinuxCNC's standalone `rs274`
  interpreter and the grbl and grblHAL simulators. (My call; the builder confirms each one can run
  in CI.) Mach3 and other closed controllers rely on the dialect check and on maintainer UAT.

## Decisions after the capability table

Taken by the maintainer after D18 (2026-11-30):

- **Codes the controller does not accept block posting.** The dialect check runs in the app as
  well as in tests. When output holds a word, code or form the post's controller does not
  accept, posting stops, and the message names the Setup, the toolpath and the code. Some
  controllers (Masso) skip such a line silently, so a warning is not enough.
- **Tool change style** is a machine setting with four choices, and the machine offers only
  those its post can do (see Tool change default).
- **Untested posts ship with a label.** A post that no interpreter in CI and no tester has run
  shows an "untested" badge in the post list, with a note asking for a report. The badge goes
  once a run is confirmed. Done in #88 (`[tested]`, spec 02 §2.2): every built-in post is untested
  until a test runs an interpreter or a tester reports a run.
- **Test coverage.** The maintainer and testers can run LinuxCNC (and PathPilot) and the grbl
  family (grbl, grblHAL, FluidNC). Those posts get maintainer UAT; the others start as untested.
- **No-op overrides.** A child post or mixin can override a block with an explicit no-op, which
  is different from leaving it unset. Blocks that move the machine or shape the cut (motion,
  arcs, splines, cycle start and points, cutter compensation, rotary index, manual NC items)
  cannot be no-ops: the maintainer kept that limit after #78, since a no-op there would drop
  cutting moves silently. Removing such a block makes the engine fall back, with a warning.
- **Every changed move warns.** Any move written differently from the toolpath gets a grouped
  warning, including arcs in tilted planes, rapid arcs, arcs too small after rounding, and
  splines written as lines (#91). Warning texts go through the text catalogue with #83. The program end is declared by every post: the root keeps
  `M30`, RepRapFirmware and Marlin override it, and Centroid overrides it with a no-op (its
  manual says M2 restarts the program and M30 does nothing). A post that leaves the end unset is
  refused.
- **Fallback warnings are grouped per kind** after posting, for example "arcs written as lines:
  214 moves in 3 toolpaths", with the details on expand.
- **No tool length offset means the pause re-probes Z.** On posts without G43 (RepRapFirmware), the "one file with pauses" style always includes a Z re-probe or re-zero
  prompt, and it cannot be turned off. Marlin offers no pause at all (#39): a build without a
  display controller or EMERGENCY_PARSER ignores M0, and the program would cut on with the old
  tool, so it writes one file per tool. Masso and Centroid offer no pause and no touch off
  either (#40): neither document says that a zero can be set during M0, Masso takes the axes that
  were jogged there back to where they stood, and CNC12 lets the operator jog there only with a
  bit of a parameter. They offer one file per tool, and M6 with the controller's tool table.
- **The tree changes from D18 are accepted:** UCCNC at the root, PlanetCNC under LinuxCNC.
- **Dwell in both units.** Dwell is seconds inside FluutCAM. Templates get the dwell in both
  seconds and milliseconds (for example `[DWELL_S]` and `[DWELL_MS]`), and each post writes the one
  its controller reads: UCCNC and Masso milliseconds, the others seconds. Mach3, where it depends
  on the "Dwell in ms" setting, has a post option that picks one, defaulting to seconds (Mach3's
  default). A range is still declared where the controller limits it (Centroid 0.01 to 327.67 s).
- **Settings-dependent behaviour** (Mach3 IJ mode, the Mach3 M7 and M8 meaning, grblHAL's tool
  change mode) becomes post options with the controller's documented default. (My call.)
- **Engine gaps** are D18's "Gap list for phase 2", in its order.

## Work order

1. The capability table, `docs/design/D18-controller-capabilities.md`: one row per capability, one
   column per controller, each cell cited to public documentation.
2. The engine capability model, the fallbacks, the post report findings and the post options,
   designed against the whole table. Several issues.
3. Posts family by family: LinuxCNC and PathPilot; grbl, grblHAL and FluidNC; Mach3, Mach4 and
   UCCNC; RepRapFirmware and Marlin; Masso, Centroid and PlanetCNC. One issue per family, each with
   the wiki page for its controllers and UAT cases.
4. The interpreter checks in CI, alongside the first family that can use them.

## Left to the builder

- Exact TOML keys and how the capability declarations map onto the existing post sections.
- How fallbacks and findings are built inside the emitter.
- How each free interpreter is built and run in CI.
- The test models for the reference toolpath suite.
