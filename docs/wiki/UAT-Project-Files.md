# UAT: Project files

Tests of starting, opening, saving and undoing. Part of the [user acceptance tests](UAT): read the setup there first. Test files: the `block` and `shaft` folders of the reference projects, copied to a work folder.

---

### UAT-PRJ-01 Nothing is open at the start

- **Preconditions:** FluutCAM is started with no project (not from a project file). If the Getting started card is showing, close it with its **x** (see [UAT-GDE-04](UAT-Guide)).
- **Steps:**
  1. Look at the window.
  2. Click each stage tab of the ribbon in turn (Model, Setup, Toolpaths, Simulate, Post, Library).
- **Expected:** The title bar says "No project". The Browser says "Open a project to see its Setups and toolpaths." The status bar says "Ready". In the Model stage, **New project** and **Open** are available, and Save, Save as, Import model, Re-import, Undo and Redo are greyed out. In the other stages every button is greyed out except the stage tabs. There is no File menu.

![The Model stage with no project open](images/ribbon-model.png)

- [ ] Pass

### UAT-PRJ-02 New project in millimetres

- **Preconditions:** UAT-PRJ-01. An empty work folder.
- **Steps:**
  1. In the Model stage click **New project** (or press Ctrl+N).
  2. In the dialog, go to the work folder, type `my-part`, and confirm.
  3. In the window that asks "Which unit does this project use?", click **Millimetres**.
- **Expected:** The status bar says "Created my-part.fluut". The title bar shows `my-part.fluut` with no `*`. The unit badge says **mm**. The file `my-part.fluut` exists in the work folder and has the line `machine = "fluut/generic-3axis-router@1"` after `units`. The Browser lists no Setups.
- [ ] Pass

### UAT-PRJ-03 A new project in inches

- **Preconditions:** A project in millimetres is open (UAT-PRJ-02).
- **Steps:**
  1. Click **New project**. Name it `my-part-inch` in the work folder and confirm.
  2. In the unit window, look at the order of the buttons. Click **Inches**.
- **Expected:** The unit window lists **Millimetres** first, because the open project is in millimetres. The window does not ask about unsaved changes (there are none). The title bar shows `my-part-inch.fluut`. The unit badge says **inch**. The file stores `units = "inch"`.

![The machine and unit question](images/unit-prompt.png)

- [ ] Pass

### UAT-PRJ-04 Cancel the New dialog or the unit question

- **Preconditions:** A project is open.
- **Steps:**
  1. Click **New project**.
  2. Cancel the dialog.
  3. Click **New project** again, pick a name, and this time click **Cancel** in the unit window.
- **Expected:** Nothing changes either time. The same project stays open and no file is created.
- [ ] Pass

### UAT-PRJ-05 Open a reference project

- **Preconditions:** A copy of the `block` folder in the work folder.
- **Steps:**
  1. In the Model stage click **Open** (or press Ctrl+O).
  2. Pick `block/block.fluut` in the dialog.
- **Expected:** The status bar says "Opened block.fluut". The Browser shows the Setup "Top" (`three_axis`) with three toolpaths, "Pocket", "Pocket floor raster" and "Cut out", each with a hollow grey circle, and the Model "pocket_block". The viewport shows the block with a pocket and its stock outline. The inspector shows the Setup's values.
- [ ] Pass

### UAT-PRJ-06 Cancel the Open dialog

- **Preconditions:** `block` is open.
- **Steps:**
  1. Click **Open** and cancel the dialog.
- **Expected:** Nothing changes. The same project stays open.
- [ ] Pass

### UAT-PRJ-07 Open a project that was deleted

- **Preconditions:** `block.fluut` is open. Another project, `gone.fluut`, was in the work folder when you started and you deleted it while FluutCAM runs.
- **Steps:**
  1. Click **Open**. If the dialog still lets you pick `gone.fluut` (some systems cache the list), pick it. Otherwise record that the dialog does not offer it and skip the rest.
- **Expected:** The status bar turns red and says "Failed:" followed by a reason that includes "cannot read" and the file name. The project that was open stays open and unchanged.
- [ ] Pass

### UAT-PRJ-08 Open a damaged project file

- **Preconditions:** A text file `bad.fluut` in the work folder containing only the word `garbage`.
- **Steps:**
  1. Click **Open** and pick `bad.fluut`.
- **Expected:** The status bar turns red with "Failed:" and a message saying the file is not valid TOML and where. The project that was open (if any) stays open.
- [ ] Pass

### UAT-PRJ-09 Open a project whose model file is missing

- **Preconditions:** A copy of `block` in the work folder with `block.step` deleted.
- **Steps:**
  1. Open `block.fluut` with **Open**.
- **Expected:** The window reports that the geometry cannot be read (`model.geometry.missing`, naming `block.step`), in the Messages tab or the status bar. The program does not crash. Putting `block.step` back and opening again works.
- [ ] Pass

### UAT-PRJ-10 Save and the unsaved mark

- **Preconditions:** `block` is open. No changes made.
- **Steps:**
  1. Select the toolpath "Pocket", and its **Passes** tab. Change **Step down** to `3` and press Enter.
  2. Look at the title bar.
  3. Click **Save** in the Model stage (or press Ctrl+S).
  4. Look at the title bar and the work folder.
