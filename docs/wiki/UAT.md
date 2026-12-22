# User acceptance tests

These are manual test scripts for FluutCAM. Use them to check a build before you rely on it, or to see what has changed between two builds. Each test says what to start from, what to do, and what you should see. Each has a **Pass** box to tick.

## How to run them

1. **Get the test files.** The tests use the reference projects in the FluutCAM source repository, in `crates/fluut-cli/tests/projects/`. Each project is a folder with a `.fluut` file and its model:

   | Folder | What it is | Used for |
   |---|---|---|
   | `block` | A block with a pocket; three toolpaths (two pockets and a cut-out) | Most window tests |
   | `boss` | A part with a boss; one outside profile | Posting |
   | `holes` | A plate with holes; a bore and a drill toolpath | Drilling, Grbl expansion |
   | `plate` | A plate from a DXF file; a pocket with a hole, and a cut-out | DXF import |
   | `plate2d` | Facing, an optimised-load pocket, a score cut and a chamfer | 2-D spot checks |
   | `ridge` | A ridge with two parallel finishing toolpaths | 3-D finishing |
   | `rough3d` | The ridge with optimised-load and rest roughing | 3-D roughing |
   | `dome` | A dome with five 3-D finishing toolpaths | 3-D finishing |
   | `vcarve` | A DXF file with lettering, V-carved | V-carving |
   | `flipside` | Two indexed Setups, 0 and 180 degrees | Indexed Setups, based-on |
   | `shaft` | A rotary Setup with five toolpaths | Rotary Setups |

   Other files: `fuzz/seeds/stl/tetra.stl` (a small closed STL file) and `fuzz/seeds/stl/open_binary.stl` (an open mesh), and the expected G-code in `crates/fluut-cli/tests/golden/`.

2. **Work on copies.** Copy the folder of a reference project into a work folder before you open it, so a test cannot change the repository. The tests call that folder the *work folder*. Several tests save into it.
3. **Install the build** you are testing, and note its version (**About FluutCAM**, or `fluut --version`).
4. **Record the result.** Tick **Pass** when the expected result happened exactly. If it did not, leave the box empty and write down what you saw, with the screenshot and the exact message. Report failures as issues at <https://github.com/martinlong1978/fluutcam/issues>.

Copy the page into an issue or a document if you want to tick the boxes. In the wiki the boxes cannot be saved.

The tests use the ribbon: click the stage tab (Model, Setup, Toolpaths, Simulate, Post), then the button by its label. **Open**, **Save as**, **Import model** and **Post** open your system's file dialog; pick or type the path it asks for. There is no File menu.

## The areas

