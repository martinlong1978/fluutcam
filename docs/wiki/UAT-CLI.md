# UAT: Command line

Tests of the `fluut` program. Part of the [user acceptance tests](UAT). Test files: copies of the `block`, `boss` and `shaft` projects in a work folder. Open a terminal in the work folder with `fluut` on the path (see [Install](Install)). After each command check its exit status: `echo $?` in a Unix shell, `echo %ERRORLEVEL%` in `cmd`, `$LASTEXITCODE` in PowerShell. See [Command line](Command-Line) for the commands.

---

### UAT-CLI-01 Version

- **Steps:**
  1. Run `fluut --version`.
- **Expected:** One line, `fluut `, the version under test (for example `0.2.0-beta.1`), then a build id in brackets. Exit status 0. Write the line on the record sheet.
- [ ] Pass

### UAT-CLI-02 Help

- **Steps:**
  1. Run `fluut --help`.
- **Expected:** The usage lines for `calc`, `sim`, `post`, `run`, `tools import`, `posts import` and `update-check`. Exit status 0.
- [ ] Pass

### UAT-CLI-03 Calculate

- **Preconditions:** A copy of `block`.
- **Steps:**
  1. Run `fluut calc block.fluut`.
- **Expected:** Three lines, for "Pocket", "Pocket floor raster" and "Cut out", each saying `calculated` with cut and rapid lengths and a time. Pocket reads `cut 3494.6 mm, rapid 324.6 mm, time 1:46`. Then one warning for t3 (`param.heights.below_stock`). Exit status 0, because warnings do not fail the command.
- [ ] Pass

### UAT-CLI-04 Simulate

- **Preconditions:** A copy of `block`.
- **Steps:**
  1. Run `fluut sim block.fluut`.
- **Expected:** The `calc` lines, then a line starting `s1 "Top": simulated at 0.2 mm`, with 3 toolpaths and a time of 3:23, and the rest figures (`rest 58.9 mm³ on the part`). Exit status 0.
- [ ] Pass

### UAT-CLI-05 Simulate with a finer grid

- **Preconditions:** A copy of `block`.
- **Steps:**
  1. Run `fluut sim block.fluut --error 0.1`.
- **Expected:** The simulation line says `simulated at 0.2 mm` (the grid is twice the error). Run it with `--error 0.2` too: the line says `simulated at 0.4 mm`, and the rest figures differ a little.
- [ ] Pass

### UAT-CLI-06 Post

- **Preconditions:** A copy of `block`.
- **Steps:**
  1. Run `fluut post block.fluut --post fluut/linuxcnc -o block.ngc`.
- **Expected:** The calculation lines, then `wrote block.ngc`. Exit status 0. The file starts with `(FluutCAM <version>)`, the version under test.
- [ ] Pass

### UAT-CLI-07 Each built-in post

- **Preconditions:** A copy of `block`.
- **Steps:**
  1. Run `fluut post` for `fluut/gcode`, `fluut/grbl` and `fluut/linuxcnc`, each with its own output name.
- **Expected:** Three files are written, exit status 0 each time. The Grbl file has `M0 (Change to T1` lines and no `M6`. The other two have `T1 M6`.
- [ ] Pass

### UAT-CLI-08 Fixed date and time

- **Preconditions:** A copy of `block`.
- **Steps:**
  1. Run `fluut post block.fluut --post fluut/linuxcnc -o a.ngc --date 2026-11-01 --time 12:00:00`, then again with `-o b.ngc`.
  2. Compare `a.ngc` and `b.ngc`.
- **Expected:** The files are identical, byte for byte.
- [ ] Pass

### UAT-CLI-09 Run a script

- **Preconditions:** A file `t.rhai` with the lines `print("hello");` and `fluut.exit(5);`.
- **Steps:**
  1. Run `fluut run t.rhai block.fluut`.
- **Expected:** `hello` prints and the exit status is 5: a script sets its own status with `fluut.exit`.
- [ ] Pass

### UAT-CLI-10 A script with a syntax error

- **Preconditions:** A file `bad.rhai` containing `let x = ;`.
- **Steps:**
  1. Run `fluut run bad.rhai block.fluut`.
- **Expected:** An error on the error stream that names `bad.rhai`, the line and the position, for example `bad.rhai:1: Unexpected ';' (line 1, position 9)`. Exit status 1.
- [ ] Pass

### UAT-CLI-11 A script that posts

- **Preconditions:** A script from the [Scripting](Scripting) page that opens the project, calculates and posts to the path given after `--`.
- **Steps:**
  1. Run `fluut run job.rhai block.fluut -- out.ngc`.
- **Expected:** `out.ngc` is written. Writing to a path not listed after `--` and outside the project folder is refused.
- [ ] Pass