- **Expected:** After step 1 the title shows `block.fluut *`. After step 3 the status bar says "Saved block.fluut" and the `*` is gone. The work folder has `block.fluut` and `block.fluut.bak` (the version from before the save).
- [ ] Pass

### UAT-PRJ-11 The unsaved mark goes away on undo

- **Preconditions:** UAT-PRJ-10 done; the project is saved and clean.
- **Steps:**
  1. Change **Step down** of "Pocket" to `2`. The title shows `*`.
  2. Click **Undo** in the **Edit** group (or press Ctrl+Z).
- **Expected:** The value goes back to `3` and the `*` goes away. **Redo** (Ctrl+Y) brings back `2` and the `*`.
- [ ] Pass

### UAT-PRJ-12 Save as to a new folder

- **Preconditions:** `block` open (after calculating or not).
- **Steps:**
  1. Click **Save as** in the Model stage. Pick a new, empty folder `copy` and the name `block-copy`.
  2. Look in the new folder.
  3. Open `block-copy.fluut` in a new FluutCAM window, or with **Open**.
- **Expected:** The new folder holds `block-copy.fluut`, the model file `block.step`, and the `tools` folder that the project uses. The new project opens with the same Setup and toolpaths. The title bar shows `block-copy.fluut`.
- [ ] Pass

### UAT-PRJ-13 Opening another project asks about unsaved changes

- **Preconditions:** `block` is open with an unsaved change (a `*` in the title).
- **Steps:**
  1. Click **Open** and pick another project, for example `boss/boss.fluut`.
  2. In the window that asks, choose **Cancel**.
  3. Repeat step 1, and this time choose **Don't save**.
- **Expected:** The window "Unsaved changes" says that `block.fluut` has changes that are not saved, and offers **Save**, **Don't save** and **Cancel**. **Cancel** closes it and leaves `block` open with its change. **Don't save** opens `boss`, and the change to `block` is lost.
- [ ] Pass

### UAT-PRJ-14 Undo and redo through several steps

- **Preconditions:** A new project, saved (UAT-PRJ-02).
- **Steps:**
  1. Import `block/block.step` (see [UAT-Import](UAT-Import)).
  2. Add a 3-axis Setup. Add a Parallel toolpath.
  3. Press Ctrl+Z three times.
  4. Press Ctrl+Y three times.
- **Expected:** Each Ctrl+Z removes the last step (first the toolpath, then the Setup, then the model; the status bar names each: "Undid Add toolpath" or similar). After three undos the project is as it was after creation and the title shows no `*`. Each Ctrl+Y puts a step back, in order. The viewport and the Browser follow each step.
- [ ] Pass

### UAT-PRJ-15 Typing does not undo the project

- **Preconditions:** A toolpath is selected and its settings show.
- **Steps:**
  1. Click in a number box and type a few characters, but do not press Enter.
  2. Press Ctrl+Z.
- **Expected:** The typing is undone in the box. The project's undo history is not touched (the status bar does not say "Undid ..."; **Undo** stays as it was).
- [ ] Pass

### UAT-PRJ-16 Open a rotary project

- **Preconditions:** A copy of the `shaft` folder in the work folder.
- **Steps:**
  1. Open `shaft/shaft.fluut`.
- **Expected:** The Setup "Turn" shows kind `rotary`, with five toolpaths. The viewport shows the shaft with a cylinder stock outline. The toolpaths show no error about their type (rotary types are valid in a rotary Setup).
- [ ] Pass

### UAT-PRJ-17 Change the unit with the badge

- **Preconditions:** A project in millimetres is open, with a toolpath whose **Stepover** is set (for example 3).
- **Steps:**
  1. Click the **mm** badge in the title bar. Hover it first: it says "Project unit: click to change".
  2. Look at the **Stepover** box of the toolpath.
  3. Click **Undo**.
- **Expected:** After step 1 the badge says **inch**, the title bar shows `*`, and the Stepover box shows the same length in inches (3 mm is 0.1181 in). After step 3 the badge says **mm** again. The change was one undo step. The project file's lengths stay in millimetres either way.
- [ ] Pass

### UAT-PRJ-18 Every editing action is one undo step

- **Preconditions:** A project with a Setup and a toolpath, saved.
- **Steps:**
  1. Do each of these, one at a time, and press **Ctrl+Z** once after each: change the Setup's work zero, rename the toolpath with F2, change the toolpath's tool, change its Top height offset, pick a face, move the toolpath down, disable it, duplicate it, delete it.
- **Expected:** One press of Ctrl+Z undoes exactly the action just made, each time. The status bar names the change ("Undid ..."). When every action is undone, the `*` goes away.
- [ ] Pass

### UAT-PRJ-19 Tool library references round trip

- **Preconditions:** a project with one Setup, saved. A tool library file `shared/shop.toml` in a folder beside the project's folder (see [UAT-TLS-14](UAT-Tools)).
- **Steps:**
  1. Add the library with **Add tool library…**, then save and read the project file in a text editor.
  2. Close the project and open it again.
  3. Do **Save as** into a new folder one level deeper, and read the new project file.
  4. Remove the library from the browser list, save, and read the file.
  5. Move `shared/shop.toml` away and open the project that had the reference.
