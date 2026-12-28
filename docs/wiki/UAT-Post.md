# UAT: Post

Tests of writing G-code from the window. Part of the [user acceptance tests](UAT). Test files: the `block`, `boss`, `holes` and `shaft` projects, and the expected programs in `crates/fluut-cli/tests/golden/`. Work on copies. The comparison tests (UAT-PST-09 and UAT-PST-10) use the command line.

---

### UAT-PST-01 Post with LinuxCNC

- **Preconditions:** `block` open and calculated. `fluut/linuxcnc` chosen in the **Post** stage's list.
- **Steps:**
  1. Click **Post**.
  2. In the save dialog check the name and folder offered: `block.ngc` in the project folder. Confirm.
- **Expected:** The status bar says "Wrote block.ngc". The file exists and starts with `(FluutCAM` and `(Project:`. It has `G21`, the Setup name `(Top)`, `G54`, a `T1 M6` tool change and `G43 H1`, and ends with `M30`.

![G-code written](images/posted.png)

- [ ] Pass

### UAT-PST-02 Post with Grbl

- **Preconditions:** `holes` open and calculated.
- **Steps:**
  1. Choose `fluut/grbl` in the Post stage's list.
  2. Click **Post**. The dialog offers `holes.gcode`. Confirm.
- **Expected:** The file is written. Tool changes read `M0 (Change to T1: ...)` (no `M6`). Drilling is written as separate moves (no `G81` or `G83`). The Messages tab warns that drilling was expanded (`param.drill.cycle.expanded`).
- [ ] Pass

### UAT-PST-03 Post with generic G-code

- **Preconditions:** `block` open and calculated.
- **Steps:**
  1. Choose `fluut/gcode (the machine's)`, the first in the list, and click **Post**. The dialog offers `block.nc`. Confirm.
- **Expected:** The file is written, with `G21` and `M30`. It is plain RS-274 without the LinuxCNC tool length offset (`G43`).
- [ ] Pass

### UAT-PST-04 Change the output name

- **Preconditions:** `block` open.
- **Steps:**
  1. Click **Post**. In the save dialog type `first-cut.nc` and confirm.
- **Expected:** The status bar says "Wrote first-cut.nc" and the file is in the project folder under that name.
- [ ] Pass

### UAT-PST-05 Post calculates what is out of date

- **Preconditions:** `block` open, not calculated.
- **Steps:**
  1. Click **Post** without calculating.
- **Expected:** FluutCAM calculates the toolpaths, then writes the file. The status bar shows the calculation, then "Wrote block.nc".
- [ ] Pass

### UAT-PST-06 A toolpath with an error blocks the post

- **Preconditions:** A project with a toolpath that fails: add a **2D pocket** in the window (see UAT-TP-12).
- **Steps:**
  1. Click **Post**.
- **Expected:** No dialog opens. The status bar turns red: "Cannot post the project" with the reason. No file is written (an earlier file of the same name is not changed). The Messages tab lists the error.
- [ ] Pass

### UAT-PST-07 Warnings do not block the post

- **Preconditions:** `block` open and calculated. Its toolpath "Cut out" has a warning.
- **Steps:**
  1. Click **Post**.
- **Expected:** The file is written. The warnings stay in the Messages tab.
- [ ] Pass

### UAT-PST-08 Post a project that has no Setup

- **Preconditions:** A new project with a model and no Setup.
- **Steps:**
  1. Open the **Post** stage and click **Post**. Confirm the dialog.
- **Expected:** **Post** is available. The file is written with only the header lines, the setup lines (`G21`, `G17 G40 G49 G80 G90 G94`) and `M30`, and no moves. The status bar says "Wrote ...".
- [ ] Pass

### UAT-PST-09 The output matches the reference program

- **Preconditions:** A copy of `block`. A shell in its folder, with `fluut` on the path.
- **Steps:**
  1. Run `fluut post block.fluut --post fluut/linuxcnc -o block.ngc --date 2026-11-01 --time 12:00:00`.
  2. Compare `block.ngc` with `crates/fluut-cli/tests/golden/block-linuxcnc.ngc`, for example with `diff`.
- **Expected:** The files are identical, byte for byte, except that the header names the version of your build. If the version line differs, only that line differs.
- [ ] Pass

### UAT-PST-10 Every reference program matches

- **Preconditions:** Copies of the reference projects.
- **Steps:**
  1. For each file in `crates/fluut-cli/tests/golden/`, run the matching `fluut post` command with `--date 2026-11-01 --time 12:00:00`. The post is in the file name: `linuxcnc`, `grbl` or `linuxcnc-4x` (the id `fluut/` plus that name).
  2. Compare.
- **Expected:** All thirteen outputs match their golden file, apart from the version line.
- [ ] Pass

### UAT-PST-11 A rotary part needs the 4-axis post

- **Preconditions:** A copy of `shaft`.
- **Steps:**
  1. Run `fluut post shaft.fluut --post fluut/linuxcnc-4x -o shaft.ngc`.
  2. Look for A moves in the file.
- **Expected:** The file is written and has `A` words, and its rotary cuts are between `G93` and `G94` (UAT-PST-69). Using `fluut/linuxcnc` for the same project fails with `error post.emit: Setup "Turn": cannot post: the Setup turns the A axis as it cuts, and the post fluut/linuxcnc has no A axis (its axes: X, Y, Z); choose a post with a rotary A axis` and writes no file. In the window, the machine's post is used (UAT-PST-13).
- [ ] Pass

### UAT-PST-12 Cancel the save dialog

- **Preconditions:** `block` open and calculated.
- **Steps:**
  1. Click **Post** and cancel the save dialog.
- **Expected:** Nothing is written and the status bar does not say "Wrote". Nothing else changes.
- [ ] Pass

### UAT-PST-13 Rotary post from the machine

- **Preconditions:** A copy of `shaft` open and calculated.
- **Steps:**
  1. Open the Post stage and look at the list.
  2. Click **Post** and confirm the dialog.
- **Expected:** The file is written and has `A` words. Step 1: the list shows `shop/linuxcnc-4x (the machine's)`, the post in the project's `posts/` folder that its machine names.
- [ ] Pass

### UAT-PST-14 Post the same project twice

- **Preconditions:** `block` open and calculated.
- **Steps:**
  1. Post to `a.ngc`, then to `b.ngc`.
  2. Compare the two files.
- **Expected:** The files are identical, apart from any date or time in the header. (The built-in posts write no date.)
- [ ] Pass

### UAT-PST-15 Read the program before you cut

- **Preconditions:** A written program from UAT-PST-01.
- **Steps:**
  1. Open the file in a text editor. Check the units, the work offset, the tool numbers, the feeds and the spindle speeds against the toolpath settings.
- **Expected:** They match. The tool numbers match the order of the tools. This test is a reminder, and is a habit to keep for every real job.
- [ ] Pass

### UAT-PST-16 The Z travel check needs the tool length

- **Preconditions:** A copy of `flipside` in a work folder with its `posts`, `machines` and `tools` folders. In `machines/router-4x.machine.toml` add the lines `[travel]` and `z = [-200, 500]` above `[spindle]`. The tool `flat-6` has no `overall_length`.
- **Steps:**
  1. Run `fluut calc flipside.fluut`.
  2. Add `overall_length = 60` under `flute_length` in `tools/shop.toml` and run it again.
- **Expected:** Step 1: one warning, `cam.tool.length_missing`, for tool `flat-6` (not one for each of the four toolpaths): the retract before the A turn is checked against the Z travel at the tool tip only. Step 2: no warning. A machine without a `[travel]` table never gives the warning.
- [ ] Pass


### UAT-PST-17 Warnings after posting with a post that cannot write arcs

- **Preconditions:** A copy of `block` in a work folder. In its folder, make a folder `posts` with a file `no-arcs.post.toml` that holds these lines:

  ```toml
  format  = "fluut.post/1"
  id      = "user/no-arcs"
  version = "1.0"
  extends = "fluut/linuxcnc@1"

  [arcs]
  enabled = false
  ```

  Open the copy of `block`.
- **Steps:**
  1. In the **Post** stage choose `user/no-arcs`, click **Post** and confirm the dialog.
  2. Read the status bar and the window that opens.
  3. Click the row "arcs written as lines: …".
  4. Click **Close**.
  5. Choose `fluut/linuxcnc` and post again.
- **Expected:** Step 2: the file is written, the status bar says "Wrote … with 1 warning", and a **Post warnings** window has one row: "arcs written as lines: 85 moves in 3 toolpaths". Step 3: the row opens to one line per toolpath, such as `Setup "Top", toolpath "Pocket": 54 moves; the post writes no arcs (arcs.enabled = false)`. The file has no `G2` or `G3`. Step 4: the window closes. Step 5: no window opens, and the status bar says "Wrote …" with no warning.

![Post warnings](images/post-warnings.png)

- [ ] Pass

### UAT-PST-18 Post warnings on the command line

- **Preconditions:** The work folder of UAT-PST-17.
- **Steps:**
  1. Run `fluut post block.fluut --post user/no-arcs -o out.ngc`.
- **Expected:** The command succeeds. The error stream has the line `warning: post: arcs written as lines: 85 moves in 3 toolpaths`, followed by one indented line per toolpath that starts with `Setup "Top", toolpath`.
- [ ] Pass

### UAT-PST-19 A block left unset and a block that writes nothing

- **Preconditions:** A copy of `holes` in a work folder. In `holes.fluut`, change `cycle        = "peck"` to `cycle        = "dwell"`. Make a folder `posts` beside it with `grbl-dwell.post.toml`:

  ```toml
  format  = "fluut.post/1"
  id      = "user/grbl-dwell"
  version = "1.0"
  extends = "fluut/grbl@1"

  [blocks.dwell]
  mode = "remove"
  ```
- **Steps:**
  1. Run `fluut post holes.fluut --post user/grbl-dwell -o out.gcode`.
  2. Change `mode = "remove"` to `mode = "noop"` and run it again.
  3. Change it to `[blocks.rapid]` with `mode = "noop"` and run it again.
- **Expected:** Step 1: a warning `warning: post: dwells left out: …` with the toolpath `Drill 5 mm` on the next line, and no `G4` in the file. Step 2: no post warning, and still no `G4`: the post says on purpose that a dwell writes nothing. Step 3: the command fails, nothing is written, and the error says `blocks.rapid cannot be a no-op`.
- [ ] Pass

### UAT-PST-20 A post option, changed by a post and by a machine

- **Preconditions:** A copy of `boss` in a work folder. Make a folder `posts` beside it with `air.post.toml`:

  ```toml
  format  = "fluut.post/1"
  id      = "user/air"
  version = "1.0"
  extends = "fluut/linuxcnc@1"

  [options.air_seconds]
  type    = "number"
  default = 2
  min     = 0
  max     = 60
  help    = "Seconds to wait at the start, for the air to build up."

  [blocks.header]
  mode  = "append"
  lines = ["G4 P[option.air_seconds]"]
  ```
- **Steps:**
  1. Run `fluut post boss.fluut --post user/air -o out.ngc` and look at the header.
  2. Add `value = 5` under `help` in the post and run it again.
  3. Change `value = 5` to `value = 90` and run it again.
- **Expected:** Step 1: the header has `G4 P2` (the default). Step 2: it has `G4 P5`. Step 3: the command fails, and the error says `options.air_seconds.value must be at most 60`.
- [ ] Pass

### UAT-PST-21 A machine sets a post option

- **Preconditions:** The `flipside` project copied with its `posts`, `machines` and `tools` folders. Add to `posts/linuxcnc-4x.post.toml` the option and the `header` block from UAT-PST-20 (without a `value`). In `machines/router-4x.machine.toml` add at the end:

  ```toml
  [post_overrides]
  "options.air_seconds.value" = 7
  ```
- **Steps:**
  1. Run `fluut post flipside.fluut --post shop/linuxcnc-4x -o out.ngc`.
  2. Post the same project with `--post fluut/linuxcnc-4x`.
- **Expected:** Step 1: the header has `G4 P7`. Step 2: the post is written without that line, and a warning `warning: post: post definition: 1 warning` whose next line says the option `air_seconds` is set by the machine but the post does not declare it, so it is ignored.
- [ ] Pass

### UAT-PST-22 How a program ends

- **Preconditions:** A copy of `boss` in a work folder. Make a folder `posts` beside it with `mine.post.toml`:

  ```toml
  format  = "fluut.post/1"
  id      = "user/mine"
  version = "1.0"
  extends = "fluut/gcode@1"
  ```
- **Steps:**
  1. Run `fluut post boss.fluut --post user/mine -o out.nc` and look at the last line.
  2. Add `[blocks.program_end]` and `lines = ["M2"]` to the post and run it again.
  3. Change `lines = ["M2"]` to `mode = "noop"` and run it again.
  4. Change `mode = "noop"` to `mode = "remove"` and run it again.
- **Expected:** Step 1: the last line is `M30`. Step 2: the last line is `M2`, and there is no `M30`. Step 3: the last line is `M5`: the program has no end code. Step 4: the command fails, no file is written, and the error says that the block `program_end` is required and how to declare it.
- [ ] Pass

### UAT-PST-23 Percent lines and a program number

- **Preconditions:** The work folder of UAT-PST-22. Replace what you added to `mine.post.toml` with:

  ```toml
  [program]
  percent = true

  [options.o_number]
  type    = "number"
  default = 0
  min     = 0
  help    = "Program number."
  value   = 1234

  [blocks.program_start]
  lines = ["(MY SHOP)"]

  [line_numbering]
  enabled = true
  ```
- **Steps:**
  1. Run `fluut post boss.fluut --post user/mine -o out.nc` and look at the first and last lines.
  2. Change `value = 1234` to `value = 0` and run it again.
- **Expected:** Step 1: the file starts with `%`, `O1234`, `N10 (MY SHOP)`, then the `(FluutCAM …)` comments; it ends with a numbered `M30` line, then `%`. The `%` and `O1234` lines have no line number. Step 2: there is no `O` line; the file starts with `%`, then `N10 (MY SHOP)`.
- [ ] Pass

### UAT-PST-24 The tool length method of a post

- **Preconditions:** A copy of `holes` in a work folder (it has two tools). Make a folder `posts` beside it with `mine.post.toml`:

  ```toml
  format  = "fluut.post/1"
  id      = "user/mine"
  version = "1.0"
  extends = "fluut/gcode@1"

  [blocks.tool_length]
  lines = ["G43 H[T]"]
  ```
