# Add a toolpath

A **toolpath** is one cutting job with one tool: a pocket, a contour, a finishing pass over a 3-D surface. A Setup holds a list of toolpaths, cut in the order they are listed.

## Add one

1. Select a Setup, or a toolpath in it, in the Browser. The new toolpath goes into the Setup you selected. If nothing is selected it goes into the first Setup. The toolpath buttons are greyed out until the project has a Setup. See [Add a Setup](Add-a-Setup).
2. Open the **Toolpaths** stage of the ribbon and click the type in its gallery.

![The Toolpaths stage of the ribbon](images/ribbon-toolpaths.png)

The galleries show only the types that suit the selected Setup's kind: a rotary Setup shows the Rotary gallery and not the 2D, Holes and 3D ones; the other kinds show those and not Rotary. Manual NC is always there.

The new toolpath appears at the end of the Setup's list, named after its type ("Parallel 1"), selected, and not calculated. Adding it is one undo step.

## Choose the type

There are 22 types. [Toolpath types](Toolpath-Types) lists them with a page for each, with every setting. In short:

| Group | Types | Use for |
|---|---|---|
| 2-D | 2D contour, 2D pocket, Face, Trace, 2D chamfer, Bore, 2D optimised load, Engrave | Cut-outs, pockets, flat tops, grooves, chamfers, round holes, V-carving |
| Holes | Drill | Drilled holes, with drilling cycles |
| 3-D roughing | 3D optimised load, 3D pocket | Removing the bulk of the material above a 3-D shape |
| 3-D finishing | Parallel, Contour, Horizontal, Spiral, Scallop, Steep and shallow | Cutting a 3-D surface to its final shape |
| Rotary | Rotary rough, Rotary along X, Rotary around A, Rotary spiral | Parts on a rotary axis (rotary Setups only) |
| Utility | Manual NC | A stop, a comment or your own line in the program |

Two rules to know:

- **Rotary types run in rotary Setups only**, and all the other types run in 3-axis and indexed Setups. The ribbon shows only the types that suit the selected Setup. If a project file puts a type in the wrong kind of Setup, the calculation reports `param.type.setup_kind`.
- **3-D types need nothing picked.** With nothing selected they machine every face of the Setup's bodies. **2-D types need curves or faces picked**. Until you pick, a 2-D toolpath shows a red triangle and reports "select drive curves or drive faces". See "Pick on the model" below.

## What a new toolpath starts with

