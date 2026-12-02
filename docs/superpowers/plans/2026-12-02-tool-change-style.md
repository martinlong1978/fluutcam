# Tool change style as a machine setting: implementation plan

**Goal:** The machine says how tools are changed, with four choices; each post says which of them
its controller can do (issue #80, phase 2 of #34). Builds on #78 (capabilities, grouped warnings,
`EmitError::Refused`), #79 (program frame, split files with O number n + k) and #81 (the
`tool_length` method and block, the `Emitter::length_at_change()` hook).

**Spec:** `docs/superpowers/specs/2026-11-29-post-library-design.md` ("Tool change default",
"Decisions after the capability table"), `docs/design/D18-controller-capabilities.md` (Engine
support: "Tool change", "Tool length offset", "Machine moves G53", "Park and home"; gap list
items 2 and 11).

## Global constraints

- A machine file without the setting posts exactly as today with every post (see Migration).
  Built-in posts change only their provenance lines (`Layers:` with the new minor versions,
  `Post hash:`) in the golden files.
- Six checks of `AGENTS.md`; wiki, UAT cases and screenshots in the same change.

## Machine file

```toml
[tool_changer]
kind      = "manual"
style     = "one_file_per_tool"  # one_file_per_tool | pause | m6_touch_off | m6_tool_table
reprobe_z = true                 # pause only: a Z re-probe after each change (default true);
                                 # always on where the post has no tool length offset
```

`fluut_model::machine::ToolChangeStyle`; `ToolChanger.style: Option<_>`, `reprobe_z:
Option<bool>`. The Machines window's **New machine from…** writes `style = "one_file_per_tool"`
into a new machine that extends a built-in one (the default for a new machine); a copy of a
project machine keeps the source's value.

## Migration

No `style` in the machine (every machine file written before #80, the built-in machines, and a
project without a machine): **unset**. Unset posts as before with any post: the post's
`tool_change` block at each change and the length as `tool_length.method` says, with #81's
refusal of a second tool on `none`. This is the output of "M6, automatic with a tool table" on
the root and LinuxCNC (so an existing LinuxCNC machine behaves as that choice), and grbl's
existing stop for each tool. The Machines window shows unset as "Not set: as before" until a
choice is made. The built-in machines stay unset, so the sample projects post the same G-code.

## Post declarations

```toml
[tool_change]
styles  = ["one_file_per_tool", "pause", "m6_touch_off", "m6_tool_table"]
m6_note = ""            # shown beside the setting with an M6 style (a macro or setting needed)

[tool_length]
method            = "g43_h"
touch_off_g43     = false  # m6_touch_off: the controller applies a touch off only through G43
m6_applies_length = false  # m6_tool_table with method none: M6 applies the stored length (Masso)

[machine_moves]
g53 = true                 # G53 rapid in machine coordinates

[park]
g28      = "stored"        # stored | homing | none: what G28 does on this controller
g30      = "stored"        # stored | none (RepRapFirmware's G30 probes; Marlin has none)
method   = "g30"           # g28 | g30 | g53 | none: how the pause parks
position = [0, 0]          # g53 only: machine X and Y, mm

[blocks.tool_pause]        # the stop that names the next tool
lines = ["M0 (Change to T[T]: [TOOLNAME])"]
[blocks.tool_probe]        # the Z re-probe; the root's is a prompt
lines = ["M0 (Set Z zero for T[T]: [TOOLNAME])"]
```

- Undeclared `styles` (a standalone post, an imported post): `["one_file_per_tool"]`, the one
  style that writes no tool change code.
- Validation: `styles` not empty; an M6 style needs `tool_change` with lines; `m6_tool_table`
  needs `g43_h`, or `none` with `m6_applies_length` (never `g43_1`); `pause` needs `tool_pause`
  and `tool_probe` with lines (neither may be a no-op); `touch_off_g43` needs `g43_h`;
  `m6_applies_length` needs `none`; park `g28` needs `park.g28 != none`, `g30` needs
  `park.g30 = stored`, `g53` needs `machine_moves.g53` and a `position`.
- Capabilities: `ToolChange` (refuse), `MachineMoves` (emulate: retract to the job's highest
  safe Z in work coordinates, warning "safe retracts in work coordinates"), `Park` (drop,
  warning "parks left out"). `ToolLength` adds the two new keys.
- Built-in posts (1.2): root all four choices, G53, G28 and G30 stored, park `g30`; LinuxCNC
  all four, `touch_off_g43 = true`, a note that M6 needs a tool change set up in the INI and HAL
  files; grbl `one_file_per_tool` and `pause` (no M6, no tool table). Masso: no post yet; the
  `m6_applies_length` hook is there.

## Emitter