- **Steps:**
  1. Run `fluut post holes.fluut --post user/mine -o out.nc` and look at the lines after `T1 M6` and `T2 M6`.
  2. Run `fluut post holes.fluut --post fluut/linuxcnc -o out.ngc` and compare.
  3. Replace the `[blocks.tool_length]` table with `[tool_length]` and `method = "g43_1"`, and post with `user/mine` again.
  4. Add to the end of the project's machine file, `machines/router.machine.toml`, a `[tool_changer]` table with `style = "m6_touch_off"`, and post again.
  5. Change `"g43_1"` to `"none"` and post again.
  6. Add back the `[blocks.tool_length]` table from the preconditions and post again.
- **Expected:** Step 1: `G43 H1` follows `T1 M6`, and `G43 H2` follows `T2 M6`. Step 2: the same two lines. Step 3: the warning `post definition: 1 warning` says that `m6_tool_table` is not offered, since the controller has no tool table; the machine changes tools with `m6_tool_table` (from the generic router it extends), so the command fails and writes nothing: the error says the post cannot write `m6_tool_table` and lists `one_file_per_tool, pause, m6_touch_off`. Step 4: the same warning; the program is written with `T2 M6` and no `G43` line. Step 5: the same as step 4. Step 6: the command fails, and the error says `blocks.tool_length writes a length code, but tool_length.method = "none"`.
- [ ] Pass

### UAT-PST-25 One file per tool

- **Preconditions:** A copy of `holes` in a work folder (two tools). Its project machine is `shop/router@1`, from `machines/router.machine.toml`: the generic 3-axis router with a spindle that turns down to 1000 rev/min. Add to the end of that file:

  ```toml
  [tool_changer]
  style = "one_file_per_tool"
  ```
- **Steps:**
  1. Run `fluut post holes.fluut --post fluut/linuxcnc -o out.ngc`.
  2. Open `out.ngc` and `out.2.ngc`.
  3. Open the project in the window and post it with `fluut/linuxcnc` from the Post stage.
- **Expected:** Step 1: it writes `out.ngc` and `out.2.ngc`. Step 2: after the `(FluutCAM …)` comments, `out.ngc` has `(Tool 1 of 2: T1 12 mm flat)` and `(First tool)`, and `out.2.ngc` has `(Tool 2 of 2: T2 5 mm drill)` and `(Follows T1: 12 mm flat)`. Each has the header, `(Top)` and `G54`, its own toolpaths, and ends with `M30`; neither has `M6` or `G43`. Step 3: a folder dialog opens (UAT-PST-56); the status bar lists both files.
- [ ] Pass

### UAT-PST-26 One file with pauses

- **Preconditions:** The work folder of UAT-PST-25, with `style = "pause"` and `homed = true` above the first table of the machine file.
- **Steps:**
  1. Run `fluut post holes.fluut --post fluut/grbl -o out.gcode` and find the tool change.
  2. Add `reprobe_z = false` under `style` and run `fluut post holes.fluut --post fluut/linuxcnc -o out.ngc`.
  3. Change `reprobe_z = false` to `reprobe_z = true` and post with `fluut/linuxcnc` again.
- **Expected:** Step 1: one file. It starts its first tool with `(Tool T1: 12 mm flat)` and no stop. At the change: `M5`, `G53 G0 Z0`, `G91 G30 X0 Y0`, `G90`, `M0 (Change to T2: 5 mm drill)`, `M0 (Set Z zero for T2 in G54: 5 mm drill)`, then the spindle starts. Step 2: no `Set Z zero` line; `G43 H2` follows the `M0 (Change to T2 …)` line. Step 3: the `Set Z zero` stop is back and there is no `G43` line.
- [ ] Pass

### UAT-PST-27 M6 choices, and a choice the post cannot write

