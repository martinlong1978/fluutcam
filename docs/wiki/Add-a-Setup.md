# Add a Setup

A **Setup** is one way of holding the part on the machine. It says which bodies are machined, how the part is oriented, what the stock is, where the work zero is, and which material to use. The machine is the project's. The toolpaths belong to a Setup. A part cut in one clamping needs one Setup; a part you flip, or turn on a rotary axis, needs one for each way it is held.

This page shows how to add the kinds of Setup. [Setups, stock and work zero](Setups-Stock-and-Zero) explains the details.

## The kinds

| Kind | Use it for | Machine needs |
|---|---|---|
| **3-axis** (`three_axis`) | Ordinary milling: the tool moves in X, Y and Z, and the part does not turn | A normal 3-axis machine |
| **Rotary** (`rotary`) | Cutting while a rotary axis turns the part, for example a shaft or a relief wrapped round a cylinder | A machine with a rotary axis (A) |
| **Indexed** (`indexed`) | Cutting one side at a time: the rotary axis turns the part to an angle, locks, and the cut is 3-axis | A machine with a rotary axis (A) |
| **Sheet** (`sheet`) | Flat material without a 3D model: a panel, a sign, parts cut out of plywood. The toolpaths follow a drawing | A normal 3-axis machine |

A Sheet differs from the other three in many ways. [A sheet](Setups-Stock-and-Zero#a-sheet) explains it, and [Add a Sheet](#add-a-sheet) shows how to make one.

## Add one

1. Import a model first. A project with no model cannot have a rotary or indexed Setup, because their stock is sized from the model. (A 3-axis Setup and a Sheet can be added without a model.)
2. Open the **Setup** stage of the ribbon and click **New 3-axis Setup**, **New Rotary Setup**, **New Indexed Setup** or **New Sheet**. The same four are under **New Setup** when you right-click the background of the viewport or **Model** in the Browser.

![The Setup stage of the ribbon](images/ribbon-setup.png)

On the title bar, beside the unit badge, **Project machine** shows the project's machine, which every Setup uses. Choose another machine there to change it for the whole project ([Machines and posts](Machines-and-Posts#the-projects-machine)).

The new Setup is named "Setup 1", "Setup 2" and so on, added at the end of the list, and selected. It is one undo step. The viewport shows its stock outline and work zero, and the inspector shows what FluutCAM chose.

## What each kind starts with

All start with the material **MDF**, because the built-in starter tools have cutting data for MDF. The work offset is G54.

**3-axis.** The machine is the project's ([Machines and posts](Machines-and-Posts#the-projects-machine)). The stock is a block: the model plus 2 mm on each side in X and Y, and 1 mm on top. The work zero is the top front-left corner of the stock.

![A 3-axis Setup](images/setup-added.png)

**Rotary and indexed.** The machine is the project's, and it must have a rotary axis: on a project whose machine has none, the Setup is not added and the status bar says to change the project machine first, for example to **Generic router with rotary axis** (`fluut/generic-4axis-router@1`, a router with a rotary axis along X). The stock is a cylinder around the X axis through the model's origin, 1 mm bigger in radius than the model and 2 mm longer. The work zero is on the axis at the left end of the stock. The clearance is a cylinder 10 mm outside the stock.

FluutCAM assumes your part lies along the X axis through the model origin. If it does not, set the rotary axis in the **Orientation** group of the inspector (see below).

**Sheet.** It has no size, and it is an error until you give one: see the next section. The work zero is the front left corner, on the top of the sheet. Nothing may cut into the table.

## Add a Sheet

1. Click **New Sheet**. The inspector shows the group **Sheet**, and the viewport says what is missing.
2. Measure your sheet. Type its **Width (X)**, **Length (Y)** and **Thickness (Z)**. FluutCAM does not guess them. The error `setup.sheet.size` names the ones that are left, and goes away with the last.

   ![A new Sheet without a size](images/sheet-new.png)

3. Under **Work zero** click the place on the small picture where you will set X and Y to zero. It shows the sheet from above, with the front at the bottom: four corners, the middle of each edge, and the centre.
4. Choose what you touch off on for Z: **Top of the sheet** or **Table**.
5. If a tool has to cut a little into a spoilboard under the sheet, type how far in **Allowed into the table**. It is 0 at first, so nothing may go below the sheet.
6. Add the clamps with **Add fixture** ([Fixtures](#fixtures)).
7. Bring in the drawing with **Place artwork** ([Place artwork on a Sheet](Place-Artwork)).

![A Sheet in the window](images/sheet.png)

The choice of Z shows in three places: in the inspector, beside the zero mark in the viewport (**Z0 top** or **Z0 table**), and on the row of the Sheet in the Browser. Read it before you cut. The head of the program says it too.

A Sheet stays a Sheet: its **Kind** cannot be changed, and no other Setup can become one. The first Sheet opens in the [2D view](2D-View), flat from above; **D** switches to 3D and back. The sheet itself and its zero have no handles in the viewport yet. Type its numbers in the inspector.

## Based on another Setup

A Setup can be **based on** an earlier one. It inherits that Setup's material, orientation, bodies and work zero, and it starts from the material the earlier Setup left behind. Use it to flip or turn a part and carry on, and to machine the second side from the stock the first side left. If you have to turn the part by hand, put a **Manual NC** stop between the two Setups: without it, a program of both is not written ([From one Setup to the next](Post-G-code#from-one-setup-to-the-next)).

1. Select the Setup to build on, in the Browser.
2. In the **Setup** stage click **New Setup based on selected**, and choose the kind from its menu. A rotary or indexed Setup offers **Rotary Setup** and **Indexed Setup**; a 3-axis Setup offers **3-axis Setup**; a Sheet offers **Sheet**.

The same menu is on the Setup's context menu in the Browser (right-click the Setup, **New Setup based on selected**) and in the row of buttons under the Setup's name at the top of its inspector.

The new Setup stores only what differs: the parent, the stock (`from_previous`), and its kind when that is not the parent's. Changes to the parent flow through to it. The toolpaths are **not** inherited: each Setup has its own list.

A 3-axis Setup cannot be based on a rotary or indexed one, or the other way round, because the orientation and zero could not carry over. So an indexed Setup can share the frame of a rotary one, but a 3-axis Setup cannot. (A project file that does this is refused with "a ... Setup cannot be based on the ... Setup".)

The index angle of an indexed Setup (for example 0 and then 180 degrees for two sides) is a box in its inspector. The reference project `flipside` is a worked example.

### Change what a Setup is based on

The **Based on** row, at the top of the Setup's inspector, names the Setup it is based on. Its list has **None** and every earlier Setup it can be based on: those of the same class of kind (3-axis, rotary and indexed, or Sheet). A Setup can only be based on one that comes before it.

- **Choose a Setup** to base this one on it. Each value that equals that Setup's is then inherited from it, and the others stay this Setup's own, so nothing the Setup shows changes. Use it when you made a separate rotary or indexed Setup and want it to share the frame of an earlier one.
- **Choose None** to detach the Setup. FluutCAM copies the values it inherits into it, so nothing it shows changes, and it no longer follows the earlier Setup. Stock that was the material the earlier Setup left becomes that Setup's stock.

Each is one undo step. The same commands are in the ribbon's **Based on** group (**Base on…** and **Detach from parent**) and on the Setup's context menu in the Browser. **Base on…** lists the Setups it can be based on, with the current one ticked.

![The context menu of a Setup based on another](images/setup-context-menu.png)

When you add a rotary or indexed Setup with **New Rotary Setup** or **New Indexed Setup** and the project already has one, the status bar says how to base the new Setup on it to share its frame.

## Edit a Setup

Select the Setup in the Browser. The inspector lists its values in boxes and lists.

![The Setup inspector](images/setup-inspector.png)

Each group of values starts with a heading and a line across the panel. The **Bodies** and **Orientation** groups sit between the Setup values and the stock. Each **Pick** button is on the same line as its list or check box:

![The Bodies and Orientation groups](images/setup-bodies-orientation.png)

| Value | How you change it |
|---|---|
| **Name** | Type in the box and press Enter. A Setup needs a name. |
| **Kind** | Choose 3-axis, Rotary or Indexed from the list. See "Change the kind" below. |
| **Material** | Choose one from the list. It picks the cutting data of the tools. |
| **Work offset** | A list, G54 to G59. |
| **Stock** | Choose the type, then type its sizes. A 3-axis Setup offers a block by margin or a block of a fixed size. A rotary or indexed Setup offers a cylinder. A Setup based on another also offers "Material left by Setup 1": the material the parent Setup's toolpaths left, which is a kind of stock of its own, not the parent's stock value. Every kind also offers "Body" when the model has a body (see below). |
| **Bodies** | Choose which bodies of the model this Setup machines. See "Choose the bodies" below. |
| **Orientation** | Choose the tool axis and X axis, or the rotary axis. See "Set the orientation" below. |
| **Work zero** | Choose the location: a corner or the centre of the stock, or a point on the model (X, Y, Z). A rotary or indexed Setup offers the left or right end of the stock, or a position along the axis. |
| **Clearance** | The safe height above the stock (3-axis), or the radius of the safe cylinder (rotary and indexed). |
| **Index angle** | For an indexed Setup. |

The **Stock** and **Work zero** buttons in the Setup stage select the Setup and mark those rows of the inspector. Number boxes take expressions and units, as in the toolpath inspector (`1/4in`).

**Inherited values.** A Setup based on another takes the values it does not set from its parent, and the inspector shows this the same way on every row:

- In a list, the first entry is the inheritance itself: "From Setup 1 (+Y of the model)" gives the name of the Setup the value comes from and the value it gives. While the value is inherited this entry is the one shown, in muted text. Choose another entry to give the Setup its own value; choose the first entry again to take the parent's value back.
- A number or a check box that is inherited shows the parent's value in muted text, with "from Setup 1" under it. Type a value, or click the box, to make it the Setup's own. A value of its own has a **Use Setup 1's value** link under it that takes the parent's back. Rows under a list, such as the sizes of the stock, follow the list.
- Each change is one undo step.

![Inherited values in a Setup based on another](images/setup-inherited.png)

Every change is one undo step. If the model refuses a change, the status bar says "Not changed" and gives the reason. [Setups, stock and work zero](Setups-Stock-and-Zero) explains the values.

You can also rename, reorder, and delete a Setup in the Browser: see the [Interface tour](Interface-Tour).

## Duplicate a Setup

Select a Setup and click **Duplicate** in the ribbon, in the inspector or on its right-click menu.

- The copy has the same settings and toolpaths. It goes right after the original and is selected.
- It is named "<name> copy". If that name is taken, a number is added.
- It is based on the same Setup as the original.
- Setups based on the original stay with the original.
- Calculate the copy's toolpaths before you post them.
- The copy uses the same work offset. Change it if the part is clamped somewhere else.

One **Undo** removes the copy.

## Make a Setup from a template, or save one

A template keeps the settings of a Setup and its toolpaths, so that the next job starts from them. See [Templates](Templates).

- **Save as template** (Setup stage, the Setup's right-click menu and its inspector) saves the selected Setup with its toolpaths.
- **New from template** makes a new Setup, at the end of the project, from a template you choose. It has the toolpaths the template holds. One **Undo** removes the Setup and its toolpaths together.

## Change the kind

Use the **Kind** list in the inspector to change a Setup from one kind to another.

- **Rotary and Indexed** share the same values. Changing between them writes only the kind.
- **3-axis to Rotary or Indexed, or back,** changes more, because the two need different things. FluutCAM sets the default orientation and work zero of the new kind, a stock that fits it (a cylinder, or a block with the default margins), and the default clearance. A stock that is the material the previous Setup left stays as it is. All of this is one undo step.
- A rotary or indexed kind needs a project machine with a rotary axis. If the project's machine has none, the change is refused and the status bar names the machine. Change the project machine first ([Machines and posts](Machines-and-Posts#the-projects-machine)).

The toolpaths stay where they are. If the new kind does not allow one of them, it shows its usual error in the Messages tab. Delete it or move it to another Setup.

## Choose the bodies

The **Bodies** group lists every body of the model with a check box. "All bodies" is the default: the Setup machines everything. Clear it, or clear a body, to machine only some bodies. At least one body must stay checked.

Click **Pick** to choose on the model instead. The viewport shows every body, and a click on any face or curve of a body adds or removes that whole body. Esc or **Done** leaves. See the [Interface tour](Interface-Tour).

## Scale and mirror the model

The **Scale and mirror** group, the last in the inspector (scroll down), scales and flips the model for this Setup, about the model's origin. Type a factor in **Scale, all axes** (for example `25.4` for a part drawn in inches, or `0.5` for half size), and tick **Mirror X**, **Mirror Y** or **Mirror Z** to flip the model across that axis. The stock, the work zero and the handles follow the scaled model. Each change is one undo step. A factor of 0 is refused. A solid from a STEP file cannot be scaled by different factors in different directions: the Setup says so. Setting the factor back to 1 and clearing the mirrors removes the setting.

## Use a body as the stock

Choose **Body** in the **Type** list under **Stock**. Use this when the raw material is a body of your model, such as a casting. The row below picks the body from a list, or with **Pick** on the model.

The stock body is never machined. A new body stock starts with a body this Setup does not machine. If there is none, it starts with the first body.

- In a **3-axis** Setup the stock is the box of the body.
- In an **indexed** Setup the stock is the box of the body too, as it sits at A = 0.
- In a **rotary** Setup the stock is the **bounding cylinder** of the body about the rotary axis: as long as the body along the axis, and as wide as its farthest point from the axis. A body that is not round gives round stock that holds it, so there is more material than the body has. If you want exact round stock, choose Cylinder and type the radius and length.

## Set the orientation

The **Orientation** group says how the model sits on the machine.

- A **3-axis** Setup has **Tool axis (up)** and **X axis**. The tool axis is the direction the tool points down from. To cut the underside of a part, choose the opposite direction.
- A **Rotary or Indexed** Setup has **Model axis along A (X)** and **A = 0 toward**.
  - **Model axis along A (X)** is the direction of the model that FluutCAM lays along the machine's rotary axis. The label names that axis and the linear axis it turns about, taken from the project's machine: "A (X)" is an A axis parallel to X. Hover the name for a short explanation. Choosing "+Y of the model" turns the model so its Y lies along A; the part then turns about its own Y.
  - **A = 0 toward** is the model direction that points up (+Z) when the axis is at A = 0. It lists only the directions square to the rotary axis: with the model's +Y along A, it offers ±X and ±Z, and "Default (+Z)". A direction along the axis cannot point up, so it is not offered.
  - When you change the rotary axis and the A = 0 direction is then along it, FluutCAM chooses a valid one in the same undo step: the default (+Z) if that is square to the axis, else the first model direction that is.
  - When the rotary axis is a round face whose axis is not a model axis, the list keeps every model direction that is not within 1 degree of that axis.
  - FluutCAM turns the part only about an axis parallel to X. If the project's machine has only a rotary axis parallel to Y (a B axis), the Setup says that this is not supported yet.

![The Orientation group of a rotary Setup](images/rotary-orientation.png)

Each one is a list of model directions (such as "+Z of the model"). Click **Pick** to the right of the list to take a direction from the model instead: click a flat face, a round face (its axis) or an edge. Esc or **Done** leaves.

While you pick, the arrows at the work zero show the axes of the model: solid for +X, +Y and +Z, dashed for -X, -Y and -Z. Click an arrow, or its name, to choose that direction, as in the list. The arrow under the pointer becomes thicker and shows its full name. This is the easy way to say "this way up" for a direction you can see on the model.

![Picking a direction on the arrows](images/pick-direction.png)

The viewport follows your choice. A picked face, edge or arrow along the rotary axis is refused for **A = 0 toward**: the pick stays open and a red line under the banner says why. If a choice still makes no sense, for example both axes of a 3-axis Setup are the same line, an edge is curved, or a project file holds an A = 0 direction along the rotary axis, the Setup shows the reason as a finding. Each change is one undo step.

## Drag handles on the model

Select a Setup and the viewport draws handles on it. Drag one and let go. Nothing changes until you let go, and the change is one undo step. You can still type exact numbers in the inspector.

![The work zero ring and the margin handles](images/setup-handles.png)

- **Work zero.** A ring at the work zero. While you drag it, small circles mark where it can land: the corners and the top centre of the stock, or the two ends of the stock on the axis for a rotary Setup. Near the pointer, more circles show the vertices of the model and the centres of its arcs and circles (not on STL meshes). The nearest one grows. A model point gives a work zero **Point on the model** in a 3-axis Setup; in a rotary or indexed Setup only its position along the axis counts, since the zero stays on the axis. Let go on it and the zero goes there. Let go away from every point and nothing changes.
- **Block margins.** An orange square on the +X side, the +Y side and the top of block stock that is set by margins. Drag one out and the margin grows, in steps of 0.1 mm. The new value shows beside the square.
- **Block size.** The same three squares on a block of a fixed size change **Size X**, **Size Y** and **Size Z**. The block is centred on the model in X and Y, so dragging the +X or +Y square 3 mm grows the size by 6 mm (both sides move); the top square changes the height by what you drag.
- **Cylinder stock.** In a rotary or indexed Setup with cylinder stock, a square on top of the cylinder changes the **Radius**, and a square at its right end changes the **Length**. The cylinder is centred on the model, so both ends move: dragging the end 4 mm changes the length by 8 mm.

- **Index angle dial.** An indexed Setup also draws a ring round the rotary axis, at the start of the stock, with marks at 0, 90, 180 and 270 degrees and an orange round pointer. The pointer sits where the part's own +Z direction is after the turn, so it moves the way the part does. Drag the pointer round the ring: it follows the cursor, found where the ring's plane lies under the pointer, so it works from any viewing angle. When you look along the plane and the ring is a line, it follows the nearest point of the ring on the screen instead, and keeps to the side you were on. The angle snaps to steps of 5 degrees; hold Shift for 1 degree, or Alt to turn freely. In every mode it takes 0, 90, 180 and 270 exactly when within 2 degrees. The angle shows beside the pointer. Let go and **Index angle** changes in one undo step; a drag that ends where it began changes nothing.

Handles hide while you pick on the model.

## Fixtures

Add what holds the stock with **Add fixture** on the Setup tab, or in the **Fixtures** group of the inspector, after **Clearance**: a clamp or a vise, and in a rotary or indexed Setup a chuck or a tailstock. It starts at a size that fits the stock. The toolpaths then go over it between cuts, and Simulate reports a cut that meets it, and a part that turns into a fixture on the table. The viewport draws fixtures as blue wire frames. See [Setups, stock and zero](Setups-Stock-and-Zero#fixtures).

## What you cannot do in the window yet

Not yet: shaded solid fixtures, picking a fixture on the model, or dragging one with a handle. See [Known limits](Known-Limits).

## Next

[Add a toolpath](Add-a-Toolpath)
