# UAT: Model tools

Tests of the Model stage's tools: showing and hiding bodies, Measure and Section view ([Inspect the model](Inspect-the-Model)). Part of the [user acceptance tests](UAT). Test files: the reference projects `block`, `holes` and `plate`, copied into the work folder. Open a project with **Open** on the Model stage.

The `block` part is 80 by 60 by 20 mm, with a pocket 8 mm deep and a 10 mm square island in it. Its Setup's work zero is at the front-left top corner of the stock, which is 5 mm bigger than the part each side, so the part's front-left top corner is at X 5, Y 5, Z 0.

---

### UAT-MDL-01 Hide and show a body with its eye

- **Preconditions:** `block.fluut` open.
- **Steps:**
  1. In the Browser, under **Model**, click the eye in front of `pocket_block`.
  2. Click the eye again.
- **Expected:** After step 1 the block disappears from the viewport; the stock outline, the work zero and any toolpaths stay. The body's name is greyed out and its eye is struck through. After step 2 the block is back. The title bar shows no `*` and **Undo** stays greyed out: hiding is not an edit.
- [ ] Pass

### UAT-MDL-02 A body's menu, inspector and the ribbon

- **Preconditions:** `block.fluut` open.
- **Steps:**
  1. Click `pocket_block` under **Model**.
  2. Look at the inspector.
  3. Right-click `pocket_block` and choose **Hide body**.
  4. Choose **Show body** in the menu **⋯** of the inspector.
  5. Hide the body again, then click **Show all** in the ribbon's **Body visibility** group.
- **Expected:** Step 1 selects the body and lights it up in the viewport. The inspector shows `pocket_block` with the line "Shown in the viewport.", and the rows File (`block.step`), Kind (`step`), Id (`b-494`), Faces (16) and Used by (`Top`). **⋯** has **Hide body**, **Isolate** and **Show all**; **Isolate** is greyed out: the block is the only body. After step 3 the block is hidden and the inspector says "Hidden in the viewport. It is still machined and simulated."; its menu and the ribbon now say **Show body**. Step 4 shows it again. Step 5 shows it again; **Show all** is then greyed out ("No body is hidden.").
- [ ] Pass

### UAT-MDL-03 Isolate one of two bodies

- **Preconditions:** `plate.fluut` open. It has two bodies.
- **Steps:**
  1. Click the first body under **Model**, then **Isolate** in the ribbon.
  2. Right-click the second body and choose **Isolate**.
  3. Right-click the **Model** row and choose **Show all**.
- **Expected:** Step 1 hides the second body only; the first stays. Step 2 shows the second and hides the first. Step 3 shows both. Each greyed-out command says why in its tooltip.
- [ ] Pass

### UAT-MDL-04 A hidden body is still machined

- **Preconditions:** `block.fluut` open, nothing calculated.
- **Steps:**
  1. Hide `pocket_block`.
  2. On the Toolpaths stage click **Calculate all**. Then Simulate the Setup.
  3. Save, close FluutCAM, and open the project again.
- **Expected:** Step 2 calculates the three toolpaths as with the body shown, and they are drawn; Simulate runs and shows its findings as usual. Hiding marks no toolpath out of date. After step 3 the body is shown again: visibility is not saved in the project.
- [ ] Pass

### UAT-MDL-05 Hide a body from a face in the viewport

- **Preconditions:** `block.fluut` open.
- **Steps:**
  1. Right-click a face of the block in the viewport.
  2. Choose **Hide body**.
  3. Right-click empty space in the viewport and choose **Show all**.
- **Expected:** The face's menu has **Hide body**, **Isolate** and **Show all** in a group of their own. Step 2 hides the block, and a click where it was picks nothing of it. Step 3 shows it again.
- [ ] Pass

### UAT-MDL-06 Measure between two faces

- **Preconditions:** `block.fluut` open. Project unit mm.
- **Steps:**
  1. On the Model stage click **Measure**.
  2. Click the flat top of the block, beside the pocket, then the floor of the pocket.
  3. Click the **mm** badge to switch the project to inches, and look at the panel.
  4. Switch back to mm. Click **Clear**, then the top, then the front face of the block.
- **Expected:** Step 1 presses the **Measure** button, shows the banner "Measure: click points, edges or faces. Esc to finish" and opens the **Measure** panel with "Click a point, an edge or a face of the model.". The face under the pointer lights up blue; picked faces are orange. After step 2 the panel lists both faces and shows **Distance along the normal** 8 mm and **Angle** 0°, and the viewport draws a line with "8 mm" on it. Step 3 shows 0.315 in. After step 4 the panel shows **Angle** 90° and no distance. A third pick would start a new measurement, and a click on a pick takes it off.

![Measure](images/measure.png)

- [ ] Pass

### UAT-MDL-07 Measure points

- **Preconditions:** UAT-MDL-06, Measure on.
- **Steps:**
  1. Click **Clear**.
  2. Move the pointer close to the front-left top corner of the block, and click when a blue ring shows on the corner.
  3. Click the back-right top corner of the block.
- **Expected:** After step 2 the panel shows **X** 5, **Y** 5, **Z** 0. After step 3 it shows **Distance** 100 mm, **X difference** 80 mm, **Y difference** 60 mm and **Z difference** 0 mm.
- [ ] Pass

