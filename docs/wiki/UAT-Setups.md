# UAT: Setups

Tests of adding and editing Setups and basing one on another. Part of the [user acceptance tests](UAT). Test files: `block/block.step`, `shaft/shaft.step`, and the `flipside` project. Each test starts from a new project (see [UAT-PRJ-02](UAT-Project-Files)) unless it says otherwise. A test with a rotary or indexed Setup needs a project machine with a rotary axis: make its new project on **Generic router with rotary axis** (or choose it in **Project machine** on the title bar) unless it says otherwise.

---

### UAT-SET-01 Add a 3-axis Setup

- **Preconditions:** A new project with `block.step` imported.
- **Steps:**
  1. Open the **Setup** stage and click **New 3-axis Setup**.
- **Expected:** The Browser lists "Setup 1" and selects it. The status bar says "Added Setup 1". The viewport shows a stock outline round the block and the work zero at the top front-left corner of the stock. The inspector shows kind `three_axis`, material MDF and work offset G54, and no machine row: the Setup uses the project's machine. The stock is larger than the model by 2 mm each side in X and Y and 1 mm on top.

![A 3-axis Setup](images/setup-added.png)

- [ ] Pass

### UAT-SET-02 Add a 3-axis Setup with no model

- **Preconditions:** A new project with no model.
- **Steps:**
  1. Open the **Setup** stage and click **New 3-axis Setup**.
- **Expected:** "Setup 1" is added (the status bar says "Added Setup 1") with kind `three_axis` and material MDF. A 3-axis Setup needs no model. (Rotary and indexed Setups do: see UAT-SET-05.)
- [ ] Pass

### UAT-SET-03 Add a rotary Setup

- **Preconditions:** A new project on **Generic router with rotary axis** with `shaft/shaft.step` imported.
- **Steps:**
  1. Open the **Setup** stage and click **New Rotary Setup**.
- **Expected:** "Setup 1" is added. The inspector shows kind `rotary` and material MDF. The viewport shows a cylinder stock outline round the shaft: its radius is 1 mm larger than the shaft's and it is 2 mm longer. The work zero is on the axis at the left end.
- [ ] Pass

### UAT-SET-04 Add an indexed Setup

- **Preconditions:** A new project on **Generic router with rotary axis** with `shaft/shaft.step` imported.
- **Steps:**
  1. Open the **Setup** stage and click **New Indexed Setup**.
- **Expected:** "Setup 1" is added with kind `indexed` and a cylinder stock, as in UAT-SET-03.
- [ ] Pass

### UAT-SET-05 Rotary and indexed need a model

- **Preconditions:** A new project on **Generic router with rotary axis** with no model.
- **Steps:**
  1. Open the **Setup** stage and click **New Rotary Setup**.
  2. Repeat with **New Indexed Setup**.
- **Expected:** Each time the status bar turns red: "Failed:" and a message that you must import a model before adding a rotary or indexed Setup. No Setup is added and **Undo** is unchanged.
- [ ] Pass

### UAT-SET-06 A second Setup gets the next number

- **Preconditions:** UAT-SET-01 done.
- **Steps:**
  1. Add another 3-axis Setup.
- **Expected:** "Setup 2" is added at the end of the list and selected. "Setup 1" is unchanged.
- [ ] Pass

### UAT-SET-07 Add a Setup based on another

- **Preconditions:** UAT-SET-01 done, with "Setup 1" selected.
- **Steps:**
  1. Click **New Setup based on selected** in the Setup stage, and choose **3-axis Setup**, the only entry of its menu.
- **Expected:** "Setup 2" is added with kind `three_axis` (the kind of the Setup it is based on). The inspector shows it takes the machine, material and bodies of "Setup 1", and that its stock comes from the previous Setup. It has no toolpaths of its own.
- [ ] Pass

### UAT-SET-08 Based-on is not offered without a selection

- **Preconditions:** A project with a Setup, but nothing selected (or a toolpath of no Setup selected).
- **Steps:**
  1. Look at **New Setup based on selected** in the Setup stage.
- **Expected:** It is greyed out when there is no Setup. It works when a Setup is selected (and also when a toolpath of a Setup is, or when a face is picked in it).
- [ ] Pass

### UAT-SET-09 Based on a rotary Setup gives a rotary Setup

- **Preconditions:** A project with `shaft.step` and a rotary "Setup 1", selected.
- **Steps:**
  1. Click **New Setup based on selected**, and choose **Rotary Setup**.
- **Expected:** The menu offers **Rotary Setup** and **Indexed Setup**, and no 3-axis Setup. "Setup 2" is added with kind `rotary`.
- [ ] Pass

### UAT-SET-10 Based on a 3-axis Setup gives a 3-axis Setup

- **Preconditions:** A project with a model and a 3-axis "Setup 1", selected.
- **Steps:**
  1. Click **New Setup based on selected**, and choose **3-axis Setup**.
- **Expected:** The menu offers only **3-axis Setup**. The new Setup has kind `three_axis`. The window cannot make a rotary Setup based on a 3-axis one (the project file could, and it is refused: `setup.add.kind`).
- [ ] Pass

### UAT-SET-11 An indexed Setup based on an indexed one

- **Preconditions:** A project with `shaft.step` and an indexed "Setup 1" (from **New Indexed Setup**), selected.
- **Steps:**
  1. Click **New Setup based on selected**, and choose **Indexed Setup**.
- **Expected:** "Setup 2" is added with kind `indexed`, and its stock comes from the previous Setup.
- [ ] Pass

### UAT-SET-12 Undo and redo adding a Setup

- **Preconditions:** UAT-SET-01 done.
- **Steps:**
  1. Press Ctrl+Z (or click **Undo**), then Ctrl+Y (or **Redo**).
- **Expected:** After Ctrl+Z the Setup disappears from the Browser and the viewport, and **Redo** is available. After Ctrl+Y it returns, with the same name.
- [ ] Pass

### UAT-SET-13 Open a project with indexed Setups

- **Preconditions:** A copy of the `flipside` folder.
- **Steps:**
  1. Open `flipside/flipside.fluut`.
  2. Select each Setup in turn.
- **Expected:** The Browser lists two indexed Setups. The inspector shows their kind and the index angles 0 and 180 degrees. The viewport shows the stock for each. No error appears in the Messages tab.
- [ ] Pass

### UAT-SET-14 Edit a Setup in the inspector

- **Preconditions:** UAT-SET-01 done, with a calculated toolpath in the Setup.
- **Steps:**
  1. Select "Setup 1". In the inspector change **Margin top** to `3`, press Enter.
  2. Set **Location** under **Work zero** to "Stock top, centre".
  3. Change **Work offset** to G55.
  4. Click **Undo** three times.
- **Expected:** Each change shows in the viewport (the stock outline grows, the zero moves to the centre) and the toolpath's icon turns amber (out of date) where the stock or zero matters. The title bar shows `*`. Each Undo takes back one change. If a value is refused, the status bar says "Not changed" and gives the reason.

![The Setup inspector](images/setup-inspector.png)

- [ ] Pass

### UAT-SET-16 Stock and zero choices follow the Setup kind

- **Preconditions:** A project with a 3-axis Setup and a rotary Setup (`shaft`).
- **Steps:**
  1. Select the 3-axis Setup. Open the **Type** list under **Stock** and the **Location** list under **Work zero**.
  2. Do the same for the rotary Setup.
- **Expected:** The 3-axis Setup offers "Block, margin round the model" and "Block, fixed size", and the corners, the centre and "Point on the model". The rotary Setup offers "Cylinder" and the left end, the right end, or a position along the axis. Neither offers a choice that would fail.
- [ ] Pass

### UAT-SET-17 Inherited values and reset

- **Preconditions:** A project with "Setup 1" and a Setup based on it ("New Setup based on selected").
- **Steps:**
  1. Select the based-on Setup. Look at **Material** and **Work offset**.
  2. Open the **Material** list and choose another material.
  3. Open the list again and choose its first entry.
  4. Open the **Stock** **Type** list.
- **Expected:** At step 1 each list shows "From Setup 1 (…)" in muted text, with Setup 1's value in the brackets; there is no "Inherited from" line and no reset link. At step 2 the list shows the new material in normal text, and its first entry still reads "From Setup 1 (…)". At step 3 the value is the parent's again, muted. At step 4 the list offers "From Setup 1 (…)" first and, separately, "Material left by Setup 1", which is the selected stock. Each change is one undo step.
- [ ] Pass

### UAT-SET-18 Name and sizes cannot be broken

- **Preconditions:** A project with a Setup.
- **Steps:**
  1. Clear the **Name** box and press Enter.
  2. In **Stock**, type `0` in a size box.
- **Expected:** A blank name shows "A Setup needs a name." and the name does not change. A zero size shows "Must be above 0." and is not applied.
- [ ] Pass

### UAT-SET-15 Cancel while a Setup is added

- **Preconditions:** A project with a model.
- **Steps:**
  1. Click **New 3-axis Setup**. Watch the status bar.
- **Expected:** Adding a Setup is instant, so there is nothing to cancel. The Setup appears and the status bar returns to ready. (This test confirms the window does not stay busy.)
- [ ] Pass

### UAT-SET-19 Change the kind within a class

- **Preconditions:** A project with `shaft.step` and a rotary "Setup 1", selected.
- **Steps:**
  1. Open the **Kind** list in the inspector and choose **Indexed**.
  2. Click **Undo**.
- **Expected:** The kind shows Indexed and the Browser shows `indexed` beside the Setup. The stock, work zero and orientation are unchanged. Undo takes the kind back to Rotary in one step.
- [ ] Pass

### UAT-SET-20 Change the kind across classes

- **Preconditions:** A project on **Generic router with rotary axis** with `shaft.step` and a 3-axis "Setup 1".
- **Steps:**
  1. Choose **Rotary** in the **Kind** list.
  2. Click **Undo** once.
- **Expected:** After step 1 the Setup is Rotary. The stock is now a cylinder, the work zero is on the axis at the left end of the stock, the Orientation group shows **Rotary axis** and **A = 0 toward**, and the clearance is a radius. After step 2 all of that returns to the 3-axis values: one undo step takes back the whole change.
- [ ] Pass

### UAT-SET-21 A rotary kind needs a rotary machine

- **Preconditions:** A project on **Generic 3-axis router** with `shaft.step` and a 3-axis "Setup 1".
- **Steps:**
  1. Choose **Rotary** in the **Kind** list.
- **Expected:** The status bar says "Not changed" and that the project's machine Generic 3-axis router has no rotary axis: change the project machine first. The kind stays 3-axis and **Undo** is unchanged.
- [ ] Pass

### UAT-SET-22 Toolpaths the new kind does not allow stay

- **Preconditions:** UAT-SET-20 done before the Undo, and the Setup holds a 3-D toolpath such as Parallel.
- **Steps:**
  1. Select the toolpath and look at the Messages tab.
- **Expected:** The toolpath is still in the Setup. It shows its error and is not calculated. It is not deleted.
- [ ] Pass

### UAT-SET-23 Choose the bodies with check boxes

- **Preconditions:** The `plate` project (two bodies), with a Setup selected.
- **Steps:**
  1. Find the **Bodies** group in the inspector. "All bodies" is checked.
  2. Clear **All bodies**, then clear one body.
  3. Try to clear the last checked body.
  4. Click **Undo** until "All bodies" is checked again.
- **Expected:** Each body has a check box with its name and id. After step 2 only the other body stays checked and the viewport follows. At step 3 the box stays checked and the status bar says "At least one body must stay". Each change is one undo step.
- [ ] Pass

### UAT-SET-24 Choose bodies by picking on the model

- **Preconditions:** The `plate` project, with a Setup selected.
- **Steps:**
  1. Click **Pick** in the **Bodies** group.
  2. Move the pointer over the model. Click a face of one body.
  3. Click a face of the other body, then the same face again.
  4. Press Esc.
- **Expected:** A banner says "Picking Bodies: click to add or remove". The viewport shows every body. The face under the pointer lights up (not the whole body). A click toggles the whole body, which is tinted when chosen and untinted when not. The check boxes follow. Esc leaves pick mode.

![The Bodies and Orientation groups](images/setup-bodies-orientation.png)

- [ ] Pass

### UAT-SET-25 Use a body as the stock

- **Preconditions:** The `plate` project, with a 3-axis Setup that machines only one body (UAT-SET-23).
- **Steps:**
  1. Open the **Type** list under **Stock** and choose **Body**.
  2. Look at the row below.
  3. Choose the other body in its list, or click **Pick** and click the other body.
  4. Click **Undo**.
- **Expected:** "Body" is in the list. The body row starts on a body the Setup does not machine. The stock outline in the viewport becomes the size of that body, and that body is not machined by the Setup. Undo takes back one change at a time.
- [ ] Pass

### UAT-SET-26 No body stock for a rotary Setup

