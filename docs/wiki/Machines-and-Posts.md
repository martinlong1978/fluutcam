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

To change a built-in machine, make a copy in the Machines window (below) and change the copy, or change [its file](#the-built-in-definitions-as-files).

## The project's machine

Every project has a machine. **New project** asks for it: the list starts at **Generic 3-axis router** and also has the generic router with a rotary axis and the machines in the `machines/` folder of the folder you chose. To change it later, choose another machine in the **Project machine** list on the title bar, beside the unit badge. That is one undo step.

Every Setup uses the project's machine: a Setup has no machine of its own. Rotary and indexed Setups need a project machine with a rotary axis. On a project whose machine has none, **New Rotary Setup**, **New Indexed Setup** (from the ribbon, the Browser's context menu or the inspector) and a change of **Kind** to Rotary or Indexed are refused, and the status bar says to change the project machine first. Scripts get the same refusal. While the project has rotary or indexed Setups, a machine without a rotary axis cannot be chosen as the project machine: the status bar names those Setups.

In the project file the machine is the line after `units`:

```toml
format  = "fluut.project/1"
name    = "my-part"
units   = "mm"
machine = "fluut/generic-3axis-router@1"
```

A project file without this line is not opened. The status bar (or the command line) says: "the project has no machine: add a line such as `machine = "fluut/generic-3axis-router@1"` after `units`, naming a built-in machine or one in the project's `machines` folder". A project whose machine cannot be loaded (its file is not in the `machines/` folder, or has an error) is not opened either: the error `project.machine.unknown` names the machine and what is wrong ([Diagnostics](Diagnostics)). A `machine` line in a Setup is not read: FluutCAM warns "unknown key `setup[0].machine` ignored" and the Setup uses the project's machine. A machine file removed while the project is open stops **Calculate**, **Simulate** and **Post** with the same error.

What the machine is used for today: FluutCAM warns when a spindle speed or feed is outside the machine's range (`param.tool_params.spindle_rpm.machine_range`, `param.tool_params.feed.machine_max`), checks that a rotary toolpath has a rotary axis and that A stays within its limits, checks the Z travel before the part is turned if the machine says how high its rotary axis stands (`setup.clearance.index_travel`, with the tool that is then in the spindle, that of the last toolpath before the turn that cuts; a toolpath with nothing left to cut brings no tool into the program; with the warning `cam.tool.length_missing` if the tool has no overall length, because the check then only knows the tool tip), and checks where the program goes against the travel ([Travel](#travel-what-is-checked)). The machine also names the post that the window, the command line and scripts use, unless you choose another ([Which post is used](Post-G-code#which-post-is-used)).

## Travel: what is checked

A machine without soft limits runs into its end stop when a program asks for a place it does not have. **Give your machine its real travel**: the built-in machines only guess it. An axis with no travel in the definition is not checked; the warning `setup.travel.missing` names the machine and those axes, once, after **Calculate**, in the window before a program is saved and in `fluut post`.

FluutCAM does not know where your work zero is in the machine. So it can only refuse what no work zero can put right, and warn about the rest with the numbers to check.

**Post refuses** (an error):

