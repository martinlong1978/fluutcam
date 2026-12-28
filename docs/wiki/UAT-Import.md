# UAT: Import

Tests of importing model files, the copy rules, units, bad files and linked models. Part of the [user acceptance tests](UAT). Test files: `crates/fluut-cli/tests/projects/block/block.step`, `plate/plate.dxf`, `vcarve/vcarve.dxf`, `fuzz/seeds/stl/tetra.stl`, `fuzz/seeds/stl/open_binary.stl`, and five files you make yourself (below). Each test starts from a new project, `my-part`, in the work folder, as in [UAT-PRJ-02](UAT-Project-Files), unless it says otherwise.

**Files to make:**

- `broken.step`: a text file containing `this is not a STEP file`.
- `notes.txt`: any text file.
- `two-shells.stl`: a copy of `tetra.stl` with its four facets repeated inside the same `solid ... endsolid`, the second set moved 20 units along X (add 20 to every X of its `vertex` lines). It holds two separate tetrahedra.
- `fillet.stl`: a block with one long edge rounded (about 60 x 40 x 30 mm, radius 8 mm) and a rectangular pocket in its top, exported from your CAD program as STL with a fine angle setting (10 degrees or less).
- `junk.stl`: a text file containing `this is not an STL file`, then 200 more lines of any text.

---

### UAT-IMP-01 Import a STEP file

- **Preconditions:** A new, empty project.
- **Steps:**
  1. In the Model stage click **Import model** (or press Ctrl+I).
  2. Pick `block.step` in the dialog.
- **Expected:** The status bar says "Imported block.step (1 bodies)". The Browser lists the body `pocket_block` under **Model**. The viewport shows the block with its pocket. **Undo** is now available. The title shows `*`.

![A model imported](images/model-imported.png)

- [ ] Pass

### UAT-IMP-02 The file is copied into the project folder

- **Preconditions:** UAT-IMP-01 done, with `block.step` picked from outside the work folder.
- **Steps:**
  1. Look in the work folder.
  2. Save the project and open `my-part.fluut` in a text editor.
- **Expected:** The folder holds `block.step` (a copy). The project file has a `[[geometry]]` table with `path = "block.step"` (a path with no folder, relative to the project) and `kind = "step"`.
- [ ] Pass

### UAT-IMP-03 A file already in the project folder is not copied

- **Preconditions:** A new project in a folder that already contains `block.step`.
- **Steps:**
  1. Import that `block.step`.
  2. Look in the folder.
- **Expected:** The import works and no `block-2.step` appears. The path in the project is `block.step`.
- [ ] Pass

### UAT-IMP-04 Same name, different file

- **Preconditions:** A project folder that contains a different STEP file named `block.step` (for example a copy of `boss.step` renamed).
- **Steps:**
  1. Import `block/block.step` from the reference projects.
  2. Look in the folder.
- **Expected:** The import works. The folder holds the old `block.step` and a new `block-2.step`. The project refers to `block-2.step`.
- [ ] Pass

### UAT-IMP-05 Import the same file twice

- **Preconditions:** UAT-IMP-01 done (the project holds `block.step`).
- **Steps:**
  1. Import the same `block.step` again.
- **Expected:** The import is refused: the status bar turns red with "Failed:" and a message that a body of the file has the id of a body of the source already in the project (`model.import.body_ids`). Nothing changes: no second copy of the file, no new model, no new undo step.
- [ ] Pass

### UAT-IMP-06 A file that is not STEP

- **Preconditions:** A new project; `broken.step` made as above.
- **Steps:**
  1. Import `broken.step`.
- **Expected:** The status bar turns red: "Failed:" and a message that says the geometry is not a valid STEP file, with a position. The Browser still lists no model. No `broken.step` is left in the project folder. **Undo** is unchanged (nothing was added).

![A failed import](images/import-failed.png)

- [ ] Pass

### UAT-IMP-07 The dialog offers model files

- **Preconditions:** A new project; `notes.txt` in the work folder.
- **Steps:**
  1. Click **Import model**. Look at the file type list of the dialog. If your system lets you show all files and pick `notes.txt`, do that.
- **Expected:** The dialog's filter is "Models (STEP, STL, DXF, SVG)". If `notes.txt` is picked anyway, the import fails with "Failed:" and a message that it is not a STEP, STL, DXF or SVG file, and nothing changes.
- [ ] Pass

