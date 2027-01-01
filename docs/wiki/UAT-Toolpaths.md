# UAT: Toolpaths

Tests of adding, editing and calculating toolpaths. Part of the [user acceptance tests](UAT). Test files: the `block`, `ridge`, `dome`, `plate2d`, `shaft` and `holes` projects. Work on copies.

A 2-D toolpath you add in the window reports an error until you pick its faces or curves on the model (UAT-TP-21). The reference projects already have their geometry set.

---

### UAT-TP-01 Add a 3-D toolpath

- **Preconditions:** A new project with `ridge/ridge.step` imported (copy the file from the `ridge` project) and a 3-axis Setup added.
- **Steps:**
  1. Open the **Toolpaths** stage and click **Parallel** in the 3D gallery.
- **Expected:** "Parallel 1" appears in the Browser under the Setup, selected, with a hollow grey circle (not calculated). The status bar says it was added. The inspector shows the five tabs Tool, Geometry, Heights, Passes and Linking, and the tool is the 6 mm ball end mill.

![A new toolpath](images/toolpath-added.png)

- [ ] Pass

### UAT-TP-02 The galleries list all 22 types

- **Preconditions:** A project with a 3-axis Setup selected, and another with a rotary Setup (`shaft`).
- **Steps:**
  1. Open the **Toolpaths** stage with the 3-axis Setup selected. Count the buttons.
  2. Select the rotary Setup and count again.
- **Expected:** For the 3-axis Setup: the 2D gallery (8 types), Holes (Drill), 3D (8 types) and Utility (Manual NC): 18 buttons. For the rotary Setup: the Rotary gallery (4 types) and Utility (Manual NC), and no 2D, Holes or 3D gallery. Together they cover the 22 types of [Toolpath types](Toolpath-Types). An indexed Setup shows the same galleries as a 3-axis one.

![The Toolpaths stage](images/ribbon-toolpaths.png)

- [ ] Pass

### UAT-TP-03 Add toolpath needs a Setup

- **Preconditions:** A project with a model and no Setup.
- **Steps:**
  1. Open the **Toolpaths** stage and look at the toolpath buttons.
- **Expected:** They are greyed out. After a Setup is added they are available.
- [ ] Pass

### UAT-TP-04 The new toolpath goes into the selected Setup

- **Preconditions:** A project with two Setups; select "Setup 2".
- **Steps:**
  1. Click **Parallel** in the 3D gallery.
- **Expected:** The toolpath is listed under "Setup 2", at the end of its list. With nothing selected the toolpath goes into the first Setup.
- [ ] Pass

### UAT-TP-05 Calculate a toolpath

- **Preconditions:** UAT-TP-01 done.
- **Steps:**
  1. Click **Calculate all**.
  2. Watch the Browser and the status bar.
- **Expected:** During the job the status bar shows a progress bar and "Calculating Parallel 1 (1 of 1)", the toolpath's icon shows a filling ring, and **Calculate all** and **Open** are greyed out. At the end the status bar says "Calculated 1 toolpaths" (or the matching wording), the icon is a green filled circle, and the path is drawn over the model.

![A calculated toolpath](images/calculated.png)

- [ ] Pass

### UAT-TP-06 Edit a setting and see it marked out of date

- **Preconditions:** UAT-TP-05 done.
- **Steps:**
  1. Select "Parallel 1". Open the **Passes** tab.
  2. Change **Stepover** to a different value and press Enter.
  3. Look at the Browser icon.
- **Expected:** The setting shows **Reset to default**. The toolpath icon becomes an amber ring with a dot (out of date), and its old passes stay in the viewport, faded. The title shows `*`. Clicking **Calculate all** makes it green again.
- [ ] Pass

### UAT-TP-07 A setting that only changes the G-code does not mark it out of date

- **Preconditions:** UAT-TP-05 done and the toolpath is green.
- **Steps:**
  1. On the **Tool** tab change the feed rate (cutting feed) and press Enter.
  2. Look at the icon.
- **Expected:** The icon stays green. The title shows `*`.
- [ ] Pass

### UAT-TP-08 Reset to default

- **Preconditions:** UAT-TP-06 done.
- **Steps:**
  1. Click **Reset to default** by the changed setting.
- **Expected:** The setting returns to its default (shown in grey) and the button goes away. The toolpath is out of date again until calculated.
- [ ] Pass

### UAT-TP-09 Type an expression

- **Preconditions:** A toolpath is selected.
- **Steps:**
  1. In a length setting, type `1/4in` and press Enter.
- **Expected:** The setting accepts it, and shows its value in the project unit (about 6.35 in a millimetre project).
- [ ] Pass

### UAT-TP-10 Type something invalid

- **Preconditions:** A toolpath is selected.
- **Steps:**
  1. In a number box type `abc` and press Enter.
- **Expected:** A red message appears under the box, and the value is not changed. No new undo step is made. The program does not crash.
- [ ] Pass

### UAT-TP-11 Undo a setting change

- **Preconditions:** UAT-TP-06 done.
- **Steps:**
  1. Press Ctrl+Z (or click **Undo**).
- **Expected:** The setting returns to its previous value, and the icon returns to its previous state.
- [ ] Pass

### UAT-TP-12 A 2-D toolpath added in the window reports a missing selection

- **Preconditions:** A project with a model and a 3-axis Setup.
- **Steps:**
  1. Click **2D pocket** in the 2D gallery.
  2. Click **Calculate all**.
- **Expected:** The toolpath gets a red filled triangle. Its message, in the Messages tab, is that you must select drive curves or drive faces. Nothing else is changed. UAT-TP-21 fixes it by picking.

![Messages](images/messages.png)

- [ ] Pass

### UAT-TP-13 A rotary type cannot be added to a 3-axis Setup

- **Preconditions:** A project with a model and a 3-axis Setup selected.
- **Steps:**
  1. Open the **Toolpaths** stage and look for the Rotary gallery.
- **Expected:** There is no Rotary gallery. (A project file that puts a rotary type in a 3-axis Setup is calculated with the error `param.type.setup_kind`, a red triangle and a message that the toolpath runs in rotary Setups only.)
- [ ] Pass

### UAT-TP-14 Heights in the wrong order

- **Preconditions:** A calculated 3-D toolpath in a project.
- **Steps:**
  1. On the **Heights** tab set the **Retract** offset so the retract height is lower than the feed height (for example reference Stock top, offset `-10`).
  2. Click **Calculate all**.
- **Expected:** The toolpath gets a red triangle and a message that the heights must satisfy clearance, retract, feed, top and bottom in that order.
- [ ] Pass

### UAT-TP-15 A warning does not stop the toolpath

- **Preconditions:** A project from the `block` folder, calculated.
- **Steps:**
  1. Select "Cut out". Look at its icon and its messages.
- **Expected:** "Cut out" shows an amber triangle outline. The Messages tab lists the warning `param.heights.below_stock` (the bottom is below the stock bottom: the tool cuts the fixture), and it still has a path.
- [ ] Pass

### UAT-TP-16 Cancel a calculation

- **Preconditions:** `rough3d/rough3d.fluut` open (3-D roughing takes a few seconds).
- **Steps:**
  1. Click **Calculate all**.
  2. Click **Cancel** while it runs.
- **Expected:** The status bar says "Cancelled" within about a second, also while a toolpath is part way through. Toolpaths that finished are green and keep their paths. The one that was stopped and the ones that did not start are not calculated. Calculate all again finishes the rest.
- [ ] Pass

### UAT-TP-17 Calculate all the reference parts

- **Preconditions:** Copies of the reference projects.
- **Steps:**
  1. Open `block`, `ridge`, `rough3d`, `dome`, `holes`, `plate`, `plate2d`, `vcarve` and `boss` in turn. For each one click **Calculate all**.
- **Expected:** Every toolpath ends green or amber. None ends red. The status bar never shows "Failed:". No toolpath is empty, except where a note in the project says so.
- [ ] Pass

### UAT-TP-18 A toolpath is calculated once

- **Preconditions:** `block` open and calculated.
- **Steps:**
  1. Click **Calculate all** again without changing anything.
- **Expected:** The job ends at once: nothing needs calculating (the status bar says "Calculated 0 toolpaths" or similar). The paths do not change.
- [ ] Pass

### UAT-TP-19 Results are kept after closing

- **Preconditions:** `block` calculated and saved.
- **Steps:**
  1. Open `block.fluut` again (click **Open**; discard changes if asked).
