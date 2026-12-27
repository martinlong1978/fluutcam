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

FluutCAM writes no settings for a new toolpath: every setting takes its default. The defaults come from the Setup (heights, material) and from the tool's cutting data for the Setup's material (feeds, speeds, stepover, step-down). The inspector shows each default under the setting.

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
2. Click **Add tool**. It is above the settings in the inspector, in the ribbon (Toolpaths stage, **Selected**), on the right-click menu of the toolpath and in the command palette.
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

## Change a setting

Select the toolpath. The browser also lets you rename, duplicate, reorder, disable and delete it: see the [Interface tour](Interface-Tour). The inspector has five tabs: **Tool**, **Geometry**, **Heights**, **Passes** and **Linking**.

![The inspector](images/calculated.png)

- Click a number box, type a value or an expression (`6/2`, `1/4in`, `tool.diameter*0.4`) and press Enter. A unit you type wins over the project unit: `0.25in` is a quarter inch even in a millimetre project.
- Choices are buttons or a list. Yes-or-no settings are check boxes.
- A setting you changed shows **Reset to default**. One you did not change shows its default in grey.
- Settings that do not apply to your other choices are hidden. For example the offset order only shows for the offset pattern.
- Each change is one undo step.

**Heights.** On the **Heights** tab each height has a list and a number box. The list picks what the height is measured from: Setup clearance, Stock top, Stock bottom, Model top, Model bottom, Work zero, Selection (the picked faces) and, for **Feed** only, Top height. The box is the **offset** from it, in the project unit. The offset may be negative: `-2` is 2 mm below. Under each height a grey line shows its default, for example "stock_top + 5 mm".

![The Heights tab](images/toolpath-heights.png)

**Text, durations and points.** A text setting (a comment) is a text box. A duration is a number of seconds. A point is typed as `x y z` with spaces, and a list of points as `x y z; x y z`. Spaces separate the numbers because some countries write a decimal comma.

**Selections.** See the next section.

**Which changes make a toolpath out of date.** A change that alters the path (most settings on the Geometry, Heights, Passes and Linking tabs) marks the toolpath, and often the later toolpaths in the Setup, as out of date: its Browser icon becomes an amber ring with a dot, and its old passes are drawn faded until you calculate it again. Feeds, spindle speed and coolant only change the G-code, so they do not. Click **Calculate all** to bring everything up to date.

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
