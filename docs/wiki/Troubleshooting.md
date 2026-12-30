# Troubleshooting

Find your problem in the list. [Diagnostics](Diagnostics) has the full list of messages, and [Known limits](Known-Limits) lists what is not built yet.

## The window

**The viewport is off and says "No GPU device: the viewport is off".** FluutCAM could not start the 3-D drawing, usually because the graphics driver is missing or too old. Everything else works, including calculating and posting. Update the graphics driver, or try another computer for the 3-D view.

**The window does not open, or closes at once** (Windows). The graphics driver crashed FluutCAM while it was starting. FluutCAM uses DX12 on Windows, with OpenGL as the fallback; it does not use Vulkan, because some Intel Vulkan drivers crash at this point. Update the graphics driver. To try another backend, start FluutCAM from PowerShell with `$env:WGPU_BACKEND="gl"; & "$env:LOCALAPPDATA\Programs\FluutCAM\fluutcam.exe"` (or `dx12`, or `vulkan`), and say in your issue which one works. Attach the [log file](#the-log-file) of the start that failed: it names the graphics adapter and its driver. When the driver crashed FluutCAM, the next start shows the [crash report](#crash-reports), with the last lines of that log.

**"Not everything could be drawn" in the viewport.** The graphics card refused some of the picture, for example because it ran out of memory. The text under the message says what. The project is open and can be saved. Hide the bodies you do not need, close other programs that use the graphics card, and open the project again. Please report it with the [log file](#the-log-file).

**No file dialog opens** (Linux). The dialogs use the desktop portal, `xdg-desktop-portal`, with a backend for your desktop. Install it and start FluutCAM again. Meanwhile you can start the window with the project as the first argument: `fluutcam my-part.fluut`.

**A ribbon button is greyed out.** It does not apply now. Save, Save as, Import model and Post need an open project. New Setup based on selected needs a selected Setup. Base on… needs an earlier Setup of the same class of kind (3-axis, or rotary and indexed), and Detach from parent needs a Setup that is based on another. The toolpath buttons need a Setup. Undo and Redo need something to undo or redo. Re-import needs a model. While a job runs, most buttons wait; the status bar shows the job. **Machines** on the Library tab needs an open project; Tools and Posts there are always greyed out: they are not built yet.

**The window says "Failed: ..." in red.** The last job failed and changed nothing. The text says why. Import problems are in [Import a model](Import-a-Model).

## Importing

**"not a valid STEP file".** The file is not STEP or is damaged. Export it again from your CAD program as STEP.

**"gave no geometry" (`model.import.empty`).** The file was read but holds nothing to machine. For an STL file this means it has no usable triangles (for example all of them are flat or have zero size). Open the file in another program to check it, and export it again.

**The warning `model.geometry.mesh.open` after importing an STL file.** The mesh has holes, or some edges are shared by more than two triangles. The import still worked and you can machine the mesh, but toolpaths near the gaps may be wrong, and the simulation may show odd results there. Close the holes in your modelling program, export the STL again, and re-import.

**"not a readable STL file".** The file is not an STL file or is damaged. Export it again. FluutCAM reports the error and carries on.

**An STL toolpath takes a long time.** Drops on a mesh are about 100 times slower than on exact STEP faces. Use a coarser mesh, a larger stepover, or a STEP file.

**The model is tiny or huge.** A DXF, SVG or STL file has no unit, so FluutCAM assumed the project's unit. Undo the import, start a project in the other unit, and import again.

## Linked models

**"Linked model changed" does not show after I saved the design.** FluutCAM checks when its window gains focus and every 2 seconds while it has focus. Click into the window. The project must refer to the file SolidCraft wrote: the Model panel names it. A file that was copied by hand into another folder is not the linked file.

**A toolpath has a red broken ring.** It is broken: a face or edge it uses is not in the new revision of the design (`model.pick.missing`). Select it and click **Pick again** in the inspector, then click the face or edge it should use now. See [Linked models](Linked-Models#a-broken-toolpath-and-how-to-re-pick).

**The update report says Split or Check.** The pick was kept, but the toolpath may cut something else than before: all the pieces of a split face, or a face found by its shape only. Look at the toolpath and fix the pick if needed.

**"This project already links the design".** The file you opened holds the same design as a model in the project. Choose **Update from this file** to update that model from it. Importing the same design twice in one project is not supported.

**`model.link.source_id` when opening the project.** The linked file now holds another design. Put the right file back, or import the new design in its own project.

**An `import.craftx...` error.** The `.craftx` file is damaged or not in a form FluutCAM can read. Send the design from SolidCraft again.

## Toolpaths

**A toolpath shows a red triangle.** Select it and read the message under the setting it names, or in the Messages tab. The most common ones:

| Message | What to do |
|---|---|
| "select drive curves or drive faces" | A 2-D toolpath needs curves or faces. On the Geometry tab click **Pick** and click them on the model (see [Add a toolpath](Add-a-Toolpath)), or use a 3-D toolpath |
| "... runs in rotary Setups only" or "... runs in three_axis and indexed Setups only" | The toolpath type does not suit the Setup's kind. Add it to a Setup of the right kind |
| "... needs a 3D model. It does not run on a Sheet" | A [Sheet](Setups-Stock-and-Zero#a-sheet) has no model. Use a 2-D type, or a 3-axis Setup |
| "the tool goes ... mm below the sheet" | The toolpath would cut deeper into the table than the Sheet allows. Look at its bottom height, or at the point of the drill. If you want it, set `cut_through` of the Sheet |
| "... has no value and the tool has no preset for the Setup's material" | The tool has no cutting data for the Setup's material. Type the value, or add a preset to the tool ([Tools](Tools)) |
| "the toolpath has no tool" | Name a tool in the project file |
| "heights must satisfy clearance ≥ retract ≥ feed ≥ top > bottom ..." | Fix the order of the heights on the Heights tab |
| "a height refers to the selection, but the drive selection is empty" | A height uses the selection and nothing is selected. Give the height another reference, or select something |

**A toolpath shows an amber triangle.** It calculated, with warnings. Read them; some, such as "the tool cuts the fixture" below the stock, may be what you meant.

**A toolpath shows an amber ring with a dot.** Its inputs changed after it was calculated, in this session or since the project was last open. The faded passes in the viewport are the old ones; they are never posted or simulated. Click **Calculate all**.

**I opened my project and the toolpaths are not calculated.** FluutCAM keeps calculated toolpaths in the folder `name.fluut-cache` beside the project ([Calculated toolpaths are kept](Save-Undo-Recover#calculated-toolpaths-are-kept)). They are not there when the folder was not copied with the project, or the first time you open the project in another build of FluutCAM. (When only a setting, a tool, the model or the machine has changed, the toolpath shows an amber ring instead, with its old passes faded.) Calculate again.

**The path has gaps or leaves material in narrow places.** A tool larger than a narrow feature cannot cut it. The warning `... narrower than the tool` says so. Use a smaller tool for those places, in a second toolpath.

**3-D roughing warns "the section of the part does not close at Z ...".** 3D pocket and 3D optimised load cut the part with a flat plane at each level. When the faces of the model do not meet at a level, even half the machining tolerance above it, that level cannot be cut. The message says what is done instead: levels a little higher and lower are cut in its place; where none closes near it, only what the next lower level cuts too is cut, and the rest is left there; below the last level that closes nothing is cut. No level goes deeper than the step-down. Check that the model is one closed solid: export it again from your CAD program as a solid, or repair it there. A slightly different step-down or machining tolerance can also move the level off the bad spot. Remove the material that is left with a rest roughing or finishing toolpath. In versions up to 0.2.0-beta.2 the next level cut through two steps at once: see [Known limits](Known-Limits).

**The calculation seems stuck.** A big 3-D model or a very small stepover takes a while; the progress bar shows the toolpath it is on and moves as it goes. Click **Cancel** to stop: every toolpath type stops part way through, usually within a second. Work that does not stop is dropped after about 2 seconds, and the window is yours again; **Save** also works while it calculates.

## Simulating and posting

**A rotary simulation reports a gouge where the part looks fine.** Gouges in a rotary Setup are measured along the radius, and the place is given on the part as it lies at A = 0. Click the finding to see it; with **Machine axes** off the stock and the tool are drawn where they are on the part. If the toolpath goes closer to the part than its stock to leave there, the gouge is real.

**Simulate says "calculate first".** Calculate the Setup's toolpaths, then simulate.

**"Cannot post the project".** A toolpath has an error. Fix it and post again.

**Posting my rotary part fails with "the post … has no A axis".** The post does not write the machine's rotary axis. Choose `fluut/linuxcnc-4x` (or `fluut/pathpilot-4x` for a Tormach mill, `fluut/reprap-4x` for a Duet board, or the `-4x` post of your controller) in the Post stage's list, or use it from the command line ([Post G-code](Post-G-code)). When the message names B or C, use a post with that axis, or correct the axis's letter in the Machines window ([Rotary axes in a post](Machines-and-Posts#rotary-axes-in-a-post)).

**Posting stops with "A turns beyond 360 degrees".** The post is for a controller whose documentation does not say what it does with a larger angle, such as PathPilot, RepRapFirmware or Centroid, or that has a setting which would turn the axis the wrong way (Mach3, Mach4, UCCNC), and the toolpath turns the part more than once. [Tormach PathPilot](LinuxCNC-PathPilot-and-PlanetCNC#tormach-pathpilot) [Mach3, Mach4 and UCCNC](Mach3-Mach4-and-UCCNC#rotary-and-indexed-setups) and [Masso and Centroid](Masso-and-Centroid#rotary-and-indexed-setups) say how to lift the limit on a machine that you know takes such angles.

**Posting fails with "set feed.rotary_method = "inverse_time" in the post".** The post writes the feed of rotary cuts in a way that your controller would read as a much faster one, and the axis would turn at its full speed. Set `rotary_method = "inverse_time"` in the `[feed]` section of your post ([The feed of rotary cuts](Machines-and-Posts#the-feed-of-rotary-cuts)). Imported posts with a wrapped axis start with another setting.

**My rotary program turns the part very fast.** If it has no `G93`, it was made by an old version of FluutCAM and is not safe: stop, and post the project again. If it has `G93`, the cut is near the rotary axis, where the part must turn fast to give the feed you set. Lower the cut feed.

**Posting fails with "the work offset … is not one this post can write".** The Setup's work offset is not one the post's controller has, for example `G59.1` on Grbl. Choose one from the Setup's **Work offset** list, which holds the offsets of the post chosen in the Post stage, or choose another post ([Work offsets](Machines-and-Posts#work-offsets)).

**Posting fails with "cannot post: the controller does not accept …".** Lines hold a code the post says its controller does not take, for example a code in a manual NC item. The **Cannot post** window (or the command line's errors) lists each reason with its lines. Change the item, choose a post for your controller, or, if your controller does accept the code, add it with `add_g_codes` in a post of your own ([Codes the controller accepts](Machines-and-Posts#codes-the-controller-accepts)).

**Posting stops with "the controller's tools for the spindle are T1 to T100".** On Masso, the other tool numbers are lasers, torches and other heads. Give the tool a number from 1 to 100 ([Masso](Masso-and-Centroid#masso)).

**The G-code has `M0 (Change to T1: ...)` lines.** That is the Grbl post: it has no tool changer, so it stops and asks you to fit the tool. This is by design.

**I changed a built-in post, machine or tool and something is wrong now.** Open its window ([Posts, Machines](Machines-and-Posts) or [Tools](Tools)): **Show differences** lists what you changed, and **Reset to original** puts the shipped one back. A file with an error is marked **Error**, and Messages names the line. See [Reset, compare and newer originals](Machines-and-Posts#reset-compare-and-newer-originals).

**My controller does not understand the program.** Check the post. `fluut/gcode` is plain RS-274; LinuxCNC and Grbl add their own words. For another controller, extend `fluut/gcode` with your own post ([Machines and posts](Machines-and-Posts)). The built-in posts write millimetres only.

## Installing

**Windows warns when I run the installer.** The installer and programs are not code-signed yet, so SmartScreen does not know the publisher. Check the file as described in [Install](Install), then choose **More info** and **Run anyway**.

**macOS says the app cannot be opened.** The app is not notarised. Follow the steps in [Install](Install): right-click, Open, Open.

**The AppImage will not start.** It needs FUSE 2 (`libfuse2`) and glibc 2.35 or later. Without FUSE, run it with `--appimage-extract-and-run` as the first argument.

## The log file

The window writes a log file each time it starts. It is in the folder `logs` in FluutCAM's data folder (**Open application data** on the Library tab opens it):

- Windows: `%LOCALAPPDATA%\FluutCAM\logs\fluutcam.log`
- macOS: `~/Library/Application Support/FluutCAM/logs/fluutcam.log`
- Linux: `~/.local/share/fluutcam/logs/fluutcam.log` (or `$XDG_DATA_HOME/fluutcam/logs`); in the Flatpak, `~/.var/app/io.github.martinlong1978.FluutCAM/data/fluutcam/logs`

`fluutcam.log` is the log of the last start. `fluutcam.1.log` is the log of the start before it. Each start moves `fluutcam.log` to `fluutcam.1.log` and deletes the older `fluutcam.1.log`. So if FluutCAM crashed and you started it again, the log of the crash is in `fluutcam.1.log`.

The log holds the version, the operating system, the graphics adapter and its driver, and the warnings and errors. Each line is written at once, so a crash keeps the lines before it. The log stays on your computer, and it does not hold the contents of your files. The command-line program `fluut` does not write a log file; it prints its messages.

**More detail.** Set the environment variable `RUST_LOG` before you start FluutCAM:

- Windows, in PowerShell: `$env:RUST_LOG="debug"; & "$env:LOCALAPPDATA\Programs\FluutCAM\fluutcam.exe"`
- macOS and Linux: `RUST_LOG=debug fluutcam`

`info` adds a little, `debug` adds more and `trace` adds the most. `RUST_LOG=warn,wgpu_core=info` adds detail from one part only (here the graphics library). Without `RUST_LOG`, the log holds the warnings and errors, and short notes from FluutCAM itself. A log with more detail can hold the names of your files and folders, so read it before you attach it to an issue.

## Crash reports

When FluutCAM crashes, it writes a crash report: a text file in the folder `crashes` in FluutCAM's data folder (the same folder as the [log file](#the-log-file)'s `logs`). The report holds the program, the version, your operating system, the kind of crash, the error and where it happened (with a backtrace when FluutCAM caught the error itself), and the last 60 lines of the log. It holds no project data. Your home folder is written as `~` everywhere in it (for example `~\Documents\part.fluut` instead of the full path), so the report does not name your user account; other folder names can still be in it, so read it before you send it. It stays on your computer: FluutCAM sends nothing.

**After a crash.** The next time you start the window, it shows **FluutCAM stopped unexpectedly**:

![The crash report dialog](images/crash-report.png)

- The first lines say what happened in plain words: an error FluutCAM found in its own code, or a sudden stop such as a stack overflow or an access violation (a fault in FluutCAM or in a driver it uses, such as the graphics driver).
- The box shows the whole report. You can select and copy text from it.
- **Copy report** puts the whole report on the clipboard.
- **Open folder** opens the `crashes` folder in your file manager.
- **Send…** puts the whole report on the clipboard and opens a new issue for FluutCAM on GitHub in your browser. The issue's title and text name the program, the version, your operating system and the kind of crash, and ask what you were doing. Paste the report into the issue, read it, take out anything you do not want to share, and submit it from your own GitHub account if you want to. The report is never put into the address of the page, and nothing is sent until you submit the issue yourself.
- **Dismiss** (or Esc) closes the dialog. The report file stays in the folder, renamed to end in `.seen.txt`, and the dialog does not show it again.

If there are several reports you have not seen, the dialog shows the newest and says how many older ones there are; **Dismiss** marks them all as seen. A report from the command-line program `fluut` shows here too. If a crash left unsaved changes, open the project after you close the dialog: FluutCAM offers to recover them (see [Save, undo and recover](Save-Undo-Recover)).

**How a crash that is not an error in FluutCAM's code is caught.** A crash such as a stack overflow or an access violation stops a program before it can write anything. So the window runs as two processes: the first one you start only starts the second, which is the window, and waits for it. When the window crashes, the first one writes the report. In Task Manager or `ps` you see two `fluutcam` processes; the older one uses almost no memory. To stop FluutCAM by force, end the newer one (Task Manager's **End task** on FluutCAM does that). A stop you asked for (**End task**, `kill`, Ctrl+C) is not a crash and leaves no report.

Set `FLUUT_CRASH_WATCH=0` before you start FluutCAM to run the window as one process, for example under a debugger. A crash that is not an error in FluutCAM's own code then leaves no report.

**To try it.** Set `FLUUT_TEST_CRASH` to `stack-overflow`, `abort` or `panic` and start FluutCAM: the window crashes on purpose just after it starts, before any window opens. Start it again without the variable to see the dialog. In PowerShell: `$env:FLUUT_TEST_CRASH="stack-overflow"; & "$env:LOCALAPPDATA\Programs\FluutCAM\fluutcam.exe"; Remove-Item Env:FLUUT_TEST_CRASH`. On macOS and Linux: `FLUUT_TEST_CRASH=stack-overflow fluutcam`. Windows may also show its own "stopped working" message.

**The command line** (`fluut`) writes a report when it finds an error in its own code. It keeps no log, so its reports have no log lines, and it has no watcher process: a crash such as a stack overflow in `fluut` leaves no report, only the message from your terminal. At its next start `fluut` says that the last run crashed and where the report is, and in a terminal offers to print it.

## Reporting a problem

Open an issue at <https://github.com/martinlong1978/fluutcam/issues>. Please include:

- the version: **About FluutCAM** in the window, or `fluut --version`;
- your system (Windows, macOS or Linux, and its version);
- what you did, what you expected and what happened;
- the messages, copied from the Messages tab or from the command line;
- the [log file](#the-log-file), `fluutcam.log` (or `fluutcam.1.log` if FluutCAM crashed and you started it again);
- the project, if you can share it, or a small model that shows the problem.

If FluutCAM crashed, there is a [crash report](#crash-reports) in its data folder. The window shows it at the next start, and its **Send…** button opens a new issue with the report on the clipboard. The report stays on your computer unless you send it, and holds the error, the version, your operating system and the last lines of the log, not your project.
