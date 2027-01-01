# Import a model

A project holds one or more model files: the parts you want to machine. This page says which files FluutCAM reads, how to import one, and what happens when it goes wrong.

## Which files

| File | Extension | What you get |
|---|---|---|
| STEP | `.step`, `.stp` | Solid bodies with exact faces. This is the format to use. 3-D toolpaths work on it. |
| SolidCraft | `.craftx` | A [linked model](Linked-Models): solid bodies whose faces carry names from the design, so an update keeps your picks. |
| DXF | `.dxf` | A drawing: flat curves, for 2-D work. See [Import a drawing](#import-a-drawing). |
| SVG | `.svg` | A drawing, as above. |
| STL | `.stl` | A triangle mesh. Each separate piece (shell) of the mesh becomes one body, and its flats and round surfaces are picked as faces. 3-D toolpaths can machine it. See [Import an STL file](#import-an-stl-file). |

2-D toolpaths need curves or faces picked. In the toolpath's Geometry tab, click **Pick** and click the entities on the model. The curves of a DXF or SVG import can be picked this way. See [Add a toolpath](Add-a-Toolpath).

## Import a file

1. Open a project, or start one with **New project** in the Model stage. **Import model** is greyed out until there is a project.
2. Click **Import model** in the **Model** stage of the ribbon (or press **Ctrl+I**).
3. Pick the file. The dialog offers STEP, SolidCraft (`.craftx`), STL, DXF and SVG files, and a filter for SolidCraft linked models only.

The status bar says "Imported block.step (1 bodies)". The bodies are listed under **Model** in the Browser, and the model is drawn in the viewport even before the project has a Setup.

![A model imported](images/model-imported.png)

Each part of a STEP assembly becomes a body in its place. A part that is used more than once becomes a body for each use: `bolt`, `bolt (2)` and so on. If the file does not say where a part is, FluutCAM warns (`model.geometry.body_skipped`), and no toolpath is calculated with that part. A part whose shape is in another file is not read: the warning `model.geometry.parts_elsewhere` gives the number and the names of such parts. Export the assembly to one file.

The import is one undo step (the status bar says "Undid Add geometry" when you undo it).

## Import a drawing

A drawing (DXF or SVG) gives curves. What happens with them depends on your Setups:

- **On a [Sheet](Setups-Stock-and-Zero#a-sheet)** a drawing is **artwork**. If the project has a Sheet when you import the drawing, a window first shows its size on the sheet, so that you can choose the unit. Then FluutCAM puts it in the middle of the current Sheet. The import, the artwork and its place are one undo step. See [Place artwork on a Sheet](Place-Artwork).
- **In the other Setups** the curves lie where the file has them, as a flat model.

A project can have several drawings, and the same drawing twice.

FluutCAM keeps what the drawing says about each curve: its layer, its group, the name of its shape, its colour, whether it is filled, and the width of its line. None of this changes how something is cut. Red is not "cut out".

- **What the drawing hides stays hidden.** These curves come in, but a toolpath that takes the whole drawing or a whole layer leaves them out. The message `art.hidden.imported` says how many there are. The viewport does not draw them. A [script](Scripting#artwork) or the project file can still pick such a curve by itself. Hidden are: in a DXF file the layers that are off or frozen, invisible entities, and blocks on such a layer; in an SVG file shapes with `display: none`, `visibility: hidden` or an opacity of 0, and shapes with neither a fill nor a line.
- **Text is not cut.** Letters that are still text have no outlines. The message `art.text.ignored` says how many texts there are and shows the first one. Change them to outlines ("convert to path") in the drawing program and import the file again.
- **A line with a width** is cut along its middle. The message `art.stroke.only` says so. If you want the outline of the line, change the line to a shape in the drawing program.

When you **Re-import** a drawing that has changed, artwork keeps its place, and toolpaths keep their settings. A pick of the whole artwork takes what the file has now. A pick of one curve finds its curve again, or it is an error (see [below](#when-a-model-file-has-changed)).

## Import an STL file

An STL file is a mesh of triangles. FluutCAM turns every connected piece (shell) of the mesh into one body, listed in the Browser as `b-1`, `b-2` and so on. FluutCAM groups the triangles into faces, as a STEP file has them: one click picks a whole flat, hole wall or fillet. In the viewport only the borders of these faces are drawn, so a smooth mesh does not look like a net.

To import an STL file and machine it:

1. Open a project and click **Import model**. Pick the `.stl` file. The status bar says how many bodies were imported. FluutCAM also warns that STL files have no unit (see below).
2. Click the model in the viewport or the Browser to select a body. A click on the model picks the whole body. To pick one face, use **Pick** in a toolpath's Geometry tab.
3. In the **Setup** stage click **New 3-axis Setup**. The stock is sized from the mesh. You can also use a body as the stock, as with a STEP file ([Setups, stock and zero](Setups-Stock-and-Zero)).
4. In the **Toolpaths** stage add a 3-D toolpath, for example **Parallel** or **Optimised load 3D**. With nothing picked it machines every body.
5. Click **Calculate all**, then **Simulate** in the Simulate stage, then **Post** ([Calculate and simulate](Calculate-and-Simulate), [Post G-code](Post-G-code)).

Things to know about meshes:

- **Open or damaged meshes** (holes, or edges shared by more than two triangles) are still imported, with the warning `model.geometry.mesh.open`. Toolpaths follow the triangles, but results near the gaps may be wrong. Close the mesh in your modelling program if you can.
- **A file with no usable triangles** fails with `model.import.empty`. A file that is not a real STL file gives an error. It never crashes the program.
- **The unit.** An STL file has no unit, so FluutCAM uses the project's unit (mm or inch) and warns (`model.import.unit_assumed`). The window has no control to change this yet. If the part is the wrong size, undo the import, start a project in the other unit, and import again.
- **How faces are found.** A flat is a face of its own, also where it runs into a fillet. Curved triangles that bend by less than 25 degrees from one to the next are one face. So a ball is one face, and a round hole has one wall if it has 15 or more sides. Some things cannot be told apart:
  - A cylinder and the fillet at its foot, or fillets that run into each other at a corner, are one face.
  - Two flats that meet at less than 25 degrees are one face.
  - A very narrow flat beside a coarse fillet joins the fillet.
  - A coarse curve (fewer than 15 sides in a full turn) gives one face for each side. Export the file with a finer angle setting.
- **What a mesh face can be used for.** Flat faces work like STEP faces: pocket floors, outlines, walls and Setup directions. A round wall can be followed by **2D contour**. A round face of a mesh has no axis, so **Drill** and **Bore** do not take it, and it gives no Setup direction.
- **Re-import** keeps your picks. Faces that did not change are found again, whatever the order of the triangles in the file. A flat that changed is found by its plane. A curved face that changed is reported, and you pick it again. The edges of a mesh have numbers in the order of the file: an edge that lies where it did and goes the same way is found again.
- A mesh is slower to machine than a STEP model (see [Known limits](Known-Limits)). Where you have a choice, STEP gives the best result.

## Where the file goes

A project folder is meant to be self-contained, so you can move or zip it as a whole.

- A file that is already inside the project folder stays where it is. The project refers to it by a path relative to the project file.
- A file from anywhere else is **copied** into the project folder, after FluutCAM has checked that it loads and has bodies. If the folder already has a different file with that name, the copy is named `name-2.step`, `name-3.step` and so on. If it has an identical file, FluutCAM uses that one.
- A **linked model** (`.craftx`) is never copied: the project refers to it where it is, so FluutCAM sees when the design is saved again. See [Linked models](Linked-Models).

Change the original and the copy does not change. When you open the project again, FluutCAM tells you if a model file has changed on disk since it was imported (`model.geometry.changed`). To read the files again, click **Re-import** in the Model stage. It re-imports every model file of the project (one undo step for each). FluutCAM looks for each pick in the new model. A pick it cannot find again is kept, but nothing is calculated with it until you pick again or [confirm it](#when-a-model-file-has-changed). When it is done, FluutCAM shows the same **Model updated** report as for a [linked model](Linked-Models#the-update-report), with one section for each model. The status bar says how many models it read and how many selections it could not find again. There is no choice of a single file yet. The [scripting](Scripting) function `model.reimport` does the same for one file.

A linked model (`.craftx`) is better: FluutCAM notices a new save of the design by itself and offers **Update**, which finds every pick by its name and shows a report of what it found. See [Linked models](Linked-Models).

## When a model file has changed

A pick is stored by a number: "curve 5 of this drawing". One more curve near the beginning of a file gives every later curve another number. So the project also keeps a **fingerprint** of each picked face, edge, curve and body: its kind, its place and its size.

When you open a project whose model file has changed, FluutCAM compares each pick with its fingerprint:

- **The same thing has the number.** The pick stays, with no message.
- **One other thing fits the fingerprint.** The pick moves to it, and the message `model.pick.moved` says so. The move is one undo step.
- **Nothing fits, or several things do.** The pick is **not proven**. The error `model.pick.unproven` names the toolpath or Setup. FluutCAM does not calculate, simulate or post that toolpath. A Setup with such a pick (its bodies, orientation or body stock) stops all of its toolpaths, and those of the Setups based on it that use the same pick.

A face or curve that became longer, or moved by more than a few thousandths of a millimetre, does not fit. A line that now runs the other way does not fit either, because the tool would cut on its other side. A solid must have the same name and size. A layer of a drawing is known by its name, whatever is on it.

To go on, do one of these:

- **Pick again.** Select the toolpath or Setup, take out the old pick and click the right face or curve.
- **Confirm the picks as they are.** Select the toolpath or Setup and look at what is lit up in the viewport. If that is right, click **Confirm picks**: in the ribbon (Model stage, **Import**), on the right-click menu in the Browser, or in the inspector (the button under the messages). It confirms all the picks of that one toolpath, or the Setup's own picks, in one undo step. It is greyed out when a pick is not in the model at all.

A [height tied to the model](Add-a-Toolpath#heights-tied-to-the-model) is a pick too. Its message gives the old height, and the new one if the face is still there. Look at both before you click **Confirm picks**. If the face is gone, choose another reference for the height.

**Re-import** uses the same fingerprints when the file changed while the project was closed. It never says that it found a pick it cannot prove. When the file changes while the project is open, Re-import also has the old model to compare with, so it can follow a face that only changed its size.

A project saved before FluutCAM kept fingerprints has none. If its model file has changed since, none of its picks by number is proven. Picks on the named faces of a [linked model](Linked-Models) are found by their names, as before.

## Units

STEP files and linked models carry their unit. If one does not, FluutCAM takes millimetres and warns when it reads the file (`model.geometry.unit_assumed`) and at each Setup that uses it (`setup.geometry.unit_assumed`): compare the size with your design. DXF, SVG and STL files do not. For those FluutCAM assumes the unit the project shows (mm or inch) and warns that it did (`model.import.unit_assumed`). If the part looks the wrong size, undo the import, start the project in the other unit, and import again. The window does not ask for the unit yet.

## When it goes wrong

A failed import changes nothing: the project and its folder stay as they were. The status bar turns red and says why.

![A failed import](images/import-failed.png)

| You see | Why | What to do |
|---|---|---|
| "not a valid STEP file" and a position in the file | The file is not STEP, or is damaged | Re-export it from your CAD program |
| "... gave no geometry" (`model.import.empty`) | The file loaded and had nothing a toolpath can use, for example an STL file with no usable triangles | Check the file in another program, or export it again |
| "not a readable STL file" | The file is not an STL file, or is damaged | Export it again from your program |
| "...: not a STEP, STL, DXF or SVG file" | The file extension is not one FluutCAM reads | Check the file |
| "cannot read ..." | The file is missing, locked or unreadable | Check the path and permissions |
| "body `...` lost face `...` at ... when its file was read" (`model.geometry.faces_skipped`), or "was lost whole" (`model.geometry.body_skipped`) | The file has a face or a body that FluutCAM cannot read. The model is imported without it, but no toolpath is calculated on that body, since a tool would go through the place | Repair the model at the place in the message, or export it again in another way, and import it again. A Setup that does not need the body can leave it out |
| "body `...` of ... has the id of a body of `...`" | Two imported files give a body the same id. Two STL files do this, because each calls its first body `b-1`. Drawings do not | Not supported yet; use one project per file |
| "cannot copy into ..." | The project folder is not writable | Choose a project folder you can write to |

The [Diagnostics](Diagnostics) page lists every message.

## Next

[Add a Setup](Add-a-Setup)