- **Preconditions:** A project with `shaft.step` and a rotary Setup selected.
- **Steps:**
  1. Open the **Type** list under **Stock**.
- **Expected:** The list offers the cylinder, and no "Body".
- [ ] Pass

### UAT-SET-27 Set the tool axis and X axis from the list

- **Preconditions:** A project with `block.step` and a 3-axis Setup, selected.
- **Steps:**
  1. In **Orientation**, open the **Tool axis (up)** list and choose "-Z of the model".
  2. Choose "+Y of the model" for **X axis**.
  3. Click **Undo** twice.
- **Expected:** The lists offer the six directions "+X of the model" to "-Z of the model". The viewport rebuilds in the new frame: the stock and the work zero move. At step 2 the choice for the X axis is refused if it is the same line as the tool axis (the Setup shows a finding, or the status bar says "Not changed"). Each Undo takes back one change.
- [ ] Pass

### UAT-SET-28 Set the orientation by picking a face

- **Preconditions:** A project with `block.step` and a 3-axis Setup, selected.
- **Steps:**
  1. Click **Pick** next to **Tool axis (up)**.
  2. Click a flat side face of the block.
  3. Look at the list.
- **Expected:** One click fills the value and ends the pick. The list shows "Face f-..." with the face id, and the viewport shows the part turned so the tool points along that face's direction. Clicking a curved edge for an axis that needs a straight line is refused: the Setup shows the reason as a finding.
- [ ] Pass

### UAT-SET-29 Set the rotary axis and A = 0 direction

- **Preconditions:** A project with `shaft.step` and a rotary Setup, selected.
- **Steps:**
  1. In **Orientation**, choose "+Y of the model" for **Rotary axis**.
  2. Click **Undo**.
  3. Click **Pick** next to **Rotary axis** and click the round surface of the shaft.
  4. Choose "+X of the model" for **A = 0 toward**.
- **Expected:** The group shows **Model axis along A (X)** and **A = 0 toward**. Hovering **Model axis along A (X)** explains that this model direction is laid along the machine's rotary axis A, which turns about X. The viewport follows each choice. A round face gives its axis. At step 1 **A = 0 toward** lists "Default (+Z)" and ±X and ±Z of the model, not ±Y. Each change is one undo step.
- [ ] Pass

### UAT-SET-30 Drag the work zero

- **Preconditions:** A project with `block.step` and a 3-axis Setup (stock by margin), selected, and no pick mode.
- **Steps:**
  1. Find the ring at the work zero in the viewport.
  2. Drag the ring toward the middle of the top of the stock. Watch the small circles.
  3. Let go on the circle at the top centre.
  4. Click **Undo**.
- **Expected:** While dragging, small circles mark the corners and the top centre, and the nearest one grows. After step 3 **Location** under **Work zero** shows "Stock top, centre" and the axes move there. Undo returns the zero in one step.

![The handles on the model](images/setup-handles.png)

- [ ] Pass

### UAT-SET-31 A zero drag away from every point changes nothing

- **Preconditions:** As UAT-SET-30.
- **Steps:**
  1. Drag the ring far from the model and let go.
- **Expected:** The zero stays where it was. The title bar does not gain a `*`, and **Undo** is unchanged.
- [ ] Pass

### UAT-SET-32 Drag a margin handle

- **Preconditions:** A project with `block.step` and a 3-axis Setup (stock by margin), selected.
- **Steps:**
  1. Drag the orange square on top of the stock up the screen.
  2. Let go. Look at **Margin top**.
  3. Repeat with the squares on the +X and +Y sides.
  4. Drag a square inward, past the model.
  5. Click **Undo**.
- **Expected:** While dragging, the square follows and the new value shows beside it. After letting go **Margin top** has the new value and the stock outline is taller. The +X and +Y squares change **Margin X** and **Margin Y**. A margin never goes below 0. Each drag is one undo step.
- [ ] Pass

### UAT-SET-33 Handles by stock type and pick mode

- **Preconditions:** A project with a 3-axis Setup, selected.
- **Steps:**
  1. Change **Type** under **Stock** to "Block, fixed size".
  2. Click **Pick** in the **Bodies** group.
- **Expected:** With a fixed-size block, the ring and three orange squares show (see UAT-SET-37). Pick mode hides every handle. Esc brings them back. For a rotary Setup the ring snaps to the two ends of the stock on the axis, and the stock has a radius and a length square (see UAT-SET-38). An indexed Setup also draws the index angle ring and its pointer (see UAT-SET-49).
- [ ] Pass

### UAT-SET-34 A chuck raises the turn

