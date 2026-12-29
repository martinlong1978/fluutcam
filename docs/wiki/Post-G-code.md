# Post G-code

**Posting** writes your toolpaths as a G-code program for one kind of controller. The part of FluutCAM that does this is called a **post processor**, or a **post**. Different controllers want different G-code, so you choose the post that matches yours. See [Machines and posts](Machines-and-Posts) for what the built-in posts do.

## Post from the window

1. Calculate first, or let **Post** do it: if a toolpath is out of date, FluutCAM calculates it before it posts.
2. In the **Post** stage of the ribbon, look at the list of posts. It starts at your machine's post, and says so: `fluut/gcode (the machine's)`. To use another, choose it ([Which post is used](#which-post-is-used)). The list offers the [built-in posts](Machines-and-Posts#built-in-posts), and then the posts in the `posts/` folder beside your project file ([Machines and posts](Machines-and-Posts), [Import posts](Import-Posts)). A post marked **untested** has not been reported to run on a machine yet ([Untested posts](Machines-and-Posts#untested-posts)).
3. Click **Post**. FluutCAM makes the program first. If something stops it, you see the reason now and no dialog opens. If a Setup has no good simulation, or a warning means that the tool may hit something, a window says so first ([Check before you run this program](#check-before-you-run-this-program)). Then a save dialog opens, in the project folder, with the name `<project>.<extension>` already typed (`my-part.nc` for plain G-code, `my-part.ngc` for LinuxCNC, `my-part.gcode` for Grbl). Change the name or the folder if you want, and confirm. If you cancel the dialog, nothing is written.

A program of several files opens a folder dialog instead ([Several files](#several-files)).

The status bar says "Wrote my-part.nc".

![G-code written](images/posted.png)

### Check before you run this program

Before the save dialog opens, a window tells you what may go wrong when you run the program. It opens only if there is something to say:

- **Setups with no good simulation.** A Setup is not simulated, its simulation is out of date because something changed since, or the simulation found errors: a gouge, a rapid move through the stock, or a hit on a clamp. **Simulate** goes to the Setup and simulates it, and **Show** goes to the errors. A simulation is not saved with the project, so after you open a project no Setup is simulated.
- **Warnings that mean a possible collision or the end of the travel.** These are the warnings of the toolpaths about fixtures (`cam.fixture.cut` and `setup.fixtures.…`), about the travel of the machine (`setup.travel.…`), about a cut into the model (`cam.model.cut_into`), about a traced path below the stock (`cam.trace.below_stock`), and about a model that may not be whole: a face that was left out (`cam.geometry.face_unchecked`), a mesh that is not closed (`model.geometry.mesh.open`), and curves that could not be read (`cam.geometry.drawing_incomplete`). **Show** selects the toolpath, whose messages say more.

![The window before posting](images/post-check.png)

**Post anyway…** goes on to the save dialog. The window does not forbid anything. **Cancel** and **Esc** write nothing. The other warnings are in the Messages tab. `fluut post` prints all warnings, and a note that it does not simulate, with the names of the Setups; run `fluut sim` for that.

## Which post is used

Your project uses its machine's post: the **Default post** in the [Machines window](Machines-and-Posts#the-machines-window). The built-in **Generic 3-axis router** names `fluut/gcode`, and the generic router with a rotary axis names `fluut/linuxcnc-4x`.

Choose another post in the list and the project keeps it: it is one undo step, it is saved with the project, and the list shows its name alone. Choose the first entry, "(the machine's)", to go back to the machine's post. The same list is in the inspector of a Setup, in the context menus of a Setup and of the viewport (**Post processor**), and in the command palette (**Ctrl+K**, then type "post").

When you choose another machine for the project, the post you chose is dropped and the new machine's post is used: a post is right for one controller, and another machine has its own. Undo brings back both.

If the machine names no post and you chose none, **Post** is greyed out and says so. [`fluut post`](Command-Line#fluut-post) and [scripts](Scripting) use the same post unless you name one.

## If it cannot be posted

If a toolpath has an error, nothing is written and the status bar turns red. It names the Setup and the toolpath of the first error, with the reason, and says how many more errors there are. Click the status bar to open an **Errors** window that lists every one with its Setup and toolpath. Fix the errors (see [Diagnostics](Diagnostics)) and post again. Warnings do not stop a post.

If the post cannot write something as it is, for example a post without arcs, FluutCAM writes it another way or leaves it out, and tells you: the status bar says "Wrote my-part.nc with 1 warning", and a **Post warnings** window lists one row per kind, such as "arcs written as lines: 85 moves in 3 toolpaths". Every move written differently from the toolpath is counted: arcs, helixes and splines written as lines ([Machines and posts](Machines-and-Posts#what-a-post-can-do-and-what-happens-when-it-cannot)). So is each code the controller cannot take as it is: a dwell, spindle speed or feed outside its range (written at the limit), coolant it cannot switch, an optional stop it does not have, and an exact stop or blending it does not have ([Dwell, spindle, coolant, stops and feed](Machines-and-Posts#dwell-spindle-coolant-stops-and-feed)). So is text written differently to suit the controller: a comment too long for its line (shortened or left out), a name with characters it does not read (written with the nearest ones, such as `Fraser` for `Fräser`), a parenthesis in a name inside a comment (written as `[`), and line numbers that start again after the controller's highest ([Program text](Machines-and-Posts#program-text-lines-comments-and-characters)). The status bar counts the kinds, not the moves. Click a row to see each Setup and toolpath, and why. **Close** closes the window. Some things a post cannot write stop the post instead, with a message that names the Setup and the toolpath: tapping without a tapping cycle, cutter compensation in the controller, rotary moves. An indexed Setup that must be turned stops it too when the post cannot turn the part, with a message that names the Setup. A Setup's work offset that the post does not have, such as `G59.1` on Grbl, stops it too, with a message that names the Setup and the offsets the post has. The Setup's **Work offset** list offers only those ([Work offsets](Machines-and-Posts#work-offsets)). See [Machines and posts](Machines-and-Posts) for the full list.

A code your controller does not accept also stops the post, and so does a line of codes longer than the controller reads, or a character in a name that FluutCAM cannot write in a form the controller reads (such as `輪`). Every post lists the codes its controller accepts, and FluutCAM reads each line against that list before it writes the file. If any line holds anything else, such as `G90.1` written by a post of your own for Grbl, nothing is written. The status bar gives the first reason, for example:

```
Failed: cannot post: the controller does not accept G90.1: it is not in the post's dialect.g_codes (1 line)
```

and a **Cannot post** window lists every reason, one row each with the number of lines. Click a row to see the lines: the Setup, the toolpath (or "The program" for the header and the end), the line number and the line, such as `The program: line 8: G21 G90 G90.1`. A row lists ten lines at most and says how many more there are.

Change the manual NC item or the post, and post again. See [Codes the controller accepts](Machines-and-Posts#codes-the-controller-accepts).

![Post warnings](images/post-warnings.png)

From the command line, each kind is one line, then one indented line per toolpath:

```
warning: post: arcs written as lines: 85 moves in 3 toolpaths
  Setup "Top", toolpath "Pocket": 54 moves; the post writes no arcs (arcs.enabled = false)
  ...
```

The program covers every enabled toolpath of every Setup, in order, as one file. A post can ask for more than one file, and a machine whose tool change is **One file per tool** gets one file for each tool ([Machines and posts](Machines-and-Posts#the-machines-window)); see [Several files](#several-files).

## Several files

When the program is more than one file, **Post** opens a folder dialog. Its title says how many files there are and the name of the first. The first file is named after your project and the others are numbered: `my-part.nc`, `my-part.2.nc`, `my-part.3.nc`, as [`fluut post`](Command-Line#fluut-post) names them.

If any of these files is in the folder already, FluutCAM writes nothing yet. It lists every file it will write, and says which of them replace a file that is there:

![The files a program will replace](images/post-replace.png)

- **Replace** writes them all.
- **Choose another place…** opens the dialog again.
- **Cancel** (or **Esc**) writes nothing.

For a program of one file, the system's save dialog asks about a file that exists. FluutCAM asks only when the dialog could not: when you type a name without an extension and FluutCAM adds it, or when there are files of an earlier program.

Each file of such a program says near its top which one it is: `(File 2 of 3)`. Read it before you run a file. A program of one file has no such line.

### Files of an earlier program

An earlier version of the program may have had more files. If the new one is `my-part.nc` and `my-part.2.nc`, an old `my-part.3.nc` can still be in the folder. It looks like the next file to run, but it cuts with old depths and an old zero.

So before it writes, FluutCAM looks for files whose names go on after those of the new program, up to the first number that is missing. The window lists them as **earlier program**, and you choose:

- **Write, and delete the old files** writes the program and then deletes the listed files. They do not go to the recycle bin.
- **Write, and keep the old files** leaves them there. Do not run them.
- **Choose another place…** and **Cancel** write and delete nothing.

FluutCAM goes by the names only. If a listed file belongs to something else, keep it or choose another place. The status bar lists the files that were written, and those that were deleted. `fluut post` never deletes a file: it writes the program and prints a warning with the names of the old files.

## What the program looks like

Open the file in a text editor. A LinuxCNC program starts like this:

```
(FluutCAM 0.1.0)
(Project: Block)
(Post: fluut/linuxcnc)
(Layers: fluut/gcode@1.11, fluut/linuxcnc@1.7)
(Post hash: sha256:...)
G21
G17 G40 G49 G80 G90 G91.1 G94 G97
G64 P0.01
(Top)
G54
(6 mm flat)
T1 M6
G43 H1
S18000 M3
M8
(Pocket)
G0 X61.091 Y26.6 Z10
...
```

- The comment lines name the project, the post, and the post's layers. The hash identifies the post's exact text, so the same project and post always give the same program, on every computer. A line such as `(Changed built-in post: fluut/linuxcnc)` says that you changed the file of a post, mixin or machine that FluutCAM ships ([more](Machines-and-Posts#the-built-in-definitions-as-files)).
- For a [Sheet](Setups-Stock-and-Zero#a-sheet) comment lines follow that say how big it is and where X, Y and Z zero are, in words, for example `(G54 Z0 is the TOP of the sheet, not the table)`. Read them before you touch off.
- `G21` is millimetres. The built-in posts always write millimetres, even for a project that shows inches. For `G20`, see [Programs in inches](Machines-and-Posts#programs-in-inches). The next lines set the plane, cancel compensations and use absolute moves.
- The Setup's name is a comment, then its work offset (`G54`).
- Then the tool: its name, a tool change, its length offset, the spindle speed and direction, and coolant if the toolpath asks for it.
- Each toolpath starts with a comment of its name, then its moves.
- The program ends with `M30`, the end code of the post's `program_end` block ([Machines and posts](Machines-and-Posts#how-a-program-starts-and-ends)).

The same project and the same post always give the same G-code.

## Before you run it

FluutCAM is early software. Before you put a tool in material:

1. **Read the program.** Look at the header, the first moves and the first tool change.
2. **Check the units, the work offset and the tool numbers.** They must match your machine and your tool table.
3. **Run it in your controller's simulator, or in the air** with the tool well above the work.
4. **Check the feeds and speeds.** The starter tools carry cautious data for MDF only.
5. **Remember what FluutCAM does not know:** your machine's limits, and anything on the table that is not one of the [fixtures](Setups-Stock-and-Zero#fixtures) of the Setup. The [simulation](Calculate-and-Simulate) checks the tool and holder against the stock, the part and those fixtures only.

## From one Setup to the next

A program with several Setups does not stop between them, unless a Setup ends or starts with a **Manual NC** stop.

**When the part must be held another way, the program needs a stop.** Posting stops with `setup.part.turned` when the next Setup needs another side of the part up, the part turned on the table, or the part moved between the table and the rotary axis, and there is no Manual NC toolpath of the kind **Stop** between the two. The message names both Setups, and the first toolpath of the second one has the same text as a warning before you post. Add the stop at the end of the first Setup or at the start of the second, or make a program for each. FluutCAM never adds a stop by itself. While the program waits, turn the part over, clamp it, and set the work zero of the second Setup if it uses the same work offset. An **optional stop** does not count, because the controller can be set to pass it. Another work offset does not count either. Setups that the rotary axis turns the part between need no stop.

**One work offset has one work zero.** Posting stops with `setup.zero.shared_offset` when two Setups have the same work offset but their work zeros are at different places on the part, and there is no Manual NC toolpath of the kind **Stop** between them. The second Setup would run with the zero of the first. The message names both Setups and the offset, and the first toolpath of the second Setup has the same text as a warning before you post. Give the second Setup a work offset of its own, or add a stop. At that stop the program switches the spindle and the coolant off and says in a comment which zero to set, for example `(Set the work zero of G54 for Bottom)`. It does the same at the stop where you turn the part over, if both Setups have the same work offset.

**Two Sheets are two pieces of material**, such as the two halves of an [inlay](Make-an-Inlay). Posting stops with `setup.sheet.change` when two Sheets of the program have the same work offset and there is no Manual NC toolpath of the kind **Stop** between the last cut of the first and the first cut of the second. The second drawing would be cut into the first piece. This also holds when a Setup of another kind lies between the two, and when one Sheet is based on the other. The message names both Setups, and the first toolpath of the second Sheet has the same text as a warning before you post. Make a program for each Setup, add the stop and change the sheet while the program waits, or give the second Sheet a work offset of its own when both sheets lie on the table. If it is one piece of material, put the toolpaths into one Sheet. A Sheet with nothing to cut does not count, and neither does an optional stop. When the two zeros differ too, you get this message only, not `setup.zero.shared_offset`.

The tool goes on to the next Setup like this:

- **Fixtures in the way.** When a fixture of the two Setups is as high as the straight way, or higher, the tool first rises straight up, higher than all the fixtures of both by the **Safety distance**. Then it changes the tool or turns the part if the Setup needs it, goes across at that height, and only then comes straight down. After a tool change or a stop it goes straight to that height first, since you may have moved it. This is the same from a 3-axis Setup to a 3-axis Setup and with a rotary axis.
- **Another work offset.** The heights of one work offset say nothing in another, and FluutCAM does not know what lies between two zeros. So the tool always goes up, then across, then straight down, also when no Setup has fixtures. It goes to the top of the machine's Z travel (`G53 G0 Z0`, or the top that the machine definition gives) before the new offset, goes across there, and comes down. A post with no `G53`, a machine that is not [homed](Machines-and-Posts#homed-or-not), and a post that needs the Z travel of a machine that does not give it, go to the highest safe Z of the program instead, and you get a warning. After a tool change or a stop the tool rises again before it goes across.
- **Low fixtures or none, in the same work offset.** The program goes straight to the next start point.

**To change fixtures by hand** between two Setups, add a Manual NC toolpath of the kind **Stop** at the end of the first or at the start of the second. Without a stop you get the warning `setup.fixtures.change` when the clamps or vises are not the same, because the program leaves no time for it. The tool then goes over the fixtures of both. At a stop at the start of the second Setup the tool is already up, and the part has turned if the Setup turns it.

**The travel of the machine.** Before it writes a program, the post compares every height, the depths, and X and Y with the travel of the machine, and refuses a program that no work zero can hold ([Travel: what is checked](Machines-and-Posts#travel-what-is-checked)).

**The post stops** when the part would turn into a fixture that stands on the table (`setup.fixtures.turn`). The message says which stop to add. Or make a program for each Setup.

## The first move after a start, a tool change or a stop

Nobody knows where the tool is when a program starts, after a tool change, and after a stop. It may stand on the stock, right beside a clamp. So the tool always goes up first, along Z alone, then across to the start of the toolpath, and then straight down:

```
G53 G0 Z0          G0 Z25
G0 X0 Y0           G0 X0 Y0
G0 Z25
```

- **On a machine that is [homed](Machines-and-Posts#homed-or-not)** (left) it goes to the top of the Z travel. A post with no `G53` is written as on the right.
- **On a machine that is not homed** (right) it goes to the height at which the toolpath starts, or higher if the way over the fixtures or a turn of the part needs it. That height is above the stock and above every fixture of the Setup. If the tool stands higher already, it comes straight down to that height first. So do not start a program, or go on after a stop, with the tool above something that FluutCAM does not know, such as a tool tray.

A rotary axis turns the part only when the tool is up. The height is right only when the Z zero is right: set it for the tool in the spindle before you start.

## Tool changes and the post you choose

How a program changes tools is a setting of your machine: **Tool change** in the [Machines window](Machines-and-Posts#the-machines-window). A machine that does not set it makes one file per tool.

- **One file per tool** writes a file for each tool. Each file starts with comments that name its tool and the tool before it, then the header, the Setup's work offset and the toolpaths of that tool, and ends with `M30`. Fit the tool and zero Z before you run each file. If the program has several work offsets, a comment names those that need a zero for this tool: `(Before you start: set Z zero for T2 in G54 and G55)` ([more](Machines-and-Posts#z-zero-in-more-than-one-work-offset)).
- **One file with pauses** writes one file that stops at each change: the spindle stops, the tool rises (`G53 G0 Z0`), the machine parks (`G91 G30 X0 Y0`, then `G90`; both only on a [homed](Machines-and-Posts#homed-or-not) machine), and `M0 (Change to T2: 5 mm drill)` waits for you. Then `M0 (Set Z zero for T2 in G54: 5 mm drill)` waits while you set Z zero for the new tool, unless you turned the re-probe off. It asks again where the program goes to another work offset in which this tool has no Z zero yet. With a touch plate, the program of a homed machine probes it instead: `G38.2` down to the plate, `G10 L20 P0` with the plate's thickness, then up. The first tool gets only a comment, `(Tool T1: 6 mm flat)`: fit it and zero Z before you start.
- **M6, semi-automatic with touch off** and **M6, automatic with a tool table** write the post's tool change (`T2 M6`). The second applies the tool table's length (`G43 H2`); the first writes `G43 H2` only where the controller keeps your touch off in its tool table (LinuxCNC).

The program changes tools where the tool **number** changes. If two different tools of the program have the same number, posting stops and names both of them ([Tools](Tools#what-a-tool-says)).

A post that cannot write your machine's choice stops the post with a message that names the style and the choices the post offers: Grbl, for example, has no `M6`. With **Park at program end** on, each program ends with the safe retract and, on a homed machine, the park.

Every Setup has a machine, so the program changes tools as that machine says. The built-in machines change tools with `M6` and the tool table:

- **LinuxCNC** writes `T1 M6` and a tool length offset (`G43 H1`) at each tool change, so the length in LinuxCNC's tool table is used. Set each tool's length there.
- **Grbl** has no `M6`, so it needs a machine whose tool change is **One file per tool** or **One file with pauses** ([Machines and posts](Machines-and-Posts#tool-change-styles)). With pauses it stops at each change: it goes up, parks if the machine is homed, stops with `M0 (Change to T2: 5 mm drill)`, then asks you to set Z zero. Grbl does not have canned drilling cycles, so drilling is written out as separate moves, and FluutCAM warns about it. Grbl switches flood coolant only (`M8`): a toolpath with mist gets no coolant, with the warning "coolant left out". Grbl ignores `M1`, so an optional stop is written as `M0`, with the warning "optional stops written as stops". A toolpath that needs cutter compensation in the controller cannot be posted for Grbl.
- **Generic G-code** (`fluut/gcode`) is the plain RS-274 core the other two are built on. It writes `T1 M6` but no tool length offset: touch off each tool before you run it.

Grbl, and controllers with no tool length offset at all, cannot take a stored length for each tool: choose one file per tool, or a pause with a Z re-probe ([Machines and posts](Machines-and-Posts#tool-length)).

## Rotary and indexed Setups

A program with a rotary axis needs a post that writes the A axis: **`fluut/linuxcnc-4x`**, **`fluut/pathpilot-4x`** for a Tormach mill, **`fluut/grblhal-4x`** or **`fluut/fluidnc-4x`**. The built-in router with a rotary axis names `fluut/linuxcnc-4x`, so that one is used without choosing it. For a machine of your own, set it as the machine's **Default post**, or choose it in the Post stage's list. From the command line:

```
fluut post my-part.fluut --post fluut/linuxcnc-4x -o my-part.ngc
```

See [Command line](Command-Line).

> **Post your rotary programs again.** A rotary program posted before `fluut/mixin/rotary-a` 1.2 can turn the part at the full speed of the rotary axis while the tool cuts. Do not run it. Open the project and post it again. An old program has rotary cuts (`G1` with an `A`) and no `G93`.

A rotary program cuts in inverse time: after `G93`, the `F` of each cut that turns the part says how long that line takes, not how fast it goes, so the numbers look unlike your feeds. `G94` goes back to mm per minute for the other moves. The header line `(Layers: …)` names `fluut/mixin/rotary-a@1.2` or later. See [The feed of rotary cuts](Machines-and-Posts#the-feed-of-rotary-cuts).

### Rotary angles beyond 360 degrees

A spiral turns the axis many times, so the program writes large angles such as `A31320`, and never wraps an angle to 0 to 360 degrees. The controller's rotary axis must take A as written (an unwrapped axis with room for the angles), or the machine's axis must be set to unwind ([After a spiral](Machines-and-Posts#after-a-spiral-the-short-way-or-back)).

- **`fluut/linuxcnc-4x`** (and `fluut/linuxcnc` with the A mixin): LinuxCNC takes A as an absolute angle, and an axis with no limits in its INI file has none. Do not set `WRAPPED_ROTARY = 1` on the axis: it moves 0 to 359.999 degrees only, with the direction taken from the sign of the number, and the program would not go where it is written.
- **`fluut/pathpilot-4x`**: Tormach does not say what PathPilot does with a large angle, so posting stops at one beyond 360 degrees ([Tormach PathPilot](LinuxCNC-PathPilot-and-PlanetCNC#tormach-pathpilot)).
- **`fluut/reprap-4x`**: Duet does not say it either, so posting stops there too ([RepRapFirmware](RepRapFirmware-and-Marlin#reprapfirmware)).
- **`fluut/mach3-4x`, `fluut/mach4-4x` and `fluut/uccnc-4x`**: a rollover setting of the controller would turn the axis the wrong way, so posting stops at an angle beyond 360 degrees until you have checked it ([Mach3, Mach4 and UCCNC](Mach3-Mach4-and-UCCNC#rotary-and-indexed-setups)).
- **`fluut/masso-4x`**: Masso counts on beyond 360 degrees, but does not run a move beyond the travel limits of the axis, so they must hold the largest angle ([Masso and Centroid](Masso-and-Centroid#rotary-and-indexed-setups)).
- **`fluut/centroid-4x`**: we could not read what CNC12 does with a larger angle, so posting stops at one beyond 360 degrees (the same page).
- **`fluut/gcode`**: no controller is named. Check that your controller takes a large A as written.
- **`fluut/grblhal-4x` and `fluut/fluidnc-4x`**: the controllers take A as written, but do not say how large it may be. See [Grbl, grblHAL and FluidNC](Grbl-grblHAL-and-FluidNC#rotary-and-indexed-setups).
- **`fluut/linuxcnc`, `fluut/pathpilot`, `fluut/planetcnc`, `fluut/grbl`, `fluut/grblhal`, `fluut/fluidnc`, `fluut/mach3`, `fluut/mach4`, `fluut/uccnc`, `fluut/reprap`, `fluut/marlin`, `fluut/masso` and `fluut/centroid`** have no rotary axis in their programs, so this does not apply.

Every Setup writes its A in its own work coordinate system, and no post sets an A offset, so the angles are the same under every work offset. The clamp codes stand before each turn, including a turn back between toolpaths. Each file of a [split program](#several-files) writes where the axis is in its first position, so a later file starts at the right A.

## Other things you cannot do from the window yet

- Post one Setup, or one toolpath, on its own. The window posts everything. The [scripting](Scripting) function `post` can post one Setup.

## Next

[Save, undo and recover](Save-Undo-Recover)