| What | Code |
|---|---|
| In one Setup, one tool goes from a lowest to a highest Z (cuts, clearance heights, the retract before a turn, the way over fixtures) that are further apart than the Z travel. For X and Y, all the tools of the Setup count. | `setup.travel.span` |
| Only where you gave the position of the rotary axis ([below](#where-the-rotary-axis-stands)): in a rotary or indexed Setup, a place outside the travel whatever the tool is. That is Y outside, the tool tip alone above the Z travel, or the spindle below it even with the tool out by its whole length. | `setup.travel.outside` |
| Only where you gave the Z of the rotary axis: the spindle would be above the Z travel when A turns the part to the next Setup. | `setup.clearance.index_travel` |
| The post parks with `G53` at a machine X or Y outside the travel. | `setup.travel.outside` |
| The index angle of a Setup is beyond the limits of the rotary axis. | `setup.travel.angle` |

**A warning**, after **Calculate** and in a post:

- **The zero is not known** (`setup.travel.zero`): the Setups of one work offset use more than half of the Z travel, or more than 90 % of the X or Y travel. The message gives two numbers. Set your work zero, jog the tool tip to it (for X and Y, the spindle) and read the machine position: it must lie between them. For Z, do this with each tool. For Y and Z of a rotary or indexed Setup you get this only where the position of the rotary axis is not known. Where the Setups together need more than the whole travel, the program runs only if you set the zero again between them.
- **How far the tool sticks out** (`setup.travel.stickout`): only where you gave the Z of the rotary axis. It is about a height above or below the axis that the machine reaches only with a tool that sticks out enough, or not too far. Part of a tool sits in the collet, so FluutCAM does not take its overall length as the answer. Measure it.
- **An axis has no travel** (`setup.travel.missing`): nothing is checked for it. Enter the travel in [the Machines window](#the-machines-window).
- **The turning axis has no limits** (`setup.travel.limits_missing`): it is not marked as continuous, and the definition does not say how far it turns, so no angle is checked. You get this only when a rotary or an indexed Setup uses the axis. Enter its limits, or mark it as continuous.

### Where the rotary axis stands

A program for a rotary or indexed Setup does not depend on where the rotary axis stands in the machine: you set Y and Z zero on the axis, and every number in the program is measured from there. FluutCAM uses the position for one thing only, to compare the program with the travel of the machine. With the position it can say, for example, that a tool that sticks out too far takes the spindle to the top of its travel.

Every machine is different here, so **no built-in machine gives a position**. As long as you have not given one, FluutCAM does not guess: it checks a rotary or indexed Setup like any other, and tells you between which machine positions the work zero has to be if the program takes much of the travel.

To have it checked, measure the axis and enter it under **Centre** in [the Machines window](#the-machines-window):

- **Y:** move the spindle over the middle of the axis and read the machine Y.
- **Z:** bring the tool tip to the height of the axis and read the machine Z. Subtract the length that the tool sticks out below the spindle nose. For example, a reading of -40 with a tool that sticks out 45 mm gives -85.

You can give one of the two and leave the other empty. A message that uses the position names the machine and the field **Centre**. If the axis moves to another place on the table, measure again, or empty the fields.

A smaller program says nothing. It can still hit an end stop if you set the work zero near the end of the travel.

## The Machines window

Click **Machines** on the Library tab, or click **Edit machine…** on the Library tab, or right-click a Setup in the Browser and choose **Edit machine…**, or select a Setup and choose **Edit machine…** in the menu **⋯** at the right of its name in the inspector (the window then opens at that Setup's machine). A project must be open: the window lists the machines it can use, and your machines live in its `machines/` folder or in the [user folder](#the-user-folder-definitions-shared-by-all-projects).

![The Machines window](images/machines-window.png)

The list on the left has the built-in machines, then those of the user folder, then the project's own. Under each name are its id (with the major version a Setup names, such as `shop/router-4x@1`), where it comes from (**Built-in**, **User folder** or **Project**), and what uses it: "The project" for the project's machine, then the Setups. Click a machine to see it on the right.

**Make your own machine.**

1. Select the machine that is closest to yours.
2. For a built-in machine click **Make a copy**, or change the built-in machine itself (see [the files](#the-built-in-definitions-as-files)). For any machine, you can also click **New machine from…** under the list and choose the machine to start from.
3. FluutCAM writes a new file in the project's `machines/` folder, for example `machines/generic-3axis-router-copy.machine.toml`, with the id `user/generic-3axis-router-copy` and the name "Generic 3-axis router (copy)". The note at the bottom of the window says which file it wrote, and the window shows the new machine.
4. Change the fields, then click **Save**.

To make the machine in the user folder instead, so every project can use it, click **Make a copy in the user folder**, or **New machine in the user folder from…** under the list.

A copy of a built-in machine **extends** it (`extends = "fluut/generic-3axis-router@1"`): the file holds only what differs from the built-in machine. The form shows all the values, and the line under the name says which machine it extends. When you save, only the values you changed go into the file. If you empty a field, the machine takes the value of the machine it extends again, except under **Centre**, where an empty field means that the position is not known. A copy of one of your own machines is a full copy of its file, comments included.

![A copy of a built-in machine](images/machines-copy.png)

**The fields.** Hover a field, or the small (i) beside its name, for help on it.

| Group | Field | What it is |
|---|---|---|
| General | **Machine name** | The name in the lists, such as **Project machine** on the title bar. |
| | **Machine id** | What the project names, such as `user/my-router`: letters, digits and `- _ . /`. The `fluut/` prefix is kept for built-in machines. While the project uses the machine, its id cannot change. |
| | **Default post** | The post the machine is meant for, from the posts FluutCAM knows. Projects on this machine use it, unless you choose another for the project on the Post stage ([Which post is used](Post-G-code#which-post-is-used)). |
| Travel | **X travel**, **Y travel**, **Z travel** | Min and max of the spindle's gauge line on each axis, in the project's unit. Leave both empty if you do not know: then that travel is not checked. |
| | **Homed before each program** | Turn it on if you home the machine each time you switch it on. Only then does a program move in machine coordinates ([below](#homed-or-not)). Off by default. Always on with a tool changer of the kind **Automatic (ATC)**. |
| Spindle and feed | **Spindle speed** | Min and max, in rev/min. |
| | **Max cutting feed**, **Max rapid feed** | In mm/min or in/min, as the project. |
| Tool changer | **Kind** | None, Manual or Automatic (ATC). With ATC, **Slots** is the number of tool places. |
| | **Tool change** | How a program changes tools (below). The list has only the choices the machine's **Default post** can write. |
| | **Re-probe Z after each change** | With **One file with pauses**: after each change Z zero is set again for the new tool. Always on where the post has no tool length offset. |
| | **Re-probe with** | With the re-probe: **A stop: you set Z zero**, or **A probing cycle to the touch plate** (below). |
| | **Touch plate at**, **Plate thickness**, **Probe feed**, **Max probe depth** | With the probing cycle: where the plate lies (X and Y in work coordinates), how thick it is, how fast the tool goes down to it, and how far it may go. |
| | **Park at program end** | Off by default. On: at the end of each program, Z rises to the top of its travel and the machine parks, as for a pause. A machine that is not homed goes up above the work and does not park. |
| Post options | One row for each option of the **Default post** | What the post lets you set for your controller and shop, such as **Path control** and **Spindle start delay** (below). |
| Rotary axes | **Axis letter** | A, B or C: the letter of the axis in the program. The post must have an axis of that letter ([Rotary axes in a post](#rotary-axes-in-a-post)). |
| | **Turns about** | Parallel to X or parallel to Y. Rotary and indexed Setups use the axis that turns about X. |
| | **Centre** | Where the axis stands, in machine coordinates, if you have measured it: Y and Z for an axis that turns about X, X and Z for one that turns about Y. An empty field shows "not known", and you can empty it again at any time. How to measure it and what it is for: [Where the rotary axis stands](#where-the-rotary-axis-stands). If you change the travel and not the position, a note asks you to check it. |
| | **Turns without limit** | On for an axis that turns any number of times; off to give **Limits** in degrees. |
| | **Unwind after a toolpath** | Shown for an axis that turns without limit. Off (the default): after a toolpath that turned the axis many times, the next move takes the nearest angle ([After a spiral](#after-a-spiral-the-short-way-or-back)). On: the axis turns back, as an axis with limits does. For an axis with a cable or a hose. |
| | **Positive direction** | Right hand (the default) or left hand: which way the part turns for a positive angle (below). |
| | **Highest speed** | The fastest the axis turns, in rev/min; empty if you do not know it. Rotary cuts are kept within it ([The highest speed of the axis](#the-highest-speed-of-the-axis)). |
| | **Clamp code**, **Unclamp code** | The codes that hold the axis and let it go, such as `M10` and `M11` (below). Give both, or leave both empty if the axis has no clamp. |

Use **Add rotary axis** and **Remove axis** to add and remove axes.

**Which way the axis turns.** FluutCAM turns the part by the right-hand rule: with your right thumb along plus X, a positive A turns the part the way your fingers curl. If your machine turns the part the other way, set **Positive direction** to **Left hand**: every A value in the program, for moves and for index angles, then has the other sign, and the part turns as FluutCAM shows it. The axis's **Limits** are the machine's own A values. To find out, move A from 0 to 90 by hand with no tool fitted, and look at the part from its plus X end, toward minus X: if it turned counter-clockwise, the axis is right hand; clockwise, left hand. Getting this wrong cuts the mirror image of the part, or the wrong side of it.

**The clamp.** With clamp codes, the axis is held whenever it does not have to turn:

- an index turn is written as unclamp, turn, clamp;
- a rotary toolpath that cuts with A still and turns between the cuts (**Rotary along X**) is clamped for each cut;
- a rotary toolpath that cuts while A turns is unclamped before its first move and clamped after its last, never in between;
- the axis is clamped at a tool change, at a park and at the end of each file;
- each file starts by unclamping before its first turn, because a file can be run on its own and the clamp may be on.

The codes are checked like every other line ([Codes the controller accepts](#codes-the-controller-accepts)): LinuxCNC has no `M10` and `M11`, so posting for it stops on them. There a clamp is usually wired to a digital output, switched with `M64 P0` and `M65 P0`; the built-in `fluut/linuxcnc-4x` accepts those. For a code of your own, such as a LinuxCNC macro `M110`, add it in the machine file: `[post_overrides]` then `"dialect.add_m_codes" = ["M110", "M111"]`. To write more than the code, such as a wait for the clamp to close, give your post the blocks:

```toml
[blocks.rotary_clamp]
lines = ["[CLAMP_CODE]", "G4 P0.5"]

[blocks.rotary_unclamp]
lines = ["[UNCLAMP_CODE]", "G4 P0.5"]
```

**How tools are changed.** **Tool change** has four choices:

| Choice | What the program does at a tool change | Where the tool's length comes from |
|---|---|---|
| **One file per tool** | Ends, and the next tool gets a file of its own (`my-part.ngc`, `my-part.2.ngc`, …). Each file starts with its tool and the tool it follows, for example `(Tool 2 of 3: T2 5 mm drill)` and `(Follows T1: 6 mm flat)`. No tool change code is written. | You fit the tool and zero Z before you run its file, in [each work offset](#z-zero-in-more-than-one-work-offset) that the file names. |
| **One file with pauses** | Stops the spindle and coolant, rises (on a [homed](#homed-or-not) machine with `G53 G0 Z0`, to the top of its Z travel), parks (homed only: `G91 G30 X0 Y0` on the built-in posts), and stops with a message: `M0 (Change to T2: 5 mm drill)`. With the re-probe it stops again, `M0 (Set Z zero for T2 in G54: 5 mm drill)`, or probes the touch plate. | The re-probe. Without it, the tool table (`G43 H2`) where the post has one, or you. |
| **M6, semi-automatic with touch off** | The post's tool change (`T2 M6`): the controller stops for the change and you touch the tool off. | The touch off. FluutCAM writes `G43 H2` only where the controller needs it to use the touch off (LinuxCNC keeps it in its tool table). |
| **M6, automatic with a tool table** | The post's tool change (`T2 M6`): the controller changes the tool. | The tool table: `G43 H2` after the change where the controller needs it. |

A machine file without the setting makes **One file per tool**, the choice every controller can run. The built-in machines choose **M6, automatic with a tool table**, and a machine made from one with **New machine from…** or **Make a copy** starts with its choice. Every project has a machine, so a program always changes tools as its machine says. Grbl cannot write `M6`: to post for Grbl, use a machine whose tool change is **One file per tool** or **One file with pauses** (make a copy of the generic router and change it).

### Homed or not

Machine coordinates count from the place where the machine found its switches. On a machine that was not homed, the controller counts from wherever the spindle stood when you switched it on. `G53 G0 Z0` can then drive the tool **down**, and a park can drive the machine into its frame. So FluutCAM asks: **Homed before each program**, in the group Travel.

- **On.** The tool goes to the top of the Z travel (`G53 G0 Z0`) at the start of a program, after every tool change and after every stop, then across, then down. A pause and the program end can park. Such a program says so when you post it (the warning "home the machine before you run this program") and in a comment at its top: `(Moves in machine coordinates: home the machine before you run this)`. Home the machine before you run it.
- **Off.** The program has no `G53`, `G28` or `G30`. If an indexed Setup starts with a stop and the first tool comes with `M6`, the part turns before the program can raise the tool. The post warns you: raise the tool well above the part before you start. The tool goes up in work coordinates: at the start and after a change or a stop to the height at which the next toolpath starts, which is above the stock and the fixtures of the Setup, and before a pause to the highest safe Z of the program. You get the warnings "safe retracts in work coordinates" and "parks left out" where that matters. A touch plate becomes a stop that asks you to set Z zero, because the program cannot take a new tool above the clamps on its way to the plate. A line with one of these codes in a **Manual NC** toolpath or in a block of your own post stops the post, with a message that says why.

In a machine file it is the line `homed = true`, above the first table. It is off on the built-in machines.

### Z zero in more than one work offset

A Z zero that you set for a tool holds in one work offset only. So where you zero the tools yourself, each work offset needs a zero for each tool that cuts there. This is so with **One file per tool**, with **One file with pauses** unless the post applies a stored length, and with **M6, semi-automatic with touch off** where the controller does not keep the touch off in its tool table.

- **One file with pauses** and **M6, semi-automatic with touch off**: when the program goes to a work offset in which the tool in the spindle has no Z zero yet, it stops the spindle and coolant, takes the tool up, changes the work offset, and stops with `M0 (Set Z zero for T2 in G55: 5 mm drill)`. The prompt after a tool change names the work offset too. It asks again when another tool was zeroed in that offset in between.
- **One file per tool**: each file says at its top what to set, for example `(Before you start: set Z zero for T2 in G54 and G55)`. The program does not stop for it. You also get the warning "Z zero needed in more than one work offset", which names the tool and the offsets.
- A post with no `tool_probe` block cannot ask, so posting stops with an error that names the tool and the work offset.

Where the controller applies a stored length (`G43 H`, or `M6` itself), the zero holds for every tool, and nothing changes. A project with one work offset has none of these stops and comments.

**The touch plate.** With **Re-probe with** set to **A probing cycle to the touch plate**, the re-probe after a pause goes up again (`G53 G0 Z0`, since you may have moved the new tool), over the plate (`G0 X-20 Y-20`), probes down to it (`G91 G38.2 Z-50 F60`, then `G90`), sets the work Z where the tool touches to the plate's thickness (`G10 L20 P0 Z12.7`), and rises to the program's safe Z (`G0 Z25`). Set the plate where it lies when you change tools: the position is in work coordinates, and Z zero becomes the surface the plate lies on. All four values are needed. LinuxCNC and Grbl have the probing cycle; where a post has none (`fluut/gcode`), the re-probe is the stop that asks you to set Z zero, with the warning "touch plate re-probes written as stops", and the window says so under the list. The same happens on a machine that is not [homed](#homed-or-not), where the post can use `G53` only with a Z travel that the machine does not give, and in every work offset but the first of the program: the plate has one place on the table, and its X and Y are counted from the first work offset.

**Park at program end.** With **Park at program end** on, each program for a homed machine ends with the safe retract and the park of a pause (`G53 G0 Z0`, `G91 G30 X0 Y0`, `G90` on the built-in posts) before the end code, so the spindle is out of the way to unload the part. With one file per tool, every file ends so. A post without `G53` or a park gives the same warnings as a pause.

The list offers only what the machine's **Default post** can write: Grbl has no `M6` and no tool table, so it offers one file per tool and one file with pauses. Without a default post, all four are offered. The post you choose on the Post stage decides in the end: if it cannot write the machine's choice, posting stops with a message that names the style and the choices it offers. Where `M6` needs a macro or a setting on the controller, the window shows the post's note under the list (LinuxCNC: a tool change set up in its INI and HAL files). The Setup's inspector shows its machine's choice in the row **Tool change**, and **Edit machine…** there opens this window.

![How tools are changed](images/machines-tool-change.png)

**Post options.** The options that the machine's **Default post** declares, one row each, with the name, help, unit, range and choices that the post gives them. The built-in posts have **Drilling cycles return to** (not Grbl or FluidNC, which have no drilling cycles), **Flood coolant code**, **Mist coolant code**, **Path control**, its **blend tolerance** and **Spindle start delay**, and LinuxCNC has **Tapping** too, grblHAL, FluidNC, Mach3, Mach4 and UCCNC have **Stop after M6**, and Mach3, Mach4 and UCCNC **Dwell unit**; a post of your own can have others ([Post options](#post-options)). Every program of the machine uses the values.

![The post options of a machine](images/machines-post-options.png)

- A row without a value uses the post's default. An empty box shows the default in grey, and a list shows it as **Default (…)**. The default and the allowed range of a number are at the end of its row. In a machine that extends another, the other machine's value applies first.
- Type or choose a value to set it. A value that is the same as the default is kept too: the machine then stays as it is if a later version of the post has another default.
- To go back to the default, click **Use default** beside the box, empty the box of a number, or choose **Default (…)** in a list.
- A value that the post does not accept is red, with the reason at the end of its row, also when somebody wrote it into the file by hand. **Save** writes nothing until it is put right or set back to the default.
- Lengths and feeds are in the project's unit, like the other fields; the file has millimetres. Other units, such as seconds, are as the post gives them.
- When you choose another **Default post**, the options change with it. Values that the new post also has are kept. The others are named under **Default post**, and **Save** takes them out of the file; until then, choosing the old post brings them back.
- With no default post, or one that is not in the library, the options cannot be shown. The values in the file stay.

The values go into the machine file as `"options.NAME.value"` under `[post_overrides]`. Everything else there stays as you wrote it. A value for an option that the default post does not have (written by hand, for another post) stays too, and a line under the options names it. A comment on the line of an option, or right above it, goes when its value goes.

Lengths and feeds are shown in the project's unit (the badge in the title bar), and are stored in millimetres. You can type a unit or a sum, as in the inspector: `48in`, `1220`, `2*3000`. A field you did not change keeps the exact value in the file, even though the form shows it rounded (a project in inches shows 1220 mm as 48.0315 in): only a field whose text you changed is written. Typing a field's old text back keeps the exact value too.

**Errors.** A field that is wrong turns red and its error shows beside it: "Not a number.", "Must be more than the min.", "Give both values, or leave both empty.", "Another machine has this id." and so on. **Save** then writes nothing and says to correct the fields marked in red.

![A rotary axis with limits that are not filled in](images/machines-axes.png)

**Saving.** **Save** writes the machine's file. It changes only the values you changed: your comments, the order of the keys, and the keys the window does not show (gear ranges, the other `post_overrides`) stay as they were. The new values are used at once: the Setup inspector's **Machine** list shows the machine under its new name, and the speed, feed and travel checks use the new values. Saving a machine file does not change the project, so the title bar shows no `*` for it.

If the file has changed since you opened the machine here, for example in a text editor or in another window, **Save** writes nothing and says so. The same holds when the machine it extends has changed. Click **Load the new values** to see what the files have now, and make your changes again.

**Undo.** **Undo change** and **Redo change** at the bottom of the window step through your changes to the form; typing in one field is one step. While the window is open, **Ctrl+Z** and **Ctrl+Y** do the same (in a text box they undo your typing). These steps are the window's own: the project's **Undo** does not undo a saved machine file. After **Save** you can still undo in the window, and then **Save** again to write the older values.

**Closing.** **Close**, or the cross, closes the window. If the machine has changes that are not saved, the window asks first: **Discard changes** or **Keep editing**. It asks the same when you click another machine.

## Built-in posts

| Id | For | Notes |
|---|---|---|
| `fluut/gcode` | Plain RS-274/NGC G-code | The base the others build on. Writes arcs as `G2` and `G3`, supports drilling cycles but not tapping, writes a program in millimetres, ends with `M30` (the `program_end` block). Offers all four tool change styles; parks a pause at the `G30` position. |
| `fluut/linuxcnc` | LinuxCNC | Adds path blending within 0.01 mm (`G64 P0.01`, see [Path control](#path-control)), helixes in all three planes, tapping (`G84` or `G33.1`, see [Drilling cycles and tapping](#drilling-cycles-and-tapping)) and a tool length offset after each tool change (`G43 H1`). All four tool change styles; with a touch off it writes `G43 H1` too, since LinuxCNC keeps a tool's touch off in its tool table. |
| `fluut/linuxcnc-4x` | LinuxCNC with a rotary axis named A, along X | For rotary and indexed Setups. For an axis the controller calls B or C, see [Rotary axes in a post](#rotary-axes-in-a-post). |
| `fluut/pathpilot` | Tormach mills with PathPilot | As LinuxCNC, with `G30` before each tool change, the tolerance of `G64` in inches, and the work offsets `G54.1 P1` to `P500`. |
| `fluut/pathpilot-4x` | The same, with a rotary axis named A, along X | For rotary and indexed Setups. Angles beyond 360 degrees stop the post, since Tormach does not document them. |
| `fluut/planetcnc` | PlanetCNC TNG | Drilling cycles and tapping with that controller's own words, comments that it cannot read as commands. No rotary axis. |
| `fluut/grbl` | Grbl 1.1 | No tool changer (a tool change is a stop with a message), no tool length offset from a tool table (you set Z for each tool), no drilling cycles (they are written out as moves), no controller cutter compensation, lines of at most 80 characters. Tool change styles: one file per tool, or one file with pauses. |
| `fluut/grblhal` | grblHAL | Grbl's post with drilling cycles (`G81`, `G82`, `G83`, `G73`), lines of 256 characters, and a tool change with `M6` where `$341` is set up. See [Grbl, grblHAL and FluidNC](Grbl-grblHAL-and-FluidNC). |
| `fluut/grblhal-4x` | grblHAL with a rotary axis A, along X | As `fluut/grblhal`, for rotary and indexed Setups. |
| `fluut/fluidnc` | FluidNC | Grbl's post with nine work offsets, lines of 255 characters, and a tool change with `M6` where the config file has one. |
| `fluut/fluidnc-4x` | FluidNC with a rotary axis A, along X | As `fluut/fluidnc`, for rotary and indexed Setups. |
| `fluut/mach3` | Mach3 Mill | Arc centres set by the program (`G91.1`), a stop after each `M6`, an option for the unit of a dwell, and the work offsets `G59 P7` to `P254`. |
| `fluut/mach4` | Mach4 Mill | As Mach3, with dwells in seconds with a decimal point, and the work offsets `G54.1 P1` to `P248`. |
| `fluut/uccnc` | UCCNC | Dwells in milliseconds, a stop after each `M6`, and no unit code: the profile must be in the unit of the program. No tapping. |
| `fluut/mach3-4x`, `fluut/mach4-4x`, `fluut/uccnc-4x` | The same, with a rotary axis A, along X | For rotary and indexed Setups. Angles beyond 360 degrees stop the post until you lift the limit. |
| `fluut/reprap` | RepRapFirmware 3 on Duet boards | Stops and tool changes with messages on the screen (`M291`), `T` and your macros for a tool changer, with a stop after each change, and the end `M2`. No coolant codes, no cycles. |
| `fluut/reprap-4x` | The same, with a rotary axis named A, along X | For rotary and indexed Setups. Angles beyond 360 degrees stop the post, since Duet does not document them. |
| `fluut/marlin` | Marlin 2 | One file per tool. A feed on every move, rapids too. Arcs as lines and a spindle you switch by hand, unless you say that the firmware was built with more. |
| `fluut/masso` | Masso G3 | Each mode on a line of its own, since Masso skips a line it cannot read. Dwells in milliseconds, lengths from Masso's tool table with `M6`, a stop after each `M6`, tool numbers 1 to 100, and the work offsets `G54.1 P1` to `P100`. No tapping. |
| `fluut/masso-4x` | The same, with a rotary axis A, along X | For rotary and indexed Setups. The axis's travel limits must hold every angle. |
| `fluut/centroid` | Centroid CNC12 mill (Acorn, AcornSix, Hickory, Oak) | An option for the form of arc centres, comments that show on the screen, a stop after each `M6`, tapping with the pitch, and the work offsets `E1` to `E18`. No end code: `M2` would start the program again. |
| `fluut/centroid-4x` | The same, with a rotary axis A, along X | For rotary and indexed Setups. Angles beyond 360 degrees stop the post, since we could not read what CNC12 does with them. |

A post whose id ends in `-4x` moves X, Y, Z and A. The others move X, Y and Z. A built-in post has an **untested** badge until someone has run its programs on a machine and told us ([Untested posts](#untested-posts)).

[LinuxCNC, PathPilot and PlanetCNC](LinuxCNC-PathPilot-and-PlanetCNC), [Grbl, grblHAL and FluidNC](Grbl-grblHAL-and-FluidNC), [Mach3, Mach4 and UCCNC](Mach3-Mach4-and-UCCNC), [RepRapFirmware and Marlin](RepRapFirmware-and-Marlin) and [Masso and Centroid](Masso-and-Centroid) say what to set up on those controllers and what each post writes.

The Post stage's list offers the built-in posts above and the posts in the `posts/` folder beside the open project (they appear when the project is opened, or at once after **Import post…** and **Use this post**). The command line takes any post id, including your own. See [Post G-code](Post-G-code). Other controllers (Fanuc, Haas and so on) have no built-in post yet: write one that extends `fluut/gcode`, convert the Vectric post processor you already use ([Import posts](Import-Posts)), or ask for one.

## The Posts window

![The Posts window](images/posts-window.png)

Click **Posts** on the Library tab to see every post the project can use. A project must be open. The list has the built-in posts, then those of the user folder, then the project's own. Under each name are its id (with the major version), where it comes from (**Built-in**, **User folder** or **Project**), its version, the machine axes it writes (X Y Z, and the rotary axes of its mixins: A, B or C), and the word **untested** in amber for a post no one has run on a controller ([Untested posts](#untested-posts)). A post that a post of a folder earlier in the order replaces (the same id and version) says "Replaced" under its name. Mixins are not listed, as they are not posts to choose, unless you changed one.

Click a post to see it on the right. Right-click one for the pane's buttons: copy, **Open in text editor**, **Delete post** and the [commands for the built-in definitions](#reset-compare-and-newer-originals).

- **A built-in post** can be changed where it is: **Open in text editor** opens its file, **Rename** changes its name, and the [commands for the built-in definitions](#reset-compare-and-newer-originals) reset or compare it. A copy is the better way for a post of your own. **Make a copy** puts a copy in the project's `posts` folder, **Make a copy in the user folder** puts it in the user folder. A post of the project or the user folder has **Copy to the user folder** or **Copy to the project**; under the list, **Copy a post to the project…** and **Copy a post to the user folder…** do the same from a menu. A copy has the id `user/<name>-copy` and the name "Copy of …", version 1.0, and says it is untested: whoever copied it has not run it.
- **Post name** and **Rename** change the post's display name. The id stays, so machines and projects that use the post still find it.
- **Open in text editor** opens the file in the program your computer uses for text files. FluutCAM has no editor of its own for posts. After you save the file, click **Reload**; the lists of posts, the machines and the checks then use the new text. **Reload** also finds a file you added or removed outside FluutCAM.
- **Delete post** asks first, then deletes the file. It cannot be undone in the window.
- **A post that does not load** is marked "This post cannot be used:" in the list and shows the loader's message in red on the right, with the line of the file where the message names one. A file that is not valid TOML is a row of its own, named after the file, with the line and column of the mistake. Fix the file in the text editor and click **Reload**.

The window works with the keyboard: **Tab** moves between the controls, **Space** or **Enter** presses a button. It has no form of its own, so it has no undo: rename, copy and delete are written at once.

## The user folder: definitions shared by all projects

FluutCAM looks for machines, posts, tools and templates in three places, and a definition found earlier in this order replaces one with the same id and version found later:

1. **The project**: the `machines`, `posts`, `tools` and `templates` folders beside the project file.
2. **The user folder**: the same four folders in FluutCAM's data folder, which every project you open reads.
3. **Built-in**: what FluutCAM ships, with the changes you made to [its files](#the-built-in-definitions-as-files).

A machine you want in every project goes in the user folder once. A project that needs its own version of it keeps a file with the same id in its own `machines` folder, and that one is used for that project only.

The user folder is FluutCAM's data folder, the one that also holds your settings, logs and crash reports:

| System | User folder |
|---|---|
| Windows | `%LOCALAPPDATA%\FluutCAM` |
| macOS | `~/Library/Application Support/FluutCAM` |
| Linux | `~/.local/share/fluutcam` (or `$XDG_DATA_HOME/fluutcam`) |
| Linux, Flatpak | `~/.var/app/io.github.martinlong1978.FluutCAM/data/fluutcam` |

**Open application data** opens the folder that is in use in your file manager, and makes it first if it does not exist yet. It is on the **Library** tab, in the command palette (**Ctrl+K**) and in the **Settings** window beside the folder's path. If no file manager can be started, a message shows the path with a **Copy path** button.

Setting the environment variable `FLUUT_DATA_DIR` uses that folder instead. The folder does not have to exist: FluutCAM makes the `machines` folder when you save a machine there. For posts and tools, make the `posts` and `tools` folders yourself and put the files in them, for example `posts/my-controller.post.toml` and `tools/shop.toml`.

```
<user folder>/machines/my-router.machine.toml
<user folder>/posts/my-controller.post.toml
<user folder>/tools/shop.toml
```

Both the window and the command line read the user folder. The command line takes `--user-dir <folder>` to read another one, or `--user-dir none` to read none ([Command line](Command-Line#--user-dir-folder)). A project shared with someone else does not carry the user folder with it: a project that uses a machine, post or tool library from your user folder does not find it on another computer that lacks it (a missing machine stops the project opening, with the error `project.machine.unknown`). Copy the file into the project's own folder to share it.

In the Machines window, a machine from the user folder is marked **User folder** in the list, and its form says "In the user folder:" with the file's whole path. You edit and save it like a project machine. A machine that a machine of a folder earlier in the order replaces (the same id and version in the project, say) says "Replaced" under its name, and is not used. To put a machine in the user folder, use **Make a copy in the user folder** (for a built-in machine), **Copy to the user folder** (for a project machine) or **New machine in the user folder from…** under the list. **Copy to the project** puts a copy of a user machine into the project's `machines` folder. A copy always gets a new id, `user/<name>-copy`; give it your own name and id in the form. When a project is open, a machine you add to the user folder is in its machine lists at once; a file you write by hand in the user folder is read when you open the project again, or when the Machines window makes or saves a machine.

Posts and tools in the user folder are used by every project. Choosing a post for a project ([Which post is used](Post-G-code#which-post-is-used)) and the tool lists find them. The [Posts window](#the-posts-window) and the [Tools window](Tools#the-tools-window) list them with the project's and the built-in ones, copy between the folders, and change the user folder's files. A tool library you change in the user folder is read again at once in the open project.

## The built-in definitions as files

The posts, mixins, machines and starter tools that FluutCAM ships are also text files in the folder `built-in` of the user folder. So you can read how a post is made, and change one without a copy: every machine and project that names it then uses your change. FluutCAM writes the files the first time it starts. You can change them in the [Machines](#the-machines-window), [Posts](#the-posts-window) and [Tools](Tools#the-tools-window) windows, or in a text editor. For a machine or a post of your own, a copy is the better way: an update can then not touch it.

```
<user folder>/built-in/posts/grbl.post.toml                       fluut/grbl
<user folder>/built-in/posts/mixin/rotary-a.post.toml             fluut/mixin/rotary-a
<user folder>/built-in/machines/generic-3axis-router.machine.toml fluut/generic-3axis-router
<user folder>/built-in/tools/starter.tools.toml                   fluut/starter
<user folder>/built-in/fonts/fluutcam-line.linefont               the single-line font (no toolpath uses it yet)
<user folder>/built-in/originals.toml                             which original each file came from: FluutCAM's own
```

**To change one**, change it in its window, or open the file in a text editor and save it. The open project uses it within a few seconds, when the FluutCAM window has the focus. Toolpaths that were calculated with a tool or machine you changed are out of date, and a program that was made but not written yet is not written with the old post. The major version (`version = "1.…"`), the `id` and the `format` must stay as they are.

**A change of a base counts for all that build on it.** `fluut/gcode` is the base of every built-in post, and a mixin is part of each post that includes it. To change one post for one machine, [a post of your own](#make-your-own) that extends the built-in one is safer.

**A file with an error is not replaced by the original** until you choose **Reset to original**. Messages shows `def.builtin.broken` with the file and the line, and what uses the file is refused: a post is not in the lists and does not post, a project on the machine does not open, and a toolpath with a tool of the library does not calculate. All else works. You would otherwise run a program from another post than the one you see in the file.

**The program says so.** The header of a program that is made with a changed built-in post, mixin or machine has a line for each, in the post's comment style:

```
(Changed built-in post: fluut/grbl)
```

A program without such a line is made with the originals, or with definitions of your own, which `Layers:` names.

**To get an original back**, use [Reset to original](#reset-compare-and-newer-originals). Deleting the file does the same, and `fluut` has only that way.

### Reset, compare and newer originals

A built-in definition that you changed is marked **Changed** in the list of its window, **Newer original** when this FluutCAM has another original than the one you changed, and **Error** when the file cannot be used. A broken tool library and a changed or broken mixin have a row too, so that you can repair them. The buttons below the name, and the menu of the row (right-click it), are:

| Command | What it does |
|---|---|
| **Show differences** | Opens one list of the lines of the original and of your file, with their numbers. Lines marked `-` are in the original only, lines marked `+` in your file only. You can select and copy the text. |
| **Take the new original** | Only with a newer original. Puts the new original in the place of your file, after a question. |
| **Keep mine** | Only with a newer original. Keeps your file and ends the notice until there is a newer original again. |
| **Reset to original** | Puts the original in the place of your file, after a question that says that your changes are lost. It also repairs a file with an error. |
| **Show in folder** | Opens the folder of the file in your file manager. Every definition that is a file has it. |

![The differences of a changed machine](images/built-in-differences.png)

The difference view also has these commands. Messages links to it from a `def.builtin.broken` or `def.builtin.newer` warning. Without a user folder, or when `built-in` cannot be written to, editing is off and the window says why.

**What an update of FluutCAM does.** It replaces the files that you did not change, and never one that you changed. FluutCAM compares what the files say: a file you only opened or saved with other line ends is not changed. When a new version has another original of a file you changed, your file stays in use, Messages says `def.builtin.newer`, and each program made with it has the warning "changed built-in definitions with a newer original, which may correct an error". Look at the new original before you go on: it may correct an error that matters for safety. Messages says so once when a project is open, and **Show differences** beside the warning shows both.

- **Two versions of FluutCAM** can use the same folder. The older one leaves the newer one's files alone and works with its own originals; both use the files you changed.
- **Only the files that FluutCAM ships belong in `built-in`.** Another file there is not used, and `def.builtin.unknown_file` says so. Your own definitions go in the folders `posts`, `machines`, `tools` and `templates` beside `built-in`, with an id of your own: `fluut/` ids are kept for the built-in ones.
- **A folder that cannot be written to** does no harm: FluutCAM uses its originals, and the log has one line about it.
- The command line writes and reads the same files. `--user-dir none` uses the originals ([Command line](Command-Line#--user-dir-folder)).

## Make your own

A definition is a text file in TOML. FluutCAM finds your files in the **project folder**: put them in these folders beside the project file. Files you want in every project go in the [user folder](#the-user-folder-definitions-shared-by-all-projects) instead, in folders of the same names.

```
my-part.fluut
machines/my-router.machine.toml
posts/my-controller.post.toml
tools/shop.toml
templates/...
```

The folders beside the project file load when you open the project. Their definitions are layered on top of the built-in ones, so a definition of yours can extend a built-in one.

### A machine

The Machines window (above) writes machine files for you. You can also write one by hand, or edit a file the window wrote; a file you change by hand is read again when you open the project again. This is the machine file of the `flipside` reference project:

```toml
format  = "fluut.machine/1"
id      = "shop/router-4x"
version = "1.0"
name    = "Router with rotary axis"
post    = "shop/linuxcnc-4x@1"
homed   = false      # true if you home it before each program

[spindle]
rpm = [6000, 24000]

[feed]
max_cut   = 10000
max_rapid = 15000

[[axis.rotary]]
name        = "A"
parallel_to = "X"
continuous  = true
centre      = { y = 610, z = -85 }   # optional: where you measured the axis

[tool_changer]
kind = "manual"
style = "pause"      # one_file_per_tool, pause, m6_touch_off or m6_tool_table
reprobe_z = true     # with pause: set Z zero again after each change
z_probe = "prompt"   # prompt (a stop) or touch_plate (a probing cycle)

[touch_plate]        # needed with z_probe = "touch_plate"; mm and mm/min
position   = [-20, -20]   # X and Y over the plate, work coordinates
thickness  = 12.7
probe_feed = 60
max_depth  = 50

[park]
at_end = false       # retract and park at the end of each program
```

The `id` is what the project names: `machine = "shop/router-4x@1"`, where `@1` is the major version. `travel` gives `x`, `y` and `z` limits as `[min, max]` in millimetres. A rotary axis can have limits instead of `continuous = true` (`limits_deg = [-90, 90]`), a `centre` (its position, as far as you know it, by coordinate; `[x, y, z]` is read too), a `direction` (`right_hand` or `left_hand`), `clamp` and `unclamp` codes, and `max_rpm`, the highest speed of the axis in rev/min. `unwind = true` on an axis with `continuous = true` makes the axis turn back after a toolpath that wound it up. A machine can start from another with `extends = "fluut/generic-3axis-router@1"` and give only what differs. If it gives a travel of its own for an axis, it does not take the position of the rotary axis in that direction from the other machine: that was measured against another travel, so give it again in `[[axis.rotary]]`. `[spindle]` can also list gear `ranges`, and `[post_overrides]` changes words and options of the post for this machine (see Post options below); the window does not show these two, and keeps them when it saves.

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

A project names a post by major version (`@1`), and the program records the exact versions it used in its header, with a line for each built-in definition that you [changed](#the-built-in-definitions-as-files).

**Blocks that moved in version 1.1.** The G-code of the built-in posts is the same, but two lines moved to blocks of their own. A post of yours that patches them by line id must patch the new block:

| Post | Before (1.0) | Now (1.1) |
|---|---|---|
| `fluut/gcode` | `M30`, line `end` of `footer` | line `end` of `program_end` |
| `fluut/linuxcnc` | `G43 H[T]`, line `length` of `tool_change` | line `length` of `tool_length` |

`fluut/grbl` is 1.1 too: it now declares `[tool_length] method = "g43_1"`.

**Version 1.2** adds the tool change declarations (below) to `fluut/gcode`, `fluut/linuxcnc` and `fluut/grbl`; their G-code does not change for a machine without a tool change style.

**Version 1.3** of `fluut/gcode` and `fluut/grbl` adds the `[dialect]` section ([Codes the controller accepts](#codes-the-controller-accepts)). `fluut/gcode` also turns a parenthesis in a tool, toolpath or Setup name into a square bracket, so a name such as `Pocket (rough)` cannot end its comment early. Otherwise their G-code does not change.

**Version 1.4** of `fluut/gcode` and `fluut/grbl` adds the `[work_offsets]` section ([Work offsets](#work-offsets)) and takes `G54` to `G59.3` out of `[dialect]`. Their G-code does not change.

**Version 1.5** of `fluut/gcode` and `fluut/grbl` adds the controller's dwell, spindle, coolant, optional stop and feed declarations, and the options `spindle_start_delay`, `coolant_flood_code` and `coolant_mist_code` ([Dwell, spindle, coolant, stops and feed](#dwell-spindle-coolant-stops-and-feed)). The G-code of `fluut/gcode` and `fluut/linuxcnc` does not change. `fluut/grbl` now leaves mist coolant out (`M7`), and writes an optional stop as `M0`, each with a warning.

**Version 1.6** of `fluut/gcode` and `fluut/grbl`, and **1.3** of `fluut/linuxcnc`, add the program text form: the longest line, the comment forms, the characters and the highest line number ([Program text](#program-text-lines-comments-and-characters)). `fluut/gcode` no longer has `substitute_values`: its comment form writes a parenthesis in a name as a square bracket, now with a warning. The G-code does not change, except that `fluut/grbl` writes the post hash on two comment lines, to keep within 80 characters.

**Version 1.7** of `fluut/gcode` and `fluut/grbl`, and **1.4** of `fluut/linuxcnc`, add the arc forms, helix planes and path control ([Arcs and helixes](#arcs-and-helixes), [Path control](#path-control)). `arcs.max_sweep_deg` is now a table with a limit for each centre form, and the `G64 P0.01` line of `fluut/linuxcnc` is written by the `path_control` block, not the line `blend` of `header`. The G-code does not change, except that `fluut/linuxcnc` and `fluut/grbl` now write a helix in the XZ and YZ planes as a helix.

**Version 1.8** of `fluut/gcode` gives its options the names, units and choice names that the Machines window shows ([Post options](#post-options)). The G-code does not change.

**Version 1.9** of `fluut/gcode`, **1.8** of `fluut/grbl` and **1.5** of `fluut/linuxcnc` give each drilling cycle a block of its own ([Drilling cycles and tapping](#drilling-cycles-and-tapping)). `cycles.enabled`, `cycles.supported` and the block `cycle_start` are gone: the blocks `cycle_drill`, `cycle_spot`, `cycle_peck`, `cycle_chip_break`, `cycle_tap`, `cycle_ream` and `cycle_bore` say which cycles the controller has. `fluut/linuxcnc` taps. A bore now writes its dwell (`G86 … P0.5`), which was left out before, and a drilling cycle with a dwell that its code cannot write is written as moves.

**Version 1.12** of `fluut/gcode` names the work offset in the stop that asks for Z zero.

**Version 1.11** of `fluut/gcode` writes `G43 H` after each tool change with "M6, automatic with a tool table", and after each pause with no Z re-probe, as RS-274/NGC needs. **A program made with an earlier version and one of these settings applies no tool length: post the project again.** It writes no length code with a touch off: your controller or your touch off must set the length.

**Version 1.10** of `fluut/gcode`, **1.9** of `fluut/grbl`, **1.2** of `fluut/linuxcnc-4x` and **1.1** of `fluut/mixin/rotary-a` list the axes in `dialect.axes` ([Rotary axes in a post](#rotary-axes-in-a-post)): `X`, `Y` and `Z` are no longer in `dialect.words`, and a post of yours that gives the whole list there must move them. The unit word in the header comes from the post's unit, `[UNITS]` ([Programs in inches](#programs-in-inches)): `G20` and `G21` are no longer in `dialect.g_codes`. These versions and **1.6** of `fluut/linuxcnc` also say who has run the post ([Untested posts](#untested-posts)). The G-code does not change.

**Version 1.3** of `fluut/linuxcnc-4x`, **1.2** of `fluut/mixin/rotary-a` and **1.1** of `fluut/mixin/rotary-b` and `-c` write rotary cuts in inverse time, `G93` ([The feed of rotary cuts](#the-feed-of-rotary-cuts)). **Post again every rotary program you made with an earlier version, and do not run the old ones**: they can turn the part at the full speed of the axis while the tool cuts.

**Version 1.7** of `fluut/linuxcnc` and **1.4** of `fluut/linuxcnc-4x`: the line of modes in the header also has `G91.1` and `G97`, the program says `M3` after each tap with `G84`, and more codes are accepted in the lines you type ([LinuxCNC, PathPilot and PlanetCNC](LinuxCNC-PathPilot-and-PlanetCNC#linuxcnc)). `G87` and `G88`, which LinuxCNC does not have, are no longer accepted.

### What a post can do, and what happens when it cannot

A post says what its controller can do: arcs and the planes it writes them in, helixes, drilling cycles, cutter compensation, a rotary axis, and a block of lines for each event (a dwell, a manual NC item, an index turn). These declarations are ordinary keys and blocks, so a post that extends another, a mixin and a machine change them like anything else.

When a toolpath needs something the post cannot write, FluutCAM does one of three things, always the same one for each capability:

- **Writes it another way** that does the same job. When that changes what the machine does, you get a warning.
- **Refuses**: nothing is written, and the message names the Setup, the toolpath and what is missing.
- **Leaves it out**, with a warning.

| Capability | Declared by | When the post cannot | Warning |
|---|---|---|---|
| Arcs | `arcs.enabled`, `arcs.planes`, `arcs.min_radius`, `arcs.max_radius` | Written as short lines within the toolpath's tolerance | "arcs written as lines" |
| Arc form | `arcs.centre_mode`, `arcs.max_sweep_deg`, the `arc_form` option | Long arcs are split into shorter ones (the same arc); refused where no split brings an arc with a radius within the toolpath's tolerance | none |
| Helixes | `helix.enabled`, `helix.planes` | Written as short lines | "helixes written as lines" |
| Drilling cycles | the `cycle_drill`, `cycle_spot`, `cycle_peck`, `cycle_chip_break`, `cycle_ream` and `cycle_bore` blocks, `cycles.every_hole`, the `cycle_return` option | Written as moves and dwells (the same motion) | none |
| Tapping | the `cycle_tap` block, `cycles.tap_feed` | Refused. A dwell that the tapping cycle has no word for is left out | "dwells left out" |
| Cutter compensation | the `cutter_comp_left`, `cutter_comp_right` and `cutter_comp_off` blocks | Refused | |
| Rotary moves | `dialect.axes`, `rotary.enabled` | Refused: the message names the axis and the post | |
| Feed of rotary cuts | `feed.rotary_method` | Refused, where the controller would turn the part far too fast ([The feed of rotary cuts](#the-feed-of-rotary-cuts)) | "rotary cuts faster than the toolpath" |
| Highest speed of the rotary axis | the machine's `max_rpm` | A rotary line that would turn the axis faster takes a longer time ([The highest speed of the axis](#the-highest-speed-of-the-axis)) | "rotary cuts slowed to the axis limit" |
| Index turn | the `rotary_index` block | A rapid of the rotary axis (the same motion) | none |
| Clamp of the rotary axis | the `rotary_clamp` and `rotary_unclamp` blocks | The machine's codes, each as a line of its own | none |
| Index turn on a post without the machine's rotary axis | `dialect.axes` | Refused: nothing can turn the part | |
| Splines | nothing: no post writes them | Written as short lines | "splines written as lines" |
| Dwell | the `dwell` block | Left out | "dwells left out" |
| Dwell range | `dwell.min`, `dwell.max` | Written at the limit | "dwells clamped" |
| Manual NC items | the `manual_nc` block | Left out | "manual NC items left out" |
| Optional stop | `optional_stop.method` | Written as a stop (`M0`), or left out, as the post says | "optional stops written as stops", "optional stops left out" |
| Spindle range | `spindle.min_rpm`, `spindle.max_rpm` | Written at the limit | "spindle speeds clamped" |
| Spindle codes | `spindle.controlled`, the `spindle_on`, `spindle_off` and `spindle_prompt` blocks | A stop that asks you to switch the spindle (`spindle_prompt`), or left out | "spindle starts and stops left out" |
| Coolant | `coolant.kinds`, the `coolant_on` block | Left out | "coolant left out" |
| Highest feed | `feed.max` | Written at the limit | "feeds clamped" |
| Longest line | `output.max_line_length` | A longer comment is shortened, or left out; a longer line of codes stops the post | "comments shortened", "comments left out" |
| Comment forms | `comments.styles`, `comments.nesting` | A parenthesis in a name inside a comment is written as a square bracket; a post line with a comment in another form stops the post | "parentheses in comments written as brackets" |
| Characters | `output.characters`, `output.substitute_values` | Names and notes are written with the nearest characters the controller reads; a character with no replacement stops the post | "characters replaced" |
| Line numbers | `line_numbering.maximum` | Numbering starts again after the highest | "line numbers restarted" |
| Program end | the `program_end` block | Refused: every post must say how its program ends | |
| Tool length offset | `tool_length.method`, `tool_length.touch_off_g43`, `tool_length.m6_applies_length`, the `tool_length` block | `G43 H` is written only where the controller has it | |
| Tool change style | `tool_change.styles`, `tool_change.m6_note`, the `tool_change`, `tool_pause` and `tool_probe` blocks | Refused: a machine style the post cannot write | |
| Machine moves | `machine_moves.g53` | The retract before a pause goes to the highest safe Z in work coordinates. The same on a machine that is not [homed](#homed-or-not) | "safe retracts in work coordinates" |
| Park and home | `park.g28`, `park.g30`, `park.method`, `park.position` | Left out: the tool stops for the change, or the program ends, where it is | "parks left out" |
| Probing cycle | `probe.g38_2`, the `tool_probe_cycle` block | The touch plate re-probe is the stop that asks you to set Z zero | "touch plate re-probes written as stops" |
| `%` lines and program number | `program.percent`, the `o_number` option, the `program_start` block | Not written | none |
| Work offsets | `work_offsets.codes`, `work_offsets.numbered` | Refused: a Setup's work offset the post cannot write | |
| Path control | `path_control.codes`, `path_control.tolerance`, the `path_control` block | An exact stop or a blend the controller does not have is left out; so is a blend tolerance it does not read | "path control left out", "blend tolerance left out" |
| Unit | `output.units` | Values are converted to it. Refused: a line that sets the other unit | |
| Codes the controller accepts | `[dialect]`, and the keys above for the codes they cover | Refused: a line with a code, word or form the controller does not accept stops the post | |

**Moves written differently.** Every move that is not written as the toolpath has it gives a warning, whatever the post declares. These arcs and helixes are always written as short lines, with "arcs written as lines" or "helixes written as lines":

- an arc in a tilted plane,
- a rapid arc,
- an arc that fails the radius check (`arcs.radius_tolerance`) after rounding to the post's decimals,
- an arc too short for the post's decimals.

**Links between holes.** A canned cycle moves from one hole to the next in a straight line, at its R plane (`G99`) or at the height it started from (`G98`), as the option [Drilling cycles return to](#drilling-cycles-and-tapping) says. FluutCAM uses that move only where the toolpath makes the same move. Where the toolpath goes between two holes at another height, or goes round something, the post ends the cycle (`G80`), writes the toolpath's moves as they are, and starts the cycle again at the next hole. The tool never goes lower than the toolpath.

**Index turns.** An indexed Setup turned to an angle needs a post that has the machine's rotary axis ([Rotary axes in a post](#rotary-axes-in-a-post)). With any other post, such as `fluut/linuxcnc`, posting stops with an error that names the Setup, for example `Setup "Bottom": cannot post: the Setup is turned to A180, and the post fluut/linuxcnc has no A axis (its axes: X, Y, Z); choose a post with a rotary A axis`. Nothing is written. Choose a rotary post, such as `fluut/linuxcnc-4x`. An indexed Setup at 0 degrees needs no turn, so it posts with any post. With one file per tool, or a program split for size, each later file of an indexed Setup rises and turns the part to the Setup's angle again, so it can be run on its own.

**Warnings after posting.** The warnings are grouped by kind, for example "arcs written as lines: 85 moves in 3 toolpaths". In the window, a **Post warnings** window opens after posting, and the status bar says how many warnings there are; click a row to see each Setup and toolpath and the reason. The command line prints the same row, then one indented line for each toolpath ([Post G-code](Post-G-code)). Problems in the post file itself, such as a misspelt key, come first, as "post definition: 1 warning".

![Post warnings after posting](images/post-warnings.png)

### Codes the controller accepts

Every post says which codes its controller accepts, and FluutCAM reads each line it writes against that before the file is written. A line with anything else stops the post, and nothing is written. Some controllers skip a line they cannot read without a word (Masso does), so the machine would run the rest of the program without it; a warning would not be enough.

The `[dialect]` section lists what no other key covers:

```toml
[dialect]
g_codes       = ["G0", "G1", "G4", "G17", "G90", "G94"]
m_codes       = ["M0", "M3", "M5", "M8", "M9", "M30"]
axes          = ["X", "Y", "Z"]
words         = ["I", "J", "F", "S", "T", "P", "N"]
integer_words = ["N", "T"]
```

- `g_codes` and `m_codes`: the G and M codes. `G00` and `G0` are the same code.
- `axes`: the axes the controller moves: `X`, `Y` and `Z`, and the rotary axes the post writes, of `A`, `B` and `C` ([Rotary axes in a post](#rotary-axes-in-a-post)).
- `words`: the other letters, such as `F`, `S` and `P`.
- `integer_words`: letters that take only a whole number, such as `T1` (`T1.5` stops the post).
- `max_digits`: the most digits a number may have, where the controller has a limit (0, the default, is no limit).
- `max_angle`: the largest angle in an `A`, `B` or `C` word, either way from zero, in degrees, where it is not known what the controller does with a larger one (0, the default, is no limit).
- `tool_numbers`: the first and the last number of the tools in the spindle, such as `[1, 100]`, where the controller gives other numbers another meaning (Masso). A `T` outside them stops the post. Not set: no limit.
- `percent`: a line of `%` alone, for a post that writes it in its own blocks.
- `one_code_per_line`: `true` where the controller reads one G or M code in each line and takes the rest as its parameters (Marlin). A second code stops the post; `G53` before a move is allowed.
- `quoted_strings`: `true` where the value of a word can be text in double quotes, such as `M291 P"Change the tool"` (RepRapFirmware). A quote in a name is doubled there, as the controller reads it.
- `message_codes`: the M codes with a message after them in the line, such as `M0` on Marlin (`M0 Change the tool`). Each must be in `m_codes` too. A message that holds a capital letter of the controller with a number after it stops the post, since it could be read as a word: `M0 Mount HSS6` holds `S6`.

The codes that another key covers are not listed there: that key says whether the controller has them. A post accepts `G2` and `G3` with arcs or helixes on; each cycle code (`G73`, `G74`, `G81` to `G86`, `G84.2`, `G84.3` and `G33.1`) where a `cycle_` block writes it; `G98` and `G99` where the post has a cycle and the option `cycle_return` offers it; `G95` with `cycles.tap_feed = "per_revolution"`; `G41` and `G42` with the cutter compensation blocks; `G43` with `tool_length.method = "g43_h"` and `G43.1` with `"g43_1"`; `G53` with `machine_moves.g53`; `G28` and `G30` with `park`; `G38.2` with `probe.g38_2`; `G61`, `G61.1` and `G64` with `path_control.codes`; `G93` with `feed.rotary_method = "inverse_time"`; `M6` with an M6 tool change style, where the `tool_change` block writes it; `G54` to `G59.3` and `G54.1` with `work_offsets`; `G21` or `G20`, the one of `output.units` ([Programs in inches](#programs-in-inches)); `O` with the `o_number` option; and `%` with `program.percent`.

Comments in the forms the post lists in `comments.styles` are skipped ([Program text](#program-text-lines-comments-and-characters)). Each other piece of a line must be a word: a letter and a number, with blanks allowed between them (`H 1`). FluutCAM refuses:

- a G or M code the controller does not accept, such as `G90.1` on Grbl, or `G81` on a post without drilling cycles;
- a word the controller has no letter for, such as `A90` on a post without an A axis;
- a decimal where the controller needs a whole number (`T1.5`), a number with more digits than `max_digits`, an angle beyond `max_angle`, and a `T` outside `tool_numbers`;
- anything that is not a word: a stray bracket, a letter with no number (`G28 X Y` is the exception, where `park.g28 = "homing"`), a comment left open;
- a comment in a form the post does not list, such as `;note` on `fluut/gcode`, and a parenthesis inside a comment in parentheses where the controller does not nest them;
- a character the controller does not read (`output.characters`), and a line longer than `output.max_line_length` once its comments are shortened.

Nothing is written. FluutCAM reads the whole program and reports every line it refuses, one error per reason, with the lines below it: the Setup, the toolpath (or "The program" for the header and the end), the line number and the line. Ten lines are listed for each reason at most, then how many more there are:

```
error post.dialect: cannot post: the controller does not accept G90.1: it is not in the post's dialect.g_codes (1 line)
  The program: line 8: G21 G90 G90.1
```

In the window the status bar gives the first reason and a **Cannot post** window lists them all ([Post G-code](Post-G-code)). Where the post also cannot write something else, such as the machine's tool change style, that message comes alone: the program stops there, so its later lines are not read.

Text you type is checked too: the text of a manual NC item. A Setup's work offset is checked against the post's offsets first ([Work offsets](#work-offsets)). If your controller accepts a code the post does not list, add it in a post of your own that extends the post. A child post adds to its parent's lists, and takes out what its controller lacks, without copying them:

```toml
[dialect]
add_g_codes    = ["G90.1"]        # added to the parent's g_codes
remove_m_codes = ["M7"]           # taken out of the parent's m_codes
```

There are `add_` and `remove_` keys for each list: `g_codes`, `m_codes`, `axes`, `words` and `integer_words`. A code you remove must be in the parent's list, and a code cannot be both added and removed. A machine can do the same in its post overrides, such as `"dialect.add_g_codes" = ["G90.1"]`. A child that gives a whole list, such as `g_codes = [...]`, replaces the parent's list.

`fluut/gcode` lists the RS-274/NGC core, and `fluut/linuxcnc` adds more of LinuxCNC's own and takes out `G87` and `G88`. `fluut/grbl` changes those lists to Grbl 1.1's parser: it removes `G87`, `M7` and the `H`, `D`, `Q` and `O` words, among others, and adds `G28.1`, `G30.1`, `G38.3` to `G38.5` and `G91.1`. Grbl accepts `M7` only when it is built with mist coolant, which is off by default ([Dwell, spindle, coolant, stops and feed](#dwell-spindle-coolant-stops-and-feed)).

An imported post accepts the codes and letters its own lines write ([Import posts](Import-Posts#check-your-post)).

### Programs in inches

The built-in posts write millimetres (`G21`), whatever unit the project shows. For a program in inches, make a post with the mixin `fluut/mixin/inch` over the post for your controller:

```toml
format  = "fluut.post/1"
id      = "shop/grbl-inch"
version = "1.0"
name    = "Grbl, inches"
extends = "fluut/grbl@1"
mixins  = ["fluut/mixin/inch"]
```

Every position, feed and distance is converted, the header writes `G20`, positions have four decimals and feeds two. Values that are not lengths stay as they are: seconds, degrees and the options of a post whose unit is not `mm` or `mm/min`. The mixin sets `output.units = "inch"`; setting that key alone also converts the program, but leaves positions at three decimals (0.001 in is 0.025 mm).

In the lines of a post, `[UNITS]` is the unit word: `G21`, or `G20` with `output.units = "inch"`. Write it in your header and not the code itself. A line with the other code stops the post, because every move would be 25.4 times too large or too small; so does such a line in a manual NC item. An inch post with no unit word in any of its lines gives a warning.

### Untested posts

A post whose programs nothing and no one has run has the badge **untested** in every list of posts: the list on the **Post** stage, the menus and the command search, and **Default post** in the Machines window. Point at the badge for what it means. `fluut post` prints a note after such a program.

One built-in post has cut parts on a machine: `fluut/linuxcnc-4x`, on a router with LinuxCNC 2.8. The maintainer cut rotary, 3-axis and sheet parts with it. Indexed Setups and a clamp on the rotary axis are not confirmed. Every other built-in post is untested on a machine today, also `fluut/linuxcnc`, on which that one is built. The tests check each post's output against the codes its controller documents. For these posts they also run the programs through an interpreter and compare the path it reports with the toolpath:

| Posts | Interpreter |
|---|---|
| `fluut/gcode`, `fluut/linuxcnc`, `fluut/linuxcnc-4x` | LinuxCNC's `rs274` |
| `fluut/pathpilot`, `fluut/pathpilot-4x` | LinuxCNC's `rs274`, which is not PathPilot itself |
| `fluut/grbl` | Grbl 1.1h's g-code parser |
| `fluut/grblhal`, `fluut/grblhal-4x` | grblHAL's parser, in its simulator |

For them the note says which interpreter has passed the programs. An interpreter is not a machine: it does not know your controller's settings, its version or your wiring. The other posts have no free interpreter. Check the program in your controller's simulator, run it above the work first, and please [report how it ran](https://github.com/martinlong1978/fluutcam/issues), good or bad. The badge goes once a run is confirmed.

A post of your own says who ran it in its own file. A post that extends it starts untested, because it writes other programs:

```toml
[tested]
by   = "tester"             # "interpreter", "tester" or "none" (the default)
with = "LinuxCNC 2.9"       # what ran the programs
```

`interpreter` is for a post whose output a controller's own interpreter reads in FluutCAM's tests; such a post keeps the badge, since that is not a run on a machine. A statement without `with` counts as none.

### Rotary axes in a post

`dialect.axes` lists the axes of the controller. `fluut/gcode`, `fluut/linuxcnc` and `fluut/grbl` have three (Grbl 1.1 moves no more), and the posts whose name ends in `-4x` have `A` too. A mixin adds a rotary axis to a post of your own:

| Mixin | Adds |
|---|---|
| `fluut/mixin/rotary-a` | The axis `A`: its word in every move, rotary moves, and the index turn `G0 A…` |
| `fluut/mixin/rotary-b` | The same, with the letter `B` |
| `fluut/mixin/rotary-c` | The same, with the letter `C` |

```toml
format  = "fluut.post/1"
id      = "shop/linuxcnc-b"
version = "1.0"
name    = "LinuxCNC with a B axis"
extends = "fluut/linuxcnc@1"
mixins  = ["fluut/mixin/rotary-b"]
```

The letter is the name of the axis, not its direction. FluutCAM turns a part about a rotary axis parallel to X, whatever the controller calls it: set **Axis letter** of that axis in the Machines window to the controller's letter, and use a post with the same one. An axis parallel to Y, or an upright one (parallel to Z, as a rotary table), cannot cut rotary or indexed Setups yet.

A rotary Setup, and an indexed one turned to an angle, stop the post when it does not have the machine's axis. The message names the Setup, the axis and the post, and the Setup shows a warning before you post:

```
Setup "Bottom": cannot post: the Setup is turned to B180, and the post fluut/linuxcnc-4x has no B axis (its axes: X, Y, Z, A); choose a post with a rotary B axis
```

A post that lists a rotary axis must write it: its `rapid` and `rotary` blocks need the word (`[B]`), and its `rotary_index` block, if it has one, the angle (`[INDEX_B]`). Otherwise the post is refused, because the axis would stand still where the toolpath turns it. A post that only indexes needs the `rotary_index` block alone. Two of the mixins do not work together, since the second replaces the lines of the first; a post for both axes writes the lines itself, with both words: the letter the machine does not have is left out.

### The feed of rotary cuts

The feed of a toolpath is the speed of the tool over the part. On a cut that turns the part, `feed.rotary_method` says how the program tells the controller:

| `feed.rotary_method` | The program | Use it |
|---|---|---|
| `"inverse_time"` (the default) | `G93`, and an `F` on every rotary cut that says how long the line takes: `F2` is half a minute. `G94` comes back before any other move | For every controller with `G93`. All the built-in rotary posts use it |
| `"degrees"` | `F` in degrees per minute | Only for a controller without `G93`. A cut that turns the part and moves X, Y or Z at the same time is refused |
| `"linear_only"` | `F` as the toolpath has it | Set by **Import post…** for wrapped posts. Change it to `"inverse_time"` if your controller has `G93` |

The reason is how a controller reads `F` in `G94`. Where the rotary axis moves alone, `F` is degrees per minute. Where X, Y or Z moves too, `F` is the speed along X, Y and Z only, and the rotary axis must arrive at the same time. A cut that moves 0.004 mm and turns 3 degrees would be over at once, with the axis at its full speed.

With `"degrees"`, posting stops on such a cut:

```
Setup "Turn", toolpath "Small diameter": cannot post: a cut turns the rotary axis and moves X, Y or Z at once, and the post writes its feed in degrees per minute (feed.rotary_method = "degrees"): the controller would read that as units per minute along X, Y and Z, and turn the axis far too fast; set feed.rotary_method = "inverse_time" in the post
```

With `"linear_only"`, posting stops when a cut would run more than 2 times faster than the toolpath means, and warns ("rotary cuts faster than the toolpath") when it would run more than 1 % faster. The message gives the speed the axis would turn at and the speed that is meant. To correct an imported post, change the line in its `[feed]` section:

```toml
[feed]
rotary_method = "inverse_time"
```

`G93` and `G94` need no entry in `[dialect]` then. Each line of the post's `rotary` block must write `[F]`.

In inverse time, `F` has more decimals than other feeds where a slow cut needs them, so that the speed is right within 1 %.

### The highest speed of the axis

Near the rotary axis the feed over the part turns the part very fast: at a radius of 1 mm, 1000 mm/min is 159 rev/min. A controller keeps the axis to its highest speed, so the cut runs slower than the toolpath says, and an axis that is set up too fast can throw the part. Give the machine's rotary axis its **Highest speed** in the [Machines window](#the-machines-window), or `max_rpm` in its file, in revolutions per minute (`max_rpm = 20` is 7200 degrees per minute).

- **Posting.** No rotary line is written to turn the axis faster than that. A line that would takes the time the axis needs, so its `F` in inverse time is lower. A line that needs no limit is written exactly as it was. Each Setup and toolpath that had a line limited gets one warning, "rotary cuts slowed to the axis limit", with the speed and the number of lines. The program takes longer than the toolpath's feed alone says. The speed is held 0.2 % under the limit, so that rounding of the numbers in the program does not take a line over it.
- **With a post that writes degrees per minute** (`feed.rotary_method = "degrees"`), the same rule holds. With `"linear_only"` the feed itself is lowered on the lines that need it.
- **The time estimate** (the timeline, the Setup bars and `fluut calc`) uses the same limit for rotary cuts, so it agrees with the program. Rapid turns are not limited.
- **No speed given.** Nothing is limited: the controller keeps to the axis's own limit, and the cut then runs slower than FluutCAM says. The built-in "Generic router with rotary axis" has 20 rev/min; set your own axis's speed in a copy of it.

### After a spiral: the short way, or back

A rotary toolpath can turn the axis many times: a spiral of 87 turns ends at `A31320`. The next toolpath, or the index turn of the next Setup, then starts with a rapid of the axis, for example to 270 degrees on the part. What the program writes depends on the axis:

- **An axis that turns without limit** (the default for the built-in "Generic router with rotary axis") goes the short way. The program writes the angle that is the same on the part and nearest to where the axis stands: `A31230` or `A31590`, never `A270` (86 turns back at rapid speed, with no tool in the stock). The moves after it keep that turn: a toolpath of one turn from 270 degrees goes from `A31230` to `A31590`. A file of a split program writes the angle of its first position the same way, so a later file starts from where the axis stands. The controller's axis must take an angle beyond 360 degrees as it is written (an unwrapped rotary axis); see the notes on each built-in post in [Post G-code](Post-G-code#rotary-angles-beyond-360-degrees).
- **An axis with limits**, or with **Unwind after a toolpath** on, turns back to the angle the next toolpath is written at (`A270`), as before. Use it where a cable or a hose must not stay wound up. The turn takes time with no tool in the stock, and the **time estimate** and the **timeline** count it: at the axis's **Highest speed** (20 rev/min when none is given), as the time between two toolpaths. A turn of 86 turns at 20 rev/min takes about four minutes.

The default for the built-in rotary router is to turn without limit and take the short way: it has a stepper rotary table with no cable, and the short way saves the time. Turn **Unwind after a toolpath** on in a copy of it for a machine that needs the turns undone.

**Programs made before this.** Until version 1.3 of `fluut/linuxcnc-4x`, rotary programs had `F` in degrees per minute on every rotary cut. Delete those programs and post the projects again. You can tell an old program by its lines: it has rotary cuts (`G1` with an `A`) and no `G93`.

### Work offsets

A post lists the work offsets its controller has. A Setup's work offset must be one of them: posting with any other stops, nothing is written, and the message names the Setup and the offsets the post has:

```
error post.emit: Setup "Top": cannot post: the work offset "G59.1" is not one this post can write (it offers: G54, G55, G56, G57, G58, G59); choose one of them for the Setup
```

```toml
[work_offsets]
codes    = ["G54", "G55", "G56", "G57", "G58", "G59", "G59.1", "G59.2", "G59.3"]
numbered = [{ prefix = "G54.1 P", first = 1, last = 500 }]
```

- `codes`: offsets written as they stand.
- `numbered`: offsets written as a prefix and a whole number from `first` to `last`, such as `G54.1 P1` to `G54.1 P500`. The prefix ends with the letter of the number, which `dialect.words` must list. Controllers write these in different ways: `G54.1 P` (Mach4, Masso, PathPilot), `G59 P` (Mach3), or `E` alone (Centroid's `E1` to `E18`).
- The program writes the offset in the post's form: `g55` in a Setup is written `G55`, and `G54.1P7` is written `G54.1 P7`.
- A post with more than one offset must write `[WORK_OFFSET]` in a block; `fluut/gcode` writes it in `setup_start`.
- A child post that gives `codes` replaces the parent's list, and one that gives only `numbered` keeps the parent's codes.

`fluut/gcode` and `fluut/linuxcnc` have RS-274/NGC's nine, `G54` to `G59.3`. `fluut/grbl` has six, `G54` to `G59`. `fluut/pathpilot` and `fluut/planetcnc` have the nine and `G54.1 P1` to `P500`. `fluut/reprap` has the nine. The others have `G54` to `G59` and what their pages list. `fluut/marlin` has `G54` only, unless the firmware has more ([Marlin](RepRapFirmware-and-Marlin#marlin)). A post that declares none, such as an imported one, has `G54` only, the controller's default: it writes no offset of its own.

In the window, a Setup's **Work offset** list holds the offsets of the post chosen in the Post stage. When the Setup's offset is not one of them, the inspector says so ([Setups, stock and zero](Setups-Stock-and-Zero#machine-and-material)).

### Leave a block out, or make it write nothing

A post that extends another can change a block in two ways that look alike but are not:

```toml
[blocks.dwell]
mode = "remove"   # unset: FluutCAM acts as if the post had no dwell block

[blocks.dwell]
mode = "noop"     # set, and writes nothing: the controller needs nothing here
```

With `remove`, FluutCAM falls back as the table above says: dwells are left out with a warning, a missing `plunge` block uses `feed`, and a block that every post must have (such as `rapid`) is an error. With `noop`, the post says on purpose that nothing is written, so there is no fallback and no warning. A block that moves the machine or changes the cut cannot be a no-op, because the machine would then cut something else without a word: every motion block (`rapid`, `feed`, `plunge`, `retract`, the arc, helix and rotary blocks and their `first_` blocks), the `cycle_` blocks of each kind, `cycle_point`, the three cutter compensation blocks, `rotary_index` and `manual_nc`. A post that tries it is refused when you post.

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

Each file then starts with `%`, `O1234` (when the option is more than 0), the `program_start` lines and the FluutCAM comments, and ends with the footer, the end code and `%`. The `%` and `O` lines never get a line number. A post with `[words.O]` formats the number with it, for example `pad_width = 4` writes `O0012`. When a post splits a long program into several files, each file is a whole program with its own frame, and each next file gets the next program number. Each file also stands on its own: its first cut writes the feed, and its first moves write their motion code, plane and axis words again, even where the file before ended at the same feed. A file that ends for size first rises to the clearance height of the toolpath, so the spindle stops with the tool clear of the stock; the next file moves to the start of its first pass over the stock and then down to it, before it cuts. The built-in posts write no `%` and no program number: LinuxCNC and grbl read an `O` word as the start of a subroutine.

### Arcs and helixes

A post says in which planes its controller cuts arcs and helixes, how an arc's centre is written, and how far one line may turn. `fluut/gcode` declares:

```toml
[arcs]
enabled       = true
planes        = ["XY", "XZ", "YZ"]
centre_mode   = "ijk_incremental"      # ijk_incremental, ijk_absolute or r
max_sweep_deg = { ijk_incremental = 360, ijk_absolute = 0, r = 180 }

[helix]
enabled = true
planes  = ["XY"]
```

- **Centre form.** `ijk_incremental` writes the centre as I, J and K from the arc's start. `ijk_absolute` writes the centre's own coordinates in I, J and K. `r` writes the radius. The arc and helix blocks list the words of each form (`[I] [J] [K] [R]`), and only those of the form in use are written.
- **Largest sweep.** `max_sweep_deg` gives the largest arc of one line, in degrees, for each form. A longer arc is split into equal parts. `0` says that the controller does not read that form, and choosing it then stops the post. Masso, for example, reads a radius only up to 90 degrees: `max_sweep_deg = { r = 90 }`. The most for `r` is 180.
- **Accuracy of a radius.** The controller works out the centre from the radius and the arc's ends, all rounded. Near a half turn, a rounding of 0.0005 mm can move the middle of the arc by several hundredths of a millimetre. FluutCAM works it out as the controller does, and splits the arc further until each part is within the toolpath's tolerance. If that does not help down to parts of 5 degrees, because the post writes the radius with too few decimals, posting stops with a message that names the Setup and the toolpath.
- **A setting of the controller.** On Mach3 and Centroid, whether I and J are absolute is set on the controller. A post for such a controller offers the option `arc_form`, a choice among the forms it gives a sweep limit, and the option decides instead of `centre_mode`:

```toml
[arcs]
max_sweep_deg = { ijk_absolute = 360 }

[options.arc_form]
type    = "choice"
choices = ["ijk_incremental", "ijk_absolute"]
default = "ijk_incremental"
help    = "How the controller reads I and J. Set it as on the controller: with the wrong one, every arc is cut in the wrong place."
```

- **Helix planes.** A helix in a plane that `helix.planes` does not list is written as short lines, with the warning "helixes written as lines". All built-in posts but `fluut/gcode`, `fluut/marlin` and `fluut/masso` list all three planes. `fluut/marlin` writes no arcs and helixes unless you turn them on ([Marlin](RepRapFirmware-and-Marlin#marlin)).

A post whose arc or helix blocks leave out a centre word they need, such as `[K]` for the XZ plane, is refused when you post.

### Path control

Path control is how the machine goes through the corner between two moves. Two options of the built-in posts choose it:

| Option | Values | Default |
|---|---|---|
| `path_control` | `none`: nothing is written, and the controller does what it is set to do. `exact_stop`: the machine stops at the end of each move, for sharp corners, but slower. `blend`: it rounds corners to keep its speed. | `none`; `blend` on `fluut/linuxcnc` and `fluut/pathpilot` |
| `blend_tolerance` | With `blend`, how far the tool may leave the toolpath in a corner, in millimetres. `0` gives the controller no limit. | `0`; `0.01` on `fluut/linuxcnc` and `fluut/pathpilot` |

Set them for your machine in the Machines window, under **Post options** (**Path control**, and **Path control: blend tolerance**), or in the file, in its post overrides:

```toml
[post_overrides]
"options.path_control.value"    = "blend"
"options.blend_tolerance.value" = 0.05
```

The program then has `G64 P0.05` after the header of each file. An exact stop is `G61.1`, or `G61` on a controller without `G61.1`.

A post says what its controller has:

```toml
[path_control]
codes     = ["G61", "G61.1", "G64"]
tolerance = "program"     # program, inch or none
```

- `codes`: the codes the controller has. What you ask for and the controller does not have is left out, with the warning "path control left out".
- `tolerance`: how the controller reads the `P` of `G64`: in the program's unit (`program`, LinuxCNC), in inches whatever the program's unit (`inch`, PathPilot), or not at all (`none`, such as Mach3 and Centroid). The option stays in millimetres, and FluutCAM converts it. With `none`, `G64` is written without a tolerance, with the warning "blend tolerance left out".

`fluut/grbl` has no path control: Grbl rejects `G61.1` and `G64`, and reads `G61` but does nothing with it. Its junction deviation setting (`$11`) decides how it goes through corners.

### Drilling cycles and tapping

A post has one block for each drilling cycle, in its controller's own words. A block with lines says that the controller has that cycle. This is part of `fluut/gcode`:

```toml
[blocks.cycle_drill]
lines = ["[CYCLE_RETURN] G81 [X] [Y] Z[CYCLE_Z] R[CYCLE_R] [F]"]

[blocks.cycle_peck]
lines = ["[CYCLE_RETURN] G83 [X] [Y] Z[CYCLE_Z] R[CYCLE_R] Q[CYCLE_Q] [F]"]

[blocks.cycle_point]   # each further hole
lines = ["[X] [Y]"]

[blocks.cycle_end]
lines = ["G80"]
```

The blocks are `cycle_drill`, `cycle_spot` (the toolpath's `spot` and `dwell`), `cycle_peck`, `cycle_chip_break`, `cycle_tap`, `cycle_ream` and `cycle_bore`. For a controller without one of them, set `mode = "remove"`: FluutCAM then writes that cycle as moves. Tapping is never written as moves, since the spindle must reverse at the bottom of the hole: without a `cycle_tap` block, posting stops.

| In the line | Is |
|---|---|
| `[CYCLE_RETURN]` | `G99` or `G98`, by the option `cycle_return` |
| `[CYCLE_X]`, `[CYCLE_Y]` | The hole. They are always written, where `[X]` and `[Y]` leave out what does not change |
| `[CYCLE_Z]`, `[CYCLE_R]` | The bottom of the hole, and the R plane |
| `[CYCLE_Q]` | The depth of a peck. For a tap, a whole number above its depth from the R plane, so that it goes down in one pass |
| `[CYCLE_P]`, `[CYCLE_P_MS]` | The dwell at the bottom in seconds and in milliseconds, 0 for none |
| `[CYCLE_GAP]` | How far the drill backs off to break the chip, and how far above the last depth it starts the next peck |
| `[CYCLE_PITCH]` | The thread's pitch, in the program's unit |
| `[F]`, `[CYCLE_F]` | The feed. For a tap, the feed that fits its thread |

A line that sends the tool down must have the words that its hole depends on (the bottom, the R plane, the return, the peck, and for a tap the feed or the pitch), or the post is refused when you post. `G98`, `G99`, `G93`, `G94` and `G95` may not be in the line as text: FluutCAM writes them. Conditions can test `cycle.kind` and `cycle.dwell` (seconds). A cycle whose line has no word for the dwell that the toolpath asks for is written as moves with the dwell.

**The height between holes.** The toolpath decides it ([Drill](Toolpath-drill), **Retract mode**), not the post. The option **Drilling cycles return to** (`cycle_return`) chooses the code that the cycles use: **The R plane (G99)**, the default, or **The height before the cycle (G98)**. The tool goes between the holes at the same heights with both, and with a post that writes moves. `G98` gives a shorter program for **Retract mode** `retract`, and `G99` for `feed`. A post for a controller that has only one of them gives the option that one choice. A post without cycle blocks, as `fluut/grbl`, does not have the option, even when the post it extends does: the Machines window does not list it, and posting ignores a value set for it, with a warning.

**Tapping.** The feed of a tap must fit the spindle speed and the thread's pitch. FluutCAM works it out from the speed that the program writes, after the post's spindle range and rounding, and gives `F` as many decimals as the thread needs. A post says how its controller taps:

- **The feed per minute** (`cycles.tap_feed = "per_minute"`, the default): `F` is speed times pitch. For a floating tap holder, and for controllers that work the pitch out from `F` and `S`.
- **The feed per revolution** (`"per_revolution"`): `F` is the pitch. FluutCAM writes `G95` before the tap and `G94` after it.
- **A pitch word**: the line has `[CYCLE_PITCH]`, such as UCCNC's `K[CYCLE_PITCH]`, and needs no `F`.

For a code that does not stay in effect from hole to hole, list the kind in `every_hole`: the block is then written at each hole, with the tool at the R plane over it.

```toml
[cycles]
every_hole = ["tap"]        # none in fluut/gcode
tap_feed   = "per_minute"   # or per_revolution
```

Posting stops, with the Setup and the toolpath, where the post has no tapping cycle, the tap has no pitch or no spindle speed, the program does not switch the spindle (`spindle.controlled = false`), or the feed would be above `feed.max`: a lower feed would break the tap.

`fluut/linuxcnc` and `fluut/linuxcnc-4x` tap, with the option **Tapping** (`tapping`): **Floating holder (G84)**, the default, or **Rigid (G33.1)**, which needs a spindle encoder set up in LinuxCNC. `G33.1` has no word for a dwell. `fluut/pathpilot` has the same option, and `fluut/planetcnc` taps with a `G84` of its own ([LinuxCNC, PathPilot and PlanetCNC](LinuxCNC-PathPilot-and-PlanetCNC)). `fluut/mach3` and `fluut/mach4` tap with `G84` and a floating holder. `fluut/gcode` has no tapping cycle, since controllers do not agree on it, and Grbl, RepRapFirmware and Marlin have no cycles at all.

### Dwell, spindle, coolant, stops and feed

A post says what its controller does with dwells, the spindle, coolant and optional stops, and how fast it can feed. `fluut/gcode` declares:

```toml
[dwell]
min = 0                # seconds; 0 is no limit
max = 0

[spindle]
controlled = true      # the program switches the spindle
min_rpm    = 0         # rev/min; 0 is no limit
max_rpm    = 0
restart_after_stop = false   # M0 and M1 leave the spindle on

[coolant]
kinds = ["flood", "mist"]

[optional_stop]
method = "native"      # native, stop or drop

[feed]
max = 0                # mm/min; 0 is no limit
```

- **Dwell.** A dwell is in seconds inside FluutCAM. A block writes `[DWELL]` in seconds or `[DWELL_MS]` in milliseconds, whichever its controller reads (`G4 P[DWELL_MS]` for UCCNC or Masso); a drilling cycle's dwell is `[CYCLE_P]` and `[CYCLE_P_MS]`. A dwell outside `min` and `max` is written at the limit, with the warning "dwells clamped" (Centroid takes 0.01 to 327.67 seconds).
- **Spindle speed.** A speed outside `min_rpm` and `max_rpm` is written at the limit, with the warning "spindle speeds clamped". The machine's own spindle range is checked when the toolpath is calculated.
- **Spindle start delay.** The option `spindle_start_delay` (seconds, 0 by default) writes a dwell after each spindle start or change of speed, with the post's `dwell` block. Set it for your machine in the Machines window, under **Post options**, or in its post overrides: `"options.spindle_start_delay.value" = 3`.
- **The spindle after a stop.** With `restart_after_stop = true`, the program starts the spindle again after a manual NC stop or optional stop, with the start delay, before the next move: for a controller whose `M0` stops the spindle too (Mach4), or whose manual does not say (Mach3, UCCNC, RepRapFirmware, Marlin, Masso, Centroid). Without it, the next cut would start with the spindle at rest. After a stop at the end of a toolpath, where the program switches the spindle off next, it is not started again.
- **A spindle you switch by hand.** With `controlled = false` the program does not switch the spindle: the `spindle_on` and `spindle_off` blocks are not used. The `spindle_prompt` block asks you instead, for example `{ when = "state.spindle_on", line = "M0 (Start the spindle: [S])" }` and `{ when = "!state.spindle_on", line = "M0 (Stop the spindle)" }`. Without it, each start and stop is left out, with the warning "spindle starts and stops left out". A post without a `spindle_on` or `spindle_off` block gets the same warning. `spindle_prompt` cannot be a no-op, and it is an error with `controlled = true`.
- **Coolant.** `kinds` lists the coolant the controller switches. A toolpath's coolant of another kind is left out, with the warning "coolant left out", and so is coolant on a post without a `coolant_on` block. The code of each kind is an option, since controllers do not agree on it: `coolant_flood_code` (`M8`) and `coolant_mist_code` (`M7`).
- **Optional stop.** `native`: the `manual_nc` block writes `M1`, which stops only when the controller's optional stop switch is on. Where the controller's `M1` always stops, is ignored or does something else, `stop` writes the optional stop as a stop (`M0`), with the warning "optional stops written as stops", and `drop` leaves it out, with the warning "optional stops left out".
- **Feed.** A feed above `feed.max` is written at it, with the warning "feeds clamped", one for each move. Rotary cuts are not checked.

`fluut/linuxcnc` keeps all of this. `fluut/grbl` has flood coolant only, since mist (`M7`) is a build option of Grbl 1.1 that is off by default; a machine whose Grbl has it sets `"coolant.kinds" = ["flood", "mist"]` and `"dialect.add_m_codes" = ["M7"]` in its post overrides. Grbl accepts `M1` and ignores it, so an optional stop would never stop: `fluut/grbl` writes it as `M0`. `fluut/reprap` and `fluut/marlin` have no coolant and write an optional stop as a stop ([RepRapFirmware and Marlin](RepRapFirmware-and-Marlin)).

### Program text: lines, comments and characters

A post says how long a line its controller reads, which comment forms it takes, which characters it reads and its highest line number. `fluut/gcode` declares:

```toml
[output]
max_line_length = 256        # characters a line, without the line end; 0 is no limit
characters      = "ascii"    # ascii or unicode

[comments]
styles  = ["parentheses"]    # the forms the controller reads; FluutCAM writes its own in the first
nesting = false              # parentheses inside parentheses

[line_numbering]
maximum = 99999              # the highest line number the controller reads
```

- **Comment forms.** `parentheses` is `(text)`. `semicolon` is `;text` to the end of the line. `colon_line` is a line that starts with `:`, which Centroid shows on its screen; such a line never gets a line number, so the colon stays first. `apostrophe` is `'text` to the end of the line, which some imported posts use. FluutCAM writes its own comments (the lines at the top that name the project and the post, and the tool of each file) in the first form listed. The check of the codes a controller accepts skips comments only in the listed forms: a post line with a comment in another form stops the post, for example `(Top)` on a post that lists only `semicolon` ([Codes the controller accepts](#codes-the-controller-accepts)). A post of your own that drops `parentheses` must change the lines that write them, such as `([SETUP_NAME])` in `setup_start`.
- **Names in comments.** A parenthesis in a tool, toolpath or Setup name would end a comment in parentheses early. Where the controller does not nest parentheses (`nesting = false`, all the built-in posts; Mach3 and Masso do not), it is written as a square bracket: a toolpath `Pocket (rough)` gives `(Pocket [rough])`, with the warning "parentheses in comments written as brackets". With `nesting = true`, parentheses in pairs stay and a lone one becomes a bracket. In a comment after `;`, `'` or `:` they stay as they are.
- **Characters.** `ascii` is printable ASCII: letters, digits, the space and the usual signs. Masso skips a whole line with any other character, without a word, so every built-in post declares `ascii`. Names and notes you type are written with the nearest ASCII characters: `Fräser Ø6 – 45°` becomes `Fraser O6 - 45deg`, a line break or a tab becomes a space, with the warning "characters replaced". A character FluutCAM has no replacement for, such as `輪`, stops the post, with a message that names it and the line: rename what holds it, or give it a replacement in `output.substitute_values`, such as `"輪" = "R"`. `unicode` takes any character except control characters.
- **Longest line.** A line longer than `max_line_length` has its comments shortened from the end, with the warning "comments shortened"; a comment that cannot keep even one character is left out, with the warning "comments left out". FluutCAM's own comment lines are not shortened: they go on as many comment lines as they need, so the post hash on Grbl is two lines. A line of codes that is still too long stops the post, and every such line is listed, as for a code the controller does not accept.
- **Line numbers.** With line numbers on (`line_numbering.enabled`, or `[N]` in a block), numbering starts again at `start` after `maximum`, with the warning "line numbers restarted". `start` must not be higher than `maximum`.

**What user text is.** These rules apply to text FluutCAM did not make: the names of tools, toolpaths, Setups and the machine, the file notes, the text of a manual NC comment, the date and time, and the project's name in the lines at the top. The text of a manual NC item passed through as code is written as you typed it, with its characters mapped, and the check of the codes reads it. `output.substitute_values` applies first, then the character set, then the comment form.

`fluut/linuxcnc` and `fluut/grbl` add `semicolon` to the forms. `fluut/grbl` reads lines of 80 characters (a build option of Grbl 1.1) and numbers up to `9999999`. Mach3's `//` comments are not a form FluutCAM writes or reads yet.

### Tool length

A post says how its controller takes the length of each tool:

```toml
[tool_length]
method = "g43_h"     # g43_h, g43_1 or none

[blocks.tool_length]
lines = ["G43 H[T]"] # written after each tool change
```

- `g43_h`: the controller has a tool table and `G43 H` applies a tool's stored length (LinuxCNC, Mach3, Centroid). This is the default. FluutCAM writes the `tool_length` block right after the tool change, and again at the start of each file of a split program, since its header cancels the offset with `G49`. `fluut/gcode` has no `tool_length` block but sets `tool_length.write_g43_h`, so it writes `G43 H1` with "M6, automatic with a tool table" and after a pause with no re-probe; `fluut/linuxcnc` writes `G43 H1` from its block.
- `g43_1`: the controller has only a dynamic offset, `G43.1` (grbl, FluidNC). FluutCAM writes no length code: it does not write `G43.1` from its own tool library, so you set Z for each tool, or your controller's probing does.
- `none`: the controller has no length offset (Masso, Marlin, RepRapFirmware). Each new tool is zeroed: one file per tool, a pause with a Z re-probe (always on there), or `M6` with a touch off.

A `tool_length` block with lines is an error with `g43_1` or `none`: some controllers skip a line they do not know without a word. A post that writes `G43` on its tool change line itself can make the block a no-op (`mode = "noop"`).

The machine's tool change style (above) refines this: `G43 H` belongs to "M6, automatic with a tool table", and to "M6, semi-automatic with touch off" only where the post says the controller needs it (`touch_off_g43 = true`, as LinuxCNC); one file per tool and a pause with a re-probe write no length code. A controller whose `M6` applies the stored length by itself (Masso) declares `m6_applies_length = true` and offers "M6, automatic with a tool table" without `G43`.

### Tool change styles

A post lists the tool change styles its controller can do, and the parts each needs:

```toml
[tool_change]
styles  = ["one_file_per_tool", "pause", "m6_touch_off", "m6_tool_table"]
m6_note = ""          # shown in the Machines window with an M6 style

[machine_moves]
g53         = true    # G53 G0 moves in machine coordinates
needs_z_top = false   # true: only when the machine gives its Z travel
g53_alone   = false   # true: G53 without G0 beside it (Centroid)

[park]
g28      = "stored"   # stored (a stored position), homing (the homing cycle) or none
g30      = "stored"   # stored or none
method   = "g30"      # how a pause parks: g28, g30, g53 or none
position = [0, 0]     # with g53: machine X and Y

[blocks.tool_pause]   # the stop that names the next tool
lines = ["M0 (Change to T[T]: [TOOLNAME])"]

[blocks.tool_probe]   # the Z re-probe as a stop
lines = ["M0 (Set Z zero for T[T] in [WORK_OFFSET]: [TOOLNAME])"]

[probe]
g38_2 = true          # the controller has G38.2 and can set the work Z from it

[blocks.tool_probe_cycle]   # the touch plate re-probe, with probe.g38_2
lines = [
  "G0 X[PROBE_X] Y[PROBE_Y]",
  "G91 G38.2 Z-[PROBE_DEPTH] F[PROBE_FEED]",
  "G90",
  "G10 L20 P0 Z[PLATE_THICKNESS]",
  "G0 Z[ZH]",
]
```

- `fluut/gcode` declares all of this, so a post that extends it offers all four styles. A post for a controller without `M6` lists fewer: `fluut/grbl` has `styles = ["one_file_per_tool", "pause"]`. A post that declares nothing offers one file per tool only, the style that writes no tool change code. An imported post with a tool change block offers one file per tool and "M6, semi-automatic with touch off", which writes that block.
- `fluut/gcode` has the `tool_probe_cycle` block but not `probe.g38_2`, since not every RS-274/NGC controller has `G38.2` and `G10 L20`; `fluut/linuxcnc` and `fluut/grbl` set it. `probe.g38_2` needs the block, and the block cannot be a no-op. Its values come from the machine's touch plate, converted to the post's unit: `[PROBE_X]`, `[PROBE_Y]`, `[PROBE_DEPTH]`, `[PROBE_FEED]` and `[PLATE_THICKNESS]`.
- An `M6` style needs a `tool_change` block, and `pause` needs `tool_pause` and `tool_probe` blocks; neither of those two can be a no-op. "M6, automatic with a tool table" needs a tool table (`tool_length.method = "g43_h"`), or `m6_applies_length`: a post whose controller has neither does not offer it, and says so in a "post definition" warning.
- The pause, and a machine that parks at the program end, write their own safe retract: `G53 G0 Z` to the top of the machine's Z travel (0 when the machine does not give it). With `needs_z_top = true`, for controllers where machine Z zero can be the table (RepRapFirmware, Masso, Centroid), it uses `G53` only when the machine gives its Z travel. Without `G53`, and on a machine that is not homed, it rises to the highest safe Z of the program in work coordinates, with the warning "safe retracts in work coordinates".
- Then it parks, on a homed machine only, as the controller reads the codes. `g28` and `g30` with a stored position write `G91 G28 X0 Y0` (or `G30`) and `G90`, so only X and Y move; `g28` where `G28` is homing (RepRapFirmware, Marlin) writes `G28 X Y`; `g53` writes `G53 G0 X Y` to `position` (`G53 X Y` with `g53_alone = true`, in the retract too). A `method` the codes do not allow is an error, for example `g30` where `G30` probes. With `method = "none"` the tool stops where it is, with the warning "parks left out".
- A condition can test the style as `machine.tool_change` (`"pause"` and so on), and `machine.homed`. Put `machine.homed` in the `when` of every line of your own that has `G53`, `G28` or `G30`: on a machine that is not homed such a line stops the post.

### Post options

A post can have options: settings that depend on how your controller is set up, or on your shop. Each has a type, a default and a help text:

```toml
[options.air_seconds]
type    = "number"       # number, text, choice or bool
default = 0
min     = 0              # numbers only, optional
max     = 60
unit    = "s"            # numbers only, optional
label   = "Air build-up" # optional; the name in the Machines window
help    = "How long to wait at the start, for the air to build up."

[blocks.header]
mode  = "append"
lines = [{ when = "option.air_seconds > 0", line = "G4 P[option.air_seconds]" }]
```

A `choice` option lists its `choices`, for example `choices = ["seconds", "milliseconds"]`. Names for them are optional: `choice_labels = { seconds = "Seconds", milliseconds = "Milliseconds" }`.

The Machines window makes its **Post options** from these tables, so an option of your own appears there with nothing more to do. The rows are in the order of their labels, and all the texts are shown as plain text. With `unit = "mm"` or `unit = "mm/min"` the number is shown and typed in the project's unit; any other unit is only shown. The value in the file is always in the unit you give.

To change an option, set its `value`, without repeating the rest:

- for one machine, in the Machines window under **Post options**, or in the machine file: `[post_overrides]` then `"options.air_seconds.value" = 5`;
- for every machine, in a post that extends it: `[options.air_seconds]` then `value = 5`.

The built-in posts have six options: `cycle_return` ([Drilling cycles and tapping](#drilling-cycles-and-tapping); not Grbl or FluidNC), `path_control` and `blend_tolerance` ([Path control](#path-control)), and `spindle_start_delay`, `coolant_flood_code` and `coolant_mist_code` ([Dwell, spindle, coolant, stops and feed](#dwell-spindle-coolant-stops-and-feed)). `fluut/linuxcnc` has `tapping` too, `fluut/pathpilot` has `tapping` and `clear_before_tool_change`, `fluut/grblhal` and `fluut/fluidnc` have `stop_after_m6` ([Grbl, grblHAL and FluidNC](Grbl-grblHAL-and-FluidNC#tool-change-with-m6-grblhal-and-fluidnc)), `fluut/mach3`, `fluut/mach4` and `fluut/uccnc` have `stop_after_m6` and `dwell_units` ([Mach3, Mach4 and UCCNC](Mach3-Mach4-and-UCCNC)), `fluut/reprap` has `cnc_mode`, `spindle_number` and `stop_after_tool_change`, `fluut/marlin` has `rapid_feed`, `spindle_control` and `work_offset_codes` ([RepRapFirmware and Marlin](RepRapFirmware-and-Marlin)), `fluut/masso` has `stop_after_m6`, and `fluut/centroid` has `stop_after_m6` and `arc_form` ([Masso and Centroid](Masso-and-Centroid)).

A line uses an option as `[option.NAME]`, and a condition as `option.NAME`. A number with the unit `mm` or `mm/min` is written in the unit of the program, so in inches in a program in inches; any other number is written as it is. A `bool` (yes or no) option can only be tested in a condition. An option set to a value of the wrong type, or outside its range or its choices, stops the post with a message that names it. A machine that sets an option the post does not have gets a warning ("post definition"), and the value is ignored, so a machine still works with another post.

## Not yet

- A shared folder of machines for all your projects: the Machines window writes into the open project's `machines/` folder.
- Importing machines from other CAM programs. Vectric posts import with **Import post…** or `fluut posts import` ([Import posts](Import-Posts)) and Fusion tool libraries with **Import tools…** or `fluut tools import` ([Import tools](Import-Tools)).
- Making an imported post extend the closest built-in one (it is written as a standalone post).
- Settings of a post that are not options in the Machines window: how a program ends (`program_end`), what an optional stop writes (`optional_stop`) and the arc form (`arcs.centre_mode`, unless the post has the option `arc_form`). Set them in a post of your own ([What a post can do](#what-a-post-can-do-and-what-happens-when-it-cannot)).
- A probing cycle on `fluut/gcode` and on controllers without `G38.2` (Mach3 uses `G31`): there the touch plate re-probe is a stop. A post of your own can set `probe.g38_2` and write its controller's probing in `tool_probe_cycle`.
- A counter-clockwise spindle (`M4`): toolpaths always turn the spindle clockwise, so posts do not declare `M4` yet. Air as a coolant kind.
- A check of the feed of rotary cuts against `feed.max`.
- More built-in posts (Fanuc, Haas and so on).

## Next

[Tools](Tools)