- **Preconditions:** A copy of `flipside` (two indexed Setups). Close the project in FluutCAM. In a text editor, add this line under the `zero` line of Setup `s1`: `fixtures = [{ kind = "chuck", diameter = 100, length = 20 }]`.
- **Steps:**
  1. Open the project. Select Setup `s1` and then `s2`.
  2. Calculate all, and post with the `fluut/linuxcnc-4x` post (or run `fluut post flipside.fluut --post shop/linuxcnc-4x -o flip.ngc` in a work folder that has the project's `posts` and `machines` folders).
  3. Find `G0 A180` in the program and read the line above it.
- **Expected:** The project opens without a warning. The line above `G0 A180` is `G0 Z60`: the chuck radius, 50, plus the 10 mm clearance offset. Without the `fixtures` line it is `G0 Z41.321`. Setup `s2` takes the same chuck, because it is based on `s1`.
- [ ] Pass

### UAT-SET-35 A small fixture changes nothing

- **Preconditions:** As UAT-SET-34, with `fixtures = [{ kind = "chuck", diameter = 20, length = 20 }]`.
- **Steps:**
  1. Calculate and post as in UAT-SET-34.
- **Expected:** The program is the same as for the project without fixtures: the line above `G0 A180` is `G0 Z41.321`. (The chuck is also lower than the clearance height, so the toolpaths do not start higher.)
- [ ] Pass

### UAT-SET-36 A chuck in a 3-axis Setup, and a bad fixture

- **Preconditions:** A copy of `block`. Close the project in FluutCAM.
- **Steps:**
  1. Add `fixtures = [{ kind = "chuck", diameter = 50, length = 20 }]` to the Setup, and open the project.
  2. Close it. Change the fixture to `{ kind = "vice" }` and open the project again.
- **Expected:** Step 1: the Setup resolves with the warning `setup.fixtures.ignored` (a 3-axis Setup has no rotary axis, so its chuck and tailstock are ignored). Step 2: the project does not open; the message says that `kind` is not one of chuck, tailstock, clamp, vise.
- [ ] Pass

### UAT-SET-37 Drag the handles of a block of a fixed size

- **Preconditions:** A project with `block.step` and a 3-axis Setup, selected. Change **Type** under **Stock** to "Block, fixed size". Note **Size X**, **Size Y** and **Size Z**.
- **Steps:**
  1. Drag the orange square on the +X side of the stock 3 mm outward and let go. Look at **Size X**.
  2. Drag the square on top up and let go. Look at **Size Z**.
  3. Click **Undo** twice.
- **Expected:** Three orange squares show on the +X side, the +Y side and the top. While you drag, the square follows and the new size shows beside it. After step 1 **Size X** is about 6 mm larger: the block is centred on the model in X and Y, so both sides move. After step 2 **Size Z** has grown by about the distance dragged. A size never goes to 0 or below. Each drag is one undo step.
- [ ] Pass

### UAT-SET-38 Drag the radius and length of cylinder stock

- **Preconditions:** A new project with `shaft/shaft.step`, and a Rotary Setup (UAT-SET-03), selected. Note **Radius** and **Length** under **Stock**.
- **Steps:**
  1. Drag the orange square on top of the cylinder up 5 mm and let go.
  2. Drag the orange square at the right end of the cylinder 4 mm to the right and let go.
  3. Click **Undo** twice.
- **Expected:** After step 1 **Radius** is about 5 mm larger and the stock outline is wider. After step 2 **Length** is about 8 mm larger: the cylinder is centred on the model, so both ends move. The value shows beside the square while you drag. Each drag is one undo step, and neither goes to 0 or below.
- [ ] Pass

### UAT-SET-39 Snap the work zero to a vertex or an arc centre

- **Preconditions:** A project with `holes/holes.step` and a 3-axis Setup, selected (the work zero at the top front-left corner).
- **Steps:**
  1. Drag the ring toward the Ø22 blind hole at the top of the part, until its centre is near the pointer. Watch the small circles.
  2. Let go when the circle at the centre of the hole grows.
  3. Click **Undo**.
- **Expected:** While dragging, circles also show at the vertices of the model and at the centres of its holes, near the pointer. After step 2 **Location** under **Work zero** shows "Point on the model" with X 62, Y 25 and Z 15 (in the project unit), and the axes move to the centre of the hole. Undo returns the zero to the corner in one step. A corner of the part that is also a corner of the stock keeps its stock name ("Stock top, front left" and so on).
- [ ] Pass

### UAT-SET-40 Snap the zero of a rotary Setup along the axis

- **Preconditions:** A new project with `shaft/shaft.step` and a Rotary Setup, selected.
- **Steps:**
  1. Drag the ring toward the step in the shaft where the Ø30 part meets the square part (30 mm from the end).
  2. Let go on the circle there.
  3. Click **Undo**.
- **Expected:** **Location** under **Work zero** shows "Rotary axis, at X" with X 30 and the axes move to that step; the zero stays on the axis. Undo returns the zero to the left end.
- [ ] Pass

### UAT-SET-41 Scale and mirror the model

- **Preconditions:** A project with `block.step` and a 3-axis Setup, selected.
- **Steps:**
  1. Under **Scale and mirror**, type `2` in **Scale, all axes** and press Enter.
  2. Tick **Mirror Y**.
  3. Type `0` in **Scale, all axes** and press Enter.
  4. Type `1` in **Scale, all axes**, press Enter, and clear **Mirror Y**.
  5. Click **Undo** four times.
- **Expected:** After step 1 the model and its stock are twice as large and the zero stays at the corner of the stock. After step 2 the model is flipped across Y. Step 3 is refused with "Must not be 0." under the row. After step 4 the model is as it was and the Setup is back to its default (a saved file has no `geometry` line for the Setup). Each change is one undo step.
- [ ] Pass

### UAT-SET-42 Different scale factors per axis

- **Preconditions:** A copy of `block`. Close the project in FluutCAM. In a text editor, add `geometry = { scale = [2, 1, 1] }` to the Setup, and open the project.
- **Steps:**
  1. Select the Setup and look at **Scale and mirror**.
- **Expected:** **Scale, all axes** is empty and **Scale X**, **Scale Y** and **Scale Z** show 2, 1 and 1. The Setup shows an error that the body cannot be scaled by different factors per axis and to use one factor for every axis. Typing `2` in **Scale, all axes** clears the error and the three rows go.
- [ ] Pass

### UAT-SET-43 A body as the stock of a rotary Setup

- **Preconditions:** A new project with `plate/plate.dxf` (bodies OUTLINE and POCKET) imported, and a New Rotary Setup, selected.
- **Steps:**
  1. In **Bodies**, clear POCKET.
  2. Change **Type** under **Stock** to "Body".
  3. Look at the stock outline in the viewport.
  4. Click **Pick** beside the body list and click a curve of the other body.
- **Expected:** After step 2 the row below shows the body POCKET (a body the Setup does not machine). The stock outline is a cylinder centred on the rotary axis, as long as the POCKET drawing along the axis and as wide as its farthest point from the axis (the bounding cylinder of the body). The Setup shows no error. After step 4 the stock body is the other one. Changing the kind of the Setup to Indexed gives a block the size of the body instead.
- [ ] Pass

### UAT-SET-44 Add, edit and remove fixtures in the inspector

- **Preconditions:** A copy of `flipside` (two indexed Setups) open, and Setup `s1` ("Top") selected. Scroll the inspector to **Fixtures** after **Clearance**. **In use** says "None".
- **Steps:**
  1. Open the **Add** list and choose Chuck. Look at the viewport.
  2. Type `75` in **Diameter** under "Chuck 1" and press Enter.
  3. Choose Tailstock, then Clamp, in **Add**.
  4. Type `0` in the chuck's **Length** and press Enter.
  5. Click **Remove** beside "Chuck 1".
  6. Click **Remove all fixtures**.
  7. Click **Undo** until the list is back to the start.
- **Expected:** After step 1 **In use** says "1 fixture", "Chuck 1" shows **Diameter** and **Length**, and a blue drum outline appears against the start of the stock (its low X end). After step 2 the drum is 75 mm wide. After step 3 "Tailstock 2" shows **Diameter**, **Length** and an empty **Tip diameter** (a cylinder at the end of the stock) and "Clamp 3" shows **Min X** to **Max Z** (a box beside the stock); **In use** says "3 fixtures". Step 4 is refused with "Must be above 0." under the row and nothing changes. After step 5 the list is Tailstock 1 and Clamp 2 (the numbers follow the order). After step 6 **In use** says "None". Each of steps 1, 2, 3 (twice), 5 and 6 is one undo step; step 7 takes them back one at a time and a saved file has no `fixtures` line at the end.
- [ ] Pass

### UAT-SET-45 Fixture entries are checked

- **Preconditions:** As UAT-SET-44, with a Tailstock and a Clamp added.
- **Steps:**
  1. Type `-2` in the tailstock's **Tip diameter** and press Enter. Then type `0` and press Enter. Then clear the field and press Enter.
  2. Type `0` in the tailstock's **Diameter** and press Enter.
  3. Type a number in the clamp's **Max Y** that is below its **Min Y**, and press Enter.
  4. Type `abc` in **Min X** and press Enter.
- **Expected:** Step 1: `-2` is refused with "Must not be negative."; `0` is taken (a cone that ends in a point); an empty field is a plain cylinder again. Step 2 is refused with "Must be above 0.". Step 3 is refused with "Each maximum must be above its minimum.". Step 4 is refused and names the text. A refused entry changes nothing, and adds no undo step.
- [ ] Pass

### UAT-SET-46 Inherited fixtures

- **Preconditions:** `flipside` open. Add a chuck and a tailstock to Setup `s1` ("Top"). Select Setup `s2` ("Bottom", based on `s1`).
- **Steps:**
  1. Look at **Fixtures** for `s2`.
  2. Type a new **Length** for the chuck and press Enter.
  3. Click **Use Top's value** under **In use**.
  4. Click **Remove all fixtures**.
  5. Click **Use Top's value** again, then **Make a local copy**.
  6. Select `s1` and look at **Fixtures**.
- **Expected:** Step 1: **In use** says "2 fixtures" with "from Top" under it, the fixtures' sizes are muted, the two fixtures are listed, and the viewport draws them. Step 2 gives `s2` its own list with the new length; "from Top" goes and **Use Top's value** shows. Step 3 brings back the parent's list and "from Top". Step 4 makes `s2` have no fixtures (**In use** says "None", the viewport shows none) while `s1` keeps its two. After step 5 the list is `s2`'s own copy, equal to `s1`'s, and **Make a local copy** is gone. `s1` has no "from" line and no **Make a local copy**.
- [ ] Pass

### UAT-SET-47 A chuck in a 3-axis Setup in the inspector

- **Preconditions:** A copy of `block`. Close the project in FluutCAM. In a text editor add `fixtures = [{ kind = "chuck", diameter = 50, length = 20 }]` to the Setup, and open the project.
- **Steps:**
  1. Select the Setup and look through the inspector. Open the **Add** list of the **Fixtures** group.
  2. Look at the viewport.
  3. Click **Remove** beside "Chuck 1".
- **Expected:** Step 1: the Setup shows the warning that a 3-axis Setup has no rotary axis and that its chuck and tailstock are ignored (`setup.fixtures.ignored`). The group lists the chuck; the **Add** list has Clamp and Vise only. Step 2: the viewport draws no fixture. Step 3: the warning goes.
- [ ] Pass

### UAT-SET-48 Fixtures follow the index angle in the viewport

- **Preconditions:** `flipside` open, Setup `s1` selected, with a clamp added (UAT-SET-44).
- **Steps:**
  1. Note where the clamp box is, then set **Index angle** to `90`.
  2. Set it to `180`, then select `s2`.
- **Expected:** The clamp starts on the +Y side of the stock (at A = 0). At 90 degrees it has turned up to the +Z side, the way the part turned. At 180 degrees it is on the -Y side. `s2` (its angle is 180 degrees, based on `s1`) shows it on the -Y side as well. The chuck and tailstock do not move: they turn about their own axis.
- [ ] Pass

### UAT-SET-49 Drag the index angle dial

- **Preconditions:** `flipside` open, Setup `s1` (index angle 0) selected, the viewport showing the part from above at an angle. The ring round the rotary axis with its marks 0, 90, 180 and 270 is drawn at the start of the stock, and the orange pointer is at the 0 mark.
- **Steps:**
  1. Drag the pointer along the ring to the 90 mark and let go. Look at **Index angle**.
  2. Click **Undo**.
  3. Drag the pointer to about a quarter of the way between the 0 and 90 marks, watching the number beside the pointer. Let go.
  4. Click **Undo**. Drag the pointer past the 180 mark to about 200 degrees and let go.
  5. Click **Undo**. Drag the pointer a little way and back to where it started, and let go.
- **Expected:** While you drag, the pointer follows the cursor round the ring and the angle shows beside it; the part does not turn yet. After step 1 **Index angle** is 90, the part has turned (its +Z side now faces -Y) and the pointer is at the 90 mark. Step 2 returns it to 0 in one undo step. After step 3 the angle is 22.5 rounded to 20 or 25 degrees (a step of 5). After step 4 the angle is about 200, not a negative number. After step 5 nothing changes and there is no new undo step.
- [ ] Pass

### UAT-SET-50 The dial snaps, from any view

- **Preconditions:** As UAT-SET-49.
- **Steps:**
  1. Drag the pointer to near the 180 mark, a little short of it (within 2 degrees), holding Alt, and let go.
  2. Click **Undo**. Drag to about 47 degrees holding Shift, and let go.
  3. Click **Undo**. Orbit the view to look along the rotary axis, and drag the pointer to 270 degrees.
  4. Click **Undo**. Orbit the view so you look at the ring edge on (a line), and drag the pointer along the line.
- **Expected:** Step 1 gives exactly 180 although Alt turns the steps off (the pointer is near a quarter). Step 2 gives 47 (steps of 1 degree). Step 3 gives 270; the pointer follows the cursor as you look straight at the ring. In step 4 the pointer moves up and down the line with the cursor, on one side of the axis at a time, and does not jump to the other side when the cursor crosses the middle of the line; the angle it gives is always a multiple of 5. Each drag is one undo step.
- [ ] Pass

### UAT-SET-51 The dial for a relative angle and its absence elsewhere

- **Preconditions:** A copy of `flipside`. Close the project in FluutCAM. In a text editor change `s2`'s `index_angle` line to `index_angle = { mode = "relative", value = 90 }`, and open the project.
- **Steps:**
  1. Select `s2`. Note **Index angle** and where the pointer is.
  2. Drag the pointer to the 270 mark and let go.
  3. Save the project and look at the `index_angle` line of `s2` in a text editor.
  4. Select `s1` (index angle 0), then a Setup of a 3-axis project and one of a rotary project.
- **Expected:** Step 1: **Index angle** shows 90 and the pointer is at the 90 mark (the angle after adding the parent's 0). After step 2 the pointer is at 270, and the saved line is `index_angle = { mode = "relative", value = -90 }` (270 relative to the parent's 0, written in the range -180 to 180). In step 4 the 3-axis and the rotary Setups draw no ring and no pointer.
- [ ] Pass

### UAT-SET-52 The view cube turns with the view

- **Preconditions:** `block` open, Setup `s1` selected. Do not orbit yet.
- **Steps:**
  1. Look at the cube in the top-right corner of the viewport.
  2. Drag in the viewport (not on the cube) to orbit a little to the left and right, and up and down.
  3. Switch to the other theme with the button in the title bar.
- **Expected:** Step 1: the cube shows the faces **Top**, **Front** and **Right**, the same sides of the block that you see. A house button is at the left of the cube. Step 2: the cube turns with the model all the time. Step 3: the cube is easy to see in both themes, and its labels can be read.
- [ ] Pass

### UAT-SET-53 Click a face of the view cube

- **Preconditions:** As UAT-SET-52.
- **Steps:**
  1. Move the pointer over the middle of the **Front** face of the cube, and wait for the tooltip.
  2. Click it.
  3. Click the band along the top border of the cube's Front face (the edge with Top), then click the middle of **Top**.
  4. Orbit until **Bottom** shows on the cube, and click it.
- **Expected:** Step 1: the middle of the face is orange, the tooltip says "Front", and the pointer is a hand. Step 2: the view turns in a short movement and stops looking straight at the front of the block, toward +Y. The red X arrow of the work zero points right and the blue Z arrow points up. The cube shows only **Front**, upright. The zoom does not change. Step 3: first the view looks down at 45 degrees from the front; then it looks straight down at the block, with the Front side at the bottom of the screen, X to the right and Y up. Step 4: the view looks straight up at the block, with the Front side at the top of the screen.
- [ ] Pass

### UAT-SET-54 Click an edge or a corner of the view cube

- **Preconditions:** As UAT-SET-52.
- **Steps:**
  1. Move the pointer over the vertical edge between **Front** and **Right** on the cube, and click it.
  2. Click the corner of the cube where **Top**, **Front** and **Right** meet.
  3. Orbit to see **Back** and **Left**, and click the corner where **Top**, **Back** and **Left** meet.
- **Expected:** Step 1: before the click, a band on both faces along the edge is orange, and the tooltip says "Front and Right". After the click the view looks horizontally from between the front and the right side, at 45 degrees to each. Step 2: the tooltip says "Top, Front and Right"; the view is isometric: the three faces of the cube look the same size. Step 3: the view is isometric from the back left.
- [ ] Pass

### UAT-SET-55 Drag the view cube and go home

- **Preconditions:** As UAT-SET-52.
- **Steps:**
  1. Drag on the cube to the left and down, and let go.
  2. Zoom in with the mouse wheel and pan with a right drag.
  3. Click the house button at the left of the cube. Wait for the tooltip first.
- **Expected:** Step 1: the view orbits the same way as a drag in the viewport; the cube and the model turn together. Nothing is selected or picked when you let go. Step 3: the tooltip names **Home view**. The view turns back to the first view of the Setup, from the front, right and top, and the whole Setup fits in the viewport, as after a double-click in the viewport.
- [ ] Pass

### UAT-SET-56 A click on the view cube does not pick

- **Preconditions:** `block` open. Click the toolpath "Pocket floor raster" in the Browser.
- **Steps:**
  1. Orbit so a part of the model is behind the cube. Click a face of the cube.
  2. In the toolpath's Geometry tab, click **Pick** for the drive faces, then click a face of the cube. Press Esc.
- **Expected:** Step 1: the view turns, and the toolpath stays selected: the inspector still shows "Pocket floor raster". Step 2: the view turns, and the count of picked faces does not change.

### UAT-SET-57 Group headings and Pick beside its list

- **Preconditions:** A project with `block.step` and a 3-axis Setup, selected. Use the dark theme, then the light theme.
- **Steps:**
  1. Look at the inspector from **Setup** down to **Clearance**.
  2. Look at the **Tool axis (up)** and **X axis** rows.
  3. Change **Kind** to Rotary (on a machine with a rotary axis) and look at the **Orientation** group again.
  4. Hold the pointer on a list whose text ends in "…".
- **Expected:** Each group (Setup, Bodies, Orientation, Stock, Work zero, Clearance and so on) starts with a heading in larger text and a line across the panel. A heading is not in the column of the row names. The lists and boxes of all groups start at the same left edge, and all lists have the same width. The **Pick** button is on the same line as its list, to the right, for **Tool axis (up)**, **X axis**, **Rotary axis** and **A = 0 toward**, and to the right of **All bodies**. The **Pick** buttons line up. After **Pick**, **Done** takes its place on the same line. A long value ends in "…" and its tooltip shows all of it.
- [ ] Pass

### UAT-SET-58 The axis names in the viewport

- **Preconditions:** A project with `block.step` and a 3-axis Setup, selected.
- **Steps:**
  1. Look at the arrows at the work zero.
  2. Zoom in and out with the wheel, and orbit the view.
  3. Change to the light theme and look again.
- **Expected:** The end of the red arrow says X, the green one Y and the blue one Z, in the colour of the arrow. The names stay the same size at every zoom and move with the ends of the arrows. They are easy to read in both themes.

![The handles on the model](images/setup-handles.png)

- [ ] Pass

### UAT-SET-59 Pick a direction on the axis arrows

- **Preconditions:** A project with `block.step` and a 3-axis Setup, selected.
- **Steps:**
  1. Click **Pick** to the right of **X axis**.
  2. Look at the arrows at the work zero. Move the pointer over the solid green arrow, then off it.
  3. Click the dashed green arrow.
  4. Click **Undo**. Click **Pick** to the right of **Tool axis (up)** and click the name "+X" at the end of the solid red arrow.
  5. Click **Undo**. Make a rotary Setup with `shaft.step`, click **Pick** to the right of **Rotary axis** and click an arrow.
- **Expected:** At step 2 there are six arrows: solid +X, +Y and +Z, and dashed -X, -Y and -Z, each with its name. The banner says a face, an edge or an arrow can be clicked. The arrow under the pointer becomes thicker and shows "+Y of the model"; the face under it does not light up. At step 3 the pick ends, **X axis** shows "-Y of the model" and the viewport turns to follow. At step 4 **Tool axis (up)** shows "+X of the model". At step 5 the rotary axis takes the model direction of the arrow. Each click is one undo step, the same as choosing the value in the list.

![Picking a direction on the arrows](images/pick-direction.png)

- [ ] Pass

### UAT-SET-60 Orbit all the way round, over the top

- **Preconditions:** `block` open, Setup `s1` selected. Do not orbit yet.
- **Steps:**
  1. Drag up and down in the viewport (not on the cube), a long way and in one go if you can. Keep going past the point where you look straight down, and on past a full turn.
  2. Stop when the model is upside down, with the cube showing **Bottom**. Look at the back of the model.
  3. With the model still upside down, drag the pointer sideways to the right, then to the left.
  4. Drag down until the model is upright again. Click a face of the cube while the model is upside down.
- **Expected:** Step 1: the view does not stop at straight above or straight below. It goes over the top and on round, as sideways dragging does, and the cube turns with it. Step 2: you see the back of the model, upside down. Step 3: the near side of the model moves with the pointer, the same way as when the model is upright. Step 4: the model comes upright again. Clicking a cube face turns the view in one short movement and ends upright, looking at that face.

### UAT-SET-61 A new rotary axis keeps A = 0 valid

- **Preconditions:** A project with `shaft.step` and a rotary Setup, selected. **A = 0 toward** is "+X of the model".
- **Steps:**
  1. In **Orientation**, choose "+Y of the model" for **Model axis along A (X)**.
  2. Choose "-X of the model" for **Model axis along A (X)**.
  3. Choose "+Z of the model" for **Model axis along A (X)**.
  4. Click **Undo** once, then once more.
- **Expected:** At step 1 **A = 0 toward** keeps "+X of the model", and lists "Default (+Z)" and ±X and ±Z of the model. At step 2 it becomes "Default (+Z)", because +X is now along the axis. At step 3 it becomes "+X of the model", because +Z is along the axis too, and the list offers ±X and ±Y only, with no "Default (+Z)". The orientation shows no finding. The first **Undo** brings back "-X of the model" and "Default (+Z)" together; the second brings back step 1.
- [ ] Pass

### UAT-SET-62 A pick along the rotary axis is refused

- **Preconditions:** A project with `shaft.step` and its rotary Setup, selected (its rotary axis is the round face of the shaft).
- **Steps:**
  1. Click **Pick** to the right of **A = 0 toward** and click the round face of the shaft.
  2. Click the solid blue +Z arrow at the work zero.
  3. Click the dashed green -Y arrow.
- **Expected:** At steps 1 and 2 nothing changes, the pick stays open, and a red line under the banner says the direction lies along the rotary axis. At step 3 the pick ends and **A = 0 toward** shows "-Y of the model". It is one undo step.
- [ ] Pass

### UAT-SET-63 A machine with only a B axis, and a file with A = 0 along the axis

- **Preconditions:** A copy of the `shaft` project. In its `machines/` folder, a copy of its machine file with a new `id`, and with the one `[[axis.rotary]]` changed to `name = "B"` and `parallel_to = "Y"`.
- **Steps:**
  1. In the project file, set the project's `machine` (the line after `units`) to that machine and open the project. Select the Setup.
  2. Set the `machine` back. Set `orientation = { rotary_axis = "+Z", a_zero_toward = "+Z" }` and open the project. Select the Setup.
  3. Choose "+X of the model" for **A = 0 toward**.
- **Expected:** At step 1 the Setup shows a warning under its name: the machine's rotary axis B turns about Y, which is not supported yet. At step 2 the project shows the finding that the A = 0 direction is parallel to the rotary axis, and **A = 0 toward** still shows "+Z of the model". At step 3 the finding goes and the viewport shows the shaft.
- [ ] Pass

### UAT-SET-64 Help beside each Setup setting

- **Preconditions:** A project with `shaft.step` and a rotary Setup, selected.
- **Steps:**
  1. Look at the rows of the inspector.
  2. Hold the pointer on the (i) after **Radius** in the **Stock** group.
  3. Move the pointer away. Click the (i) after **Material**, then move the pointer away.
  4. Click an empty part of the viewport.
  5. Switch to the light theme and repeat step 2.
- **Expected:** Every row has an (i) after its name; a check box row has it after the check box. At step 2 a short text says what the radius is, and ends with "Unit: mm." At step 3 the material text stays open with the pointer away. At step 4 it closes and nothing else changes. At step 5 the (i) and the text are as easy to read as in the dark theme.
- [ ] Pass

### UAT-SET-65 Every inherited row shows its source the same way

- **Preconditions:** `flipside` open. Select Setup `s2` ("Bottom", based on `s1`, "Top").
- **Steps:**
  1. Look at **Kind**, **Material**, **Model axis along A (X)**, **A = 0 toward**, **Location** and the clearance **Radius**.
  2. Choose "-Z of the model" for **A = 0 toward**.
  3. Open the **Model axis along A (X)** list and choose its first entry.
  4. Type 90 for the clearance **Radius** and press Enter. Click **Use Top's value** under it.
  5. Look at **Index angle**.
- **Expected:** At step 1 every list shows "From Top (…)" in muted text with Top's value, for example "From Top (+X of the model)", and the radius is muted with "from Top" under it. At step 2 both orientation rows show values of their own in normal text. At step 3 both are "From Top (…)" again. At step 4 the radius is 90 in normal text with **Use Top's value** under it; the link takes Top's value back, muted. At step 5 the angle (180) is `s2`'s own, with **Use Top's value** under it. Each change is one undo step. Every row keeps its (i).
- [ ] Pass

### UAT-SET-66 Hidden edges stay hidden when zoomed out

- **Preconditions:** A project with a detailed model open, for example a model with many holes, fillets and ribs, and a Setup shown in the viewport.
- **Steps:**
  1. Double-click in the viewport to fit the whole model. Look at the model from above and at an angle.
  2. Scroll the wheel to zoom out until the model is a small part of the viewport. Then zoom out further.
  3. Zoom in a long way, until a single hole or fillet fills the viewport. Orbit over the top to see the back.
  4. At each zoom, look at the edges of curved faces (holes, fillets, cylinders) on the near side. Calculate and simulate a toolpath, and look at the stock box and the toolpaths.
- **Expected:** At every zoom only the edges you can see are drawn. The edges on the far side of the model do not show through its faces, however far you zoom out. The edges of curved faces on the near side are drawn whole, with no gaps, at every zoom. The stock box, the toolpaths and the fixtures draw as before.
- [ ] Pass

### UAT-SET-67 Roll the view with the arrows by the view cube

- **Preconditions:** `block` open, Setup `s1` selected, and the view as when the Setup was first shown.
- **Steps:**
  1. Move the pointer away from the cube, then toward it. Stop just under the cube and wait for the tooltip on the right arrow.
  2. Click the clockwise arrow (the right one). Wait for the turn to end.
  3. Click the anticlockwise arrow (the left one) three times in quick succession.
  4. Click the clockwise arrow until the model is upright again.
  5. Look at the cube and the work zero arrows after step 2.
- **Expected:** Step 1: the two curved arrows show only while the pointer is near the cube; the tooltip says "Roll 90° clockwise" (the left arrow says "Roll 90° anticlockwise"). Step 2: the view turns a quarter turn clockwise in one short movement, about the line of sight. The block stays at the same place on the screen, with the same size; only its turn changes. Step 3: the view turns three quarters anticlockwise (about a half turn from where it was), and the turns run on into each other. Step 4: the block is upright as at the start. Step 5: the cube and the work zero arrows turn with the block (the cube shows the same faces, turned).
- [ ] Pass

### UAT-SET-68 The roll stays through orbit, pan and zoom

- **Preconditions:** As UAT-SET-67, and one roll done with the clockwise arrow.
- **Steps:**
  1. Drag in the viewport to the right, then up. Drag on the cube the same way.
  2. Pan with a right drag, and zoom with the wheel.
  3. Click a face of the cube, for example **Front**.
  4. Click the house button.
  5. Click a face in the viewport to select it.
- **Expected:** Steps 1 and 2: the view does not lose its roll. A drag to the right moves the near side of the model to the right on the screen, as when not rolled. Panning follows the pointer. Step 3: the view turns to look squarely at **Front**, and keeps the roll: the block is still turned a quarter, with the front face square to the screen. Step 4: the view goes home and the roll is cleared, with the block upright. Step 5: the face under the pointer is the one that is selected.
- [ ] Pass

### UAT-SET-69 Roll from the glyphs by the view cube and the context menu

- **Preconditions:** `block` open, Setup `s1` selected.
- **Steps:**
  1. Look under the view cube without moving the pointer near it. Hover the clockwise arrow, then click it.
  2. Right-click in the viewport without dragging. Click **Roll anticlockwise**.
  3. Look through every stage of the ribbon for roll buttons.
  4. Close the project, or start without one.
- **Expected:** Step 1: both curved arrows are drawn all the time, the tooltip says "Roll 90° clockwise", and the view turns a quarter turn clockwise. Step 2: the context menu has **Roll clockwise** and **Roll anticlockwise**, and the second turns the view back. A right drag still pans and does not open the menu. Step 3: no stage has a View group or roll buttons. Step 4: with no project open there is no cube and no arrows.
- [ ] Pass

### UAT-SET-70 New Setup based on: choose the kind

- **Preconditions:** `flipside` open: "Top" (indexed) and "Bottom" (based on Top).
- **Steps:**
  1. Select "Top". In the **Setup** stage click **New Setup based on selected**. Hold the pointer on **Rotary Setup**, then click it.
  2. Right-click "Top" in the Browser and point at **New Setup based on this**. Choose **Indexed Setup**.
  3. Select "Top". Click **⋯** at the right of its name in the inspector, choose **New Setup based on selected** and then **Indexed Setup**.
  4. Open the `block` project. Select its Setup and click **New Setup based on selected**.
- **Expected:** Steps 1 to 3: each menu lists **Rotary Setup** and **Indexed Setup** and no 3-axis Setup; the tooltip at step 1 says "New Rotary Setup based on Top". Each adds a Setup based on Top, of the kind chosen, selected in the Browser, in one undo step. Its **Based on** row says "Top". Step 4: the menu lists only **3-axis Setup**.
- [ ] Pass

### UAT-SET-71 Detach a Setup from its parent

- **Preconditions:** `flipside` open. Select "Bottom".
- **Steps:**
  1. Look at the **Based on** row at the top of the inspector, and at **Material**, **Model axis along A (X)** and the stock.
  2. Open the **Based on** list and choose **None**.
  3. Look at the same rows again, and at the viewport.
  4. Undo.
- **Expected:** Step 1: **Based on** shows "Top", its list has **None** and **Top**, and the other rows show "From Top (…)". Step 3: **Based on** shows **None**. Material, orientation, work zero and index angle have the same values as before, now in normal text with no "From Top" and no **Use Top's value**. The stock is the block Top had, as its own stock, not "Material left by Top". The viewport does not move. Step 4: one undo brings back "Top" and the inherited rows.
- [ ] Pass

### UAT-SET-72 Base a Setup on an earlier one

- **Preconditions:** A project on **Generic router with rotary axis** with `shaft.step` imported, and **New Rotary Setup** clicked twice: "Setup 1" and "Setup 2", neither based on the other.
- **Steps:**
  1. Look at the status bar, just after adding "Setup 2".
  2. Select "Setup 2". Open the **Based on** list.
  3. Choose "Setup 1".
  4. Change **Material** of "Setup 1".
- **Expected:** Step 1: the status bar says "Added Setup 2. To share the frame of Setup 1, choose Setup 1 in Based on, at the top of the inspector." Step 2: the list has **None** and "Setup 1". Step 3: **Based on** shows "Setup 1"; each row whose value is the same as Setup 1's now shows "From Setup 1 (…)" muted, and the rest keep their values in normal text. Nothing in the viewport moves. It is one undo step. Step 4: the material of "Setup 2" follows.
- [ ] Pass

### UAT-SET-73 Base on and Detach from the ribbon and the context menu

- **Preconditions:** `flipside` open.
- **Steps:**
  1. Select "Top". In the **Setup** stage look at the **Based on** group: **Base on…** and **Detach from parent**.
  2. Select "Bottom". Click **Base on…**.
  3. Click **Detach from parent**.
  4. Right-click "Bottom" in the Browser. Point at **Base on…** and choose **Top**.
  5. Right-click "Top" in the Browser.
- **Expected:** Step 1: both are greyed out: Top has nothing before it and no parent. Step 2: the menu lists **Top**, ticked and greyed out, since it is already the parent. Step 3: Bottom is detached, as in UAT-SET-71. Step 4: Bottom is based on Top again: its values equal to Top's are inherited. Step 5: the menu has **New Setup based on this**, **Base on…** and **Detach from parent**, the last two greyed out. The commands have the same names in the ribbon, the menu and the inspector, and each is one undo step.
- [ ] Pass

### UAT-SET-74 A 3-axis Setup is not offered a rotary parent

- **Preconditions:** `flipside` open. Click **New 3-axis Setup**.
- **Steps:**
  1. Look at the status bar.
  2. Open the **Based on** list of the new Setup. Right-click it and point at **Base on…**.
- **Expected:** Step 1: the status bar says "Added Setup 3" and nothing about sharing a frame. Step 2: the list has only **None**, and **Base on…** is greyed out: a 3-axis Setup cannot be based on an indexed one.
- [ ] Pass

### UAT-SET-75 A Setup's context menu has the ribbon's commands

- **Preconditions:** `flipside` open, with a toolpath in "Top".
- **Steps:**
  1. Right-click "Top" in the Browser. Read the menu.
  2. Point at **Add toolpath** and choose a gallery, then a type.
  3. Right-click "Top" and choose **Stock**.
  4. Right-click "Top". Hover **Move up** and **Detach from parent**.
  5. In the Setup stage of the ribbon with "Top" selected, compare each name with the menu.
- **Expected:** Step 1: the menu has, in groups: **Add toolpath**, **Calculate selected**, **Simulate**; **Stock**, **Work zero**, **Add fixture**, **Edit machine…**; **New Setup based on selected**, **Base on…**, **Detach from parent**; **Rename**, **Move up**, **Move down**; **Delete**. Step 2: the galleries are 2D, Holes, 3D and Utility (no Rotary for a 3-axis Setup), and the toolpath is added to "Top" and selected. Step 3: the inspector shows the Setup with the Stock group outlined. Step 4: the greyed-out entries say why in their tooltips ("It is the first in its list.", "This Setup is not based on another."). Step 5: every command has the same name, tooltip text and enabled state in the ribbon and the menu.
- [ ] Pass

### UAT-SET-76 Right-click in the viewport

- **Preconditions:** `block` open and calculated.
- **Steps:**
  1. Right-click a face of the model.
  2. Right-click a toolpath line.
  3. Right-click empty space.
  4. Drag with the right button.
- **Expected:** Step 1: the face is selected and the menu has **Add toolpath**, **Calculate selected**, **Simulate**, **Stock**, **Work zero**, **Add fixture** and the two roll commands. Step 2: the toolpath is selected and the menu has its commands (**Calculate selected**, **Simulate**, **Rename**, **Duplicate**, **Disable**, **Move up**, **Move down**, **Delete**) and the roll commands. Step 3: the selection stays and the menu has **Add toolpath**, **Calculate all**, **Simulate**, **Post**, **Stock**, **Work zero** and the roll commands. Step 4: the view pans and no menu opens.
- [ ] Pass

### UAT-SET-77 The inspector offers the commands of the selection

- **Preconditions:** `block` open.
- **Steps:**
  1. Select "Top". Look under the heading of the inspector, then click **⋯** at the right of the name.
  2. Right-click "Top" in the Browser and compare the two menus.
  3. Do the same with a toolpath.
  4. Click a face in the viewport and click **⋯**.
  5. In the toolpath's menu **⋯** choose **Disable**, then **Duplicate**, then **Delete**. Undo each.
- **Expected:** Step 1: no command buttons under the name: the settings start there. Step 2: both menus have the same entries, groups and separators, in the same order, and the same entries are greyed out, each saying why when you hold the pointer on it. Step 3: the same. Step 4: **Add toolpath**, **Calculate selected**, **Simulate** and the other commands of a face. Step 5: each does what the same command does in the ribbon and the context menu, as one undo step; **Disable** becomes **Enable**.
- [ ] Pass

### UAT-SET-78 The work offset list follows the post

- **Preconditions:** `block` open.
- **Steps:**
  1. In the Post stage, choose `fluut/linuxcnc`. Select "Top" and open its **Work offset** list.
  2. Choose `G59.1`.
  3. In the Post stage, choose `fluut/grbl`. Select "Top" again and look at the inspector, then open the **Work offset** list.
  4. Click **Post**.
  5. Choose `G55` in the list.
- **Expected:** Step 1: the list holds `G54` to `G59` and `G59.1` to `G59.3`. Step 2: the row shows `G59.1`, and there is no note about it. Step 3: the inspector shows the warning "The post fluut/grbl cannot write the work offset G59.1: posting with it is refused. Choose one of the post's offsets: G54, G55, G56, G57, G58, G59."; the list holds `G54` to `G59`, then `G59.1`, the Setup's own value. Step 4: no file is written, and the status bar says the work offset "G59.1" is not one this post can write. Step 5: the warning goes, and posting writes `G55` after `(Top)`.
- [ ] Pass

### UAT-SET-79 Duplicate a Setup

- **Preconditions:** `block` open and calculated.
- **Steps:**
  1. Right-click "Top" and choose **New Setup based on selected**, then **3-axis**.
  2. Right-click "Top" and choose **Duplicate**.
  3. Select "Top" and choose **Duplicate** in the menu **⋯** of the inspector.
  4. Press **Ctrl+Z** once.
- **Expected:** Step 2: "Top copy" is right after "Top", selected, with the same settings and toolpaths in the same order. The Setup from step 1 is still based on "Top", and the toolpaths of "Top" stay calculated. Step 3: the new copy is "Top copy 2". Step 4: "Top copy 2" goes.
- [ ] Pass

### UAT-SET-80 A Setup a quarter turn on does not rough the cut faces again

- **Preconditions:** A copy of `flipside` open.
- **Steps:**
  1. In Setup "Top" add a **3D pocket** toolpath with the 6 mm flat tool and **Stock to leave** `0.5`.
  2. Right-click "Top" and choose **New Setup based on selected**, then **Indexed**. Set its **Index angle** to `90` and its stock to "Material left by Top".
  3. In the new Setup add a **3D pocket** with the 6 mm flat tool, **Rest from** `previous` and **Stock to leave** `0.5`. Click **Calculate all**.
  4. Select the new toolpath and look at it from the side the new Setup cuts.
  5. Set the new toolpath's **Rest from** to `off` and calculate it again, then set it back to `previous`.
  6. Select "Top" and click **Simulate**, then select the new Setup and click **Simulate**.
- **Expected:** Step 4: the toolpath has no pass over the long side face of the part, which the roughing in "Top" already cut to 0.5 mm; it cuts only a few short passes where material is really left. Step 5: with **Rest from** `off` it roughs the whole side, many times longer. Step 6: the new Setup's simulation starts from the stock "Top" left (no "full stock" warning), and the Findings list has no "Rapid through stock".
- [ ] Pass

### UAT-SET-81 Changing the parent puts the carried stock out of date

- **Preconditions:** UAT-SET-80 done, everything calculated.
- **Steps:**
  1. Select "Top" and change its **Index angle** to `30`.
  2. Look at the toolpath icons of the new Setup.
  3. Click **Undo**.
  4. Change the **Stock to leave** of the 3D pocket in "Top" to `1`, then select the new Setup's toolpath and click **Calculate selected**.
  5. Set that **Stock to leave** back to `0.5` and calculate all. Change the **Machining tolerance** of the 3D pocket in "Top" to `0.05`, look at the new Setup's toolpath icon, and calculate all.
- **Expected:** Step 2: the new Setup's 3D pocket is out of date (amber), because the stock it starts from turns with "Top". Step 3: it is up to date again. Step 4: the 3D pocket in "Top" is calculated first, then the new Setup's toolpath. Step 5: the new Setup's toolpath goes out of date, and once calculated it still has no pass over the long side face at the level "Top" cut it to.
- [ ] Pass

### UAT-SET-82 A Setup based on another uses its material and kind

- **Preconditions:** A copy of the `flipside` folder.
- **Steps:**
  1. Open `flipside/flipside.fluut`.
  2. Look at the Browser: the small text beside "Top" and "Bottom".
  3. Select "Bottom pocket" and look at its **Passes** and **Tool** settings and at the Messages panel.
- **Expected:** Step 2: both Setups show "indexed". Step 3: "Bottom" sets no material of its own and takes "MDF" from "Top"; the step-over, step-down, spindle speed and feeds show the 6 mm flat tool's MDF values, and there is no "has no value" or "no preset" error for any toolpath.
- [ ] Pass

### UAT-SET-83 Save a Setup as a template and make a Setup from it

- **Preconditions:** A copy of the `flipside` folder open, with a user folder.
- **Steps:**
  1. Select "Top". In the Setup stage click **Save as template**.
  2. Type the name `Top job`, leave **The project** chosen and click **Save template**, then **Close**.
  3. Open the file `templates/top-job.template.toml` beside the project in a text editor.
  4. Click **New from template**, choose "Top job" in the list and read its details.
  5. Click **Make Setup**.
  6. Click **Undo**.
- **Expected:** Step 1: a window asks for the template name and the folder; **The user folder** can be chosen. Step 2: the window says "Saved Top job as user/top-job in templates/top-job.template.toml". Step 3: the file names the kind `setup`, the Setup's settings and its two toolpaths with their types and tool; it has no `geometry`, no picked faces or edges and no `based_on`. Step 4: the list shows "Top job" as a Setup template, "user/top-job@1.0 · Project", and the details give the file. Step 5: the window closes and a new Setup "Top job" is selected, last in the Browser, with the toolpaths "Top pocket" and "Window, top half" and no picked faces. Step 6: the new Setup and its toolpaths go together.
- [ ] Pass

### UAT-SET-84 Save a toolpath as a template and add it to another Setup

- **Preconditions:** A copy of the `flipside` folder open.
- **Steps:**
  1. Select "Window, top half" and open its right-click menu. Choose **Save as template**.
  2. Name it `Window pocket` and save it in **The project**.
  3. Select the Setup "Bottom". Choose **New from template** in the menu **⋯** of the inspector.
  4. Choose "Window pocket", read the list entry, and click **Add toolpath**.
  5. Select the new toolpath and look at its settings and its **Tool** row.
  6. Click **Undo**.
- **Expected:** Step 1: the menu has **New from template** and **Save as template**, as do the ribbon and the inspector. Step 4: the list shows "Toolpath template: 2D pocket" and the window closes when you click. Step 5: a toolpath "Window pocket" is last in "Bottom", with the heights and passes of the original, no picked edges (it asks for a selection) and the default tool of its type. Step 6: the toolpath goes.
- [ ] Pass

### UAT-SET-85 Templates in the user folder and in the project

- **Preconditions:** A copy of the `flipside` folder open, with a user folder.
- **Steps:**
  1. Select a toolpath, click **Save as template**, name it `Shared pocket`, choose **The user folder** and save.
  2. Close the project, open another project (or a copy of `flipside`) and click **New from template**.
  3. Save a template named `Shared pocket` in **The project** of the second project, then open the list again.
  4. In the first project's folder, break the file `templates/top-job.template.toml` by deleting its `kind` line, and reopen the project.
- **Expected:** Step 1: the file is in the `templates` folder of the user folder. Step 2: "Shared pocket" is listed as "User folder", with its whole path in the details. Step 3: the second template gets the id `user/shared-pocket-2`, since the first one exists; both are listed with their layers. Step 4: the broken template stays in the list as "Does not load", with the reason in red, and its **Add toolpath** and **Make Setup** buttons are greyed out.
- [ ] Pass

### UAT-SET-86 A Setup at 45 degrees cuts only what is left

- **Preconditions:** A copy of `flipside` open.
- **Steps:**
  1. In Setup "Top" add a **3D pocket** toolpath with the 6 mm flat tool and **Stock to leave** `0.5`.
  2. Right-click "Top" and choose **New Setup based on selected**, then **Indexed**. Set its **Index angle** to `45` and its stock to "Material left by Top".
  3. In the new Setup add a **3D pocket** with the 6 mm flat tool, **Rest from** `previous` and **Stock to leave** `0.5`. Click **Calculate all**.
  4. Look at the new toolpath from the side the new Setup cuts.
  5. Set its **Rest from** to `off` and calculate it again, then set it back to `previous`.
  6. Change the index angle to `30` and click **Calculate all**.
- **Expected:** Step 4: the toolpath cuts mainly where "Top" could not reach, and it does not go again over the faces and the pocket that "Top" roughed. Step 5: with **Rest from** `off` it is many times longer. Step 6: the toolpath is calculated again for the new angle and is again much shorter than one with **Rest from** `off`.
- [ ] Pass

### UAT-SET-90 Add a vise to a 3-axis Setup

- **Preconditions:** A copy of `block` open, its Setup selected.
- **Steps:**
  1. On the Setup tab of the ribbon click **Add fixture**, then **Add vise**.
  2. Look at the viewport and at the **Fixtures** group of the inspector.
  3. Type `4` in **Holds** and press Enter. Choose Along X in **Opens**.
  4. Type `100` in **Opening** and press Enter. Then clear the field and press Enter.
  5. Change the **Margin X** of the stock to `15`.
  6. Type `0` in **Jaw height** and press Enter.
  7. Click **Undo** until the fixture is gone.
- **Expected:** Step 1: the menu has Add clamp and Add vise, not a chuck or a tailstock. Step 2: two blue boxes stand against two opposite sides of the stock; their top is above the bottom of the stock. The inspector shows "Vise 1" with **Opens**, **Opening** (empty), **Jaw width**, **Jaw height**, **Jaw thickness** and **Holds**, and no **Turns with A**. Step 3: the tops go down to 4 mm above the bottom of the stock, then the jaws stand on the X sides. Step 4: the jaws are 100 mm apart, then touch the stock again. Step 5: the jaws move out with the stock. Step 6 is refused with "Must be above 0.". Each change is one undo step.
- [ ] Pass

### UAT-SET-91 Add fixture from every place

- **Preconditions:** Copies of `block` and `flipside`.
- **Steps:**
  1. In `block`, right-click the Setup in the Browser and look at **Add fixture**. Right-click an empty place in the viewport and do the same. Click **⋯** in the Setup's inspector and look at **Add fixture**.
  2. Press Ctrl+K and type `add vise`. Press Enter.
  3. Start **Calculate all** and, while it runs, choose **Add fixture**, **Add clamp**.
  4. Open `flipside`, select "Top" and open **Add fixture**.
- **Expected:** Step 1: **Add fixture** is in all three, with Add clamp and Add vise. Step 2 adds a vise and shows it in the inspector. Step 3: the clamp is added and is still there when the calculation has ended. Step 4: the menu also has Add chuck and Add tailstock.
- [ ] Pass

### UAT-SET-92 A fixture that stands on the table

- **Preconditions:** A copy of `flipside` open. "Bottom" is based on "Top" and turned by 180 degrees.
- **Steps:**
  1. Add a clamp to "Top". Look at it in "Top" and in "Bottom".
  2. In "Top" switch **Turns with A** off. Look at both Setups again.
  3. Remove the clamp and add a vise to "Top". Look at **Turns with A** and at both Setups.
  4. Close the project after saving it and look at the `fixtures` line in the file.
- **Expected:** Step 1: **Turns with A** is on. The clamp is on the +Y side in "Top" and on the -Y side in "Bottom". Step 2: it is on the +Y side in both. Step 3: the switch is off, and in both Setups the jaws hold the lower part of the stock as it lies there. Step 4: the vise has `turns = false`.
- [ ] Pass

### UAT-SET-93 The turn rises over a fixture on the table

- **Preconditions:** A copy of `flipside`, closed in FluutCAM. Add `fixtures = [{ kind = "clamp", min = [0, 60, -30], max = [90, 80, 70], turns = false }]` under the `zero` line of Setup `s1`.
- **Steps:**
  1. Open it, calculate all and post as in UAT-SET-34. Read the line above `G0 A180`.
- **Expected:** The line is `G0 Z80`: the top of the clamp, 70, plus the 10 mm clearance offset. Both Setups' toolpaths have the warning that the clearance height is not above the fixtures.
- [ ] Pass

### UAT-SET-95 A vise that the part turns over in

- **Preconditions:** A copy of `flipside` open, with no fixtures. "Bottom" is based on "Top" and turned by 180 degrees.
- **Steps:**
  1. Add a vise to "Top", with **Turns with A** off and **Opens** set to Y. Calculate all, and read the warnings of the toolpaths of both Setups.
  2. Post both Setups in one program, as in UAT-SET-34.
  3. Add a **Manual NC** toolpath of the kind **Stop** at the end of "Top" and one at the start of "Bottom". Calculate and post again.
  4. Read the program between the two Setups.
- **Expected:** Step 1: "Top" has no message about the vise. The first toolpath of "Bottom" has the warning "the part turns into the vise on the table: the stock meets it at A …, at (…) on the turn from A 0 to A 180 before Setup `s2`", with the two stops to add (`setup.fixtures.turn`). Step 2: the post stops with the same message as an error. Step 3: the message is gone and the program is made. Step 4: it stops (`M0`) after the last toolpath of "Top", the tool rises, `G0 A180` turns the part, and it stops again before the first toolpath of "Bottom".
- [ ] Pass

### UAT-SET-96 From one 3-axis Setup to the next over a clamp

- **Preconditions:** A copy of `holes`, closed in FluutCAM. In its project file, take the toolpath `t2` ("Drill 5 mm") out of the Setup and put it in a second Setup after it: `[[setup]]`, `id = "s2"`, `name = "Second"`, `based_on = "s1"`, then the toolpath. Add `fixtures = [{ kind = "clamp", min = [35, 10, -5], max = [45, 18, 30] }]` under the `kind` line of the first Setup, and `fixtures = []` under `based_on` in the second. In the machine file, write `homed = true` above the first table.
- **Steps:**
  1. Open it, calculate all, and read the warnings of "Drill 5 mm".
  2. Post both Setups, and read the program from the end of "Bore 22 mm" to the first hole of "Drill 5 mm".
  3. Set `work_offset = "G55"` in the second Setup, and do step 2 again.
  4. Take the clamp out, and do step 2 again.
- **Expected:** Step 1: a warning that the fixtures change and the program does not stop, "only in Setup `s1`: clamp" (`setup.fixtures.change`). Step 2: the tool is at Z 31 or more before the tool change. After it come `G53 G0 Z0`, `G0 X15 Y15` without a Z, and then one straight down. Step 3: `G53 G0 Z0` comes before `G55` and again after the tool change; then `G0 X15 Y15` without a Z, then a `G0 Z`. Step 4: `G53 G0 Z0` only after the tool change, then `G0 X15 Y15` and `G0 Z10`.
- [ ] Pass

### UAT-SET-100 A program deeper than the Z travel is not posted

- **Preconditions:** A copy of `block` open. In **Machines**, a copy of the generic 3-axis router, chosen as the project's machine.
- **Steps:**
  1. Set **Z travel** to -150 and 0, **Calculate** all, read the warnings, and post.
  2. Set **Z travel** to -20 and 0, save the machine, calculate all and post.
  3. Empty both **Z travel** fields, save, calculate all and post.
- **Expected:** Step 1: no message about the travel, and the program is made. Step 2: the post stops with "Setup `Top`: tool `flat-6` goes from Z … (toolpath `…`) to Z … (…)", the travel of 20.000 mm, and what to change (`setup.travel.span`); no file is written. Step 3: the program is made, with no message about the travel.
- [ ] Pass

### UAT-SET-101 A program that takes most of the Z travel names what to check

- **Preconditions:** As UAT-SET-100. Note the lowest and the highest `Z` of the program of step 1 there.
- **Steps:**
  1. Set **Z travel** so that it is about one and a half times the distance between those two, with 0 as its top. Save, calculate all and read the warnings.
  2. Post.
  3. On a machine, or a simulator of the controller: set the work zero, touch it with the tool tip and compare the machine Z with the two numbers in the message.
- **Expected:** Step 1: the first toolpath has a warning, "work offset G54 (Setup `Top`): Z goes from … to …", with "machine Z must read from A to B" (`setup.travel.zero`). A is the lower end of the travel less the lowest Z of the program, B the upper end less the highest. Step 2: the program is made. Step 3: with the reading between A and B no move of the program leaves the travel.
- [ ] Pass

### UAT-SET-102 The rotary axis, the travel and the index angle

- **Preconditions:** A copy of `flipside`, closed in FluutCAM. In `machines/router-4x.machine.toml` add `[travel]` with `y = [0, 400]` and set the `centre` of the axis to `[0, 500, 0]`.
- **Steps:**
  1. Open the project, calculate all and post.
  2. Set `centre = [0, 200, 0]`, and set the axis to `continuous = false` with `limits_deg = [-90, 90]`. Open and post again.
  3. Set `limits_deg = [-200, 200]` and add `z = [-90, 200]` to `[travel]`, with `centre = [0, 200, -100]`. Give the tool `overall_length = 5` in `tools/shop.toml`. Post.
- **Expected:** Step 1: the post stops: the Setup goes to a Y from the rotary axis which stands at machine Y 500.000, outside 0.000 to 400.000 (`setup.travel.outside`). Step 2: it stops: "Setup `Bottom` turns A to 180°, beyond the limits of the axis, -90° to 90°" (`setup.travel.angle`). Step 3: it stops: a toolpath takes the spindle below the Z travel even with the whole length of the tool (`setup.travel.outside`).
- [ ] Pass

### UAT-SET-103 A second rotary axis listed first changes nothing about A

- **Preconditions:** A copy of `flipside`, closed in FluutCAM. In `machines/router-4x.machine.toml` add `[travel]` with `z = [-200, 80]`. Before the `[[axis.rotary]]` table of A add a second one: `name = "B"`, `parallel_to = "Y"`, `centre = [0, 0, -100]`. Give the tool `overall_length = 60` and `holder = { diameter = 20, length = 40 }` in `tools/shop.toml`.
- **Steps:**
  1. Open the project, calculate all and post.
  2. Set the travel to `z = [-200, 150]` and the `centre` of B to `[0, 0, 100]`. Open and post again.
- **Expected:** Step 1: the post stops: "A turns with the tool tip at Z 41.321 … the machine's Z travel ends at Z 80.000" (`setup.clearance.index_travel`). Step 2: the program is made. The B axis, which does not turn the part, makes no difference.
- [ ] Pass

### UAT-SET-104 A part turned over by hand needs a stop

- **Preconditions:** A copy of `block` in a work folder, open in the window.
- **Steps:**
  1. Select the Setup **Top** and click **New Setup based on selected**, **3-axis Setup**. Set its tool axis to **-Z**, and add a **2D contour** toolpath round the outside of the part.
  2. Select the new toolpath, then click **Post**. Run `fluut post` on the saved project.
  3. Add a **Manual NC** toolpath of the kind **Optional stop** at the end of **Top** and post. Then change its kind to **Stop** and post.
  4. Set the tool axis of the second Setup back to **+Z**, delete the stop and post.
- **Expected:** Step 2: the contour has the warning `setup.part.turned`, which names both Setups and says which toolpath to add. **Post** and `fluut post` write no program and give the same text as an error. Step 3: the optional stop changes nothing. With the stop the warning is gone, and the program has an `M0` after the last move of the first Setup. Step 4: the program is written with no stop and no warning.
- [ ] Pass

### UAT-SET-105 Two work zeros in one work offset need a stop

- **Preconditions:** A copy of `holes` in a work folder, open in the window.
- **Steps:**
  1. Select the Setup **Top** and click **New Setup based on selected**, **3-axis Setup**. Set its zero to the back right corner of the stock top, and copy the toolpath **Drill 5 mm** into it.
  2. Select the new toolpath, then click **Post**. Run `fluut post` on the saved project.
  3. Set the work offset of the second Setup to `G55` and post.
  4. Set it back to `G54`, add a **Manual NC** toolpath of the kind **Stop** at the end of **Top**, and post.
  5. Delete the stop, set the zero of the second Setup back to the front left corner, and post.
- **Expected:** Step 2: the toolpath has the warning `setup.zero.shared_offset`, which names both Setups and `G54` and says what to do. **Post** and `fluut post` write no program and give the same text as an error. Step 3: the warning is gone and the program is written. Step 4: the program is written. Before the `M0` it switches the spindle off and has the comment `Set the work zero of G54 for` with the name of the second Setup. Step 5: the program is written with no stop, no such comment and no warning.
- [ ] Pass

### UAT-SET-106 No message says where the rotary axis stands when nobody entered it

- **Preconditions:** A copy of `flipside`, open in FluutCAM, with `overall_length = 60` for the tool in `tools/shop.toml`.
- **Steps:**
  1. In the Machines window make a copy of "Generic router with rotary axis" and choose it in **Project machine**. Calculate all and post. Note the lowest and the highest `Z` of the program.
  2. Set **Z travel** of the copy so that it is about one and a half times the distance between those two, with 0 as its top. Save, calculate all, read the messages and post.
  3. Set the min of **Z travel** to `-20`, save and post.
- **Expected:** Step 1: the program is made, and no message says where the axis stands. Step 2: a warning `setup.travel.zero` gives two numbers for the machine Z at the work zero, and says that the zero is on the rotary axis and that you can enter its position under **Centre**. No message says that the axis "stands at" a place, and the program is made. Step 3: the post stops with `setup.travel.span`, which does not say where the axis stands either.
- [ ] Pass

### UAT-SET-107 A measured position is checked, and the message says where it comes from

- **Preconditions:** UAT-SET-106 done.
- **Steps:**
  1. Set **Z travel** of the copy to `-300` and `0`, and **Z** of **Centre** to `-100`. Save and post.
  2. Set **Z** of **Centre** to `-200`, save and post. Keep the program.
  3. Empty **Z** of **Centre**, save and post. Compare the program with the one of step 2.
- **Expected:** Step 1: the post stops with `setup.clearance.index_travel`: A turns with the spindle too high. The message says that the rotary axis stands at machine Z -100.000, that this comes from the field Centre of your machine, and that the spindle would reach the top of its travel. Step 2: the program is made. Step 3: the program is made and is the same in every line but the date and the time.
- [ ] Pass

### UAT-SET-108 A new Sheet asks for its size

- **Preconditions:** A new project in millimetres, with no model.
- **Steps:**
  1. Open the **Setup** stage and click **New Sheet**.
  2. In the inspector type `600` in **Width (X)**, then `12` in **Thickness (Z)**.
  3. Type `0` in **Length (Y)**.
  4. Type `400` in **Length (Y)**.
  5. Click **Undo** once, then **Redo**.
- **Expected:** Step 1: a Setup of the kind Sheet is added and selected. The group **Sheet** is marked, its three sizes are empty and **Allowed into the table** is 0. The error `setup.sheet.size` and the text in the viewport name width, length and thickness. Step 2: after each number the message names only what is still missing. Step 3: "Must be above 0." under the field, and nothing changes. Step 4: the error and the text are gone, and the viewport shows a sheet of 600 x 400 x 12 mm. Step 5: only the length goes and comes back.
- [ ] Pass

### UAT-SET-109 New Sheet is where the other kinds are

- **Preconditions:** `block` open.
- **Steps:**
  1. Right-click **Model** in the Browser and open **New Setup**.
  2. Right-click the background of the viewport and open **New Setup**. Choose **New Sheet**.
  3. Press Ctrl+K (Cmd+K on macOS), type `new sheet` and press Enter.
  4. Select a Sheet and open **New Setup based on selected**. Then select **Top** and open it again.
- **Expected:** Steps 1 and 2: the menu has **New 3-axis Setup**, **New Rotary Setup**, **New Indexed Setup** and **New Sheet**. Steps 2 and 3: each adds one Sheet, which is one undo step. Step 4: a Sheet offers only **Sheet**, a 3-axis Setup only **3-axis Setup**.
- [ ] Pass

### UAT-SET-110 The nine places of the work zero, on the top or on the table

- **Preconditions:** A copy of `sheet`, open in the window, with the Setup **Front** selected.
- **Steps:**
  1. Click **Work zero** in the ribbon. Click each of the nine places on the small picture, and look at the zero mark in the viewport.
  2. Choose **Front left corner**. Switch **Z zero** between **Top of the sheet** and **Table**. Look at the zero mark and at the row **Front** in the Browser.
  3. With **Table** chosen, click **Calculate all**, post, and read the head of the program.
  4. Choose **Top of the sheet**, calculate and post again.
- **Expected:** Step 1: the name of the place is under the picture, and the axes in the viewport move there. Step 2: the mark and the Browser row say **Z0 top** or **Z0 table**, and the axes move by the thickness of the sheet. The drawing stays on the sheet. Step 3: the head says that Z0 is the table. Step 4: it says that Z0 is the TOP of the sheet, and each Z of the program is 6 mm lower than in step 3.
- [ ] Pass

### UAT-SET-111 The allowed depth into the table

- **Preconditions:** A copy of `sheet`, open in the window. The toolpath **Cut out** goes 0.2 mm below the sheet.
- **Steps:**
  1. Select the Setup **Front**, set **Allowed into the table** to `0`, and click **Calculate all**. Try to post.
  2. Set it to `0.2`, calculate and post.
  3. Type `-1`.
- **Expected:** Step 1: **Cut out** has the error `cam.sheet.below_limit`, and no program is written. Step 2: it has the warning `cam.sheet.cuts_table`, and the program is written. Step 3: "Must not be negative." under the field, and nothing changes.
- [ ] Pass

### UAT-SET-112 Clamps on a Sheet

- **Preconditions:** A copy of `sheet`, open in the window, with the Setup **Front** selected.
- **Steps:**
  1. Click **Add fixture** in the ribbon.
  2. Choose **Clamp**. Note its six numbers and where it is on the sheet in the viewport.
  3. Change the place of the work zero, and its Z.
  4. Remove the clamp and add one again.
- **Expected:** Step 1: only a clamp and a vise are offered. Step 2: the clamp stands at the back edge of the sheet, from the table up to its top. Step 3: the clamp stays where it is on the sheet, and its numbers do not change. Step 4: the new clamp has the numbers of step 2.
- [ ] Pass

### UAT-SET-113 A Sheet based on a Sheet

- **Preconditions:** A copy of `sheet`, open in the window.
- **Steps:**
  1. Select **Front**, click **New Setup based on selected**, **Sheet**.
  2. Change the width of the new Sheet to `100`.
  3. Click **Use Front's value** under the width.
  4. Look at the list **Kind** of both.
- **Expected:** Step 1: the new Sheet shows the size, the zero and the allowed depth of **Front**, muted, with "from Front". Step 2: only the new Sheet changes. Step 3: it has the size of **Front** again. Step 4: the list has only **Sheet**.
- [ ] Pass

### UAT-SET-114 Artwork over the edge

- **Preconditions:** A copy of the reference project `sheet`, closed.
- **Steps:**
  1. In a text editor, change `at` of the `[[setup.artwork]]` table of `a1` (the outline) to `[30, 0]`. Open the project, select the Setup **Front** and look at the Messages tab.
  2. Click **Calculate all**. Look at the messages of **Cut out**, and at its path.
- **Expected:** Step 1: `art.place.outside` says that the outline hangs over the right edge, and by how much. Step 2: `cam.sheet.beyond_edge` says how far the tool cuts past the right edge, which is more by the width of the tool. The path follows the whole outline, also outside the sheet.
- [ ] Pass

### UAT-SET-115 The place of artwork in the inspector

- **Preconditions:** A copy of the reference project `sheet`, opened.
- **Steps:**
  1. Click **Sign** under **Artwork** in the Browser.
  2. Under **Place** type 10 for **X**, `2+3` for **Y** and 90 for **Turn**.
  3. With **Keep proportions** on, type 50 for **Width**. Turn it off and type 20 for **Height**.
  4. Choose the back right corner in the picture of nine places.
  5. Click **Undo** until the sign is back where it was, and count the clicks.
- **Expected:** Step 1: the inspector shows **Settings** with the file, its unit and the size as drawn, then **Place**, then **Used by** with the toolpaths. Step 2: the sign moves and turns to the left at once; **Y** is 5. Step 3: the height follows the first width; the second change leaves the width as it is. Step 4: the back right corner of the sign lies 10 mm to the right and 5 mm to the back of the corner of the sheet. Step 5: one click for each change.
- [ ] Pass

### UAT-SET-116 Centre, turn and mirror

- **Preconditions:** A copy of the reference project `sheet`, opened, with the **Draw** stage open.
- **Steps:**
  1. Select **Sign**. Click **Turn 90°**, then press **M**.
  2. Press **Ctrl+A**, then click **Mirror**.
  3. Undo that. Type 20 for **X** of **Sign**. Select **Sign** and **Holes** with **Shift** and click **Centre on sheet**.
  4. Right-click **Sign** in the Browser, and then the sign in the viewport, and look at both menus.
  5. Select **Sign** alone and click in the field **X** of the inspector. Press **M**, then **Ctrl+A**.
  6. Select the Setup **Front** and hover **Mirror**.
- **Expected:** Step 1: the sign turns a quarter to the left, and then its left and right change places as you see them on the sheet. Step 2: all artwork is selected, and all of it is mirrored; one **Undo** takes that back. Step 3: the two move together: the middle of both is the middle of the sheet, and the sign lies as far from the holes as before the click. Step 4: both menus have **Centre on sheet**, **Turn 90°** and **Mirror** with the same keys as the ribbon, and the inspector has them as buttons. Step 5: nothing is mirrored and the selection stays: the keys go to the field. Step 6: the button is greyed out, and its tooltip says to select artwork first.
- [ ] Pass

### UAT-SET-117 Hidden artwork is still cut

- **Preconditions:** A copy of the reference project `sheet`, opened.
- **Steps:**
  1. Click the eye in front of **Holes** under **Artwork**.
  2. Click **Calculate all**.
  3. Click the eye again.
- **Expected:** Step 1: the holes go out of the viewport, the eye has a line through it, and the row says "still cut". Step 2: the toolpath **Holes** is calculated as before. Step 3: the holes are back.
- [ ] Pass

### UAT-SET-118 Artwork that a toolpath uses is deleted

- **Preconditions:** A copy of the reference project `sheet`, opened and calculated.
- **Steps:**
  1. Select **Sign** under **Artwork** and press **Del**.
  2. Click **Keep**.
  3. Press **Del** again and click **Delete**.
  4. Click **Undo**.
- **Expected:** Step 1: a window names the toolpath **Sign** on **Front**. Nothing has changed yet. Step 2: the artwork is still there. Step 3: the artwork is gone, and the toolpath **Sign** is still there with an error. Step 4: one Undo brings the artwork back, and the toolpath has no error.
- [ ] Pass

### UAT-SET-119 Selecting artwork and curves in the viewport

- **Preconditions:** A copy of the reference project `sheet`, opened, with the **Draw** stage open.
- **Steps:**
  1. Click a line of the sign. Hold **Shift** and click the outline.
  2. Click a line of the sign without **Shift**. Then double-click it.
  3. Click another line of the sign. Hold **Shift** and click the first line.
  4. Press **Esc** two times.
  5. Double-click beside all artwork.
  6. Select the toolpath **Cut out**, open its **Geometry** tab and click **Pick**. Move the pointer over the sign. Click it, then double-click a line of it. Press **Esc** two times.
- **Expected:** Step 1: the whole sign lights up, then the outline too; the Browser and the inspector show the same. Step 2: the double click selects one line, and the name in the viewport says "Sign, one curve". The view does not move. Step 3: the other line is selected, then both. Step 4: the whole sign is selected, then the Sheet. Step 5: the view shows the whole sheet. Step 6: the whole sign lights up under the pointer. The list in the inspector says "Sign, whole artwork", and after the double click "Sign, one curve" with an id. The first **Esc** stays in pick mode, and the second one ends it.
- [ ] Pass

### UAT-SET-120 A Sheet opens flat, and the window keeps the choice

- **Preconditions:** Copies of the reference projects `sheet` and `block`.
- **Steps:**
  1. Start FluutCAM and open the project `sheet`. Click **Front** in the Browser.
  2. Press **D**. Press it again. Click **3D** and then **2D** at the bottom right of the viewport.
  3. Click **3D**. Open the reference project `block`, then `sheet` again.
  4. With **Front** selected look for **2D view** in the **Setup** and **Draw** stages, in the menu of the viewport (right-click beside the sheet), in the inspector and in the command palette (**Ctrl+K**).
  5. Select a 3-axis Setup of `block` and press **D**.
- **Expected:** Step 1: the sheet shows straight from above, X to the right and Y up, and all of it is in view. Step 2: the view changes each time, and the button of the ribbon looks pressed in 2D. Step 3: `block` shows in 3D as always, and the Sheet shows in 3D, as you chose. Step 4: it is in each place, with the key D. Step 5: nothing changes.
- [ ] Pass

### UAT-SET-121 Pan, zoom and turn in the 2D view

- **Preconditions:** A copy of the reference project `sheet`, opened, with the **Draw** stage open.
- **Steps:**
  1. Put the pointer on a corner of the outline and turn the wheel.
  2. Drag with the right button, then with the middle button.
  3. Double-click beside the sheet.
  4. Drag the view cube. Press **D**.
  5. Hold **Shift** and drag with the middle button.
- **Expected:** Step 1: the corner stays under the pointer. Step 2: the sheet follows the pointer and does not turn. Step 3: the whole sheet is in view. Step 4: the view turns and is in 3D; **D** brings the flat view back. Step 5: the view turns and is in 3D.
- [ ] Pass

### UAT-SET-122 The sheet, the rulers, the grid and the work zero

- **Preconditions:** A copy of the reference project `sheet`, opened, with the **Draw** stage open.
- **Steps:**
  1. Look at the sheet, the rulers and the sign of the work zero.
  2. Move the pointer over the sheet and look at the rulers.
  3. Zoom in and out.
  4. Press **G**, and press it again.
  5. Click the unit **mm** on the title bar to change it to **inch**.
  6. Select **Front** and choose **Table** for Z under **Work zero**.
  7. Click **Calculate all**. Then switch to the light theme.
- **Expected:** Step 1: the rulers have 0 at the front left corner of the sheet and 120 at its right edge. The sign of the zero has the words **Z0 top**. Step 2: a mark in each ruler follows the pointer. Step 3: the step of the grid and of the rulers changes to round numbers; the numbers never run into each other. Step 4: the grid goes and comes back. Step 5: the rulers count in inches. Step 6: the words are **Z0 table**, and nothing else moves. Step 7: the toolpaths are over the artwork, and all of it can be read in both themes.
- [ ] Pass

### UAT-SET-123 Artwork past the edge has a hatch

- **Preconditions:** A copy of the reference project `sheet`, opened, with the **Draw** stage open.
- **Steps:**
  1. Drag the sign over the right edge of the sheet, and let go.
  2. Look at the part outside, and at the Messages tab.
  3. Undo.
- **Expected:** Step 1: the part outside gets a hatch already during the drag. Step 2: only the part outside has the hatch, and `art.place.outside` names the edge. Step 3: the hatch is gone.
- [ ] Pass

### UAT-SET-124 Select with a box

- **Preconditions:** A copy of the reference project `sheet`, opened, with the **Draw** stage open.
- **Steps:**
  1. Press on an empty place at the left of the sign and below it. Drag to the right and up until the sign is inside. Let go.
  2. Press at the right of the sign and drag to the left, until the box cuts through the sign.
  3. Hold **Shift** and draw a box round one of the holes and half of the other, from the right to the left.
  4. Double-click a line of the sign, then draw a box round its lower side, to the right.
- **Expected:** Step 1: the box has a full line and says "Fully inside". The sign is selected, and the outline round it is not. Step 2: the box has a dashed line and says "All that it touches". The sign is selected. Step 3: the holes are selected with it. Step 4: only the curve of the sign that is inside the box is selected.
- [ ] Pass

### UAT-SET-125 Move artwork with the mouse

- **Preconditions:** A copy of the reference project `sheet`, opened, with the **Draw** stage open.
- **Steps:**
  1. Press on a line of the sign, which is not selected, and drag it. Look at the inspector before you let go, and after.
  2. Hold **Shift** and drag it again.
  3. Press inside the frame, but not on a line, and drag.
  4. Click **Undo** until the sign is back, and count the clicks.
  5. Click **Calculate all**, then drag the sign.
- **Expected:** Step 1: the sign is selected and goes with the pointer. Two fields at the pointer show **X by** and **Y by**. The numbers in the inspector change when you let go, to the same place. Step 2: it moves along X or along Y only. Step 3: it moves too. Step 4: one click for each drag. Step 5: the old toolpath stays where it was, faded, and the toolpath of the sign is out of date.
- [ ] Pass

### UAT-SET-126 Type exact numbers during a drag

- **Preconditions:** A copy of the reference project `sheet`, opened, with the **Draw** stage open.
- **Steps:**
  1. Drag the sign, and with the button held type `12.5`, press **Tab** and type `-3`. Let go.
  2. Drag it again, type `10/4` and press **Enter**.
  3. Drag it, type `4x` and let go.
  4. Drag it, and press **Esc** before you let go.
  5. During a drag press **D**, **G**, **S** and **M**.
- **Expected:** Step 1: the sign lies exactly 12.5 further in X and 3 lower in Y, and the inspector shows that. Step 2: it moves 2.5 in X. Step 3: the field turns red, nothing changes, and a message says that `4x` is not a number. Step 4: the sign is where it was, and there is nothing to undo from this drag. Step 5: the letters go to the field; no command runs.
- [ ] Pass

### UAT-SET-127 Turn and size with the handles

- **Preconditions:** A copy of the reference project `sheet`, opened, with the **Draw** stage open.
- **Steps:**
  1. Select the sign. Drag the round handle, first without and then with **Shift**.
  2. Drag the handle in the middle of the right side to the right.
  3. Drag a corner. Then drag it with **Shift**.
  4. Turn the sign to 30°, and drag a side and a corner again.
  5. Drag a corner, type `60`, press **Tab** and type `20`. Let go.
  6. Click one handle without moving.
- **Expected:** Step 1: the sign turns about its middle; with **Shift** it stops at 0, 15, 30 degrees and so on. Step 2: only the width changes, and the left side stays. Step 3: the opposite corner stays; with **Shift** the proportions stay. Step 4: the frame lies at 30° too, and the sizes follow its own sides. Step 5: the inspector shows **Width** 60 and **Height** 20. Step 6: the sign stays selected and nothing changes.
- [ ] Pass

### UAT-SET-128 Several artworks go as one

- **Preconditions:** A copy of the reference project `sheet`, opened, with the **Draw** stage open.
- **Steps:**
  1. Select the sign and the holes with **Shift**. Drag them.
  2. Turn them with the round handle and **Shift** by 90°.
  3. Drag a corner.
  4. Undo three times.
  5. Turn the sign alone to 30°, select both again and look at the handles.
- **Expected:** Step 1: one frame is round both, and they keep their places to each other. Step 2: they turn as one about the middle of the frame. Step 3: both get larger together. Step 4: each drag is one step, for both artworks. Step 5: the frame has handles at the corners and the round one, and none at the sides.
- [ ] Pass

### UAT-SET-129 Snap

- **Preconditions:** A copy of the reference project `sheet`, opened, with the **Draw** stage open.
- **Steps:**
  1. Drag the sign until its left side is near the left edge of the sheet.
  2. With the button held, hold **Alt**. Release **Alt**, then let go of the button.
  3. Take hold of a line of the sign a little below its top corner, and drag that corner to the centre of a hole, then to a corner of the outline.
  4. Drag the sign until its middle is level with the middle of the holes.
  5. Zoom in, and drag it slowly over the grid. Press **G** to hide the grid, and do it again.
  6. Press **S** and drag again. Look at **Snap** in the ribbon and beside the 2D and 3D switch.
- **Expected:** Step 1: the side jumps to the edge. A sign and the words "Edge of the sheet" show it. Step 2: with **Alt** the sign goes where the pointer is, and after it to the edge again. **X** in the inspector fits the edge exactly. Step 3: "Centre" and "End" show, each with a sign of its own shape. Step 4: "In line" shows, with a dashed line. Step 5: it goes from line to line with the word "Grid"; without the grid it does not. Step 6: nothing catches, and **Snap** is off in both places.
- [ ] Pass

### UAT-SET-130 Drag while toolpaths are calculated

- **Preconditions:** A copy of the reference project `sheet`, opened, with the **Draw** stage open.
- **Steps:**
  1. Click **Calculate all** and drag the sign at once. Drag it a second time.
  2. Wait until the calculation ends.
- **Expected:** Step 1: the sign stays where you put it, and the second drag starts from there. Step 2: the sign does not jump. The inspector shows the sum of both drags, and there are two steps to undo. (With a small project the calculation can end before you drag. Then use a larger drawing.)
- [ ] Pass

### UAT-SET-131 A large drawing stays quick

- **Preconditions:** A copy of the reference project `sheet`, opened, with the **Draw** stage open.
- **Steps:**
  1. Place a drawing with some thousands of curves on the sheet.
  2. Move the pointer over it, click it and drag it.
- **Expected:** Step 2: the drawing follows the pointer without a delay that you can see, and a click selects at once.
- [ ] Pass

### UAT-SET-140 Draw a rectangle by dragging

- **Preconditions:** A copy of the reference project `sheet`, opened, with the **Draw** stage open.
- **Steps:**
  1. Press **R**. Drag from one point of the sheet to another.
  2. Press **Ctrl+Z**.
- **Expected:** Step 1: a rectangle shows during the drag and is selected when you let go. The inspector has its width and height. Step 2: it is gone, in one step.
- [ ] Pass

### UAT-SET-141 Typed sizes

- **Preconditions:** As UAT-SET-140.
- **Steps:**
  1. Press **C**. Click once on the sheet.
  2. Type `2*20` for the diameter and press **Enter**.
  3. Click again, then press **Esc** twice.
- **Expected:** Step 2: a circle of 40 mm with its centre at the click. Step 3: the first **Esc** closes the small window, the second ends the tool. No further artwork.
- [ ] Pass

### UAT-SET-142 Lines and arcs

- **Preconditions:** As UAT-SET-140.
- **Steps:**
  1. Press **L**. Click three points. Press **A**, click a point beside the path and then the first point.
  2. Draw a second path of two lines and press **Enter**.
- **Expected:** Step 1: a closed path with an arc through the point that you clicked. Step 2: an open path.
- [ ] Pass

### UAT-SET-143 The settings of a shape

- **Preconditions:** A rectangle drawn on the sheet, selected.
- **Steps:**
  1. Choose **Round** for the corners.
  2. Type `1000` for the corner size.
  3. Type `3*30` for the width.
- **Expected:** Step 1: round corners, at once. Step 2: a message under the row, and the shape does not change. Step 3: the width is 90 mm, and the shape keeps its middle.
- [ ] Pass

### UAT-SET-144 Duplicate and delete

- **Preconditions:** A shape on the sheet, selected.
- **Steps:**
  1. Choose **Duplicate**.
  2. Press **Del**.
- **Expected:** Step 1: a second shape a little to the front and the right, selected. Step 2: it is gone, and the first stays.
- [ ] Pass

### UAT-SET-145 Where drawing is not possible

- **Preconditions:** A project with a 3-axis Setup and a new Sheet without a size.
- **Steps:**
  1. Look at the group **Shapes** with the 3-axis Setup selected.
  2. Select the new Sheet.
- **Expected:** Step 1: the tools are grey and say "Select a Sheet first." Step 2: they are grey until the Sheet has its width and length.
- [ ] Pass

### UAT-SET-146 Draw in an inch project

- **Preconditions:** A new project in inches with a Sheet of 24 by 12 in.
- **Steps:**
  1. Draw a star by dragging.
  2. Click once with **Slot** and press **Enter**.
- **Expected:** Step 1: the settings show inches. Step 2: a slot of 2.5 by 0.375 in.
- [ ] Pass

### UAT-SET-150 A template of a Setup that is based on another one

- **Preconditions:** A copy of the `flipside` folder open.
- **Steps:**
  1. Select "Top" and set its **Work offset** to `G55`.
  2. Select "Bottom", click **Save as template**, name it `Bottom job`, keep it in **The project** and close the window.
  3. Click **New from template**, choose "Bottom job" and click **Make Setup**.
  4. Compare the values of the new Setup with those of "Bottom".
- **Expected:** The new Setup is indexed, in MDF, with work offset `G55`, the rotary axis `+X`, index angle 180 and the work zero of "Top". Its stock is a block of the same size as that of "Top", not **From previous**. It is based on no Setup.
- [ ] Pass

### UAT-SET-151 A chain of Setups

- **Preconditions:** As UAT-SET-150 after step 1.
- **Steps:**
  1. Right-click "Bottom" and choose **New Setup based on selected**. Change nothing.
  2. Save the new Setup as a template and make a Setup from it.
- **Expected:** The Setup from the template has the values that "Bottom" shows, also those that came from "Top".
- [ ] Pass

### UAT-SET-152 An angle that adds to the parent's

- **Preconditions:** A copy of the `flipside` folder open.
- **Steps:**
  1. Set the index angle of "Top" to 30, and that of "Bottom" to **relative** 90.
  2. Save "Bottom" as a template and make a Setup from it.
- **Expected:** The new Setup has the index angle 120, as an absolute angle.
- [ ] Pass

### UAT-SET-153 A Sheet that is based on a Sheet

- **Preconditions:** A new project with a Sheet 600 by 400 by 18 mm in MDF, its zero in the centre, and a depth into the table of 0.3 mm.
- **Steps:**
  1. Add a second Sheet with **New Setup based on selected**.
  2. Save the second Sheet as a template and make a Setup from it.
- **Expected:** The new Sheet has the size 600 by 400 by 18, MDF, the zero in the centre and 0.3 mm into the table. It says nothing is missing.
- [ ] Pass

### UAT-SET-154 What nobody set stays a default

- **Preconditions:** A copy of `block` open, with a second Setup based on the first one.
- **Steps:**
  1. Save the second Setup as a template in **The project**.
  2. Open the template file in a text editor.
- **Expected:** The file has no `based_on`. It has the values that the first Setup sets, such as the material, and no line for a setting that neither Setup sets, such as the depth into the table or the work offset.
- [ ] Pass

### UAT-SET-155 The menu of the inspector, with the keyboard and a long name

- **Preconditions:** A copy of `block` open.
- **Steps:**
  1. Select "Pocket". Give it a name much longer than the inspector is wide.
  2. Press **Tab** until **⋯** at the right of the name has the focus, then press **Enter**.
  3. Press the down arrow, then **Enter**.
  4. Open the menu again and press **Esc**.
- **Expected:** Step 1: the name is cut with "…" and **⋯** stays at the right end of its line; holding the pointer on the name shows all of it, and on **⋯** "More commands". Step 2: the menu opens with its first command marked. Step 3: the next command runs (**Simulate**). Step 4: the menu closes and nothing has changed.
- [ ] Pass