`MachineInfo` gains `tool_change: Option<ToolChangeStyle>`, `reprobe_z` (default true) and
`z_top` (the machine's Z travel max). A style the post does not offer is refused at the first
tool (`Capability::ToolChange`), naming the Setup and toolpath and the styles the post offers.

| Style | At a tool change | Length (`length_at_change`) |
|---|---|---|
| unset | `tool_change` (as today) | by method; `none` refuses a second tool |
| one file per tool | spindle and coolant off, footer, end, new file (frame, O n + k), comments, header | operator: nothing |
| pause | spindle and coolant off, safe retract, park, `tool_pause`, `tool_probe` when re-probing | re-probe: nothing; else `g43_h` writes `tool_length` |
| M6 touch off | `tool_change` | `tool_length` only with `touch_off_g43` |
| M6 tool table | `tool_change` | `tool_length` with `g43_h`; nothing with `m6_applies_length` |

- One file per tool: each file starts, after the provenance comments, with
  `(Tool 2 of 3: T2 name)` and `(Follows T1: name)` (`(First tool)` in the first file; a file
  split for size says `(Same tool as the file before)`). No tool change code is written.
- Pause: the first tool gets a comment `(Tool T1: name)` and no stop. Safe retract:
  `G53 G0 Z<z_top or 0>`; without G53, `G0 Z<highest safe Z>` with a warning. Park: `G91 G28
  X0 Y0` / `G91 G30 X0 Y0` then `G90` for a stored position, `G28 X Y` where G28 homes,
  `G53 G0 X Y` for `g53`; `none` drops it with a warning. Re-probe when `reprobe_z` or the
  method is `none`.
- `machine.tool_change` in conditions: the style id, or `""` when unset.

## App

- Machines window, Tool changer group: **Tool change** (only the choices the machine's default
  post offers; all four with no post), **Re-probe Z after each change** for a pause (on and
  locked where the post has no tool length offset), the post's M6 note with an M6 style, and a
  warning when the chosen style is not one the post offers. Undo, redo and save as the other
  fields.
- Command reach (#27): the Setup inspector shows the machine's tool change style in its info
  rows and gets **Edit machine…** in its command row, so the setting is reached from the ribbon
  (Library: Machines, Edit machine…), the Setup's context menu and the inspector, all through
  the one `EditMachine` command.

## Tasks

1. Plan (this file). Commit.
2. Model, test first: style and re-probe read and written, unset kept, new machine default.
   Commit.
3. Post, test first: declarations and validation, capabilities and warnings, emitter per style
   (file per tool, pause with and without re-probe, park methods, G53 fallback, M6 lengths,
   refusal), built-in declarations, goldens for the new styles. Commit.
4. Core and app, test first: the job carries the style; MachineChoice and PostChoice; window
   field, inspector row and command. Commit.
5. Wiki (Machines-and-Posts, Post-G-code), spec 05 and 02, D18 engine support, D13b, UAT cases,
   screenshots. Six checks. Commit.
6. Merge `origin/main`, rerun all six checks, report.

## Follow-up after the maintainer's answers

1. No backward compatibility: a machine without `style` makes one file per tool, in the model,
   the window and posting. The "not set" state and the code kept for it go; the built-in
   machines and the sample projects' machines say `m6_tool_table`, so their goldens keep their
   output. A project without a machine posts as an automatic changer: the post's first of
   `m6_tool_table`, `m6_touch_off`, `pause`, else `one_file_per_tool`. With concrete styles a
   second tool on a post without a length offset is never refused, so that refusal goes.
2. Touch plate re-probe, a machine setting (the plate belongs to the machine):
   `tool_changer.z_probe` (`prompt`, the default, or `touch_plate`) and a `[touch_plate]` table
   (`position`, `thickness`, `probe_feed`, `max_depth`). The post declares `probe.g38_2` and a
   `tool_probe_cycle` block with `[PROBE_X]`, `[PROBE_Y]`, `[PROBE_DEPTH]`, `[PROBE_FEED]` and
   `[PLATE_THICKNESS]`. The root has the block (G0 over the plate, `G91 G38.2 Z-depth F`, `G90`,
   `G10 L20 P0 Z thickness`, `G0 Z[ZH]`) but not `g38_2`, since D18 has no probing row for the
   other controllers; LinuxCNC and grbl set it. Without it: the `tool_probe` stop, with the
   warning "touch plate re-probes written as stops" (capability Probe, Emulate).
3. Park at program end, a machine setting `[park] at_end`, off by default: the pause's retract
   and park before the footer of the last file and of each file of one file per tool, with the
   same warnings. In the Machines window under the tool change rows; command reach through
   **Edit machine…** as before.
4. One file per tool writes no M6: kept.

Tests first for each; goldens `linuxcnc-touch-plate.nc` and `linuxcnc-park-at-end.nc`; UAT-MCH-12,
UAT-PST-29 and 30.