### UAT-IMP-08 An STL file

- **Preconditions:** A new project in millimetres; `fuzz/seeds/stl/tetra.stl`.
- **Steps:**
  1. Import `tetra.stl`.
- **Expected:** The import works. The status bar says "Imported tetra.stl (1 bodies)". The Browser lists one body under **Model**. The viewport shows a small tetrahedron with its six edges drawn. FluutCAM warns that STL files carry no unit and that it assumed millimetres, the project unit (`model.import.unit_assumed`). A copy of `tetra.stl` is in the project folder.
- [ ] Pass

### UAT-IMP-09 A DXF file

- **Preconditions:** A new project in millimetres; `plate/plate.dxf`.
- **Steps:**
  1. Import `plate.dxf`.
- **Expected:** The import works. FluutCAM warns that the file carries no reliable unit and that it assumed millimetres, the project unit (`model.import.unit_assumed`), in the Messages tab or the status bar. The viewport shows the plate's outline as flat curves. A body is listed under **Model**.
- [ ] Pass

### UAT-IMP-10 The unit follows the project

- **Preconditions:** A new project in inches.
- **Steps:**
  1. Import `plate.dxf`.
  2. Compare the size of the outline in the viewport with UAT-IMP-09.
- **Expected:** FluutCAM warns that it assumed inches. The outline is 25.4 times larger than in UAT-IMP-09, because the same numbers are read as inches.
- [ ] Pass

### UAT-IMP-11 Two drawings in one project

- **Preconditions:** A project in millimetres with a DXF file imported (UAT-IMP-09).
- **Steps:**
  1. Import another DXF file.
  2. Add a 3-axis Setup and a **2D contour**. Click **Pick**, and pick one curve of each drawing.
- **Expected:** Step 1: the second import works, and the Browser lists the layers of both. Step 2: the inspector lists two ids, `e-g1.…` and `e-g2.…`, and the two curves are lit up in the viewport.
- [ ] Pass

### UAT-IMP-12 Undo an import

- **Preconditions:** UAT-IMP-01 done.
- **Steps:**
  1. Click **Undo** (Ctrl+Z).
- **Expected:** The status bar says "Undid Add geometry". The model disappears from the Browser and the viewport. **Redo** is available and brings the model back.
- [ ] Pass

### UAT-IMP-13 Import needs a project

- **Preconditions:** FluutCAM started with no project.
- **Steps:**
  1. Look at **Import model** in the Model stage. Press Ctrl+I.
- **Expected:** **Import model** is greyed out, and Ctrl+I opens no dialog.
- [ ] Pass

### UAT-IMP-14 Cancel the import dialog

- **Preconditions:** A project is open.
- **Steps:**
  1. Click **Import model** and cancel the dialog.
- **Expected:** Nothing changes: no new model, no new undo step, the title still shows no `*` if there were no changes.
- [ ] Pass

### UAT-IMP-15 A project with a model and no Setup is drawn

- **Preconditions:** UAT-IMP-01 done; no Setup added.
- **Steps:**
  1. Drag in the viewport to orbit. Scroll to zoom. Double-click to fit.
- **Expected:** The model turns, zooms and fits. The Browser shows only the Model. The inspector says "Select a Setup or a toolpath."
- [ ] Pass

### UAT-IMP-16 Re-import

- **Preconditions:** `block` open (a copy of the project, with `block.step` in its folder).
- **Steps:**
  1. Click **Re-import** in the Model stage.
- **Expected:** The window shows the **Model updated** report with one section for the model, and says that the file did not change. The status bar says "Re-imported 1 models, 0 selections not found" (or the matching counts). The model looks the same. With no model in the project, **Re-import** is greyed out.
- [ ] Pass

### UAT-IMP-17 One body per shell

- **Preconditions:** A new project in millimetres; `two-shells.stl` made as above.
- **Steps:**
  1. Import `two-shells.stl`.
- **Expected:** The status bar says "Imported two-shells.stl (2 bodies)". The Browser lists two bodies, `b-1` and `b-2`, under **Model**. The viewport shows two tetrahedra side by side. There is no `model.geometry.mesh.open` warning.
- [ ] Pass

