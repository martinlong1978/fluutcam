# Masso and Centroid

The posts for Masso G3 and Centroid CNC12: what each one writes, and what you must check first. [Machines and posts](Machines-and-Posts) explains the options and the settings of a machine.

**No one has run these posts on a machine yet.** They are written from the makers' own documentation and are marked **untested** ([Untested posts](Machines-and-Posts#untested-posts)). Run the first program with the tool well above the part, with your hand on the stop, and tell us how it went.

| Post | For |
|---|---|
| `fluut/masso` | Masso G3, 3 axes |
| `fluut/masso-4x` | Masso G3 with a rotary axis A along X |
| `fluut/centroid` | Centroid CNC12 mill (Acorn, AcornSix, Hickory, Oak), 3 axes |
| `fluut/centroid-4x` | Centroid CNC12 mill with a rotary axis A along X |

## Check these settings first

| Setting | Masso | Centroid |
|---|---|---|
| **Arc centres** | nothing to set | **Parameter 2, bit 0** must agree with the option **Arc centres**. With the wrong one, every arc is cut in the wrong place |
| **What `M6` does** | the tool changer settings: manual or automatic, and **Auto Tool Zero** | **Parameter 6**: 0 asks you to insert the tool, 1 runs an automatic tool changer. A macro `mfunc6.mac` replaces both |
| **Tool lengths** | the tool table (**F4**), or Auto Tool Zero | the tool offset library, each length under the number of its tool |
| **Rotary axis** | **Angular Axis** on, and travel limits that hold every angle of the program | the axis set as rotary: **Parameter 94, bit 0** for the fourth axis |
| **Homing** | needed for a program with `G53`; with [Homed before each program](Machines-and-Posts#homed-or-not) off, there is none | the same |

The program names the arc centres and the rotary settings in comments at its top.

## What they have in common

- The header of every file sets the modes the program needs, whatever a program before it left behind.
- **Tool change styles**: [one file per tool](Machines-and-Posts#tool-change-styles), the default, and **M6, automatic with a tool table**. There is no pause and no touch off within a program. Masso takes the axes that you jogged in a stop back to where they stood. CNC12 lets you jog in a stop only with a bit of its Parameter 10. Neither document says that you can set a zero there.
- **After a stop** (`M0`, `M1`) in a toolpath, the program starts the spindle again before the next move, and waits for the **Spindle start delay** if you set one. The documentation does not say if the spindle keeps turning.
- **Parking** goes to the machine's X0 Y0 with `G53`. `G28` and `G30` are not used: they can move all axes, and the part could turn. To park elsewhere, set `"park.position" = [x, y]` in the machine's `[post_overrides]`, in millimetres of machine coordinates. Before that, Z goes up: with `G53` when the machine definition gives its Z travel, and else to the highest safe Z of the program, with the warning "safe retracts in work coordinates".
- **A cycle always names its first hole**, `G99 G81 X50 Y0 Z-6 R2 F150`, as the makers' examples do.
- Lines of at most 80 characters: neither document gives a longest line.

## Tool change with M6

Masso ignores `M6` for the tool that it remembers, also after the power was off. What CNC12 does at `M6` depends on a parameter or a macro. So a stop follows each `M6`, the first one included, with the spindle still off:

```
(Tool: 5 mm drill)
T2 M6
(Check T2 is in and measured, else reset)
M0
S2500 M3
```

On Centroid the two comments start with `:`, so that they show on the screen, and `G43 H2` follows the stop. Check the tool, then press cycle start. If the tool was not changed, or not measured, stop the job.

It is the post option **Stop after M6** (`stop_after_m6`), on by default, in the [Post options](Machines-and-Posts#post-options) of the machine. Many of these machines wait at `M6` by themselves, so you may press cycle start twice. Turn the option off only when you know that yours changes the tool, or stops, at each `M6`.

With **One file per tool**, the program writes no `M6`. On Masso, still change the tool with `M06`, typed by hand: Masso asks for this after homing, since it must know which tool it holds. Then set Z zero, and start the file.

## Masso

- **Masso skips a line it cannot read, and goes on with the next one.** One code it does not know is enough to lose a whole line. So each mode of the header has a line of its own, a comment never stands on a line of codes, and FluutCAM refuses every code that Masso's documentation does not name.
- **Tool numbers must be 1 to 100.** On Masso, `T0` is the dry run laser, and the numbers above 100 are other spindles, lasers, torches and pens. Another number stops the post: give the tool a new number in [Tools](Tools).
- **Tool lengths** come from Masso's tool table with `M6`. There is no `G43`.
- **Arcs** are in the XY plane, at most half a circle in one line, with the centre from the start point. Arcs in the XZ and YZ planes are written as short lines, with the warning "arcs written as lines": the documentation does not say which way they turn.
- **Dwells** are whole milliseconds: `G4 P2000` is 2 seconds.
- **Drilling cycles** `G81`, `G82`, `G83` and `G73`. `G73` backs off 1 mm at each peck, whatever the toolpath says. Reaming and boring are written as moves. **Tapping is refused**: Masso's list of codes has no tapping cycle.
- **Cutter compensation** in the controller is refused. Masso's `G41` is an extra, takes no `D`, and allows no Z move and no other code while it is on. Let FluutCAM calculate the offset.
- **Path control**: there is no code for it. An exact stop or a blend that you choose is left out, with a warning.
- **Work offsets**: `G54` to `G59`, and `G54.1 P1` to `G54.1 P100`.
- Do not type `G10 L20 P0 Z0` in a manual NC item, as you would on LinuxCNC. On Masso, `L20` chooses the offsets of `G54.1`.
- A touch plate is not used: the end point of `G38.2` is in machine coordinates on Masso.

## Centroid

- **Arc centres** (option): **From the start of the arc**, or **As positions** when bit 0 of Parameter 2 is on. **As a radius** does not depend on the parameter. Arcs and helixes are in all three planes.
- **The end of a program.** On CNC12, `M2` starts the program again from its first line, and `M30` does nothing unless a macro gives it a meaning. So the program ends with its last line, which switches the spindle off. Both codes are refused in the codes you type.
- **Comments**: a line that starts with `:` shows on the screen, and `;` starts a comment that does not. Names of tools and your notes use the first, names of Setups and toolpaths the second.
- **`G53`** stands without `G0`, as in Centroid's manual: it is a rapid move by itself.
- **Drilling cycles** `G81`, `G82`, `G83`, `G73`, `G85`, and `G89` for a bore with a dwell. A bore without one is `G85`. Neither stops the spindle at the bottom.
- **Tapping**: `G84`, with the feed that fits the pitch and the pitch itself as `Q`, which rigid tapping needs. Each hole has its whole line. Whether your machine taps rigidly is set in CNC12. If it does not, use a tap holder that gives.
- **Dwells** are in seconds, from 0.01 to 327.67. A longer one is written at the limit, with the warning "dwells clamped".
- **Path control** (option): **Exact stop** writes `G61` and **Blend** writes `G64`. `G64` takes no tolerance here, so a blend tolerance is left out, with a warning.
- **Work offsets**: `G54` to `G59`, and `E1` to `E18`. How many you have depends on the licence of CNC12: the free one has `G54` alone. FluutCAM cannot see your licence.
- `M10` and `M11` are CNC12's clamp codes, and the post accepts them.

## Rotary and indexed Setups

`fluut/masso-4x` and `fluut/centroid-4x` write an A axis along X. Rotary cuts are in inverse time, `G93` ([The feed of rotary cuts](Machines-and-Posts#the-feed-of-rotary-cuts)), and the [highest speed of the axis](Machines-and-Posts#the-highest-speed-of-the-axis) in the machine definition is kept.

**Masso** counts the angle on beyond 360 degrees. Its documentation tells you to give a 4th axis large travel limits, so that it can keep turning. Masso does not run a move beyond the travel of an axis, so the limits must hold the largest angle in the program, either way. **Angular Axis** must be on: otherwise Masso reads the angle as a length.

Masso's `M10` and `M11` clamp a chuck or a rotary table, but the clamp does not open while the spindle turns, and with the clamp open the spindle does not start and the program goes on. An index turn between two toolpaths of the same tool can come with the spindle on. So the post refuses these codes, and a machine definition with them does not post. Leave the clamp codes of the machine empty.

**Centroid: posting stops at an angle beyond 360 degrees**, with "A turns beyond 360 degrees, the most the controller is known to read". A spiral needs such angles, and we could not read in the manual what CNC12 does with them. To find out, turn the axis by hand with `G0 A720` from `A0`, with nothing in the way. If it makes two full turns, lift the limit in the machine file:

```toml
[post_overrides]
"dialect.max_angle" = 0        # no limit
```

## What the documentation does not say

The posts take the careful way in each of these cases. If you know the answer for your machine, please [open an issue](https://github.com/martinlong1978/fluutcam/issues).

| Controller | Not documented | What the post does |
|---|---|---|
| Both | Whether the spindle keeps turning at `M0` and `M1` | Starts it again |
| Both | Whether you can set a zero during `M0` | Offers no pause and no touch off |
| Both | The longest line | Keeps to 80 characters |
| Both | Whether a cycle without X and Y drills where the tool stands | Always writes both |
| Masso | Full circles, and how exact an arc's end must be | Writes at most half a circle in a line |
| Masso | Which way an arc turns in the XZ and YZ planes | Writes it as lines |
| Masso | A comment on a line of codes | Gives each comment its own line |
| Masso | A decimal in a dwell | Writes whole milliseconds |
| Centroid | Comments in parentheses, and `%` | Uses `:` and `;`, and no `%` |
| Centroid | A dwell of 0 in a cycle | Leaves the `P` out |
| Centroid | Whether machine Z zero is the top | Uses `G53` for Z only when the machine gives its Z travel |
| Centroid | An A beyond 360 degrees | Stops posting |
| Centroid | `G43 H` on a line without a move | Writes it so, before the first move |

## Next

- [Post G-code](Post-G-code)
- [Machines and posts](Machines-and-Posts)