- **Preconditions:** The work folder of UAT-PST-25.
- **Steps:**
  1. Set `style = "m6_touch_off"` and post with `fluut/gcode`, then with `fluut/linuxcnc`.
  2. Set `style = "m6_tool_table"` and post with `fluut/linuxcnc`. Compare with the golden `crates/fluut-cli/tests/golden/holes-linuxcnc.ngc` (the program posted on the sample's own machine, which takes `m6_tool_table` from the generic router).
  3. Post with `fluut/grbl`.
  4. Remove the `style` line and post with `fluut/linuxcnc`.
- **Expected:** Step 1: both write `T2 M6`; `fluut/gcode` writes no `G43`, `fluut/linuxcnc` writes `G43 H2` after it (LinuxCNC keeps the touch off in its tool table). Step 2: the moves and codes are the same as the golden file; only the provenance comments differ. Step 3: the command fails and writes nothing; the error names Setup "Top", toolpath "Bore 22 mm", the style `m6_tool_table` and the post's choices `one_file_per_tool, pause`. Step 4: the machine takes `m6_tool_table` from the built-in machine it extends, so the program is the one of step 2.
- [ ] Pass

### UAT-PST-28 Park and machine moves in a post

- **Preconditions:** The work folder of UAT-PST-25 with `style = "pause"` and `homed = true` above the first table of the machine file. Make a folder `posts` with `mine.post.toml`:

  ```toml
  format  = "fluut.post/1"
  id      = "user/mine"
  version = "1.0"
  extends = "fluut/gcode@1"

  [park]
  method = "g28"
  ```
- **Steps:**
  1. Post with `--post user/mine` and find the tool change.
  2. Add `g28 = "homing"` under `method` and post again.
  3. Change the table to `method = "none"` (no `g28` line) and post again.
  4. Add `[machine_moves]` with `g53 = false` and post again.
  5. Set `method = "g30"` and `g30 = "none"`, and post again.
- **Expected:** Step 1: `G53 G0 Z0`, then `G91 G28 X0 Y0` and `G90`. Step 2: `G28 X Y` (G28 is homing on this controller). Step 3: no park line, and the warning `parks left out: 1 park in 1 toolpath`. Step 4: the retract is `G0 Z` and the toolpaths' highest safe Z, with the warning `safe retracts in work coordinates: 1 retract in 1 toolpath`. Step 5: the command fails: `park.method = "g30": park.g30 says G30 does not go to a stored position on this controller`.
- [ ] Pass

### UAT-PST-29 A touch plate re-probe

- **Preconditions:** The work folder of UAT-PST-25. In the machine file, write `homed = true` above the first table, set the `[tool_changer]` table to `style = "pause"` and `z_probe = "touch_plate"`, and add:

  ```toml
  [touch_plate]
  position   = [-20, -20]
  thickness  = 12.7
  probe_feed = 60
  max_depth  = 50
  ```
- **Steps:**
  1. Run `fluut post holes.fluut --post fluut/linuxcnc -o out.ngc` and find the tool change.
  2. Post with `fluut/grbl -o out.gcode`.
  3. Post with `fluut/gcode -o out.nc`.
  4. Remove the `[touch_plate]` table and post with `fluut/linuxcnc`.
- **Expected:** Step 1: after `M0 (Change to T2: 5 mm drill)`: `G53 G0 Z0`, `G0 X-20 Y-20`, `G91 G38.2 Z-50 F60`, `G90`, `G10 L20 P0 Z12.7` and `G0 Z10`, then the spindle starts; no `Set Z zero` stop and no `G43` line. Step 2: the same six lines. Step 3: the stop `M0 (Set Z zero for T2 in G54: 5 mm drill)` instead of the cycle, and the warning `touch plate re-probes written as stops: 1 re-probe in 1 toolpath`. Step 4: the command fails and writes nothing: the error `project.machine.unknown` says the project's machine `shop/router@1` cannot be loaded, since `z_probe = "touch_plate"` needs a `[touch_plate]` table.
- [ ] Pass

### UAT-PST-30 Park at program end

- **Preconditions:** The work folder of UAT-PST-25, with `style = "m6_tool_table"` and `homed = true` above the first table of the machine file, and the `posts` folder of UAT-PST-28.
- **Steps:**
  1. Post with `fluut/linuxcnc` and look at the end of the program.
  2. Add a `[park]` table with `at_end = true` to the machine file and post again.
  3. Set `style = "one_file_per_tool"` and post again; look at the end of both files.
  4. Post with `user/mine` from UAT-PST-28 with `method = "none"`.
- **Expected:** Step 1: `M5` then `M30`, with no park. Step 2: `M5`, `G53 G0 Z0`, `G91 G30 X0 Y0`, `G90`, `M30`. Step 3: both files end so. Step 4: no park line, and the warning `parks left out` names the end of the program.
- [ ] Pass

### UAT-PST-31 A code the controller does not accept stops the post

- **Preconditions:** A copy of `boss` in a work folder. Make a folder `posts` beside it with `mine.post.toml`, a post for a LinuxCNC controller that does not take `G40`:

  ```toml
  format  = "fluut.post/1"
  id      = "user/mine"
  version = "1.0"
  extends = "fluut/linuxcnc@1"

  [dialect]
  remove_g_codes = ["G40"]

  [blocks.toolpath_start]
  mode  = "append"
  lines = ["G40"]
  ```
- **Steps:**
  1. Run `fluut post boss.fluut --post user/mine -o out.nc` and look at the exit status and the folder.
  2. Open `boss.fluut` in the window, choose `user/mine` in the Post stage's list and click **Post**; confirm the save dialog. Click the row in the window that opens.
  3. Delete the `[dialect]` section and its line, and run step 1 again.
- **Expected:** Step 1: exit status 1, no `out.nc`, and one error, `error post.dialect: cannot post: the controller does not accept G40: it is not in the post's dialect.g_codes (N lines)`, where N is one more than the number of toolpaths. Below it, one line each: first `The program: line 7: G17 G40 G49 G80 G90 G91.1 G94 G97` (LinuxCNC's own header), then `Setup "Top", toolpath "…": line …: G40` for each toolpath, ten at most, then `and … more lines` if there are more. Step 2: no file is written; the status bar shows `Failed: cannot post: the controller does not accept G40: …`, and a **Cannot post** window has one row, which opens to the same lines. **Close** closes it. Step 3: exit status 0, and `out.nc` has the line `G40` at the start of each toolpath.
- [ ] Pass

### UAT-PST-32 A work offset, or a code another key declares

- **Preconditions:** A copy of `boss` in a work folder. In `boss.fluut`, add `work_offset = "G59.1"` under `kind     = "three_axis"`. Grbl has no M6, so give the project a machine it can post for: make a folder `machines` beside it with `files.machine.toml`:

  ```toml
  format  = "fluut.machine/1"
  id      = "shop/files"
  version = "1.0"
  extends = "fluut/generic-3axis-router@1"

  [tool_changer]
  style = "one_file_per_tool"
  ```

  and in `boss.fluut` change `fluut/generic-3axis-router@1` to `shop/files@1`.
- **Steps:**
  1. Run `fluut post boss.fluut --post fluut/grbl -o out.gcode`.
  2. Run `fluut post boss.fluut --post fluut/linuxcnc -o out.ngc`.
  3. Open the project in the window, choose `fluut/grbl` and post.
  4. Make `posts/mine.post.toml` that extends `fluut/linuxcnc@1` with `[machine_moves]` `g53 = false` and `[blocks.footer]` `lines = ["G53 G0 Z0"]`, and post with `--post user/mine`.
- **Expected:** Step 1: exit status 1, no file, and the error `error post.emit: Setup "Top": cannot post: the work offset "G59.1" is not one this post can write (it offers: G54, G55, G56, G57, G58, G59); choose one of them for the Setup` (Grbl has `G54` to `G59` only). Step 2: exit status 0; the program has `G59.1` after `(Top)`. Step 3: no file is written; the status bar shows the error of step 1. Step 4: exit status 1; the error says `the post does not declare machine-coordinate moves (machine_moves.g53), so the controller does not accept G53`.
- [ ] Pass

### UAT-PST-33 Numbered work offsets in a post of your own

- **Preconditions:** A copy of `boss` in a work folder, with `posts/mine.post.toml`:

  ```toml
  format  = "fluut.post/1"
  id      = "user/mine"
  version = "1.0"
  extends = "fluut/linuxcnc@1"

  [work_offsets]
  numbered = [{ prefix = "G54.1 P", first = 1, last = 20 }]
  ```

  In `boss.fluut`, add `work_offset = "g54.1p7"` under `kind     = "three_axis"`.
- **Steps:**
  1. Run `fluut post boss.fluut --post user/mine -o out.ngc`.
  2. Run `fluut post boss.fluut --post fluut/linuxcnc -o out2.ngc`.
  3. Change the offset to `"G54.1 P21"` and run step 1 again.
  4. Open the project in the window, choose `user/mine` in the Post stage's list, select the Setup and open its **Work offset** list.
- **Expected:** Step 1: exit status 0; the program has `G54.1 P7`, in the post's form, after `(Top)`. Step 2: exit status 1, no file, and the error says `the work offset "g54.1p7" is not one this post can write (it offers: G54, G55, G56, G57, G58, G59, G59.1, G59.2, G59.3)`. Step 3: exit status 1; the error lists `… G59.3, G54.1 P1 to G54.1 P20`. Step 4: the list holds `G54` to `G59.3`, then `G54.1 P1` to `G54.1 P20`.
- [ ] Pass

### UAT-PST-34 A canned cycle keeps the toolpath's links between holes

- **Preconditions:** A copy of `holes` in a work folder. Its drill toolpath "Drill 5 mm" has `retract_mode = "feed"`.
- **Steps:**
  1. Run `fluut post holes.fluut --post fluut/linuxcnc -o out.ngc`.
  2. In `holes.fluut`, change `retract_mode = "feed"` to `retract_mode = "retract"` and run step 1 again.
- **Expected:** Both steps: exit status 0 and no post warning. Step 1: after `(Drill 5 mm)` the first `G99 G83` line is followed by `Y35`: the cycle goes to the second hole at its R plane, as the toolpath does. Step 2: the first `G99 G83` line is followed by `G80`, `G0 X15 Y15 Z5`, `G0 Y35`, `G0 Z2` and a second `G99 G83` line: the tool rises to the retract height between the holes, as the toolpath does.
- [ ] Pass

### UAT-PST-35 An index turn the post cannot make stops the post

- **Preconditions:** A copy of `flipside` in a work folder. Its Setups "Top" and "Bottom" are indexed, at 0 and 180 degrees.
- **Steps:**
  1. Run `fluut post flipside.fluut --post fluut/linuxcnc -o out.ngc`.
  2. Run `fluut post flipside.fluut --post fluut/linuxcnc-4x -o out4.ngc`.
  3. In `flipside.fluut`, change the Setup "Bottom"'s `value = 180` to `value = 0` and run step 1 again.
  4. Undo step 3. Open the project in the window, choose `fluut/linuxcnc` in the Post stage's list and post.
- **Expected:** Step 1: exit status 1, no `out.ngc`, and the error says `Setup "Bottom": cannot post: the Setup is turned to A180, and the post fluut/linuxcnc has no A axis (its axes: X, Y, Z); choose a post with a rotary A axis`. Step 2: exit status 0, and `out4.ngc` has `G0 A0` and `G0 A180`. Step 3: exit status 0: no Setup needs a turn. Step 4: the status bar shows the error of step 1, and no file is written.
- [ ] Pass

### UAT-PST-36 Mist coolant and an optional stop on Grbl

- **Preconditions:** A copy of `block` in a work folder, with the `machines` folder and `shop/files` machine of UAT-PST-32 (Grbl has no M6). In `block.fluut`, change `fluut/generic-3axis-router@1` to `shop/files@1` and `coolant = "flood"` to `coolant = "mist"`, and add at the end of the file:

  ```toml
  [[setup.toolpath]]
  id   = "t9"
  name = "Look"
  type = "manual_nc"

    [setup.toolpath.passes]
    kind = "optional_stop"
  ```
- **Steps:**
  1. Run `fluut post block.fluut --post fluut/linuxcnc -o out.ngc`.
  2. Run `fluut post block.fluut --post fluut/grbl -o out.gcode`.
  3. Open the project in the window, choose `fluut/grbl` in the Post stage's list and post.
- **Expected:** Step 1: exit status 0 and no post warning; `out.ngc` has `M7` after the spindle start of "Pocket", and `M1` near the end. Step 2: exit status 0; `out.gcode` has no `M7` and no `M1`, and has `M0` where `out.ngc` has `M1`. The command prints `warning: post: coolant left out: 1 time in 1 toolpath`, then `Setup "Top", toolpath "Pocket": 1 time; the controller has no mist coolant (coolant.kinds)`, and `warning: post: optional stops written as stops: 1 stop in 1 toolpath`, then a line for "Look" that ends `(optional_stop.method = "stop")`. Step 3: the status bar says `with 2 warnings` (two kinds), and the **Post warnings** window has those two rows.
- [ ] Pass

### UAT-PST-37 A spindle start delay for one machine

- **Preconditions:** The `flipside` project copied with its `posts`, `machines` and `tools` folders. In `machines/router-4x.machine.toml` add at the end:

  ```toml
  [post_overrides]
  "options.spindle_start_delay.value" = 3
  ```
- **Steps:**
  1. Run `fluut post flipside.fluut --post fluut/linuxcnc-4x -o out.ngc`.
  2. Change `3` to `-1` and run step 1 again.
- **Expected:** Step 1: exit status 0 and no post warning; the line after each `S… M3` is `G4 P3`. Step 2: the command fails, and the error says `options.spindle_start_delay.value must be at least 0`.
- [ ] Pass

### UAT-PST-38 Controller limits in a post of your own

- **Preconditions:** A copy of `shaft` in a work folder, with its folders. In `shaft.fluut`, in the toolpath "Check the part", change `kind = "stop"` to `kind = "dwell"` and its `text` line to `dwell_s = 400`. Make `posts/limits.post.toml`:

  ```toml
  format  = "fluut.post/1"
  id      = "user/limits"
  version = "1.0"
  extends = "fluut/linuxcnc-4x@1"

  [dwell]
  max = 327.67

  [spindle]
  max_rpm = 10000

  [feed]
  max = 500

  [blocks.manual_nc]
  mode         = "patch"
  replace_line = { dwell = "G4 P[DWELL_MS]" }
  ```
- **Steps:**
  1. Run `fluut post shaft.fluut --post user/limits -o out.ngc`.
- **Expected:** Exit status 0. The program has `G4 P327670` for the dwell, no `S` above `S10000`, and no `F` above `F500` on a line or arc move (the cuts between `G93` and `G94` have times, not feeds). The command prints a warning row for each kind, `warning: post: spindle speeds clamped: 4 speeds in 4 toolpaths`, `warning: post: feeds clamped: … moves in 3 toolpaths` and `warning: post: dwells clamped: 1 dwell in 1 toolpath`, each with lines that name the limit, such as `the controller's highest feed is 500 mm/min (feed.max)`.
- [ ] Pass

### UAT-PST-39 A spindle you switch by hand

- **Preconditions:** A copy of `boss` in a work folder, with `posts/hand.post.toml`:

  ```toml
  format  = "fluut.post/1"
  id      = "user/hand"
  version = "1.0"
  extends = "fluut/linuxcnc@1"

  [spindle]
  controlled = false

  [blocks.spindle_prompt]
  lines = [
    { when = "state.spindle_on", line = "M0 (Start the spindle: [S])" },
    { when = "!state.spindle_on", line = "M0 (Stop the spindle)" },
  ]
  ```
- **Steps:**
  1. Run `fluut post boss.fluut --post user/hand -o out.ngc`.
  2. Delete the `[blocks.spindle_prompt]` table and run step 1 again.
- **Expected:** Step 1: exit status 0 and no post warning; no `M3` and no `M5`; `M0 (Start the spindle: S18000)` before the first move of the toolpath and `M0 (Stop the spindle)` before the end. Step 2: exit status 0; no `M3`, no `M5` and no spindle stop; the command prints `warning: post: spindle starts and stops left out: 2 starts and stops in 1 toolpath`.
- [ ] Pass

### UAT-PST-40 A long name on Grbl

- **Preconditions:** A copy of `boss` in a work folder, with the `machines` folder and `shop/files` machine of UAT-PST-32 (Grbl has no M6), and `fluut/generic-3axis-router@1` changed to `shop/files@1` in `boss.fluut`. In `boss.fluut`, change `name = "Profile outside"` to `name = "Profile outside of the boss, two passes down to the table and a finishing pass of half a millimetre"`.
- **Steps:**
  1. Run `fluut post boss.fluut --post fluut/grbl -o out.gcode` and open `out.gcode` in a text editor.
  2. Run `fluut post boss.fluut --post fluut/linuxcnc -o out.ngc`.
  3. Open the project in the window, choose `fluut/grbl` in the Post stage's list and post.
- **Expected:** Step 1: exit status 0. No line of `out.gcode` is longer than 80 characters. The lines at the top have `(Post hash:)` and, on the next line, `(sha256:…)`. The toolpath's comment is `(Profile outside of the boss, two passes down to the table and a finishing pass)` cut to 80 characters with its `)` kept. The command prints `warning: post: comments shortened: 1 comment in 1 toolpath` and a line that ends `the line is longer than the 80 characters the controller reads (output.max_line_length)`. Step 2: exit status 0 and no post warning: the whole name is in the comment, and the post hash is one line. Step 3: the status bar says `with 1 warning`, and the **Post warnings** window has the row "comments shortened".
- [ ] Pass

### UAT-PST-41 A line of codes too long stops the post

- **Preconditions:** A copy of `boss` in a work folder, with `posts/short.post.toml`:

  ```toml
  format  = "fluut.post/1"
  id      = "user/short"
  version = "1.0"
  extends = "fluut/linuxcnc@1"

  [output]
  max_line_length = 20
  ```
- **Steps:**
  1. Run `fluut post boss.fluut --post user/short -o out.ngc` and look at the folder.
  2. Change `20` to `60` and run step 1 again.
- **Expected:** Step 1: exit status 1, no `out.ngc`, and one error, `error post.dialect: cannot post: a line is longer than the 20 characters the controller reads (output.max_line_length), with its comments shortened or left out (2 lines)`, with the two lines below it: `The program: line 15: G17 G40 G49 G80 G90 G91.1 G94 G97` and `Setup "Top", toolpath "Profile outside": line …: G2 X48.5 Y30 I0 J-8.5`. Step 2: exit status 0 and no post warning; no line is longer than 60 characters, and the post's layers and its hash go on over more than one comment line at the top.
- [ ] Pass

### UAT-PST-42 Names with other characters and parentheses

- **Preconditions:** A copy of `boss` in a work folder. In `boss.fluut`, change `name = "Top"` (the Setup) to `name = "Oberseite (Spannung prüfen)"` and `name = "Profile outside"` to `name = "Kontur außen – 2 Durchgänge"`.
- **Steps:**
  1. Run `fluut post boss.fluut --post fluut/linuxcnc -o out.ngc` and open `out.ngc`.
  2. Change the toolpath's name to `Kontur 輪郭` and run step 1 again.
  3. Open the project of step 2 in the window and post with `fluut/linuxcnc`.
- **Expected:** Step 1: exit status 0. The program has `(Oberseite [Spannung prufen])` before `G54`, and `(Kontur aussen - 2 Durchgange)` before the toolpath's moves. The command prints `warning: post: characters replaced: 2 names and notes …`, with lines that end `the controller reads only some characters (output.characters = "ascii"), so the others are written with the nearest it reads`, and `warning: post: parentheses in comments written as brackets: 1 name or note`, with a line that ends `the controller does not nest comments (comments.nesting = false), so a parenthesis in the text would end the comment early`. Step 2: exit status 1, no file, and the error `error post.dialect: cannot post: the character `輪` is not one the controller reads (output.characters = "ascii"): rename what holds it, or give it a replacement in output.substitute_values (1 line)`, then `Setup "…", toolpath "Kontur 輪郭": line …: (Kontur 輪郭)`. Step 3: no file is written; the **Cannot post** window shows the same row.
- [ ] Pass

### UAT-PST-43 Comment forms in a post of your own

- **Preconditions:** A copy of `boss` in a work folder, with `posts/semi.post.toml`:

  ```toml
  format  = "fluut.post/1"
  id      = "user/semi"
  version = "1.0"
  extends = "fluut/linuxcnc@1"

  [comments]
  styles = ["semicolon"]
  ```
- **Steps:**
  1. Run `fluut post boss.fluut --post user/semi -o out.ngc`.
  2. Add to the post:

     ```toml
     [blocks.setup_start]
     lines = [";[SETUP_NAME]", "[WORK_OFFSET]"]

     [blocks.tool_change]
     mode         = "patch"
     replace_line = { comment = ";[TOOLNAME]" }

     [blocks.toolpath_start]
     lines = [";[TOOLPATH_NAME]"]
     ```

     and run step 1 again. Open `out.ngc`.
  3. Change `styles = ["semicolon"]` to `styles = ["colon_line", "semicolon"]`, change `";[SETUP_NAME]"` to `":[SETUP_NAME]"`, and run step 1 again.
- **Expected:** Step 1: exit status 1, no file, and the error says `the controller does not take comments in parentheses: comments.styles does not list "parentheses"`, listing lines such as `Setup "Top": line …: (Top)`. Step 2: exit status 0 and no post warning. The program starts `;FluutCAM …`, `;Project: Boss`, `;Post: user/semi`, and has `;Top`, `;6 mm flat` and `;Profile outside`; there is no `(` anywhere. Step 3: exit status 0; the lines at the top start with `:` (`:FluutCAM …`), and the Setup's line is `:Top`.
- [ ] Pass

### UAT-PST-44 Line numbers start again after the highest

- **Preconditions:** A copy of `boss` in a work folder, with `posts/numbers.post.toml`:

  ```toml
  format  = "fluut.post/1"
  id      = "user/numbers"
  version = "1.0"
  extends = "fluut/linuxcnc@1"

  [line_numbering]
  enabled   = true
  start     = 10
  increment = 10
  maximum   = 500
  ```
- **Steps:**
  1. Run `fluut post boss.fluut --post user/numbers -o out.ngc` and open `out.ngc`.
  2. Change `start = 10` to `start = 600` and run step 1 again.
- **Expected:** Step 1: exit status 0. The lines after the comments at the top are numbered `N10`, `N20`, …; after `N500` the next line is `N10`. The comment lines at the top have no number. The command prints `warning: post: line numbers restarted: … times`, with lines that end `the controller's highest line number is 500 (line_numbering.maximum)`. Step 2: the command fails, and the error says `line_numbering.start must be <= line_numbering.maximum`.
- [ ] Pass

### UAT-PST-45 A machine chooses the path control

- **Preconditions:** A copy of `boss` in a work folder. Make a folder `machines` beside it with `blend.machine.toml`:

  ```toml
  format  = "fluut.machine/1"
  id      = "shop/blend"
  version = "1.0"
  extends = "fluut/generic-3axis-router@1"

  [tool_changer]
  style = "one_file_per_tool"

  [post_overrides]
  "options.path_control.value" = "exact_stop"
  ```

  In `boss.fluut`, change the machine `fluut/generic-3axis-router@1` to `shop/blend@1`.
- **Steps:**
  1. Run `fluut post boss.fluut --post fluut/linuxcnc -o out.ngc` and open `out.ngc`.
  2. In the machine, change `"exact_stop"` to `"blend"`, add the line `"options.blend_tolerance.value" = 0.05`, and run step 1 again.
  3. Change `"blend"` to `"none"` and run step 1 again.
  4. Change `"none"` to `"fast"` and run step 1 again.
  5. Change `"fast"` back to `"blend"`. Open `boss.fluut` in the window, open the **Machines** window, change the machine's name and save it. Then look at the machine file.
- **Expected:** Step 1: `G61.1` is on the line after `G17 G40 G49 G80 G90 G91.1 G94 G97`, and there is no `G64`. Step 2: that line is `G64 P0.05`. Step 3: the program has neither. None of these steps gives a post warning. Step 4: the command fails, and the error says `options.path_control.value must be one of none, exact_stop, blend`. Step 5: the file still has both lines under `[post_overrides]`.
- [ ] Pass

### UAT-PST-46 Path control the controller does not have

- **Preconditions:** UAT-PST-45 done, with the machine's options `"blend"` and `0.05`.
- **Steps:**
  1. Run `fluut post boss.fluut --post fluut/grbl -o out.gcode` and open `out.gcode`.
  2. Post the project with `fluut/grbl` in the window, and click the row in the **Post warnings** window.
  3. Make a folder `posts` with `noblend.post.toml`, and post with `--post user/noblend`:

     ```toml
     format  = "fluut.post/1"
     id      = "user/noblend"
     version = "1.0"
     extends = "fluut/linuxcnc@1"

     [path_control]
     codes     = ["G61", "G64"]
     tolerance = "none"
     ```
  4. Change the machine's option to `"exact_stop"` and run step 3 again.
- **Expected:** Step 1: exit status 0, no `G61` or `G64` in the program, and the warning `warning: post: path control left out: 1 time`, with a line that says `the controller has no blending (path_control.codes does not list G64)`. Step 2: the window has the row "path control left out: 1 time", and it opens to the same reason. Step 3: the line after `G17 G40 G49 G80 G90 G91.1 G94 G97` is `G64` alone, and the warning is `blend tolerance left out: 1 time`, with a line that names the 0.05 mm asked for. Step 4: that line is `G61`, with no post warning.
- [ ] Pass

### UAT-PST-47 Arcs with a radius, split at the controller's limit

- **Preconditions:** A copy of `boss` in a work folder, with `posts/radius.post.toml`:

  ```toml
  format  = "fluut.post/1"
  id      = "user/radius"
  version = "1.0"
  extends = "fluut/linuxcnc@1"

  [arcs]
  centre_mode   = "r"
  max_sweep_deg = { r = 90 }
  ```
- **Steps:**
  1. Run `fluut post boss.fluut --post fluut/linuxcnc -o ij.ngc`, then `fluut post boss.fluut --post user/radius -o r.ngc`. Compare the two programs, in a G-code viewer if you have one.
  2. Change `r = 90` to `r = 270` and post with `user/radius` again.
  3. Change it back to `r = 90`, and `"r"` to `"ijk_absolute"`, and post again.
- **Expected:** Step 1: no post warning. Every `G2` and `G3` line of `r.ngc` has an `R` word and no `I` or `J`, none turns more than 90 degrees, and both programs draw the same path. Step 2: the command fails, and the error says `arcs.max_sweep_deg.r must be 0 to 180`. Step 3: the command fails, and the error says `arcs.centre_mode = "ijk_absolute" needs a sweep limit`.
- [ ] Pass

### UAT-PST-48 The arc form as an option

- **Preconditions:** A copy of `boss` in a work folder, with `posts/absolute.post.toml`:

  ```toml
  format  = "fluut.post/1"
  id      = "user/absolute"
  version = "1.0"
  extends = "fluut/linuxcnc@1"

  [arcs]
  max_sweep_deg = { ijk_absolute = 360 }

  [options.arc_form]
  type    = "choice"
  choices = ["ijk_incremental", "ijk_absolute"]
  default = "ijk_incremental"
  help    = "As the controller is set."

  [blocks.header]
  mode  = "append"
  lines = [{ when = "option.arc_form == 'ijk_absolute'", line = "G90.1" }]

  [dialect]
  add_g_codes = ["G90.1"]
  ```
- **Steps:**
  1. Run `fluut post boss.fluut --post user/absolute -o inc.ngc`.
  2. Add `value = "ijk_absolute"` under `help` and post to `abs.ngc`.
  3. Open `abs.ngc` in LinuxCNC's preview (AXIS), if you have it, and compare it with `inc.ngc`.
- **Expected:** Step 1: `I` and `J` are measured from each arc's start, as with `fluut/linuxcnc`, and there is no `G90.1`. Step 2: `G90.1` is in the header, and `I` and `J` are the coordinates of each arc's centre: all the arcs about one centre have the same `I` and `J`. Step 3: both draw the same path.
- [ ] Pass

### UAT-PST-49 An arc the radius form cannot write

- **Preconditions:** UAT-PST-47 done, with `centre_mode = "r"` and `r = 90`. Add to the post:

  ```toml
  [words.R]
  decimals = 0
  scale    = 0.01
  ```

  This writes each radius in whole hundreds, so every radius is written as 0.
- **Steps:**
  1. Post `boss` with `user/radius`.
- **Expected:** Exit status 1 and no file. The error names the Setup and the toolpath, and says that an arc in the R form is further from the toolpath than its tolerance, however it is split.
- [ ] Pass

### UAT-PST-50 An index turn with a clamp, on a left-hand axis

- **Preconditions:** A copy of the `flipside` example. In `machines/router-4x.machine.toml`, add these lines after `continuous  = true`:

  ```toml
  direction = "left_hand"
  clamp     = "M64 P0"
  unclamp   = "M65 P0"
  ```
- **Steps:**
  1. Run `fluut post flipside.fluut --post fluut/linuxcnc-4x -o left.ngc` and open `left.ngc` in a text editor.
  2. Change the codes to `M10` and `M11` and post again.
- **Expected:** Step 1: the turn of Setup "Top" is `M65 P0`, `G0 A0`, `M64 P0`; that of "Bottom" is a rise (`G0 Z…`), then `M65 P0`, `G0 A-180`, `M64 P0`. Step 2: exit status 1 and no file; the errors say that the controller does not accept `M10` and `M11`, and name the Setup and the line of each.
- [ ] Pass

### UAT-PST-51 The clamp in rotary toolpaths

- **Preconditions:** A copy of the `shaft` example, with the three lines of UAT-PST-50 in its machine file.
- **Steps:**
  1. Run `fluut post shaft.fluut --post fluut/linuxcnc-4x -o turn.ngc` and open `turn.ngc` in a text editor.
  2. Take out the `direction` line and post to `right.ngc`. Compare the two files.
  3. In the window, open the project and look at "Large diameter" with **Machine axes** off and on, and simulate, with and without the `direction` line.
- **Expected:** Step 1: "Rotary rough", "Large diameter" and "Small diameter" each have one `M65 P0` before their first move and one `M64 P0` after their last. "Square finish" has `M65 P0`, a `G0` with a new A, `M64 P0` before each cut, and no `G1` between an `M65` and an `M64`. `T2 M6` comes after an `M64 P0`. Step 2: the A values have opposite signs, and nothing else differs but the post hash. Step 3: the drawings and the simulation are the same.
- [ ] Pass

### UAT-PST-52 Files that each turn the part themselves

- **Preconditions:** UAT-PST-50 done with the `M64`/`M65` codes. In the machine file, set `style = "one_file_per_tool"` in `[tool_changer]`, and let "Bottom" have toolpaths with two different tools (add one in the window if it has not).
- **Steps:**
  1. Post with `fluut/linuxcnc-4x` and open each file.
  2. On the machine, with no tool fitted and the part out, run the last file on its own.
- **Expected:** Step 1: each file of "Bottom" has, after its work offset, a rise to a `Z` above the part, then `M65 P0`, `G0 A-180`, `M64 P0`, before the spindle starts. Every file that turns A ends with the axis clamped. Step 2: the axis is let go, turns to the Setup's angle and is clamped again, and the part is turned the way the window shows "Bottom".
- [ ] Pass

### UAT-PST-53 The machine's post, and a post of the project

- **Preconditions:** A copy of `block` open and calculated.
- **Steps:**
  1. Open the **Post** stage and look at the list of posts. Hover it.
  2. Choose `fluut/grbl`. Look at the list, the title bar and the tooltip of **Undo**.
  3. Save, close the project and open it again. Look at the list, and open `block.fluut` in a text editor.
  4. Choose the first entry of the list, save, and look at the file again.
- **Expected:** Step 1: the list shows `fluut/gcode (the machine's)`, and the tooltip says that the program is written for the machine's post. Step 2: the list shows `fluut/grbl`, the project has unsaved changes and **Undo** names "Choose post". Step 3: the list still shows `fluut/grbl`; the file has `post = "fluut/grbl@1"` after `machine` and the format `fluut.project/1.3`, or `1.4` when a toolpath picks something on the model. Step 4: the list shows the machine's post, and the file has no `post` line and its old format.
- [ ] Pass

### UAT-PST-54 Another machine brings its own post

- **Preconditions:** A copy of `block` open, with `fluut/grbl` chosen.
- **Steps:**
  1. In **Project machine** on the title bar, choose the generic router with a rotary axis. Look at the list of posts.
  2. Click **Undo** once.
- **Expected:** Step 1: the list shows `fluut/linuxcnc-4x (the machine's)`. Step 2: the old machine is back, and so is `fluut/grbl`.
- [ ] Pass

### UAT-PST-55 The command line uses the same post

- **Preconditions:** Two copies of `block`: one as it is, and one saved with `fluut/grbl` chosen.
- **Steps:**
  1. Run `fluut post block.fluut -o a.nc` in each.
  2. Run `fluut post block.fluut --post fluut/linuxcnc -o b.ngc` in the second.
- **Expected:** Step 1: the first prints `post fluut/gcode@1 (the machine's)`, the second `post fluut/grbl@1 (chosen in the project)`, and the line `(Post: …)` of each program says the same. Step 2: `b.ngc` is written with `fluut/linuxcnc`, and the project file is not changed.
- [ ] Pass

### UAT-PST-56 Several files go to a folder

- **Preconditions:** A copy of `holes` open, on a machine that makes one file per tool: add `[tool_changer]` with `style = "one_file_per_tool"` to its `machines/router.machine.toml` before you open it. An empty folder `programs`.
- **Steps:**
  1. Click **Post** on the Post stage. Read the title of the dialog.
  2. Choose `programs`.
  3. Click **Post** again and cancel the dialog.
- **Expected:** Step 1: your system's folder dialog opens, not a save dialog, and its title says 2 files and `holes.nc`. Step 2: `programs` has `holes.nc` and `holes.2.nc`, and the status bar lists both. Step 3: nothing is written and the status bar says "Cancelled".
- [ ] Pass

### UAT-PST-57 Ask before files are replaced

- **Preconditions:** UAT-PST-56 done. Delete `holes.2.nc`, and note the time of `holes.nc`.
- **Steps:**
  1. Click **Post** and choose `programs`.
  2. Click **Cancel**. Look at the folder.
  3. Post again, click **Choose another place…** and choose another empty folder.
  4. Post to `programs` again and click **Replace**.
- **Expected:** Step 1: "Replace these files?" lists `holes.nc (replaces the file there)` and `holes.2.nc (new)`. Step 2: nothing has changed. Step 3: both files are in the other folder, with no question, and `programs` has not changed. Step 4: both files are in `programs`, with a new time.

![The files a program will replace](images/post-replace.png)

- [ ] Pass

### UAT-PST-58 The post from every place

- **Preconditions:** A copy of `block` open.
- **Steps:**
  1. Select the Setup. In the inspector, click **Post processor** and choose `fluut/grbl`.
  2. Right-click the Setup in the Browser, open **Post processor** and look at the entries. Do the same on empty space in the viewport.
  3. Press **Ctrl+K**, type `post linux` and choose `fluut/linuxcnc`.
- **Expected:** Step 1: the Post stage shows `fluut/grbl` too. Step 2: the same posts, with `fluut/grbl` marked. Step 3: the palette has one row for each post; the Post stage then shows `fluut/linuxcnc`. Each choice is one undo step.
- [ ] Pass

### UAT-PST-59 LinuxCNC taps

- **Preconditions:** A copy of `holes` in a work folder. In `holes.fluut`, change `cycle        = "peck"` to `cycle        = "tap"` and add the line `pitch = 0.8` below it. Keep a copy of `machines/router.machine.toml` as it is.
- **Steps:**
  1. Run `fluut post holes.fluut --post fluut/linuxcnc -o out.ngc`.
  2. Add `[post_overrides]` with `"spindle.max_rpm" = 1000` to `machines/router.machine.toml` and run step 1 again.
  3. Replace that line with `"feed.max" = 2000` and run `fluut post holes.fluut --post fluut/linuxcnc -o other.ngc`.
  4. Put the machine file back. Run `fluut post holes.fluut --post fluut/gcode -o plain.nc`.
- **Expected:** Step 1: exit status 0 and no post warning. The drill starts with `S3000 M3`. After `(Drill 5 mm)` there are three lines `G99 G84 … F2400` (3000 rev/min times 0.8 mm), one for each hole, each followed by `G80`. Step 2: the warning "spindle speeds clamped"; the drill starts with `S1000 M3` and the taps have `F800`, so the thread is the same. Step 3: the command fails: `Setup "Top", toolpath "Drill 5 mm": cannot post: the tap needs a feed of 2400 mm/min (3000 rev/min at a pitch of 0.8 mm), above the 2000 mm/min the post allows (feed.max); choose a lower spindle speed`. `other.ngc` is not written. Step 4: the command fails with `error [Setup "Top", toolpath "Drill 5 mm"] param.drill.tap.post: the post cannot emit a tap cycle, and taps cannot be expanded`, and `plain.nc` is not written.
- [ ] Pass

### UAT-PST-60 Rigid tapping, chosen in the Machines window

- **Preconditions:** The changed `holes` of UAT-PST-59 open, with the machine file as it was.
- **Steps:**
  1. Open the Machines window and the machine `shop/router`. Choose the **Default post** `fluut/linuxcnc`. Under **Post options**, look at **Tapping** and its help.
  2. Choose **Rigid (G33.1)** and click **Save**. Close the window and post with `fluut/linuxcnc`.
- **Expected:** Step 1: the choices are **Floating holder (G84)**, the default, and **Rigid (G33.1)**; the help says that rigid tapping needs a spindle encoder. Step 2: the program has three lines `G33.1 Z-16.502 K0.8`, no `G84`, and a `G0` to the R plane over each hole before its line.
- [ ] Pass

### UAT-PST-61 The plane a drilling cycle returns to

- **Preconditions:** A copy of `holes` open, with `retract_mode = "feed"` changed to `"retract"` in `holes.fluut` before it is opened.
- **Steps:**
  1. Post with `fluut/linuxcnc`.
  2. In the Machines window, set the post option **Drilling cycles return to** of the machine to **The height before the cycle (G98)**. Save, and post to another file.
- **Expected:** Step 1: after `(Drill 5 mm)`, the first `G99 G83` line is followed by `G80` and by the moves to the next hole at `Z5`. Step 2: there is no `G0 Z2` before the first cycle, and the first line `G98 G83 Z-16.502 R2 Q4 F250` is followed by `Y35`: the cycle itself rises to `Z5` between the holes. The third hole starts at another height, so it has a cycle of its own, after moves at `Z5`.
- [ ] Pass

### UAT-PST-62 A post with its own cycle words

- **Preconditions:** The changed `holes` of UAT-PST-59, with the machine file as it was. Make a folder `posts` beside it with `pitch.post.toml`:

  ```toml
  format  = "fluut.post/1"
  id      = "shop/pitch"
  version = "1.0"
  name    = "Tap with a pitch word"
  extends = "fluut/gcode@1"

  [blocks.cycle_tap]
  lines = ["[CYCLE_RETURN] G84 [X] [Y] Z[CYCLE_Z] R[CYCLE_R] K[CYCLE_PITCH] Q[CYCLE_Q]"]
  ```

- **Steps:**
  1. Run `fluut post holes.fluut --post shop/pitch -o pitch.nc`.
  2. In the post, change `K[CYCLE_PITCH]` to `F[CYCLE_F]`, and add `[cycles]` with `tap_feed = "per_revolution"` at the end. Run step 1 again.
  3. Remove ` F[CYCLE_F]` and run step 1 again.
- **Expected:** Step 1: the first tap is `G99 G84 Z-16.502 R2 K0.8 Q19`, followed by `Y35`. Step 2: the line `G95` comes before `G99 G84 Z-16.502 R2 F0.8 Q19`, and `G94` after the `G80` that ends the cycle. Step 3: the command fails: the line with `[CYCLE_Z]` does not write `[CYCLE_PITCH]` or `[CYCLE_F]` or `[F]`.
- [ ] Pass

### UAT-PST-63 The command line names the Setup and the toolpath

- **Preconditions:** The changed `holes` of UAT-PST-59, with the machine file as it was.
- **Steps:**
  1. Run `fluut post holes.fluut --post fluut/gcode -o plain.nc`.
  2. Run `fluut calc` on the `block` reference project.
- **Expected:** Step 1: exit status 1 and no `plain.nc`. The error starts with `error [Setup "Top", toolpath "Drill 5 mm"] param.drill.tap.post:`; no line has `[t2]`. Step 2: the warnings start with `warning [Setup "Top", toolpath "Cut out"]`, and the list of toolpaths still gives each id and name.
- [ ] Pass

### UAT-PST-64 Grbl has no drilling cycle option

- **Preconditions:** A copy of `holes` in a work folder. At the end of `machines/router.machine.toml`, add:

  ```toml
  [tool_changer]
  style = "pause"

  [post_overrides]
  "options.cycle_return.value" = "initial"
  ```

- **Steps:**
  1. Run `fluut post holes.fluut --post fluut/grbl -o out.gcode`, then the same with `fluut/linuxcnc`.
  2. Open the project and the Machines window at `shop/router`. Choose `fluut/grbl@1` in **Default post** and look at **Post options**, then choose `fluut/linuxcnc@1`.
- **Expected:** Step 1: both programs are written. With Grbl there is a "post definition" warning: the option `cycle_return` is set by `shop/router@1.0`, but the post does not declare it. With LinuxCNC there is none, and the cycles have `G98`. Step 2: with Grbl there is no **Drilling cycles return to** row; with LinuxCNC it is there, with **The height before the cycle (G98)**.
- [ ] Pass

### UAT-PST-65 A rotary axis named B or C

- **Preconditions:** A copy of `flipside` in a work folder. In `machines/router-4x.machine.toml`, change `name        = "A"` to `name        = "B"`. In the folder `posts`, make `linuxcnc-b.post.toml`:

  ```toml
  format  = "fluut.post/1"
  id      = "shop/linuxcnc-b"
  version = "1.0"
  name    = "LinuxCNC with a B axis"
  extends = "fluut/linuxcnc@1"
  mixins  = ["fluut/mixin/rotary-b"]
  ```

- **Steps:**
  1. Run `fluut post flipside.fluut --post shop/linuxcnc-b -o b.ngc` and look for the index turns.
  2. Change the axis to `"C"` in the machine file and the mixin to `rotary-c` in the post, and run step 1 again with `-o c.ngc`.
- **Expected:** Step 1: the program has `G0 B0` and `G0 B180`, and no `A` word. Step 2: the same with `G0 C0` and `G0 C180`.
- [ ] Pass

### UAT-PST-66 A post without the machine's rotary axis

- **Preconditions:** The changed `flipside` of UAT-PST-65, with the machine's axis named `"B"` and the post as in step 1.
- **Steps:**
  1. Run `fluut post flipside.fluut --post fluut/linuxcnc-4x -o out.ngc`.
  2. Open the project in the window and choose `fluut/linuxcnc-4x` in the Post stage's list. Select the Setup "Top", then "Bottom", and look at the notes at the top of the inspector. Post.
  3. Choose `shop/linuxcnc-b` and look at "Bottom" again.
  4. In the Machines window, set **Turns about** of the axis to **Parallel to Y**, save, and post.
- **Expected:** Step 1: exit status 1 and no file: `Setup "Bottom": cannot post: the Setup is turned to B180, and the post fluut/linuxcnc-4x has no B axis (its axes: X, Y, Z, A); choose a post with a rotary B axis`. Step 2: "Bottom" says that the post `fluut/linuxcnc-4x` has no B axis and that posting with it is refused; "Top", at 0 degrees, says nothing. Posting fails with the message of step 1. Step 3: the note is gone. Step 4: posting fails: the rotary axis B of the machine turns about Y, and rotary Setups need one parallel to X. Nothing is written.
- [ ] Pass

### UAT-PST-67 The badge of an untested post

- **Preconditions:** A copy of the `block` example, open in the window.
- **Steps:**
  1. On the **Post** stage, look above the list of posts, point at the list, then open it and point at an entry.
  2. Press Ctrl+K and type `post grbl`.
  3. Open the Machines window and select a project machine, or make a copy of a built-in one. Look at **Default post**, open its list, and point at the line below.
  4. Run `fluut post block.fluut -o out.nc` on the command line.
  5. In the project's `posts` folder, make a post with `extends = "fluut/gcode@1"` and a table `[tested]` with `by = "tester"` and `with = "my router"`. Choose it on the Post stage.
- **Expected:** Step 1: "untested" in amber above the list and beside each built-in post. The tooltips say that no one has told us yet that the post's programs run on a machine, and ask for a report with the address of the issue list. Step 2: the row is "Post processor: fluut/grbl (untested)". Step 3: the list names each built-in post with "(untested)"; below it, "… is untested: please report how its programs run." or, for a post an interpreter has passed, "… has passed an interpreter in tests, not yet a machine: …", with the whole note as its tooltip. Step 4: the file is written, and a line starts with `note: programs of the post fluut/gcode pass`. Step 5: no badge above the list, nor beside that post.
- [ ] Pass

### UAT-PST-68 A program in inches

- **Preconditions:** A copy of the `block` example. In its folder `posts`, make `inch.post.toml`:

  ```toml
  format  = "fluut.post/1"
  id      = "shop/inch"
  version = "1.0"
  name    = "LinuxCNC, inches"
  extends = "fluut/linuxcnc@1"
  mixins  = ["fluut/mixin/inch"]
  ```

- **Steps:**
  1. Run `fluut post block.fluut --post fluut/linuxcnc -o mm.ngc` and `fluut post block.fluut --post shop/inch -o inch.ngc`, and compare the files.
  2. Open the project in the window, choose `shop/inch` on the **Post** stage, and add a manual NC item **Pass through** with the text `G21`. Post.
  3. Load `inch.ngc` in your controller's simulator.
- **Expected:** Step 1: `mm.ngc` has `G21` and `inch.ngc` has `G20` in its place. Both have the same moves; each X, Y, Z, I, J and F of `inch.ngc` is the one of `mm.ngc` divided by 25.4, positions with up to four decimals and feeds with two. Spindle speeds and dwells are the same. Step 2: nothing is written, and the **Cannot post** window says that `G21` sets the controller to mm, but the post writes inches. Step 3: the part has its right size.
- [ ] Pass

### UAT-PST-69 A rotary program cuts in inverse time

- **Preconditions:** A copy of the `shaft` example. If you can, a controller's simulator that shows the speed of the rotary axis, or the machine with no part and no tool near.
- **Steps:**
  1. Run `fluut post shaft.fluut --post fluut/linuxcnc-4x -o shaft.ngc` and open `shaft.ngc` in a text editor.
  2. Look at the cuts with an `A` word in "Rotary rough" and in "Small diameter", and at the lines before and after them.
  3. Open the project in the window, post it there with the same post, and compare the files.
  4. Run the program in the simulator, or on the machine above the work, and watch the A axis in "Small diameter".
- **Expected:** Step 1: the `Layers` line names `fluut/mixin/rotary-a@1.2` or later. Step 2: each row of `G1` lines with `A` comes after a `G93`, every one of them has its own `F`, and a `G94` follows. In "Small diameter" the lines are `G1 X… A… F119.3`. No `G1` without an `A` is between a `G93` and the next `G94`. The lines `T2 M6` and `M30` come after a `G94`. Step 3: the moves are the same. Step 4: the axis turns evenly at about 30 rev/min, and never jumps to its full speed.
- [ ] Pass

### UAT-PST-70 Degrees per minute stop the post where the axis is not alone

- **Preconditions:** A copy of the `shaft` example. Copy its `posts/linuxcnc-4x.post.toml` to `posts/degrees.post.toml`, change the `id` to `"shop/degrees"`, and add these lines at the end:

  ```toml
  [feed]
  rotary_method = "degrees"
  ```

- **Steps:**
  1. Run `fluut post shaft.fluut --post shop/degrees -o out.ngc`.
  2. Open the project in the window, choose `shop/degrees` on the **Post** stage and post.
  3. Turn off the toolpath "Small diameter" and post again.
- **Expected:** Step 1: exit status 1 and no file. The error names the Setup "Turn" and the toolpath "Small diameter", says that a cut turns the rotary axis and moves X, Y or Z at once, and says to set `feed.rotary_method = "inverse_time"`. Step 2: the **Cannot post** window says the same. Step 3: the program is written. Its cuts with `A` have no X, Y or Z word, and an `F` in degrees per minute; there is no `G93`.
- [ ] Pass

### UAT-PST-71 A feed as it is stops the post where the axis would turn too fast

- **Preconditions:** As UAT-PST-70, with the file `posts/as-is.post.toml`, the `id` `"shop/as-is"` and `rotary_method = "linear_only"`, as **Import post…** writes it for a wrapped post.
- **Steps:**
  1. Run `fluut post shaft.fluut --post shop/as-is -o out.ngc`.
  2. Change `linear_only` to `inverse_time` and run it again.
- **Expected:** Step 1: exit status 1 and no file. The error names the toolpath "Small diameter" and says that a cut would turn the axis at 1500 rev/min, where 29.84 rev/min is meant, and to set `feed.rotary_method = "inverse_time"`. Step 2: the program is written, with the moves of UAT-PST-69.
- [ ] Pass

### UAT-PST-72 Each file of a split program has its feed

- **Preconditions:** A project with two toolpaths, each with a plunge feed equal to its cut feed, and a post of your own, `shop/split`, that extends `fluut/linuxcnc` and sets `[output]` with `max_file_size = 600`.
- **Steps:**
  1. Run `fluut post project.fluut --post shop/split -o out.ngc`.
  2. Open every file the post wrote (`out.ngc`, `out.2.ngc` and so on).
- **Expected:** The program is in more than one file. In each file, the first line that cuts (`G1`, `G2` or `G3`) has an `F` word with the cut feed of its toolpath, though the file before ended at the same feed. The first moves also write `G0` or `G1` and every axis word that they move, and the spindle start (`M3`) comes before the first cut. Each file that ends for size ends with a rapid up to the clearance height, before `M5`. Each later file, after `M3`, goes with rapids over the start of its pass at that height and then down to it, before any `G1`. No file depends on what the file before set, or on where the operator left the tool.
- [ ] Pass

### UAT-PST-73 The status bar names the Setup and the toolpath of a post error, and lists them all

- **Preconditions:** The changed `holes` of UAT-PST-59, with a second drill toolpath "Drill 6 mm" in the Setup "Top" that also taps, so that two toolpaths have an error.
- **Steps:**
  1. In the window, open the project, go to **Post**, choose `fluut/gcode` and click **Post**.
  2. Read the status bar, then click it.
  3. Click **Close** in the window that opens.
- **Expected:** Step 1: no file is written and the status bar turns red. It says `Failed: Setup "Top", toolpath "Drill 5 mm": the post cannot emit a tap cycle, and taps cannot be expanded (and 1 more: click to list them)`. Step 2: an **Errors** window lists both errors, each with its Setup and toolpath: one for "Drill 5 mm" and one for "Drill 6 mm". Step 3: the window closes. With one error only, the status bar names its toolpath and has no "and … more".
- [ ] Pass

---

## The Posts window

Tests of **Posts** on the Library tab (UAT-PST-74 to 80). Work on a copy of `flipside` (its `posts/linuxcnc-4x.post.toml` is the project's post `shop/linuxcnc-4x`, "LinuxCNC, 4 axes"). Start FluutCAM with the environment variable `FLUUT_DATA_DIR` set to an empty folder, `userdata`, so the user folder is `userdata`. See [Machines and posts](Machines-and-Posts#the-posts-window).

### UAT-PST-74 The list of posts

- **Preconditions:** `flipside.fluut` open.
- **Steps:**
  1. Click **Posts** on the Library tab.
  2. Read the list, and the details of each of "RS-274/NGC G-code" and the project's "LinuxCNC, 4 axes" (`shop/linuxcnc-4x@1`).
- **Expected:** The list has the built-in posts ([Machines and posts](Machines-and-Posts#built-in-posts): `fluut/centroid`, `fluut/fluidnc`, `fluut/gcode`, `fluut/grbl`, `fluut/grblhal` and so on, the 4-axis ones too) and the project's post, each with its id and layer (`· Built-in`, `· Project`), its version (for example "Version 1.10"), "Axes: X Y Z" (and "Axes: X Y Z A" for the rotary posts) and the amber word **untested** for the posts no one has run. Mixins (`fluut/mixin/…`) are not listed.
- [ ] Pass

### UAT-PST-75 A built-in post is read-only and copied

- **Preconditions:** UAT-PST-74 done.
- **Steps:**
  1. Click "RS-274/NGC G-code". Look for **Delete post**, **Open in text editor** and the box for the name.
  2. Click **Make a copy to edit**.
  3. Open the copy in a text editor.
- **Expected:** Step 1: the details say "Built-in posts cannot be changed. Make a copy to change it."; there is no **Delete post**, **Open in text editor** or name box. Step 2: the note says "Made user/gcode-copy in posts/gcode-copy.post.toml."; the file is in the project's `posts` folder; "Copy of RS-274/NGC G-code" (`user/gcode-copy@1 · Project`) is in the list, selected, with version 1.0. **Make a copy in the user folder** puts the copy in `userdata/posts`. Step 3: the file has the built-in post's text with the new id, name and version, and its `[tested]` table says `by = "none"`; the Post stage's list now offers the copy too.
- [ ] Pass

### UAT-PST-76 Copy between the project and the user folder

- **Preconditions:** `flipside.fluut` open, the Posts window open.
- **Steps:**
  1. Click "LinuxCNC, 4 axes" (the project's, `· Project`) and click **Copy to the user folder**.
  2. Click **Copy to the project** on the copy.
- **Expected:** Step 1: `userdata/posts/linuxcnc-4x-copy.post.toml` exists; "Copy of LinuxCNC, 4 axes" (`user/linuxcnc-4x-copy@1 · User folder`) is in the list. Step 2: the project's `posts` folder gains `linuxcnc-4x-copy-copy.post.toml`.
- [ ] Pass

### UAT-PST-77 Rename a post

- **Preconditions:** `flipside.fluut` open, the Posts window open.
- **Steps:**
  1. Click the project's "LinuxCNC, 4 axes". Look at **Rename**.
  2. Type `Shop four axes` in **Post name** and click **Rename**.
  3. Open `posts/linuxcnc-4x.post.toml`.
- **Expected:** Step 1: **Rename** is greyed out until the name changes, and the window says the id stays `shop/linuxcnc-4x`. Step 2: "Renamed to Shop four axes."; the list shows the new name. Step 3: only the `name` line changed; comments and `id` are as before, and a machine that names `shop/linuxcnc-4x@1` still finds it.
- [ ] Pass

### UAT-PST-78 Open in the text editor and Reload

- **Preconditions:** UAT-PST-77 done.
- **Steps:**
  1. Click **Open in text editor**.
  2. In the editor change `name` to `Edited outside` and save.
  3. In FluutCAM click **Reload**.
- **Expected:** Step 1: your system's text editor opens `linuxcnc-4x.post.toml`; the note says "Opened linuxcnc-4x.post.toml. Choose Reload after you save it." Step 3: the list shows "Edited outside". **Open in text editor** and **Delete post** are not offered for a built-in post.
- [ ] Pass

### UAT-PST-79 Delete a post

- **Preconditions:** UAT-PST-76 done (a copy in the project's `posts` folder).
- **Steps:**
  1. Select the copy in the project (`linuxcnc-4x-copy-copy`) and click **Delete post**.
  2. Click **Keep**.
  3. Click **Delete post** again, then **Delete**.
- **Expected:** Step 1: the question "Delete the post file linuxcnc-4x-copy-copy.post.toml? This cannot be undone here." Step 2: nothing is deleted. Step 3: the file is gone, the note says "Deleted user/linuxcnc-4x-copy-copy.", and the post is no longer in the list or in the Post stage's list.
- [ ] Pass

### UAT-PST-80 A post that does not load

- **Preconditions:** `flipside.fluut` open, the Posts window open.
- **Steps:**
  1. In a text editor make `posts/broken.post.toml` in the project folder holding the three lines `format = "fluut.post/1"`, `id = "shop/broken"` and `version = [`.
  2. In FluutCAM click **Reload**.
  3. Click the row "broken". Then fix the file (`version = "1.0"`, `extends = "fluut/gcode@1"`), save it and click **Reload**.
  4. Change `extends` to `shop/nowhere@1`, save and click **Reload**.
- **Expected:** Step 2: a row "broken" in the project layer, marked "This post cannot be used:". Step 3: the details show the loader's message in red with the line and column of the mistake (a line number is named); there is no **Rename**; **Open in text editor** and **Delete post** are offered. After the fix and **Reload** the row is the post `shop/broken` with its version and axes. Step 4: the post stays in the list, marked "This post cannot be used:", and the message names `shop/nowhere`; it is not offered in the Post stage's list.
- [ ] Pass

### UAT-PST-81 The axis is kept to its highest speed

- **Preconditions:** A copy of the `shaft` example. In its `machines/router-4x.machine.toml`, add the line `max_rpm = 10` under `continuous = true` in the `[[axis.rotary]]` table.
- **Steps:**
  1. Run `fluut post shaft.fluut --post fluut/linuxcnc-4x -o limited.ngc`. Read the warnings on the error stream.
  2. In the window, open the project, post it on the **Post** stage and click the warning in the status bar.
  3. Open `limited.ngc`. Look at the cuts with an `A` word in "Small diameter" (where the axis turns at about 30 rev/min without a limit, UAT-PST-69). Work out the speed of one: its turn in degrees divided by 360, times its `F` (1 over the minutes the line takes in `G93`).
  4. Take the line out of the machine file, post again and compare.
  5. Run `fluut calc shaft.fluut` with and without the line, and compare the time of "Small diameter".
- **Expected:** Step 1: a warning `rotary cuts slowed to the axis limit` that names the Setup "Turn", the toolpath "Small diameter", the number of lines and 10 rev/min. Only that toolpath has it: a toolpath whose cuts never turn the axis faster than 10 rev/min has none. Step 2: the same warning in the window. Step 3: no line turns the axis faster than 10 rev/min; the `F` values are lower than the 119.3 of UAT-PST-69 and the lines are otherwise the same. Step 4: without the line, the program is as in UAT-PST-69 and has no such warning. Step 5: with the limit "Small diameter" takes about three times longer, and by the same time as the program: the cuts that turn at 30 rev/min now take three times as long.
- [ ] Pass

### UAT-PST-82 grblHAL and FluidNC drilling and offsets

- **Preconditions:** A copy of the `holes` example.
- **Steps:**
  1. Run `fluut post holes.fluut --post fluut/grblhal -o hal.gcode`, then the same with `--post fluut/fluidnc -o fnc.gcode`.
  2. Read the two programs.
  3. In the window, open the project, set the Setup's work offset list and look at the offsets offered with each of `fluut/grblhal` and `fluut/fluidnc` chosen for Post.
- **Expected:** Step 2: `hal.gcode` drills with `G99` and `G81` (or `G83`, `G73`, `G82` as the toolpath asks) ending in `G80`; `fnc.gcode` has none of these, only `G0` and `G1` moves. The bore is moves in both. Neither has `G43`. The header names the post. Step 3: `G54` to `G59` for grblHAL, and `G54` to `G59.3` for FluidNC.
- [ ] Pass

### UAT-PST-83 Tool change with M6 and a touch off on grblHAL and FluidNC

- **Preconditions:** A copy of the `holes` example, and a machine of your own (a copy of the generic router) with the default post `fluut/grblhal`.
- **Steps:**
  1. In the Machines window, open **Tool change** and read the choices and the note under them.
  2. Choose **M6, semi-automatic with touch off**, save, and post.
  3. In **Post options**, set **Stop after M6** to No, save, post again, and then set it back to its default.
  4. Change the default post to `fluut/fluidnc` and read the note again.
- **Expected:** Step 1: **One file per tool**, **One file with pauses** and **M6, semi-automatic with touch off**; no tool table choice. The note names `$341` and says that with 4 grblHAL ignores `M6`. Step 2: each tool change is `T<n> M6` followed by `M0 (Check T<n> is in and measured, else reset)`, with the spindle stopped before (`M5`) and started after (`M3`); there is no `G43` and no `G49`. Step 3: the `M6` lines stand without the `M0`. Step 4: the note names the `atc` section and `m6_macro`.
- [ ] Pass

### UAT-PST-84 Rotary programs on grblHAL and FluidNC

- **Preconditions:** A copy of the `shaft` example. In its machine file set **Tool change** to one file with pauses.
- **Steps:**
  1. Run `fluut post shaft.fluut --post fluut/grblhal-4x -o hal4.gcode`, then with `--post fluut/fluidnc-4x -o fnc4.gcode`.
  2. Read the rotary toolpaths, and the top of each program.
  3. With the controller or its simulator, run one of them above the work (no tool).
- **Expected:** Step 2: the rotary cuts follow `G93`, every cut has an `F`, `G94` comes back before the other moves, and the first cut after it has an `F`. `hal4.gcode` has the comment about `$376` under the header. Step 3: the controller accepts every line and the axis turns the way the Setup shows. Note the controller and its version, and report the result.
- [ ] Pass

### UAT-PST-85 A program for Tormach PathPilot

- **Preconditions:** A copy of `holes` in a work folder, with `homed = true` above the first table of the machine file.
- **Steps:**
  1. Run `fluut post holes.fluut --post fluut/pathpilot -o out.nc` and open `out.nc`.
  2. In the window, open the project and the Machines window at `shop/router`. Choose `fluut/pathpilot@1` in **Default post** and look at **Post options**.
  3. Turn off **Go to G30 before a tool change**, click **Save** and post the project with `fluut/pathpilot`.
  4. In `machines/router.machine.toml`, set `style = "pause"` in a table `[tool_changer]` and post again.
- **Expected:** Step 1: exit status 0, and a line that says the post is untested. The header has `G21`, `G17 G40 G49 G80 G90 G91.1 G94 G97` and `G64 P0.000394`. Where the program changes the tool with `M6`, the lines `G53 G0 Z0` and `G30` stand before it. `G91` stands nowhere on its own. Step 2: the list has **Go to G30 before a tool change** (yes) and **Tapping**, each with its help. Step 3: no `G30` in the program. Step 4: the program goes to `G53 G0 Z0`, then `G53 G0 X0 Y0`, before it asks for the next tool.
- [ ] Pass

### UAT-PST-86 A rotary program for PathPilot stops beyond 360 degrees

- **Preconditions:** A copy of `shaft` in a work folder.
- **Steps:**
  1. Run `fluut post shaft.fluut --post fluut/pathpilot-4x -o out.nc`.
  2. Make `posts/any.post.toml` with the post of [LinuxCNC, PathPilot and PlanetCNC](LinuxCNC-PathPilot-and-PlanetCNC#tormach-pathpilot) that has `max_angle = 0`. Run `fluut post shaft.fluut --post shop/pathpilot-4x -o out.nc`.
- **Expected:** Step 1: exit status 1 and no `out.nc`; the error says `A turns beyond 360 degrees, the most the controller is known to read (dialect.max_angle)`, and lists the first lines at fault with their Setup and toolpath. Step 2: exit status 0; the rotary cuts are between `G93` and `G94`, and there is no `G30`.
- [ ] Pass

### UAT-PST-87 A program for PlanetCNC

- **Preconditions:** Two copies of `holes` in work folders. In the second, change `cycle        = "peck"` to `cycle        = "tap"` and add the line `pitch = 0.8` below it.
- **Steps:**
  1. Run `fluut post holes.fluut --post fluut/planetcnc -o out.nc` in the first and open `out.nc`.
  2. Run the same in the second and open its `out.nc`.
- **Expected:** Step 1: the comments of the Setup, the tools and the toolpaths start with `Setup: `, `Tool: ` and `Toolpath: `. There is no `G64`. The drill's feed is on a line of its own, and the `G83` line after it has `H`, `Q` and `D` but no `F`. Step 2: each hole has a line `G99 G84 … K0.8` with no `F`, then `G80` and `S3000 M3`.
- [ ] Pass

### UAT-PST-88 LinuxCNC: the modes in the header, and a tap

- **Preconditions:** The second copy of `holes` of UAT-PST-87.
- **Steps:**
  1. Run `fluut post holes.fluut --post fluut/linuxcnc -o out.ngc` and open `out.ngc`.
- **Expected:** The header has `G17 G40 G49 G80 G90 G91.1 G94 G97`. After the `G84` and `G80` of each hole stands `M3`.
- [ ] Pass

### UAT-PST-89 A program for RepRapFirmware

- **Preconditions:** A copy of `holes` in a work folder.
- **Steps:**
  1. Run `fluut post holes.fluut --post fluut/reprap -o out.gcode` and open `out.gcode`.
  2. In the window, open the project and the Machines window at `shop/router`. Choose `fluut/reprap@1` in **Default post** and look at **Post options**.
  3. Turn off **Stop after each tool change**, click **Save** and post the project with `fluut/reprap`.
  4. In `machines/router.machine.toml`, set `style = "pause"` in a table `[tool_changer]` and post again.
  5. In the window, add a manual NC item **Pass through** with the text `M0` and post again.
- **Expected:** Step 1: exit status 0, and a line that says the post is untested. The header has `G21`, `M453` and `G17 G90 G94`. After `T1` stand `M400` and `M291 P"Check that T1 is in the spindle: 12 mm flat" R"Tool change" S3`, then `M3 P0 S16000`. The last line is `M2`. There is no `M6`, `M30` or `G43`. Step 2: the list has **Switch to CNC mode** (yes), **Spindle number** (0) and **Stop after each tool change** (yes), each with its help. Step 3: `M3 P0 S16000` stands right after `T1`. Step 4: there is no `T` line; before the second tool the program has a message that asks for the tool, one that asks you to jog to Z zero, and `G10 L20 Z0`. Step 5: no file is written, and the message says that the controller does not accept `M0`.
- [ ] Pass

### UAT-PST-90 A rotary program for RepRapFirmware stops beyond 360 degrees

- **Preconditions:** A copy of `shaft` in a work folder.
- **Steps:**
  1. Run `fluut post shaft.fluut --post fluut/reprap-4x -o out.gcode`.
  2. Run `fluut post shaft.fluut --post fluut/marlin -o out.gcode`.
- **Expected:** Step 1: exit status 1 and no `out.gcode`; the error says `A turns beyond 360 degrees, the most the controller is known to read (dialect.max_angle)`, and lists the first lines at fault. Step 2: exit status 1 and no file; the error says that the post `fluut/marlin` has no A axis.
- [ ] Pass

### UAT-PST-91 A program for Marlin

- **Preconditions:** A copy of `holes` in a work folder.
- **Steps:**
  1. Run `fluut post holes.fluut --post fluut/marlin -o out.gcode`.
  2. In `machines/router.machine.toml`, set `style = "one_file_per_tool"` in a table `[tool_changer]` and run step 1 again. Open the two files.
- **Expected:** Step 1: exit status 1 and no file; the error says that the post cannot write the style `m6_tool_table`, and that it offers `one_file_per_tool`. Step 2: two files, `out.gcode` and `out.2.gcode`, and the warnings "arcs written as lines" and "helixes written as lines". Each file has `G21` and `G90` on lines of their own, `M0 Start the spindle: … rpm` before the first move, and ends with `M0 Stop the spindle` and `M400`. Every `G0` ends with `F1500` and every `G1` has an `F` too. There is no `G2`, `G3`, `G54`, `T` or `M30`.
- [ ] Pass

### UAT-PST-92 Marlin with more build options

- **Preconditions:** The project of UAT-PST-91 after step 2.
- **Steps:**
  1. Add to `machines/router.machine.toml`:

     ```toml
     [post_overrides]
     "arcs.enabled" = true
     "helix.enabled" = true
     "options.spindle_control.value" = "rpm"
     "options.rapid_feed.value" = 3000
     ```

  2. Run `fluut post holes.fluut --post fluut/marlin -o out.gcode` and open `out.gcode`.
- **Expected:** No warning about arcs or helixes. `G17` stands on a line of its own before the first `G3`. The spindle starts with `M3 S16000` and stops with `M5`. Every `G0` ends with `F3000`.
- [ ] Pass

### UAT-PST-95 A program for Mach3

- **Preconditions:** A copy of `holes` in a work folder.
- **Steps:**
  1. Run `fluut post holes.fluut --post fluut/mach3 -o out.nc` and open `out.nc`.
  2. In the window, open the project and the Machines window at `shop/router`. Choose `fluut/mach3@1` in **Default post**, and read **Dwell unit** and **Stop after M6** in **Post options**, with their help.
  3. Set **Dwell unit** to **Milliseconds**, **Spindle start delay** to 2 and **Stop after M6** to No, click **Save**, and post the project with `fluut/mach3`.
- **Expected:** Step 1: exit status 0, and a line that says the post is untested. The header has `G21`, `G17 G40 G49 G80 G90 G94`, `G91.1` and the comment `(Dwells in seconds: G04 Dwell param in Milliseconds must be off)`. Each `T<n> M6` is followed by `M0 (Check T<n> is in and measured, else reset)`, then `G43 H<n>`, then the spindle start. The comments start with `Setup: `, `Tool: ` and `Toolpath: `. Step 2: the choices are **Seconds** and **Milliseconds**, and the help names the box in Mach3's configuration. Step 3: the comment says `Dwells in ms` and `must be on`, each `M3` is followed by `G4 P2000`, and the `M0` after `M6` is gone.
- [ ] Pass

### UAT-PST-96 A program for Mach4

- **Preconditions:** A copy of `holes` in a work folder, with `cycle        = "peck"` changed to `cycle        = "tap"` and the line `pitch = 0.8` below it.
- **Steps:**
  1. In `machines/router.machine.toml`, add `"options.spindle_start_delay.value" = 2` in a table `[post_overrides]`.
  2. Run `fluut post holes.fluut --post fluut/mach4 -o out.nc` and open `out.nc`.
- **Expected:** The header has `G17 G40 G49 G80 G90 G94 G97` and `G91.1`, and no comment about dwells. Each tool change is `T<n>` and `M6` on two lines, then the `M0`. Each spindle start is followed by `G4 P2.000`, with its decimal point. The holes are tapped with `G84` and an `F` of 0.8 times the spindle speed.
- [ ] Pass

### UAT-PST-97 A program for UCCNC

- **Preconditions:** The copy of `holes` of UAT-PST-96, and an unchanged one.
- **Steps:**
  1. Run `fluut post holes.fluut --post fluut/uccnc -o out.nc` in the unchanged one and open `out.nc`.
  2. Run the same in the copy that taps.
- **Expected:** Step 1: there is no `G20`, `G21` or `G91.1` outside comments. The header has the comments `(Unit G21: G21 is mm, G20 is inch. UCCNC must be set up in it)` and `(Dwells in ms: UCCNC must not be set to dwells in seconds)`. Each `T<n> M6` is followed by the `M0`. Step 2: an error that the post cannot tap, and no new `out.nc`.
- [ ] Pass

### UAT-PST-98 Rotary programs for Mach3, Mach4 and UCCNC

- **Preconditions:** A copy of `shaft` in a work folder.
- **Steps:**
  1. Run `fluut post shaft.fluut --post fluut/mach3-4x -o out.nc`, then with `fluut/mach4-4x` and `fluut/uccnc-4x`.
  2. At the end of `machines/router-4x.machine.toml`, add a table `[post_overrides]` with the line `"dialect.max_angle" = 0`. Run the three commands again, and read the top of each program.
- **Expected:** Step 1: exit status 1 and no `out.nc`, with `A turns beyond 360 degrees, the most the controller is known to read (dialect.max_angle)`. Step 2: exit status 0. The top of the Mach3 program says that `Rot 360 rollover` and `Ang Short Rot on G0` must be off, the Mach4 program that the rollover must be off, and the UCCNC program that `Roll over on 360` must be off. The rotary cuts are between `G93` and `G94`, each with an `F`.
- [ ] Pass

### UAT-PST-99 The Mach3, Mach4 and UCCNC posts on a machine

- **Preconditions:** A machine or a simulator with one of these controllers, and its settings checked against [Mach3, Mach4 and UCCNC](Mach3-Mach4-and-UCCNC#check-these-settings-first).
- **Steps:**
  1. Post `holes` for the controller, and run it with no tool, well above the table.
  2. Watch the first arc, the tool change and the stop after it, and the drilling cycle.
  3. With a rotary axis, run a rotary program the same way, and compare the way the part turns with the Setup.
- **Expected:** The controller accepts every line. The arcs are where the preview shows them. The program stops after each `M6`. The axis turns the way the Setup shows. Note the controller, its version and its settings, and report the result.
- [ ] Pass

### UAT-PST-100 A program for Masso

- **Preconditions:** A copy of `holes` in a work folder.
- **Steps:**
  1. Run `fluut post holes.fluut --post fluut/masso -o out.nc` and open `out.nc`.
  2. In the tool library of the project, change the number of the drill from 2 to 101, and run the command again with `-o other.nc`.
  3. Put the number back. In the window, open the Machines window at `shop/router`, choose `fluut/masso@1` in **Default post**, and read the choices of **Tool change** and the option **Stop after M6** with its help.
- **Expected:** Step 1: exit status 0, and a line that says the post is untested. `G21`, `G17`, `G40`, `G80`, `G90` and `G94` stand on six lines, and there is no `G43` and no `G49`. Each comment has a line of its own. Each `T<n> M6` is followed by `(Check T<n> is in and measured, else reset)`, `M0` and the spindle start. No `G3` line turns more than half a circle. Each `G83` line has an X and a Y. Step 2: exit status 1 and no `other.nc`, with `the controller's tools for the spindle are T1 to T100 (dialect.tool_numbers)`. Step 3: only **One file per tool** and **M6, automatic with a tool table** can be chosen.
- [ ] Pass

### UAT-PST-101 A program for Centroid

- **Preconditions:** The copy of `holes` of UAT-PST-100.
- **Steps:**
  1. Run `fluut post holes.fluut --post fluut/centroid -o out.nc` and open `out.nc`.
  2. In `machines/router.machine.toml`, add `"options.arc_form.value" = "ijk_absolute"` in a table `[post_overrides]`. Run the command again, and compare the `G3` lines.
  3. Set the value to `"r"` and run it again.
- **Expected:** Step 1: exit status 0. The comments start with `:` or `;`, and there is no parenthesis. The top has `:Arc centres from the start: Parameter 2 bit 0 must be off`. Each `T<n> M6` is followed by `:Check T<n> is in and measured, else stop`, `M0`, `G43 H<n>` and the spindle start. The last line is `M5`: there is no `M2` and no `M30`. Step 2: the comment says `as positions` and `must be on`, and the I and J of the bore are the middle of the hole, `I62 J25`. Step 3: the arcs have an `R`, and there is no comment about Parameter 2.
- [ ] Pass

### UAT-PST-102 Tapping for Centroid and Masso

- **Preconditions:** A copy of `holes` in a work folder, with `cycle        = "peck"` changed to `cycle        = "tap"` and the line `pitch = 0.8` below it.
- **Steps:**
  1. Run `fluut post holes.fluut --post fluut/centroid -o out.nc` and open `out.nc`.
  2. Run `fluut post holes.fluut --post fluut/masso -o other.nc`.
- **Expected:** Step 1: each hole has its own `G84` line with X, Y, `Q0.8` and an `F` of 0.8 times the spindle speed. Step 2: exit status 1, an error that the post cannot tap, and no `other.nc`.
- [ ] Pass

### UAT-PST-103 Rotary programs for Masso and Centroid

- **Preconditions:** A copy of `shaft` in a work folder.
- **Steps:**
  1. Run `fluut post shaft.fluut --post fluut/masso-4x -o masso.nc` and open `masso.nc`.
  2. Run `fluut post shaft.fluut --post fluut/centroid-4x -o centroid.nc`.
  3. At the end of `machines/router-4x.machine.toml`, add a table `[post_overrides]` with the line `"dialect.max_angle" = 0`, and run step 2 again.
- **Expected:** Step 1: exit status 0. The top says that `Angular Axis` must be on and that the travel limits must hold every angle. There are angles beyond 360 degrees. The rotary cuts are between `G93` and `G94`, each with an `F`. Step 2: exit status 1 and no file, with `A turns beyond 360 degrees, the most the controller is known to read (dialect.max_angle)`. Step 3: exit status 0, and the top names `Parameter 94 bit 0`.
- [ ] Pass

### UAT-PST-104 The Masso and Centroid posts on a machine

- **Preconditions:** A machine with one of these controllers, and its settings checked against [Masso and Centroid](Masso-and-Centroid#check-these-settings-first).
- **Steps:**
  1. Post `holes` for the controller, and run it with no tool, well above the table.
  2. Watch the first arc, the tool change and the stop after it, the drilling cycle, and what the controller does at the end of the program.
  3. With a rotary axis, run a rotary program the same way, and compare the way the part turns with the Setup.
- **Expected:** The controller accepts every line. The arcs are where the preview shows them. The program stops after each `M6`. It ends once, with the spindle off, and does not start again. The axis turns the way the Setup shows. Note the controller, its version and its settings, and report the result.
- [ ] Pass

### UAT-PST-105 A stop at the end of a toolpath

- **Preconditions:** A copy of `holes` in a work folder.
- **Steps:**
  1. In the window, duplicate the toolpath **Drill 5 mm**, and add a **Manual NC** toolpath with a stop between the two and another one at the end.
  2. Post the project with `fluut/mach3`.
  3. Set the machine's tool change to **One file per tool**, and post it with `fluut/marlin`.
- **Expected:** Step 2: after the stop between the two toolpaths, `M3` starts the spindle again before the next move. After the last stop comes `M5`, with no `M3` before it. Step 3: in the second file, `M0 Start the spindle: … rpm` follows the first stop, and `M0 Stop the spindle` alone follows the last one.
- [ ] Pass

### UAT-PST-106 A post's menu in the Posts window

- **Preconditions:** A project is open with a post of its own.
- **Steps:**
  1. Open **Posts** on the Library tab. Right-click the project's post, then a built-in post.
  2. From the project post's menu choose **Delete post**, then keep it.
- **Expected:** The project post's menu has the copy buttons, **Open in text editor** and **Delete post**; a built-in post's has only the copies. **Delete post** asks first.
- [ ] Pass

### UAT-PST-107 A change of post is the one posted

- **Preconditions:** A copy of `block` in a work folder, open at the Post stage.
- **Steps:**
  1. In the **Post** list choose `fluut/linuxcnc`, and click **Post** straight away.
  2. Save the program, and open the file in a text editor.
- **Expected:** The dialog offers `block.ngc`, and the `(Post: …)` line at the top of the program names `fluut/linuxcnc`, never the post chosen before.
- [ ] Pass

### UAT-PST-108 A post an interpreter has passed

- **Preconditions:** A copy of `block` in a work folder.
- **Steps:**
  1. At the Post stage choose `fluut/grbl`, and point at its badge. Then choose `fluut/mach3` and do the same.
  2. Post the project on the command line with `--post fluut/grbl@1`, then with `--post fluut/mach3@1`.
- **Expected:** Both posts are badged "untested". The note of `fluut/grbl` says that its programs pass the g-code parser of Grbl 1.1h in FluutCAM's tests and that no one has said they run on a machine; the note of `fluut/mach3` names no interpreter. The command line says the same of each.
- [ ] Pass

### UAT-PST-109 The plain post applies the tool table

- **Preconditions:** A copy of `holes` in a work folder, with a machine whose tool change is **M6, automatic with a tool table**.
- **Steps:**
  1. Add a toolpath with a second tool, and post the project with `fluut/gcode`.
  2. Open the program in a text editor.
- **Expected:** Each `T<n> M6` line is followed by `G43 H<n>` with the same number.
- [ ] Pass

### UAT-PST-110 An arc that almost closes

- **Preconditions:** A project with a contour that is a circle but for a gap of less than 1 degree.
- **Steps:**
  1. Post it with `fluut/linuxcnc`, and open the program in a simulator or a G-code viewer.
- **Expected:** The circle is written as two arcs, each at most half a turn, and both lie on the circle of the preview.
- [ ] Pass

### UAT-PST-111 Two tools with the same number

- **Preconditions:** A copy of `holes` in a work folder, open in the window and calculated.
- **Steps:**
  1. In the Tools window, change the number of the tool **5 mm drill** of the project's library to 1, the number of **12 mm flat**. Save it.
  2. Select each of the two toolpaths. Do not calculate.
  3. Click **Post**. Then run `fluut post` on the project.
  4. Give the drill the number 2 again and post.
- **Expected:** Step 2: both toolpaths have the warning `cam.tool.number_shared` at once, which names both tools, the number and a toolpath of each. Step 3: no program is written, and the same text is the error, in the window and on the command line. Step 4: the warnings are gone and the program is written, with a tool change (or a new file) before the drilling.
- [ ] Pass

### UAT-PST-112 The first move goes up, then across

- **Preconditions:** A copy of `holes` in a work folder. In its machine file, set `style = "one_file_per_tool"` under `[tool_changer]`.
- **Steps:**
  1. Post with `fluut/linuxcnc` and read the first three `G0` lines of both files.
  2. Write `homed = true` above the first table of the machine file and post again.
  3. Set `style = "m6_tool_table"`, then `"pause"`, and post each. Read the lines after each tool change.
  4. Add a **Manual NC** toolpath of the kind **Stop** between two toolpaths of the same tool, calculate and post. Read the lines after the stop.
  5. On a machine or in its simulator, with no tool in the spindle and a clamp on the table: put the spindle low, beside the clamp, and start the program of step 1 in the air (Z zero set 50 mm too high).
- **Expected:** Step 1: `G0 Z…` alone, then `G0 X… Y…` without a Z, in both files. No `G0` line at the start has X and Z together. Step 2: `G53 G0 Z0`, `G0 X… Y…`, `G0 Z…`. Steps 3 and 4: the same three lines after each change and after the stop. Step 5: the spindle goes straight up before it goes across.
- [ ] Pass

### UAT-PST-113 Codes that need a homed machine

- **Preconditions:** A copy of `holes` in a work folder, whose machine file has no `homed` line.
- **Steps:**
  1. Add a manual NC item **Pass through** with the text `G53 G0 Z0`, calculate, and post in the window and with `fluut post`.
  2. Turn on **Homed before each program** for the machine and post again.
- **Expected:** Step 1: no program is written. The error names the line and says that `G53` moves in machine coordinates and the machine is not homed. Step 2: the program is written, with the warning "home the machine before you run this program" and `(Moves in machine coordinates: home the machine before you run this)` under the first comments.
- [ ] Pass

### UAT-PST-114 Z zero in each work offset

- **Preconditions:** A copy of `holes` in a work folder, with a machine whose tool change is **One file with pauses** with a re-probe, and the post `fluut/grbl`. Add a second Setup with the work offset `G55`, and in it one more toolpath with the 5 mm drill. The first Setup keeps `G54` and both tools.
- **Steps:**
  1. Calculate all and post.
  2. Look at the lines from the end of the first Setup to the first move of the second.
  3. Set the tool change to **One file per tool** and post again. Open the second file and read its first lines and the post warnings.
  4. Set both Setups to `G54` and post again.
- **Expected:** Step 1: the stop after the tool change is `M0 (Set Z zero for T2 in G54: 5 mm drill)`. Step 2: the spindle stops (`M5`) and the tool goes up before the line `G55`. After it comes `M0 (Set Z zero for T2 in G55: 5 mm drill)`, then the spindle starts, and the tool goes up, across and down. Step 3: the second file has the comment `(Before you start: set Z zero for T2 in G54 and G55)`, maybe over two lines, and the warning "Z zero needed in more than one work offset" names T2 and both offsets. Step 4: no such comment, warning or second stop.
- [ ] Pass

### UAT-PST-115 Files of an earlier program

- **Preconditions:** A copy of `holes` open, on a machine that makes one file per tool (as in UAT-PST-56). A folder `programs` with three small text files named `holes.3.nc`, `holes.4.nc` and `holes.6.nc`.
- **Steps:**
  1. Click **Post** and choose `programs`. Read the window, then press **Esc** and look at the folder.
  2. Post again and click **Write, and keep the old files**. Open `holes.nc` and `holes.2.nc`.
  3. Post again and click **Write, and delete the old files**.
  4. Put `holes.3.nc` back and run `fluut post` on the project with `-o programs/holes.nc`.
- **Expected:** Step 1: "Files of an earlier program" lists `holes.nc (new)` and `holes.2.nc (new)`, and then `holes.3.nc (earlier program)` and `holes.4.nc (earlier program)`, but not `holes.6.nc`. After Esc the folder has not changed. Step 2: the folder has all five files. `holes.nc` says `(File 1 of 2)` near its top and `holes.2.nc` says `(File 2 of 2)`. Step 3: the title is "Replace these files?"; after it, `holes.3.nc` and `holes.4.nc` are gone and `holes.6.nc` is still there. The status bar names the written and the deleted files. Step 4: the program is written. A warning says that files of an earlier program are still in the folder, and names `holes.3.nc`, which is still there.
- [ ] Pass

### UAT-PST-116 The way to another work offset goes up, across and down

- **Preconditions:** A copy of `holes` in a work folder, on a machine with a tool table that is [homed](Machines-and-Posts#homed-or-not). No Setup has fixtures.
- **Steps:**
  1. Make a second Setup based on the first, set its **Work offset** to `G55`, and copy the drill toolpath into it. Post with `fluut/linuxcnc`.
  2. Set **Homed before each program** of the machine to off and post again.
  3. Set the tool change style of the machine to **One file per tool** and post again, with the machine homed and not homed.
- **Expected:** Step 1: the last move before `G55` is `G53 G0 Z0`. After `G55` the first move with X or Y has no Z, and the next move has only Z. Step 2: the program has no `G53`. The last move before `G55` has only Z, at the highest safe Z of the program, and there is the warning that the retract before a Setup with another work offset goes to the highest safe Z in work coordinates. Step 3: in each file the way to `G55` is the same: up, across, down.
- [ ] Pass

### UAT-PST-117 A tool without a number

- **Preconditions:** A copy of `holes` in a work folder. In `tools/shop.toml`, delete the line `number` of the 5 mm drill.
- **Steps:**
  1. Open the project and look at the toolpath **Drill 5 mm** before and after **Calculate all**.
  2. Click **Post**. Run `fluut post` on the project.
  3. Set the tool change style of the machine to **One file per tool**, then to **One file with pauses**, and post each.
  4. Give the drill the number 2 in the Tools window and post.
- **Expected:** Step 1: the toolpath has the warning `cam.tool.number_missing`, which names the tool. Steps 2 and 3: no program is written, and the same text is the error. Step 4: the warning is gone and the program is written with `T2`.
- [ ] Pass

### UAT-PST-118 What the simulation did not check

- **Preconditions:** A copy of `holes` in a work folder, just opened.
- **Steps:**
  1. Click **Post**. Read the window, then press **Esc**.
  2. Click **Post** again and click **Simulate** in the window.
  3. Post again and save the program.
  4. Change the depth of the drill toolpath and post.
  5. Add a clamp from X 10 to 20 and Y 10 to 20, up to Z 3, where the drill goes down. Simulate the Setup and post. Click **Show** beside the error, then post again and click **Show** beside the warning.
  6. Post again and click **Post anyway…**. Run `fluut post` on the saved project.
  7. Set the Z travel of the machine to 36 mm, open the project again and click **Calculate all** once.
- **Expected:** Step 1: "Check before you run this program" says that the Setup "Top" is not simulated. After **Esc** nothing is written. Step 2: the Simulate stage opens and the Setup is simulated. Step 3: the save dialog opens at once. Step 4: the window says that the simulation is out of date. Step 5: the window says how many errors the simulation has, and lists the warning about the clamp with its toolpath. The first **Show** goes to the Simulate stage, the second selects the drill toolpath. Step 6: the save dialog opens and the program is written. `fluut post` prints the warning about the clamp and a note that it does not simulate, with the name of the Setup. Step 7: the warning `setup.travel.zero` is there after this first calculation.
- [ ] Pass

### UAT-PST-119 The tool goes up before the compensation ends

- **Preconditions:** The project of [UAT-TP-114](UAT-Toolpaths), without the clamp: a **2D contour** 6 mm deep round a rectangle, with the compensation `control`.
- **Steps:**
  1. Post with `fluut/linuxcnc`. Find every `G40` after a `G41` or `G42` in the program.
  2. Post with `fluut/mach4` and with `fluut/centroid`, and do the same.
  3. If you have a LinuxCNC simulator, load the program of step 1 with a tool of 6 mm in the tool table, and look at the path at the end of each lead-out from the side.
- **Expected:** In steps 1 and 2 the line before each `G40` is a `G0` with Z alone, to a height above the stock. The line after it is a `G0` with X and Y at the same height. The first move after each `G41` or `G42` is a `G1` with X and Y. In step 3 the tool goes straight up from the end of the lead-out, and sideways only above the stock.
- [ ] Pass

### UAT-PST-120 A machine with no travel for an axis

- **Preconditions:** A copy of `block` in a work folder, with a machine of its own: in the Machines window, copy the generic 3-axis router to the project and choose the copy for the project.
- **Steps:**
  1. Clear the X travel and the Z travel of the machine and save. Click **Calculate all** and look at the messages of the first toolpath.
  2. Simulate the Setup and click **Post**. Read the window, then press **Esc**.
  3. Run `fluut post` on the project.
  4. Enter the travel of X and Z again, calculate and post.
- **Expected:** Step 1: one warning, `setup.travel.missing`, which names the machine and the axes X and Z. Step 2: the window lists it. Step 3: the command prints it once and writes the program. Step 4: the warning is gone and the save dialog opens at once.
- [ ] Pass

### UAT-PST-121 A turning axis with no limits

- **Preconditions:** A copy of `flipside` in a work folder.
- **Steps:**
  1. In the Machines window, take the mark **Continuous** off the rotary axis, leave its limits empty and save. Calculate all, and click **Post**.
  2. Enter the limits -360 and 360, calculate and post.
  3. Take the limits out, mark the axis as continuous again, calculate and post.
- **Expected:** Step 1: one warning, `setup.travel.limits_missing`, which names the axis and the machine, in the messages and in the window before the program is saved. Steps 2 and 3: no such warning.
- [ ] Pass

### UAT-PST-125 Warnings before a program is saved

- **Preconditions:** A copy of `block` in a work folder, whose "Cut out" goes 0.2 mm below the stock. An STL file of a block with one triangle taken out.
- **Steps:**
  1. Open `block`, calculate all, simulate and click **Post**.
  2. In a new project import the STL file, add a Setup with two **Parallel** toolpaths, calculate all, simulate and click **Post**.
  3. Do step 2 with the whole STL file.
- **Expected:** Step 1: the warning `param.heights.below_stock` is on "Cut out" in the Messages tab, and the window before posting does not open for it. Step 2: the window says once that the mesh is not a closed surface. The **Findings** list has the warning `sim.part.mesh_open` once. Step 3: neither.
- [ ] Pass

### UAT-PST-126 The part turns before a stop

- **Preconditions:** A copy of `flipside` in a work folder. In the machine file the tool change has the style `m6_tool_table`, and there is no line `homed = true`.
- **Steps:**
  1. Leave only an indexed Setup in the project, add a **Manual NC** stop, and move it before the first toolpath of the Setup. Calculate all and post.
  2. Move the stop behind the first toolpath and post.
  3. Move it back to the start, write `homed = true` above the first table of the machine file, open the project again and post.
- **Expected:** Step 1: the warning "raise the tool well above the part before you start this program". In the program the turn of A comes before the first `M6`. Steps 2 and 3: no such warning.
- [ ] Pass

### UAT-PST-127 A plunge after a turn the short way does not turn A

- **Preconditions:** A copy of `shaft` in a work folder. Its machine has a `continuous` rotary axis.
- **Steps:**
  1. In "Rotary rough" set **Direction** to `climb` and **Retract** (height) to `stock_top` with the offset 2, so that it is the same as the feed height.
  2. Calculate all, post, and open the program in a text editor.
  3. In "Rotary rough" look at the lines `G1` with a `Z` that come right after a `G0` with an `A`.
- **Expected:** Each of these lines has the same `A` as the line before it, or no `A`. No `G1` of the program turns A by 180 degrees or more.
- [ ] Pass

### UAT-PST-128 A pocket with two tools is posted as two toolpaths

- **Preconditions:** The project of UAT-TP-170, step 1. A second copy of `block` where "Pocket" is two toolpaths made by hand: "Pocket, 12 mm flat end mill" with the 12 mm tool, and "Pocket, 6 mm flat" with the 6 mm tool and **Rest from** `previous`. Both have the other settings of "Pocket".
- **Steps:**
  1. Post both with `--post fluut/linuxcnc --date 2026-01-01 --time 12:00:00` and compare the files.
  2. Do it again with `fluut/mach3`.
  3. Open the project with the list in the window and post it there.
- **Expected:** Steps 1 and 2: the two files are the same. There is one tool change for each tool, done the way that the machine and the post are set to do it. Step 3: the program is the same, except for the date.
- [ ] Pass

### UAT-PST-129 Two tools of a list with the same number

- **Preconditions:** The project of UAT-TP-170, step 1, with one change: copy the 6 mm tool in `tools/shop.toml`, give the copy the id `flat-12`, the name `12 mm flat` and the diameter 12, and leave its number at 1. Use `shop#flat-12` as the first tool of the list.
- **Steps:**
  1. Post it.
- **Expected:** No program is written. The error `cam.tool.number_shared` names both tools and the two parts of "Pocket".
- [ ] Pass

### UAT-PST-130 A V-carving with an end mill in the program

- **Preconditions:** The project of UAT-TP-183 after step 2. A second copy of `vcarve` with the 60 degree V bit and the 6 mm end mill, without a border: the end mill fits nowhere in the letters.
- **Steps:**
  1. Post the first with `fluut/linuxcnc`. Look at the tool changes, and at the lowest Z of each tool.
  2. Post the second.
- **Expected:** Step 1: `T1 M6` for the end mill, then `T4 M6` for the V tool. The lowest Z of both is the same: 2 mm below the top of the drawing. Step 2: there is only `T4 M6`. The end mill is not in the program.
- [ ] Pass

### UAT-PST-131 One program for both sheets of an inlay

- **Preconditions:** The folder `inlay` of the reference projects, copied to a work folder.
- **Steps:**
  1. Open the project and post it with `fluut/linuxcnc`.
  2. In the file, delete the toolpath "Change the sheet" and `after = "t1", ` in the line of the plug. Open the project and post it again.
  3. Give the Setup "Contrast" the work offset G55. Post it again.
- **Expected:** Step 1: the program cuts the pocket, stops with `M0`, and then cuts the plug. Step 2: no program is written; `setup.sheet.change` says that "Contrast" would be cut into the material of "Lid". Step 3: the program is written, with `G55` before the plug.
- [ ] Pass

### UAT-PST-132 The plug is mirrored and as deep as it has to be

- **Preconditions:** The program of UAT-PST-131, step 1.
- **Steps:**
  1. Look for the lowest Z before and after the `M0`.
  2. Show the program in a G-code viewer.
- **Expected:** Step 1: Z-5 before it, the depth of the pocket, and Z-5.5 after it: 5 − 0.5 + 1. Step 2: the end mill and the V tool leave a star that stands up in the second half, with the floor cleared 10 mm round it.
- [ ] Pass

### UAT-PST-135 The turn after a toolpath that cuts nothing

- **Preconditions:** A copy of `flipside` in a work folder. In `tools/shop.toml`, give the tool `overall_length = 100`, and add a copy of it with the id `rest-6`, the number 2 and `overall_length = 20`. In the window, give "Top" a last toolpath that finds nothing left to cut: duplicate "Top pocket", move the copy to the end of "Top", set its tool to `shop#rest-6` and **Rest from** `previous`. In the machine, set the centre of the rotary axis to Z -100 and the Z travel to -1000 to 0.
- **Steps:**
  1. Calculate all and look at the copy.
  2. Post the project.
  3. Give the two tools each other's length and post again.
- **Expected:** Step 1: the copy has no moves. Step 2: no program is written: `setup.clearance.index_travel` for "Bottom" names the tool `flat-6` with the gauge length 100, the tool of the last toolpath that cuts. Step 3: the program is written. It has `T1` only, and no error about the turn.
- [ ] Pass

### UAT-PST-136 A toolpath that cuts nothing brings no tool

- **Preconditions:** The project of UAT-PST-135 after step 3.
- **Steps:**
  1. Change the number of `rest-6` to 1 and post the project.
  2. Change the lengths back (`flat-6` 100, `rest-6` 20) and post again.
- **Expected:** Step 1: the program is written, with no `cam.tool.number_shared`: the tool of the toolpath with no moves is not in it. Step 2: no program is written, with `setup.clearance.index_travel` for "Bottom" and the tool `flat-6`.
- [ ] Pass

### UAT-PST-137 Two Sheets need a stop to change the sheet

- **Preconditions:** A project with one Sheet that has a calculated toolpath, on work offset `G54`. A second Sheet from **New Setup based on selected**, with artwork placed on it and a toolpath that cuts.
- **Steps:**
  1. Calculate all and look at the toolpath of the second Sheet.
  2. **Post** the project.
  3. Add a **Manual NC** toolpath of the kind **Stop** at the start of the second Sheet and post again.
- **Expected:** Step 1: the toolpath has the warning `setup.sheet.change`, which names both Setups. Step 2: no program is written; the error has the same text. Step 3: the program is written, with `M0` between the cuts of the two Sheets.
- [ ] Pass

### UAT-PST-138 Two Sheets with their own work offsets

- **Preconditions:** The project of UAT-PST-137 after step 1.
- **Steps:**
  1. Set the work offset of the second Sheet to `G55` and post the project.
  2. Set it back to `G54` and post each Setup on its own.
- **Expected:** Step 1: one program is written, with no `setup.sheet.change`, and `G55` before the cuts of the second Sheet. Step 2: both programs are written.
- [ ] Pass