### UAT-CLI-12 Missing project

- **Steps:**
  1. Run `fluut calc nothing.fluut`.
- **Expected:** `error model.project.load: cannot read nothing.fluut: ...` on the error stream, followed by the system's reason. Exit status 1.
- [ ] Pass

### UAT-CLI-13 Missing post options

- **Steps:**
  1. Run `fluut post block.fluut`.
- **Expected:** The message `fluut: post needs --post <id> and -o <file>` and the usage lines. Exit status 2.
- [ ] Pass

### UAT-CLI-14 Unknown post

- **Steps:**
  1. Run `fluut post block.fluut --post nope/x -o x.ngc`.
- **Expected:** `error post.load: nope/x: definition not found: nope/x`. Exit status 1. No `x.ngc` is written.
- [ ] Pass

### UAT-CLI-15 No project given

- **Steps:**
  1. Run `fluut calc` with no project.
- **Expected:** `fluut: no project file`, the usage lines, and exit status 2.
- [ ] Pass

### UAT-CLI-16 Missing tool library

- **Steps:**
  1. Run `fluut calc block.fluut --tools nope.toml`.
- **Expected:** `error model.tools.load: nope.toml: ...` and exit status 1.
- [ ] Pass

### UAT-CLI-17 A rotary part

- **Preconditions:** A copy of `shaft`.
- **Steps:**
  1. Run `fluut calc shaft.fluut`.
  2. Run `fluut sim shaft.fluut`.
  3. Run `fluut post shaft.fluut --post fluut/linuxcnc-4x -o shaft.ngc`.
- **Expected:** The calculation lists five calculated toolpaths. `sim` prints `s1 "Turn": simulated at 0.2 mm in ... s; 4 toolpaths` with the rest on the part, no `error` lines, and exits with status 0. `post` writes `shaft.ngc` with A words.
- [ ] Pass

### UAT-CLI-18 Update check

- **Steps:**
  1. Run `fluut update-check`.
- **Expected:** In a build with no update key (built from a commit before 2026-11-28): `fluut: no update key in this build` and exit status 3. In a build with the key, it states whether a newer version exists and exits 0, or exits 1 if the check failed. The program does not download or install anything.
- [ ] Pass

### UAT-CLI-19 Run from another folder

- **Steps:**
  1. Run `fluut calc` with the full path to the project from a different folder.
  2. Run `fluut post <full path> --post fluut/gcode -o out.ngc` from that folder.
- **Expected:** Both work. `out.ngc` is written in the folder you ran from.
- [ ] Pass

### UAT-CLI-20 Update check channel option

- **Steps:**
  1. Run `fluut update-check --channel nightly`.
  2. Run `fluut update-check --channel`.
  3. Run `fluut update-check --channel beta`.
- **Expected:** Steps 1 and 2: `fluut: --channel needs stable or beta` followed by the usage lines, exit status 2, and no network use. Step 3: as UAT-CLI-18 (in a build with no update key: `fluut: no update key in this build`, status 3; with a key, the answer for the beta list or a failure message with status 1 if no beta release exists yet).
- [ ] Pass

### UAT-CLI-21 Update a linked model

