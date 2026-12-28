# Command line

`fluut` is the command-line program that comes with FluutCAM. It calculates, simulates and posts a project without opening the window, and runs scripts. Use it to post from a script or a build, to check a project on a computer with no screen, and to use the options the window does not have yet (any post, one Setup, fixed dates).

```
fluut calc <project> [--tools <file>]...
fluut sim <project> [--tools <file>]... [--error <mm>]
fluut post <project> --post <id> -o <file> [--tools <file>]... [--date <yyyy-mm-dd>] [--time <hh:mm:ss>]
fluut run <script> [<project>] [--tools <file>]... [--date <yyyy-mm-dd>] [--time <hh:mm:ss>] [-- <args>...]
fluut model update <project> [--model <geometry id>] [--tools <file>]...
fluut recover <project> [--discard]
fluut tools import <file> -o <library.toml> [--id <library id>] [--name <text>] [--force]
fluut posts import <file.pp> -o <post.toml> [--id <post id>] [--force]
fluut update-check [--channel stable|beta]
fluut --version
fluut --help
```

`<project>` is a `.fluut` file. Every command that opens a project also takes `--user-dir <folder>` or `--user-dir none` (below), anywhere on the line before a lone `--`. See [Install](Install) for how to put `fluut` on your path.

## Exit status

| Code | Meaning |
|---|---|
| 0 | It worked (warnings do not change this) |
| 1 | An error: the project would not open, a toolpath could not be calculated, the simulation found an error, the post failed |
| 2 | The command line was wrong |
| 3 | `update-check` only: this build has no update key |

`fluut model update` has its own codes: 0 when every pick was found, 1 when a pick is missing, 2 on any error (see below).

A script (`fluut run`) sets its own status with `fluut.exit(n)`.

When the program reading the output closes the pipe early, as in `fluut calc my-part.fluut | head`, the command stops quietly with status 0: no error message and no crash report. The reader ended the output, so this is a normal end (`ripgrep` and `fd` do the same). Status 0 holds on Windows, Linux and macOS alike; Linux tools that a closed pipe kills report 141, but Windows has no such signal. Any other failed write still counts as an error.

Warnings and errors print on the error stream as `warning [Setup "Top", toolpath "Cut out"] code: message` or `error […] code: message`, with the names of the Setup and the toolpath in the brackets. One that is not about a toolpath has no brackets. [Diagnostics](Diagnostics) lists every code. `fluut post` also prints the post's own warnings, one line per kind (`warning: post: arcs written as lines: 85 moves in 3 toolpaths`) followed by an indented line for each Setup and toolpath ([Post G-code](Post-G-code)).

## `fluut calc`

Calculates every toolpath of the project and prints one line for each: its id and name, whether it was calculated, the length of its cutting and rapid moves, and an estimate of the machining time.

```
$ fluut calc block.fluut
t1 "Pocket": calculated; cut 3494.6 mm, rapid 324.6 mm, time 1:46
t2 "Pocket floor raster": calculated; cut 1161.7 mm, rapid 90.8 mm, time 0:38
t3 "Cut out": calculated; cut 1899.3 mm, rapid 210.1 mm, time 0:59
warning [Setup "Top", toolpath "Cut out"] param.heights.below_stock: bottom -20.2 is below the stock bottom -20: the tool cuts the fixture
```

The time is `m:ss`, or `h:mm:ss` from an hour. The word after the name is `calculated`, `up to date`, `failed` or `disabled`. Exit status 1 if any toolpath failed.

