# Setups, stock and work zero

A **Setup** holds everything the toolpaths in it share: which bodies are machined, how the part is turned relative to the machine, the stock, the work zero and the material. The machine is the project's. This page explains each part. You change most of them in the window, in the inspector of the Setup (see [Add a Setup](Add-a-Setup)). The sections below also show how each one is written in the project file, which you only need if you prefer a text editor or want to script a change. If you edit the `.fluut` file in a text editor, close the project in FluutCAM first, or reopen it afterwards.

See [Add a Setup](Add-a-Setup) for adding one from the window.

## The project file

The file is TOML. A Setup is a `[[setup]]` table, and its toolpaths are `[[setup.toolpath]]` tables inside it. A 3-axis Setup looks like this (from the reference project `block`):

```toml
[[setup]]
id       = "s1"
name     = "Top"
kind     = "three_axis"
material = "MDF"
stock    = { kind = "block", margin = [5, 5, 0] }
zero     = { method = "stock_top_corner", corner = "front_left" }
```

All lengths in the file are millimetres, whatever unit the project shows. A key a Setup leaves out takes a default, or, for a Setup based on another, the parent's value.

## Edit in the window

Select a Setup in the Browser and use its inspector. The lists offer only choices that work for the Setup:

- **Stock.** A 3-axis Setup offers a block by margin, a block of a fixed size, and a body of the model. A rotary or indexed Setup offers a cylinder, or a body of the model. A Setup based on another also offers "Material left by Setup 1" (the stock kind `from_previous`).
- **Kind.** Rotary and Indexed share their values. Changing to or from 3-axis also rewrites the orientation, the work zero, the stock and the clearance to the defaults of the new kind (one undo step).
- **Bodies.** A check box for each body, and **Pick** to choose on the model.
- **Scale and mirror.** **Scale, all axes** takes one factor for the model (for example `25.4` for a model drawn in inches). **Mirror X**, **Mirror Y** and **Mirror Z** flip the model across the model's own planes. Both are about the model's origin, and the Setup's stock, zero and handles follow.
- **Orientation.** The tool axis and X axis, or the model axis laid along the machine's rotary axis (**Model axis along A (X)**, named from the project's machine) and the A = 0 direction. A list of model directions, or **Pick** a face, an edge or an axis arrow of the model. **A = 0 toward** offers only the directions square to the rotary axis, and a new rotary axis brings a valid A = 0 direction in the same undo step.
- **Work zero.** A 3-axis Setup offers the four top corners, the centre of the top, the four bottom corners, and a point on the model. A rotary or indexed Setup offers the left end, the right end, or a position along the axis.
- **Inherited values.** In a Setup based on another, each list starts with the inheritance, "From Setup 1 (value)", shown muted while the value is the parent's. Choose another entry to override it, and the first entry to take the parent's back. An inherited number or check box is muted with "from Setup 1" under it; one of the Setup's own has **Use Setup 1's value**. "Material left by Setup 1" in the **Stock** list is a kind of stock (the material the parent's toolpaths left), not the inheritance of the parent's stock.

- **Fixtures.** What holds the stock: add a clamp or a vise, and in a rotary or indexed Setup a chuck or a tailstock, and edit or remove each one. See [Fixtures](#fixtures) below.
- **Handles.** Drag the work zero, the block margins or size, a cylinder's radius and length, and the index angle of an indexed Setup on the model. The work zero also snaps to the model's vertices and the centres of its arcs and circles. See [Add a Setup](Add-a-Setup).

Lengths follow the project unit. Each change is one undo step.

## Kinds

`kind` is `three_axis`, `rotary`, `indexed` or `sheet`. [Add a Setup](Add-a-Setup) explains when to use the first three. `sheet` is for flat material without a model: see [A sheet](#a-sheet).

## Machine and material

- A Setup has no `machine` key: every Setup uses the project's machine, which the project file names after `units` (`machine = "fluut/generic-3axis-router@1"`). See [Machines and posts](Machines-and-Posts#the-projects-machine). A `machine` line in a Setup is ignored with a warning.
- `material = "MDF"` picks the cutting data (feeds, speeds, stepover, step-down) of the tools: a tool's preset for that material. A toolpath whose tool has no preset for the material cannot find its feeds and reports "has no value and the tool has no preset for the Setup's material". See [Tools](Tools).
- `work_offset = "G54"` is the work coordinate system the program selects. It must be one the post can write: `fluut/gcode`, `fluut/linuxcnc` and `fluut/reprap` have `G54` to `G59.3`, `fluut/grbl` has `G54` to `G59`, `fluut/marlin` has `G54` only, and `fluut/pathpilot` and `fluut/planetcnc` have `G54.1 P1` to `P500` as well; the others are on the pages of their controllers ([Work offsets](Machines-and-Posts#work-offsets)). In the window, the **Work offset** list holds the offsets of the post chosen in the Post stage. If the Setup's offset is not one of them, the inspector shows "The post … cannot write the work offset …", and posting with that post stops.

## Bodies

`geometry = { bodies = ["b-494"] }` limits the Setup to some of the model's bodies. Leave it out to machine every body of every imported file. In the window, use the **Bodies** group. A Setup can also scale and mirror the model: `scale = [1, 1, 1]`, `mirror = [false, false, false]` (factors per axis, and a flip per axis, about the model's origin). In the window, use **Scale and mirror**. The window sets one factor for every axis. A STEP solid, or a drawing with arcs and circles, only takes the same factor on every axis (a mirror is fine): with different factors the Setup shows "cannot be scaled by different factors per axis". A file with a factor per axis shows each one in the inspector. The default, all ones and no mirror, is not written.

## Orientation

Orientation says how the model sits relative to the machine's axes.

**3-axis.** `orientation = { tool_axis = "+Z", x_axis = "+X" }`. The tool axis is the direction the tool points down from; the X axis is the direction the machine's X runs along the model. The default is +Z and +X: the model as you imported it. Each can be a model axis (`"+X"`, `"-Y"`, `"+Z"` and so on) or a face (`{ face = "f-3" }`), which uses that face's direction. To cut the underside of a part, point the tool axis the other way.

**Rotary and indexed.** `orientation = { rotary_axis = "+X", a_zero_toward = "+Z" }`. The rotary axis is the line the part turns about; give a model axis or a round face (`{ face = "f-354.0" }`) whose axis it is. `a_zero_toward` is the direction in the model that points up (+Z of the work frame) when the rotary axis is at A = 0. The default is +Z. It must not lie along the rotary axis: a file that has one shows the finding `setup.orientation.invalid`, and the window offers only valid directions.

FluutCAM lays `rotary_axis` along X of the work frame, which is the machine's rotary axis parallel to X (A on most machines). The machine's own axes come from its definition (`[[axis.rotary]]` with `parallel_to`). A machine whose only rotary axis is parallel to Y (a B axis) is not supported yet; the Setup says so.

In the window, use the **Orientation** group: choose a model direction from the list, or click **Pick** and click a flat face, a round face, an edge, or one of the model's axis arrows at the work zero (dashed arrows are the minus directions). The window stores the face or edge id for you. To write one by hand, click the face in the viewport: its id shows at the top left ("Face f-494.10").

## Stock

`stock` is the raw material:

| Stock | Written as | Use |
|---|---|---|
| Block | `{ kind = "block", margin = [2, 2, 1] }` | A box: the model's size plus a margin in X, on each side, in Y, on each side, and on top |
| Block of a given size | `{ kind = "block", size = [100, 80, 20] }` | A box of that size, centred on the model in X and Y, with its bottom at the model's bottom |
| Cylinder | `{ kind = "cylinder", radius = 26, length = 120 }` | Round stock around the rotary axis |
| Body | `{ kind = "body", body = "b-12" }` | A body of the model as the stock, such as a casting. The body is never machined |
| From previous | `{ kind = "from_previous" }` | The material left after the parent Setup's toolpaths. Needs `based_on` |

A 3-axis Setup defaults to a block, a rotary or indexed one to a cylinder, and a Setup with `based_on` to `from_previous`.

Not every kind works in every Setup yet. A 3-axis Setup calculates with a block or a body. A rotary Setup needs a cylinder. An indexed Setup takes a block or a cylinder. A `body` stock works in all three kinds, and the body is never machined. In a 3-axis Setup the stock is the box of the body in the Setup's frame. In an indexed Setup it is that box too, at A = 0. In a rotary Setup it is the **bounding cylinder** of the body about the rotary axis: as long as the body along the axis, and as wide as its farthest point from the axis. A body that is not round, such as a square bar or a casting, therefore gives round stock that holds it, with more material than the body has. See [Known limits](Known-Limits).

## Work zero

The work zero is the point where the machine's X, Y and Z are zero. You set the same point on the machine, with your probe or by touching off, so the program and the machine agree.

| For | Written as | Meaning |
|---|---|---|
| 3-axis | `{ method = "stock_top_corner", corner = "front_left" }` | The top corner of the stock. The corner is `front_left`, `front_right`, `back_left` or `back_right`, seen from above with front toward -Y |
| 3-axis | `{ method = "stock_bottom_corner", corner = "back_right" }` | The bottom corner |
| 3-axis | `{ method = "stock_top_centre" }` | The centre of the stock's top |
| 3-axis | `{ method = "point", at = [10, 20, 0] }` | A point in the model |
| Rotary, indexed | `{ x = "stock_left" }` | On the rotary axis, at the left end of the stock. `"stock_right"` or a number also work |

In the window, dragging the work zero handle also snaps to the model's vertices and to the centres of its arcs and circles (a 3-axis Setup writes `point` with that place; a rotary or indexed Setup writes the X along the axis, since its zero stays on the axis). Meshes (STL) have no such points: every triangle corner would be one.

**One work offset, one zero.** Two Setups of one program with the same work offset must have their work zero at the same place on the part, or a **Manual NC** stop between them where you set the zero again. Else posting stops with `setup.zero.shared_offset`, and the first toolpath of the second Setup has the same text as a warning ([Post G-code](Post-G-code#from-one-setup-to-the-next)).

Rotary and indexed zeros always lie on the rotary axis in Y and Z. Putting the zero there means every rotary and indexed Setup on the same fixture can share one work offset: indexing never moves the zero.

## Clearance

`clearance` is the safe height for the longest moves. For 3-axis Setups it is a plane above the stock: `clearance = { kind = "plane", offset = 10 }` (the default, 10 mm above the stock top). For rotary and indexed Setups it is a cylinder around the axis: `clearance = { kind = "cylinder", radius = 35 }`. The cylinder must be larger than the stock, or FluutCAM stops with "the clearance cylinder must lie outside the stock".

## Fixtures

Tell FluutCAM what holds the stock, and every toolpath of the Setup goes over it between cuts. **Calculate** and **Simulate** say when a cut would run into it. A Setup can have several fixtures:

| Fixture | In | What it is |
|---|---|---|
| **Clamp** | every Setup | A box between two corners |
| **Vise** | every Setup | Two jaws, on both sides of the stock |
| **Chuck** | rotary and indexed Setups | A cylinder about the axis against the start of the stock |
| **Tailstock** | rotary and indexed Setups | A cylinder or a cone about the axis against the end of the stock |

**To add one,** click **Add fixture** on the Setup tab of the ribbon, in the menu of the Setup or in the menu **⋯** of its inspector, or use the **Add** list of the **Fixtures** group. It starts at a size that fits the stock. Change the numbers to match yours.

![A 3-axis Setup held in a vise](images/setup-vise.png)

**In the inspector.** The group starts with **In use** (how many fixtures, and where the list comes from), the **Add** list and **Remove all fixtures**. Below come the fixtures in order, each with a **Remove** button and its fields, in the project unit:

- Clamp: **Min X**, **Min Y**, **Min Z** and **Max X**, **Max Y**, **Max Z**, the two corners of the box in the Setup's work frame. A new one stands against the +Y side of the stock.
- Vise: **Opens** is the direction the jaws move in, along X or along Y. **Opening** is the distance between them; leave it empty and they close on the stock, also when you change the stock. **Jaw width**, **Jaw height** and **Jaw thickness** are the size of each jaw. **Holds** is how much of the stock's height the jaws hold, from its bottom up. A new one holds the lower 10 mm of the stock, or half its height if the stock is thin, on the two sides that are nearest to each other.
- Chuck: **Diameter** and **Length**. A new one is three times the stock's radius wide.
- Tailstock: **Diameter**, **Length** and **Tip diameter** (leave it empty for a plain cylinder).

An entry is checked as the project file is: sizes must be above 0, the tip diameter must not be negative, and each maximum of a clamp must be above its minimum. A refused entry shows the reason under the row and changes nothing. Each add, remove and edit is one undo step.

**Turns with A.** In a rotary or indexed Setup a clamp and a vise have this switch. On means that the fixture turns with the part; its position is the one at A = 0. Off means that it stands on the machine table and stays there when the part turns: a stand, or a vise beside the rotary axis. A new clamp has it on, a new vise off. A chuck and a tailstock always turn.

![Fixtures of an indexed Setup, drawn as wire frames, and the index angle dial](images/setup-fixtures.png)

The list is inherited as a whole. In a Setup based on another that has no list of its own, **In use** and the fixtures are muted, with "from" and the parent's name. Editing any of them, or clicking **Make a local copy**, gives the Setup its own copy; **Remove all fixtures** gives it an empty list, which overrides the parent's. **Use Top's value** (with the parent's name) under **In use** takes the parent's list back.

The viewport draws the fixtures of the selected Setup as blue wire frames. They are drawings for orientation, not solids; you cannot pick them.

**What the toolpaths do.** Between two cuts the tool goes over a fixture that is in its way, higher than the fixture by the toolpath's **Safety distance**, and comes straight down again. The holder and the shank count too. Every toolpath starts and ends above all the fixtures of its Setup. If the clearance height is not above them, the toolpath starts and ends higher than you set, and has a warning (`cam.fixture.clearance`).

The cuts themselves do not change. If a cut, a lead or a plunge runs into a fixture, the toolpath has a warning (`cam.fixture.cut`) after **Calculate**, and **Simulate** gives an error with the place (`sim.fixture`).

Before the part turns, the tool rises to the largest distance from the axis of the stock, the part and any turning fixture it can reach, or to the top of a fixture on the table if that is higher, plus the clearance offset. The tool can reach a turning fixture when the fixture lies within the stock's length, widened at both ends by the tool's radius.

**What turns against what stands on the table.** With a rotary axis, the stock, the part, the chuck, the tailstock and the fixtures that turn with A must also miss every fixture that stands on the table. FluutCAM checks the whole turn, not only where it ends: the turn to the index angle of an indexed Setup, and every turn in the moves of a rotary Setup. A touch is allowed: a round bar can turn in jaws that just touch it.

What counts is what stands on the table while A turns. Nobody can touch the machine while a program runs, so a fixture is there from the last stop before its Setup to the first stop after it. A stop is a **Manual NC** toolpath of the kind **Stop**. An optional stop does not count, because it can be switched off on the machine, and a tool change does not count either. So:

- **A vise that holds the block at one index angle** gives no message by itself. The jaws touch the stock, but nothing turns while they are closed.
- **Two indexed Setups with a vise in one program** do give a message: the block would turn over in the closed vise. Add a stop at the end of the first Setup, to open the vise before the turn, and one at the start of the second, to close it after the turn. Or make a program for each Setup.
- **A stand or a clamp near the part** gives a message when a corner of the stock comes round into it.
- **The first Setup that turns** starts from an angle that FluutCAM does not know. A fixture that holds the part there is not reported. For any other one that some angle would bring the part into, you get a warning: turn A to the index angle before you start the program.

The message (`setup.fixtures.turn`) names the fixture, what meets it, the angle and the place. After **Calculate** it is a warning. In **Simulate** it is an error if it happens in any case, and a warning if it depends on something, for example on whether the Setups are in one program. **Post** stops with an error when the hit is certain in the program you make. When an earlier toolpath may have cut the material away, it is a warning; **Simulate** knows the material that is left and decides.

A fixture that reaches into the stock as it lies in the Setup, by more than 0.1 mm, has a warning of its own (`setup.fixtures.overlap`): its size or its place is wrong.

**From one Setup to the next.** If the next Setup needs the part held another way, a program of both needs a **Manual NC** stop between them, or it is not written (`setup.part.turned`). In one program the tool goes from the end of one Setup to the start of the next above the fixtures of both ([Post G-code](Post-G-code#from-one-setup-to-the-next)). If the two have different clamps or vises and there is no stop to change them, there is a warning (`setup.fixtures.change`). A toolpath that runs into a fixture that an earlier Setup left on the table has the warning `setup.fixtures.left`.

**In the file.** Sizes are in millimetres.

```toml
fixtures = [
  { kind = "vise", opens = "Y", width = 100, height = 40, thickness = 20, depth = 8 },
  { kind = "clamp", min = [40, -35, -6], max = [55, 35, 6], turns = false },
  { kind = "chuck", diameter = 120, length = 40 },
  { kind = "tailstock", diameter = 30, length = 25, tip_diameter = 8 },
]
```

- `depth` of a vise is **Holds**. `opening` is optional: without it the jaws touch the stock.
- `turns = false` is **Turns with A** switched off. Without `turns` a clamp or a vise turns. In a 3-axis Setup it makes no difference.
- A chuck reaches `length` out from the lowest X of the stock, a tailstock from the highest X. `diameter` of a tailstock is its width at the far end.

FluutCAM writes the list on one line when it saves the project. An empty list, `fixtures = []`, means none, also in a Setup based on one with fixtures. A chuck and a tailstock in a 3-axis Setup are ignored, with a warning. Scripts can set `fixtures` too.

## Index angle

An indexed Setup turns the part to an angle and locks it: `index_angle = { mode = "absolute", value = 180 }`. A `relative` angle adds to the parent Setup's angle: `{ mode = "relative", value = 90 }`. At the start of the Setup the program turns the A axis, after lifting the tool clear of the stock.

In the window, type the angle in **Index angle**, or drag the **dial** on the model: a ring round the rotary axis at the start of the stock, with an orange pointer where the part's own +Z direction is. Drag the pointer round the ring and the angle follows your cursor, in steps of 5 degrees; hold Shift for steps of 1 degree, or Alt for no steps. Near 0, 90, 180 and 270 degrees the pointer always takes the exact angle. Nothing changes until you let go, and then the change is one undo step. For a relative angle the dial shows and sets the resulting angle, and writes it relative to the parent's. See [Add a Setup](Add-a-Setup).

## Based on another Setup

`based_on = "s1"` names an earlier Setup. Keys the new Setup leaves out come from the parent, and follow later changes to the parent. The parent must come first in the file. Toolpaths are never inherited. When a Setup has `stock = { kind = "from_previous" }`, it keeps the parent's bodies, scale, rotary axis and work zero, and may change only its kind, index angle and clearance. Anything else is an error, because the carried-over stock would no longer line up with the part.

The reference project `flipside` is a worked example: two indexed Setups, 0 and 180 degrees, the second based on the first.

### The stock it carries on

A Setup with stock "from previous" starts from the material its parent's toolpaths left, turned by the difference of their index angles (a 3-axis or rotary Setup counts as 0 degrees). Its toolpaths with **Rest from** set to `previous` cut only that material, and toolpaths that link over the stock keep their rapids above it. The stock is never less than the material really left, so a rapid never goes into material; where it is not exact it holds a little more, and a roughing can cut some air there:

- **Same angle:** the stock as the parent left it.
- **Half turn (180 degrees):** exact, turned over.
- **Quarter turn (90 or 270 degrees):** the parent's walls along the rotary axis are floors of the new Setup. Walls a 2-D or roughing toolpath cut there are exact, so a rest roughing does not cut again the faces the parent cut. Walls only a finishing toolpath cut are known to a grid cell (at least 0.2 mm), and sloped or curved walls to slices up to 1 mm high.
- **Other angles:** the faces the parent cut are where they were cut, also under an overhang. Flat floors, and walls along or across the rotary axis, that a 2-D or roughing toolpath cut are exact to 0.001 mm. Walls that run at a slant to the axis, and round ones, can stand up to one grid cell (at least 0.2 mm) further out along the axis. Faces only a finishing toolpath cut are known to a grid cell.
- **After a rotary Setup:** the shape the rotary toolpaths left, with its flats and slots all round, to a grid cell.
- **A chain of Setups:** the stock of every earlier Setup is turned once, from its own angle, so the error does not grow from Setup to Setup. Where the cuts of two Setups meet, heights are told apart to 0.5 mm.

A 2-D or 3-D rest roughing does not cut material thinner than twice the tolerance, above a level or beside a wall, because each toolpath can leave up to its tolerance on the faces it cut. The tolerance is the largest of its own **Machining tolerance** and those of all the toolpaths that left the stock, in this Setup and in the ones it carries on from.

When the parent changes (its index angle, its stock, or a toolpath that cuts), the new Setup's toolpaths that use the stock are out of date, and **Calculate** calculates the parent's toolpaths first.

## A sheet

A **Sheet** is a Setup for flat material: a panel, a sign, parts cut out of plywood. It needs no 3D model. You give the size of the sheet, and the toolpaths follow the curves of a drawing (DXF or SVG).

[Add a Sheet](Add-a-Setup#add-a-sheet) shows how to make one in the window. You can also make it with a [script](Scripting#make-a-sheet), or write it in the project file:

```toml
[[setup]]
id          = "s1"
name        = "Front"
kind        = "sheet"
material    = "Plywood"
sheet       = { width = 600, length = 400, thickness = 12 }
zero        = { method = "sheet", at = "front_left", z = "top" }
cut_through = 0.3
clearance   = { kind = "plane", offset = 10 }
```

| Key | Meaning |
|---|---|
| `sheet` | The size: `width` in X, `length` in Y, `thickness` in Z, each above 0. A Sheet that lacks one opens, but it is an error and nothing is calculated on it |
| `zero` | The work zero. `at` is a corner (`front_left`, `front_right`, `back_left`, `back_right`), the middle of an edge (`front`, `back`, `left`, `right`) or `centre`. `z` is `top` (the top of the sheet) or `table` (the table under it). Without `zero` it is the front left corner, on the top |
| `cut_through` | How far a tool may go below the sheet, into the table. Without it: 0, so nothing cuts the table |

A project with a Sheet is written as `fluut.project/1.5`. `geometry`, `orientation`, `index_angle` and `stock` are for Setups with a model: a file that has one of them in a Sheet does not open, and the message names the key.

**What lies on it.** Only the [artwork](#artwork-on-a-sheet) that you place on this Sheet. Bodies of a STEP or STL file are not on a Sheet.

**A new work zero moves nothing.** The artwork and the clamps are measured from the front left corner of the sheet, on its top, and not from the work zero. Another `zero` changes only the numbers in the program. So the corners of a clamp in a Sheet are measured from there too.

**Check Z zero before you cut.** If the program has its zero on the table and you touch off on the top, the tool goes too high by the thickness of the sheet. The other way round, it cuts that deep into the table. So the head of the program says it in words:

```
(Front: sheet 600 x 400 x 12 mm)
(G54 X0 Y0 is the front left corner of the sheet)
(G54 Z0 is the TOP of the sheet, not the table)
```

**How deep a tool may go.** After the calculation FluutCAM looks for the lowest point of the whole path: cuts, the point of a drill, V-carving, leads, ramps and helixes. If it is more than `cut_through` below the sheet, that is the error `cam.sheet.below_limit`. The toolpath is not calculated, and no program can be written. Exactly the allowed depth is fine. The same check runs again when you post. It does not depend on where Z zero is. If a toolpath goes into the table as far as you allowed, there is the warning `cam.sheet.cuts_table`. The text of a **Manual NC** toolpath is not checked: what it does is up to you.

**You type every depth.** A drawing does not say how deep to cut. So a new toolpath on a Sheet has no depth, and it does not calculate until it has one (`param.sheet.depth` names the field):

| Type | Its depth |
|---|---|
| 2D contour | **Bottom** height. A new one cuts through the sheet (`stock_bottom`) |
| 2D pocket, 2D optimised load, Face, Bore, Drill, Trace | **Bottom** height. For a Trace that follows the curve: **Curve depth** |
| Engrave | **Max depth** |
| 2D chamfer | **Chamfer width** |

For heights use `stock_top`, the top of the sheet, and `stock_bottom`, its underside. Both follow a new thickness. `model_top`, `model_bottom`, `work_zero` and heights tied to a model are refused (`param.heights.reference.sheet`).

**Types.** All 2-D types, the hole types and Manual NC run on a Sheet. The 3-D types need a model and the rotary types a rotary axis: they are refused with the reason.

**Simulation.** There is no model to compare with, so the simulation cannot tell you that a cut is too deep in the drawing. It says so (`sim.part.none`). The holder, the fixtures and the stock are checked as in a 3-axis Setup.

**Inlays.** The pocket and the plug of an [inlay](Make-an-Inlay) each lie on a Sheet, on two or on the same one.

**Based on another.** A Sheet can be based on another Sheet, and starts with a full sheet of the same size. It starts without artwork. A Sheet and a Setup of another kind cannot be based on each other. Each Sheet is a piece of material of its own: one program for two Sheets with the same work offset needs a **Manual NC** stop between them (`setup.sheet.change`, [Post G-code](Post-G-code#from-one-setup-to-the-next)).

### Artwork on a Sheet

**Artwork** is a drawing that you imported, or some layers of it. One artwork can lie on several Sheets, each time in another place. [Place artwork on a Sheet](Place-Artwork) shows how to do it in the window. In the project file:

```toml
[[artwork]]
id     = "a1"
name   = "Border"
kind   = "file"
source = "g1"
layers = ["Frame"]

[[setup]]
id    = "s1"
kind  = "sheet"
sheet = { width = 600, length = 400, thickness = 12 }

  [[setup.artwork]]
  artwork = "a1"
  anchor  = "centre"
  at      = [0, 25]
  turn    = 90
```

| Key | Meaning |
|---|---|
| `source` | The imported file, a DXF or SVG `[[geometry]]` |
| `layers` | Only these layers of the file. Leave it out for all of them |
| `anchor` | Which place of the sheet and of the artwork go together: a corner, the middle of an edge or `centre`, as for the work zero |
| `at` | How far the anchor of the artwork is from the anchor of the sheet, in X and Y |
| `turn` | Degrees, counter-clockwise |
| `scale` | The factors in X and Y. With two different ones, circles become ellipses (`art.scale.arcs`) |
| `mirror` | Left and right exchanged |
| `locked` | A mark that it has to stay where it is |
| `hidden` | Not drawn on this Sheet. Toolpaths still cut it |

First the artwork is scaled, then mirrored, then turned, and then moved to its place. The anchor counts from the box around the curves that the drawing shows, exactly: a drawing with `anchor = "left"` and `at = [0, 0]` touches the left edge of the sheet. When you give the sheet another size, the artwork stays at its anchor.

**Picking it.** A toolpath on a Sheet follows artwork: `{ artwork = "a1" }` is all that the artwork shows, and `{ artwork = "a1", curve = "e-g1.1.17" }` is one curve of it. When the artwork moves, the toolpath goes with it.

**Over the edge.** Artwork may hang over the edge of the sheet. The message `art.place.outside` tells you by how much. A toolpath follows all of it, and `cam.sheet.beyond_edge` tells you how far the tool cuts past the edge: look for a clamp or a stop there. **Face** has no such message, because it goes past the edges on purpose.

**What goes out of date.** When you move, turn, scale, mirror or change artwork, the toolpaths that pick it are out of date, and so are the ones after them on the same Sheet, because each toolpath looks at the stock that those before it left. Toolpaths before them stay as they are. A new name, `locked`, `hidden` and the order of the artwork change nothing. If you take away artwork that a toolpath picks, the toolpath stays and has the error `art.unknown`.

## Next

[Machines and posts](Machines-and-Posts)
