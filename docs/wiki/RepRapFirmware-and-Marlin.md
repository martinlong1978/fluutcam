# RepRapFirmware and Marlin

The posts for two firmwares that began on 3D printers and also run mills and routers: RepRapFirmware 3 on Duet boards, and Marlin 2. This page says what each post writes, what to set up on the controller, and what is not known. [Machines and posts](Machines-and-Posts) explains the options and the settings of a machine.

**No one has run these posts on a machine yet.** They are written from the firmwares' own documentation and source code and are marked **untested** ([Untested posts](Machines-and-Posts#untested-posts)). Run the first program with the tool well above the part, with your hand on the emergency stop, and tell us how it went.

| Post | For |
|---|---|
| `fluut/reprap` | RepRapFirmware 3.5 or later on a Duet board, 3 axes |
| `fluut/reprap-4x` | The same, with a rotary axis A along X |
| `fluut/marlin` | Marlin 2.1, 3 axes |

## Codes that mean something else here

Many codes that stop, cool or park on another controller do something else on these two. The posts never write them, and refuse them in the lines you type too, such as a manual NC item ([Codes the controller accepts](Machines-and-Posts#codes-the-controller-accepts)).

| Code | RepRapFirmware | Marlin |
|---|---|---|
| `M0` | Ends the job | Waits for a button. Some builds ignore it |
| `M1` | Ends the job | The same as `M0`: it is never optional |
| `M2` | Ends the job | Not there |
| `M6` | Not there | Not there |
| `M7`, `M8`, `M9` | Not there, unless the board has macros for them | A build option |
| `M30` | Deletes a file | Deletes a file |
| `M106` | Switches a fan | Switches a fan |
| `T1` | Runs the tool change macros | Selects an extruder |
| `G10` | Sets offsets | Pulls back the filament |
| `G28` | Homes the axes | Homes the axes |
| `G30` | Probes the bed | Probes the bed |
| `G92` | Moves the zero, and counts the axis as homed | Moves the zero |

`G80` and the drilling cycles are refused on both: a drilling cycle is written as moves. There is no tapping and no cutter compensation in the controller. Dwells are in whole milliseconds (`G4 P500`), and `G4 P0.5` is refused.

## RepRapFirmware

Before the first program, look at the board's `config.g`:

1. **The spindle** must be defined (`M950 R0 …`). The post starts spindle number 0; change **Spindle number** under **Post options** for another.
2. **Machine Z zero.** On many of these machines it is the table, so FluutCAM moves in machine coordinates (`G53`) only when the machine gives its Z travel and is [homed](Machines-and-Posts#homed-or-not). Set both in the Machines window. Without them, the tool rises to the highest safe Z of the program before a pause, with the warning "safe retracts in work coordinates".
3. **Work offsets**: `G54` to `G59.3`. Set the zero of the one the Setup uses.
4. **A screen**: the program stops with a message on Duet Web Control or on a PanelDue. Keep one of them open while a program runs.

What the post writes:

- **Switch to CNC mode** (option, on): `M453` at the start. Without CNC mode, a rapid (`G0`) can run at the feed of the last cut.
- **Stops** are messages that wait for you: `M400`, then `M291 … S3`. **OK** goes on, and **Cancel** ends the job. An optional stop always stops. After a stop in a toolpath, `M3` starts the spindle again, in case it was stopped.
- **Tool changes**, by the machine's [tool change style](Machines-and-Posts#tool-change-styles):
  - **One file per tool.**
  - **Pause**: a message asks for the tool. A second one, which names the work offset, asks you to bring it down to Z zero, with buttons to move the machine, and `G10 L20 Z0` sets the zero when you press OK. A touch plate is not used: that needs a probe in `config.g`.
  - **M6, automatic with a tool table**: there is no `M6`, so the program writes `T` and the number, which runs your macros `tfree`, `tpre` and `tpost` and applies the tool's offsets. Define each tool with `M563` and its length with `G10 L1` first.
- **Stop after each tool change** (option, on): after each `T`, the program waits until you confirm the tool. The firmware goes on without a word when a macro is missing or `config.g` does not define the tool, and the program would then cut with the old tool. Turn this off only for a tool changer whose macros you have tested.
- **Arcs and helixes** in all three planes. From version 3.6.2, the firmware ends the job at an arc whose start and end are not equally far from its centre, by 0.0022 mm. The post gives such an arc more decimals.
- **No coolant**: it is left out, with a warning. If your board has the macros `M7.g`, `M8.g` and `M9.g`, add this to the machine file:

  ```toml
  [post_overrides]
  "coolant.kinds"       = ["flood", "mist"]
  "dialect.add_m_codes" = ["M7", "M8", "M9"]
  ```

- **The end** of the program is `M2`, which also runs the board's `stop.g`.
- **No parking**: the firmware has no stored park position. The tool stays where it is, with a warning. You can park in `stop.g`.
- Lines of at most 255 characters.
- Programs in inches with the mixin `fluut/mixin/inch` ([Programs in inches](Machines-and-Posts#programs-in-inches)).

`fluut/reprap-4x` adds the axis A:

- Define the axis with `M584 A…`. The firmware takes A as an axis that turns, in degrees, unless you say otherwise there.
- Cuts that turn the part are in inverse time (`G93`), which needs version 3.5.
- **Posting stops at an angle beyond 360 degrees.** Duet does not say what the firmware does with a larger angle, and a spiral needs one. The limits of the axis (`M208`) must allow it too. If you know that your machine takes `A720` as two full turns, make a post of your own that extends this one, with `max_angle = 0`, as for [PathPilot](LinuxCNC-PathPilot-and-PlanetCNC#tormach-pathpilot).

## Marlin

Much of what a mill needs is a **build option** of Marlin, and most of these options are off in the configuration Marlin comes with. A firmware that does not have a code skips it, tells only the computer that sends the program, and goes on. So the post writes only what every build has. When you know what your firmware was built with, turn the rest on for your machine.

Before the first program:

1. **M0 must wait.** The program stops with `M0` where you must do something. A firmware built with neither a display nor `EMERGENCY_PARSER` ignores `M0`. Send `M0` alone and see whether the machine waits. If it does not, do not use this post.
2. Set the zero with `G92` at the start point, after homing.
3. In the Machines window, choose the tool change style **One file per tool**. It is the only one the post can write: `T` selects an extruder here, and it is not documented whether you can move the machine and set a new zero while `M0` waits.

What the post writes:

- **Speed of rapid moves** (option, 1500 mm/min): Marlin has no rapid speed. `G0` and `G1` share one feed, so a rapid without its own would run at the feed of the last cut. Every `G0` therefore has this feed, and every `G1` its own. Raise it to what your machine can do.
- **Spindle** (option):
  - **I switch it (M0 asks)**, the default: the program stops with `M0 Start the spindle: 18000 rpm`, and again with `M0 Stop the spindle`. After a manual NC stop in a toolpath it asks you to start the spindle once more: if it still turns, go on.
  - **M3 S in rev/min**: only for a firmware built with `SPINDLE_FEATURE` and with `CUTTER_POWER_UNIT` set to `RPM`. By default, Marlin reads `S` as a number from 0 to 255, and the spindle would turn at a wrong speed.
- **Arcs are written as lines**, with a warning. `ARC_SUPPORT` is on in the configuration Marlin comes with, but a firmware without it would skip each arc and cut straight across the part.
- **Write the work offset** (option, off): the program uses the zero you set with `G92`. With `CNC_COORDINATE_SYSTEMS`, turn it on for `G54`. Marlin forgets a zero that you set with `G92` before the `G54`: set it after.
- **No coolant**, with a warning, and no parking.
- **One code in each line**, at most 95 characters: Marlin drops the rest of a longer line without a word.
- **The end** of the program is `M400`, which waits for the last move.
- **No line numbers**: Marlin accepts them only with a checksum. A program that sends the file adds both itself.

For a firmware that has more, add the lines that fit to the machine file:

```toml
[post_overrides]
# ARC_SUPPORT: arcs and helixes in the XY plane
"arcs.enabled"  = true
"helix.enabled" = true
# COOLANT_CONTROL, with flood and mist
"coolant.kinds"       = ["flood", "mist"]
"dialect.add_m_codes" = ["M7", "M8", "M9"]
# CNC_COORDINATE_SYSTEMS, for more than one work offset
"options.work_offset_codes.value" = true
"work_offsets.codes" = ["G54", "G55", "G56", "G57", "G58", "G59"]
```

**A message in `M0`.** Marlin reads an `S` or a `P` with a number after it, anywhere in the message, as the time after which it goes on by itself. In a line you type, `M0 Mount the HSS6 cutter` is refused for that reason: it holds `S6`.

**Inches** need the build option `INCH_MODE_SUPPORT`: without it, Marlin would read inches as millimetres. A post with the mixin `fluut/mixin/inch` over this one stops, with "G21 sets the controller to mm", until it also writes the unit word itself:

```toml
[blocks.header]
mode         = "patch"
replace_line = { units = "[UNITS]" }
```

**There is no post with a rotary axis for Marlin.** Its documentation does not say that an extra axis can turn, and it has no inverse time (`G93`).

## What the documentation does not say

The posts take the careful way in each of these cases. If you know the answer for your machine, please [open an issue](https://github.com/martinlong1978/fluutcam/issues).

| Firmware | Not documented | What the post does |
|---|---|---|
| RepRapFirmware | An A beyond 360 degrees | Stops posting |
| RepRapFirmware | Whether `M5` takes a spindle number, as `M3` does | Writes `M5` with the number, and `M5` alone |
| RepRapFirmware | Whether a zero that you set during a pause (`M226`) stays | Uses a message (`M291`) instead of a pause |
| RepRapFirmware, Marlin | What the spindle does while `M291` or `M0` waits | Starts it again, or asks you to |
| Marlin | Moving the machine and setting a zero while `M0` waits | Writes one file per tool |
| Marlin | Whether an axis such as A can be rotary | Has no rotary post |
| Marlin | `G94` | Does not write it: `F` is always per minute |

## Next

- [Post G-code](Post-G-code)
- [Machines and posts](Machines-and-Posts)