**A pocket with several tools** ([Toolpath with several tools](Add-a-Toolpath#a-pocket-with-several-tools)) has a line for each tool, because each tool is a toolpath of its own in the program. The id has a number after `~`, and the name has the tool:

```
t1~1 "Pocket, 12 mm flat end mill": calculated; cut 1313.4 mm, rapid 133.0 mm, time 0:33
t1~2 "Pocket, 6 mm flat": calculated; cut 785.1 mm, rapid 304.5 mm, time 0:25
```

**An [inlay](Make-an-Inlay)** has a line for each tool of each half: `i1~pocket~1 "Star, pocket, 6 mm flat"`, `i1~plug~2 "Star, plug, …"`. Its messages name it as `[Setup "Lid", inlay "Star", pocket, tool "…"]`.

**Kept toolpaths.** When the project has the folder `name.fluut-cache` that the window keeps ([Calculated toolpaths are kept](Save-Undo-Recover#calculated-toolpaths-are-kept)), `calc`, `sim` and `post` take the toolpaths in it that are still up to date (`up to date` in the list) and add the ones they calculate. A project without that folder gets none: the command line does not start one of its own. These three commands only read the project, so they also work while a window has it open.

A missing project file prints `error model.project.load: cannot read nothing.fluut: ...` and exits with 1.

## `fluut sim`

Calculates, then simulates every Setup and checks it. After the `calc` lines it prints one line per Setup:

```
s1 "Top": simulated at 0.2 mm in 1.13 s; 3 toolpaths, time 3:23; rest 58.9 mm³ on the part (up to 8.000 mm), 669.5 mm³ off it
```

Without a model there is nothing to compare with, as for a [Sheet](Setups-Stock-and-Zero#a-sheet), and the line ends after the time.

It prints the findings (gouges, holder collisions and so on) and exits with 1 if one is an error. `--error <mm>` sets the accuracy: the simulation's grid is twice this (`--error 0.1` gives 0.2 mm). A smaller number is more exact and slower. Rotary Setups are simulated too; their places are given on the part as it lies at A = 0.

For each [inlay](Make-an-Inlay) it then puts the two simulated halves together and prints how they fit:

```
i1 "Star": the halves fit; glue gap 0.41 to 0.50 mm; between the sheets 0.95 to 1.00 mm; widest gap in a wall 0.11 mm; the simulation is exact to 0.20 mm
```

It exits with 1 when the halves overlap by more than the simulation can be wrong.

## `fluut post`

Calculates what is out of date and writes the G-code.

```
fluut post block.fluut --post fluut/linuxcnc -o block.ngc
```

- `--post <id>` names the post. Without it, the project's post is used: the one you chose in the window, else its machine's ([Which post is used](Post-G-code#which-post-is-used)). The command then prints which: `post fluut/gcode@1 (the machine's)`. With neither, it exits with 1 and the error `post.none`. The id is any post id: a built-in (`fluut/linuxcnc`, `fluut/grbl`, `fluut/gcode`, `fluut/linuxcnc-4x`) or one from the project's `posts/` folder. See [Machines and posts](Machines-and-Posts).
- `-o <file>` is the output. If the post asks for more than one file, the extra files get `.2`, `.3` before the extension. The program prints `wrote <file>` for each.
- `--date` and `--time` set the date and time that the post may put in the header. Without them the current UTC time is used. Fix them to get the same output byte for byte, for example in tests.

`fluut post` does not simulate. A note on the error stream says so and names the Setups: ``note: `fluut post` does not simulate. Run `fluut sim` on the project, …``. The warnings of the toolpaths, also those about fixtures and the travel of the machine, are printed like those of `fluut calc`.

After the program of an [untested post](Machines-and-Posts#untested-posts), a line on the error stream says so and asks for a report: `note: programs of the post fluut/linuxcnc pass LinuxCNC 2.9.4 rs274 in FluutCAM's tests, but no one has told us yet that they run on a machine. …`, or `note: the post fluut/mach3 is untested: …`. The exit status is still 0.

A wrong post id exits with 1 and says `error post.load: nope/x: definition not found: nope/x`. A missing `-o` exits with 2.

A post that cannot write the project exits with 1 and writes no file. A Setup's work offset the post does not have stops it with one `post.emit` error that names the Setup and the post's offsets ([Work offsets](Machines-and-Posts#work-offsets)). Lines with codes the post's controller does not accept give one `post.dialect` error per reason, with the lines it stopped below it, ten at most and then how many more ([Codes the controller accepts](Machines-and-Posts#codes-the-controller-accepts)):

```
error post.dialect: cannot post: the controller does not accept G90.1: it is not in the post's dialect.g_codes (1 line)
  The program: line 8: G21 G90 G90.1
```

Rotary and indexed Setups need `fluut/linuxcnc-4x` (or a post of your own that extends it).

If the folder still has files of an earlier program whose names go on after those of the new one (`block.3.ngc` after `block.2.ngc`), the command prints a warning with their names. It does not delete them ([Files of an earlier program](Post-G-code#files-of-an-earlier-program)).

## `fluut run`

Runs a [script](Scripting) without the window.

```
fluut run job.rhai block.fluut -- out.ngc
```

The script can read and write the project's folder and the paths you list after `--`, and can load modules from the project's `scripts/` folder. Arguments after `--` reach the script as `fluut.args`. The project can also be given as `--project <file>`. See [Scripting](Scripting).

## Update a linked model

`fluut model update <project>` reads every [linked model](Linked-Models) of the project again, finds every picked face and edge by its name, prints the update report and saves the project. `--model g2` updates only the model with that id (the `id` of its `[[geometry]]` in the project file). The report has a heading per model, one line per pick, and a summary:

```
g1 ../design/block.craftx: revision 1 -> 3
  exact       t1 "Pocket" (geometry.drive_faces): the face `F2:floor` was found by its name
  missing     t2 "Edge" (geometry.drive_curves): the edge `F1:side:l1|F1:side:l2` is not in the model any more, last at (80.0, 0.0, 10.0) mm; the toolpath is broken until you pick it again
  2 picks: 1 exact, 1 missing; 1 toolpath broken
saved p.fluut
```

The first word of a pick's line is its outcome: `exact`, `merged`, `split`, `by_geometry` or `missing`; [Linked models](Linked-Models#the-update-report) says what each means. When the file has not changed, the report says "the file has not changed". Other findings print on the error stream as usual.

Exit status: **0** when every pick was found (also `merged`, `split` and `by_geometry`, which only ask you to check), **1** when a pick is missing and its toolpath is broken (the project is still saved, with the pick kept), **2** on an error: a wrong command line, a project or model file that cannot be read, an unknown `--model`, a project with no linked model (`model.link.none`), or a project that cannot be saved. A broken toolpath then fails `fluut calc` and `fluut post` with `model.pick.missing` until it is picked again in the window.

## Recover after a crash

While `fluut run` (with a project) and `fluut model update` work on a project, they write every change to the project's journal, `name.fluut-autosave`, as the window does ([Save, undo and recover](Save-Undo-Recover#recover)). The journal is removed when the command ends. If the computer or the program stopped in the middle, the changes stay in it.

When a journal with changes exists, those two commands refuse to start, print how many changes it holds and exit with status 2, because saving over the project would make the changes impossible to recover. The window asks you what to do instead; on the command line you decide:

- `fluut recover <project>` puts the changes back and saves the project, then removes the journal. It prints how many changes it recovered.
- `fluut recover <project> --discard` removes the journal and leaves the project file as it is.

When there is nothing to recover, `fluut recover` says so and exits with status 0. `calc`, `sim` and `post` only read the project and ignore the journal. Exit status of `recover`: 0, or 2 when the project cannot be read or saved or the journal cannot be removed.

## A project open in the window

`fluut run` (with a project), `fluut model update` and `fluut recover` write the project. While a FluutCAM window has it open ([A project open twice](Save-Undo-Recover#a-project-open-twice)), they do not start: they say who has it open and exit with status 2.

```
fluut: block.fluut is open in FluutCAM: sam on WORKSHOP-PC (process 4242) since 2026-12-10 09:15 UTC.
fluut: close it there first, then try again.
```

While they run, they hold the project's lock themselves, so a window that opens the project meanwhile opens it read-only. A lock left by a crash does not stop them.

## `--tools <file>`

Loads an extra tool library, after the project's own `tools/` folder and after the libraries the project lists in `tool_libraries` (`calc`, `sim`, `post` and `run` all read that list). A library from `--tools` replaces one with the same id and version loaded before it. Give it more than once to load more. Use it to try a tool library without copying it into the project or listing it. See [Tools](Tools).

## `--user-dir <folder>`

The machines, posts, tools and templates in the **user folder** are available to every project, after the project's own and before the built-in ones ([the user folder](Machines-and-Posts#the-user-folder-definitions-shared-by-all-projects)). Unless you say otherwise, `fluut` reads the same user folder as the window: FluutCAM's data folder (`%LOCALAPPDATA%\FluutCAM` on Windows, `~/Library/Application Support/FluutCAM` on macOS, `~/.local/share/fluutcam` on Linux; `FLUUT_DATA_DIR` names another). `--user-dir <folder>` reads that folder instead, and `--user-dir none` reads no user folder, which makes a run depend only on the project and the definitions as FluutCAM ships them, for a build on a server say. The first command that opens a project writes the [built-in definitions as files](Machines-and-Posts#the-built-in-definitions-as-files) into the folder `built-in` of the user folder, also of one that `--user-dir` names, and uses those that you changed. If it cannot write them, it prints a note and uses its originals. `--user-dir` without a value is a wrong command line (status 2).

## `fluut tools import`

Converts a Fusion tool library (`.json`) to a FluutCAM tool library file. It writes a new file and refuses to replace one unless you give `--force`. It prints a warning for every tool or value it changed or left out. Exit status 0 when the file was written, 1 for an error, 2 for a wrong command line. See [Import tools](Import-Tools).

## `fluut posts import`

Converts a Vectric post processor (`.pp`) to a FluutCAM post file. A base post named by `POST_BASE` is read from the same folder. It writes a new file and refuses to replace one unless you give `--force`. It prints a warning for everything it changed or left out, and refuses (with an error, writing nothing) a post whose conversion would write wrong G-code. The default id is `vectric/` and the file's name. Exit status 0 when the file was written, 1 for an error, 2 for a wrong command line. Put the file in the project's `posts/` folder and post with `--post <id>`. See [Import posts](Import-Posts).

## `fluut update-check`

Asks once for the signed list of releases and says whether a newer version exists. It runs only when you type it. Nothing runs it automatically, and it downloads and installs nothing.

It uses the release channel saved in Settings (`stable` unless you chose Beta). `--channel stable` or `--channel beta` uses that channel for this check only. See [Settings and updates](Settings-and-Updates).

```
FluutCAM 0.1.0 is up to date.
```

or

```
Version 0.2.0 is available (2026-12-01). You have 0.1.0.
Release notes: ...
Download page: ...
```

Exit status 0 for both, 1 if the check failed, 3 if this build has no update key. See [Settings and updates](Settings-and-Updates).

## `fluut --version`

Prints the version and the build, for example `fluut 0.1.0 (4fd4ea9cdd48)`. Put this in a bug report.