### UAT-IMP-18 Pick a body and a face of a mesh

- **Preconditions:** UAT-IMP-17 done, then a 3-axis Setup added (**New 3-axis Setup**) and selected.
- **Steps:**
  1. In the **Bodies** group of the inspector click **Pick**. Click the first tetrahedron in the viewport. Press Esc.
  2. Select the Setup again, add a **Parallel** toolpath, open its **Geometry** tab and click **Pick** beside **Drive faces**.
  3. Click one face of the first tetrahedron. Press Esc.
- **Expected:** Step 1 toggles the whole body: the first tetrahedron is tinted as one body, and the check box for `b-1` follows. Step 3 picks one face: the inspector says "1 selected" and lists an id of the form `f-1.<n>`, and only that face is tinted, not the whole tetrahedron.
- [ ] Pass

### UAT-IMP-19 Machine an STL file

- **Preconditions:** A new project in millimetres with `tetra.stl` imported (UAT-IMP-08).
- **Steps:**
  1. In the **Setup** stage click **New 3-axis Setup**. The stock surrounds the tetrahedron.
  2. In the **Toolpaths** stage click **Parallel** in the 3D gallery. Leave the geometry empty.
  3. Click **Calculate all**.
  4. Select the Setup and, in the **Simulate** stage, click **Simulate**. Look at the Simulation tab and the viewport.
  5. In the **Post** stage click **Post** and confirm the file name.
- **Expected:** The Setup is added with stock sized from the mesh. The toolpath calculates (green tick, no error) and the viewport shows its path over the tetrahedron. The simulation finishes ("Simulated: 0 findings") with no gouge shown in the Rest material colour mode. The post writes a `.nc` file that contains moves with `G1` and Z values that go down onto the tetrahedron.
- [ ] Pass

### UAT-IMP-20 An STL body as the stock

- **Preconditions:** UAT-IMP-17 done, with a 3-axis Setup that machines only `b-1` (clear `b-2` in the **Bodies** group, as in [UAT-SET-23](UAT-Setups)).
- **Steps:**
  1. Open the **Type** list under **Stock** and choose **Body**.
  2. Add a **Parallel** toolpath with nothing picked and click **Calculate all**.
- **Expected:** The stock outline becomes the size of `b-2`, the body the Setup does not machine. The toolpath calculates without an error.
- [ ] Pass

### UAT-IMP-21 An open STL file warns

- **Preconditions:** A new project; `fuzz/seeds/stl/open_binary.stl`.
- **Steps:**
  1. Import `open_binary.stl`.
  2. Look in the Messages tab.
- **Expected:** The import works and a body is listed. The Messages tab shows the warning `model.geometry.mesh.open`: the mesh is not a closed, consistent surface. The warning does not stop you adding a Setup or a 3-D toolpath.
- [ ] Pass

### UAT-IMP-22 A junk STL file

- **Preconditions:** A new project; `junk.stl` made as above.
- **Steps:**
  1. Import `junk.stl`.
- **Expected:** The status bar turns red with "Failed:" and an error: either that the file gave no geometry (`model.import.empty`) or that it is not a readable STL file. The program does not crash or freeze. Nothing changes: no model in the Browser, no copy in the project folder, no new undo step.
- [ ] Pass

### UAT-IMP-23 Re-import an unchanged STL file keeps the picks

- **Preconditions:** A project with `two-shells.stl` imported, a 3-axis Setup, and a Parallel toolpath with one face of `b-1` picked (as in UAT-IMP-18, step 3).
- **Steps:**
  1. Click **Re-import** in the Model stage.
  2. Select the toolpath and look at its Geometry tab.
- **Expected:** The status bar says "Re-imported 1 models, 0 selections not found". The same face is still picked, with the same id, and the toolpath shows no `param.geometry.selection.missing` message. The Browser still lists `b-1` and `b-2`.
- [ ] Pass

## Linked models

Tests of [linked models](Linked-Models): `.craftx` files, change detection, Update, the report and re-picking. SolidCraft does not write `.craftx` files yet, so the test files come from the test helper. Make them once, from the source folder:

```
FLUUT_CRAFTX_OUT=<folder> cargo test -p fluut-io-craftx --test read write_uat_fixtures -- --ignored
```