- **Expected:** Step 1: the first line is `format = "fluut.project/1.1"` and a line `tool_libraries = ["../shared/shop.toml"]` follows `units`. Step 2: the library is listed and its tools are in the tool dropdown; no `*`. Step 3: the path in the new file is one `../` longer and points to the same file; the library is not copied. Step 4: the first line is `format = "fluut.project/1"` again and there is no `tool_libraries` line; the rest of the file is as before. Step 5: the project opens; the library is marked in the browser list; the status bar or the diagnostics show `project.tools.missing`.
- [ ] Pass

### UAT-PRJ-20 A project without references is unchanged

- **Steps:**
  1. Open a copy of the `block` project, press **Ctrl+S** without changing anything, and compare the file with the original.
- **Expected:** The file is identical, byte for byte.
- [ ] Pass

### UAT-PRJ-21 Closing the window asks about unsaved changes

- **Preconditions:** A saved project is open and has an unsaved change (a `*` in the title bar).
- **Steps:**
  1. Click the window's close button.
  2. Choose **Cancel**.
  3. Close the window with **Alt+F4**, and press **Esc**.
  4. Close the window again and press **Enter** (the **Save** button has the focus).
  5. Open the project again, make a change, close the window, and choose **Don't save**.
  6. Open the project again. Make a change and close the window; press **D** in the window that asks.
- **Expected:** Steps 1 and 3: the window "Unsaved changes" names the project and offers **Save**, **Don't save** and **Cancel**, and the main window is still there. Steps 2 and 3: the window stays open and the change is still there (the `*` shows). Step 4: the project is saved, then the window closes. Step 5: the window closes and the file does not hold the change. Step 6: **D** does the same as **Don't save**.
- [ ] Pass

### UAT-PRJ-22 A closing window with no unsaved changes does not ask

- **Preconditions:** A project is open with no `*` in the title bar. Then try again with no project open.
- **Steps:**
  1. Close the window.
- **Expected:** The window closes at once, with no question.
- [ ] Pass

### UAT-PRJ-23 Save before closing when the save cannot work out

- **Preconditions:** A project with an unsaved change, and a file in its folder that you can make unwritable, or a project on a drive you can disconnect.
- **Steps:**
  1. Make the project's file unwritable (or remove the drive).
  2. Close the window and choose **Save**.
  3. Close the window again, choose **Save**, and cancel any **Save as** dialog that opens.
- **Expected:** Step 2: the status bar shows why the save failed, the window does not close, and the `*` is still in the title bar. Step 3: when the project has no file any more a **Save as** dialog opens; cancelling it cancels the close and the window stays. Nothing is lost in either step.
- [ ] Pass

### UAT-PRJ-24 Save as first when the project has no file

- **Preconditions:** A project with an unsaved change whose file has been deleted outside FluutCAM.
- **Steps:**
  1. Close the window and choose **Save**.
  2. In the **Save as** dialog, choose a new name and folder.
- **Expected:** The **Save as** dialog opens after step 1. After step 2 the project is saved under the new name, then the window closes. The new file opens with the changes.
- [ ] Pass

### UAT-PRJ-25 New project asks about unsaved changes

- **Preconditions:** A project is open with an unsaved change.
- **Steps:**
  1. Click **New project**, pick a folder and name, and choose a unit.
  2. In the window that asks, choose **Save**.
- **Expected:** The window "Unsaved changes" appears after the unit question. After **Save**, the old project is saved first, and then the new empty project opens. Choosing **Cancel** instead leaves the old project open, still with its `*`, and creates no new file.
- [ ] Pass

### UAT-PRJ-26 Closing says when it stops a calculation

- **Preconditions:** A project with unsaved changes and several toolpaths that take some seconds to calculate.
- **Steps:**
  1. Click **Calculate all** and, while it runs, close the window.
- **Expected:** The window "Unsaved changes" also says that a calculation or post is running and that closing the window stops it. For a simulation it says the simulation. **Cancel** lets the work go on. More about changes made while the work runs: UAT-PRJ-50 to 53.
- [ ] Pass

### UAT-PRJ-27 Recover after a crash

- **Preconditions:** A saved project `crash-test.fluut` with at least one toolpath. FluutCAM is open on it.
- **Steps:**
  1. Add a Setup, change a toolpath setting and rename a toolpath. Do not save. The title bar shows `*`.
  2. Wait two seconds, then stop FluutCAM without closing it: on Windows end it in Task Manager, on Linux and macOS run `kill -9` on the newer of the two `fluutcam` processes (the window; the older one only watches it for crashes).
  3. Look in the project folder, then start FluutCAM and click **Open**, and choose `crash-test.fluut`.
  4. In the question that appears, click **Recover**.
- **Expected:** Step 3: next to `crash-test.fluut` there is a file `crash-test.fluut-autosave`. The window "Recover unsaved changes?" names `crash-test.fluut` and says how many changes were kept (three or more). Nothing is open behind it. Step 4: the project opens with the new Setup, the changed setting and the new name. The title bar shows `*`, and the status bar says the project was opened with the unsaved changes recovered. **Undo** steps back through the recovered changes. The file `crash-test.fluut` itself is still as you last saved it until you save.
- [ ] Pass

### UAT-PRJ-28 Discard after a crash

