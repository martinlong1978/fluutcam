# LinuxCNC, PathPilot and PlanetCNC

The posts for LinuxCNC, for the Tormach mills with PathPilot, and for PlanetCNC TNG: what each one writes, what to set up on the controller, and what is not known. [Machines and posts](Machines-and-Posts) explains the options and the settings of a machine.

**One of these posts has cut parts on a machine:** `fluut/linuxcnc-4x`, on a router with LinuxCNC 2.8, for rotary, 3-axis and sheet parts. Indexed Setups and a clamp on the rotary axis are not confirmed there. No one has told us of a run with the others. The posts are written from the controllers' own documentation. The tests run the LinuxCNC and PathPilot programs through LinuxCNC's interpreter (`rs274`), which is not PathPilot itself; PlanetCNC has no such check. All but `fluut/linuxcnc-4x` are marked **untested** ([Untested posts](Machines-and-Posts#untested-posts)). Run the first program with the tool well above the part, with your hand on the feed hold, and tell us how it went.

| Post | For |
|---|---|
| `fluut/linuxcnc` | LinuxCNC 2.9, 3 axes |
| `fluut/linuxcnc-4x` | LinuxCNC with a rotary axis A along X |
| `fluut/pathpilot` | Tormach mills with PathPilot, 3 axes |
| `fluut/pathpilot-4x` | The same, with a rotary axis A along X |
| `fluut/planetcnc` | PlanetCNC TNG, 3 axes |

## What they have in common

- The header sets the modes the program needs, whatever a program before it left behind: `G17 G40 G49 G80 G90 G91.1 G94 G97`. `G91.1` means that the centre of an arc is measured from its start point, and `G97` that `S` is in revolutions per minute.
- Arcs and helixes in all three planes, drilling cycles, tapping, cutter compensation, flood and mist coolant, and the optional stop `M1`.
- All four [tool change styles](Machines-and-Posts#tool-change-styles). With `M6` and a tool table, `G43 H` with the tool's number stands on the line after the change.
- Programs in inches with the mixin `fluut/mixin/inch` ([Programs in inches](Machines-and-Posts#programs-in-inches)).

## LinuxCNC

- **Path control**: rounds corners within 0.01 mm (`G64 P0.01`). Change it under **Post options** ([Path control](Machines-and-Posts#path-control)).
- **Tapping** (option): **Floating holder (G84)** or **Rigid (G33.1)**. Rigid needs a spindle encoder set up in LinuxCNC. After each `G84`, the program says `M3`: LinuxCNC's manual does not say that the spindle turns forward again by itself. With a **Spindle start delay**, it then waits that long.
- **Touch plate**: a pause can probe Z with `G38.2`.
- **Codes you type yourself** (a manual NC item, clamp codes, a post of your own) can use more of LinuxCNC's list since version 1.7: `G28.1`, `G30.1`, `G38.3` to `G38.5`, `M19`, `M50`, `M51`, `M53`, `M64`, `M65`, `M66` and `M68`. `M62`, `M63` and `M67` are refused: they act only with the next move, so a rotary axis would start to turn while its clamp still holds. `G87` and `G88` are refused, since LinuxCNC does not have them yet.
- **Rotary axis**: see [Rotary angles beyond 360 degrees](Post-G-code#rotary-angles-beyond-360-degrees).

## Tormach PathPilot

For the Tormach **mills**. The routers read fewer codes: no `G43`, no `G73`, no `G84` and no coolant codes. Do not use this post for them.

Before the first program:

1. Set the **G30** position in PathPilot, at a place where you can change a tool. A G30 that was never set is the machine's zero position.
2. Enter the tool lengths in PathPilot's tool table for "M6, automatic with a tool table".

What the post writes:

- **Go to G30 before a tool change** (option, on): `G53 G0 Z0` and `G30` before each `M6`, as Tormach recommends. Turn it off to change tools where the last toolpath ended. Both lines are written only for a machine that is set as [homed](Machines-and-Posts#homed-or-not).
- **Parking.** PathPilot does not accept `G28` and `G30` in `G91`, the way FluutCAM parks on other controllers. A pause, and the end of the program where the machine asks for it, go to the machine's X0 Y0 instead (`G53 G0 X0 Y0`). To park elsewhere, set `"park.position" = [x, y]` in the machine's `[post_overrides]`, in millimetres of machine coordinates.
- **Path control**: `G64` with its tolerance in inches, which PathPilot expects in a program in millimetres too: 0.01 mm is `P0.000394`.
- **Tapping** (option): `G84`, or `G33.1`. Without a dwell in the toolpath, `G84` has no `P`, and PathPilot works out how long the spindle needs to reverse. After each tap the program says `M3`.
- **Work offsets**: `G54` to `G59.3`, and `G54.1 P1` to `G54.1 P500`. `G54.1 P1` is the same offset as `G54`.
- **Bores** are written as moves, not as `G86`: Tormach's pages do not agree on what that cycle does at the end.
- **Touch plate**: a stop that asks you to set Z, with the warning "touch plate re-probes written as stops". Tormach documents `G38.2`, but not how a program sets the work offset in use.
- Program length: PathPilot reads at most 999,999 lines. FluutCAM does not check this.

`fluut/pathpilot-4x` adds the axis A:

- Cuts that turn the part are in inverse time (`G93`), as on LinuxCNC.
- **Posting stops at an angle beyond 360 degrees**, with "A turns beyond 360 degrees, the most the controller is known to read". Tormach does not say what PathPilot does with a larger angle, and a spiral needs one. If you know that your machine takes `A720` as two full turns, make a post of your own that extends this one:

  ```toml
  format  = "fluut.post/1"
  id      = "shop/pathpilot-4x"
  version = "1.0"
  name    = "PathPilot, any angle"
  extends = "fluut/pathpilot-4x@1"

  [dialect]
  max_angle = 0        # no limit
  ```

- Before a tool change the tool only goes up (`G53 G0 Z0`), never to G30: the G30 position can hold an angle too, and the part would then turn without FluutCAM knowing.
- A clamp on the axis can be switched with `M64 P-` and `M65 P-`, the outputs of Tormach's USB I/O kit, in the machine's clamp and unclamp codes ([The Machines window](Machines-and-Posts#the-machines-window)). `M10` and `M11` do something else on a Tormach, and are refused.

## PlanetCNC TNG

Before the first program, look at these settings of TNG:

1. **Tool change** (Program Options): `M6` does what these settings and the script `M6.gcode` say. With **Tool Change** off, or with the tools changed by hand, choose a style that fits, such as **Pause**. For "M6, automatic with a tool table", each length must be in the tool table.
2. **Spindle synchronisation**, for tapping: with it, the feed of `G84` follows the spindle. Without it, use a floating tap holder.
3. **Blending**: TNG has its own setting for how it rounds corners.

What the post writes:

- **Path control** (option): nothing, unless you choose it. **Blend** writes `G64 P`. PlanetCNC does not document the unit of `P`; the post writes it in the unit of the program. **Exact stop** writes `G61`.
- **Drilling cycles**: the feed stands on a line of its own before the cycle (`F150`, then `G99 G81 …`), since TNG forgets a feed written in the line of a cycle. `G83` has the first peck, the other pecks and the way back (`H`, `Q` and `D`). Chip breaking is written as moves, not as `G73`: that cycle has a length whose usual value is not documented.
- **Tapping**: `G84` with the pitch as `K` and no feed. TNG stops the spindle after a tap, so the program starts it again after each hole, and waits for the **Spindle start delay** if you set one. `G84` has no dwell here: a dwell in the toolpath is left out, with a warning.
- **Work offsets**: `G54` to `G59.3`, and `G54.1 P1` to `G54.1 P500`.
- **Comments** are in parentheses and start with a word of FluutCAM, such as `(Tool: 6 mm flat)`. TNG reads some comments as commands, for example `(clear)`, so a name never stands alone in one.
- **Touch plate**: a stop that asks you to set Z, with the warning "touch plate re-probes written as stops".
- `M10`, `M11`, `M62`, `M63` and `M64` to `M66` are refused in the codes you type: `M10` and `M11` switch the motors and the limits on a PlanetCNC, and the others do not mean what they do on LinuxCNC.

**There is no post with a rotary axis for PlanetCNC.** The documentation does not say how TNG reads an angle beyond 360 degrees, it names no clamp, and TNG's kinematics setting changes what the axis words mean.

## What the documentation does not say

The posts take the careful way in each of these cases. If you know the answer for your machine, please [open an issue](https://github.com/martinlong1978/fluutcam/issues).

| Controller | Not documented | What the post does |
|---|---|---|
| LinuxCNC, PathPilot | Which way the spindle turns after `G84` | Writes `M3` after each tap |
| PathPilot | An A beyond 360 degrees | Stops posting |
| PathPilot | `P0` in `G10 L20` | Asks you to set Z, instead of probing |
| PathPilot | One end of the `G86` cycle, on which two pages differ | Writes the bore as moves |
| PlanetCNC | The longest line | Keeps to 80 characters |
| PlanetCNC | The unit of `P` in `G64` | Writes no `G64` unless you choose it |
| PlanetCNC | The usual value of `E` in `G73` | Writes chip breaking as moves |
| PlanetCNC | What `G61.1` does | Uses `G61` for an exact stop |

## Next

- [Post G-code](Post-G-code)
- [Machines and posts](Machines-and-Posts)