FluutCAM writes no settings for a new toolpath: every setting takes its default. The defaults come from the Setup (heights, material) and from the tool's cutting data for the Setup's material (feeds, speeds, stepover, step-down). Roughing and clearing types take the [roughing stepover](Tools#the-roughing-stepover) of a tool that has one. The inspector shows each default under the setting.

The tool comes from the built-in **starter tools** (see [Tools](Tools)):

| Type | Starting tool |
|---|---|
| Face | 12 mm flat end mill |
| 2D chamfer, Engrave | 60 degree V bit |
| Drill | 5 mm drill |
| Parallel, Contour, Spiral, Scallop, Steep and shallow, Rotary along X, Rotary around A, Rotary spiral | 6 mm ball end mill |
| Manual NC | none |
| Everything else | 6 mm flat end mill |

## Choose another tool

Open the **Tool** tab. The **Tool** list shows every tool the project can use: the built-in starter tools and the tools of the project's own library files. Each line reads like "Starter tools: Flat 6 mm, 6 mm flat end mill" (library, shape and diameter, name). Pick one and the toolpath uses it. The change is one undo step.

![The Tool tab](images/toolpath-tool.png)

The list does not hide a tool that does not suit the toolpath. If a tool does not suit it (a ball end mill in a drill toolpath, for instance), a message appears under the list and in the Messages tab. A tool that is not in any library still shows, as it is written in the file.

Changing the tool changes the cutting data the toolpath takes by default (feeds, spindle speed, stepover), and marks the toolpath out of date.

## Make a toolpath from a template

A template holds the type and the settings of a toolpath, without the faces and edges you picked. **New from template** (Setup and Toolpaths stages, the right-click menus and the inspector) lists the templates; choose one and click **Add toolpath** to add a new toolpath to the Setup you were working in. It takes the default tool of its type: change it in the inspector. **Save as template** saves the selected toolpath the same way. See [Templates](Templates).

## A pocket with several tools

A **2D pocket** can use a list of tools: a large one clears most of the pocket, and smaller ones cut what is left in corners and narrow places. In the program each tool is a toolpath of its own, with one tool change.

1. Add a **2D pocket** and choose its tool, the largest one.
2. Click **Add tool**. It is under the list of tools on the **Tool** tab of the inspector, in the menu **⋯** of the inspector, in the ribbon (Toolpaths stage, **Selected**), on the right-click menu of the toolpath and in the command palette.
3. The **Tool** tab now has a list. The tool you had is the first one. The next smaller tool of the same shape is added after it: pick another one in its list if you want.
4. **Calculate**.

![A pocket with two tools: the list in the inspector, a row for each tool in the Browser, and a clip for each on the timeline](images/pocket-tools.png)

**The list.** Each tool has its number, its state, its time, and four values: **Spindle speed**, **Cut feed**, **Step down** and **Stepover**. A box shows what the cutting data of the tool gives, and the grey line below it says so. Type a value to use it for this tool only; **Reset to default** takes it away again. The buttons beside the number move the tool up or down and take it out. Each action is one undo step. When one tool is left, the toolpath has one tool again, with its values. **Use one tool** does this at once and keeps the first tool.

- The tools cut in the order of the list. Put the largest first. Another order works, with a warning.
- No other setting can be different for each tool: plunge, ramp and lead feeds always come from the cutting data. If you typed one of these for the single tool, a note says that it is not used in the list. Undo brings it back.
- The settings below the list and in the other tabs are for all tools.

**In the Browser and on the timeline** each tool has a row and a clip, with its own state and time. Click one to see the path of that tool alone; the inspector stays that of the toolpath. Click the toolpath to see all its tools. The tools cannot be moved or switched off one by one: rename, move, disable, duplicate and delete act on the whole toolpath.

**The wall** (Passes tab):

- **Wall allowance**: what all tools but the last leave on the wall. The last tool clears up to the allowance too, and then goes along the whole wall on each level. The allowance can be up to half the last tool.
- **Pass along the wall**: `first`, `last` or `none`. These two settings work with one tool too.
- **Order of pockets**: the order in which you picked them, or `shortest` for a short way between them.

**What is left.** A warning says how much no tool of the list reaches, in how many places, and where the largest are. While the toolpath is selected, a ring marks each place in the 3D and the 2D view. Click the warning, in the inspector or in the **Messages** tab, to go to the first place, and again for the next one.

![The places that no tool reaches, marked in the view](images/pocket-corners.png)

**Start depth** (Heights tab): to start below the top of the stock, give it an offset. A warning says when there is still material above. A layer on the walls of up to a tenth of the tool, as roughing leaves it, does not count.

In the project file the list is `tools` in the passes, in place of the `tool` of the toolpath. A [script](Scripting#toolpath) can write it too:

```toml
    [setup.toolpath.passes]
    tools = [{ tool = "shop#flat-12" }, { tool = "shop#flat-3", stepover = 1.0 }]
    wall_allowance = 0.2
```

## A V-carving with flat areas

An **Engrave** toolpath carves closed curves with a V tool. The tool runs along the middle of each shape and goes deeper where the shape is wider, so that the walls meet the surface on the drawing. **Max depth** (Passes tab) is the limit. Where a shape is wider than the V tool cuts at that depth, it gets a flat area. The V tool can clear that area itself, but an end mill is much faster and leaves no ridges.

1. Select the curves and add **Engrave**. Choose the V tool on the **Tool** tab.
2. Type the **Max depth** on the **Passes** tab. On a Sheet it must be given.
3. Click **Add tool**, under the V tool on the **Tool** tab or in the same places as for a pocket. The **Tool** tab now has the V tool, and below it **Tools for the flat areas** with a 6 mm end mill. Choose the end mill that you want. Add a smaller one for narrow places.
4. **Calculate**.

![A V-carving with raised letters: the V tool and the end mill for the flat areas in the inspector, and a row for each in the Browser](images/v-carve-tools.png)

**The tools.** The end mills cut first, in the order of the list, and the V tool comes last. An end mill stays clear of the sloping wall, also at its foot. The V tool cuts the walls, and clears what the end mills could not reach: corners, and places that are too narrow. All of them go down to the same floor. The list works like that of a pocket, with one difference: the speeds, the **Step down** and the **Stepover** in the other tabs are those of the V tool. **Use one tool** takes the end mills out and leaves the V tool. An end mill that fits nowhere has a row without a path, and the program has no tool change for it.

**Ridges.** Where the V tool clears a flat area, it leaves a low ridge between two passes. The line below its **Stepover** says how high they are. Without a value the ridges between straight passes are at most 0.1 mm high; in the corners of a flat area they are higher. With a sharp V tool this takes a very small stepover, so look at the time before you let it clear a large area alone: the letters in the picture take 4 minutes with the end mill, and 43 minutes without it.

**V tool clears flat areas** (Passes tab): turn this off and the V tool only goes round the flat areas. What is then left is named by a warning. Click it to go to the places.

**Raised letters.** Give a **Border** on the Geometry tab: a distance from the shapes, or closed curves that go round all of them. The area between the border and the shapes is cut, and the shapes stay. An end mill fits only where the border is wide enough: it needs its own width and the foot of the slope on both sides.

![The simulation of raised letters: the ground round them is flat, and the walls slope](images/v-carve-raised.png)

**Start depth** (Heights tab): to carve in the floor of a pocket, give it the depth of that floor. The shapes have their size at the start depth, and **Max depth** counts from there. A V tool is wider higher up, so the pocket must be larger than the drawing. A warning says when there is still material in the way.

**Lines.** An open curve is cut as one line. Give a **Line depth** or a **Line width**. Shapes and lines can be in one toolpath. For text in a single-line font set **Curves cut as lines** to `all`, since letters like O are closed. A warning tells you when a line is nearly closed: it is probably an outline with a gap.

**The tip of the V tool** can be sharp or flat (**Tip diameter** in the tool library). A tool with a corner radius is refused, because the calculation would cut the walls too far. The message gives the flat tip to enter in its place.

In the project file:

```toml
    [setup.toolpath.geometry]
    drive_curves = [{ artwork = "a1" }]
    border = { distance = 12 }

    [setup.toolpath.passes]
    max_depth = 2
    flat_tools = [{ tool = "shop#flat-6" }, { tool = "shop#flat-2", stepover = 0.8 }]
```

## Change a setting

Select the toolpath. The browser also lets you rename, duplicate, reorder, disable and delete it: see the [Interface tour](Interface-Tour). The inspector has five tabs: **Tool**, **Geometry**, **Heights**, **Passes** and **Linking**.

![The inspector](images/calculated.png)

- Click a number box, type a value or an expression (`6/2`, `1/4in`, `tool.diameter*0.4`) and press Enter. A unit you type wins over the project unit: `0.25in` is a quarter inch even in a millimetre project.
- Choices are buttons or a list. Yes-or-no settings are check boxes.
- A setting you changed shows **Reset to default**. One you did not change shows its default in grey.
- Settings that do not apply to your other choices are hidden. For example the offset order only shows for the offset pattern.
- Each change is one undo step.

**Heights.** On the **Heights** tab each height has a list and a number box. The list picks what the height is measured from: Setup clearance, Stock top, Stock bottom, Model top, Model bottom, Work zero, Selection (the picked faces) and, for **Feed** only, Top height. The box is the **offset** from it, in the project unit. The offset may be negative: `-2` is 2 mm below. Under each height a grey line shows its default, for example "stock_top + 5 mm".

**A loop that is not at one height.** With **Bottom** at Selection, **2D pocket**, **2D optimised load**, **2D contour**, **Trace** (depth mode `heights`), **Bore** and **Drill** cut each picked loop down to its own height. A loop whose edges step down or slope, for example round the end of a channel that runs out through a wall, has no one height, so the toolpath is not calculated. The message on the **Bottom** row says between which heights the edges lie and where the lowest is, and gives both as offsets from Model top: choose **Model top** in the list and type one of them, with its `mm`, or the depth you want. A V-carving does the same for **Top**. Walls picked as faces are not asked about.

![The Heights tab](images/toolpath-heights.png)

**Text, durations and points.** A text setting (a comment) is a text box. A duration is a number of seconds. A point is typed as `x y z` with spaces, and a list of points as `x y z; x y z`. Spaces separate the numbers because some countries write a decimal comma.

**Selections.** See the next section.

**Which changes make a toolpath out of date.** A change that alters the path (most settings on the Geometry, Heights, Passes and Linking tabs) marks the toolpath, and often the later toolpaths in the Setup, as out of date: its Browser icon becomes an amber ring with a dot, and its old passes are drawn faded until you calculate it again. Feeds, spindle speed and coolant only change the G-code, so they do not. Click **Calculate all** to bring everything up to date.

## Heights tied to the model

A height can be tied to a face, an edge or a corner. It then has the Z of that thing, plus the offset, and follows it when the model changes. The row shows it in words, for example "Face at Z -15.000".

**Pick a height on the model.** Under each height on the **Heights** tab are a **Pick** button, the Z that the row comes to, and a **⋯** button.

1. Click **Pick** under **Top** (**Start depth** for some types), **Bottom**, **Feed**, **Retract** or **Clearance**. **Pick height** in the ribbon does the same, and so does the key **H** for the row you picked last, or **Bottom**.
2. Move the pointer over the model. Only what has one height lights up: a level face, a level edge, and any corner. The height shows beside the pointer, and as a line round the stock and the model.
3. Click to take it. The offset is set to 0. One click is one undo step.

A click on a sloping face or edge takes nothing, and the banner says why. Click one of its corners instead. You can also type a Z in the banner: the row then holds that number and is not tied. **Esc** or **Cancel** ends the pick without a change.

![A height tied to the floor of a pocket, with Show on the model](images/height-pick.png)

The **⋯** of a row also has:

- **Use the number only**: the row keeps the same Z, as an offset from **Model top**, and is no longer tied.
- **Show on the model**: draws the line at the height, and tints what it is tied to.
- **Reset height**: back to the default.

In a [script](Scripting#toolpath) or the project file a tied height looks like this:

```toml
[setup.toolpath.heights]
bottom = { ref = { face = "f-494.10" }, offset = 0.2 }
```

- To untie it, choose another reference in the list. The offset stays.
- The face or edge must be level in this Setup within 0.01 mm. Its highest point counts. A corner is always level.
- If it is no longer in the model, slopes, or is not proven to be the same after a change of the model file, the toolpath is not calculated. The message names the height and where it was, and **Pick again** starts a new pick. FluutCAM never takes another height in its place.
- In a rotary Setup heights are radii, so **Pick** is greyed out. A Sheet has no model, so it has no **Pick**.

## Pick on the model

Faces and curves are picked on the model, in **pick mode**.

1. Select the toolpath and open the **Geometry** tab.
2. Next to the selection you want (**Drive faces**, **Drive curves**, **Excluded faces**, **Curves** of the boundary), click **Pick**. The banner at the top of the viewport names it. The simulated stock hides so you can reach the faces.
3. Move the pointer over the model. The entity you can pick lights up. Click it to add it. Click it again to take it off. The inspector counts the selection and lists each item by its id (for example `f-588.14`).
4. Click **Done**, or press **Esc**, to leave. Selecting something else also leaves.

![Pick mode](images/pick-mode.png)

**On a Sheet** a click takes a whole artwork, and a double click goes inside it to take single curves. See [Place artwork on a Sheet](Place-Artwork#use-it-for-a-toolpath).

What a field accepts:

| Field | You can pick |
|---|---|
| Drive faces of **Drill** and **Bore** | Cylinders only: the walls of round holes and bosses. Other faces do not light up. |
| **Drive curves** and boundary **Curves** | Edges, wire curves (from DXF and SVG files) and flat faces |
| Every other face selection | Any face |

**Closed loops.** After you click an edge in a curve field, the inspector offers **Add closed loop (n edges)** when that edge is part of a closed loop. Click it to add the rest of the loop at once.

**Remove and Clear.** Each item has **Remove**. **Clear** empties the whole selection.

Each click is one undo step. Picks keep working after you [re-import](Import-a-Model) a changed model, because they are stored by the face and edge ids.

**Pick first, then add.** Select a face or an edge in the viewport, then add the toolpath, and it holds that pick, as one undo step:

| Picked | Toolpath | Goes into |
|---|---|---|
| A flat floor or top face | Face, 2D pocket, 2D optimised load | the faces to machine |
| A flat floor or top face | 2D contour, 2D chamfer, Trace, Engrave | the drive curves (its loops) |
| A wall (upright or round) | 2D contour, 2D chamfer | the faces to machine |
| A round wall | Drill, Bore | the faces to machine |
| Any face | 3-D and rotary types | the faces to machine |
| An edge | any type with drive curves | the drive curves |
| Artwork on a Sheet, or curves of it | any type with drive curves | the drive curves |

Anything else is added without the pick. A 3-D toolpath, which machines every face when none is chosen, machines only the face it was added from.

Not yet: picking a whole body, and picking by dragging a box.

## Problems

A toolpath that cannot be calculated shows a red triangle in the Browser. Select it: the message sits under the setting it is about, and the **Messages** tab lists it. [Diagnostics](Diagnostics) explains each message and what to do.

## Next

[Calculate and simulate](Calculate-and-Simulate)
