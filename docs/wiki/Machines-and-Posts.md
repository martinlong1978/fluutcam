# Machines and posts

Two kinds of definition describe your equipment:

- A **machine** says what your machine can do: travel, spindle speeds, feed limits, a rotary axis, tool changer.
- A **post** (post processor) says how to write G-code for your controller.

FluutCAM ships a few of each. You can add your own machines in the **Machines** window, and your own posts as text files.

## Built-in machines

| Id | What it is |
|---|---|
| `fluut/generic-3axis-router` | A router with 1000 x 1000 mm of X and Y travel and 150 mm of Z, a 6000 to 24000 rev/min spindle, a manual tool changer. A starting point for your own. Its post is `fluut/gcode`. |
| `fluut/generic-4axis-router` | The same, with a rotary axis A along X that can turn without limit. Its post is `fluut/linuxcnc-4x`. |

A new 3-axis Setup uses the first, and a new rotary or indexed Setup the second. To use another machine, choose it from the **Machine** list in the Setup's inspector ([Add a Setup](Add-a-Setup)). Built-in machines cannot be changed: make a copy in the Machines window (below) and change the copy.

What the machine is used for today: FluutCAM warns when a spindle speed or feed is outside the machine's range (`param.tool_params.spindle_rpm.machine_range`, `param.tool_params.feed.machine_max`), checks that a rotary toolpath has a rotary axis and enough travel, and checks the Z travel before the part is turned (`setup.clearance.index_travel`; with the warning `cam.tool.length_missing` if the tool has no overall length, because the check then only knows the tool tip). The machine does not choose the post for the window or the command line; you do (see below).

## The Machines window