- **Preconditions:** As UAT-PRJ-27 after step 2: a crash left changes for `crash-test.fluut`.
- **Steps:**
  1. Start FluutCAM from the command line with the project: `fluutcam crash-test.fluut`. (Or click **Open**.)
  2. In the question, click **Discard changes**.
  3. Close the window.
  4. Open the project again.
- **Expected:** Step 1 shows the question and nothing is open. Step 2: the project opens as last saved, with no `*`, and the status bar says "Opened crash-test.fluut". The file `crash-test.fluut-autosave` holds no changes. Step 4 opens the project at once, with no question.
- [ ] Pass

### UAT-PRJ-29 Not now keeps the changes

- **Preconditions:** As UAT-PRJ-27 after step 2, and a second project open in FluutCAM.
- **Steps:**
  1. Click **Open** and choose `crash-test.fluut`.
  2. In the question, click **Not now** (or press **Esc**).
  3. Look at the title bar, then close FluutCAM and start it again.
  4. Open `crash-test.fluut` once more and click **Recover**.
- **Expected:** Step 2: the question closes, the second project is still open and unchanged, and nothing is deleted. Step 4: the question came again, and the recovered project has all of the changes.
- [ ] Pass

### UAT-PRJ-30 Saving or leaving without saving leaves nothing to recover

- **Preconditions:** A saved project open, with the project folder visible.
- **Steps:**
  1. Make a change, wait two seconds, and click **Save**. Open the project again.
  2. Make a change. Close the window and choose **Don't save**. Open the project again.
  3. Make a change. Click **Open**, choose another project, and in "Unsaved changes" choose **Don't save**. Then open the first project again.
  4. Make a change and choose **Save as** with a new name in a new folder. Make another change. Stop FluutCAM as in UAT-PRJ-27 step 2, and open the new file.
- **Expected:** Steps 1 to 3: the project opens at once with no question, and no changes come back. Step 4: the question names the new file and says one change was kept; the old folder has no `.fluut-autosave` file; **Recover** gives the project with the second change but not the first (the first was saved by Save as).
- [ ] Pass

### UAT-PRJ-31 A project that was never saved again is recovered

- **Preconditions:** None open.
- **Steps:**
  1. Click **New project**, name it `fresh`, choose a unit, then import a model and add a Setup. Do not save.
  2. Stop FluutCAM as in UAT-PRJ-27 step 2.
  3. Start FluutCAM, open `fresh.fluut` and click **Recover**.
- **Expected:** The question appears and **Recover** gives a project with the model and the Setup, shown as unsaved. The model file is in the project folder.
- [ ] Pass

### UAT-PRJ-32 The recovery question and the unsaved-changes question

- **Preconditions:** A crash left changes for `crash-test.fluut` (UAT-PRJ-27 step 2), and another project is open with an unsaved change.
- **Steps:**
  1. Click **Open** and choose `crash-test.fluut`.
  2. In "Unsaved changes", click **Save**.
  3. In the recovery question, click **Recover**.
  4. Close the window.
- **Expected:** Step 1 shows "Unsaved changes" first, about the project that is open. Step 2 saves it, and then the recovery question appears. Step 3 opens `crash-test.fluut` with its changes, shown as unsaved. Step 4 asks "Unsaved changes" for it, and **Save** saves the recovered changes.
- [ ] Pass

### UAT-PRJ-33 A new project asks for its machine

- **Preconditions:** An empty work folder. Copy the `machines` folder of the `shaft` reference project into it.
- **Steps:**
  1. Click **New project**, go to the work folder, type `on-4x` and confirm.
  2. In the window that asks for the machine and the unit, open the **Machine** list.
  3. Choose **Router with rotary axis** and click **Millimetres**.
  4. Look at **Project machine** on the title bar. Open `on-4x.fluut` in a text editor.
