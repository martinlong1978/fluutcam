# Grbl, grblHAL and FluidNC

The built-in posts for the three controllers of the Grbl family, what each writes, and what you must set where the controller's behaviour depends on its build or its settings.

No one has run these posts on a machine yet: all are marked **untested** ([Untested posts](Machines-and-Posts#untested-posts)). The tests run the programs of the Grbl and grblHAL posts through the firmwares' own g-code parsers on a PC, and check the FluidNC posts only against the codes it documents. Check a program in a simulator and run it above the work first. Please report how it went.

| Post | For |
|---|---|
| `fluut/grbl` | Grbl 1.1, three axes |
| `fluut/grblhal` | grblHAL, three axes |
| `fluut/grblhal-4x` | grblHAL built with a fourth axis, A along X |
| `fluut/fluidnc` | FluidNC, three axes |
| `fluut/fluidnc-4x` | FluidNC with an A axis along X in its config file |

Choose one as the **Default post** of your machine ([Machines and posts](Machines-and-Posts#the-machines-window)) or on the **Post** stage.

## What each writes

| | Grbl 1.1 | grblHAL | FluidNC |
|---|---|---|---|
| Arcs and helixes (`G2`, `G3` in `G17`, `G18`, `G19`) | yes | yes | yes |
| Drilling cycles `G81`, `G82`, `G83`, `G73` | written as moves | yes | written as moves |
| Reaming and boring | written as moves | written as moves | written as moves |
| Tapping | refused | refused | refused |
| Cutter compensation in the controller | refused | refused | refused |
| Work offsets | `G54` to `G59` | `G54` to `G59` | `G54` to `G59.3` |
| Tool change | a file per tool, or a pause | also `M6` with touch off | also `M6` with touch off |
| Coolant | flood (`M8`) | flood | flood |
| Optional stop | written as `M0`, with a warning | `M1` | written as `M0`, with a warning |
| Longest line | 80 characters | 256 | 255 |

A toolpath that bores stops the spindle in a controller's `G86`; written as moves it leaves the hole at the feed with the spindle turning.

Path control (`G61`, `G64`) is left out of all of them: set the corner behaviour in the controller.

**A tool's length.** None of these posts writes a tool length offset. With a file per tool or a pause, you set Z zero for each tool (a pause asks for it, or probes your [touch plate](Machines-and-Posts#the-machines-window) with `G38.2`). On a machine that is homed, a pause moves to the top of the Z travel (`G53 G0 Z0`) and to the position stored with `G30.1` (`G91 G30 X0 Y0`): store that position in the controller first.

**Homing.** Many small Grbl routers have no limit switches and are never homed. Grbl then counts machine coordinates from where the spindle stood when you switched it on or reset it, so `G53 G0 Z0` can go down into the work. Leave **Homed before each program** off in the [Machines window](Machines-and-Posts#homed-or-not) for such a machine: the programs then have no `G53`, `G28` or `G30`, and the tool goes up above the work in work coordinates. A touch plate is then a stop that asks you to set Z zero. Turn the setting on only if homing is set up (`$22=1`) and you run `$H` each time you switch the machine on.

## Tool change with M6 (grblHAL and FluidNC)

The machine setting **M6, semi-automatic with touch off** writes `T2 M6` and no length code. The spindle and coolant are off by then, and they start again after it. The default for a new machine is still **One file per tool**, which every controller can run. Choose `M6` only when the controller is set up for it:

- **grblHAL** does what its setting `$341` says. Set it to **1, 2 or 3**, and use a sender that supports grblHAL's tool change protocol. **With `$341 = 4` grblHAL ignores `M6` and would cut on with the old tool.** Mode 0 leaves the change to the sender, which FluutCAM knows nothing about.
- **FluidNC** changes a tool only with an `atc` section or an `m6_macro` for the spindle in its config file. **Without one it notes the tool number and would cut on with the old tool.** The section or macro must stop for the change and measure the new tool.

**Stop after M6.** Because a controller that is not set up goes straight on, both posts write a stop after each `T M6`, the first one included:

```
T2 M6
M0 (Check T2 is in and measured, else reset)
S2500 M3
```

Check the tool, then press cycle start. If the tool was not changed, or not measured, reset the controller: do not fit it by hand during the stop and carry on, since its length would not be measured.

It is the post option **Stop after M6** (`stop_after_m6`), on by default, in the [Post options](Machines-and-Posts#post-options) of the machine. Turn it off only when the controller is known to change the tool, or to stop by itself, at `M6`: grblHAL with `$341` other than 4, or FluidNC with an `atc` section or an `m6_macro`. The other tool change styles write no `M6`, so it does nothing there.

## Settings that the posts do not assume

The posts are built for the safe choice. To switch something on for your controller, add the lines to your machine file under `[post_overrides]`, or make a post of your own that extends the built-in one.

**Mist coolant.** Grbl needs a build with `ENABLE_M7`; grblHAL needs a driver that has mist; FluidNC needs a mist pin in its config file (without one it ignores `M7` without a word). In the machine file:

```toml
[post_overrides]
"coolant.kinds" = ["flood", "mist"]
"dialect.add_m_codes" = ["M7"]
```

FluidNC also ignores `M8` without a flood pin.

**`G59.1` to `G59.3` on grblHAL.** They exist when grblHAL is built with `COMPATIBILITY_LEVEL` 0 (the default) or 1:

```toml
[post_overrides]
"work_offsets.codes" = ["G54", "G55", "G56", "G57", "G58", "G59", "G59.1", "G59.2", "G59.3"]
```

**A tool table on grblHAL.** Where your driver has a tool table and an automatic changer, a post of your own can write `G43 H` and offer **M6, automatic with a tool table**:

```toml
format  = "fluut.post/1"
id      = "shop/grblhal-atc"
version = "1.0"
name    = "grblHAL with a tool table"
extends = "fluut/grblhal@1"

[tool_length]
method = "g43_h"

[blocks.tool_length]
lines = [{ id = "length", line = "G43 H[T]" }]

[tool_change]
styles = ["one_file_per_tool", "pause", "m6_touch_off", "m6_tool_table"]

[dialect]
add_words         = ["H"]
add_integer_words = ["H"]
```

With this post, a pause without a re-probe also writes `G43 H`, so the tool table must be right.

## Rotary and indexed Setups

`fluut/grblhal-4x` and `fluut/fluidnc-4x` write an A axis along X, for rotary and indexed Setups. Rotary cuts are in inverse time, `G93` ([The feed of rotary cuts](Machines-and-Posts#the-feed-of-rotary-cuts)), and the [highest speed of the axis](Machines-and-Posts#the-highest-speed-of-the-axis) in the machine definition is kept. A spiral writes large angles such as `A31320`, and the next move takes the nearest angle ([After a spiral](Machines-and-Posts#after-a-spiral-the-short-way-or-back)).

Neither controller's documentation says how large an angle may be. Their parsers take A as written, with no wrapping. Try a spiral above the work before you trust it, and check these:

- **grblHAL** must be built with at least four axes (`N_AXIS`). Mark A as a rotary axis in `$376`: otherwise an inch program (`G20`) turns the part 25.4 times as far as written. The program says so in a comment at its top.
- **Soft limits.** An angle past the axis' travel stops the program with an alarm. On grblHAL, a maximum travel of 0 switches the soft limit of a rotary axis off; on FluidNC, switch soft limits off for A in the config file, or give it room.
- **The clamp.** The posts do not accept `M10` and `M11`, which neither controller documents, so posting stops on a machine that has them as clamp codes. Add the codes your controller does have to `dialect.add_m_codes` in the machine file, or leave the clamp codes empty.

For a program in inches, add the mixin `fluut/mixin/inch` ([Programs in inches](Machines-and-Posts#programs-in-inches)).