This writes six revisions of one design, an 80 × 60 × 20 mm block with a 40 × 30 mm pocket (floor at Z 12): `1-block.craftx`, `2-hole.craftx` (a Ø8 hole added; every face moves in the file), `3-fillet.craftx` (the vertical edge at the front right corner, X 80 Y 0, rounded), `4-split.craftx` (a rib splits the pocket in two), `5-merged.craftx` (the rib removed again) and `6-inexact.craftx` (as revision 1, but the floor's name is marked as found by shape only).

The design lives in a folder of its own, `design/`, beside the work folder. To "save a new revision" in a test, copy one of the files over `design/block.craftx`. Each test starts with `1-block.craftx` copied to `design/block.craftx` and a new project in the work folder, unless it says otherwise.

### UAT-IMP-24 Import a linked model

- **Preconditions:** A new project; `design/block.craftx` at revision 1.
- **Steps:**
  1. Click **Import model**. In the dialog, choose the filter **SolidCraft linked models** and pick `design/block.craftx`.
  2. Look under **Model** in the Browser, and in the work folder.
- **Expected:** The status bar says "Imported block.craftx (1 bodies)". The Browser shows **Linked model block.craftx**, **From SolidCraft 0.12.0**, **Revision 1** and **Saved** with a date and time. **Design parameters (read only)** opens to show `wall` with its value. There is an **Update** button. **No** copy of `block.craftx` is in the work folder; the project file names `../design/block.craftx`.
- [ ] Pass

### UAT-IMP-25 A changed design raises a notice and nothing else

- **Preconditions:** UAT-IMP-24 done; a 3-axis Setup and a **2D pocket** toolpath with the pocket floor picked, calculated.
- **Steps:**
  1. Copy `2-hole.craftx` over `design/block.craftx`.
  2. Click into the FluutCAM window and wait 2 seconds.
  3. Click **Later**. Then copy `4-split.craftx` over `design/block.craftx` and click into the window again.
- **Expected:** After step 2 the status bar shows **Linked model changed: block.craftx** with **Update** and **Later**, and the Model panel says "The file has changed since the project took it." The model in the viewport and the toolpath have not changed; nothing calculates. After **Later** the notice goes; after step 3 it comes back.
- [ ] Pass

### UAT-IMP-26 Update: found (exact)

- **Preconditions:** UAT-IMP-24 done; a 3-axis Setup and a 2D pocket toolpath named `Pocket` with the pocket floor picked, calculated.
- **Steps:**
  1. Copy `2-hole.craftx` over `design/block.craftx`.
  2. Click **Update** (in the status bar or the Model panel).
  3. Click **Calculate all**.
- **Expected:** The **Model updated** window shows "block.craftx: revision 1 → 2", and one line: **Found**, **Pocket**, "The face F2:floor was found by its name." The summary says "1 picks; 0 toolpaths broken". The viewport shows the block with the new hole. The toolpath was marked stale and calculates again on the floor. **Undo** brings revision 1 back.
- [ ] Pass

### UAT-IMP-27 Update: split

- **Preconditions:** As UAT-IMP-26.
- **Steps:**
  1. Copy `4-split.craftx` over `design/block.craftx` and click **Update**.
  2. Select the toolpath and look at its Geometry tab.
- **Expected:** The report line is **Split**, **Pocket**, "The face F2:floor is now 2 pieces; the pick uses all of them. Check what the toolpath cuts." The toolpath now picks two faces, the floors on both sides of the rib. It is not broken.
- [ ] Pass

### UAT-IMP-28 Update: merged

- **Preconditions:** A project whose design is at `4-split.craftx`, with a 2D pocket toolpath `Pocket` that picks **one** floor piece only (left of the rib).
- **Steps:**
  1. Copy `5-merged.craftx` over `design/block.craftx` and click **Update**.
- **Expected:** The report line is **Merged**, **Pocket**, "The face F2:floor#[F6:side:l4] merged into another face; the pick follows it." The toolpath picks the whole floor and is not broken.
- [ ] Pass

### UAT-IMP-29 Update: check (by geometry)

- **Preconditions:** As UAT-IMP-26.
- **Steps:**
  1. Copy `6-inexact.craftx` over `design/block.craftx` and click **Update**.
- **Expected:** The report line is **Check**, **Pocket**, "The face F2:floor was found by its shape only. Check this toolpath." The Messages tab has the warning `model.pick.by_geometry` for the toolpath. The toolpath is not broken and calculates.
- [ ] Pass

### UAT-IMP-30 Update: missing, then pick again

- **Preconditions:** UAT-IMP-24 done; a 3-axis Setup and a **2D contour** toolpath named `Edge` with the vertical edge at the block's front right corner (X 80, Y 0) picked, calculated.
- **Steps:**
  1. Copy `3-fillet.craftx` over `design/block.craftx` and click **Update**.
  2. Click **Show** on the report line, then **Close**.
  3. Click **Calculate all**, then try **Post**.
  4. In the inspector, click **Pick again**, click an edge of the model, then **Done**.
- **Expected:** Step 1: the report line is **Missing**, **Edge**, "The edge F1:side:l1|F1:side:l2 is not in the model any more. The toolpath is broken until you pick it again." and the summary says "1 toolpaths broken". The Browser shows the toolpath with a red broken ring (tooltip "Broken: a picked face or edge is not in the model any more"); its old path still shows. Step 2 selects it; the inspector shows the red box **This toolpath is broken**. Step 3: the toolpath is refused with `model.pick.missing`, naming the edge, where it was and the toolpath; Post fails with the same error. Step 4: the box goes, the new edge is picked, and the toolpath calculates.
- [ ] Pass

### UAT-IMP-31 A project opened on a changed design

- **Preconditions:** UAT-IMP-30's project before its step 1, saved and closed.
- **Steps:**
  1. Copy `3-fillet.craftx` over `design/block.craftx`.
  2. Open the project.
- **Expected:** The toolpath `Edge` shows as broken at once, before any update, and the notice **Linked model changed** shows. Update gives the same report as UAT-IMP-30.
- [ ] Pass

### UAT-IMP-32 Open a `.craftx` file from the command line

- **Steps:**
  1. Run `fluutcam design/block.craftx` (or `fluutcam --open design/block.craftx`).
  2. In the save dialog, keep the offered name `block.fluut` beside the file, and choose **Millimetres**.
- **Expected:** The save dialog opens in the `design` folder with the name `block.fluut`. After the unit, the project is created and the linked model imported: the Browser shows **Linked model block.craftx**. Cancelling the dialog instead leaves the window with no project.
- [ ] Pass

### UAT-IMP-33 Opening a design the project already links

- **Preconditions:** UAT-IMP-24 done and saved as `my-part.fluut`; `2-hole.craftx` copied to `sent.craftx` in the work folder.
- **Steps:**
  1. Click **Import model** and pick `sent.craftx`.
  2. Click **Update from this file**.
  3. Close FluutCAM and run `fluutcam my-part.fluut sent.craftx`.
- **Expected:** Step 1 does not import a second model; a window says "This project already links the design in sent.craftx. Update it from this file instead?" with **Update from this file** and **Cancel**. Step 2 shows the report (revision 1 → 2); the Model panel now names `sent.craftx`. Step 3 opens the project and asks the same, now also with **Open in a new project**.
- [ ] Pass

### UAT-IMP-34 Re-import shows the report

- **Preconditions:** UAT-IMP-24 done and saved as `my-part.fluut`, with one toolpath that has a picked face; `2-hole.craftx` copied over the linked file so that the picked face is no longer in the model.
- **Steps:**
  1. Click **Re-import** in the Model stage.
  2. In the report, click **Show** on the line of the toolpath.
  3. Click **Close**.
- **Expected:** Step 1 shows the **Model updated** report (the same window as **Update**) with one section for the linked model. The line of the picked face says **Missing**, and the last line counts the broken toolpaths. Step 2 selects the toolpath, and the inspector says **This toolpath is broken**. Step 3 closes the report. With two models in the project, the report has one section for each.
- [ ] Pass

### UAT-IMP-35 Faces meet at their edges, and curved faces look round

- **Preconditions:** A new, empty project. `dome.step` and `holes.step` from `crates/fluut-cli/tests/projects/`, and any STEP model of your own with fillets and narrow faces (a chess piece is a good test).
- **Steps:**
  1. Import `dome.step`. Orbit round it and zoom in close where the dome meets the flat faces.
  2. Import `holes.step`. Zoom in on the rim of each hole.
  3. Import your own model. Zoom in on fillets, on narrow faces, and on the sharp corners where two edges meet at a small angle.
- **Expected:** No background shows through anywhere: each face reaches its edges, including at narrow corners. The drawn edge lines sit on the borders of the shaded faces. Curved faces look round at normal zoom, with no visible flat facets on fillets and holes; facets may show only when zoomed in very close.
- [ ] Pass

### UAT-IMP-36 One click picks a whole face of a mesh

- **Preconditions:** A new project in millimetres with `fillet.stl` imported and a 3-axis Setup added.
- **Steps:**
  1. Look at the model in the viewport.
  2. Add a **Parallel** toolpath, open its **Geometry** tab and click **Pick** beside **Drive faces**.
  3. Move the pointer slowly over the rounded edge, then over the top.
  4. Click the rounded edge once. Click the top once. Press Esc.
  5. Click **Remove** on the second id in the inspector, then **Calculate all**.
- **Expected:** Step 1 shows lines only round the flats, the rounded edge and the pocket, with no net of triangles. In step 3 the whole rounded edge lights up as one face, and then the whole top, without the rounded edge. After step 4 the inspector says "2 selected" and lists two ids, and both faces are tinted whole. In step 5 the toolpath calculates and its passes cover only the rounded edge.
- [ ] Pass

### UAT-IMP-37 Pocket, outline and Setup direction from a mesh

- **Preconditions:** UAT-IMP-36 done.
- **Steps:**
  1. Add a **2D pocket** with a tool that fits the pocket. In its **Geometry** tab pick the floor of the pocket as the drive face, with one click. Click **Calculate all**.
  2. Add a **2D contour**. Click **Pick** beside **Drive curves** and click the rounded edge, then the top.
  3. Select the Setup. Click **Pick** beside the **Tool axis** and click the rounded edge, then a flat side of the block.
- **Expected:** In step 1 the toolpath clears the whole pocket up to its walls, with no uncut line across the floor. In step 2 the rounded edge is not taken (it does not light up) and the top is: the inspector says "1 selected". In step 3 the rounded edge is not taken; the flat side is, and the model turns so that this side is up.
- [ ] Pass

### UAT-IMP-38 Picks of a mesh after the file changes

- **Preconditions:** UAT-IMP-36 done and saved, with the rounded edge picked in **Parallel** and the pocket floor picked in a **2D pocket**.
- **Steps:**
  1. In CAD, make the pocket longer and keep its depth. Export over the copy of `fillet.stl` in the project folder. Click **Re-import**.
  2. Change the radius of the rounded edge, export again, and click **Re-import**. Click **Calculate all**.
  3. Save, close the project and open it again.
- **Expected:** Step 1 keeps both picks, and the pocket toolpath now clears the longer pocket. Step 2 reports one selection that was not found; the **Parallel** toolpath reports `model.pick.unproven` and cuts nothing until you pick the edge again. Step 3 shows the same message: the pick never moves to another face.
- [ ] Pass

### UAT-IMP-39 A curve in front, while the project is closed

- **Preconditions:** A DXF drawing with a frame, a small circle and a large circle, imported into a new project with a 3-axis Setup. A **2D contour** picks the large circle and is calculated. The project is saved and closed. A copy of the drawing is kept.
- **Steps:**
  1. Open the project without changing the drawing.
  2. Close the project. In CAD, add a circle and put it before the others in the file (in most programs: send it to the back), and save over the drawing in the project folder. Open the project.
  3. Click **Calculate all**, then **Re-import**.
- **Expected:** Step 1 gives no message. In step 2 the messages say that the file changed (`model.geometry.changed`) and that the pick of the contour moved (`model.pick.moved`); the large circle is still the one that is lit up. In step 3 the toolpath goes round the large circle, and Re-import says "0 selections not found". If your CAD program writes the new circle last, there is no `model.pick.moved`, and the rest is the same.
- [ ] Pass

### UAT-IMP-40 A picked curve that changed, and Confirm picks

- **Preconditions:** The project of UAT-IMP-39, saved and closed.
- **Steps:**
  1. In CAD, move the large circle by 2 mm and save over the drawing. Open the project. Click **Calculate all**, then **Post** the program.
  2. Click **Re-import**. Click **Calculate all**.
  3. Select the contour. Look at the picked curve in the viewport. Find **Confirm picks** in the ribbon (Model stage), on the toolpath's right-click menu and in the inspector (a button under the messages). Click one of them. Click **Calculate all**.
  4. Click **Undo**. Take the pick out, and pick the large circle again. Click **Calculate all**.
- **Expected:** In step 1 the contour is marked as broken with `model.pick.unproven`, the message names it, and no program is written. Step 2 reports one selection that was not found, and the contour stays broken. In step 3 the three places have the same command; after the click the contour calculates. In step 4 Undo makes it broken again, and picking again repairs it.
- [ ] Pass

### UAT-IMP-41 A Setup whose orientation face is gone

- **Preconditions:** A STEP block imported into a new project. The Setup takes its **Tool axis** from the top face. It has a toolpath, which is calculated. The project is saved and closed.
- **Steps:**
  1. In CAD, make the block 2 mm higher. Export over the file in the project folder. Open the project.
  2. Click **Calculate all** and try to simulate the Setup.
  3. Select the Setup, look at its orientation, and click **Confirm picks**. Click **Calculate all**.
- **Expected:** In steps 1 and 2 the message `model.pick.unproven` names the Setup, and nothing in it is calculated or simulated. After step 3 the Setup has no such message. A toolpath that picks the top face itself is still stopped, until you confirm or pick that too.
- [ ] Pass

### UAT-IMP-42 An assembly whose parts are in other files

- **Preconditions:** An assembly of two parts, `Plate` and `Bolt`, exported from CAD to STEP with each part in a file of its own, and once more to a single file.
- **Steps:**
  1. Import the file of the assembly from the first export into a new project.
  2. Import the single file into another new project.
- **Expected:** Step 1: the warning `model.geometry.parts_elsewhere` says that 2 parts have no shape in this file, and names `Plate` and `Bolt`. Step 2: both parts are there, with no such warning.
- [ ] Pass

### UAT-IMP-43 A drawing comes in on a Sheet

- **Preconditions:** A new project in millimetres with a Sheet of 600 × 400 × 12 mm. A DXF drawing that is smaller than the sheet and is far from the origin of its file.
- **Steps:**
  1. Import the drawing. In the window with its size, click **Place**.
  2. Click **Undo**, then **Redo**.
  3. Change the width of the Sheet to 800.
- **Expected:** Step 1: the drawing lies in the middle of the sheet. Step 2: one Undo takes the drawing away whole, and Redo brings it back. Step 3: the drawing is in the middle of the wider sheet.
- [ ] Pass

### UAT-IMP-44 What a drawing hides

- **Preconditions:** An SVG drawing with a rectangle, and a circle in it that is hidden (in the drawing program: hide the object, or give it no fill and no line). A new project with a Sheet.
- **Steps:**
  1. Import the drawing, click **Place**, and look at the Messages tab.
  2. With the artwork selected, add a **Trace** with a bottom 1 mm below `stock_top`, and calculate.
- **Expected:** Step 1: `art.hidden.imported` says that the drawing hides one curve or more. Step 2: the tool goes round the rectangle and not round the circle.
- [ ] Pass

### UAT-IMP-45 Text and wide lines in a drawing

- **Preconditions:** An SVG drawing with the text `Hello` that is still text, a line that is 3 mm wide, and a rectangle.
- **Steps:**
  1. Import it and look at the Messages tab.
  2. In the drawing program, change the text to outlines. Save over the file in the project folder. Click **Re-import**.
- **Expected:** Step 1: `art.text.ignored` names "Hello", and `art.stroke.only` says that the middle of the wide line is used. There are no letters in the viewport. Step 2: the letters are there, and `art.text.ignored` is gone.
- [ ] Pass

### UAT-IMP-46 A new version of a drawing on a Sheet

- **Preconditions:** UAT-IMP-43 done, with a **2D contour** that picks one closed curve of the drawing, calculated, and saved.
- **Steps:**
  1. In CAD, add a circle that is inside the drawing and comes first in the file. Save over the file in the project folder. Click **Re-import**, then **Calculate all**.
  2. In CAD, delete the curve that the contour picks. Save, click **Re-import** and **Calculate all**.
- **Expected:** Step 1: the drawing has the new circle, and nothing else of it moved. The contour follows the same curve as before. Step 2: the report names the lost pick, and the contour has the error `model.pick.unproven`. It is not calculated on another curve.
- [ ] Pass

### UAT-IMP-47 The size of a drawing before it is placed

- **Preconditions:** A new project in millimetres with a Sheet of 600 × 400 × 12 mm. A DXF drawing of 100 × 50 units.
- **Steps:**
  1. Open the **Draw** stage, click **Place artwork** and choose the drawing.
  2. Choose **cm**, then **in**, then **mm**, and look at the picture and at the size each time.
  3. Click **Place**.
  4. Click **Undo**.
- **Expected:** Step 1: a system file dialog opens, and then a window with the drawing on the sheet, to scale, the size of the sheet and the size of the artwork. Step 2: the size is 1000 × 500 mm, 2540 × 1270 mm and 100 × 50 mm. For the first two the window says that the drawing is larger than the sheet. Step 3: the artwork lies in the middle of the sheet, 100 × 50 mm, and is selected. Step 4: one Undo takes it away whole.
- [ ] Pass

### UAT-IMP-48 Cancel leaves the project as it is

- **Preconditions:** The project of UAT-IMP-47, saved, with no `*` in the title bar.
- **Steps:**
  1. Click **Place artwork** and close the file dialog without a file.
  2. Click **Place artwork**, choose the drawing and click **Cancel**.
  3. Do step 2 again, and press **Esc** in place of **Cancel**.
  4. Look at the title bar, at **History** and at the folder of the project.
- **Expected:** No artwork is added, the title bar has no `*`, **History** has no new step, and the folder has no new file.
- [ ] Pass

### UAT-IMP-49 The unit that a file names

- **Preconditions:** The project of UAT-IMP-47. A DXF drawing that a CAD program saved in inches, and an SVG drawing with a width and a height in mm.
- **Steps:**
  1. Click **Place artwork** and choose the DXF file.
  2. Cancel. Click **Place artwork** and choose the SVG file.
- **Expected:** Step 1: **in** is chosen and says "named in the file". The other units can be chosen. Step 2: there is no list of units. The window says that the file gives its own size, and the size is right.
- [ ] Pass

### UAT-IMP-50 Import model with a drawing

- **Preconditions:** A project with a 3-axis Setup and no Sheet, and a project with two Sheets of different sizes. A DXF drawing.
- **Steps:**
  1. In the first project, click **Import model** and choose the drawing.
  2. In the second project, select the second Sheet. Click **Import model** and choose the drawing.
  3. Choose the other Sheet in the window, then go back to the second one. Press **Enter**.
- **Expected:** Step 1: the drawing comes in as a flat model with no window for its size. Step 2: the window for the size opens, with the second Sheet. Step 3: the size of the sheet and the picture follow the choice. The artwork is on the second Sheet only.
- [ ] Pass

### UAT-IMP-51 A drawing that cannot be placed

- **Preconditions:** The project of UAT-IMP-47. A text file with the name `broken.dxf`.
- **Steps:**
  1. Click **Place artwork** and choose `broken.dxf`.
  2. Start **Calculate all** in a large project with a Sheet. While it runs, hover **Place artwork**.
- **Expected:** Step 1: the status bar turns red and says why the file cannot be read. The project does not change. Step 2: the button is greyed out, and its tooltip says that a job runs.
- [ ] Pass

### UAT-IMP-52 A large assembly

- **Preconditions:** A new project in millimetres. A STEP file of a large assembly: tens of bodies, some small ones such as screws among parts about a metre long, and thousands of faces.
- **Steps:**
  1. Click **Import model** and choose the file. Watch the status bar.
  2. Turn and zoom the view. Look at a large curved part and at a small one.
  3. Add a 3-axis Setup. Click a face of a small part.
  4. Hide several bodies in the Browser, then show them again.
  5. Save, close FluutCAM, and open the project again.
- **Expected:** Step 1: the progress bar moves past 0 %, and the model appears. The window does not close. Step 2: the model is whole. Large parts are smooth; very small ones may show facets close up. Step 3: the face is picked and lit. Step 4: only the hidden bodies go, and all come back. Step 5: the project opens with the same picture.
- [ ] Pass