### UAT-MDL-08 Measure a hole and an edge

- **Preconditions:** `holes.fluut` open.
- **Steps:**
  1. Click **Measure**, then the inside face of the large hole.
  2. Click **Clear**, then the circular edge at the top of the same hole.
  3. Click **Clear**, then a straight edge of the plate.
- **Expected:** Step 1 shows **Radius** 11 mm and **Diameter** 22 mm. Step 2 shows the same values for the edge. Step 3 shows the edge's **Length**.
- [ ] Pass

### UAT-MDL-09 The angle between edges, and picks with no measure

- **Preconditions:** `block.fluut` open, Measure on.
- **Steps:**
  1. Click two edges of the top of the block that meet at a corner.
  2. Click one of them again.
- **Expected:** Step 1 shows **Angle** 90°. Step 2 takes that edge off: the panel shows the other edge alone, with its **Length**.
- [ ] Pass

### UAT-MDL-10 Copy values

- **Preconditions:** UAT-MDL-06 step 2 done.
- **Steps:**
  1. Click **Copy** on the **Distance along the normal** row, and paste into a text editor.
  2. Click **Copy all**, and paste.
  3. Click **Copy** again and paste into the **Stepover** field of a toolpath.
- **Expected:** Step 1 pastes `8`, the value in the project unit with no unit. Step 2 pastes two lines, `Distance along the normal: 8 mm` and `Angle: 0°`. Step 3 sets the stepover to 8 mm.
- [ ] Pass

### UAT-MDL-11 Ending Measure

- **Preconditions:** `block.fluut` open.
- **Steps:**
  1. Click **Measure**, pick a face, press **Esc**.
  2. Click **Measure**, then **Cancel** in the panel.
  3. Right-click empty space in the viewport and tick **Measure**; then click **Measure** in the ribbon.
  4. Click **Measure**, select a toolpath, and click **Pick** on its Geometry tab.
- **Expected:** Each step ends Measure: the panel closes, the banner goes, the button is no longer pressed, and a click in the viewport selects again. In step 4 the pick mode's banner replaces Measure's. Nothing is edited: no `*` in the title.
- [ ] Pass

### UAT-MDL-12 Section view across an axis

- **Preconditions:** `block.fluut` open.
- **Steps:**
  1. Click **Section view**.
  2. Click **X** in the panel. Drag the **Offset** slider from end to end.
  3. Click the number beside the slider, type `30` and press Enter.
  4. Tick **Flip**.
  5. Click **Close section**.
- **Expected:** Step 1 presses the button and cuts the top half of the block away across Z, through the middle. The cut is outlined in amber, and the inside of the block seen through the cut is flat grey. The stock outline, the work zero and the toolpaths are drawn whole. In step 2 the cut moves across the block in X as the slider moves. Step 3 puts the plane at X 30 mm. Step 4 keeps the other side. Step 5 shows the whole block again.

![Section view](images/section-view.png)

- [ ] Pass

### UAT-MDL-13 Section along a face

- **Preconditions:** Section view on, `block.fluut` open.
- **Steps:**
  1. Click **Face…** in the panel.
  2. Click the floor of the pocket.
  3. Click **Face…** again and press **Esc**.
- **Expected:** Step 1 shows the banner "Section view: click a flat face to cut along it. Esc to stop picking"; the face under the pointer lights up. Step 2 cuts along the floor: the island and the rim above it are cut away and the plane can be moved with the slider. Clicking a face that is not flat says "Pick a flat face." and keeps waiting (try a hole in `holes.fluut`). Step 3 stops waiting; the section stays.
- [ ] Pass

### UAT-MDL-14 A section is only a view

- **Preconditions:** `block.fluut` open and calculated.
- **Steps:**
  1. Turn on Section view across Z through the middle.
  2. Turn on **Measure** and click the pocket floor and the bottom of the block through the cut.
  3. Simulate the Setup, and post.
- **Expected:** No toolpath turns out of date; the title shows no `*`; **Undo** stays as it was. Step 2 picks faces through the cut-away part, and shows **Distance along the normal** 12 mm. In step 3 Simulate's findings and the G-code are the same as without the section.
- [ ] Pass

### UAT-MDL-15 A section cuts the simulated stock

- **Preconditions:** `block.fluut` open, calculated and simulated, the **Simulate** stage open, with **Show stock** ticked on the Simulation tab.
- **Steps:**
  1. Turn on Section view and click **X**. Look from the front, a little above.
  2. Drag the **Offset** slider across the stock.
  3. Tick **Flip**.
  4. Move the Simulation tab's playhead back to the start.
- **Expected:** Step 1 cuts the simulated stock across X with the model, so the pocket and the cut-out show in profile; the inside of the stock seen through the cut is flat grey. The toolpaths, the stock outline and the work zero are drawn whole. In step 2 the cut moves through the stock; in step 3 the other side stays. In step 4 the uncut stock is cut by the same plane. Closing the section shows the whole stock again, and the Simulation tab's findings do not change at any step.

![Section view of the simulated stock](images/section-stock.png)

- [ ] Pass
