# Known limits

FluutCAM is at version 0.1. The path from a STEP file to G-code works, but the window is a first version and much is **not yet** built. This page lists what you will run into. It is checked against the program, and it changes as the program does.

If something you need is not here and does not work, [tell us](https://github.com/martinlong1978/fluutcam/issues).

## The window

The window is a first version. The ribbon drives everything the window can do. These are not yet in the window:

- **More than a first job in the Getting started card.** The card adds a 3-axis Setup and one toolpath of a type you choose; rotary and indexed Setups, more toolpaths and picking faces for a 2-D type are done with the ribbon and the inspector. Its last step is ticked when G-code is written in this session; it does not look at files on disk.
- **Fixtures are wire frames.** The viewport draws a Setup's fixtures as blue outlines, not shaded solids, and you cannot pick or drag them on the model; their sizes are typed in the inspector. A chuck is a cylinder at the start of the stock and a tailstock one at its end; a clamp is a box you place by its corners.
- **The dial** sets the index angle of an indexed Setup only, and the part does not turn until you let go. A rotary Setup has no index angle. The ring sits at the start of the stock and cannot be moved.
- **A factor per axis.** The window sets one scale factor for every axis. A STEP solid or a drawing with arcs cannot take different factors per axis (the Setup says so).
- **A rotary body stock is round.** A body as the stock of a rotary Setup is its bounding cylinder about the axis, not its true shape, so a square bar gives round stock that holds it.
- **Snapping on meshes.** The work zero snaps to the vertices and arc centres of STEP and DXF/SVG models, not to the corners of STL triangles.
- **Picking whole bodies.** A click on the model toggles a whole body, but the pointer lights up only the face or curve under it, not the whole body.
- **Measure, Section view and hidden bodies are not kept.** They last while the project is open and are not saved in it. Measure snaps to corners and circle centres even behind the model, measures nothing on free-form faces, cones or tori, and gives the angle between face normals rather than a chosen side. A section is one plane; it cuts the model and the simulated stock, not the toolpaths, the stock box or the fixtures. Its cut is not a true closed face: the inside is shaded flat, the outline is drawn on the model only, and the inside of an open surface model shows in the cap colour too.
- **Picking in a box.** You click one entity at a time. After an edge, the inspector offers its closed loop.
- **Choosing a post.** The Post stage's list has the built-in posts (`fluut/linuxcnc`, `fluut/grbl`, `fluut/gcode`, `fluut/linuxcnc-4x`) and those in your project's `posts/` folder. Your choice is not saved in the project, and the list starts at `fluut/linuxcnc` each time. A rotary Setup does not choose `fluut/linuxcnc-4x` by itself: pick it in the list.
- **The Library browser.** Tools and Posts in the Library tab are greyed out: browsing and editing those libraries is not built. **Machines** works (below). **Import tools…** and **Import post…** work ([Import tools](Import-Tools), [Import posts](Import-Posts)). A project can refer to a tool library file in any folder (**Add tool library…**, or **Use in this project** after an import), but only by a file path: not a web address and not a network path that starts with `\` or `//`. The reference is a path, so a library that is moved or deleted is reported as missing, and sharing a project means sharing the library file too (or keeping it in the project's `tools/` folder, which Save As copies). An older FluutCAM drops the reference list when it saves such a project. Libraries cannot yet be reordered in the window: edit `tool_libraries` in the project file to change which library wins.
- **Every project has a machine.** A project file written before FluutCAM required one has no `machine` line and does not open: add `machine = "fluut/generic-3axis-router@1"` (or your machine's id) after `units`, as the message says. There is no automatic update of old files. A project whose machine file is missing or has an error does not open either; fix or add the file in the `machines/` folder ([Machines and posts](Machines-and-Posts#the-projects-machine)). There is one machine per project: a Setup cannot have a machine of its own, and a `machine` line in a Setup is ignored with a warning. Rotary and indexed Setups need a project machine with a rotary axis.
- **The Machines window** ([Machines and posts](Machines-and-Posts)) edits the machines in the open project's `machines/` folder only; there is no folder of machines shared by all projects yet. Built-in machines are read-only: make a copy. The form has the main fields only: gear ranges and `post_overrides` are kept in the file but edited by hand. While the project uses a machine its id cannot change. A machine cannot be deleted or renamed as a file in the window: do that in the `machines/` folder and open the project again. The window's **Undo change** is its own: the project's Undo does not undo a saved machine file. The **Default post** is stored in the machine but does not choose the post on the Post stage. The rotary axis's direction and clamp codes are stored, but the built-in posts do not write them yet. The help beside each field is a hover text for now. A calculated toolpath is not marked out of date when its machine changes; the speed and feed checks show the new limits at once, and **Calculate** uses them.
- **Choosing one model file to re-import.** **Re-import** reads every model file of the project. A [linked model](Linked-Models) is updated on its own with **Update** in the Model panel.
- **A running window does not take a linked file over.** `fluutcam file.craftx` always opens a new window, even when FluutCAM is already open.
- **A folder choice when posting.** The Post dialog names the first file; a post that writes more files numbers them beside it (`name.2.ngc`).
- **Picking the unit when importing** a DXF, SVG or STL file. FluutCAM assumes the project's unit and warns.
- **Running scripts.** Scripts run from the command line ([Scripting](Scripting)).
- **Keeping the window's layout, theme and other choices.** The window starts with the default layout and the dark theme.
- **Languages other than English.** All the text goes through a catalog ready for translation, but only English ships.

Small thing you may notice: some error messages, such as a bad STEP file, show internal wording.

## Importing

- **Tool libraries.** Fusion tool-library `.json` files import from the command line (`fluut tools import`, [Import tools](Import-Tools)); in the window use **Import tools…** on the Library tab. Vectric `.vtdb` tool databases do not import yet: the layout of that file is not public. Fusion's JSON is not a published specification, so check imported tools. Tool types without a FluutCAM shape (dovetail, lollipop, thread mill, reamer and others) are left out; an import never changes an existing library.

- **STL files (meshes).** They import as bodies and can be machined, with these limits:
  - Faces are not grouped. Each triangle is its own face, so picking a face picks one triangle.
  - Drops on a mesh are about 100 times slower than on exact STEP faces, so 3-D toolpaths on a detailed mesh take much longer.
  - Very large meshes (about a million triangles) use a lot of memory.
  - Re-import keeps your picks only while the triangles of the file keep their order.
  - An open or non-manifold mesh imports with the warning `model.geometry.mesh.open`; results near the gaps may be wrong.
  - STL has no unit. FluutCAM uses the project's unit and warns, and the window has no control to change it yet.
- **Two files with the same body ids** (two DXF files, each with a `b-1`) cannot be in one project. The second import is refused.
- DXF and SVG import gives curves. You pick them for a 2-D toolpath in pick mode.
- **Vectric posts** (`.pp`) import with **Import post…** on the Library tab or with `fluut posts import` ([Import posts](Import-Posts)). **Use this post** works only for a post saved in the `posts/` folder beside the open project; a post saved elsewhere is not found, and the choice of post is not saved in the project. A `posts/` folder shared by all your projects is not wired in. The conversion follows the documented format and has not yet been compared with G-code written by Vectric software from the same post, so check the first program from an imported post. Posts with inverse-time feeds (`INVERSE_TIME_MODE`), spindle speed steps (`SPINDLE_SPEED_RANGE`), scripts, or no units are refused. Laser blocks, and placeholders FluutCAM has no value for (file name, material size, tool lists), are left out with a warning. Wider-than-number field widths (space padding) are not written, and lines are trimmed. An imported post is standalone: it does not extend a built-in post. A post imported before FluutCAM asked every post for its program end posts with a warning to import it again (its footer is taken as the end).
- Importing machines from other CAM programs is not available: make one in the Machines window ([Machines and posts](Machines-and-Posts)). Tools import from Fusion and posts from Vectric (above).

## Setups

- A new rotary or indexed Setup assumes the part lies along the X axis through the model origin. For any other axis, set the rotary axis in the Orientation group.
- **Stock.** A 3-axis Setup calculates with a block of stock, a rotary one with a cylinder, an indexed one with either. Stock taken from a body of the model works in 3-axis Setups only.
- **5-axis.** Not yet. FluutCAM supports one rotary axis (A): rotary Setups (simultaneous) and indexed Setups (the part turned to an angle, then 3-axis). Two-angle indexing (3+2) and simultaneous 5-axis are planned. The rotary axis must be parallel to X; a machine whose only rotary axis is parallel to Y (a B axis) is not supported yet, and a rotary Setup on it says so.
- **Fixtures** (a chuck, a tailstock, clamps on the rotary) are part of a rotary or indexed Setup, edited in the **Fixtures** group of the inspector, in the project file and in scripts. They raise the height the tool rises to before a turn, and the simulation of a rotary or indexed Setup reports a toolpath that meets one (`sim.fixture`). That check is conservative: a clamp counts as its bounding box (in a rotary Setup, the box of the clamp turned to the A of each place checked), the tool as a plain cylinder, and arcs are checked at their ends only. A vice or fixture that does not turn with A is not modelled; import it as a body of the model.
- A tool with no `overall_length` is checked at its tip only when the Z travel is checked before a turn, and its holder cannot be placed, so neither calculation nor simulation keeps toolpaths clear of it. You get the warning `cam.tool.length_missing` once per tool; enter the overall length in the tool to remove it.

## Calculating

- **The stock that later toolpaths see is a close estimate, never less than the real material.** Every toolpath takes what it cuts out of the stock for the toolpaths after it, and for the next Setup. Finishing and rotary toolpaths are followed on a grid of cells at least 0.2 mm wide (wider on large stock, up to about a million cells), so next to a wall or under the edge of a pass the stock can stand up to about a cell higher than the real material. Rest roughing after a finishing toolpath sees the finishing only to that grid, and does not cut material less than a cell wide beside what the finishing cut. A Setup at an angle that is not a multiple of 90° to the one it carries on from starts from the old stock as boxes, cut down by the grid turned into its frame.
- **The holder and the shank against the stock.** Calculation keeps the holder, a shank wider than the cutter and the cutter above its flute length off the model and off the stock ([Calculate and simulate](Calculate-and-Simulate#the-holder-and-the-shank)). The stock is what the earlier toolpaths left (all of them, finishing and rotary ones too) and what the toolpath's own earlier passes cut, taken 20 mm of cutting at a time: within those 20 mm the check sees the stock as it was at their start, so a holder passing over material that the same 20 mm cut a moment before can be trimmed there. As the stock is never less than the material, the check errs on the safe side: it can leave out a few moves near a wall that **Simulate** finds clear. A stock from a body counts as its box. A vise and clamps are not checked. **Simulate** checks the holder and shank against the stock as it is cut. Each part is a plain cylinder (a tapered holder counts as its widest diameter). Where a toolpath cuts into the model on purpose, as a 2-D toolpath can when the model does not have that feature, those places are not checked. In a rotary Setup the check errs by up to 0.05 mm on the safe side. Moves that are left out are bridged at the lowest height that clears the whole tool, and the tool plunges back in at the plunge feed, without a ramp. That height errs on the safe side: the model counts by the boxes round its faces where they are far below it (closer in, by the tool's real shape), and beside a wall the cutter counts 0.02 mm narrower, so a bridge can clear a wall the cut itself only touches by that much. In a rotary Setup the bridge counts the model at its true radius near the gap (exactly for round faces about the rotary axis and for flat faces, within 0.01 mm for other faces), and only at the angles A turns through while the tool is within reach of it; a feature beside the tool counts as if it were under it, and the stock counts at every angle. Where a bridge turns A as it moves along X it is worked out in steps of 0.2 mm, so next to a steep face it can be a few hundredths of a millimetre higher than it needs to be. A 2-D toolpath that cuts a feature the model does not have bridges over the model there, usually at the clearance height. The places are named in the warning but not marked in the viewport, and the tool is never tilted to reach them.
- **Results are not saved.** FluutCAM does not keep calculated paths with the project yet. Open a project and calculate again.
- **Rare failures in thin or touching 2-D shapes.** Very thin features, or shapes that touch along an edge, can make a 2-D region calculation fail. It then reports `cam.region.offset_failed` or `cam.region.boolean_failed` instead of producing a wrong path. Try a slightly different stepover or tolerance, and report the project.
- Most of the 22 toolpath types are tested on small reference parts. Treat a toolpath type you have not used before with care, and simulate it.

## Simulating

- **Rotary simulation is slower.** Each turn of A is cut as many short chords, and a flat or bull tool tilted by A needs a slower intersection test: the `shaft` example takes about 4 seconds at the default 0.2 mm rays and about 15 at 0.1 mm, and a bigger job proportionally longer. The progress bar moves and **Cancel** stops it at any time.
- **Rotary checks look out from the axis.** The gouge and rest checks of a rotary Setup measure along the radius, on lines from the rotary axis at every angle round the part, no further apart than the simulation's resolution at the stock's surface. Gouges are also looked for from above, below and both sides (every 90°), as before. A surface that none of these reach is not checked: in a deep, narrow slot whose walls are parallel, only the middle of the floor can be seen from the axis, so where the slot lies between the top and a side, a gouge beside its walls is not found. Rest beside the walls of such a slot is not measured, whichever way it faces.
- **Machine axes during a rotary simulation** shows the tool on the machine-axes drawing, but the stock does not turn with A.
- **Machine axes** is a choice of the window, not of the project: every new window starts with toolpaths wrapped round the part. The drawing turns A the way FluutCAM calculates it; the rotary axis's direction stored in a machine does not change the drawing.
- The simulation is an approximation at its resolution (0.2 mm by default); it does not model clamps or machine limits, or what the controller does.

## Posting

- The built-in posts write **millimetres** whatever unit the project shows.
- The built-in posts are plain G-code, LinuxCNC, Grbl and LinuxCNC with a rotary axis. There is no Fanuc, Mach3 or similar post yet; you can write one that extends `fluut/gcode` ([Machines and posts](Machines-and-Posts)).
- The check of the codes a controller accepts reads each line on its own. It does not check which codes may share a line (later posts add that).
- Names and notes in other characters than the controller reads are written with the nearest plain letters from a fixed table: common European letters and signs. A character outside it, such as one of Chinese or Japanese, stops the post until you rename what holds it or add a replacement in `output.substitute_values`. A Setup's name changed this way is reported "In the program", not under the Setup.
- Mach3's `//` comments are not a comment form FluutCAM declares yet; posts for Mach3 use parentheses.
- Toolpaths always turn the spindle clockwise (`M3`), so no post declares a counter-clockwise spindle (`M4`). There is no air coolant kind. A post's highest feed (`feed.max`) is not checked for rotary feeds in degrees per minute or inverse time.
- Where a post refuses something else as well, such as the machine's tool change style, only that refusal is reported: the program stops there, so the codes in its later lines are not checked until it is fixed.
- When a post is imported, its lines are read with sample values (a number, a word of text for a name). A line that fails only with some values, such as a tool name with brackets written outside a comment, is not named at import; posting still stops on it.
- A rotary or indexed Setup needs `fluut/linuxcnc-4x`. The list offers it, but the window does not choose it for you.
- A folder of machines, posts and tools shared by all projects is not wired in yet. Put copies in each project's folders.

## Saving and recovery

- The undo history is not saved with the project.

## Platforms

- macOS: FluutCAM is not notarised, so the first start needs the steps in [Install](Install).
- Linux: the file dialogs use the desktop portal (`xdg-desktop-portal`), so a desktop without one shows no dialog.
- There is no automatic update, by design; see [Settings and updates](Settings-and-Updates). A build made without the signing key cannot even check; at the moment none has the key.

## How this page is kept

When a planned feature is built, its line moves out of this page and into the pages that describe it. When you find a limit that is not listed, add it here.