- **Expected:** The toolpaths are marked done and drawn at once, without calculating (see [Calculated toolpaths are kept](Save-Undo-Recover#calculated-toolpaths-are-kept)).
- [ ] Pass

### UAT-TP-20 The number box explains what it accepts

- **Preconditions:** A toolpath is selected.
- **Steps:**
  1. Hover over a number box.
- **Expected:** A tooltip says: type a value or an expression, for example 6/2, 1/4in or tool.diameter*0.4. (A tooltip that explains each setting is not in the window yet; the meaning of every setting is in [Toolpath types](Toolpath-Types).)
- [ ] Pass

### UAT-TP-21 Pick a face for a pocket

- **Preconditions:** A new project with `plate2d/plate2d.step` imported and a 3-axis Setup added.
- **Steps:**
  1. Click **2D pocket**. Open the **Geometry** tab. Next to **Drive faces** click **Pick**.
  2. Read the banner at the top of the viewport. Move the pointer over the model.
  3. Click the floor of the pocket.
  4. Click the same face again.
  5. Click it once more, then click **Done**.
  6. Click **Calculate all**.
- **Expected:** The banner says "Picking Drive faces". The simulated stock hides. The face under the pointer lights up. After step 3 the face is tinted and the inspector says "1 selected" and lists its id. After step 4 it is off the list. After step 5 pick mode ends and the banner goes. The pocket calculates with a green circle.

![Pick mode](images/pick-mode.png)

- [ ] Pass

### UAT-TP-22 Leave pick mode with Esc, and undo a pick

- **Preconditions:** UAT-TP-21 step 1 done, in pick mode.
- **Steps:**
  1. Click two faces. Click **Undo**.
  2. Press **Esc**.
  3. Click **Pick** again, then click another toolpath in the Browser.
- **Expected:** Undo takes back the last pick only: "1 selected". Esc leaves pick mode. Selecting another row also leaves pick mode.
- [ ] Pass

### UAT-TP-23 Remove and Clear

- **Preconditions:** A pocket with two faces picked.
- **Steps:**
  1. Click **Remove** beside one face.
  2. Click **Clear**.
- **Expected:** Remove takes that one face off. Clear empties the list: "0 selected". Each is one undo step.
- [ ] Pass

### UAT-TP-24 Drill and bore take cylinders only

- **Preconditions:** A new project with `holes/holes.step` imported and a 3-axis Setup added. (The `holes` project also works.)
- **Steps:**
  1. Click **Drill**. On the **Geometry** tab click **Pick** beside **Drive faces**.
  2. Move the pointer over a flat face, then over the wall of a hole. Click the hole wall.
  3. Leave pick mode. Add a **Bore** and look at what it picks.
- **Expected:** Flat faces do not light up and a click on one adds nothing. A hole wall lights up and is added. Bore behaves the same.
- [ ] Pass

### UAT-TP-25 Pick curves and add a closed loop

- **Preconditions:** A new project with `plate2d/plate2d.step` imported and a 3-axis Setup. A **2D contour** added.
- **Steps:**
  1. On the **Geometry** tab click **Pick** beside **Drive curves**.
  2. Click one edge of the plate's outline.
  3. Click **Add closed loop (n edges)**.
- **Expected:** After step 2 the inspector offers "Add closed loop (n edges)", where n is the number of edges still to add. After step 3 the whole loop is listed and the offer goes. Picking a flat face in this field also works.
- [ ] Pass

### UAT-TP-26 Choose a tool

- **Preconditions:** A project with a toolpath (UAT-TP-01).
- **Steps:**
  1. Open the **Tool** tab. Open the **Tool** list.
  2. Pick another tool, for example the 6 mm flat end mill.
  3. Click **Undo**.
- **Expected:** The list shows lines like "Starter tools: Flat 6 mm, 6 mm flat end mill". After step 2 the toolpath's detail line in the inspector names the new tool and the toolpath is out of date. A tool that does not suit the toolpath shows a message under the list. After step 3 the first tool is back.

![The Tool tab](images/toolpath-tool.png)

- [ ] Pass

### UAT-TP-27 Edit a height

- **Preconditions:** A toolpath selected, on the **Heights** tab.
- **Steps:**
  1. Open the list of **Retract**. Choose "Model top".
  2. Type `4` in its offset box and press Enter.
  3. Open the list of **Feed**. Look at the choices.
  4. Open the list of **Retract** again.
- **Expected:** The grey line under Retract shows its default and a **Reset to default** link appears. The Feed list has "Top height". The Retract list does not. The offset takes a negative number (`-2`). Each change is one undo step and marks the toolpath out of date.

![The Heights tab](images/toolpath-heights.png)

- [ ] Pass

### UAT-TP-28 Heights in inches

- **Preconditions:** A project in inches (UAT-PRJ-03) with a toolpath.
- **Steps:**
  1. On the **Heights** tab type `0.25` in the Retract offset box. Then type `6mm`.
- **Expected:** `0.25` is a quarter inch. `6mm` is 6 millimetres, and the box shows the same length in inches (0.2362). The project file stores 6.35 and 6.
- [ ] Pass

### UAT-TP-29 Browser: rename

- **Preconditions:** A Setup with a toolpath.
- **Steps:**
  1. Click a toolpath. Press **F2**. Type `Rough pocket`, press Enter.
  2. Double-click the Setup row, type a name and press Esc.
  3. Right-click the toolpath, choose **Rename**, clear the box and press Enter.
- **Expected:** Step 1 renames it. In step 2 Esc keeps the old name. In step 3 an empty name is not accepted and the old name stays. Each rename is one undo step.
- [ ] Pass

### UAT-TP-30 Browser: delete

- **Preconditions:** A Setup with two toolpaths.
- **Steps:**
  1. Click a toolpath and press **Del**.
  2. Click **Undo**.
  3. Select the Setup, press **Del**, then click **Undo**.
- **Expected:** The toolpath goes, and Undo brings it back in its place. Deleting the Setup removes its toolpaths too, and Undo brings back all of them.
- [ ] Pass

### UAT-TP-31 Browser: reorder

- **Preconditions:** A Setup with three toolpaths A, B, C, and a second Setup.
- **Steps:**
  1. Right-click B and choose **Move up**. Then **Move down** twice.
  2. Drag C onto A.
  3. Drag A onto the second Setup row.
  4. Right-click the first toolpath: look at **Move up**.
- **Expected:** Move up and down change the order, and the calculation order follows. Dropping C on A puts C where A was. Dropping A on the second Setup moves it to the end of that Setup. **Move up** is greyed out on the first row. Each move is one undo step.
- [ ] Pass

### UAT-TP-32 Browser: disable, enable and duplicate

- **Preconditions:** A calculated toolpath.
- **Steps:**
  1. Right-click it and choose **Disable**. Click **Calculate all**.
  2. Right-click it and choose **Enable**.
  3. Right-click it and choose **Duplicate**.
- **Expected:** A disabled toolpath shows the grey circle with a slash and is skipped by Calculate. Enable brings it back. Duplicate adds "<name> copy" right after it, with the same settings and picks, selected and not calculated. Each is one undo step.
- [ ] Pass

### UAT-TP-33 Re-import keeps the picks

- **Preconditions:** UAT-TP-21 done, saved, with the model file in the project folder.
- **Steps:**
  1. Click **Re-import** in the Model stage.
  2. Select the pocket and open its **Geometry** tab.
- **Expected:** The status bar says "Re-imported 1 models, 0 selections not found". The picked face is still listed. The toolpath still calculates.
- [ ] Pass

### UAT-TP-34 Help beside each toolpath setting

- **Preconditions:** A project with `block.step`, a 3-axis Setup and a Parallel toolpath, selected.
- **Steps:**
  1. On each tab of the inspector, look at the settings.
  2. On the **Tool** tab, hold the pointer on the (i) after **Tool**, then after **Cut feed**.
  3. On the **Passes** tab, click the (i) after **Stepover** and move the pointer away. Press Esc.
  4. Compare the text with the **Stepover** row of the [Parallel](Toolpath-parallel) page.
- **Expected:** Every setting has an (i) after its name. The Cut feed text ends with its unit ("Unit: mm/min."). At step 3 the text stays open until Esc. At step 4 the text is the same as the page's "What it does", without the unit sentence.
- [ ] Pass

### UAT-TP-35 Cancel a long rotary toolpath

- **Preconditions:** `shaft/shaft.fluut` open. In the toolpath "Small diameter" (a rotary spiral) set **Advance** to 0.1 mm, the machining tolerance to 0.002 mm, and **X start** to the model left + 1, so that it takes many seconds.
- **Steps:**
  1. Select it and click **Calculate selected**. Watch the progress bar and the ring on its Browser icon.
  2. Click **Cancel** while it runs.
  3. Click **Calculate selected** again and let it finish.
- **Expected:** The bar and the ring move while the toolpath calculates; they do not sit at 0%. After **Cancel** the status bar says "Cancelled" within about a second, and the toolpath has no path. In step 3 it calculates to the end.
- [ ] Pass

### UAT-TP-36 Cancel a long 3-D roughing, waterline or 2-D toolpath

- **Preconditions:** A project with a large model and a 3-axis Setup with a stock. Add a Pocket 3D (or Optimised load 3D) toolpath with a small tool and a small step-down, a Contour toolpath with a small step-down, and a Pocket 2D toolpath on a large face, so that each takes many seconds.
- **Steps:**
  1. Select the Pocket 3D toolpath and click **Calculate selected**. Watch the progress bar and the ring on its Browser icon.
  2. Click **Cancel** while it runs.
  3. Repeat steps 1 and 2 for the Contour toolpath and the Pocket 2D toolpath.
- **Expected:** For each toolpath the bar and the ring move while it calculates; they do not sit at 0%. After **Cancel** the status bar says "Cancelled" within about a second, and the toolpath has no path.
- [ ] Pass

### UAT-TP-37 The Selected group of the ribbon and the model's menu

- **Preconditions:** `block` open and calculated.
- **Steps:**
  1. In the Toolpaths stage select the first toolpath. Look at the **Selected** group.
  2. Click **Rename**, type a name and press Enter. Press **F2** and **Esc**.
  3. Click **Disable**, then **Enable**, **Duplicate** and **Delete** in turn.
  4. Select a Setup that another is based on and look at **Delete**.
  5. Right-click **Model** in the Browser.
  6. Look at the Model stage of the ribbon.
- **Expected:** Step 1: **Rename**, **Duplicate**, **Disable**, **Move up**, **Move down** and **Delete**; **Move up** is greyed out with "It is the first in its list." Step 2: the row turns into a name box; F2 starts the same rename and Esc cancels it. Step 3: each is one undo step and the same as in the Browser menu. Step 4: **Delete** is greyed out and says that another Setup is based on this one. Step 5: the menu has **Import model**, **Re-import** and **Update linked model**, the last greyed out unless a model is linked. Step 6: the same three commands are in the Import group.
- [ ] Pass

### UAT-TP-38 A rotary toolpath wraps round the part

- **Preconditions:** `shaft/shaft.fluut` open.
- **Steps:**
  1. Open the **Toolpaths** stage, select "Large diameter" and click **Calculate selected**.
  2. Orbit round the shaft, then look along its axis (the **Left** or **Right** face of the view cube).
  3. Click a line of the path on the far side of the shaft from where the view started.
  4. Calculate "Small diameter" (the rotary spiral) and look at it the same way.
- **Expected:** At step 2 the path lies on the shaft all the way round, not as a row of upright lines above it. Seen along the axis it is a ring round the part, and the turns look round, not cornered. The rapids and the moves in and out are on the same side of the part as the cuts they lead to. At step 3 "Large diameter" is selected: the path turns bright orange and its name shows in the top-left corner. At step 4 the spiral winds round the shaft along its length.
- [ ] Pass

### UAT-TP-39 Machine axes shows the machine's X and Z travel

- **Preconditions:** UAT-TP-38 done, "Large diameter" selected.
- **Steps:**
  1. In the ribbon's **Show** group, click **Machine axes**.
  2. In the menu **⋯** of the inspector, clear the **Machine axes** check box.
  3. Right-click "Large diameter" in the Browser and tick **Machine axes**.
  4. Right-click the viewport without dragging and clear **Machine axes**.
  5. Open the **Simulate** stage and look at the **Show** group.
  6. Select a toolpath of a 3-axis Setup (open `block`) and open the **Toolpaths** stage.
- **Expected:** At step 1 the button looks pressed and the path is drawn as the machine moves: lines above the shaft in X and Z, with no turn round it; the check box in the menu **⋯** of the inspector is ticked. Steps 2 to 4 each switch the drawing back or again, and all four places always agree. Clicking the path still selects the toolpath in either drawing. At step 5 **Machine axes** is there too, with the same state. At step 6 there is no **Show** group, and no **Machine axes** in the inspector, on the Browser row's context menu or on the viewport's context menu.
- [ ] Pass

### UAT-TP-40 An indexed Setup's toolpath stays in its turned frame

- **Preconditions:** `flipside/flipside.fluut` open.
- **Steps:**
  1. Calculate all, then select "Bottom pocket" (in the Setup "Bottom", turned 180 degrees) and look at it from the front.
- **Expected:** The path lies on the part as it is turned for that Setup, the same as before this change. There is no **Machine axes** button or check box for it.
- [ ] Pass

### UAT-TP-41 3-D roughing on a turned part in an indexed Setup

- **Preconditions:** A project with a turned model that has fillets and blended faces (a chess piece, for example), a rotary Setup with a cylinder stock, and an indexed Setup based on it at 270°.
- **Steps:**
  1. Add an Optimised load 3D toolpath to the indexed Setup and click **Calculate selected**.
  2. Add a Pocket 3D toolpath to the indexed Setup and calculate it.
  3. Set the machining tolerance of both to 0.1 mm and calculate them again.
  4. Simulate the indexed Setup.
- **Expected:** Each toolpath calculates; none fails with "the section of ... is not closed". If a level cannot be sectioned, the toolpath shows an amber triangle with "the section of the part does not close at Z ..." and what is cut instead. No level cuts deeper than the step-down. The simulation shows no cut into the part.
- [ ] Pass

### UAT-TP-42 3-D roughing with a small step-down on a turned part

- **Preconditions:** UAT-TP-41 done, with its Pocket 3D toolpath.
- **Steps:**
  1. Set the step-down of the Pocket 3D toolpath to 0.2 mm, leave the other settings at their defaults, and calculate it.
  2. Set the step-down to 0.3 mm and calculate it again.
  3. Simulate the indexed Setup.
- **Expected:** Both calculate; neither fails with `cam.region.boolean_failed` ("a 2-D region boolean operation failed"). The levels are cut all the way down, and the simulation shows no cut into the part.
- [ ] Pass

### UAT-TP-43 A short stick-out is trimmed and reported

- **Preconditions:** A copy of the `dome` project. In its `tools/shop.toml`, under both tools (`ball-6` and `flat-6`), add the two lines `overall_length = 8` and `holder = { diameter = 30, length = 40 }`, and save the file. Then open `dome.fluut`.
- **Steps:**
  1. Click **Calculate all**.
  2. Select "Waterline" and open the **Messages** tab.
  3. Look at the toolpath in the viewport.
- **Expected:** "Waterline" has the amber warning icon and two warnings. The first is `cam.collision.mostly_left_out`: "93 % of the cutting is left out, because the holder would touch stock that is still there: clear the stock there first with a roughing toolpath, or use a tool with a stick-out (overall length) of at least 27.0 mm". The second is `cam.collision.trimmed`: "the holder would touch the model and the stock in 44 places: 2053.2 mm of cutting moves were left out and linked round above the part, the first at (40.484, 22.526, -9.000); a stick-out (overall length) of at least 27.0 mm would clear it". Only the rings near the top of the dome are cut; lower down, where the holder would meet the dome or the stock round the rings, the moves are left out. Between the pieces the tool lifts only as high as the holder needs to clear the dome and the stock, moves across, and comes back down; it goes up to the clearance height only where nothing lower clears. No move is kept where the holder would touch the stock, and the warning has no "may touch" part. "Flats" and "Steep and shallow" have the same two kinds of warning, and "Spiral dome" only the second, because little of it is left out; "Scallop dome" has none.
- [ ] Pass

### UAT-TP-44 Enough stick-out changes nothing

- **Preconditions:** UAT-TP-43 done. Note the cut length of each toolpath before the change: calculate the original `dome` project with `fluut calc dome.fluut` (Waterline 2293.8 mm, Flats 2003.6 mm, Spiral dome 588.7 mm, Scallop dome 369.1 mm, Steep and shallow 4259.8 mm).
- **Steps:**
  1. Close the project. In the work folder's `tools/shop.toml` change both `overall_length = 8` to `overall_length = 30` and save.
  2. Open `dome.fluut` again and click **Calculate all**.
  3. Run `fluut calc dome.fluut` in the work folder.
- **Expected:** No toolpath has the warning `cam.collision.trimmed`. The cut lengths are the same as in the original project, to the last digit.
- [ ] Pass

### UAT-TP-45 The holder in a rotary Setup

- **Preconditions:** A copy of the `shaft` project. In its `tools/shop.toml`, under both tools (`flat-6` and `ball-6`), add `overall_length = 5` and `holder = { diameter = 30, length = 40 }`, and save. Then open `shaft.fluut`.
- **Steps:**
  1. Click **Calculate all** and read the messages of each toolpath.
  2. Select "Small diameter" and look at it in the viewport, wrapped round the part.
  3. Click **Cancel** while it calculates once more (change its **Advance** to force a new calculation).
- **Expected:** "Rotary rough", "Square finish" and "Small diameter" have the warning `cam.collision.trimmed`; "Small diameter" has `cam.collision.mostly_left_out` with 65 % before it. Its `cam.collision.trimmed` says "the holder would touch the model and the stock in 90 places: 657.2 mm of cutting moves were left out and linked round above the part, the first at X 60.060, A 21.5° at radius 8.000; a stick-out (overall length) of at least 7.3 mm would clear it". (7.3 mm, not 9.0 mm: the stock is what "Rotary rough" and "Square finish" left, not the uncut Ø34 cylinder.) "Large diameter" has no such warning. On "Small diameter" the spiral is broken where the square's corners, and the stock the trimmed "Rotary rough" left beside them, come up under the holder, and between the pieces the tool goes out only as far as the holder needs to clear the square and the stock round it (below the clearance radius), turning A on the way. In step 3 the status bar says "Cancelled" within about a second.
- [ ] Pass

### UAT-TP-46 A holder that clears the model is trimmed at the stock

- **Preconditions:** UAT-TP-44 and UAT-TP-45 done.
- **Steps:**
  1. In the `dome` work folder's `tools/shop.toml` change both `overall_length = 30` to `overall_length = 18`, save, open `dome.fluut` again and click **Calculate all**. (18 mm clears the dome itself.)
  2. Select "Waterline" and open the **Messages** tab.
  3. In the `shaft` work folder's `tools/shop.toml` change both `overall_length = 5` to `overall_length = 9`, save, open `shaft.fluut` again and click **Calculate all**.
- **Expected:** In step 2, "Waterline" has the warning that 72 % of the cutting is left out, and after it "the holder would touch the stock in 46 places: 1590.4 mm of cutting moves were left out and linked round above the part, the first at (39.926, 20.884, -19.000); a stick-out (overall length) of at least 29.0 mm would clear it": the stock is 1 mm above the dome, and outside the rings the waterline cuts it is still there when the holder comes down. The message names only the stock, not the model. `fluut calc dome.fluut` gives Waterline 680.2 mm, Flats 503.0 mm, Spiral dome 590.5 mm, Scallop dome 369.1 mm and Steep and shallow 1501.3 mm. "Flats" and "Steep and shallow" have a warning that names only the stock too; "Spiral dome" and "Scallop dome" have none. In step 3 no toolpath of `shaft` has the warning `cam.collision.trimmed` (9 mm reaches from the Ø16 part to the Ø34 stock cylinder), and `fluut calc shaft.fluut` gives the same cut lengths as the original project (Rotary rough 4275.5 mm, Square finish 994.4 mm, Large diameter 1356.8 mm, Small diameter 1031.5 mm).
- [ ] Pass

### UAT-TP-47 A second finishing toolpath sees the first

- **Preconditions:** A fresh copy of the `dome` project (no tool changes), opened in FluutCAM.
- **Steps:**
  1. Turn off "Waterline" and "Flats" (right-click each in the Browser, **Disable**) and click **Calculate all**. Run `fluut calc dome.fluut` in the work folder after saving, and note the cut length of "Spiral dome".
  2. Turn "Waterline" and "Flats" on again, save, and click **Calculate all**. Run `fluut calc dome.fluut` again.
  3. Select "Waterline", change its **Step down** and look at the Browser.
- **Expected:** In step 1 "Spiral dome" has a cut length of 603.2 mm; in step 2 588.7 mm: it feeds down to its entries from above what the waterline and the flats left, not from above the uncut block, so 14.5 mm less of it is spent feeding through air. Its passes over the dome are the same. "Scallop dome" (369.1 mm) and "Steep and shallow" (4259.8 mm) do not change. In step 3 "Flats", "Spiral dome", "Scallop dome" and "Steep and shallow" are all marked out of date, as well as "Waterline": every toolpath after it depends on the stock it leaves.
- [ ] Pass

### UAT-TP-48 A rotary toolpath sees the rough before it

- **Preconditions:** A copy of the `shaft` project. In its `tools/shop.toml`, under `ball-6` only, add `overall_length = 6` and `holder = { diameter = 8, length = 30 }`, and save. Then open `shaft.fluut`.
- **Steps:**
  1. Turn off "Rotary rough", save, and run `fluut calc shaft.fluut` in the work folder.
  2. Turn "Rotary rough" on again, save, and run `fluut calc shaft.fluut` again.
  3. Click **Calculate all** in the window and select "Square finish".
- **Expected:** In step 1 "Square finish" has the warning "the holder would touch the stock in 40 places: 391.6 mm of cutting moves were left out and linked round above the part, the first at X 34.006, A 0.0° at radius 10.999; ..." and a cut length of 753.8 mm, and "Small diameter" is left out entirely ("... in 1 place: 1005.5 mm of cutting moves were left out ..., a stick-out (overall length) of at least 9.0 mm would clear it"; cut 0.0 mm): the holder meets the uncut Ø34 cylinder. In step 2 "Square finish" has no warning and cuts 994.4 mm, as in the original project, and "Small diameter" cuts 1074.8 mm with the warning "the holder would touch the stock in 9 places: 34.9 mm of cutting moves were left out ...": the rough has taken the cylinder away and only the stock left near the square's corners still meets the holder. In step 3 the window shows the same messages as step 2.
- [ ] Pass

### UAT-TP-49 An indexed Setup after a rotary one starts from its finishing

- **Preconditions:** A copy of the `shaft` project. At the end of `shaft.fluut` add an indexed Setup based on the rotary one, turned to 90° and starting from its stock, with one parallel toolpath:

  ```toml
  [[setup]]
  id          = "s2"
  name        = "Flats"
  kind        = "indexed"
  based_on    = "s1"
  index_angle = { mode = "absolute", value = 90 }
  stock       = { kind = "from_previous" }

    [[setup.toolpath]]
    id   = "c1"
    name = "Top"
    type = "parallel"
    tool = "shop#ball-6"

      [setup.toolpath.passes]
      stepover = 3
  ```
- **Steps:**
  1. Add `enabled = false` under the `id` of "Square finish", "Large diameter" and "Small diameter" (`t2`, `t3`, `t4`), save, and run `fluut calc shaft.fluut`.
  2. Remove those three lines, save, and run `fluut calc shaft.fluut` again.
  3. Open the project in the window, click **Calculate all**, and simulate the "Flats" Setup.
- **Expected:** In step 1 "Top" cuts 1205.6 mm with 12.7 mm of rapids, and warns "the tool above its flute length would go into the stock in 4 places: 7.0 mm of cutting moves were left out ...". In step 2 it cuts 1206.5 mm with 11.9 mm of rapids, and the warning says 6.1 mm, the first at (60.218, -12.000, -15.000): it starts from the stock the rotary finishing left, not from what the rough left. No move is kept with a "may touch" note. In step 3 the simulation of "Flats" shows no cut into the part.
- [ ] Pass

### UAT-TP-50 A dense trimmed toolpath crosses its gaps low

- **Preconditions:** A copy of the `dome` project. In its `tools/shop.toml` add a third tool, a copy of `ball-6` with `id = "ball-6h"`, `number = 3`, and the two lines `overall_length = 8` and `holder = { diameter = 30, length = 40 }`. In `dome.fluut` replace the toolpaths "Spiral dome", "Scallop dome" and "Steep and shallow" with one parallel toolpath using it:

  ```toml
    [[setup.toolpath]]
    id   = "d1"
    name = "Dense parallel"
    type = "parallel"
    tool = "shop#ball-6h"

      [setup.toolpath.passes]
      machining_tolerance = 0.005
      stepover            = 0.1
  ```
- **Steps:**
  1. Run `fluut calc dome.fluut` in the work folder.
  2. Open the project in the window, click **Calculate all**, select "Dense parallel" and look at it in the viewport.
  3. Simulate the Setup.
- **Expected:** In step 1 "Dense parallel" has the warning "the holder would touch the model and the stock in 3096 places: 32048.4 mm of cutting moves were left out ..." and an estimated time of 19:26 (it was 53:59 when every gap went up to the clearance height; without the holder the toolpath takes 21:38). In step 2 the links over the gaps stay low over the dome, just above the holder's reach, not up at the clearance height. In step 3 there is no gouge and no rapid in the stock, and and no holder finding: where trimmed cuts end on the flat round the dome the holder is only level with the stock's top, within the 0.001 mm that calculation and Simulate both allow.
- [ ] Pass

### UAT-TP-51 Rotary gaps are crossed just above round faces

- **Preconditions:** UAT-TP-45 done: a copy of the `shaft` project whose two tools have `overall_length = 5` and `holder = { diameter = 30, length = 40 }`.
- **Steps:**
  1. Run `fluut calc shaft.fluut` in the work folder.
  2. Open the project in the window, click **Calculate all**, select "Square finish" and look at it wrapped round the part.
  3. Simulate the Setup.
- **Expected:** In step 1 "Rotary rough" cuts 4087.7 mm with 701.9 mm of rapids, "Square finish" 949.1 mm with 303.0 mm and "Small diameter" 377.3 mm with 38.2 mm. The warnings are the same as in UAT-TP-45. In step 2 the links over the gaps keep close to the part: over a round part 1 mm (the safety distance) above it, not out at the corner of the box round it, and over the square no higher than its corners come as A turns on the way across. In step 3 there is no gouge and no rapid in the stock.
- [ ] Pass

### UAT-TP-52 Open the command palette and run a command

- **Preconditions:** The `block` project is open and the toolpath "Cut out" is selected in the Browser.
- **Steps:**
  1. Press **Ctrl+K** (**Cmd+K** on macOS).
  2. Type `dupl`.
  3. Press **Enter**.
  4. Click **Commands** on the title bar, then press **Esc**.
  5. Press **Ctrl+K**, then **Ctrl+K** again.
- **Expected:** In step 1 the palette opens over the window with the cursor in its search box, and lists the commands with their keys (**Save** shows **Ctrl+S**, **Rename** shows **F2**, **Delete** shows **Del**). In step 2 only **Duplicate** is left. In step 3 the palette closes and "Cut out" is copied just after itself, as with the **Duplicate** button, and one **Undo** removes the copy. In step 4 the button opens the palette and **Esc** closes it. In step 5 the second press closes it.
- [ ] Pass

### UAT-TP-53 Searching and the keys of the palette

- **Preconditions:** The `block` project is open.
- **Steps:**
  1. Open the palette and type `workpiece`, then `SIMULATE PL`, then `add par`, then `zzz`.
  2. Clear the box and type `se`. Press **Down** twice, then **Up** once.
  3. Press **Esc**. Open the palette again and click outside it.
  4. Click in a number box of the inspector, open the palette, press **Esc**, and type.
- **Expected:** In step 1 `workpiece` lists **Stock**, **Work zero** and an **Add** command for each kind of fixture the Setup can have; `SIMULATE PL` lists **Play or pause**; `add par` lists the **Parallel** toolpath types, with the tab and group beside each; `zzz` says no command matches. In step 2 names that start with a word beginning `se` come before those that only have the tab or group name matching, and the highlight moves one row each press and stops at the first and last rows. In step 3 both close the palette. In step 4 the typing goes back to the number box.
- [ ] Pass

### UAT-TP-54 A command that cannot run, and the palette over a question

- **Preconditions:** The `block` project is open with nothing to undo, and no toolpath selected (click the Setup in the Browser).
- **Steps:**
  1. Open the palette, type `undo` and press **Enter**.
  2. Press **Ctrl+N** while the palette is open.
  3. Close the palette. Make a change (for example **Duplicate** a toolpath), then close the window so the unsaved-changes question shows, and press **Ctrl+K**.
- **Expected:** In step 1 **Undo** is greyed out with "There is nothing to undo.", as on the ribbon button, and **Enter** does nothing: the palette stays open. In step 2 the New project dialog does not open. In step 3 the question shows and the palette does not open; answer **Cancel**.
- [ ] Pass

### UAT-TP-55 Go to an object from the palette

- **Preconditions:** The `block` project is open, in the **Model** stage.
- **Steps:**
  1. Press **Ctrl+K** and type the name of the second toolpath. Click its **Go to** row.
  2. Press **Ctrl+K**, type the name of the Setup and choose its **Go to** row with **Enter**.
  3. Press **Ctrl+K**, type the name of a tool of a built-in library and choose its **Go to** row.
  4. Add a second Setup, give it the same name as the first, and type that name in the palette.
- **Expected:** In step 1 the Toolpaths stage opens with the toolpath selected and in view in the Browser. In step 2 the Setup stage opens with the Setup selected. In step 3 the Tools window opens with that tool shown. In step 4 the two rows read "Setup, number 1" and "Setup, number 2".
- [ ] Pass

### UAT-TP-56 Go to a fixture, a model and a body

- **Preconditions:** A project with a rotary Setup that has a chuck, and an imported model.
- **Steps:**
  1. Close the Setup and **Model** groups of the Browser.
  2. With the palette, go to "Chuck 1", then to the model by its file name, then to a body by its name.
- **Expected:** The chuck selects its Setup in the Setup stage and marks **Fixtures** in the inspector. The model and the body open the **Model** group and show the row in the Model stage.
- [ ] Pass

### UAT-TP-57 Change a shortcut and put it back

- **Preconditions:** The `block` project is open.
- **Steps:**
  1. In the **Library** stage click **Keyboard shortcuts**. Search for `stock`, click **Change** and press **Ctrl+R**.
  2. Close the window and press **Ctrl+R**. Hover the **Stock** button.
  3. Close FluutCAM, start it again and press **Ctrl+R** in the project.
  4. Open the window and click **Default** on **Stock**.
- **Expected:** In step 2 the Setup is selected with the stock marked, and the tooltip shows **Ctrl+R**. In step 3 the key still works. In step 4 **Stock** reads "None" and **Ctrl+R** does nothing.
- [ ] Pass

### UAT-TP-58 A key in use, a reserved key, and typing

- **Preconditions:** As UAT-TP-57.
- **Steps:**
  1. **Change** the keys of **Stock** and press **Ctrl+O**.
  2. Click **Use it for Stock**, then **Reset all to defaults**.
  3. **Change** again and press **Ctrl+C**, then **Change** and press **Esc**.
  4. Give **Stock** the key **Q**. Click in a number box of the inspector and type `q`.
- **Expected:** In step 1 the window says Open has the keys and nothing opens. In step 2 the keys move to Stock and Open reads "None", and the reset puts both back. In step 3 **Ctrl+C** is refused with the reason, and **Esc** changes nothing. In step 4 the box receives the letter and Stock does not run.
- [ ] Pass

### UAT-TP-59 The undo history

- **Preconditions:** The `block` project is open.
- **Steps:**
  1. Duplicate a toolpath three times. Click **History** beside Undo and Redo.
  2. Click **Start of the history**, then the second step.
  3. Start **Calculate all** and look at the window while it runs.
- **Expected:** In step 1 the three steps are listed by name, the last one marked. In step 2 all three copies go at once, then two come back; the step after them is dimmed. In step 3 the window says a job is running and no step can be clicked.
- [ ] Pass

### UAT-TP-60 The ribbon in a narrow window

- **Preconditions:** The `block` project is open.
- **Steps:**
  1. Make the window about 1280 pixels wide and click each stage tab in turn.
  2. Make it as narrow as it goes, on the Toolpaths stage. Hold Shift and turn the mouse wheel over the ribbon.
- **Expected:** On every stage all groups have the same top and bottom edge and each shows its name, **Edit** and **Job** included. In step 2 **Edit** and **Job** stay at the right end, and the other groups scroll so that each can be reached.
- [ ] Pass

### UAT-TP-61 Add a toolpath from a picked face or edge

- **Preconditions:** The `block` project is open.
- **Steps:**
  1. Click the pocket floor in the viewport. On the Toolpaths stage click **2D pocket**.
  2. Click an edge of the pocket. Right-click it, choose **Add toolpath**, **2D**, **2D contour**.
  3. Click the floor again and add **Drill** from **Add toolpath** in the menu **⋯** of the inspector.
- **Expected:** In step 1 the new toolpath's faces to machine hold the floor. In step 2 the viewport says "Picked edge", the edge is tinted, and the new contour's drive curves hold it. In step 3 the drill is added with no pick. Each is one undo step.
- [ ] Pass

### UAT-TP-62 The model and the inspector's move and detach buttons

- **Preconditions:** The `flipside` project is open.
- **Steps:**
  1. Click **Model** in the Browser.
  2. Right-click **Model** and look at the menu.
  3. Select the second Setup and click **⋯** in the inspector.
- **Expected:** In step 1 the menu **⋯** of the inspector has **Import model**, **Re-import**, **Update linked model** and **Show all**, and the inspector lists each model file with its number of bodies. In step 2 the menu has the same commands. In step 3 the menu has **Move up**, **Move down** and **Detach from parent**, greyed out with a reason where they cannot run.
- [ ] Pass

### UAT-TP-63 A rotary gap is crossed beside what the tool passes by

- **Preconditions:** A copy of the `flipside` project (a plate 80 × 50 × 16 mm with pockets). In its `tools/shop.toml` add a second tool:

  ```toml
  [[tool]]
  id             = "flat-6h"
  name           = "6 mm flat, short"
  number         = 2
  shape          = "flat"
  diameter       = 6.0
  flute_length   = 25
  overall_length = 5
  holder         = { diameter = 14, length = 40 }

    [[tool.preset]]
    material  = "MDF"
    rpm       = 18000
    feed      = 2000
    plunge    = 600
  ```

  In `flipside.fluut` replace both Setups with this one:

  ```toml
  [[setup]]
  id          = "s1"
  name        = "Turn"
  kind        = "rotary"
  material    = "MDF"
  orientation = { rotary_axis = "+X" }
  stock       = { kind = "cylinder", radius = 27, length = 82 }
  zero        = { x = "stock_left" }

    [[setup.toolpath]]
    id   = "t1"
    name = "Long tool"
    type = "rotary_along_x"
    tool = "shop#flat-6"

      [setup.toolpath.passes]
      machining_tolerance = 0.05
      stepover_deg        = 5

    [[setup.toolpath]]
    id   = "t2"
    name = "Short tool"
    type = "rotary_along_x"
    tool = "shop#flat-6h"

      [setup.toolpath.passes]
      machining_tolerance = 0.05
      stepover_deg        = 5
  ```
- **Steps:**
  1. Run `fluut calc flipside.fluut` in the work folder.
  2. Open the project in the window, click **Calculate all**, select "Short tool" and look along the X axis at the links over its gaps.
  3. Simulate the Setup.
- **Expected:** In step 1 "Short tool" has the warning "the holder would touch the model and the stock in 237 places: 2719.2 mm of cutting moves were left out ..." and cuts 5604.2 mm with 1638.5 mm of rapids. (When the plate's edges counted wherever they were beside the tool, and the stock at every angle, it was 6539.6 mm with 2573.2 mm of rapids, for the same places: the tool went further out over each gap, and fed further down after it.) "Long tool" cuts 8439.8 mm with 473.4 mm of rapids and has no warning. In step 2, where the plate leans over beside the tool, the links stay near the part and do not go out to the plate's edge. In step 3 there is no gouge, no rapid in the stock and no holder finding.
- [ ] Pass

### UAT-TP-64 3-D roughing keeps clear of overhangs

- **Preconditions:** A copy of the `flipside` project, opened. In the Setup "Top", every toolpath is deleted.
- **Steps:**
  1. Set the index angle of the Setup "Top" to 45°. The walls of the block now lean over.
  2. Add a **3D pocket** toolpath with the 6 mm flat tool and a step-down of 3 mm, and calculate it.
  3. Simulate the Setup.
  4. Do steps 2 and 3 with a **3D optimised load** toolpath in place of the 3D pocket, with an optimal load of 1.5 mm. It takes a minute or two to calculate.
  5. Repeat steps 1 to 3 at 30° and at 60°.
- **Expected:** The simulation reports no gouge at any angle. The material under the leaning walls is left standing: the tool goes past the lowest edge that hangs over it, not in below it. The 3D pocket may show "part of a level is narrower than the tool, or lies under an overhang, and is left uncut".
- [ ] Pass

### UAT-TP-65 Progress of a long Parallel, Scallop and Spiral toolpath

- **Preconditions:** A project with a large curved model and a 3-axis Setup. Add a Parallel, a Scallop and a Spiral toolpath, each with a ball tool, a stepover of 0.2 mm or less and a machining tolerance of 0.002 mm, so that each takes many seconds.
- **Steps:**
  1. Select the Parallel toolpath and click **Calculate selected**. Watch the progress bar and the ring on its Browser icon until it ends.
  2. Change its stepover a little, click **Calculate selected** again, and click **Cancel** when the bar is about half full.
  3. Repeat steps 1 and 2 for the Scallop toolpath and the Spiral toolpath.
- **Expected:** In step 1 the bar and the ring fill from left to right while the toolpath calculates. They do not stay at 0% and then jump to the end, and they never step back. In step 2 the status bar says "Cancelled" within about a second, and the toolpath has no path.
- [ ] Pass

### UAT-TP-66 The bar does not step back when levels are added

- **Preconditions:** A project with a large model that has sloping walls, and a 3-axis Setup. Add a Contour toolpath with a ball tool, a step-down of 4 mm and a scallop height of 0.02 mm, and a Trace toolpath along a long curve with many levels (a step-down of 0.1 mm).
- **Steps:**
  1. Select the Contour toolpath and click **Calculate selected**. Watch the progress bar until it ends.
  2. Do the same with the Trace toolpath.
- **Expected:** The bar only moves forward, from 0% to its end, in both. It may move faster in one part than in another.
- [ ] Pass

### UAT-TP-67 Changes made during a calculation all hold

- **Preconditions:** A project with a 3D toolpath that takes at least half a minute to calculate, a 2D pocket with no drive faces, and two tool library files outside the project folder.
- **Steps:**
  1. Start **Calculate all**. While it runs, pick a face for the pocket's drive faces, then a second face.
  2. Add the first tool library, then the second.
  3. Type a new X stock margin for the Setup, then a new Y margin.
  4. Right-click the last toolpath and choose **Move up**, twice.
  5. Wait for the calculation to end.
  6. Press **Undo** once.
- **Expected:** The window shows the changes only when the calculation ends. Then the pocket has both faces, both libraries are listed, both margins are as typed, and the toolpath has moved up one place: the status bar says "Not changed" because the list changed before the second move was made. **Undo** takes back one change only.
- [ ] Pass

### UAT-TP-70 Leads keep out of the part

- **Preconditions:** A copy of the `block` project, opened: a block with a rectangular pocket and a boss in it. In its Setup, every toolpath is deleted.
- **Steps:**
  1. Add a **3D pocket** toolpath with the 6 mm flat tool. Under **Linking**, set the lead-in and the lead-out to **arc** with a radius of 3 mm. Calculate it and simulate the Setup.
  2. Set both leads to **linear** with a length of 10 mm. Calculate and simulate again.
  3. Do steps 1 and 2 with a **3D optimised load** toolpath, with an optimal load of 1.5 mm, in place of the 3D pocket.
  4. Delete it. Add a **2D contour** toolpath along the outer edge of the pocket's floor (not round the boss that stands in it), with the side **inside**, and leave the leads as they are. Calculate and simulate.
  5. Set its lead-in and lead-out to **none**, and calculate.
- **Expected:** The simulation reports no gouge at any step. Where a lead has no room, the toolpath shows a warning that says how many leads were made shorter or turned, or were left out, and the leads you see in the viewport stay off the walls. In step 5 there is no such warning.
- [ ] Pass

### UAT-TP-75 A small tool does not go into a round part beside a slot

- **Preconditions:** A STEP file, drawn in your CAD program, of a round bar of 20 mm diameter and 40 mm length that lies along X, with a slot along its whole length: 4 mm wide, its flat floor 5 mm from the bar's axis, turned 50° about the axis from straight up. A second STEP file of a plain ball of 16 mm diameter. A tool library with a flat tool of 1 mm diameter and a ball nose tool of 6 mm.
- **Steps:**
  1. Make a project from the bar with a 3-axis Setup. Add a **Contour** toolpath with the 1 mm flat tool and a step-down of 1.5 mm. Calculate it and look along the X axis.
  2. Add a **Steep and shallow**, a **Spiral** and a **Parallel** toolpath with the same tool and a stepover of 0.7 mm. Calculate them.
  3. Simulate the Setup.
  4. Make a project from the ball with a 3-axis Setup. Add a **Contour** toolpath with the 6 mm ball nose tool and a step-down of 0.6 mm. Calculate and simulate it.
- **Expected:** In steps 1 and 2 no toolpath goes through the bar: beside the slot's edge on the side of the bar the tool stays outside the round face. The simulation reports no gouge. In step 4 the toolpath goes round the ball, not through it, and the simulation reports no gouge.
- [ ] Pass

### UAT-TP-80 Horizontal and Contour keep off walls that meet in sharp corners

- **Preconditions:** A model of a flat plate, about 100 × 80 mm, with two blocks standing on it side by side. The gap between them is a little narrower than the tool, for example 5 mm for a 6 mm flat tool. One block is turned by about 20°, so that it comes nearer to the other at one end. A project with the model and one Setup.
- **Steps:**
  1. Add a **Horizontal** toolpath with the 6 mm flat tool. Calculate it and simulate the Setup.
  2. Look at the passes on the plate, near both ends of the gap.
  3. Add a **Contour** toolpath with the same tool and a step-down of 3 mm. Under **Linking**, set **Retract** to **stay down**. Calculate and simulate.
  4. Set **Retract** to **minimum**. Calculate and simulate again.
  5. Set a boundary for the Horizontal toolpath that crosses one of the blocks. Calculate and simulate.
- **Expected:** The simulation reports no gouge at any step. The passes go round both blocks as one, into the corner at each end of the gap and out again, and none goes through the gap. No toolpath shows a warning whose code ends in `outline_lost`. In step 5 the plate is cut right up to the boundary and round the part of the block inside it.
- [ ] Pass

### UAT-TP-85 Compensation in the control needs leads

- **Preconditions:** A copy of the `block` project, opened: a block with a rectangular pocket and a boss in it. The post is `fluut/linuxcnc`. In its Setup, every toolpath is deleted.
- **Steps:**
  1. Add a **2D contour** toolpath round the outer edge of the block with the 6 mm flat tool and the side **outside**. Set its compensation to `control` and leave the leads as they are. Calculate it.
  2. Set the lead-in to **none**. Calculate.
  3. Set the lead-in to **arc** with a radius of 4 mm and a length of 4 mm, and the lead-out to **none**. Calculate.
  4. Set the lead-out to **arc** too, with a radius of 4 mm and a length of 4 mm. Calculate, and post.
  5. Set the ramp to **profile**. Calculate.
  6. Choose the post `fluut/grbl` and post.
- **Expected:** Steps 1 to 3 give an error, `param.contour_2d.compensation.lead`, and no path: in step 1 for the radius and the length of the lead-in, in step 2 because there is no lead-in, and in step 3 because there is no lead-out. The message says to set at least 3.01 mm. Step 4 gives a path that starts and ends beside the block. In the program each depth has `G41 D` and the tool number after the plunge, then a straight `G1`, then an arc; it ends with an arc, a straight `G1` and `G40`, before the tool goes up. In step 5 the toolpath has the warning `cam.linking.ramp_fallback`, and the tool plunges beside the block. In step 6 nothing is written, and the message says that the post has no `cutter_comp` blocks.
- [ ] Pass

### UAT-TP-90 Horizontal goes round low bumps

- **Preconditions:** A model of a flat plate, about 60 × 45 mm, and on it, as separate bodies, three small square posts of 0.1 × 0.1 mm that stand 0.02 mm, 0.05 mm and 0.1 mm above the plate, at least 12 mm apart and from the edges. A project with the model and one Setup.
- **Steps:**
  1. Add a **Horizontal** toolpath with a 6 mm ball tool and a stepover of 1 mm. Calculate it.
  2. Zoom in on each post, from above.
  3. Set the pattern to `raster` and calculate again.
  4. Change the tool to a 6 mm bull nose tool with a corner radius of 0.5 mm and a stepover of 2 mm. Calculate.
- **Expected:** The passes go round every post, and none goes over it, in all the steps. The way round is a small circle: with the ball tool its radius is about 0.35 mm at the lowest post, 0.55 mm at the middle one and 0.77 mm at the highest. The rest of the plate is cut. There is no warning other than those on the shape of the tool and the stepover.
- [ ] Pass

### UAT-TP-91 Pockets hardly wider than the tool are cut

- **Preconditions:** A model of a block, 60 × 45 × 12 mm, with a rectangular pocket 6.3 × 6.4 mm and 8 mm deep near its middle, and another of 7 × 12 mm. A project with the model and one Setup.
- **Steps:**
  1. Add a **Horizontal** toolpath with a 6 mm flat tool. Calculate it.
  2. Add a **Contour** toolpath with the same tool and a step-down of 2 mm. Calculate it and simulate the Setup.
- **Expected:** Both toolpaths go down into both pockets: Horizontal cuts their floors, and Contour goes round their walls at every step. The simulation reports no gouge. If a pocket is not cut, the toolpath has a warning whose code ends in `pocket_missed` and that gives its place.
- [ ] Pass

### UAT-TP-92 A flat whose edges do not close is not cut

- **Preconditions:** A STEP model with a fault: a plate with a boss on it, where one edge round the foot of the boss starts 0.05 mm away from the end of the edge before it. A project with the model and one Setup.
- **Steps:**
  1. Add a **2D pocket** toolpath with the 6 mm flat tool and pick the flat round the boss as its drive face. Calculate.
  2. Do the same with **2D optimised load** and with **Face**.
  3. Add a **Horizontal** toolpath with the same tool. Calculate.
- **Expected:** Steps 1 and 2 give the error `cam.geometry.face_open` and no path. The message gives the place of the gap, at the foot of the boss. In step 3 the toolpath has the warning `cam.horizontal.flat_open` with the same place, and no pass on that flat; other flats are cut.
- [ ] Pass

### UAT-TP-93 A damaged face stops the toolpaths and is an error in the simulation
- **Preconditions:** A copy of the `block` reference project (`crates/fluut-cli/tests/projects/block`). In the copy, open `block.step` in a text editor, find the line that starts with `#64=EDGE_LOOP` and delete `,#63` from it. One side of the block now has only three of its four edges.
- **Steps:**
  1. Open the project and calculate all toolpaths.
  2. Add a **Parallel** toolpath with the 6 mm flat tool. Calculate it.
  3. In "Pocket" and "Pocket floor raster", add the damaged side to **Excluded faces**: it is the face that the message of step 1 names. Calculate them. Turn the other toolpaths off and simulate the Setup.
  4. Open the project as it was before you changed it, calculate all toolpaths and simulate the Setup.
- **Expected:** In steps 1 and 2 every toolpath stops with the error `cam.geometry.face_open`. The message names the face `f-494.1` and gives a place at a corner of the block. In step 3 the two pockets are calculated and have the warning `cam.geometry.face_unchecked` with the same face and place. The simulation has the error `sim.part.face_unusable`, which names the face too; a click on it goes to the place. In step 4 there is none of these messages.

### UAT-TP-94 Picks of different depth are each cut to their own

- **Preconditions:** A model of a block, 60 × 40 × 20 mm, with two pockets beside each other, one 5 mm deep and one 12 mm deep, and a second model where the two pockets meet, so that there is a step in the floor. A project for each, with one Setup.
- **Steps:**
  1. In the first project add a **2D pocket** toolpath with the 6 mm flat tool and pick the floors of both pockets. Leave the heights as they are. Calculate it and simulate the Setup.
  2. Do the same with **2D optimised load**, and with **2D contour** with the side **inside** and the walls of both pockets picked.
  3. In the second project add a **2D pocket** toolpath with both floors picked. Calculate and simulate.
  4. Set its bottom height to `stock_top` with the offset -4. Calculate.
  5. Set the bottom height back to `selection`, and the top height to `stock_top` with the offset -6. Calculate.
- **Expected:** In steps 1 to 3 every pocket is cut to its own floor, and the simulation reports no gouge. In step 3 the higher floor is cleared right up to the step, and the lower one up to the wall below it. In step 4 both sides are cut 4 mm deep. Step 5 gives the error `param.heights.order`, which names the floor at Z 15 (from the bottom of the block), and no path.
- [ ] Pass

### UAT-TP-95 Holes must be open from above, and corners are not holes

- **Preconditions:** A model of a block, 60 × 40 × 20 mm, with: a 5 mm hole all the way through; a 5 mm hole from below that ends 10 mm under the top; a 5 mm hole under a counterbore of 10 mm; a pocket, 12 mm deep, with corners of radius 2.5 mm. A project with one Setup and the 5 mm drill.
- **Steps:**
  1. Add a **Drill** toolpath, pick nothing and set the hole diameter from 4.9 to 5.1. Calculate.
  2. Pick the wall of the hole from below. Calculate.
  3. Pick one round corner of the pocket instead. Calculate.
  4. Pick the wall of the through hole. Calculate and simulate.
  5. Do steps 1 to 3 with a **Bore** toolpath and a 3 mm flat tool.
- **Expected:** Step 1 drills the through hole and the hole under the counterbore. The warning `cam.drill.left_out` names the place of the hole from below, and nothing is drilled in the corners of the pocket. Step 2 gives the error `cam.drill.blocked` with the place, step 3 the error `cam.drill.corner` with the place. Step 4 drills the hole with no message and no gouge. **Bore** does the same, with the codes `cam.bore.left_out`, `cam.bore.blocked` and `cam.bore.corner`.
- [ ] Pass

### UAT-TP-96 Rapids stay over the material when the heights are typed too low

- **Preconditions:** A project with a block, 60 × 40 × 20 mm, that has two pockets 10 mm deep, and one Setup. The stock is as high as the block.
- **Steps:**
  1. Add a **2D pocket** toolpath with both floors picked. Set the heights, all from `stock_top`: top -8, feed -7, retract -6. Set **Retract** to `full`. Calculate and simulate.
  2. Set the clearance height to `stock_top` with the offset -5. Calculate.
  3. Put a **Face** toolpath that takes 8 mm off before it. Calculate both.
  4. Do step 1 with **Drill** and two holes in the block.
- **Expected:** Step 1 gives the warning `cam.linking.retract.raised` with both heights, and the rapid from one pocket to the other goes over the block: the simulation reports no rapid in the material. Step 2 adds the warning `cam.linking.clearance.raised`, and the toolpath starts and ends above the block. In step 3 both warnings are gone, and the rapids are at the heights you typed. Step 4 gives the warning of step 1.
- [ ] Pass

### UAT-TP-97 A 2-D toolpath that cuts into the model gives a warning

- **Preconditions:** A model of a plate, 60 × 40 × 5 mm, with two bosses on it, one 12 mm and one 20 mm high, 4 mm apart. A second model of a block with a T-slot. A project for each.
- **Steps:**
  1. Add a **2D contour** toolpath with the 6 mm flat tool and pick the walls of the low boss. Calculate and simulate.
  2. Take the 3 mm flat tool instead. Calculate.
  3. Add a **2D chamfer** toolpath with a 12 mm V tool of 90° and pick the upper edges of the low boss. Set the width to 1 mm. Calculate.
  4. In the second project add a **2D pocket** toolpath with the 6 mm flat tool, and pick the floor of the slot. Calculate.
- **Expected:** Step 1 gives the warning `cam.model.cut_into` with a depth of 2 mm and a place between the bosses, and the simulation reports a gouge there. Step 2 gives no such warning. Step 3 gives it for the side of the tool against the high boss, and step 4 for the lips over the floor.
- [ ] Pass

### UAT-TP-98 A steep profile ramp down small steps

- **Preconditions:** A project with a block that has a pocket, and one Setup.
- **Steps:** Add a **2D contour** toolpath inside the walls of the pocket, with a step-down of 0.5 mm and a **profile** ramp of 80°. Calculate and simulate. Set the angle to 3° and calculate again.
- **Expected:** Both calculate. Each level starts with a ramp along the wall that is not steeper than the angle, and the simulation reports no gouge.
- [ ] Pass

### UAT-TP-99 Curves of a drawing that cross

- **Preconditions:** A drawing with two squares that cross each other, and one with two squares beside each other. A project for each with a block as stock.
- **Steps:** In the first project add a **2D pocket** toolpath, pick both squares and set a depth. Calculate. Do the same with **2D optimised load** and with **Engrave** and a V tool. Then do all three in the second project.
- **Expected:** In the first project each gives the error `cam.geometry.chains_cross` with a place where the squares cross, and no path. In the second project all three calculate.
- [ ] Pass

### UAT-TP-105 A face that cannot be read stops the toolpaths

- **Preconditions:** A copy of the `block` reference project (`crates/fluut-cli/tests/projects/block`). In the copy, open `block.step` in a text editor, find the line `#491=PLANE('',#490);` and change it to `#491=OFFSET_SURFACE('',#490,0.,.F.);`. FluutCAM does not read this kind of surface, so one flat face of the block is lost.
- **Steps:**
  1. Open the project and look at the messages. Calculate all toolpaths.
  2. Add a **Parallel** toolpath with the 6 mm flat tool. Calculate it.
  3. Save the project, close it and open it again. Calculate all toolpaths.
  4. Turn all toolpaths off and simulate the Setup.
  5. Make a new project and import the changed `block.step`. Add a Setup and a **Parallel** toolpath, and calculate it.
  6. Open the project as it was before you changed it, and calculate and simulate it.
- **Expected:** Steps 1, 3 and 5 give the warning `model.geometry.faces_skipped`, which names the body `b-494`. Every toolpath of steps 1 to 3 and 5 stops with the error `cam.geometry.body_incomplete`, which names the body, the face `f-494.lost-492` and a place at a corner of the face. Step 4 gives the error `sim.part.body_incomplete` with the same names, and a click on it goes to the place. In step 6 there is none of these messages.
- [ ] Pass

### UAT-TP-106 The leads of Trace keep off the curve beside the tool

- **Preconditions:** A drawing with one rectangle, 10 × 30 mm. A project with it, a block as stock that is larger than the rectangle on all sides, and one Setup.
- **Steps:**
  1. Add a **Trace** toolpath with the 6 mm flat tool and pick the rectangle. Set the depth to 6 mm, **Side offset** to -3 mm, and both leads to **linear** with a length of 6 mm. Calculate it and look at it from above.
  2. Set both leads to **arc** with a radius of 6 mm. Calculate.
  3. Set **Side offset** to 3 mm. Calculate.
  4. Set both leads to **none** and **Side offset** to -3 mm. Calculate.
- **Expected:** In steps 1 and 2 the leads stay inside the rectangle, at least 3 mm from every side, and the toolpath has the warning `cam.linking.lead.changed` or `cam.linking.lead.dropped`. In step 3 the leads are outside the rectangle, as you set them, with no warning. In step 4 there is no lead and no warning.
- [ ] Pass

### UAT-TP-107 Compensation in the control only where the tool fits

- **Preconditions:** A drawing with three outlines: two rooms of 30 × 30 mm with a neck between them that is 20 mm long and 5 mm wide; the same with a neck 8 mm wide; and a rectangle of 40 × 30 mm whose corners have a radius of 2 mm. A project with it, a block as stock, and one Setup. The post is `fluut/linuxcnc`.
- **Steps:**
  1. Add a **2D contour** toolpath with the 6 mm flat tool and pick the first outline. Set the side **inside**, the compensation `control`, both leads to **arc** with a radius and a length of 3.01 mm, and the start point in the middle of a long side of a room. Calculate.
  2. Pick the outline with the wide neck instead. Calculate.
  3. Pick the rectangle instead, with the start point in the middle of a side. Calculate.
  4. Set the side to **outside**. Calculate.
  5. Set the compensation to `computer`, the side to **inside**, and pick the first outline again. Calculate.
  6. In a copy of the `block` project, set the compensation of "Cut out" to `control`, its tabs to **off**, its ramp to **plunge** and its leads to **arc** with a radius and a length of 4 mm. Calculate all toolpaths and simulate the Setup.
- **Expected:** Step 1 gives the error `cam.contour_2d.compensation.fit` and no path; the message gives a place in the neck. Step 3 gives the same error with places at the corners. Steps 2 and 4 give a path, with the warning `cam.contour_2d.compensation.radius`, which names the radius 3 mm and tells you to keep clamps 1.26 mm farther away. Step 5 gives a path that stays out of the neck, without either message. In step 6 the simulation reports no gouge on "Cut out".

### UAT-TP-100 Rotary finishing keeps thin fins and sharp edges

- **Preconditions:** A model of a bar along X, 40 mm long: a square of 21 × 21 mm for the first half, and a fin 0.4 mm thick and 40 mm across, in the middle, for the second half. A rotary Setup about its axis, with a machine that has a rotary axis, and a ball tool of 1 mm.
- **Steps:**
  1. Add a **Rotary around A** toolpath with a stepover of 0.5 mm. Calculate, and look at the path at the ends of the fin and at the edges of the square.
  2. Do the same with **Rotary spiral** and with **Rotary along X** (5° between the lines).
  3. Simulate each.
- **Expected:** The path goes over both long edges of the fin on every turn, at a radius of 20 mm or more, and over the four edges of the square. The simulation reports no gouge of the fin or of the edges. The calculation takes a few seconds.
- [ ] Pass

### UAT-TP-110 A small tool after a contour with compensation in the control

- **Preconditions:** A drawing with a rectangle of 40 × 30 mm. A project with it, a block as stock that is 30 mm larger on all sides, and one Setup with the post `fluut/linuxcnc`. A 1 mm flat tool with a flute length of 8 mm, a shank of 3 mm and an overall length of 40 mm.
- **Steps:**
  1. Add a **2D contour** toolpath round the outside of the rectangle with the 6 mm flat tool, 6 mm deep, with the compensation `control` and both leads **arc** with a radius and a length of 3.01 mm.
  2. Add a **Trace** toolpath after it with the 1 mm tool and pick the same rectangle. Set **Side offset** to -1.2 mm, the top height to `stock_top` with the offset -5 and the bottom height to `stock_top` with the offset -6. Calculate both and look at the rapid moves from the side.
  3. Set the **Side offset** to 3 mm. Calculate.
- **Expected:** In step 2 the rapid move down to the start of the Trace stops above the stock top, since the rectangle still stands there. In step 3 it goes below the stock top, into the slot that the contour cut.
- [ ] Pass

### UAT-TP-111 A drawing with an island that cannot be read

- **Preconditions:** An SVG file made in a text editor: `<svg xmlns="http://www.w3.org/2000/svg" width="60mm" height="40mm" viewBox="0 0 60 40"><rect width="60" height="40"/><circle cx="30" cy="20" r="wide"/></svg>`.
- **Steps:**
  1. Import the file into a new project. Look at the messages.
  2. Add a Setup and a **2D pocket** toolpath, and pick the whole drawing. Calculate.
  3. Pick the four lines of the rectangle one by one instead. Calculate.
  4. Correct the file (`r="8"`), import it into another new project and do step 2 again.
- **Expected:** Step 1 gives the warning `model.geometry.curves_skipped`, which names the circle and its line in the file. Step 2 gives the error `cam.geometry.curves_incomplete` and no toolpath. Step 3 gives a pocket. Step 4 gives a pocket that leaves the island.
- [ ] Pass

### UAT-TP-112 A STEP assembly

- **Preconditions:** A STEP file of an assembly, exported from your design program, with a block and two of the same pin that stand on it at different places, one of them turned.
- **Steps:**
  1. Import the file into a new project. Compare the window with the design.
  2. Add a Setup with a block stock and a **Parallel** toolpath with a ball tool. Calculate and simulate.
- **Expected:** In step 1 there are three bodies, each where the design has it, and the second pin has `(2)` after its name. In step 2 the tool goes over the block and both pins, and the simulation reports no gouge.
- [ ] Pass

### UAT-TP-113 A STEP file without a unit

- **Preconditions:** A copy of a STEP file, changed in a text editor: in the line with `GLOBAL_UNIT_ASSIGNED_CONTEXT((`, take out the number of the length unit (the line of that number has `LENGTH_UNIT`).
- **Steps:**
  1. Import the copy into a new project. Look at the messages.
  2. Add a Setup and click it in the Browser.
  3. Import the file that was not changed into another new project and add a Setup.
- **Expected:** Step 1 gives the warning `model.geometry.unit_assumed`, which names millimetres. In step 2 the inspector of the Setup shows a warning that millimetres are taken. Step 3 gives neither.
- [ ] Pass

### UAT-TP-114 A clamp beside a contour with compensation in the control

- **Preconditions:** A drawing with a rectangle of 40 × 30 mm. A project with it, a block as stock that is 30 mm larger on all sides, and one Setup with the post `fluut/linuxcnc` and the zero at the front left corner of the stock top.
- **Steps:**
  1. Add a **2D contour** toolpath round the outside of the rectangle with the 6 mm flat tool, 6 mm deep, with the compensation `control`, both leads **arc** with a radius and a length of 3.01 mm, and the start point in the middle of the front side. Calculate.
  2. Add a clamp to the Setup, from X 15.5, Y 40, Z -10 to X 25.5, Y 50, Z 2. It is 4.5 mm from the left side of the rectangle. Calculate and simulate.
  3. Move the clamp 2 mm away from the rectangle: from X 13.5 to X 23.5. Calculate and simulate.
  4. Do steps 2 and 3 again with the compensation `computer`.
- **Expected:** Step 2 gives the warning `cam.fixture.cut` on the toolpath and the error `sim.fixture` in the simulation. Step 3 gives neither. Step 4 gives the same as steps 2 and 3.
- [ ] Pass

### UAT-TP-115 The simulation of a contour with compensation in the control

- **Preconditions:** The project of UAT-TP-114, without the clamp.
- **Steps:**
  1. Simulate the Setup. Look at the slot round the rectangle, and measure it if you like.
  2. Step through the simulation by move and by pass.
  3. Set the compensation to `computer`. Calculate and simulate.
- **Expected:** In step 1 the tool runs beside the rectangle, the rectangle keeps its size of 40 × 30 mm, and there is no message `sim.control`. In step 2 each step takes the tool one move or one pass on, also round the corners. In step 3 the stock is the same, but for the ends of the leads.
- [ ] Pass

### UAT-TP-130 A tool with no holder or no flute length

- **Preconditions:** A copy of `block` in a work folder. In `tools/shop.toml`, take the lines `flute_length`, `overall_length` and `holder` out of the 6 mm flat tool, as far as they are there.
- **Steps:**
  1. Open the project and click **Calculate all**. Look at the messages of the three toolpaths.
  2. Simulate the Setup and look at the **Findings**.
  3. Open the Tools window. Give the tool a flute length of 25, an overall length of 35, and a holder 28 wide and 40 long. Save, calculate and simulate.
- **Expected:** Step 1: the first toolpath has the warnings `cam.tool.holder_missing` and `cam.tool.flute_length_missing`. Both name the tool, what is not checked and what to enter. The other two toolpaths have neither. Step 2: the list has the same two warnings, once each. Step 3: no message says that a size is missing.
- [ ] Pass

### UAT-TP-131 Shallow work with a tool that has no holder

- **Preconditions:** A new project with a block as stock that is at least 10 mm high, and one Setup.
- **Steps:**
  1. Add a **2D contour** toolpath 5 mm deep with the starter tool `flat-6`. Calculate and simulate.
  2. Add a clamp beside the contour whose top is 40 mm above the stock. Calculate and simulate.
  3. Take the clamp out again. Set the depth of the contour to 30 mm, more than the flutes are long, in a block that is 40 mm high. Calculate.
- **Expected:** Step 1: no message about a holder, because the flutes, which surely stick out, reach above the stock. Steps 2 and 3: the warning `cam.tool.holder_missing`, which asks for the diameter and the length of the holder, and to check that the overall length, 60 mm, is how far the tool sticks out of it.
- [ ] Pass

### UAT-TP-132 The point of a drill below the stock

- **Preconditions:** A copy of `holes` in a work folder. The stock has no margin, so the holes that go through end at its bottom.
- **Steps:**
  1. Calculate all and look at the messages of **Drill 5 mm**, whose **Depth to** is `full_diameter`.
  2. Set **Depth to** to `tip` and calculate.
  3. Set it back to `full_diameter`, raise the **Bottom** height by 2 mm and calculate.
- **Expected:** Step 1: the warning `param.heights.below_stock` says that the point of the drill goes 1.502 mm below the bottom of the stock. Steps 2 and 3: no such warning.
- [ ] Pass

### UAT-TP-133 Material that 3D roughing leaves

- **Preconditions:** A copy of `block` in a work folder.
- **Steps:**
  1. Add a **3D optimised load** toolpath on the whole part with a flat tool of 20 mm, which does not fit between the island and the walls of the pocket. Calculate.
  2. Choose the 6 mm flat tool and calculate.
  3. Do both steps with **3D pocket**.
- **Expected:** With the 20 mm tool there is one warning, `cam.optimised_load_3d.region.unreachable` or `cam.pocket_3d.region.unreachable`, with a place in the pocket. With the 6 mm tool there is none.
- [ ] Pass

### UAT-TP-134 A tool with no shank diameter

- **Preconditions:** A copy of `block` in a work folder. In the Tools window, give the 6 mm flat tool a flute length of 10, an overall length of 35 and a holder 28 wide and 40 long, and leave the shank diameter empty.
- **Steps:**
  1. Calculate all and simulate.
  2. Set the shank diameter to 6, calculate and simulate.
  3. Set the shank diameter to 8, calculate and simulate.
  4. Set the flute length to 25 and leave the shank diameter empty again. Calculate and simulate.
- **Expected:** Step 1: "Cut out", which goes 20 mm deep, has the warning `cam.tool.shank_diameter_missing`, and the **Findings** list has it once. Step 2: no such warning. Step 3: no such warning, but `cam.collision.trimmed` names the shank. Step 4: no such warning, because the flutes are longer than the cut is deep.
- [ ] Pass

### UAT-TP-135 A drill too short for its holder

- **Preconditions:** A copy of `holes` in a work folder. In the Tools window, give the 5 mm drill a holder 30 wide and 40 long and an overall length of 10.
- **Steps:**
  1. Calculate "Drill 5 mm", simulate and post.
  2. Set the overall length to 40, calculate, simulate and post.
- **Expected:** Step 1: the warning `cam.collision.trimmed` names the holder, the number of holes that were left out and the stick-out that they need. The program has no drilling cycle for those holes, and none that is less deep. The simulation has no contact of the holder. Step 2: no such warning, and every hole is drilled to its full depth.
- [ ] Pass

### UAT-TP-136 A square that turns under a wide holder

- **Preconditions:** A copy of the `shaft` project. In its `tools/shop.toml`, under `ball-6`, replace the line `flute_length  = 25` with `overall_length = 5.5` and `holder = { diameter = 56, length = 40 }` on a line of its own, and save. In `shaft.fluut`, in the toolpath "Small diameter", change the type to `rotary_around_a` and the line `advance = 1` to `stepover_x = 4`, and save. Then open `shaft.fluut`.
- **Steps:**
  1. Click **Calculate all**, look at "Small diameter" in the viewport, and simulate.
  2. In `tools/shop.toml` change `overall_length` to 45, save, open the project again and click **Calculate all**.
- **Expected:** Step 1: "Small diameter" has the warning `cam.collision.trimmed`, which names the holder and more than 50 places. Each ring round the small end is cut only where a flat of the square is up, and has a gap where a corner of the square passes under the holder. The simulation finds no contact of the holder on this toolpath. Step 2: no such warning, and every ring is whole.
- [ ] Pass

### UAT-TP-150 An outline that is in the drawing twice

- **Preconditions:** A drawing `twice.dxf` with a rectangle of 100 by 60 mm and a circle of 20 mm diameter in its middle, all on one layer. Copy the rectangle and paste it in the same place, so that it is there twice. A second drawing `once.dxf` without the copy. A new project for each, with a stock 10 mm thick and a 6 mm flat tool.
- **Steps:**
  1. In the project with `once.dxf`, pick the whole layer for a **2D pocket** 3 mm deep, and calculate.
  2. Do the same with `twice.dxf`, and simulate.
  3. In the same project add a **2D optimised load** with the same pick and depth, and calculate.
  4. Add a **Trace** with the same pick, and calculate.
- **Expected:** Step 1: a pocket round the circle, with no message about curves. Step 2: the same pocket; the circle stands at its full height in the simulation. The warning `cam.geometry.chains_double` says that 1 copy is left out, and gives a corner of the rectangle. Step 3: the circle stands, with the same warning. Step 4: the rectangle is cut once at each level, with the same warning.
- [ ] Pass

### UAT-TP-151 Two outlines that are almost the same

- **Preconditions:** As UAT-TP-150, but in `twice.dxf` the second rectangle is 99.9 by 59.9 mm about the same middle.
- **Steps:**
  1. Pick the whole layer for a **2D pocket** 3 mm deep, and calculate.
  2. In the drawing move the smaller rectangle by 0.1 mm to the right, import the drawing again, and calculate.
- **Expected:** Step 1: the error `cam.geometry.chains_near`, with a corner of the rectangle and what to do, and no toolpath. Step 2: the error `cam.geometry.chains_cross` and no toolpath.
- [ ] Pass

### UAT-TP-152 Single curves of a drawing that was not read whole

- **Preconditions:** A DXF drawing with a rectangle of 60 by 40 mm on the layer `Part`. In a text editor, add a circle whose radius is the word `five` on a layer `Island`. A new project with this drawing and a 3 mm flat tool.
- **Steps:**
  1. Add a **2D pocket** and pick the four lines of the rectangle one by one. Calculate, and click **Post**.
  2. Mend the radius in the drawing, import it again and calculate.
- **Expected:** Step 1: the warning `cam.geometry.drawing_incomplete` names the layer `Island`, on the toolpath and in the window before the program is saved. The toolpath is made. Step 2: no such warning.
- [ ] Pass

### UAT-TP-153 An island that touches the outline

- **Preconditions:** A DXF drawing with a rectangle of 60 by 40 mm and in it one of 10 by 15 mm that stands on the lower side of the first. A new project with this drawing and a 3 mm flat tool.
- **Steps:**
  1. Add a **2D pocket** with the whole layer and calculate.
  2. In the drawing, move the small rectangle up by 5 mm. Import it again and calculate.
- **Expected:** Step 1: the error `cam.geometry.chains_touch`, with a place on the lower side and what to do, and no toolpath. Step 2: a toolpath that goes round the island.

### UAT-TP-154 Rotary rough cuts one side after the other

- **Preconditions:** A copy of the `shaft` project, open and calculated. It has a round length, a square length and a small diameter.
- **Steps:**
  1. Select "Rotary rough" and look at its toolpath over the square length, from both sides.
  2. Simulate, and play the part of "Rotary rough" over the square length slowly.
  3. Set **Direction** to **climb**, calculate and play it again. Then do the same with **conventional**.
- **Expected:** Step 2: the tool cuts one side of the square from end to end, going back and forth, and then turns to the next side. It does not turn to the other side of the part and back between two cuts of one side. Step 3: every cut turns the part the same way, and beside a cut the material that is left is at the higher X. The simulation has no gouge and no rapid through stock in any of the three.
- [ ] Pass

### UAT-TP-155 Rotary toolpaths lift only as high as they need

- **Preconditions:** A copy of the `shaft` project in a work folder.
- **Steps:**
  1. Run `fluut calc shaft.fluut`.
  2. Open the project, calculate, select "Rotary rough" and look at its rapid moves over the round length, over the square length and over the small diameter. Simulate the Setup "Turn".
  3. In "Rotary rough" and "Square finish" set **Linking**, **Retract** to **full**, and calculate and simulate again.
  4. Set **Retract** to **stay_down** in both, and calculate and simulate again.
- **Expected:** Step 1: "Rotary rough" has 575.5 mm of rapids and "Square finish" 113.7 mm. (When the tool went to the retract radius after each cut they were 2934.8 mm and 317.4 mm.) Step 2: between two cuts beside each other on a round length the tool lifts 1 mm over what is left, not to the retract radius. When it turns to another side of the square it goes over the corner that comes by. Each plunge starts 1 mm above the material that is left. Step 3: between the cuts the tool goes to the clearance radius; the plunges are as short as in step 2. In every step the simulation has no gouge and no rapid through stock.
- [ ] Pass

### UAT-TP-156 Low moves beside a chuck and under a holder

- **Preconditions:** A copy of the `shaft` project. In its `tools/shop.toml`, under both tools, add `overall_length = 9` and `holder = { diameter = 30, length = 40 }`. In `shaft.fluut`, under the `clearance` line of the Setup `s1`, add `fixtures = [{ kind = "chuck", diameter = 60, length = 20 }]`, and change the clearance radius to 40.
- **Steps:**
  1. In "Rotary rough" set **X start** to `model_left` + 16. Turn off "Large diameter". Calculate and simulate.
  2. Look at the moves between the cuts nearest to the chuck and at those at the other end.
- **Expected:** The toolpaths have no warning `cam.collision.trimmed`. The moves between the cuts far from the chuck are low, as in UAT-TP-155. Where the holder would pass over the chuck the tool goes above the chuck. The simulation has no finding of the chuck, the holder or a rapid.
- [ ] Pass

### UAT-TP-157 A rough that turns one way on a post with a limit

- **Preconditions:** A copy of the `shaft` project in a work folder, with every toolpath but "Rotary rough" turned off.
- **Steps:**
  1. Run `fluut post shaft.fluut --post fluut/pathpilot-4x -o out.nc`.
  2. In "Rotary rough" set `direction = "climb"` and run it again.
  3. In the machine file, add `unwind = true` under `continuous = true`, and run it again.
- **Expected:** Step 1: exit status 0, and no A is beyond 360 degrees either way. Step 2: exit status 1, with `A turns beyond 360 degrees, the most the controller is known to read (dialect.max_angle)`: A winds up with every cut. Step 3: exit status 0; A goes back between cuts.
- [ ] Pass

### UAT-TP-140 Optimised load in a closed pocket

- **Preconditions:** A copy of `block` in a work folder. Its pocket is closed on all sides and has an island.
- **Steps:**
  1. Add a **3D optimised load** toolpath on the whole part with the 6 mm flat tool, an **Optimal load** of 1.5 mm and a **Step-down** of 4 mm. Calculate and simulate it on its own.
  2. Set the ramp to **plunge**, calculate and simulate.
  3. Add a **2D optimised load** toolpath on the floor of the pocket with the same settings, and set **Rest from** to the previous toolpaths. Turn off the 3D toolpath, calculate and simulate.
- **Expected:** Each time the whole pocket is cleared, also its middle, and there is no `incomplete` warning. In step 1 the tool goes down in a helix inside the pocket, in step 2 it plunges there once on each level into the material. On the way round it always takes a narrow strip: it never cuts a slot along the wall with material on both sides.
- [ ] Pass

### UAT-TP-141 Optimised load in what an earlier tool left

- **Preconditions:** A copy of `block` in a work folder.
- **Steps:**
  1. Add a **3D pocket** toolpath on the whole part with a 20 mm flat tool, and after it a **3D optimised load** toolpath with the 6 mm flat tool, an **Optimal load** of 1.5 mm and **Rest from** set to the previous toolpaths.
  2. Calculate both and simulate them.
- **Expected:** The 6 mm tool cuts only what the 20 mm tool left. Where that is open to what is cleared already, the tool goes down there and moves in from the side. It does not cut a slot along the walls of the pocket.
- [ ] Pass

### UAT-TP-142 Optimised load in a channel hardly wider than the tool

- **Preconditions:** A new project with a drawing of a closed rectangle of 60 x 6.4 mm, or a sketch of it, and a stock 6 mm thick.
- **Steps:**
  1. Add a **2D optimised load** toolpath on the rectangle, 6 mm deep, with the 6 mm flat tool and an **Optimal load** of 1.5 mm. Calculate, and look at the message.
  2. Simulate it.
  3. Choose a tool of 3 mm and calculate.
- **Expected:** Step 1: the warning `cam.optimised_load_2d.incomplete` says that material is left standing, at how many places, and the size and the place of the largest. Step 2: the material is there, and the tool did not cut a slot through it. Step 3: no such warning.
- [ ] Pass

### UAT-TP-158 The sides are chosen by themselves

- **Preconditions:** A new project with a Sheet 200 x 150 x 6 mm (zero on the top, Cut through 0.5 mm) and a drawing with a rectangle of 100 x 60 mm that has two circles of 20 mm inside, and a second rectangle of 40 x 40 mm beside it, at least 10 mm away. The 6 mm flat tool.
- **Steps:**
  1. Add a **2D contour** and pick all four curves. Look at **Side** in the inspector, then calculate.
- **Expected:** **Side** is `auto` and **Bottom** is the underside of the sheet. The path runs outside both rectangles and inside both circles. The warning `cam.contour_2d.part_loose` counts the parts and holes that come free.
- [ ] Pass

### UAT-TP-159 Holes are cut before the outline, in any order of picks

- **Preconditions:** The toolpath of UAT-TP-158.
- **Steps:**
  1. Pick the large rectangle first and the circles last. Calculate and watch the simulation.
  2. Set **Order** to `by_area`, calculate and watch again.
  3. Set **Step down** to 2 mm and watch both orders again.
- **Expected:** Every time both circles are cut to the full depth before the tool starts on the large rectangle.
- [ ] Pass

### UAT-TP-160 Parts too close for the tool

- **Preconditions:** A drawing with two rectangles 4 mm apart; the 6 mm tool.
- **Steps:**
  1. Add a **2D contour** on both and calculate.
  2. Change to the 3 mm tool and calculate.
- **Expected:** Step 1: the error `cam.contour_2d.part_cut` with a size and a place, and nothing is calculated. Step 2: the toolpath is calculated.
- [ ] Pass

### UAT-TP-161 Automatic tabs keep off corners

- **Preconditions:** The toolpath of UAT-TP-158.
- **Steps:**
  1. Set tabs **Mode** to `count`, **Count** 4, **Width** 6, **Height** 2. Calculate and simulate, and look at the Z of the path over a tab.
  2. Set **Count** to 20 and calculate.
  3. Set **Count** back to 4. Set the **Bottom** offset to `-0.5` (into the table) and then to `1` (short of the underside), and calculate each time.
- **Expected:** Step 1: each curve has tabs, none at or over a corner of a rectangle seen from outside; the warning `part_loose` is gone. Step 2: the warning `cam.contour_2d.tabs.dropped` says how many fit, and the tabs do not run into each other. Step 1 and step 3: the path over a tab is 2 mm above the underside of the sheet with the bottom at the underside or in the table, so the tab is 2 mm thick. With the bottom 1 mm short of the underside it is 2 mm above the bottom of the cut.
- [ ] Pass

### UAT-TP-162 Placed tabs stay where they are put

- **Preconditions:** The toolpath of UAT-TP-158.
- **Steps:**
  1. Set tabs **Mode** to `points` and type one point on each long side of the large rectangle. Calculate.
  2. Change the drawing's rectangle to 120 x 60 mm, import it again and calculate.
- **Expected:** Tabs are only on the large rectangle, at the points. After the new import they are at the same places, or on the nearest curve with the warning `cam.contour_2d.tabs.moved`. The circles and the other rectangle come free and `part_loose` says so.
- [ ] Pass

### UAT-TP-163 A skin holds the parts

- **Preconditions:** The toolpath of UAT-TP-158, tabs off.
- **Steps:**
  1. Set **Skin left at the bottom** to 0.4 mm. Calculate, look at the lowest Z and simulate.
  2. Turn on **Last pass cuts the skin**. Calculate and simulate.
  3. Turn tabs on.
- **Expected:** Step 1: no move goes below 5.6 mm under the top of the sheet, and there is no `part_loose`. Step 2: all passes stop there except the last on each curve, which goes to the bottom; `part_loose` is back. Step 3: the error `param.contour_2d.tabs.skin`.
- [ ] Pass

### UAT-TP-164 A last pass with its own allowance

- **Preconditions:** The toolpath of UAT-TP-158 with 4 tabs.
- **Steps:**
  1. Set **Last pass allowance** to 0.5 mm and **Last pass direction** to `conventional`. Calculate and simulate.
  2. Set tabs to off and calculate.
- **Expected:** Step 1: the passes stay 0.5 mm off each curve; then one pass at full depth goes round at the size of the curve, the other way. Step 2: the error `cam.contour_2d.last_pass_loose`.
- [ ] Pass

### UAT-TP-165 A long ramp goes over the tabs

- **Preconditions:** The toolpath of UAT-TP-158 with 4 tabs.
- **Steps:**
  1. Set **Ramp** to `profile` with an angle of 3 degrees. Calculate and simulate.
- **Expected:** The tool goes down along the outline on every level, also on the levels with tabs, and rises over each tab. The tool plunges only as far as the passes before have cut. No warning `cam.linking.ramp_fallback`.
- [ ] Pass

### UAT-TP-166 A start point for each curve

- **Preconditions:** The toolpath of UAT-TP-158.
- **Steps:**
  1. In **Start points** type a point on the left side of the large rectangle and one on the top of one circle, separated by `;`. Calculate.
- **Expected:** The two curves start at those places. The others start near the end of the cut before.
- [ ] Pass

### UAT-TP-167 Leads keep out of the parts

- **Preconditions:** The toolpath of UAT-TP-158.
- **Steps:**
  1. Set the lead-in to an arc of 12 mm radius. Calculate and simulate.
- **Expected:** No lead enters a part. At the circles the leads are shorter or left out, and `cam.linking.lead.changed` or `cam.linking.lead.dropped` says so.
- [ ] Pass

### UAT-TP-168 An island inside a hole

- **Preconditions:** A drawing with a square of 80 mm, a circle of 60 mm in it, a square of 25 mm in the circle and a circle of 14 mm in that square.
- **Steps:**
  1. Add a **2D contour** on all four with 4 tabs. Calculate and simulate.
- **Expected:** Cut in this order: the small circle (inside), the small square (outside), the large circle (inside), the large square (outside).
- [ ] Pass

### UAT-TP-169 An open curve with side auto

- **Preconditions:** A drawing with a rectangle and one single line.
- **Steps:**
  1. Add a **2D contour** on both and calculate.
  2. Remove the line from the picks, or set **Side** to `on` for a toolpath of its own.
- **Expected:** Step 1: the error `param.contour_2d.side.closure` says that `auto` needs closed curves. Step 2: it calculates.
- [ ] Pass

### UAT-TP-170 A pocket with two tools

- **Preconditions:** A copy of `block` in a work folder, FluutCAM closed. In `block.fluut`, in the toolpath "Pocket" (`t1`): take out the line `tool`, and in its `passes` the lines `stepover` and `step_down`. Write there `tools = [{ tool = "fluut/starter#flat-12" }, { tool = "shop#flat-6" }]`.
- **Steps:**
  1. Run `fluut calc block.fluut`.
  2. Change the second entry to `{ tool = "shop#flat-6", step_down = 2.0 }` and run it again.
- **Expected:** Step 1: "Pocket" has two lines, `t1~1` with the 12 mm tool and `t1~2` with the 6 mm tool, each with lengths and a time. One warning `cam.pocket_2d.left` names the 6 mm tool: about 7.7 mm² in 4 places, the corners of the pocket. Each line can have the warning `cam.linking.ramp_fallback`, but none has `cam.pocket_2d.region.unreachable`. Step 2: the line of `t1~1` is the same as before, and `t1~2` is longer.
- [ ] Pass

### UAT-TP-171 The wall allowance and the pass along the wall

- **Preconditions:** The project of UAT-TP-170, step 1.
- **Steps:**
  1. Write `wall_allowance = 0.5` below `tools`. Post it (`fluut post block.fluut --post fluut/linuxcnc -o p.ngc`), and look at the program in a viewer or in the simulation of a copy.
  2. Add `wall_pass = "first"` and post.
  3. Change it to `wall_pass = "none"` and run `fluut calc`.
  4. Take `wall_allowance` out and run `fluut calc`.
- **Expected:** Step 1: the 12 mm tool stays 0.5 mm further off the walls and the island than in UAT-TP-170. The 6 mm tool goes once along the whole wall on each level, last. Step 2: that pass is first on each level. Step 3: the warning `cam.pocket_2d.wall_left` says that 0.7 mm stays on the wall (the allowance and the 0.2 mm of `stock_to_leave`), and `cam.pocket_2d.left` does not count it: about 7.7 mm² in 4 places, as in UAT-TP-170. Step 4: both lines say `failed`, with the error `param.pocket_2d.wall_pass.offset`. Exit status 1.
- [ ] Pass

### UAT-TP-172 Mistakes in a list of tools

- **Preconditions:** The project of UAT-TP-170, step 1.
- **Steps:** Make each change alone, and run `fluut calc block.fluut`.
  1. Put the 6 mm tool first.
  2. Write `tools = []`.
  3. Write the line `tool = "shop#flat-6"` back above `[setup.toolpath.tool_params]`, with the list still there.
  4. Write `stepover = 2.0` below `tools`.
  5. Write `size = 3` in the first entry.
  6. Change the id `t1` to `t1~1`.
- **Expected:** Step 1: it calculates, with the warning `param.tools.order`. Steps 2 to 4: the errors `param.tools.empty`, `param.tools.single` and `param.tools.value`; "Pocket" is one line that says `failed`. Steps 5 and 6: the project does not open, and the message names the key or the id.
- [ ] Pass

### UAT-TP-173 A start depth below material

- **Preconditions:** A copy of `block`.
- **Steps:**
  1. Give "Pocket" the **Top** height `stock_top` with the offset -3. Calculate all.
  2. Add a **2D pocket** on the same floor before it, with the **Bottom** `stock_top` and the offset -3. Calculate all.
- **Expected:** Step 1: "Pocket" has the warning `cam.pocket_2d.start_not_cleared` with Z -3. "Pocket floor raster" does not have it: the 0.2 mm that "Pocket" leaves on the wall is a layer to finish. Step 2: no such warning.
- [ ] Pass

### UAT-TP-174 The shortest order of pockets

- **Preconditions:** A drawing with five equal squares in a row, drawn in the order 1, 5, 2, 4, 3.
- **Steps:**
  1. Add a **2D pocket** on the drawing, calculate, and look at the order of the squares.
  2. Set **Order of pockets** to `shortest`. Calculate.
  3. Set **Order** (linking) to `by_area`. Calculate.
- **Expected:** Step 1: the order of the drawing. Step 2: from one end of the row to the other, and back again on the next level. Step 3: each square is finished before the next one in the row.
- [ ] Pass

### UAT-TP-175 A list of tools from a script

- **Preconditions:** A copy of `block`.
- **Steps:**
  1. Write the lines of [Scripting, Toolpath](Scripting#toolpath) that set `t.tool` and `t.passes.tools` in a script, with `let t = fluut.project.setups[0].toolpaths[0]; t.passes = #{};` before them and the tools `fluut/starter#flat-12` and `shop#flat-6`. Add `print(t.calculate());` at the end, and run it on the project.
- **Expected:** The report has `parts` with two entries, `t1~1` and `t1~2`, and their cutting lengths add up to that of the report.
- [ ] Pass

### UAT-TP-176 Give a pocket a second tool in the window

- **Preconditions:** A copy of `block`, open.
- **Steps:**
  1. Select "Pocket" and look at its **Tool** tab. Then click **Add tool** under the list of tools there.
  2. Look at the list. In the list of tool 1 choose "Starter tools: Flat 12 mm, 12 mm flat end mill". In tool 2 choose the 6 mm tool of the project.
  3. Click **Reset to default** below the **Stepover** and the **Step down** of tool 1. Click **Calculate selected**.
  4. Click **Undo** until the toolpath has one tool again.
- **Expected:** Step 1: with one tool there is no list. The **Tool** tab opens with two tools; the first is the 6 mm tool with the stepover 2.4 and the step down 4 that were typed before. Step 2: each choice is there at once, and the toolpath is not calculated. Step 3: the boxes show the values of the cutting data of the 12 mm tool, and the grey lines below them say so. "Pocket" has a row for each tool below it in the Browser and a clip for each on the timeline, with a time each, and the toolpath has the sum. Step 4: one undo for each thing you did; at the end the toolpath has the 6 mm tool, 2.4 and 4 as at the start, and no rows below it.
- [ ] Pass

### UAT-TP-177 Where Add tool and Use one tool are

- **Preconditions:** A copy of `block`, open.
- **Steps:**
  1. Select "Pocket". Look for **Add tool** and **Use one tool** in the ribbon (Toolpaths stage, **Selected**), on the right-click menu of the toolpath in the Browser, in the viewport and on the timeline, in the inspector (under the tool on the **Tool** tab, and in the menu **⋯**), and in the command palette (Ctrl+K).
  2. Use **Add tool** from the menu, then look for the two commands again.
  3. Use **Use one tool** from the ribbon.
  4. Select "Cut out" and hover over the two commands in the ribbon.
- **Expected:** Step 1: **Add tool** is in all these places. **Use one tool** is greyed out, and its tooltip says that the toolpath has one tool. Step 2: both work. Step 3: the toolpath has the first tool of the list, with its values. Step 4: both are greyed out, and the tooltip says that this type works with one tool.
- [ ] Pass

### UAT-TP-178 Change the list

- **Preconditions:** The project of UAT-TP-176 after step 3.
- **Steps:**
  1. Type 5 for the **Stepover** of tool 1, then click **Reset to default**.
  2. Click **Add tool**. Move the last tool up twice.
  3. Read the messages.
  4. Take tool 1 out, then one more.
  5. Undo the last step. Give the toolpath one tool with **Use one tool**, type a **Plunge** feed, and click **Add tool**.
- **Expected:** Step 1: only the row of that tool and those after it are out of date. Step 2: the tool goes up one place at each click. Step 3: before you calculate, a warning under the tool that is larger than the one before it says to put the larger tools first. Step 4: with one tool left the list is gone and the toolpath has that tool with its values. Step 5: a note says that the typed plunge feed is not used now.
- [ ] Pass

### UAT-TP-179 The rows of the tools

- **Preconditions:** The project of UAT-TP-176 after step 3, calculated.
- **Steps:**
  1. Click the row of the 6 mm tool, then its clip, then the row "Pocket".
  2. Click a line of the path in the viewport.
  3. Right-click the row of the 6 mm tool and choose **Duplicate**. Undo.
  4. The same with **Disable**, then **Enable**.
  5. Try to rename or to drag the row of a tool.
- **Expected:** Step 1: the viewport shows the path of the 6 mm tool alone, both times, and the inspector stays that of "Pocket". On "Pocket" both paths show. Step 2: the row of the tool that made the line is chosen. Step 3: the whole toolpath is copied, with both tools. Step 4: the whole toolpath is off, and on again and calculated. Step 5: nothing happens to the row; the toolpath can be renamed and moved.
- [ ] Pass

### UAT-TP-180 One tool that fails or is out of date

- **Preconditions:** The project of UAT-TP-176 after step 3, calculated.
- **Steps:**
  1. Type a **Stepover** of 9 for tool 2 (more than the tool is wide). Calculate all.
  2. Try to post.
  3. Click **Reset to default** below it. Look at the Browser before you calculate again.
- **Expected:** Step 1: the row of tool 2 and the row "Pocket" have the red triangle, tool 1 stays calculated, and the message is under tool 2. Step 2: nothing is posted, and the message names the toolpath and the tool. Step 3: "Pocket" is not shown as calculated while tool 2 is not.
- [ ] Pass

### UAT-TP-181 The marks of what is left

- **Preconditions:** The project of UAT-TP-176 after step 3, calculated.
- **Steps:**
  1. Select "Pocket". Look at the corners of the pocket in the viewport.
  2. Click the warning about what is left in the **Messages** tab, five times. Then click it in the inspector.
  3. Select "Cut out".
  4. Do the same with a **2D pocket** with two tools on a [Sheet](Setups-Stock-and-Zero#a-sheet), in the 2D view.
- **Expected:** Step 1: a ring marks each of the four corners. Step 2: each click brings the next corner to the middle of the view, with a larger red ring; the fifth is the first again. Step 3: no rings. Step 4: the rings are in the 2D view too, in the right corners.
- [ ] Pass

### UAT-TP-182 Several tools on a Sheet, from drawing to program

- **Preconditions:** A Sheet with a drawing of a shape with sharp corners.
- **Steps:**
  1. Click the shape and add a **2D pocket**. Choose a 6 mm tool, and click **Add tool**.
  2. On the **Heights** tab give **Start depth** the offset -1. On the **Passes** tab set **Wall allowance** to 0.2. Calculate.
  3. Set the start depth back to 0. Calculate, simulate and post.
  4. Give one of the tools a name of 60 letters in the tool library. Make the window narrow, and choose **Light theme** and then the dark one.
- **Expected:** Step 1: one click for the shape, one for the type, two for the tool, one for the second tool. Step 2: a warning says that there is material above the start depth. Step 3: the simulation lists the toolpath once for each tool, and the program has one tool change between them. Step 4: the long name is cut with "…" in the Browser, the list and the timeline, nothing lies over something else, and all of it can be read in both themes.
- [ ] Pass

### UAT-TP-183 Raised letters with an end mill for the ground

- **Preconditions:** A copy of `vcarve`, open.
- **Steps:**
  1. Select the Setup and set the margins of the stock to 16 in X and Y. Select "V-carve lettering". On the **Tool** tab choose "Starter tools: V bit 12 mm, 60 degree V bit". On the **Geometry** tab type 12 for **Border distance**. Calculate, and note the time.
  2. Click **Add tool**. Look at the **Tool** tab, the Browser and the timeline. Calculate.
  3. Click the row of the end mill in the Browser, then that of the V bit.
  4. Change the **Stepover** on the **Passes** tab to 0.4, and look below it. Then click **Reset to default**.
  5. Click **Remove tool 1**.
- **Expected:** Step 1: one toolpath, with a time of about 43 minutes: the V tool clears the whole ground with very fine passes. Step 2: the **V tool** stays, and **Tools for the flat areas: 1** below it has the 6 mm end mill. There is a row and a clip for each of the two, the end mill first. Together they take about 4 minutes. A warning about the ramp (`cam.linking.ramp_fallback`) is allowed. Step 3: the end mill goes round the letters on the ground and stays off the sloping walls. The V tool goes along the edges of the letters, along the border and into the corners. Step 4: the line says that the ridges are up to 0.35 mm high, and higher in the corners. Step 5: the toolpath is as in step 1.
- [ ] Pass

### UAT-TP-184 Letters with a flat area, cut by the V tool alone

- **Preconditions:** A new copy of `vcarve`, open.
- **Steps:**
  1. Calculate. Zoom in on the widest letter.
  2. Turn **V tool clears flat areas** off on the **Passes** tab and calculate. Click the warning.
  3. Turn it on again. Turn **Corner sharpening** off and calculate.
- **Expected:** Step 1: the path runs along the middle of the narrow strokes. In the wide ones it goes round the flat area, and there are passes on it. It goes up into each sharp corner. Step 2: the passes on the flat areas are gone, the **Stepover** is not shown, and the warning `cam.engrave.flat_area` goes to one flat area after the other. Step 3: the path does not go up into the corners of the letters with a flat area.
- [ ] Pass

### UAT-TP-185 Depths and tools that are refused

- **Preconditions:** The project of UAT-TP-184 with "Starter tools: Flat 6 mm" as a tool for the flat areas, closed. Make each change alone in the files, and run `fluut calc vcarve.fluut`.
- **Steps:**
  1. Write `max_depth = 7`.
  2. Add `corner_radius = 0.5` to the V tool in `tools/shop.toml`.
  3. The same with `half_angle_deg = 30` and without `tip_diameter`.
  4. Write `line_depth = 0.5` and `line_width = 1` in the passes.
  5. Write `stepover = 5`.
- **Expected:** Each time both lines say `failed`, that of the end mill too. Step 1: `param.engrave.max_depth.cone` says that the cone of the tool is 5.9 mm high. Step 2: `param.engrave.tip_shape` names a flat tip of 0.614 mm (0.2 mm and 0.414 mm for the corner). Step 3: it names 0.577 mm. Step 4: `param.engrave.line.both`. Step 5: `param.engrave.stepover.max` says that the tool cuts 4.2 mm wide at the max depth. The exit status is 1. Warnings about the tool number 1 (`cam.tool.number_shared`) are allowed: both tools have it.
- [ ] Pass

### UAT-TP-186 A V-carving on a Sheet that is too thin

- **Preconditions:** A copy of `sheet`, open. The sheet is 6 mm thick, and the tool may go 0.2 mm below it.
- **Steps:**
  1. Set the **Max depth** of "Sign" to 6.3. Calculate.
  2. Set it to 6.2. Calculate.
  3. Clear it. Calculate.
- **Expected:** Step 1: the error `param.engrave.max_depth.sheet` says that the depth goes 0.3 mm below the sheet, and that 0.2 mm is allowed. Step 2: only the warning that the tool cuts 0.2 mm into the table, as this Sheet allows. Step 3: the error `param.sheet.depth` asks for a depth.
- [ ] Pass

### UAT-TP-187 Lines

- **Preconditions:** A Sheet with a drawing that has an open curve, for example a letter of a single-line font, and a closed one.
- **Steps:**
  1. Pick both curves and add **Engrave**. Set **Max depth** to 2. Calculate.
  2. Type 1.5 for **Line width**. Calculate and simulate.
  3. Set **Curves cut as lines** to `all`. Calculate.
- **Expected:** Step 1: the error `cam.pocket_2d.region.open` names the place where the curve ends, and says that a line needs a depth or a width. Step 2: the closed curve is carved as a shape, and the open one is a groove that is 1.5 mm wide at the surface. Measure it. Step 3: the closed curve is a groove of that width too, and the settings about shapes are not shown.
- [ ] Pass

### UAT-TP-188 A V-carving in the floor of a pocket

- **Preconditions:** A Sheet, 12 mm thick, with a small closed shape inside a rectangle that is at least 10 mm larger on each side.
- **Steps:**
  1. Add **Engrave** on the shape, with **Start depth** at the offset -3 and **Max depth** 2. Calculate.
  2. Add a **2D pocket** on the rectangle, 3 mm deep, and move it above the carving. Calculate all.
  3. Simulate.
- **Expected:** Step 1: the warning `cam.engrave.start_not_cleared`. Step 2: the warning is gone. Step 3: the shape has its drawn size on the floor of the pocket, and the carving ends 5 mm below the top of the sheet.
- [ ] Pass

### UAT-TP-200 Cut out a drawn plate with a hole

- **Preconditions:** A Sheet with a rounded rectangle and a circle inside it, drawn on it.
- **Steps:**
  1. Select both and add a **Contour 2D** toolpath. Calculate, simulate and post.
- **Expected:** The hole is cut inside, the plate outside. The program has `G2` or `G3` for the circle and the corners, not many short lines.
- [ ] Pass

### UAT-TP-201 A changed size is out of date

- **Preconditions:** A calculated toolpath on a drawn shape, and a second toolpath on another shape that was added before it.
- **Steps:**
  1. Change a size of the shape of the later toolpath.
- **Expected:** Only that toolpath is out of date. Calculate it: it follows the new size.
- [ ] Pass

### UAT-TP-202 A picked side stays that side

- **Preconditions:** A toolpath that picks one side of a drawn polygon.
- **Steps:**
  1. Change the diameter and calculate.
  2. Change the number of sides.
- **Expected:** Step 1: the same side is cut at its new place. Step 2: the toolpath has an error and cuts no other side.
- [ ] Pass

### UAT-TP-210 A project with an inlay in the window

- **Preconditions:** The folder `inlay` of the reference projects, copied to a work folder.
- **Steps:**
  1. Open `inlay.fluut` and go through all stages. Calculate all.
  2. Click a toolpath of the plug in the view, then one of the pocket.
  3. Change the name of the Setup "Lid", undo it, and save. Compare the file with the copy in the repository.
- **Expected:** Step 1: "Lid" and "Contrast" each show the toolpaths of an end mill and of a V tool. The Browser has the row "Star: Pocket" on "Lid", and "Star: Plug" after "Change the sheet" on "Contrast". Step 2: the row of that half is selected and the row of the other half is marked. Step 3: the two files are the same.
- [ ] Pass

### UAT-TP-211 Both halves go out of date together

- **Preconditions:** UAT-TP-210, step 1, done.
- **Steps:**
  1. Change the diameter of the star to 62.
  2. Calculate all.
- **Expected:** Step 1: the toolpaths of both halves are out of date. Step 2: both are calculated again, with the new size.
- [ ] Pass

### UAT-TP-212 An error stops both halves

- **Preconditions:** The project of UAT-TP-210, closed.
- **Steps:**
  1. In the file, set `pocket_depth = 8.8`. Open the project and look at the Messages tab. Calculate all. Post.
  2. Do the same with `pocket_depth = 5` and `tool = "fluut/starter#flat-6"`.
- **Expected:** No half is calculated and no program is written. Step 1: `inlay.sheet.thin`: the plug needs 9.3 mm and its sheet is 9 mm thick. Step 2: `inlay.tool.shape`: the inlay needs a V tool. The messages are there before you calculate, for both halves.
- [ ] Pass

### UAT-TP-213 Halves that are too close

- **Preconditions:** The project of UAT-TP-210, closed. Make the sheet "Lid" 240 mm wide in the file.
- **Steps:**
  1. Set `plug = { setup = "s1", anchor = "centre", at = [20, 0], turn = 0 }`. Run `fluut calc inlay.fluut`.
  2. Set `at = [60, 0]` for the plug, and `at = [-60, 0]` for the star on "Lid". Run it again.
- **Expected:** Step 1: `inlay.overlap` for both halves, with a place, and nothing is calculated. Step 2: both halves are calculated.
- [ ] Pass

### UAT-TP-214 Narrow details

- **Preconditions:** The project of UAT-TP-210, closed.
- **Steps:**
  1. Set `diameter = 12` and `inner = 5` for the star. Run `fluut calc inlay.fluut`.
- **Expected:** The warning `inlay.detail.shallow` for the pocket and `inlay.detail.sharp` for the plug: the star needs 5.77 mm for a floor and 5.2 mm for a flat face. Both halves are calculated.
- [ ] Pass

### UAT-TP-215 Make an inlay in the window

- **Preconditions:** A project with a Sheet that has a closed shape, and nothing else.
- **Steps:**
  1. On **Toolpaths**, with nothing selected but the Sheet, choose **V inlay**.
  2. With the window open, select the shape.
  3. Choose the new Sheet and **Make the inlay**.
  4. Type 5 for **Pocket depth**. Calculate all.
  5. Undo until the inlay is gone. Then right-click the shape in the 2D view and look for **V inlay** in the menu.
- **Expected:** Step 1: a window says that no artwork is selected, and **Make the inlay** is greyed out. Step 2: the window names the shape and can go on. Step 3: a second Sheet with the same size, a row for each half, and the pocket is selected. The depth is empty and marked. Step 4: both halves are calculated. Step 5: one undo step takes away the inlay and the new Sheet together. The menu has the command.
- [ ] Pass

### UAT-TP-216 The two halves in the Browser

- **Preconditions:** The folder `inlay` of the reference projects, copied to a work folder, and `inlay.fluut` open.
- **Steps:**
  1. Select "Star: Pocket", then **Other half** in its menu.
  2. Move "Star: Plug" above "Change the sheet", and undo it.
  3. Rename one half with F2.
  4. Duplicate the inlay, and undo it.
  5. Delete the plug: first press Esc in the question, then choose **Only take the plug off**. Look under **Model**. Undo.
  6. Delete the plug again, with **Delete both halves**. Undo.
- **Expected:** Step 1: the row of the plug is selected, on "Contrast". Step 3: both rows have the new name. Step 4: the copy has two rows too. Step 5: Esc changes nothing; after the second answer the pocket stays, and "Star: Plug" is under **Model**, with a message that no program has it. Step 6: both rows go, and come back in one step.
- [ ] Pass

### UAT-TP-217 One set of values for both halves

- **Preconditions:** As UAT-TP-216.
- **Steps:**
  1. Select the pocket, then the plug, and compare the inspector.
  2. Change **Glue gap** to 0.8 while the plug is selected. Look at the pocket.
  3. Type 8.8 for **Pocket depth**. Undo.
  4. Add a tool for the floors, change its values, and take it away again.
  5. Switch the project to inches.
- **Expected:** Step 1: the same values. Those of one half are under **The pocket only** or **The plug only**. There is no value for a fit. Step 2: both show 0.8, and the toolpaths of the plug are out of date. Step 3: the message that a sheet is too thin is on the row at once. Step 5: all lengths are in inches, and nothing is out of date because of it.
- [ ] Pass

### UAT-TP-218 The plug in the 2D view

- **Preconditions:** As UAT-TP-216, with a shape that is not the same when it is mirrored, such as an L of lines. Nothing is calculated.
- **Steps:**
  1. Select the Sheet of the plug and open the 2D view.
  2. Click the outline and drag it. Turn it with its handle. Undo both.
  3. Right-click it.
- **Expected:** Step 1: the outline is there, mirrored. Step 2: it moves and turns, and the numbers under **The plug only** in the inspector follow. There are no handles for the size. The shape on the other Sheet stays where it is. Step 3: the menu of the half.
- [ ] Pass

### UAT-TP-219 Show fit

- **Preconditions:** As UAT-TP-216.
- **Steps:**
  1. Select a half and choose **Show fit** under **Simulate**. Choose **Simulate both halves**.
  2. Move the cut with the slider and by a drag on the picture from above. Choose **Cut along Y**. Point at the glue gap.
  3. Change **Glue gap** to 0.8.
  4. Simulate again from the window.
  5. Do step 1 with a drawing of 200 letters. While the halves are put together, turn the view and choose **Cancel**. Then choose **Put the halves together**.
- **Expected:** Step 1: "The halves fit." The plug is in the pocket, its walls touch, and there is a gap of about 0.5 mm on the floor and 1 mm between the sheets, in the picture and in the numbers. Step 2: the picture follows, and the line below it says the gap at the pointer. Step 3: the window says at once that the fit is out of date, and shows no old picture. Step 4: a glue gap of about 0.8 mm. Step 5: the window does not stop answering. After Cancel there is no fit until you ask for it.
- [ ] Pass

### UAT-TP-220 Delete the artwork of an inlay

- **Preconditions:** As UAT-TP-216.
- **Steps:**
  1. Select the star on "Lid" and look at **Used by** in the inspector.
  2. Delete it, and say yes. Undo.
- **Expected:** Step 1: the inlay is named. Step 2: the question names the inlay. After it both halves have an error, and Undo takes it away.
- [ ] Pass

### UAT-TP-221 3-D roughing where rounded edges run out on walls

- **Preconditions:** The project `guitar-body` (in `crates/fluut-cli/tests/projects`), a solid body with rounded edges, pockets and holes.
- **Steps:**
  1. Select the 3D pocket toolpath and click **Calculate selected**. It takes some minutes.
  2. Copy it, change the step-down of the copy to 2 mm and calculate that.
  3. Simulate the Setup.
- **Expected:** Both calculate; neither fails with `cam.region.offset_failed`, and neither has the warning `cam.pocket_3d.section.open`. A warning says that the flutes of the tool are too short for the deepest cuts, and how long they must be. The simulation shows no cut into the part.
- [ ] Pass

### UAT-TP-230 A loop that goes down round a channel

- **Preconditions:** A model with a flat floor that has a round channel, and the channel runs out through a wall of the pocket. A new **2D pocket** on it.
- **Steps:**
  1. Pick the edges round the floor, those that go down round the end of the channel with them. Calculate.
  2. On the **Heights** tab, change **Bottom** to **Model top** and type the first offset of the message, with `mm`. Calculate and simulate.
  3. Set **Bottom** back to **Selection**, leave out the edges of the channel and pick the edges of the floor alone, at one height. Calculate.
- **Expected:** Step 1: no toolpath. The error `cam.geometry.chain_heights` is on the **Bottom** row, with the two heights, the place of the lowest and both offsets from Model top. Step 2: the pocket is cut down to the floor and nowhere deeper. Step 3: it calculates without the error.
- [ ] Pass

### UAT-TP-231 A pocket is cleared one place after the other

- **Preconditions:** The project `guitar-body` (in `crates/fluut-cli/tests/projects`), or a model with a pocket that has several wide rooms joined by narrower ones.
- **Steps:**
  1. Select a **2D pocket** or **3D pocket** on it, with **Pattern** at `offset`, and calculate it. Look at the rapid moves from above.
  2. Play the simulation of it slowly, for one level.
  3. Change **Offset order** to `outside_in`, calculate and play it again.
  4. Change **Pattern** to `raster`, calculate and play it again.
- **Expected:** A few rapid moves lead from one place to another, not a dense fan over the whole part. Each room is finished on a level before the tool goes to the next one: from its middle outwards in step 2, from its walls inwards in step 3, and with the lines on one side of a gap before those on the other in step 4. The simulation finds nothing that it did not find before.
- [ ] Pass

### UAT-TP-232 3D pocket and 3D optimised load clear the picked faces only

- **Preconditions:** The project `guitar-body` (in `crates/fluut-cli/tests/projects`). Its **3D pocket 1** has three faces picked: the floor of the pickup pockets, the cable channel and its round end.
- **Steps:**
  1. Calculate **3D pocket 1** and look at it from above, then simulate the Setup.
  2. Under **Drive faces**, remove all picks, and calculate again.
  3. Pick the body in place of faces, and calculate again.
  4. Undo until the three faces are picked again. Add a **3D optimised load** with the same tool and faces, and calculate it.
- **Expected:** In steps 1 and 4 the tool stays in the pickup pockets and the channel, from the top of the stock down to the channel. The stock beside the pockets is left, and no message calls that a fault. The calculation takes seconds. In steps 2 and 3 the stock over and round the whole body goes, down to the bottom of the model.
- [ ] Pass

### UAT-TP-233 Bottom follows the picked faces

- **Preconditions:** As UAT-TP-232, with **3D pocket 1** selected and no value set for **Bottom** on the **Heights** tab.
- **Steps:**
  1. Read **Bottom** and its default.
  2. Remove all faces under **Drive faces**, and read it again.
  3. Undo. Set **Bottom** to `Model top` with the offset -10, and calculate.
- **Expected:** Step 1 shows **Selection** as the reference, step 2 **Model bottom**. In step 3 the value you set wins: nothing is cut below 10 mm under the top of the model.
- [ ] Pass

### UAT-TP-234 Picking only upright walls says what to pick

- **Preconditions:** As UAT-TP-232.
- **Steps:**
  1. Under **Drive faces** of **3D pocket 1**, remove all picks and pick one upright wall of a pickup pocket.
  2. Calculate.
  3. Pick the floor of the pocket too, and calculate.
- **Expected:** Step 2 gives an error at **Drive faces** that none of the picked faces can be seen from above and what to pick; the stock is not cleared. Step 3 clears the pocket.
- [ ] Pass

### UAT-TP-235 A Contour of the rounded edges of a large part

- **Preconditions:** The project `guitar-body` (in `crates/fluut-cli/tests/projects`). Its **Contour 1** has the three rounded faces round the top edge of the body picked.
- **Steps:**
  1. Select **Contour 1** and click **Calculate selected**. Watch the progress bar.
  2. Look at the path from the side and from above.
  3. Simulate the Setup.
- **Expected:** The calculation ends in about a minute on a computer with 12 threads, and the bar moves all the time. The passes follow the rounded edges only: below them, on the upright wall that is not picked, there are none. Most levels are one or two pieces; only where the lower edge of a rounding is almost level is a pass cut in short pieces. The simulation finds no gouge and no collision.
- [ ] Pass

### UAT-TP-236 Cancel a Contour at any moment

- **Preconditions:** As UAT-TP-235.
- **Steps:**
  1. Calculate **Contour 1**, and click **Cancel** when the bar is at about 10%.
  2. Do the same at about 40%, 60% and 80%.
  3. Save the project.
- **Expected:** Each time the status bar says "Cancelled" within about a second, and the toolpath has no path. The project is saved.
- [ ] Pass

### UAT-TP-237 A pocket deeper than the flutes

- **Preconditions:** A copy of the `block` project. In its `tools/shop.toml` change `flute_length  = 25` to `flute_length  = 5` and save. Open `block.fluut`.
- **Steps:**
  1. Click **Calculate all**. Select "Pocket" and look at its messages.
  2. Look at the walls of the pocket from the side, level by level.
  3. Simulate the Setup and open the **Findings** list.
- **Expected:** "Pocket" steps down 4 mm at a time and is deeper than the 5 mm flutes. It has no warning `cam.collision.trimmed`. Every level goes along the whole wall, and the walls of the stock are straight, with no step. The findings have no "Cuts above the flute length". "Cut out" has no such warning either. "Pocket floor raster" has it, and asks for at least 8.0 mm: "Pocket" left 0.2 mm on its walls, and there the shank would go into it.
- [ ] Pass

### UAT-TP-238 A step deeper than the flutes says so

- **Preconditions:** As UAT-TP-237, with `flute_length  = 3`.
- **Steps:**
  1. Click **Calculate all**.
  2. Hold the pointer on the amber triangle beside "Pocket" in the Browser.
  3. Select "Pocket" and read the top of the inspector.
  4. Set `flute_length` to the length that the message gives, open the project again and calculate.
- **Expected:** Steps 2 and 3 both say first that 70 % of the cutting is left out, and then that the tool above its flute length would go into the stock, that material is left there because the flutes are too short, and that a flute length of at least 4.0 mm would clear it. In step 4 the message is gone.
- [ ] Pass

### UAT-TP-239 Stock that an earlier toolpath left on a wall

- **Preconditions:** A project with a pocket at least 30 mm deep, a 6 mm end mill with 10 mm flutes, and stock.
- **Steps:**
  1. Add a **2D pocket** down to half the depth, with **Step-down** 5 mm and **Stock to leave** 0.3 mm.
  2. Add a second **2D pocket** from there to the floor, with **Step-down** 5 mm and **Stock to leave** 0 mm. Calculate both.
  3. Set **Stock to leave** of the second to 0.3 mm too and calculate again.
- **Expected:** After step 2 the second pocket has the warning `cam.collision.trimmed`: along the walls the shank would go 0.3 mm into the stock above. After step 3 it has none.
- [ ] Pass

### UAT-TP-240 A Scallop of the rounded edges of a large part

- **Preconditions:** The project `guitar-body` (in `crates/fluut-cli/tests/projects`). Its **Scallop 1** has the four rounded faces round the top edge of the body picked.
- **Steps:**
  1. Turn off all toolpaths but **Scallop 1** (right-click each, **Disable**) and click **Calculate all**. Watch the progress bar.
  2. Look at the path from above and from the side.
  3. Simulate the Setup.
- **Expected:** The calculation ends in about a minute and a half on a computer with 12 threads, and the bar moves all the time. The path is long closed rings round the body on the picked faces, evenly spaced on the flat and on the steep part of the rounding. There are none on the flat top and none on the wall below. The cut length is about 86 m. The warning `cam.collision.trimmed` says that a few metres of it are left out, because the stock beside the body still stands higher than the flutes reach; after a roughing toolpath over the whole body it is gone. The simulation finds no gouge and no collision.
- [ ] Pass

### UAT-TP-241 Rings follow the picked faces, not the box round them

- **Preconditions:** A model with a flat top that has holes, and a second flat face apart from it, in a 3-axis Setup with stock.
- **Steps:**
  1. Add a **Scallop** with a 6 mm ball end mill and pick the top face. Calculate, and look at it from above.
  2. Pick the second face too and calculate again.
  3. Remove the picks and calculate again.
- **Expected:** Step 1: the rings follow the outline of the face and the outline of each hole, and meet in the middle. The tool does not go down into the holes. Step 2: both faces have rings of their own, and nothing between them is cut. Step 3: the rings cover the whole model.
- [ ] Pass

### UAT-TP-242 Cancel a Scallop at any moment

- **Preconditions:** As UAT-TP-240.
- **Steps:**
  1. Calculate **Scallop 1**, and click **Cancel** when the bar is at about 10%.
  2. Do the same at about 40%, 60% and 90%.
- **Expected:** Each time the status bar says "Cancelled" within about a second, and the toolpath has no path.
- [ ] Pass

### UAT-TP-243 Steep and shallow with the pattern scallop

- **Preconditions:** The `dome` project.
- **Steps:**
  1. Select "Steep and shallow", set **Pattern** of the shallow part to `scallop` and **Direction** to `climb`, and calculate.
  2. Look at it from above and from the side.
- **Expected:** The shallow part has rings that follow its outline, the last pass of the steep part, evenly spaced along the surface. No strip between the two parts is left out.
- [ ] Pass

### UAT-TP-244 Most of the cutting is left out

- **Preconditions:** As UAT-TP-43: the `dome` project with a holder that sits 8 mm above the tip of the tool.
- **Steps:**
  1. Click **Calculate all**. Hold the pointer on the amber triangle beside "Waterline" in the Browser.
  2. Select "Waterline" and read the top of the inspector and the **Messages** tab.
- **Expected:** The first message, `cam.collision.mostly_left_out`, says how much of the cutting is left out in percent, that the holder is the reason, and what to do. The message `cam.collision.trimmed` with the places comes after it. A toolpath of which only a small part is left out has the second message only.
- [ ] Pass

### UAT-TP-245 The tool goes past an open edge

- **Preconditions:** The `block` project, with the stock margin on top set to 4 mm (Setup, **Stock**). The top of the block is the floor here, and its pocket is a hole in that floor.
- **Steps:**
  1. Select "Pocket", remove the picked face, pick the top face of the block and calculate. Look at the path from above and from the side.
  2. Switch **Open edges** off (**Geometry** tab) and calculate again.
- **Expected:** Step 1: the path is at the height of the top face. It goes past the outside of the block only at the corners, and past the edge of the pocket only at the corners there. Nothing goes down into the pocket. Step 2: the centre of the tool stays one radius inside the edges of the face everywhere, and the corners stay uncut.
- [ ] Pass

### UAT-TP-246 A rib is reported, and Pick lower faces mills it away

- **Preconditions:** As UAT-TP-245, after step 1.
- **Steps:**
  1. Read the messages of "Pocket" and click the underlined places in the **Messages** tab.
  2. Find **Pick lower faces** under the messages, in the ribbon (Toolpaths stage, **Selected**), on the right-click menu of the toolpath, in the menu **⋯** of the inspector and in the command palette (**Ctrl+K**). Click one of them.
  3. Click **Undo**, then click another one of them and calculate.
- **Expected:** Step 1: the warning `cam.geometry.rib_left` gives the size of the material that stands over the pocket, and the view goes to the place. Step 2: the lower faces are added to **Drive faces** at once, and the command is greyed out with the reason. Step 3: one **Undo** takes all of them away again. After the calculation the message is gone. The floor of the pocket is level, so it is cut to its own depth, as the message said.
- [ ] Pass

### UAT-TP-247 A round channel in a floor

- **Preconditions:** The project `guitar-body` (in `crates/fluut-cli/tests/projects`). Turn off all its toolpaths.
- **Steps:**
  1. Add a **2D pocket** with the 6 mm flat end mill, pick the flat floor with the round channel that runs out into it (the floor that "3D pocket 1" has picked), and calculate.
  2. Click **Pick lower faces** and calculate again.
  3. Look at the path from the side.
- **Expected:** Step 1: the tool goes past the edge of the floor at the channel, and no strip of the floor stays uncut beside it. Step 2: the channel is milled over at the depth of the floor. Step 3: no cut is deeper than the floor.
- [ ] Pass

### UAT-TP-248 Faces that cannot be milled over

- **Preconditions:** As UAT-TP-247, step 1.
- **Steps:**
  1. Pick a wall of the pocket as well, and calculate.
  2. Remove it, pick a round face that is far from the pocket, and calculate.
  3. Remove it, pick the channel and switch **Open edges** off. Calculate.
- **Expected:** Each step gives an error that names the face, and nothing is calculated. Step 1: the face reaches above the floor. Step 2: it touches no picked floor. Step 3: it is not a flat, horizontal face.
- [ ] Pass

### UAT-TP-249 A curve is always a wall

- **Preconditions:** The `plate` project.
- **Steps:**
  1. Calculate a **2D pocket** or a **2D optimised load** with picked curves, with **Open edges** on and then off.
- **Expected:** The path is the same both times and stays inside the curves.
- [ ] Pass

### UAT-TP-250 The wall pass beside an open edge

- **Preconditions:** As UAT-TP-247, step 1.
- **Steps:**
  1. Set **Wall allowance** to 0.5 mm (**Passes** tab) and calculate. Play the simulation to the end of a level.
  2. Set **Pass along the wall** to `none` and calculate.
- **Expected:** Step 1: the last pass of each level goes along the walls only, and not along the edge at the channel. Step 2: 0.5 mm stays on the walls. Beside the channel the floor is cut clean up to its edge.
- [ ] Pass

### UAT-TP-251 An open edge with 2D optimised load

- **Preconditions:** As UAT-TP-247, with the type **2D optimised load**.
- **Steps:**
  1. Calculate with the floor alone.
  2. Click **Pick lower faces** and calculate again.
- **Expected:** Step 1: the tool goes past the edge at the channel. If a strip there is too narrow for the load, the warning `cam.optimised_load_2d.incomplete` gives its size and place. Step 2: the floor and the channel are milled over at the depth of the floor, with no full-width cut after the entry.
- [ ] Pass

### UAT-TP-252 Horizontal goes past an open edge

- **Preconditions:** As UAT-TP-245, with a new toolpath of the type **Horizontal** and the top face of the block picked.
- **Steps:**
  1. Calculate with **Open edges** on, and then off.
- **Expected:** On: the tool goes past the outside of the block only at its corners, and the corners are cut clean. Off: the centre of the tool stays one radius inside the edges, and the corners stay uncut. Nothing goes down into the pocket.
- [ ] Pass

### UAT-TP-253 A 3D pocket with a ball end mill takes the roughing stepover

- **Preconditions:** A project with a 3-D model, a Setup with the material MDF, and the starter tools as shipped.
- **Steps:**
  1. Add a **3D pocket** and choose "6 mm ball end mill". Look at **Stepover** on the Passes tab.
  2. Add a **Scallop** with the same tool and look at its **Stepover**.
  3. Set the project's unit to inches and select the pocket again.
- **Expected:** Step 1: 1.8 mm, "Default: 1.8 mm (tool preset, roughing)", and no message about the stepover. Step 2: 0.6 mm, "Default: 0.6 mm (tool preset stepover)". Step 3: 0.0709 in.
- [ ] Pass

### UAT-TP-254 A 2D pocket and a face with a ball end mill keep the fine stepover

- **Preconditions:** As UAT-TP-253, with a floor or a closed curve to pick.
- **Steps:**
  1. Add a **2D pocket** and a **Face** with "6 mm ball end mill" and look at their **Stepover**.
- **Expected:** Both say 0.6 mm, from the tool preset. There is the message that the floor or face will be scalloped, and none about a fine stepover.
- [ ] Pass

### UAT-TP-255 A roughing toolpath says that its stepover is fine

- **Preconditions:** As UAT-TP-253, with a library of your own whose ball end mill of 6 mm has `stepover = 0.6` for MDF and no `stepover_rough`.
- **Steps:**
  1. Add a **3D pocket** with that tool.
  2. Type `0.6` in **Stepover**.
  3. Clear the field, then give the tool a **Roughing stepover** of 1.8 in the Tools window and save.
- **Expected:** Step 1: 0.6 mm, and the warning `param.passes.stepover.fine_for_roughing` names 0.6 mm, 10 % of the 6 mm tool, the preset for MDF and the roughing stepover. Step 2: the warning is gone. Step 3: the field shows 1.8 mm from the preset, and there is no warning.
- [ ] Pass

### UAT-TP-256 A typed stepover wins over the roughing stepover

- **Preconditions:** UAT-TP-253 step 1.
- **Steps:**
  1. Type `1` in **Stepover** and calculate.
  2. Clear the field and calculate again.
- **Expected:** Step 1: the passes are 1 mm apart, and the field no longer says where the value comes from. Step 2: they are 1.8 mm apart and the calculation has fewer passes.

### UAT-TP-257 A height tied to a face

- **Preconditions:** A copy of `block`. In `block.fluut`, under toolpath `t1` before `[setup.toolpath.passes]`, add the lines `[setup.toolpath.heights]` and `bottom = { ref = { face = "f-494.10" } }`.
- **Steps:**
  1. Open the project, select "Pocket" and look at **Bottom** on the **Heights** tab. Calculate it.
  2. Type `0.5` as the offset of **Bottom**, and change the stepover on the **Passes** tab. Calculate again.
  3. Save, and look at the line `bottom` in the file.
  4. Open the list of **Bottom** and choose **Model bottom**. Then click **Undo**.
- **Expected:** Step 1: the list shows "Face at Z" and the height of the pocket floor, and the path is the one without the line. Step 2: the words are the same, and the path ends 0.5 mm higher. Step 3: the line has the same face, and the offset 0.5. Step 4: the row shows **Model bottom** with the offset 0.5; after **Undo** it shows the face again.
- [ ] Pass

### UAT-TP-258 A tied height that is wrong stops the toolpath

- **Preconditions:** As UAT-TP-257.
- **Steps:**
  1. In the file change the face to `f-494.0`, a side of the block. Open the project and calculate "Pocket".
  2. Change it to `f-494.99`, which does not exist, and do the same.
  3. Choose **Selection** in the list of **Bottom** and calculate.
- **Expected:** Step 1: **Bottom** shows "Face, height not known" and the error `param.heights.pick.not_level` with the lowest and the highest Z of the face. Step 2: the message says that the face is not in the model. In both, nothing is calculated and nothing can be posted. Step 3: the error is gone and the pocket is calculated.
- [ ] Pass

### UAT-TP-259 A tied height is not in a template

- **Preconditions:** The project of UAT-TP-257, open.
- **Steps:**
  1. Right-click "Pocket" in the Browser, click **Save as template…** and save it.
  2. Add a toolpath from the template.
- **Expected:** Step 1: the message after saving says that Bottom of Pocket is not tied in the template and has its default. Step 2: **Bottom** of the new toolpath shows its default, **Selection**.
- [ ] Pass

### UAT-TP-260 A height picked on a face

- **Preconditions:** A copy of `block`, open, with "Pocket" selected and the **Heights** tab shown.
- **Steps:**
  1. Click **Pick** under **Bottom** and move the pointer over the floor of the pocket.
  2. Click the floor.
  3. Calculate, then click **Undo** once after the calculation.
- **Expected:** Step 1: the floor lights up, and its height shows beside the pointer and as a line round the stock. Step 2: **Bottom** shows "Face at Z" and the same number, and the offset is 0. Step 3: the path ends at that height, and **Undo** gives the row its old value.
- [ ] Pass

### UAT-TP-261 A height picked on an edge and on a corner

- **Preconditions:** A copy of `block`, open, with "Pocket" selected and the **Heights** tab shown.
- **Steps:**
  1. Click **Pick** under **Start depth** and click a level edge.
  2. Click **Pick** under **Retract** and click a corner at the top of the block.
- **Expected:** The rows show "Edge at Z" and "Corner at Z", each with the number that showed beside the pointer.
- [ ] Pass

### UAT-TP-262 A sloping face is refused

- **Preconditions:** A model with a sloping face, with a 2D pocket on it.
- **Steps:**
  1. Click **Pick** under **Bottom** and click the sloping face.
  2. Click one of its corners.
- **Expected:** Step 1: the face does not light up. The banner says between which heights it runs, and the row does not change. Step 2: the row takes the height of the corner.
- [ ] Pass

### UAT-TP-263 Esc, Cancel and a typed number

- **Preconditions:** A copy of `block`, open, with "Pocket" selected and the **Heights** tab shown.
- **Steps:**
  1. Click **Pick** under **Bottom** and press **Esc**.
  2. Click **Pick** again and click **Cancel** in the banner.
  3. Click **Pick** again, type `-5` in the banner and press Enter.
- **Expected:** Steps 1 and 2: nothing changes. Step 3: **Bottom** shows **Model top** and the offset that gives Z -5.
- [ ] Pass

### UAT-TP-264 The commands of a height row

- **Preconditions:** A copy of `block`, open, with "Pocket" selected and the **Heights** tab shown. **Bottom** is tied to the floor (UAT-TP-260).
- **Steps:**
  1. Open **⋯** under **Bottom** and click **Show on the model**.
  2. Press **Esc**. Open **⋯** and click **Use the number only**.
  3. Open **⋯** and click **Reset height**.
  4. Press **H**, then press **Esc**.
- **Expected:** Step 1: a line shows at the height and the floor is tinted. Step 2: the row shows **Model top** and the same Z. Step 3: the row has its default. Step 4: the banner asks for the height of **Bottom**, the row picked last.
- [ ] Pass

### UAT-TP-265 A lost height is picked again

- **Preconditions:** The project of UAT-TP-258 step 2.
- **Steps:**
  1. Select "Pocket" and click **Pick again** on the message.
  2. Press **Esc** and calculate.
  3. Click **Pick again** and click the floor of the pocket.
- **Expected:** Step 1: the height pick starts. Step 2: the height is still an error and nothing is calculated. Step 3: the error is gone and the pocket is calculated.
- [ ] Pass

### UAT-TP-266 No height pick in a rotary Setup or on a Sheet

- **Preconditions:** A rotary Setup with a toolpath, and a Sheet with a toolpath.
- **Steps:**
  1. Select the rotary toolpath and press **H**.
  2. Select the toolpath of the Sheet and look at its **Heights** tab.
- **Expected:** Step 1: nothing starts, and **Pick height** is greyed out with "Heights are radii in a rotary Setup." Step 2: there is no **Pick** button and no **Pick height**.
- [ ] Pass

### UAT-TP-267 A chamfer of a boss and a hole without a side

- **Preconditions:** A project with a part that has a boss on top and a hole beside it, and a 90° V tool.
- **Steps:**
  1. Add a **2D chamfer** and choose the V tool. Pick the top edge of the hole and nothing else. Calculate.
  2. Pick the top edge of the boss and the outline of the part too. Calculate.
  3. Simulate.
- **Expected:** **Side** is not set by you in any step. Step 1: the tool goes round inside the hole. Step 2: it goes inside the hole, and outside the boss and the outline. Step 3: every picked edge has its chamfer and there is no gouge.
- [ ] Pass

### UAT-TP-268 The foot of a wall is refused

- **Preconditions:** The project of UAT-TP-267.
- **Steps:**
  1. Pick the edge where the boss meets the top of the part, and the edge of the hole. Calculate.
  2. Take the edge at the foot of the boss off the picks. Calculate.
- **Expected:** Step 1: the error says that it is not clear on which side the tool goes, and names one loop of 2 and its place. No toolpath is made. Step 2: the hole has its chamfer.
- [ ] Pass

### UAT-TP-269 A wall close to the edge

- **Preconditions:** A part with two bosses of the same height, 1.5 mm apart, and a 90° V tool with a tip of 0.2 mm or less.
- **Steps:**
  1. Add a **2D chamfer** of 1 mm with the top edge of one boss. Calculate.
  2. Set **Side** to `outside`. Calculate.
  3. Clear **Side** and pick the top edge of the other boss too. Calculate.
- **Expected:** Step 1: the error says that the side of the tool would cut into the part, and names the place. Step 2: the same is a warning, and the toolpath is made. Step 3: both edges have their chamfer and there is no such message.
- [ ] Pass

### UAT-TP-270 A chamfer of curves in curves on a Sheet

- **Preconditions:** A Sheet with a drawing of a closed curve that lies in another one.
- **Steps:**
  1. Add a **2D chamfer** with both curves and do not set a side. Calculate.
  2. Set **Side** to `auto`. Calculate.
- **Expected:** Step 1: the tool goes outside the outer curve and inside the inner one, and a warning names the inner one. Step 2: the toolpath is the same and the warning is gone.
- [ ] Pass