- **Preconditions:** The linked-model test files and project of [UAT-IMP-26](UAT-Import#linked-models), saved as `my-part.fluut` with the design at `1-block.craftx` and a `Pocket` toolpath on the floor.
- **Steps:**
  1. Copy `2-hole.craftx` over `design/block.craftx`. Run `fluut model update my-part.fluut` and look at the exit status.
  2. Run it again.
  3. Run `fluut model update my-part.fluut --model g9`.
- **Expected:** Step 1 prints `g1 ../design/block.craftx: revision 1 -> 2`, a line that starts with `exact` and says `t1 "Pocket" (geometry.drive_faces): the face` `F2:floor` `was found by its name`, then `1 picks: 1 exact; 0 toolpaths broken` and `saved my-part.fluut`; exit status 0. The project file now says `revision = "2"`. Step 2 also prints "the file has not changed", status 0. Step 3: an error that `g9` is not in the project, and "the project's models are: g1", status 2.
- [ ] Pass

### UAT-CLI-22 A linked model update with a missing pick

- **Preconditions:** The project of [UAT-IMP-30](UAT-Import#linked-models) before its step 1, saved as `my-part.fluut` (a contour `Edge` on the corner edge).
- **Steps:**
  1. Copy `3-fillet.craftx` over `design/block.craftx`. Run `fluut model update my-part.fluut`.
  2. Run `fluut calc my-part.fluut`.
  3. Run `fluut model update` on a project with no `.craftx` model.
- **Expected:** Step 1 prints a line starting with `missing` that names the toolpath `Edge`, the edge `F1:side:l1|F1:side:l2`, where it was, and "the toolpath is broken until you pick it again", then `1 toolpath broken`; exit status 1, and the project is saved with the pick kept. Step 2 shows the toolpath as broken with `model.pick.missing`, status 1. Step 3: `model.link.none`, status 2.
- [ ] Pass

### UAT-CLI-23 Recover after a crash

- **Preconditions:** A crash left changes for `my-part.fluut` (UAT-PRJ-27 step 2), or a run of `fluut run` on it was stopped with `kill -9`/Task Manager before it ended.
- **Steps:**
  1. Run `fluut run job.rhai my-part.fluut`, with any script, and look at the exit status.
  2. Run `fluut model update my-part.fluut`.
  3. Run `fluut recover my-part.fluut --discard`, then `fluut recover my-part.fluut`.
  4. Make the same crash again and run `fluut recover my-part.fluut`.
- **Expected:** Steps 1 and 2 print that the project has unsaved changes left by a session that did not end properly, and name both `fluut recover` forms; exit status 2, and the project and the `.fluut-autosave` file are unchanged. Step 3: the first command says it discarded the changes, the second says there is nothing to recover; both exit 0. Step 4 says it recovered the changes and saved the project, exit 0; the project file now holds the changes and the `.fluut-autosave` file is gone.
- [ ] Pass

### UAT-CLI-24 A script run that ends leaves nothing behind

- **Preconditions:** A project `my-part.fluut` with no journal and a script that changes a toolpath and does not save.
- **Steps:**
  1. Run `fluut run job.rhai my-part.fluut`.
  2. Look in the project folder, then run `fluut recover my-part.fluut`.
- **Expected:** The run ends normally and the project file is unchanged. There is no `.fluut-autosave` file, and `fluut recover` says there is nothing to recover.
- [ ] Pass

### UAT-CLI-25 A closed output pipe ends the command quietly

- **Preconditions:** A script `long.rhai` that prints many lines (`for i in 0..300000 { print(`line ${i}`); }`). The crash folder has no unseen report.
- **Steps:**
  1. Run `fluut run long.rhai | head -n 1` (in PowerShell: `fluut run long.rhai | Select-Object -First 1`).
  2. Look at the exit status of `fluut` itself (bash: `${PIPESTATUS[0]}`).
  3. Look in the crash folder, then run `fluut --version`.
- **Expected:** The command prints its first line and ends with no panic text and no message about a crash report. The status of `fluut` is 0. The crash folder holds no new report, and `fluut --version` does not say that the last run crashed.
- [ ] Pass

### UAT-CLI-26 The command line uses the kept toolpaths

- **Preconditions:** UAT-PRJ-42 done: `block.fluut` with its `block.fluut-cache` folder. A second copy of `block` in another folder, never opened in the window.
- **Steps:**
  1. Run `fluut calc block.fluut` in the first folder.
  2. Run `fluut calc block.fluut` in the second folder, twice, and list that folder.
- **Expected:** Step 1: every toolpath says `up to date`, at once. Step 2: every toolpath says `calculated` both times, and the second folder has no `block.fluut-cache` folder.
- [ ] Pass

### UAT-CLI-27 Commands that write a project wait for the window

- **Preconditions:** A copy of the `block` reference project, open in FluutCAM.
- **Steps:**
  1. Run `fluut model update block.fluut`, `fluut recover block.fluut` and `fluut run job.rhai block.fluut` (any script).
  2. Run `fluut calc block.fluut`.
  3. Close the window and repeat step 1.
- **Expected:** Step 1: each prints that `block.fluut` is open in FluutCAM, with the user, the computer, the process number and the time, says to close it there first, and exits with status 2; the project file is unchanged. Step 2 works as usual. Step 3: the commands run as usual (`recover` says there is nothing to recover).
- [ ] Pass

### UAT-CLI-28 The user folder on the command line

- **Preconditions:** A copy of the `block` reference project in a work folder, with its `tools` folder moved out: move `tools/shop.toml` into a new folder `mine/tools/`. An empty folder `empty`. (Set `FLUUT_DATA_DIR` to `empty` in the terminal, so the test does not read your own user folder.)
- **Steps:**
  1. Run `fluut calc block.fluut`.
  2. Run `fluut calc block.fluut --user-dir mine`.
  3. Run `fluut --user-dir mine calc block.fluut`.
  4. Set `FLUUT_DATA_DIR` to `mine` and run `fluut calc block.fluut`. Then run `fluut calc block.fluut --user-dir none`.
  5. Run `fluut calc block.fluut --user-dir`.
- **Expected:** Step 1: an error, exit status 1: the tool library `shop` is not found. Steps 2 and 3: the toolpaths are calculated, exit status 0: the user folder `mine` has the library. Step 4: the first run calculates (the data folder is the user folder); the second fails as in step 1. Step 5: `--user-dir needs a value` and the usage, exit status 2.
- [ ] Pass

### UAT-CLI-29 The command line never uses an out-of-date result

- **Preconditions:** Steps 1 and 2 of UAT-PRJ-47 done, FluutCAM closed. A copy of the work folder without its `block.fluut-cache` folder.
- **Steps:**
  1. Run `fluut post block.fluut -o out.nc --date 2026-01-01 --time 12:00:00` in both folders and compare the two `out.nc` files.
  2. Run `fluut calc block.fluut` in the first folder.
- **Expected:** Step 1: "Pocket" says `calculated` in both folders, and the two programs are the same. Step 2: every toolpath says `up to date`.
- [ ] Pass

### UAT-CLI-30 A program for a sheet

- **Preconditions:** The folder `sheet` of the reference projects, copied to a work folder.
- **Steps:**
  1. Run `fluut post sheet.fluut --post fluut/linuxcnc -o top.ngc`.
  2. Run `fluut post sheet-table.fluut --post fluut/linuxcnc -o table.ngc`.
  3. Compare the two programs in a text editor.
- **Expected:** Steps 1 and 2: exit status 0, and one warning `cam.sheet.cuts_table`: "Cut out" cuts 0.200 mm into the table. Step 3: the head of `top.ngc` says "Z0 is the TOP of the sheet, not the table", that of `table.ngc` "Z0 is the TABLE under the sheet, not the top of the sheet". X and Y are the same in every line. Every Z in `table.ngc` is 6 mm higher.
- [ ] Pass

### UAT-CLI-31 A cut deeper than the sheet allows

- **Preconditions:** As UAT-CLI-30.
- **Steps:**
  1. In `sheet.fluut`, delete the line `cut_through = 0.2`. Run `fluut post sheet.fluut -o deep.ngc`.
  2. Undo that. Delete the line `max_depth = 1.5` of the toolpath "Sign". Run the command again.
  3. Undo that. Add the line `region = { floor_z = -20 }` below `cut_through`. Run the command again.
- **Expected:** No step writes `deep.ngc`, and each ends with exit status 1. Step 1: `cam.sheet.below_limit` for "Cut out", "the tool goes 0.200 mm below the sheet. This Sheet allows 0 mm". Step 2: `param.sheet.depth`, which names `passes.max_depth`. Step 3: the file does not open; the message says that `region` was removed and what to do instead.
- [ ] Pass

### UAT-CLI-35 Shapes from a script

- **Preconditions:** A project with a Sheet named `Front`.
- **Steps:**
  1. Run a script with the example of [Scripting](Scripting#artwork) and `p.save()`, then open the project in the window.
- **Expected:** The plate and the hole are on the sheet with the sizes of the script.
- [ ] Pass

### UAT-CLI-38 An inlay from a script

- **Preconditions:** An empty project with the machine `fluut/generic-3axis-router`.
- **Steps:**
  1. Run the script of [Make an inlay](Make-an-Inlay#with-a-script) with it: `fluut run inlay.rhai lid.fluut -- lid.ngc contrast.ngc`.
  2. Run `fluut sim lid.fluut`.
- **Expected:** Step 1: it prints `Star: calculated` and writes the two programs. Step 2: the halves fit.
- [ ] Pass

### UAT-CLI-39 A half that is on no sheet

- **Preconditions:** The folder `inlay` of the reference projects, copied to a work folder.
- **Steps:**
  1. Delete `setup = "s2", after = "t1", ` in the line `plug`. Run `fluut post inlay.fluut -o lid.ngc`.
- **Expected:** The program with the pocket is written, exit status 0, and the warning `inlay.half.missing` says that the plug of "Star" is on no Sheet.
- [ ] Pass

### UAT-CLI-40 A changed built-in post on the command line

- **Preconditions:** A copy of `block`, and an empty folder `u` beside it.
- **Steps:**
  1. Run `fluut post block.fluut --post fluut/linuxcnc -o a.ngc --user-dir u`.
  2. Add a line `# mine` at the end of `u/built-in/posts/linuxcnc.post.toml`. Run the command with `-o b.ngc`.
  3. Run it with `-o c.ngc --user-dir none`.
- **Expected:** Step 1: the folder `u/built-in` has the shipped definitions. Step 2: `b.ngc` has the line `(Changed built-in post: fluut/linuxcnc)` in its header, and is otherwise the same as `a.ngc`. Step 3: `c.ngc` is the same as `a.ngc`.
- [ ] Pass
