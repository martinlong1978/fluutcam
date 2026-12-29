# UAT: Machines

Tests of the **Machines** window on the Library tab (UAT-MCH-01 to 31), and of the files of what FluutCAM ships (UAT-MCH-32 to 43). Part of the [user acceptance tests](UAT). The tests use copies of the `flipside` reference project (its project machine, `shop/router-4x`, which both Setups use) and the `block` reference project (on the generic 3-axis router, the project's machine). See [Machines and posts](Machines-and-Posts).

---

### UAT-MCH-01 The list of machines

- **Preconditions:** FluutCAM with no project open. A copy of `flipside` in a work folder, with its `machines`, `posts` and `tools` folders.
- **Steps:**
  1. Click the **Library** tab and look at **Machines**.
  2. Open `flipside.fluut`. Click **Machines** on the Library tab.
  3. Look at the list on the left.
  4. Click **Generic 3-axis router**. Click in its **Max cutting feed** box and try to type.
- **Expected:** Step 1: **Machines** is greyed out. Step 2: the **Machines** window opens. Step 3: the list has "Generic 3-axis router" and "Generic router with rotary axis", each marked `· Built-in` and "Not used by the project", then "Router with rotary axis" with `shop/router-4x@1 · Project` and "Used by: The project". Step 4: the form shows "File: built-in/machines/generic-3axis-router.machine.toml", a hint that a copy is the better way, **Make a copy** and, below, **Show differences** and **Reset to original** (greyed out) and **Show in folder**; the fields can be typed in (do not save).
- [ ] Pass

### UAT-MCH-02 Make a copy of a built-in machine

- **Preconditions:** UAT-MCH-01 done, with "Generic 3-axis router" selected.
- **Steps:**
  1. Click **Make a copy**.
  2. Look at the list, the form and the note at the bottom of the window.
  3. Open `machines/generic-3axis-router-copy.machine.toml` in a text editor.
- **Expected:** Step 2: the list gains "Generic 3-axis router (copy)" (`user/generic-3axis-router-copy@1 · Project`, "Not used by the project"), and it is selected. The form is not greyed out. It says "File: machines/generic-3axis-router-copy.machine.toml" and "Extends fluut/generic-3axis-router@1: an empty field takes its value." The travel, spindle and feed fields show the built-in machine's values (0 to 1000, 0 to 1000, -150 to 0 mm; 6000 to 24000 rpm; 10000 and 15000 mm/min). The note says "Made user/generic-3axis-router-copy in machines/generic-3axis-router-copy.machine.toml." Step 3: the file has a comment, then `format`, `id = "user/generic-3axis-router-copy"`, `version = "1.0"`, `name` and `extends = "fluut/generic-3axis-router@1"`, and nothing else.
- [ ] Pass

### UAT-MCH-03 New machine from another machine

- **Preconditions:** UAT-MCH-02 done.
- **Steps:**
  1. Click **New machine from…** under the list and choose "Router with rotary axis".
  2. Open the new file `machines/router-4x-copy.machine.toml` in a text editor and compare it with `machines/router-4x.machine.toml`.
- **Expected:** Step 1: "Router with rotary axis (copy)" (`user/router-4x-copy@1`) is added and selected; its form shows the rotary axis A. Step 2: the new file is the old one, comment line included, with only `id`, `version` (`1.0`) and `name` changed. It has no `extends`.
- [ ] Pass

### UAT-MCH-04 Change and save a machine

- **Preconditions:** UAT-MCH-02 done. Select "Generic 3-axis router (copy)".
- **Steps:**
  1. Set **Machine name** to `My router`, **Y travel** to `0` and `2440`, and **Max cutting feed** to `8000`.
  2. Click **Save**.
  3. Look at the title bar, the list, and the note.
  4. Open the file in a text editor.
  5. Close the window. Open the **Project machine** list on the title bar.
- **Expected:** Step 2: the note says "Saved machines/generic-3axis-router-copy.machine.toml." and **Save** is greyed out again. Step 3: the title bar shows no new `*` (a machine file is not part of the project); the list shows "My router". Step 4: the file now has `name = "My router"`, a `[travel]` table with only `y = [0, 2440]`, and a `[feed]` table with only `max_cut = 8000`; the X and Z travel, the spindle speeds and the rapid feed are not written (they still come from the built-in machine). Step 5: the list offers "My router" (`user/generic-3axis-router-copy@1`).
- [ ] Pass

### UAT-MCH-05 Comments are kept

- **Preconditions:** UAT-MCH-01 done. In a text editor, add the comment `# measured 2026` at the end of the line `max_cut   = 10000` in `machines/router-4x.machine.toml`, and the line `ranges = [[6000, 12000]]` under `rpm` in `[spindle]`. Open the project again.
- **Steps:**
  1. Open the Machines window and select "Router with rotary axis".
  2. Set **Max cutting feed** to `9000` and click **Save**.
  3. Open the file in a text editor.
- **Expected:** The line reads `max_cut   = 9000` followed by the same spaces and `# measured 2026`. The first comment line of the file, the `ranges` line and every other line are as they were.
- [ ] Pass

### UAT-MCH-06 Units and errors

- **Preconditions:** UAT-MCH-02 done, with "Generic 3-axis router (copy)" (or "My router") selected.
- **Steps:**
  1. Type `fast` in **Max cutting feed**.
  2. Type `500` in the min box of **X travel** (the max is 1000), then `2000` in the min box.
  3. Empty the max box of **Spindle speed**.
  4. Type `fluut/mine` in **Machine id**, then `shop/router-4x`.
  5. Click **Save**.
  6. Set every field back to a valid value: `10000`, `0`, `24000`, `user/generic-3axis-router-copy`. Type `48in` in the max box of **X travel**, press Tab, and click **Save**.
  7. Click the **mm** badge in the title bar to switch the project to inches and look at the form again (select another machine and back).
- **Expected:** Each wrong field turns red, with its error beside it: step 1 "Not a number."; step 2 nothing for 500, then "Must be more than the min."; step 3 "Give both values, or leave both empty."; step 4 "The fluut/ prefix is for built-in machines…", then "Another machine has this id.". Step 5: "Not saved: correct the fields marked in red." and the file does not change. Step 6: it saves; the file has `x = [0, 1219.2]`. Step 7: the form shows lengths in in (X travel max 48) and feeds in in/min; the file is unchanged.
- [ ] Pass

### UAT-MCH-07 A rotary axis

- **Preconditions:** UAT-MCH-02 done, with "Generic 3-axis router (copy)" selected (it has no rotary axis).
- **Steps:**
  1. Under **Rotary axes**, click **Add rotary axis**.
  2. Clear **Turns without limit**.
  3. Type `-90` and `90` in **Limits**. Choose **Parallel to Y** in **Turns about**, **Left hand** in **Positive direction**, and type `M10` and `M11` in **Clamp code** and **Unclamp code**.
  4. Click **Save** and open the file in a text editor.
  5. Empty **Unclamp code** and click **Save**.
  6. Click **Remove axis** and **Save**.
- **Expected:** Step 1: "Axis A" appears, parallel to X, turning without limit, with "not known" in both fields of **Centre**. Step 2: the **Limits** row appears with "Needed." beside it. Step 4: the file has one `[[axis.rotary]]` table with `name = "A"`, `parallel_to = "Y"`, no `centre`, `continuous = false`, `direction = "left_hand"`, `clamp = "M10"`, `unclamp = "M11"` and `limits_deg = [-90, 90]`. Step 5: "Needed: the clamp and unclamp codes go together." beside **Unclamp code**, and nothing is saved. Step 6: the table is gone from the file.
- [ ] Pass

### UAT-MCH-08 Undo in the window

- **Preconditions:** UAT-MCH-01 done, with "Router with rotary axis" selected.
- **Steps:**
  1. Type `9000` in **Max cutting feed**, then click in **Max rapid feed** and type `20000`. Click outside the boxes.
  2. Click **Undo change**. Press **Ctrl+Z**.
  3. Press **Ctrl+Y**.
  4. Click **Close**. Click **Keep editing**. Click **Close** again, then **Discard changes**.
  5. Look at the ribbon's **Undo**.
- **Expected:** Step 2: the rapid feed goes back to 15000, then the cutting feed to 10000 (each field's typing is one step). Step 3: the cutting feed is 9000 again. Step 4: the first **Close** shows "This machine has changes that are not saved." with **Discard changes** and **Keep editing**; **Keep editing** leaves the window open; **Discard changes** closes it, and the file is unchanged. Step 5: the project's **Undo** is greyed out (or undoes the last project change, not a machine change).
- [ ] Pass

### UAT-MCH-09 Edit machine… on a Setup, and the checks

- **Preconditions:** A copy of `block` in a work folder, open.
- **Steps:**
  1. Open the Machines window, select "Generic 3-axis router" and click **Make a copy**. Set **Max cutting feed** to `1500` and click **Save**. Close the window.
  2. Choose "Generic 3-axis router (copy)" in **Project machine** on the title bar. Look at the Messages tab.
  3. Right-click "Top" in the Browser and choose **Edit machine…**.
  4. Set **Max cutting feed** to `3000` and click **Save**. Look at the Messages tab.
- **Expected:** Step 2: without calculating, the toolpaths warn that their feed is above the machine's maximum (`param.tool_params.feed.machine_max`, 2000 mm/min against 1500). Step 3: the Machines window opens at "Generic 3-axis router (copy)", with "Used by: The project", and the **Machine id** greyed out with "The project uses this machine, so its id cannot change." Step 4: the warnings go away.
- [ ] Pass

### UAT-MCH-10 How tools are changed

- **Preconditions:** A copy of `flipside` in a work folder, open, with the Machines window open and "Router with rotary axis" selected.
- **Steps:**
  1. Look at **Tool change** under **Tool changer**.
  2. Open the list.
  3. Choose **M6, semi-automatic with touch off**.
  4. Choose **One file with pauses**. Clear **Re-probe Z after each change**, then click **Save** and open `machines/router-4x.machine.toml` in a text editor.
  5. Click **Undo change** three times, then **Save**, and look at the file again.
  6. Close the window. Select the Setup "Top" and look at the bottom of its inspector, then choose **Edit machine…** in the menu **⋯** of the inspector.
- **Expected:** Step 1: it shows "M6, automatic with a tool table", the choice of the machine's file. Step 2: four choices: **One file per tool**, **One file with pauses**, **M6, semi-automatic with touch off** and **M6, automatic with a tool table** (the machine's post extends LinuxCNC). Step 3: under the list, a note says LinuxCNC runs `M6` only with a tool change set up in its INI and HAL files. Step 4: **Re-probe Z after each change** appears, ticked, under the list; the file's `[tool_changer]` table has `style = "pause"` and `reprobe_z = false`, and its comments are kept. Step 5: the list shows **M6, automatic with a tool table** again and the file has `style = "m6_tool_table"` and no `reprobe_z`. Under the list, **Park at program end** is shown in every step, cleared. Step 6: the inspector's last rows include **Tool change** with "M6, automatic with a tool table"; **Edit machine…** opens the Machines window at "Router with rotary axis".
- [ ] Pass

### UAT-MCH-11 Only the choices the post can write

- **Preconditions:** UAT-MCH-01 done.
- **Steps:**
  1. Select "Generic 3-axis router" and click **Make a copy**. Look at **Tool change**.
  2. Choose `fluut/grbl@1` in **Default post**, then open the **Tool change** list.
  3. Set **Default post** back to `fluut/gcode@1`, choose **M6, automatic with a tool table**, then choose `fluut/grbl@1` again.
- **Expected:** Step 1: the copy keeps the built-in machine's **M6, automatic with a tool table**. Step 2: an amber note says the post `fluut/grbl@1` cannot write "M6, automatic with a tool table" and that posting with it is refused; the list offers **One file per tool** and **One file with pauses** (Grbl has no `M6` and no tool table), and still shows the M6 choice until you change it. Step 3: the note goes with `fluut/gcode@1` and comes back with `fluut/grbl@1`.
- [ ] Pass

### UAT-MCH-12 The touch plate and park at program end

- **Preconditions:** UAT-MCH-10 done.
- **Steps:**
  1. With "Router with rotary axis" selected, choose **One file with pauses** and tick **Re-probe Z after each change**. Open **Re-probe with**.
  2. Choose **A probing cycle to the touch plate**. Click **Save**.
  3. Type -20 and -20 in **Touch plate at**, 12.7 in **Plate thickness**, 60 in **Probe feed** and 50 in **Max probe depth**. Tick **Park at program end**, click **Save** and open `machines/router-4x.machine.toml` in a text editor.
  4. Choose `fluut/gcode@1` in **Default post**.
  5. Clear **Re-probe Z after each change**.
  6. Choose `fluut/linuxcnc@1` in **Default post** again, and tick **Homed before each program** in the group Travel.
- **Expected:** While the machine is not homed, amber notes under the list say that the touch plate becomes a stop and that a program does not park. Step 1: two choices, **A stop: you set Z zero** (shown) and **A probing cycle to the touch plate**. Step 2: the rows **Touch plate at** (X and Y), **Plate thickness**, **Probe feed** and **Max probe depth** appear; the save fails and each empty row says "Needed for the touch plate." Step 3: the file has `z_probe = "touch_plate"` under `[tool_changer]`, a `[touch_plate]` table with `position = [-20, -20]`, `thickness = 12.7`, `probe_feed = 60` and `max_depth = 50`, and `[park]` with `at_end = true`; its comments are kept. Step 4: an amber note says `fluut/gcode@1` has no probing cycle, so the re-probe will be a stop with a warning. Step 5: **Re-probe with** and the plate's rows go; **Park at program end** stays. Step 6: the two notes are gone.
- [ ] Pass

### UAT-MCH-13 The project's machine on the title bar

- **Preconditions:** A new project in an empty folder on **Generic 3-axis router** (UAT-PRJ-02), with `block.step` imported and a 3-axis Setup added.
- **Steps:**
  1. Look at the title bar beside the unit badge. Hover the **Project machine** list. Click each stage tab.
  2. Choose **Generic router with rotary axis** in **Project machine**.
  3. Select Setup 1 and look at its inspector.
  4. Click **Undo**.
- **Expected:** Step 1: **Project machine** shows **Generic 3-axis router** on every stage; the hover text says every Setup uses it. Step 2: the title bar shows `*`; the undo step is "Change project machine". Step 3: the inspector has no **Machine** row: the Setup uses the project's machine. Step 4: **Project machine** goes back to **Generic 3-axis router**.
- [ ] Pass

### UAT-MCH-14 Rotary Setups need a project machine with a rotary axis

- **Preconditions:** A new project on **Generic 3-axis router** (UAT-PRJ-02) with `shaft/shaft.step` imported, the **Setup** stage open.
- **Steps:**
  1. Click **New Rotary Setup**, then **New Indexed Setup**.
  2. Click **New 3-axis Setup**. Select it and choose **Rotary** in its **Kind** list.
  3. Choose **Generic router with rotary axis** in **Project machine**. Choose **Rotary** in the **Kind** list of Setup 1 again.
  4. Choose **Generic 3-axis router** in **Project machine**.
  5. Open the project file in a text editor, add `machine = "fluut/generic-3axis-router@1"` under `kind = "rotary"` of Setup 1, save it and open the project again.
- **Expected:** Steps 1 and 2: nothing is added or changed; each time the status bar says that the project's machine `fluut/generic-3axis-router@1` has no rotary axis and to change the project machine first. Step 3: the kind changes. Step 4: the project machine stays **Generic router with rotary axis**; the status bar says the machine has no rotary axis, but the rotary or indexed Setups `Setup 1` need one: change their kind or delete them first. Step 5: the project opens with the warning "unknown key `setup[0].machine` ignored"; the Setup uses the project's machine.
- [ ] Pass

### UAT-MCH-15 The options of the default post

- **Preconditions:** A copy of `block` in a work folder, open, with the Machines window open.
- **Steps:**
  1. Select "Generic 3-axis router" and scroll to **Post options**. Hover the (i) beside **Path control**.
  2. Click **Make a copy**. Choose `fluut/linuxcnc@1` in **Default post** and look at **Post options** again.
  3. Choose **Exact stop** in **Path control** and type `2.5` in **Spindle start delay**. Click **Save** and open `machines/generic-3axis-router-copy.machine.toml` in a text editor.
  4. Close the window, choose "Generic 3-axis router (copy)" in **Project machine** on the title bar, and post.
  5. Open the Machines window at that machine (**Edit machine…**). Click **Use default** beside **Spindle start delay**, and choose **Default (Blend)** in **Path control**. Click **Save** and look at the file.
- **Expected:** Step 1: six rows, greyed out: **Drilling cycles return to**, **Flood coolant code**, **Mist coolant code**, **Path control**, **Path control: blend tolerance** (mm) and **Spindle start delay** (s). The last two have their default and range at the end of the row, "Default: 0. Allowed: 0 or more."; the lists show "Default (M8)", "Default (M7)" and "Default (As the controller is set)". The help explains the three choices. Step 2: **Path control** shows "Default (Blend)", and the blend tolerance says "Default: 0.01." Step 3: the file has a `[post_overrides]` table with `"options.path_control.value" = "exact_stop"` and `"options.spindle_start_delay.value" = 2.5`, and no other option. Step 4: the program has `G61.1` after its header and no `G64`, and `G4 P2.5` after each `S… M3`. Step 5: **Use default** goes away, the empty box shows 0 in grey, and the file has no `[post_overrides]` table.
- [ ] Pass

### UAT-MCH-16 Wrong option values, and inches

- **Preconditions:** UAT-MCH-15 done, with "Generic 3-axis router (copy)" selected.
- **Steps:**
  1. Type `soon` in **Spindle start delay**, then `-1`. Click **Save**.
  2. Click **Use default**. Type `0.05` in **Path control: blend tolerance** and click **Save**.
  3. Click the **mm** badge in the title bar to switch the project to inches, and look at the form. Type `3` in **Spindle start delay**, click **Save** and look at the file.
  4. Type `0.002` in the blend tolerance, click **Save** and look at the file. Switch the project back to mm.
- **Expected:** Step 1: the text is red and the end of the row says "Not a number.", then "Must be 0 or more."; **Save** says to correct the fields marked in red, and the file does not change. Step 2: the file has `"options.blend_tolerance.value" = 0.05`. Step 3: the tolerance is 0.001969 in and its default 0.000394; the delay is still in s. The file has the delay, and still `0.05` for the tolerance. Step 4: the file has `"options.blend_tolerance.value" = 0.0508`.
- [ ] Pass

### UAT-MCH-17 An option of your own post

- **Preconditions:** A copy of `block` in a work folder. Make a folder `posts` beside `block.fluut` with `air.post.toml`:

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
  unit    = "s"
  label   = "Air build-up"
  help    = "How long to wait at the <b>start</b>."

  [options.beep]
  type    = "bool"
  default = false
  help    = "Beep when the program ends."

  [options.relay]
  type          = "choice"
  choices       = ["P0", "P1"]
  default       = "P0"
  choice_labels = { P0 = "First relay", P1 = "Second relay" }
  help          = "The output of the air valve."

  [blocks.header]
  mode  = "append"
  lines = ["G4 P[option.air_seconds]"]
  ```
- **Steps:**
  1. Open `block.fluut` and the Machines window. Make a copy of "Generic 3-axis router" and choose `user/air@1` in **Default post**. Look at **Post options**, and hover the (i) of **Air build-up**.
  2. Type `5` in **Air build-up**, choose **Yes** in **beep** and **Second relay** in **relay**. Click **Save** and look at the file.
  3. Choose the copy in **Project machine** and post.
- **Expected:** Step 1: the seven options of `fluut/linuxcnc` and three more: **Air build-up** (s, "Default: 2. Allowed: 0 to 60."), **beep** ("Default (No)") and **relay** ("Default (First relay)"). The help shows `<b>start</b>` as it is written. Step 2: the file has `"options.air_seconds.value" = 5`, `"options.beep.value" = true` and `"options.relay.value" = "P1"`. Step 3: the header has `G4 P5`.
- [ ] Pass

### UAT-MCH-18 Values written by hand

- **Preconditions:** UAT-MCH-17 done, and the project closed. In a text editor, replace the `[post_overrides]` table of the copy's file with:

  ```toml
  [post_overrides]
  # Our own macros.
  "dialect.add_m_codes" = ["M110"]
  "options.air_seconds.value" = "soon"   # ask Sam
  "options.laser_power.value" = 50       # for the laser post
  ```
- **Steps:**
  1. Open the project and the Machines window at the copy. Look at **Post options**.
  2. Change **Machine name** to `Air router` and click **Save**.
  3. Type `7` in **Air build-up**, click **Save** and look at the file.
- **Expected:** Step 1: **Air build-up** shows `"soon"` in red with "Not a number."; nothing in the file has changed. Under the options, a line says that the file also gives a value to laser_power, which the post `user/air@1` does not have, and that it is kept. Step 2: nothing is saved: the note says to correct the fields marked in red. Step 3: the file has the new name and `"options.air_seconds.value" = 7   # ask Sam`; the comment, the `dialect.add_m_codes` line and the `laser_power` line are as you wrote them.
- [ ] Pass

### UAT-MCH-19 Another default post

- **Preconditions:** UAT-MCH-18 done. Set **Spindle start delay** to `3` and click **Save**.
- **Steps:**
  1. Choose `fluut/linuxcnc@1` in **Default post**. Look under the list, and at **Post options**.
  2. Choose `user/air@1` again.
  3. Choose "(no post)".
  4. Choose `fluut/linuxcnc@1`, click **Save** and look at the file.
  5. Click **Undo change** until **Default post** shows `user/air@1`, and click **Save**.
- **Expected:** Step 1: an amber note says that `fluut/linuxcnc@1` does not have these options, so **Save** takes their values out of the file: Air build-up (7 s). **Spindle start delay** is still 3. Step 2: the note goes, and **Air build-up** is 7. Step 3: no options, and "Choose a default post to see its options. Values in the file are kept." Step 4: the file has the delay, the `laser_power` line and the `dialect.add_m_codes` line, and no `air_seconds`; the note is gone. Step 5: **Air build-up** is 7 again, and so it is in the file.
- [ ] Pass

### UAT-MCH-20 Saving in inches changes only what you edited

- **Preconditions:** A project in inches, with a machine file of your own in its `machines/` folder (a copy of "Generic 3-axis router") that has the line `max_cut = 10000.00032` in `[feed]` and `x = [0, 1220]` in `[travel]` (edit the copy in a text editor, then reopen the project).
- **Steps:**
  1. Open the Machines window at the copy and look at **Max cutting feed** and **X travel**.
  2. Change **Machine name** only, and click **Save**. Look at the file.
  3. Type `1` in **Max cutting feed**, then type its old text back. Click **Save** and look at the file.
- **Expected:** Step 1: the feed shows 393.7008 in/min and the travel 0 and 48.0315. Step 2: the file differs from before only in the `name` line; `max_cut = 10000.00032` and `x = [0, 1220]` are as they were. Step 3: still the same lines.
- [ ] Pass

### UAT-MCH-21 Make a machine in the user folder

- **Preconditions:** A copy of `flipside` in a work folder. FluutCAM started with the environment variable `FLUUT_DATA_DIR` set to an empty folder, `userdata`, so the user folder is `userdata`. `flipside.fluut` open and the Machines window open.
- **Steps:**
  1. Select "Generic 3-axis router" and click **Make a copy in the user folder**.
  2. Look at the list, the form and the note at the bottom of the window.
  3. Look in `userdata/machines` and in the project's `machines` folder.
  4. Change **Max cutting feed** to `8000` and click **Save**. Look at the file in `userdata/machines`.
  5. Close the window and click a Setup's **Machine** list (or the **Project machine** list on the title bar).
- **Expected:** Step 2: the list gains "Generic 3-axis router (copy)" (`user/generic-3axis-router-copy@1 · User folder`), selected. The form says "In the user folder:" and the whole path of the file, and "Extends fluut/generic-3axis-router@1: an empty field takes its value." The note says "Made user/generic-3axis-router-copy in" and the path. Step 3: `userdata/machines/generic-3axis-router-copy.machine.toml` is there, and the project's `machines` folder has no such file. Step 4: **Save** works as for a project machine; the file now has `max_cut = 8000`. Step 5: the machine is in the list.
- [ ] Pass

### UAT-MCH-22 A machine in the user folder is found by another project

- **Preconditions:** UAT-MCH-21 done. A copy of `block` (on the generic 3-axis router), in another work folder. FluutCAM still started with `FLUUT_DATA_DIR` set to `userdata`.
- **Steps:**
  1. Open `block.fluut`. Click **Machines** on the Library tab.
  2. Look at the list.
  3. Choose "Generic 3-axis router (copy)" in the **Project machine** list on the title bar.
  4. Calculate all and Post.
- **Expected:** Step 2: the list has "Generic 3-axis router (copy)" marked `· User folder`, and "Not used by the project". The project's own `machines` folder has nothing to do with it. Step 3: the project machine changes (one undo step). Step 4: both work; the G-code's header names `user/generic-3axis-router-copy@1.0`.
- [ ] Pass

### UAT-MCH-23 Copy between the project and the user folder, and the order

- **Preconditions:** UAT-MCH-21 done, `flipside.fluut` open (its project machine is "Router with rotary axis", `shop/router-4x@1`), the Machines window open.
- **Steps:**
  1. Select "Router with rotary axis" and click **Copy to the user folder**.
  2. Select the new machine (`user/router-4x-copy@1`, from the user folder). Look at its buttons.
  3. Click **Copy to the project**.
  4. Close FluutCAM. In `userdata/machines` make a copy of `generic-3axis-router-copy.machine.toml` named `same.machine.toml` and, in the project's `machines` folder, a copy of the same file named `same.machine.toml`. In the project's file change the `name` line to `name = "From the project"`; in the user folder's file leave it. Start FluutCAM again and open the project and the Machines window.
- **Expected:** Step 1: a new machine `user/router-4x-copy@1 · User folder` is made with a full copy of the file, comments included. Step 2: the form has **Copy to the project** and no **Copy to the user folder**. Step 3: the project's `machines` folder gains `router-4x-copy-copy.machine.toml`, and the list has it marked `· Project`. Step 4: two machines have the id `user/generic-3axis-router-copy@1`: the one marked `· User folder` says "Replaced: a machine with the same id in a folder that comes first…" under its name, and the one marked `· Project`, "From the project", is the one projects use.
- [ ] Pass

### UAT-MCH-24 No user folder

- **Preconditions:** A computer where FluutCAM cannot find a user folder (the environment variables `FLUUT_DATA_DIR`, `LOCALAPPDATA` and `HOME` all unset).
- **Steps:**
  1. Open a project and the Machines window. Select "Generic 3-axis router".
- **Expected:** **Make a copy** works; **Make a copy in the user folder** and **New machine in the user folder from…** are greyed out.
- [ ] Pass

### UAT-MCH-25 The highest speed of a rotary axis

- **Preconditions:** UAT-MCH-02 done, with "Generic 3-axis router (copy)" selected, or any editable machine.
- **Steps:**
  1. Under **Rotary axes**, click **Add rotary axis**. Look for **Highest speed**.
  2. Type `0`, then `abc`, then `12.5`.
  3. Click **Save** and open the file in a text editor.
  4. Click the (i) beside **Highest speed**.
  5. Empty **Highest speed** and click **Save**.
  6. Select "Router with rotary axis" (built in) and look at its rotary axis.
- **Expected:** Step 1: a row **Highest speed**, empty, with `rev/min` beside it. Step 2: `0` gives "Must be more than 0."; `abc` gives "Not a number."; `12.5` no error. Step 3: the axis table has the line `max_rpm = 12.5`. Step 4: the help says that near the axis a feed turns the part fast, that a longer time is given to such cuts with a warning, and that an empty field means no limit. Step 5: the line is gone from the file. Step 6: **Highest speed** reads 20 and cannot be edited.
- [ ] Pass

### UAT-MCH-26 Unwind after a toolpath

- **Preconditions:** UAT-MCH-02 done, with a copy of "Router with rotary axis" selected (its axis A turns without limit), and a project with a rotary Setup whose toolpath is a spiral of many turns (`rotary_spiral`), followed by a second toolpath in the same Setup.
- **Steps:**
  1. Under **Rotary axes**, look for **Unwind after a toolpath**, and click the (i) beside it.
  2. Click **Save**, post the project, and look in the program for the first `A` word after the spiral ends (the line `G0 X… A…` with the next toolpath's name above it).
  3. Tick **Unwind after a toolpath**, click **Save**, and post again.
  4. Look at the time estimate of the first toolpath (the timeline or the toolpath's row), with and without the tick.
  5. Turn off **Turns without limit**, give **Limits** of -100000 and 100000, and look for the row again.
  6. Select "Router with rotary axis" (built in).
- **Expected:** Step 1: a check box, off, with the help saying that off takes the nearest angle (never more than half a turn) and on turns back as an axis with limits does. Step 2: the angle is within half a turn of the end of the spiral and is the same angle on the part as the next toolpath's start (for a spiral ending at `A31320` and a toolpath starting at 270 degrees: `A31230` or `A31590`, not `A270`). Step 3: the first `A` word after the spiral is the toolpath's own start (`A270`), and the axis turns the many turns back. Step 4: with the tick, the estimate is longer by the time of the turn back at the axis's highest speed; without it, nothing is added. Step 5: the row is gone: an axis with limits always turns back. The file has `unwind = true` only if you ticked it. Step 6: the row is there, off, and cannot be edited.
- [ ] Pass

### UAT-MCH-27 A machine that is homed, or not

- **Preconditions:** UAT-MCH-02 done, with a copy of "Router with rotary axis" selected. A project on that machine with two tools and a toolpath of each.
- **Steps:**
  1. Look at **Homed before each program** under **Travel**, and click the (i) beside it.
  2. Choose **One file with pauses** and tick **Park at program end**. Read the notes under the tool changer. Save, post the project, and look for `G53`, `G28` and `G30`.
  3. Tick **Homed before each program**, save, and open the machine file in a text editor. Post again and read the first lines, the tool change and the end.
  4. Choose **Automatic (ATC)** in **Kind**.
  5. Undo until the box is empty again.
- **Expected:** Step 1: the box is empty, and the help says when to turn it on. Step 2: an amber note says that the program does not park. The program has none of the three codes, and the list has the warnings "safe retracts in work coordinates" and "parks left out", which name the setting. Step 3: the file has `homed = true` above the first table, with its comments kept. The program has a comment that says to home the machine first, and the list has the warning "home the machine before you run this program". The tool goes up with `G53 G0 Z0` at the start, before and after the pause, and at the end. Step 4: the box is ticked and grey. Step 5: each change is one step.
- [ ] Pass

### UAT-MCH-28 A machine that changed in its file is not saved over

- **Preconditions:** UAT-MCH-02 done.
- **Steps:**
  1. Open the Machines window and select the copy.
  2. Open its file in a text editor, set `max_cut` under `[feed]` to another value, and save the file.
  3. In the window change the machine's name and click **Save**. Look at the file.
  4. Click **Load the new values**. Change the name again and click **Save**.
- **Expected:** Step 3 says "Not saved: this machine, or the one it extends, has changed in its file", and the file is as you left it in step 2. After step 4 the form has the feed of step 2, and the file has that feed and the new name.
- [ ] Pass

### UAT-MCH-29 The position of the rotary axis is given and cleared

- **Preconditions:** A project open and the Machines window open.
- **Steps:**
  1. Select "Generic router with rotary axis" and look at **Centre** under **Rotary axes**. Click the (i) beside it.
  2. Click **Make a copy**. Type `-85` in the **Z** field of **Centre**, leave **Y** empty and click **Save**. Open the file in a text editor.
  3. Empty the **Z** field, click **Save** and look at the file.
  4. Choose **Parallel to Y** in **Turns about**, look at **Centre**, and choose **Parallel to X** again.
- **Expected:** Step 1: a field for Y and one for Z, both with "not known" in grey. The help says how to measure Y and Z, that only the checks against the travel use them, and that no number in a program depends on them. Step 2: no error; the axis table in the file has `centre = { z = -85 }`. Step 3: the field shows "not known", and the file has no `centre`. Step 4: the fields are X and Z, then Y and Z again.
- [ ] Pass

### UAT-MCH-30 A new travel asks to check the position

- **Preconditions:** UAT-MCH-29 done, with the copy selected and saved with **Z** of **Centre** at `-85`.
- **Steps:**
  1. Type `-100` in the min box of **Z travel** and look below the rotary axis.
  2. Type `-60` in the **Z** field of **Centre**.
  3. Click **Undo change**, then empty the **Z** field.
  4. Undo until the form has no changes. Click **New machine from…** and choose this copy. In the new machine, change **Z travel**.
- **Expected:** Step 1: an amber note says that you changed the travel (Z) and asks to check that the axis still stands where **Centre** says. Steps 2 and 3: the note goes away with the new value, comes back with the undo, and goes away with the empty field. Step 4: the new machine has `-85` in **Z**, and the note appears as in step 1.
- [ ] Pass

### UAT-MCH-31 A machine that extends another does not take a position with another travel

- **Preconditions:** UAT-MCH-29 done, with the copy saved with **Y** of **Centre** at `500` and **Z** at `-85`. FluutCAM closed. In the `machines` folder of the project make a file `child.machine.toml` with `format = "fluut.machine/1"`, `id = "user/child"`, `version = "1.0"`, `name = "Child"` and `extends = "user/generic-4axis-router-copy@1"`.
- **Steps:**
  1. Open the project and select "Child" in the Machines window. Look at **Centre**.
  2. Close FluutCAM, add `[travel]` with `z = [-100, 0]` to the file, and look again.
  3. Type `-60` in the **Z** field, click **Save**, select another machine and come back.
  4. Empty both fields of **Centre**, click **Save**, select another machine and come back.
- **Expected:** Step 1: 500 and -85. Step 2: 500 and "not known". Step 3: 500 and -60. Step 4: both "not known", although the machine it extends gives them.
- [ ] Pass

### UAT-MCH-32 The shipped definitions are files

- **Preconditions:** FluutCAM closed. No folder `built-in` in the [user folder](Machines-and-Posts#the-user-folder-definitions-shared-by-all-projects) (rename one that is there and put it back after UAT-MCH-36).
- **Steps:**
  1. Start FluutCAM and click **Open application data** on the Library tab. Look in the folder `built-in`.
  2. Open `posts/linuxcnc.post.toml` in a text editor and close it again.
- **Expected:** Step 1: the folders `posts` (with `mixin` in it), `machines`, `tools` and `fonts` and the file `originals.toml`. Step 2: the post is text that you can read, with comments that explain it.
- [ ] Pass

### UAT-MCH-33 A changed post counts at once, and the program says so

- **Preconditions:** UAT-MCH-32 done. A copy of `block` open in FluutCAM, calculated, with the post `fluut/linuxcnc`.
- **Steps:**
  1. Post, and keep the file.
  2. In `built-in/posts/linuxcnc.post.toml` change the text after `name` to "My LinuxCNC", save the file and click in the FluutCAM window. Click **Posts** on the Library tab and wait a few seconds.
  3. Post to another file and compare the two.
- **Expected:** Step 1: no line of the program has "Changed built-in". Step 2: the post is called "My LinuxCNC" in the list, without **Reload**. Step 3: the header of the second file has the line `(Changed built-in post: fluut/linuxcnc)`.
- [ ] Pass

### UAT-MCH-34 An error in a changed post

- **Preconditions:** UAT-MCH-33 done, with the project open.
- **Steps:**
  1. Type `[` on a line of its own at the end of `linuxcnc.post.toml`, save, and click in the FluutCAM window. Look at the Messages tab and the Posts window.
  2. Post with `fluut/linuxcnc`, then choose `fluut/gcode` and post again.
- **Expected:** Step 1: a warning `def.builtin.broken` with the file, the line and the mistake; the post says "This post cannot be used:" with the same text. Step 2: the first is refused with the file and the line, and no file is written; the second works.
- [ ] Pass

### UAT-MCH-35 A changed tool and machine make toolpaths out of date

- **Preconditions:** A project on the generic 3-axis router with a calculated toolpath that uses the "6 mm flat end mill" of the starter tools.
- **Steps:**
  1. In `built-in/tools/starter.tools.toml` change the diameter of the tool to `6.2`, save, and click in the FluutCAM window.
  2. Calculate, then change `max_cut` in `built-in/machines/generic-3axis-router.machine.toml` and save.
- **Expected:** After each step the toolpath is out of date within a few seconds.
- [ ] Pass

### UAT-MCH-36 Back to the originals

- **Preconditions:** UAT-MCH-33 to 35 done.
- **Steps:**
  1. Delete `linuxcnc.post.toml`, `starter.tools.toml` and `generic-3axis-router.machine.toml` in `built-in`, and click in the FluutCAM window.
  2. Post with `fluut/linuxcnc`.
  3. Put a file `mine.post.toml` in `built-in/posts`. Close FluutCAM, start it and open the project.
- **Expected:** Step 1: the message of UAT-MCH-34 goes away and the post has its old name. Step 2: the program has no line with "Changed built-in". Step 3: the three files are there again, and Messages has a warning `def.builtin.unknown_file` that says where your own definitions belong.
- [ ] Pass

---

### UAT-MCH-37 Change a built-in machine in the window

- **Preconditions:** `flipside.fluut` open, the Machines window open, no file of `built-in` changed.
- **Steps:**
  1. Select "Generic 3-axis router", set **Max rapid feed** to `1234` and click **Save**.
  2. Open the file in `built-in/machines` in a text editor.
- **Expected:** Step 1: the row and the pane say **Changed**; **Show differences** and **Reset to original** are enabled. Step 2: `max_rapid = 1234`, and the comments of the file are still there.
- [ ] Pass

### UAT-MCH-38 Show differences and Reset to original

- **Preconditions:** UAT-MCH-37 done.
- **Steps:**
  1. Click **Show differences**. Select a line of the list and copy it.
  2. Close it. Right-click the row and click **Reset to original**, then **Keep my file**.
  3. Click **Reset to original** and **Reset**.
- **Expected:** Step 1: the old line of `max_rapid` is marked `-`, the new one `+`, with line numbers; the text can be pasted. Step 2: nothing changes. Step 3: the mark is gone, and the field shows 15000.
- [ ] Pass

### UAT-MCH-39 A built-in post and a mixin

- **Preconditions:** A project open, the Posts window open.
- **Steps:**
  1. Select "LinuxCNC" and click **Open in text editor**. Add a comment, save.
  2. In `built-in/posts/mixin/inch.post.toml` add a comment, save and wait a few seconds.
  3. Select the mixin and click **Reset to original**, then **Reset**.
- **Expected:** Step 1: "LinuxCNC" says **Changed** within a few seconds. Step 2: a row "Inch programs" with **Changed** appears. Step 3: the row goes.
- [ ] Pass

### UAT-MCH-40 Repair a broken file

- **Preconditions:** A project open.
- **Steps:**
  1. Type `[` on a line of its own at the end of `built-in/machines/generic-3axis-router.machine.toml` and save. Look at the Messages tab.
  2. Click **Show differences** beside the warning, then close it. Open the Machines window, select the machine and **Reset to original**.
- **Expected:** Step 1: the warning names the line and says to use **Reset to original**. Step 2: the machine works again and the warning is gone.
- [ ] Pass

### UAT-MCH-41 A newer original after an update

- **Preconditions:** UAT-MCH-37 done. FluutCAM closed. In `built-in/originals.toml`, change one character of the `original` value of `machines/generic-3axis-router.machine.toml`.
- **Steps:**
  1. Start FluutCAM, open a project and look at Messages.
  2. Open the Machines window and click **Keep mine** on the machine. Restart.
  3. Repeat the change of `originals.toml` and click **Take the new original**, then **Reset**.
- **Expected:** Step 1: one warning `def.builtin.newer` with **Show differences**; the machine is marked **Newer original**. Step 2: the file is as before, the warning is gone and does not come back. Step 3: the file is the original.
- [ ] Pass

### UAT-MCH-42 Show in folder

- **Preconditions:** `flipside.fluut` open, the Machines window open.
- **Steps:**
  1. Select "Generic 3-axis router" and click **Show in folder**. Do the same with "Router with rotary axis", and in the Posts and Tools windows.
- **Expected:** Each time the file manager opens the folder that has the file.
- [ ] Pass

### UAT-MCH-43 No folder that can be written to

- **Preconditions:** FluutCAM closed. Replace the folder `built-in` with an ordinary file of that name (rename the folder first).
- **Steps:**
  1. Start FluutCAM, open a project and the Machines window. Select "Generic 3-axis router".
  2. Remove the file and put the folder back.
- **Expected:** Step 1: an amber line says that editing is off and why; the fields cannot be typed in; **Reset to original** is not offered.
- [ ] Pass