| Page | Prefix | Covers |
|---|---|---|
| [Getting started card](UAT-Guide) | UAT-GDE | The first-project card: its seven steps, ticks that follow the project, type and tool choice, closing and reopening |
| [Project files](UAT-Project-Files) | UAT-PRJ | New (with the unit question), open, save, save as, unsaved changes, undo and redo, the unit badge, bad project files, tool library references (UAT-PRJ-19 and 20), the unsaved-changes question on close, New and Open (UAT-PRJ-13 and 21 to 26); crash recovery: Recover, Discard, Not now, what clears the journal, a project never saved again, with the unsaved-changes question (UAT-PRJ-27 to 32); every project has a machine: New project asks for it, a file without one or with a machine that cannot be loaded does not open (UAT-PRJ-33 to 35); crash reports: a crash that is not an error in FluutCAM's code, the dialog after a restart with Copy report, Open folder, Send and Dismiss, panics and aborts, the dialog before the recovery question, a forced stop is not a crash (UAT-PRJ-36 to 41); calculated toolpaths kept in `name.fluut-cache` and reused when they still fit (UAT-PRJ-42 and 43); a project open in two windows, read-only, a lock left by a crash, and the crash report before the question (UAT-PRJ-44 to 46); toolpaths that are out of date when a project opens: old passes drawn faded and never posted or simulated, rename, delete and Save as, a damaged index (UAT-PRJ-47 to 49) |
| [Import](UAT-Import) | UAT-IMP | STEP, DXF, SVG and STL files, copying, units, bad files, no project; linked `.craftx` models (UAT-IMP-24 to 33): change notice, Update and each outcome, broken toolpaths and Pick again, opening from the command line; faces that meet at their edges and look round (UAT-IMP-35); whole faces of an STL mesh picked with one click, used and re-imported (UAT-IMP-36 to 38) |
| [Model tools](UAT-Model) | UAT-MDL | Showing and hiding bodies from the Browser's eye, menus, inspector and ribbon, Isolate and Show all, hidden bodies still machined (UAT-MDL-01 to 05); Measure between faces, points, holes and edges, copying values, ending it (UAT-MDL-06 to 11); Section view across an axis and along a face, and that it is only a view (UAT-MDL-12 to 14); the section cuts the simulated stock too (UAT-MDL-15) |
| [Setups](UAT-Setups) | UAT-SET | 3-axis, rotary, indexed, based on another, editing, inherited values, kind, bodies, body stock, orientation (also on the axis arrows), scale and mirror, handles and snapping, fixtures, the index angle dial, failures; the view cube in the viewport (UAT-SET-52 to 56); inspector layout and axis names (UAT-SET-57 to 59); orbiting all the way round (UAT-SET-60); the rotary axis and A = 0 (UAT-SET-29, 61 to 63); help beside each setting (UAT-SET-64); inherited values (UAT-SET-17, 46, 65); hidden edges when zoomed out (UAT-SET-66); rolling the view (UAT-SET-67 to 69); choosing the kind of a Setup based on another, the Based on row, Base on… and Detach from parent (UAT-SET-70 to 74); context menus and the inspector commands (UAT-SET-75 to 77); the work offset list of the chosen post (UAT-SET-78); duplicating a Setup (UAT-SET-79); the stock carried on a quarter turn, and out of date with its parent (UAT-SET-80, 81), and carried on at 45° (UAT-SET-86); the material and kind a Setup takes from its parent (UAT-SET-82); templates: saving a Setup or toolpath, making a Setup or toolpath from one, the project and user folders (UAT-SET-83 to 85) |
| [Toolpaths](UAT-Toolpaths) | UAT-TP | Adding, editing, tool and heights, picking on the model, Browser actions, defaults, out-of-date marks, errors and warnings, cancel; help beside each setting (UAT-TP-34); cancel and progress inside a long rotary toolpath (UAT-TP-35) and a long 3-D roughing, waterline or 2-D toolpath (UAT-TP-36); the Selected group and the model menu (UAT-TP-37); rotary toolpaths wrapped round the part, Machine axes, and indexed toolpaths in their turned frame (UAT-TP-38 to 40); 3-D roughing on a turned part in an indexed Setup (UAT-TP-41) and with a small step-down (UAT-TP-42); holder and shank kept off the model and the stock while calculating: a short stick-out trimmed and reported, enough stick-out unchanged, a rotary Setup, a holder that clears the model but not the stock is trimmed there too (UAT-TP-43 to 46); the stock that finishing toolpaths leave: a second finishing toolpath, a rotary toolpath after the rough, an indexed Setup after a rotary one (UAT-TP-47 to 49); a dense trimmed toolpath crosses its gaps only as high as the tool needs (UAT-TP-50), and a rotary one just above round faces (UAT-TP-51); the command palette: Ctrl+K, search, keys, greyed-out commands and the questions it does not open over (UAT-TP-52 to 54); 3-D roughing keeps clear of overhangs (UAT-TP-55) |
| [Simulation](UAT-Simulation) | UAT-SIM | Simulate, playback, colours, findings, failures; progress and Cancel through every step of a simulation (UAT-SIM-15); many findings of one kind as one row (UAT-SIM-16); rotary Setups: simulation, playback round the part, Machine axes, rest colours, clamps, Cancel (UAT-SIM-08, 17 to 21); rest on a curved part (UAT-SIM-22); a gouge between the top and a side of a rotary part (UAT-SIM-23); the timeline: clips, times and markers, selecting and menus, scrubbing with and without a simulation, folding, a long program (UAT-SIM-24 to 29); a Setup at 45° starts from the stock left (UAT-SIM-30) |
| [Post](UAT-Post) | UAT-PST | The three posts, the output file, the G-code, failures; post warnings in the window and on the command line (UAT-PST-17, 18); no-op and unset blocks (UAT-PST-19); post options in a post and a machine (UAT-PST-20, 21); the program end, `%` lines and a program number (UAT-PST-22, 23); the tool length method (UAT-PST-24); tool change styles: one file per tool, pauses, M6 and a style the post cannot write, park and machine moves (UAT-PST-25 to 28); a touch plate re-probe and park at program end (UAT-PST-29, 30); codes the controller does not accept stop the post (UAT-PST-31, 32); work offsets the post can write, and numbered ones (UAT-PST-32, 33); a canned cycle keeps the toolpath's links between holes, and an index turn the post cannot make stops the post (UAT-PST-34, 35); mist coolant and an optional stop on Grbl, a spindle start delay, controller limits and a spindle switched by hand (UAT-PST-36 to 39); the program text form: a long comment on Grbl, a line of codes too long, names with other characters and parentheses, comment forms in a post of your own, and line numbers that start again (UAT-PST-40 to 44); path control chosen by a machine, and left out where the controller has none (UAT-PST-45, 46); arcs with a radius split at a limit, the arc form as an option, and an arc the radius form cannot write (UAT-PST-47 to 49); the rotary axis's direction and clamp codes (UAT-PST-50 to 52); the machine's post and the project's, in the window and on the command line (UAT-PST-53 to 55, 58); a folder for several files, and the question before files are replaced (UAT-PST-56, 57); tapping on LinuxCNC, floating and rigid, the plane drilling cycles return to, and a post with its own cycle words (UAT-PST-59 to 62); names in the messages of the command line (UAT-PST-63); no drilling cycle option on Grbl (UAT-PST-64); a rotary axis named B or C, and a post without the machine's axis (UAT-PST-65, 66); the badge of an untested post (UAT-PST-67); a program in inches (UAT-PST-68); rotary cuts in inverse time, and the posts that stop because the axis would turn too fast (UAT-PST-69 to 71); each file of a split program has its feed (UAT-PST-72); the status bar names the Setup and the toolpath of a post error and lists them all (UAT-PST-73); the rotary axis kept to its highest speed, with a warning and the same time estimate (UAT-PST-81); the Posts window: the list with layer, version, axes and badge, a built-in post copied, rename and delete, the text editor and Reload, a post that does not load (UAT-PST-74 to 80); the grblHAL and FluidNC posts: drilling and work offsets, `M6` with a touch off, and rotary programs (UAT-PST-82 to 84); PathPilot, its rotary post, PlanetCNC, and the header and taps of LinuxCNC (UAT-PST-85 to 88); RepRapFirmware and its tool changes, its rotary post, Marlin, and Marlin with more build options (UAT-PST-89 to 92); Mach3, Mach4 and UCCNC, their rotary posts, and a run on a machine (UAT-PST-95 to 99) |
| [Command line](UAT-CLI) | UAT-CLI | `fluut calc`, `sim`, `post`, `run`, `model update`, exit codes, errors; `fluut recover` and the refusal after a crash (UAT-CLI-23 and 24); a closed output pipe (UAT-CLI-25); kept toolpaths on the command line, and commands that write a project while the window has it (UAT-CLI-26 and 27); the user folder, `--user-dir` and `--user-dir none` (UAT-CLI-28); an out-of-date kept toolpath is calculated again (UAT-CLI-29) |
| [Settings and updates](UAT-Settings) | UAT-STG | The Settings window: release channel, update check, saved choices, help beside each setting (UAT-STG-05) |
| [Import posts](UAT-Posts-Import) | UAT-PPI | `fluut posts import` of a Vectric post (UAT-PPI-01 to 10): result, posting with it, refusals, base posts, overwrite, ids, wrapped rotary output, a real Vectric post; **Import post…** in the window (UAT-PPI-11 to 16): result, using the post in a project, a post outside `posts`, cancel and overwrite, refusals, base posts; the codes an imported post accepts and the lines it will refuse (UAT-PPI-17, 18) |
| [Machines](UAT-Machines) | UAT-MCH | The Machines window (UAT-MCH-01 to 09): the list and the project that uses its machine, read-only built-in machines, a copy that extends a built-in one, the form with units and errors, rotary axes, saving with comments kept, the Machine list and the checks at once, undo in the window, Edit machine… on a Setup; how tools are changed, the choices of the machine's post, the inspector's Tool change row (UAT-MCH-10, 11); the touch plate and park at program end (UAT-MCH-12); the project's machine on the title bar, rotary Setups only on a machine with a rotary axis (UAT-MCH-13, 14); the options of the default post: set and set back, checks and units, an option of your own post, a value written by hand, another default post (UAT-MCH-15 to 19); saving in inches changes only what you edited (UAT-MCH-20); machines in the user folder shared by all projects: making one, finding it from another project, copying between the folders, the order project, user folder, built-in, no user folder (UAT-MCH-21 to 24); the highest speed of a rotary axis (UAT-MCH-25); the turn back after a spiral, and the Unwind after a toolpath setting (UAT-MCH-26) |
| [Import tools and the Tools window](UAT-Tools) | UAT-TLS | Import of a Fusion tool library, in the window (UAT-TLS-09 to 16, including using a library in a project) and with `fluut tools import` (UAT-TLS-01 to 08), and a project's library references on the command line (UAT-TLS-17): result, overwrite, ids, bad files, bad arguments; the Tools window (UAT-TLS-18 to 25): libraries by layer and a replaced one, a built-in library read-only and copied, editing and saving a tool with errors and undo, adding and deleting a tool, a library in the user folder |
| [Install (Flatpak)](UAT-Install) | UAT-INS | Installing, running, file dialogs and uninstalling the Linux Flatpak |
| [Install (Windows)](UAT-Install-Windows) | UAT-WIN | Installing the MSI, starting from the Start menu, the theme with either Windows mode, uninstalling |

## Record sheet

Fill this in for each run.

| | |
|---|---|
| Tester | |
| Date | |
| Build version | |
| Operating system | |
| Graphics device (viewport works?) | |
| Areas run | |
| Tests passed / run | |
| Issues raised | |

## Running order

The areas do not depend on each other, but within a page the tests go in order: a later test may start from the result of an earlier one, and says so under Preconditions.

## Keeping the tests current

A change that alters what a test expects changes the test in the same pull request. A new feature gets tests. A feature that is not built gets no test; it is listed in [Known limits](Known-Limits).