Click **Machines** on the Library tab, or click **Edit machine…** on the Library tab, or right-click a Setup in the Browser and choose **Edit machine…** (the window then opens at that Setup's machine). A project must be open: your machines live in its `machines/` folder.

![The Machines window](images/machines-window.png)

The list on the left has the built-in machines, then the project's own. Under each name are its id (with the major version a Setup names, such as `shop/router-4x@1`), where it comes from (**Built-in** or **Project**), and which Setups use it. Click a machine to see it on the right.

**Make your own machine.**

1. Select the machine that is closest to yours.
2. For a built-in machine click **Make a copy to edit**. For any machine, you can also click **New machine from…** under the list and choose the machine to start from.
3. FluutCAM writes a new file in the project's `machines/` folder, for example `machines/generic-3axis-router-copy.machine.toml`, with the id `user/generic-3axis-router-copy` and the name "Generic 3-axis router (copy)". The note at the bottom of the window says which file it wrote, and the window shows the new machine.
4. Change the fields, then click **Save**.

A copy of a built-in machine **extends** it (`extends = "fluut/generic-3axis-router@1"`): the file holds only what differs from the built-in machine. The form shows all the values, and the line under the name says which machine it extends. When you save, only the values you changed go into the file. If you empty a field, the machine takes the value of the machine it extends again. A copy of one of your own machines is a full copy of its file, comments included.

![A copy of a built-in machine](images/machines-copy.png)

**The fields.** Hover a field, or the small (i) beside its name, for help on it.

| Group | Field | What it is |
|---|---|---|
| General | **Machine name** | The name in the lists, such as the Setup's **Machine** list. |
| | **Machine id** | What a Setup names, such as `user/my-router`: letters, digits and `- _ . /`. The `fluut/` prefix is kept for built-in machines. While a Setup uses the machine, its id cannot change. |
| | **Default post** | The post the machine is meant for, from the posts FluutCAM knows. It is stored in the file; you still choose the post on the Post stage. |
| Travel | **X travel**, **Y travel**, **Z travel** | Min and max of the spindle's gauge line on each axis, in the project's unit. Leave both empty if you do not know: then that travel is not checked. |
| Spindle and feed | **Spindle speed** | Min and max, in rev/min. |
| | **Max cutting feed**, **Max rapid feed** | In mm/min or in/min, as the project. |
| Tool changer | **Kind** | None, Manual or Automatic (ATC). With ATC, **Slots** is the number of tool places. |
| Rotary axes | **Axis letter** | A, B or C. |
| | **Turns about** | Parallel to X or parallel to Y. Rotary and indexed Setups use the axis that turns about X. |
| | **Centre** | A point on the axis line (X, Y, Z), in machine coordinates. |
| | **Turns without limit** | On for an axis that turns any number of times; off to give **Limits** in degrees. |
| | **Positive direction** | Right hand (the default) or left hand. |
| | **Clamp code**, **Unclamp code** | Optional codes such as `M10` and `M11`. |

Use **Add rotary axis** and **Remove axis** to add and remove axes.

Lengths and feeds are shown in the project's unit (the badge in the title bar), and are stored in millimetres. You can type a unit or a sum, as in the inspector: `48in`, `1220`, `2*3000`.

**Errors.** A field that is wrong turns red and its error shows beside it: "Not a number.", "Must be more than the min.", "Give both values, or leave both empty.", "Another machine has this id." and so on. **Save** then writes nothing and says to correct the fields marked in red.

![A rotary axis with limits that are not filled in](images/machines-axes.png)

**Saving.** **Save** writes the machine's file. It changes only the values you changed: your comments, the order of the keys, and the keys the window does not show (gear ranges, `post_overrides`) stay as they were. The new values are used at once: the Setup inspector's **Machine** list shows the machine under its new name, and the speed, feed and travel checks use the new values. Saving a machine file does not change the project, so the title bar shows no `*` for it.

**Undo.** **Undo change** and **Redo change** at the bottom of the window step through your changes to the form; typing in one field is one step. While the window is open, **Ctrl+Z** and **Ctrl+Y** do the same (in a text box they undo your typing). These steps are the window's own: the project's **Undo** does not undo a saved machine file. After **Save** you can still undo in the window, and then **Save** again to write the older values.

**Closing.** **Close**, or the cross, closes the window. If the machine has changes that are not saved, the window asks first: **Discard changes** or **Keep editing**. It asks the same when you click another machine.

## Built-in posts

| Id | For | Notes |
|---|---|---|
| `fluut/gcode` | Plain RS-274/NGC G-code | The base the others build on. Writes arcs as `G2` and `G3`, supports drilling cycles, writes a program in millimetres, ends with `M30` (the `program_end` block). |
| `fluut/linuxcnc` | LinuxCNC | Adds path blending (`G64`) and a tool length offset after each tool change (`G43 H1`). |
| `fluut/grbl` | Grbl 1.1 | No tool changer (a tool change is a stop with a message), no tool length offset from a tool table (you set Z for each tool), no drilling cycles (they are written out as moves), no controller cutter compensation. |
| `fluut/linuxcnc-4x` | LinuxCNC with a rotary A axis along X | For rotary and indexed Setups. |

The Post stage's list offers the four built-in posts above and the posts in the `posts/` folder beside the open project (they appear when the project is opened, or at once after **Import post…** and **Use this post**). The command line takes any post id, including your own. See [Post G-code](Post-G-code). Other controllers (Fanuc, Mach3 and so on) have no built-in post yet: write one that extends `fluut/gcode`, convert the Vectric post processor you already use ([Import posts](Import-Posts)), or ask for one.

## Make your own

A definition is a text file in TOML. FluutCAM finds your files in the **project folder**: put them in these folders beside the project file.

```
my-part.fluut
machines/my-router.machine.toml
posts/my-controller.post.toml
tools/shop.toml
templates/...
```

The folders beside the project file load when you open the project. Their definitions are layered on top of the built-in ones, so a definition of yours can extend a built-in one. A folder of definitions shared between all your projects is not wired in yet ([Known limits](Known-Limits)); copy the files into each project for now.

### A machine

The Machines window (above) writes machine files for you. You can also write one by hand, or edit a file the window wrote; a file you change by hand is read again when you open the project again. This is the machine file of the `flipside` reference project:

```toml
format  = "fluut.machine/1"
id      = "shop/router-4x"
version = "1.0"
name    = "Router with rotary axis"
post    = "shop/linuxcnc-4x@1"

[spindle]
rpm = [6000, 24000]

[feed]
max_cut   = 10000
max_rapid = 15000

[[axis.rotary]]
name        = "A"
parallel_to = "X"
centre      = [0, 0, 0]
continuous  = true

[tool_changer]
kind = "manual"
```

The `id` is what a Setup names: `machine = "shop/router-4x@1"`, where `@1` is the major version. `travel` gives `x`, `y` and `z` limits as `[min, max]` in millimetres. A rotary axis can have limits instead of `continuous = true` (`limits_deg = [-90, 90]`), a `direction` (`right_hand` or `left_hand`), and `clamp` and `unclamp` codes. A machine can start from another with `extends = "fluut/generic-3axis-router@1"` and give only what differs. `[spindle]` can also list gear `ranges`, and `[post_overrides]` changes words and options of the post for this machine (see Post options below); the window does not show these two, and keeps them when it saves.

### A post

A post names its parent with `extends` and can add `mixins`, which are fragments that add a feature. This is the post of the `flipside` project: LinuxCNC plus the rotary A axis.

```toml
format  = "fluut.post/1"
id      = "shop/linuxcnc-4x"
version = "1.0"
name    = "LinuxCNC, 4 axes"
extends = "fluut/linuxcnc@1"
mixins  = ["fluut/mixin/rotary-a"]
```

You then change only what differs: a word's format, a block of lines at the start of the program, the tool-change sequence. Posts are plain declarative text, with `[PLACEHOLDER]` variables in the lines: no loops and no scripting. The full format, with every block and every placeholder, is in the [post processor specification](https://github.com/martinlong1978/fluutcam/blob/main/docs/spec/05-postprocessor-engine.md). Use `fluut post ... --post shop/linuxcnc-4x` to try it.

The built-in posts never change under you: a project names a post by major version (`@1`), and the program records the exact versions it used in its header.

**Blocks that moved in version 1.1.** The G-code of the built-in posts is the same, but two lines moved to blocks of their own. A post of yours that patches them by line id must patch the new block:

| Post | Before (1.0) | Now (1.1) |
|---|---|---|
| `fluut/gcode` | `M30`, line `end` of `footer` | line `end` of `program_end` |
| `fluut/linuxcnc` | `G43 H[T]`, line `length` of `tool_change` | line `length` of `tool_length` |

`fluut/grbl` is 1.1 too: it now declares `[tool_length] method = "g43_1"`.

### What a post can do, and what happens when it cannot

A post says what its controller can do: arcs and the planes it writes them in, helixes, drilling cycles, cutter compensation, a rotary axis, and a block of lines for each event (a dwell, a manual NC item, an index turn). These declarations are ordinary keys and blocks, so a post that extends another, a mixin and a machine change them like anything else.

When a toolpath needs something the post cannot write, FluutCAM does one of three things, always the same one for each capability:

- **Writes it another way** that does the same job. When that changes what the machine does, you get a warning.
- **Refuses**: nothing is written, and the message names the Setup, the toolpath and what is missing.
- **Leaves it out**, with a warning.

| Capability | Declared by | When the post cannot | Warning |
|---|---|---|---|
| Arcs | `arcs.enabled`, `arcs.planes`, `arcs.min_radius`, `arcs.max_radius` | Written as short lines within the toolpath's tolerance | "arcs written as lines" |
| Arc form | `arcs.centre_mode`, `arcs.max_sweep_deg` | Long arcs are split into shorter ones (the same arc) | none |
| Helixes | `helix.enabled`, `helix.planes` | Written as short lines | "helixes written as lines" |
| Drilling cycles | `cycles.enabled`, `cycles.supported` | Written as moves and dwells (the same motion) | none |
| Tapping | `tap` in `cycles.supported` | Refused | |
| Cutter compensation | the `cutter_comp_left`, `cutter_comp_right` and `cutter_comp_off` blocks | Refused | |
| Rotary moves | `rotary.enabled` | Refused | |
| Index turn | the `rotary_index` block | A rapid of the rotary axis (the same motion) | none |
| Dwell | the `dwell` block | Left out | "dwells left out" |
| Manual NC items | the `manual_nc` block | Left out | "manual NC items left out" |
| Program end | the `program_end` block | Refused: every post must say how its program ends | |
| Tool length offset | `tool_length.method`, the `tool_length` block | Refused for a second tool when the method is `none` | |
| `%` lines and program number | `program.percent`, the `o_number` option, the `program_start` block | Not written | none |

An arc that no controller can write as `G2` or `G3` (one in a tilted plane) is always written as lines, without a warning.

**Warnings after posting.** The warnings are grouped by kind, for example "arcs written as lines: 85 moves in 3 toolpaths". In the window, a **Post warnings** window opens after posting, and the status bar says how many warnings there are; click a row to see each Setup and toolpath and the reason. The command line prints the same row, then one indented line for each toolpath ([Post G-code](Post-G-code)). Problems in the post file itself, such as a misspelt key, come first, as "post definition: 1 warning".

![Post warnings after posting](images/post-warnings.png)

### Leave a block out, or make it write nothing

A post that extends another can change a block in two ways that look alike but are not:

```toml
[blocks.dwell]
mode = "remove"   # unset: FluutCAM acts as if the post had no dwell block

[blocks.dwell]
mode = "noop"     # set, and writes nothing: the controller needs nothing here
```

With `remove`, FluutCAM falls back as the table above says: dwells are left out with a warning, a missing `plunge` block uses `feed`, and a block that every post must have (such as `rapid`) is an error. With `noop`, the post says on purpose that nothing is written, so there is no fallback and no warning. A block that moves the machine or changes the cut cannot be a no-op, because the machine would then cut something else without a word: every motion block (`rapid`, `feed`, `plunge`, `retract`, the arc, helix and rotary blocks and their `first_` blocks), `cycle_start`, `cycle_point`, the three cutter compensation blocks, `rotary_index` and `manual_nc`. A post that tries it is refused when you post.

### How a program starts and ends

Every post says how its program ends, in the `program_end` block. `fluut/gcode` ends with `M30`, and every post that extends it does too unless it says otherwise. Some controllers need another end: on RepRapFirmware and Marlin, `M30` deletes a file, and on Centroid `M30` does nothing while `M2` starts the program again. A post for such a controller changes the end, or makes it write nothing:

```toml
[blocks.program_end]
lines = ["M2"]       # this controller's end code

[blocks.program_end]
mode = "noop"        # the controller needs no end code
```

A post that leaves the end unset (`mode = "remove"`, or a post of your own with no `program_end` block) is refused when you post, with a message that says how to declare it. Lines that should come before the end, such as a move to a park position, go in `footer`, which is written just before `program_end`.

A post can also frame each file:

```toml
[program]
percent = true       # a % line first and last in every file

[blocks.program_start]
lines = ["(MY SHOP)"] # first lines of every file, before the FluutCAM comments

[options.o_number]   # only for a controller that reads a program number
type    = "number"
default = 0          # 0 writes no O line
min     = 0
help    = "Program number, written as O<n> at the start of the program."
```

Each file then starts with `%`, `O1234` (when the option is more than 0), the `program_start` lines and the FluutCAM comments, and ends with the footer, the end code and `%`. The `%` and `O` lines never get a line number. A post with `[words.O]` formats the number with it, for example `pad_width = 4` writes `O0012`. When a post splits a long program into several files, each file is a whole program with its own frame, and each next file gets the next program number. The built-in posts write no `%` and no program number: LinuxCNC and grbl read an `O` word as the start of a subroutine.

### Tool length

A post says how its controller takes the length of each tool:

```toml
[tool_length]
method = "g43_h"     # g43_h, g43_1 or none

[blocks.tool_length]
lines = ["G43 H[T]"] # written after each tool change
```

- `g43_h`: the controller has a tool table and `G43 H` applies a tool's stored length (LinuxCNC, Mach3, Centroid). This is the default. FluutCAM writes the `tool_length` block right after the tool change, and again at the start of each file of a split program, since its header cancels the offset with `G49`. `fluut/gcode` has no `tool_length` block, so it writes no length code; `fluut/linuxcnc` writes `G43 H1`.
- `g43_1`: the controller has only a dynamic offset, `G43.1` (grbl, FluidNC). FluutCAM writes no length code: it does not write `G43.1` from its own tool library, so you set Z for each tool, or your controller's probing does.
- `none`: the controller has no length offset (Masso, Marlin, RepRapFirmware). A program with one tool posts as usual. A program with a second tool is refused, and the message names the Setup and the toolpath where the tool changes: that needs one file per tool, or a pause with a Z re-probe.

A `tool_length` block with lines is an error with `g43_1` or `none`: some controllers skip a line they do not know without a word. A post that writes `G43` on its tool change line itself can make the block a no-op (`mode = "noop"`).

The tool change style, a machine setting coming later, will refine this: `G43 H` then belongs to the style "M6, automatic with a tool table", one file per tool and pauses with a re-probe make `none` safe for several tools, and a Masso machine applies the stored length on `M6` by itself.

### Post options

A post can have options: settings that depend on how your controller is set up, or on your shop. Each has a type, a default and a help text:

```toml
[options.spindle_start_delay]
type    = "number"       # number, text, choice or bool
default = 0
min     = 0              # numbers only, optional
max     = 60
help    = "Seconds to wait after the spindle starts."

[blocks.spindle_on]
mode  = "append"
lines = [{ when = "option.spindle_start_delay > 0", line = "G4 P[option.spindle_start_delay]" }]
```

A `choice` option lists its `choices`, for example `choices = ["seconds", "milliseconds"]`. To change an option, set its `value`, without repeating the rest:

- in a post that extends it: `[options.spindle_start_delay]` then `value = 2`;
- for one machine, in the machine file: `[post_overrides]` then `"options.spindle_start_delay.value" = 2`.

A line uses an option as `[option.NAME]`, and a condition as `option.NAME`. A number is written as it is, never converted to inches. A `bool` (yes or no) option can only be tested in a condition. An option set to a value of the wrong type, or outside its range or its choices, stops the post with a message that names it. A machine that sets an option the post does not have gets a warning ("post definition"), and the value is ignored, so a machine still works with another post. The Machines window does not show options yet: set them in the files.

## Not yet

- A shared folder of machines for all your projects: the Machines window writes into the open project's `machines/` folder.
- Using a rotary axis's direction and clamp codes in the built-in posts: the window and the file keep them, but the posts do not write them yet.
- Importing machines from other CAM programs. Vectric posts import with **Import post…** or `fluut posts import` ([Import posts](Import-Posts)) and Fusion tool libraries with **Import tools…** or `fluut tools import` ([Import tools](Import-Tools)).
- Making an imported post extend the closest built-in one (it is written as a standalone post).
- Showing and changing post options in the Machines window: set them in the post or machine file.
- Remembering the post you chose in the project: the Post stage's list is a choice for this window, and the project file does not store it.
- A user folder of definitions shared between projects.
- More built-in posts (Fanuc, Mach3, Marlin and so on).

## Next

[Tools](Tools)
