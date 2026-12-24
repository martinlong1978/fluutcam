# Mach3, Mach4 and UCCNC

The posts for Mach3, Mach4 and UCCNC: what each one writes, and the settings of the controller you must check first. [Machines and posts](Machines-and-Posts) explains the options and the settings of a machine.

**No one has run these posts on a machine yet.** They are written from the makers' own manuals and are marked **untested** ([Untested posts](Machines-and-Posts#untested-posts)). Run the first program with the tool well above the part, with your hand on the stop, and tell us how it went.

| Post | For |
|---|---|
| `fluut/mach3` | Mach3 Mill, 3 axes |
| `fluut/mach3-4x` | Mach3 with a rotary axis A along X |
| `fluut/mach4` | Mach4 Mill, 3 axes |
| `fluut/mach4-4x` | Mach4 with a rotary axis A along X |
| `fluut/uccnc` | UCCNC, 3 axes |
| `fluut/uccnc-4x` | UCCNC with a rotary axis A along X |

## Check these settings first

These controllers read some codes in the way a setting says. Where a code can set the behaviour, the program sets it. The rest is in this table. The program names most of these settings in comments at its top.

| Setting | Mach3 | Mach4 | UCCNC |
|---|---|---|---|
| **Unit** | set by the program (`G20`, `G21`) | set by the program | **The profile must be in the unit of the program.** UCCNC has no `G20` and `G21` |
| **Arc centres** | set by the program (`G91.1`) | set by the program | always as FluutCAM writes them |
| **Time of a dwell** | **G04 Dwell param in Milliseconds** must agree with the option **Dwell unit** | nothing to set | The general setting for dwells in seconds must agree with the option **Dwell unit** |
| **What `M6` does** | **Ignore Tool Change**, **Stop Spindle, Wait for Cycle Start** or **Auto Tool Changer** | the `M6` macro of the profile | ignore, stop and wait, or run the macro |
| **Rotary axis** | **Rot 360 rollover** and **Ang Short Rot on G0** off; the axis ticked under **Angular properties** | rollover off | **Roll over on 360°** off |
| **Homing** | needed for a program with `G53`; with [Homed before each program](Machines-and-Posts#homed-or-not) off, there is none | the same | the same |

## What they have in common

- The header of every file sets the modes the program needs, whatever a program before it left behind.
- Arcs and helixes in all three planes, with the centre measured from the start point.
- Drilling cycles `G81`, `G82`, `G83`, `G73` and `G85`, cutter compensation, flood and mist coolant.
- All four [tool change styles](Machines-and-Posts#tool-change-styles). With **M6, automatic with a tool table**, `G43 H` with the tool's number stands after the change.
- **Parking** goes to the machine's X0 Y0 (`G53 G0 X0 Y0`), after Z has gone up (`G53 G0 Z0`). `G28` and `G30` are not used: the manuals do not say that an axis left out of the line stays where it is, and the part could turn. To park elsewhere, set `"park.position" = [x, y]` in the machine's `[post_overrides]`, in millimetres of machine coordinates.
- **A touch plate** is a stop that asks you to set Z, with the warning "touch plate re-probes written as stops". These controllers probe with `G31`, not `G38.2`.
- **After a stop** (`M0`, `M1`) in a toolpath, the program starts the spindle again before the next move, and waits for the **Spindle start delay** if you set one. Mach4 stops the spindle at `M0` and `M1`. The manuals of the other two do not say.
- **Path control** (option): nothing, unless you choose it. **Exact stop** writes `G61` (`G61.1` on UCCNC) and **Blend** writes `G64`. None of them reads a tolerance with `G64` as LinuxCNC does, so a blend tolerance is left out, with a warning. How far a corner is rounded is set in the controller.
- **Comments** are in parentheses and start with a word of FluutCAM, such as `(Tool: 6 mm flat)`. Mach3 shows a comment that starts with `MSG,` as a message, so a name never stands alone in one. FluutCAM writes no such messages.
- `M10`, `M11`, `G90.1` and `G38.2` are refused in the codes you type. If your machine has a macro for its clamp, add the code to the machine file: `"dialect.add_m_codes" = ["M10", "M11"]` under `[post_overrides]`.

## Tool change with M6

**Mach3 and UCCNC can be set to ignore `M6`, and would then cut on with the old tool.** Mach4's guide does not say what `M6` does when the profile has no macro for it. So all of these posts write a stop after each `M6`, the first one included, with the spindle still off:

```
T2 M6
M0 (Check T2 is in and measured, else reset)
G43 H2
S2500 M3
```

Check the tool, then press cycle start. If the tool was not changed, or not measured, reset the controller.

It is the post option **Stop after M6** (`stop_after_m6`), on by default, in the [Post options](Machines-and-Posts#post-options) of the machine. Turn it off only when you know that the controller changes the tool, or stops by itself, at `M6`.

The default of a new machine is still **One file per tool**, which writes no `M6`.

## Mach3

- **Dwell unit** (option): **Seconds**, or **Milliseconds** when *G04 Dwell param in Milliseconds* is ticked in Mach3's configuration. With the wrong choice, a wait of 2 seconds takes 2 milliseconds, or more than half an hour. The manual gives the time in the drilling cycles in seconds and does not say if the setting changes it, so with **Milliseconds** a drilling cycle with a dwell is written as moves.
- **Coolant**: the manual's table has `M7` for mist and `M8` for flood, and its text has them the other way round. Try which one switches your coolant, and set **Flood coolant code** and **Mist coolant code** under **Post options**.
- **Tapping**: `G84`, with the feed worked out from the spindle speed and the pitch. Use a tap holder that gives. `G84` has no dwell here: a dwell in the toolpath is left out, with a warning.
- **Boring**: `G86`, which stops the spindle at the bottom and starts it again at the top.
- **Work offsets**: `G54` to `G59`, and `G59 P7` to `G59 P254`. (`G59 P1` to `P6` are `G54` to `G59`.)

## Mach4

`fluut/mach4` extends `fluut/mach3`. What is different:

- **Dwells** are always in seconds with a decimal point, such as `G4 P2.000`. One edition of Mach4's guide reads every time in seconds. The later one reads a number without a decimal point as milliseconds. With the point, both mean seconds. The option **Dwell unit** has this one choice.
- **Tool change**: `T2` and `M6` stand on two lines. With some tool changers, the `T` in the line of `M6` is the tool to use *next*. On two lines it is always the tool to put in.
- **Boring** is written as moves, not as `G86`: the two editions do not agree on its dwell, and they do not say that the spindle starts again.
- **Tapping**: `G84` as on Mach3. Rigid tapping (`G84.2`) depends on the machine, and the post does not use it.
- **Work offsets**: `G54` to `G59`, and `G54.1 P1` to `G54.1 P248`.
- Do not type `G10 L20 P0` in a manual NC item, as you would on LinuxCNC: on Mach4 it does not set the work offset in use.

## UCCNC

- **The unit.** UCCNC has no code for inches or millimetres: a program is in the unit your profile is set up in. The program says its unit in a comment at the top, `(Unit G21: …)` for millimetres or `(Unit G20: …)` for inches. **Check it before you run the program: in the wrong profile, every move is 25.4 times too long or too short.** For a profile in inches, make a post of your own with the mixin `fluut/mixin/inch` ([Programs in inches](Machines-and-Posts#programs-in-inches)).
- **Dwell unit** (option): **Milliseconds**, or **Seconds** when UCCNC's general settings say so. With **Seconds**, a drilling cycle with a dwell is written as moves, since the manual gives the time in the cycles in milliseconds.
- **Tapping is refused.** UCCNC's `G84` follows the spindle and needs an encoder, and we could not read in the manual what the spindle does after it.
- **Boring** is written as moves, not as `G86`, for the same reason.
- **Optional stop**: UCCNC's `M1` always stops, so it is written as `M0`, with the warning "optional stops written as stops".
- **Work offsets**: `G54` to `G59`.

## Rotary and indexed Setups

`fluut/mach3-4x`, `fluut/mach4-4x` and `fluut/uccnc-4x` write an A axis along X. Rotary cuts are in inverse time, `G93` ([The feed of rotary cuts](Machines-and-Posts#the-feed-of-rotary-cuts)), and the [highest speed of the axis](Machines-and-Posts#the-highest-speed-of-the-axis) in the machine definition is kept.

**The rollover settings must be off.** With them, the controller counts the axis from 0 to 360 degrees only, or takes the shorter way to an angle. A program that turns the part the long way would then turn it the wrong way, in the cut. The program says so in a comment at its top.

**Posting stops at an angle beyond 360 degrees**, with "A turns beyond 360 degrees, the most the controller is known to read". A spiral needs such angles. FluutCAM cannot see the settings of your controller, so it takes the careful side. When you have checked that the rollover settings are off, lift the limit in the machine file:

```toml
[post_overrides]
"dialect.max_angle" = 0        # no limit
```

Then turn the axis by hand with `G0 A720` from `A0`, with nothing in the way. It must make two full turns. If it does not, take the line out again.

- **Mach3**: A must be ticked under **Angular properties**. Otherwise Mach3 reads the angle as a length, and an inch program turns the part 25.4 times as far.
- **Mach4**: the programming guide leaves out rotary moves altogether.
- **UCCNC**: the manual does not say how its **Rotary axis** setting and `G93` work together. Time a rotary cut above the work.

## What the documentation does not say

The posts take the careful way in each of these cases. If you know the answer for your machine, please [open an issue](https://github.com/martinlong1978/fluutcam/issues).

| Controller | Not documented | What the post does |
|---|---|---|
| Mach3 | Whether the dwell setting also changes the time in `G82` and `G86` | Writes them as moves with **Milliseconds** |
| Mach3, UCCNC | Whether the spindle keeps turning at `M0` and `M1` | Starts it again |
| Mach3, UCCNC | Whether `G28` and `G30` move the axes that are not named | Parks with `G53` |
| Mach3 | `G97` (the spindle in revolutions per minute) | Leaves it out |
| Mach4 | What `M6` does without a macro | Stops after `M6` |
| Mach4 | An A beyond 360 degrees, and the rollover setting | Stops posting |
| Mach4, UCCNC | The longest line | Keeps to 80 characters |
| UCCNC | What the spindle does after `G84` and `G86` | Refuses the tap, and writes the bore as moves |
| UCCNC | Whether the dwell setting also changes the time in `G82` | Writes it as moves with **Seconds** |

## Next

- [Post G-code](Post-G-code)
- [Machines and posts](Machines-and-Posts)