- **Expected:** Step 2: the list starts at **Generic 3-axis router** (shown before you open it) and has **Generic router with rotary axis** and **Router with rotary axis** (the folder's own machine). Step 3: the project is made. Step 4: **Project machine** shows **Router with rotary axis**, and the file has `machine = "shop/router-4x@1"` after `units`. There is no way to make a project without a machine.
- [ ] Pass

### UAT-PRJ-34 A project file without a machine does not open

- **Preconditions:** A copy of the `block` reference project in the work folder.
- **Steps:**
  1. Open `block.fluut` in a text editor, delete the line `machine = "fluut/generic-3axis-router@1"` and save it.
  2. In FluutCAM click **Open** and choose `block.fluut`.
  3. On the command line, run `fluut calc block.fluut`.
  4. Put the line back and open the project again.
- **Expected:** Steps 2 and 3: the project does not open, and the message says "the project has no machine: add a line such as `machine = "fluut/generic-3axis-router@1"` after `units`, naming a built-in machine or one in the project's `machines` folder". The command exits with an error. Step 4: the project opens.
- [ ] Pass

### UAT-PRJ-35 A project whose machine cannot be loaded does not open

- **Preconditions:** A copy of the `shaft` reference project in the work folder.
- **Steps:**
  1. Rename the `machines` folder of the copy to `machines-off`.
  2. Open `shaft.fluut` in FluutCAM, and run `fluut post shaft.fluut --post fluut/linuxcnc-4x -o out.ngc`.
  3. Rename the folder back and open the project again.
- **Expected:** Step 2: nothing opens and nothing is written; the error `project.machine.unknown` says "the project's machine `shop/router-4x@1` cannot be loaded: …. Add its file to the project's `machines` folder, or name a machine FluutCAM has, such as `fluut/generic-3axis-router@1`". The project is not posted with a guessed machine. Step 3: the project opens.
- [ ] Pass

## Crash reports

These tests crash the window on purpose with the environment variable `FLUUT_TEST_CRASH`. To start FluutCAM with it set:

- Windows, in PowerShell: `$env:FLUUT_TEST_CRASH="stack-overflow"; & "$env:LOCALAPPDATA\Programs\FluutCAMluutcam.exe"; Remove-Item Env:FLUUT_TEST_CRASH`
- macOS and Linux: `FLUUT_TEST_CRASH=stack-overflow fluutcam`

Use the value the test names instead of `stack-overflow`. Start FluutCAM *without* the variable to see the dialog. The crash folder is `crashes` in FluutCAM's data folder (see [Troubleshooting](Troubleshooting#crash-reports)).

### UAT-PRJ-36 A crash that is not an error in FluutCAM's code leaves a report

- **Preconditions:** The crash folder holds no report without `.seen` in its name (move any away).
- **Steps:**
  1. Start FluutCAM with `FLUUT_TEST_CRASH=stack-overflow`.
  2. Look in the crash folder.
  3. Start FluutCAM normally.
- **Expected:** Step 1: no window opens; Windows may show its own "stopped working" message. Step 2: there is one new file `crash-<number>-<number>.txt`. It says `Application: fluutcam`, `Crash: stack overflow` on Windows (`Crash: abort` on Linux and macOS, where the stack overflow ends in an abort), an `Exit status:` line, and that there is no backtrace; it ends with `Last log lines (from fluutcam.log, at most 60):` and the log lines of that start, the last saying "crashing on purpose". Step 3: the window opens with **FluutCAM stopped unexpectedly** in front. It says the FluutCAM window stopped suddenly with the same kind of crash, that unsaved changes can be recovered by opening the project again, and that the report stays on this computer. The box below shows the same text as the file.
- [ ] Pass

### UAT-PRJ-37 Copy report, Open folder and Send

- **Preconditions:** UAT-PRJ-36 step 3: the crash report dialog is open. A text editor and a web browser.
- **Steps:**
  1. Select a few lines in the report box and copy them with Ctrl+C (Cmd+C on macOS). Paste into the editor.
  2. Click **Copy report** and paste into the editor.
  3. Click **Open folder**.
  4. Click **Send…**. Do not submit the issue that opens.
  5. Paste into the issue's text box, then close the browser tab without submitting.
- **Expected:** Step 1 pastes the lines you selected. Step 2 pastes the whole report, and the dialog says "The report is on the clipboard." Step 3 opens the crash folder in the file manager, with the report in it; the dialog stays open. Step 4: the dialog says the report is on the clipboard and the new issue opens in your browser. The browser opens a new issue in the FluutCAM repository on GitHub (sign in first if GitHub asks). Its title is "Crash (stack overflow) in fluutcam" and the version (the kind of crash as in the report); its text asks what you were doing, says the report is on the clipboard, and lists the application, version, operating system and kind of crash. The report itself, the log lines and any folder name are not in the page or its address. The label `bug` is set if your account may set labels. Step 5 pastes the whole report. The dialog is still open in FluutCAM.
- [ ] Pass

### UAT-PRJ-38 Dismiss marks the report as shown

- **Preconditions:** The crash report dialog is open (UAT-PRJ-36 step 3).
- **Steps:**
  1. Click **Dismiss**.
  2. Look in the crash folder.
  3. Close FluutCAM and start it again.
  4. Make another crash (UAT-PRJ-36 step 1), start FluutCAM normally and press Esc in the dialog. Start it once more.
- **Expected:** Step 1 closes the dialog. Step 2: the report is still there, renamed to end in `.seen.txt`. Step 3: no dialog. Step 4: the dialog shows the new report; Esc closes it like **Dismiss**, and the next start shows no dialog.
- [ ] Pass

### UAT-PRJ-39 A panic and an abort

- **Preconditions:** No unseen report in the crash folder.
- **Steps:**
  1. Start FluutCAM with `FLUUT_TEST_CRASH=panic`, then start it normally.
  2. Dismiss the dialog. Start FluutCAM with `FLUUT_TEST_CRASH=abort`, then with `FLUUT_TEST_CRASH=panic`, then start it normally.
- **Expected:** Step 1: one new report; the dialog says the FluutCAM window found an error in its own code and stopped. The report has `Crash: panic`, a `Panic:` line naming the test crash, a backtrace, and the log lines, the last of them the panic itself. Step 2: two new reports. The dialog shows the newer one (the panic) and says that one older report has not been shown before; **Dismiss** marks both as shown, and the abort report says `Crash: abort`.
- [ ] Pass

### UAT-PRJ-40 The crash report comes before the recovery question

- **Preconditions:** A crash left changes for `crash-test.fluut` (UAT-PRJ-27 steps 1 and 2). No unseen report in the crash folder.
- **Steps:**
  1. Start FluutCAM with `FLUUT_TEST_CRASH=abort`.
  2. Start FluutCAM normally with the project: `fluutcam crash-test.fluut`.
  3. Click **Dismiss**.
- **Expected:** Step 2: only the crash report dialog shows; the question "Recover unsaved changes?" does not show behind it. Step 3: the recovery question shows next, as in UAT-PRJ-27.
- [ ] Pass

### UAT-PRJ-41 Stopping FluutCAM is not a crash

- **Preconditions:** No unseen report in the crash folder.
- **Steps:**
  1. Start FluutCAM and look at the running processes (Task Manager's Details tab, or `ps` on macOS and Linux).
  2. End FluutCAM with Task Manager's **End task** (Windows) or `kill` on the newer `fluutcam` process (macOS and Linux).
  3. Start FluutCAM again.
- **Expected:** Step 1: two `fluutcam` processes run; the older one uses very little memory. Step 2: both end. Step 3: no crash report dialog, and no new report in the crash folder.
- [ ] Pass

## Kept toolpaths and a project open twice

### UAT-PRJ-42 Calculated toolpaths are there when the project opens again

- **Preconditions:** A copy of the `block` reference project in the work folder.
- **Steps:**
  1. Open `block.fluut`, calculate every toolpath, and **Save**.
  2. Close FluutCAM and look in the work folder.
  3. Start FluutCAM and open `block.fluut` again.
  4. Change the step-down of one toolpath, then undo the change.
- **Expected:** Step 2: there is a `block.fluut-cache` folder with one `.tpr` file per toolpath, and no `block.fluut.lock`. Step 3: every toolpath is drawn and marked done in the Browser at once, with its time, without calculating. Step 4: the changed toolpath becomes out of date, and is done again after the undo.
- [ ] Pass

### UAT-PRJ-43 Kept toolpaths that no longer fit are calculated again

- **Preconditions:** UAT-PRJ-42 done; FluutCAM closed.
- **Steps:**
  1. Open `block.fluut` in a text editor, change `step_down` of the first toolpath, and save it.
  2. Open the project in FluutCAM.
  3. Close it. Replace one file in `block.fluut-cache` with an empty file, and rename another to a file name of its own.
  4. Open the project again.
  5. Close it, delete the `block.fluut-cache` folder, and create a plain file named `block.fluut-cache` in its place. Open the project, calculate and save.
- **Expected:** Step 2: the edited toolpath is out of date (an amber ring with a dot), and so is any later one that uses the stock it leaves; their old passes are drawn faded. The others are done. Steps 4 and 5: the project opens without any error; the toolpaths whose files were spoilt, or all of them in step 5, are **Not calculated** and calculate as usual; saving works.
- [ ] Pass

### UAT-PRJ-44 A project open in two windows

- **Preconditions:** A copy of the `block` reference project in the work folder.
- **Steps:**
  1. Open `block.fluut` in FluutCAM and change its name in the inspector. Do not save.
  2. Start a second FluutCAM and open `block.fluut` there.
  3. Click **Open read-only**. Look at the title bar and the Browser. Change a toolpath and press **Ctrl+S**.
  4. Choose `block-copy.fluut` in the dialog.
  5. Close the second window, then the first one with **Don't save**. Look in the work folder.
- **Expected:** Step 2: the question **Project in use** names your user name, this computer, a process number and the time the first window opened it; it offers **Open read-only** and **Cancel**, and no recovery question appears. Step 3: the title bar shows `block.fluut (read-only)`, the toolpaths the first window calculated are drawn, the name is the saved one, and **Ctrl+S** opens a Save as dialog. Step 4 saves `block-copy.fluut`; the title bar no longer says read-only. Step 5: the first window's change is not in `block.fluut`, and no `.fluut.lock` file is left.
- [ ] Pass

### UAT-PRJ-45 A lock left by a crash is taken over

- **Preconditions:** A copy of the `block` reference project in the work folder.
- **Steps:**
  1. Open `block.fluut`, add a Setup, and end FluutCAM from Task Manager (Windows) or with `kill -9` (Linux, macOS).
  2. Look in the work folder.
  3. Start FluutCAM and open `block.fluut`. If a crash report shows first, dismiss it.
- **Expected:** Step 2: `block.fluut.lock` and `block.fluut-autosave` are still there. Step 3: no **Project in use** question: the recovery question appears, and the project opens for editing (no "read-only" in the title bar).
- [ ] Pass

### UAT-PRJ-46 The crash report comes before the Project in use question

- **Preconditions:** A copy of the `block` reference project is open in a FluutCAM window. No unseen report in the crash folder.
- **Steps:**
  1. Start a second FluutCAM with `FLUUT_TEST_CRASH=abort` (see [Crash reports](#crash-reports)).
  2. Start it normally with the project: `fluutcam block.fluut`.
  3. Click **Dismiss**.
- **Expected:** Step 2: only the crash report dialog shows. Step 3: **Project in use** shows next, and no recovery question.
- [ ] Pass

### UAT-PRJ-47 Out-of-date passes are still shown after a reopen

- **Preconditions:** A copy of the `block` reference project in the work folder. FluutCAM closed.
- **Steps:**
  1. Open `block.fluut`, calculate every toolpath, and **Save**.
  2. Change **Stock to leave** of "Pocket" to 0.7. Look at the Browser, the viewport and the timeline. **Save** and close FluutCAM.
  3. Open `block.fluut` again. Look at the same places, in the dark and in the light theme.
  4. Click the faded passes of "Pocket", then an empty place.
  5. Set **Stock to leave** back to 0.2.
  6. Set it to 0.7 again and click **Calculate all**.
- **Expected:** Step 2: "Pocket" has an amber ring with a dot, its old passes are faded, and its clip in the timeline is an amber outline without a time. Step 3: exactly the same as before closing; the faded passes are fainter than the others in both themes. Step 4: "Pocket" is selected and its passes get clearer, but stay fainter than those of a toolpath that is up to date. Step 5: "Pocket" is done at once, without calculating, and its passes are drawn as usual. Step 6: the new passes replace the old ones.
- [ ] Pass

### UAT-PRJ-48 Out-of-date passes are never used

- **Preconditions:** Steps 1 and 2 of UAT-PRJ-47 done again, FluutCAM closed. A copy of the work folder without its `block.fluut-cache` folder.
- **Steps:**
  1. Open `block.fluut` in the work folder and click **Post** at once. Do the same in the copy, and compare the two programs.
  2. Restore the work folder to how it was before step 1, open the project and click **Simulate** at once. Do the same in the copy.
- **Expected:** Step 1: "Pocket" is calculated before the program is written, and the two programs differ only in the date and time. Step 2: "Pocket" is calculated first; the simulation shows 0.7 mm left on the pocket's walls, and the findings and times are the same in both folders.
- [ ] Pass

### UAT-PRJ-49 The kept old result follows the toolpath

- **Preconditions:** Steps 1 and 2 of UAT-PRJ-47 done again, FluutCAM closed.
- **Steps:**
  1. Open `block.fluut` and rename "Pocket" to "Pocket A". **Save as** `block2.fluut`, close, and open `block2.fluut`.
  2. Delete "Pocket A" and add a new Pocket toolpath. Then press **Ctrl+Z** until "Pocket A" is back.
  3. Delete "Pocket A" again, add a new Pocket toolpath, **Save**, close and open the project.
  4. Close it, open `block2.fluut-cache/index.toml` in a text editor, delete half of it, save, and open the project.
- **Expected:** Step 1: "Pocket A" is out of date with its old passes faded. Step 2: the new toolpath is not calculated and nothing is drawn for it; "Pocket A" comes back out of date with its old passes. Step 3: the new toolpath is **Not calculated**, with nothing drawn for it. Step 4: the project opens without an error; the toolpaths that still fit are done, and the others are **Not calculated**.
- [ ] Pass

### UAT-PRJ-50 Closing during a calculation keeps the changes made meanwhile

- **Preconditions:** A copy of the `rough3d` reference project in the work folder, opened. In "Optimised load rough" set the optimal load to 0.3 mm and the step down to 2 mm, then **Save**. Its calculation takes 10 seconds or more; use a smaller optimal load on a fast computer.
- **Steps:**
  1. Click **Calculate all**. While it runs, change **Stock to leave** of "Rest rough" to 0.4. Look at the title bar, then close the window.
  2. Click **Cancel**.
  3. While the calculation still runs, close the window again and click **Save**.
  4. Start FluutCAM and open the project.
  5. Click **Calculate all**, change **Stock to leave** of "Rest rough" to 0.6 while it runs, close the window and click **Don't save**. Open the project again.
- **Expected:** Step 1: the title bar shows `*` as soon as the value is changed. The window "Unsaved changes" appears and says that closing stops the calculation. Step 2: the calculation goes on. Step 3: FluutCAM closes within a few seconds, not at the end of the calculation. If it needs a moment, a window "One moment" with **Cancel** shows. Step 4: **Stock to leave** is 0.4. Step 5: FluutCAM closes at once, and **Stock to leave** is still 0.4.
- [ ] Pass

### UAT-PRJ-51 Open and New project during a calculation

- **Preconditions:** The project of UAT-PRJ-50, opened, and a copy of the `block` reference project.
- **Steps:**
  1. Click **Open**. Leave the file dialog open, go back to the FluutCAM window and click **Calculate all**. While it runs, change **Stock to leave** of "Rest rough" to 0.5. Now choose `block.fluut` in the dialog.
  2. Click **Save**.
  3. Open the first project again. Do step 1 with **New project** in place of **Open**, a new value of 0.7, and **Don't save**.
  4. Open the first project again. Do step 1 once more, but change nothing.
- **Expected:** Step 1: the window "Unsaved changes" appears and says that **Save** and **Don't save** stop the work. Step 2: the calculation stops and `block` opens. Step 3: when the first project opens, **Stock to leave** is 0.5. After **Don't save** the calculation stops and the new, empty project opens; the first project's file still has 0.5. Step 4: there is no question; the calculation stops and `block` opens. If your system does not let you use the window behind a file dialog, skip this case and say so.
- [ ] Pass

### UAT-PRJ-52 Save as during a calculation

- **Preconditions:** As in UAT-PRJ-51.
- **Steps:**
  1. Click **Save as**. Leave the file dialog open, click **Calculate all** in the FluutCAM window, and rename "Rest rough" to "Rest A". Choose the new name `copy.fluut` in the dialog.
  2. Wait until the calculation ends.
- **Expected:** Step 1: `copy.fluut` is written at once and is the open project, with the toolpath called "Rest A". The calculation goes on. Step 2: the title bar has no `*`. If your system does not let you use the window behind a file dialog, skip this case and say so.
- [ ] Pass

### UAT-PRJ-53 A crash during a calculation loses no change

- **Preconditions:** The project of UAT-PRJ-50, opened, with nothing unsaved.
- **Steps:**
  1. Click **Calculate all**. While it runs, rename "Rest rough" to "Kept" and change its **Stock to leave** to 0.8.
  2. Before the calculation ends, stop FluutCAM without closing it, as in step 2 of UAT-PRJ-27.
  3. Start FluutCAM, open the project and click **Recover**.
- **Expected:** Step 3: the question says that two changes were kept. After **Recover** the toolpath is called "Kept" and its **Stock to leave** is 0.8. The title bar shows `*`, and **Undo** steps back through both changes.
- [ ] Pass

### UAT-PRJ-54 Artwork in the project file

- **Preconditions:** A copy of the reference project `sheet`, closed.
- **Steps:**
  1. Open `sheet.fluut` in a text editor. Find the `[[setup.artwork]]` table of `a2` (the sign), and change `at` to `[10, 5]`. Save, and open the project in FluutCAM.
  2. Close it. Add `turn = 90` under that `at`. Open the project.
  3. Close it. Change `turn` to `trun`. Open the project.
- **Expected:** Step 1: the sign is 10 mm to the right and 5 mm to the back of where it was, and the outline and the holes are in their places. Step 2: the sign is turned to the left by 90 degrees, about its own middle. Step 3: the project does not open, and the message names `trun`.
- [ ] Pass

### UAT-PRJ-55 Only what follows the artwork goes out of date

- **Preconditions:** A copy of the reference project `sheet`, opened, calculated and saved with its results. Its toolpaths follow the artwork in this order: the sign, the holes, the outline.
- **Steps:**
  1. Close it. In a text editor, change `at` of `a1` (the outline) to `[1, 0]`. Open the project and look at the state of the three toolpaths.
  2. Close it without saving. Set `at` of `a1` back to `[0, 0]`, and add `locked = true` under it. Open the project.
- **Expected:** Step 1: the outline is out of date. The toolpaths before it are not. Step 2: no toolpath is out of date.
- [ ] Pass

### UAT-PRJ-56 The lists of a Sheet in the Browser

- **Preconditions:** A copy of the reference project `sheet`, opened.
- **Steps:**
  1. Look at the Setup **Front** in the Browser.
  2. Drag **Holes** in the list **Artwork** onto **Part**. Then right-click it and choose **Move down**.
  3. Press **F2** on **Sign** and type `Badge`.
  4. Save, close and open the project.
- **Expected:** Step 1: there are two lists, **Artwork** and **Toolpaths**. Step 2: **Holes** goes to the first place, then to the second. No toolpath goes out of date. Step 3: the artwork has the new name, also under **Used by** and in the list of picks of the toolpath. The toolpath **Sign** keeps its name. Step 4: the order and the name are as you left them.
- [ ] Pass

### UAT-PRJ-57 Artwork changed during a calculation

- **Preconditions:** A project with a Sheet whose calculation takes at least 10 seconds.
- **Steps:**
  1. Click **Calculate all**. While it runs, select artwork, type another **X**, and click **Turn 90°**.
  2. Wait until the calculation ends. Look at the artwork and at the toolpaths that use it.
- **Expected:** The changes are made at once, and none is lost. The toolpaths that use the artwork are out of date when the calculation ends.
- [ ] Pass

### UAT-PRJ-58 Save while a calculation runs

- **Preconditions:** A copy of a project whose calculation takes at least 20 seconds, saved.
- **Steps:**
  1. Click **Calculate all**. While it runs, rename the project's Setup.
  2. Press **Ctrl+S**.
  3. While it still runs, press **Ctrl+Shift+S** and save under a new name.
  4. Wait until the calculation ends. Close FluutCAM and open the new file.
- **Expected:** Step 2: the `*` after the name goes away at once, the status bar says "Saved" beside the progress, and the calculation goes on. Step 3: the new file is written at once. Step 4: there is no `*` when the calculation ends. The new file has the new Setup name, and its toolpaths are marked done.
- [ ] Pass

### UAT-PRJ-59 Cancel gives the window back

- **Preconditions:** A project with a toolpath that takes long to calculate. A job that does not look for **Cancel** is a fault; without one, only step 3 can be seen.
- **Steps:**
  1. Click **Calculate all**, then **Cancel**.
  2. Change a setting, press **Ctrl+S**, undo, and calculate and post another toolpath.
  3. Start the long calculation again and close the window. Choose **Don't save**.
- **Expected:** Step 1: the status bar says "Cancelled" within about a second, or after about 2 seconds "The job did not stop: it is dropped, with its result". Step 2: all work as usual, and the dropped work changes nothing later. Step 3: the window closes, FluutCAM ends (the task manager shows no process), and no `.fluut.lock` or recovery file is left beside the project.
- [ ] Pass
