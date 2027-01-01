# Tools

A **tool library** is a text file that lists cutting tools: their shape, their size, and cutting data for each material. A toolpath names one tool as `library#tool`, for example `fluut/starter#flat-6` (the tool `flat-6` of the library `fluut/starter`).

## The starter tools

FluutCAM has one built-in library, **`fluut/starter`**, so that a new project can calculate at once. It holds five common bits, each with cutting data for **MDF**:

| Tool | Name | Shape | Diameter | Used first by |
|---|---|---|---|---|
| `flat-6` | 6 mm flat end mill | flat | 6 mm | most 2-D types, optimised load, pocket, horizontal, rotary rough |
| `flat-12` | 12 mm flat end mill | flat | 12 mm | Face |
| `ball-6` | 6 mm ball end mill | ball | 6 mm | Parallel, Contour, Spiral, Scallop, Steep and shallow, rotary finishing |
| `vbit-60` | 60 degree V bit | v | 12 mm | 2D chamfer, Engrave |
| `drill-5` | 5 mm drill | drill | 5 mm | Drill |

The cutting data is cautious data for MDF on a small router. It is a starting point, not a recommendation for your machine. Set your own feeds and speeds before you cut.

## What a tool says

A tool has an `id`, a `name`, a tool `number` (the T number on the machine) and a `shape`:

| Shape | Use |
|---|---|
| `flat` | Flat end mill |
| `ball` | Ball end mill |
| `bull` | Bull-nose end mill (a flat end with rounded corners, `corner_radius`) |
| `v` | V bit (`half_angle_deg`, and `tip_diameter` for a flat tip) |
| `taper` | Tapered tool (`half_angle_deg`, and `tip_diameter` for the tip) |
| `drill` | Drill (`point_angle_deg`, 118 degrees if left out) |

Other settings, all in millimetres: `diameter`, `corner_radius`, `flute_length`, `overall_length`, `shank_diameter`, `pitch` (taps), `holder = { diameter = 20, length = 40 }`. `centre_cutting = false` says the tool cannot plunge straight down (FluutCAM then warns about plunge ramps).

**Every tool of a project needs its own number.** The program changes the tool where the number changes, so two different tools with the same number would share one tool change. As soon as two tools of the project do, both toolpaths show the warning `cam.tool.number_shared`, and **Post** stops with an error that names both tools. This happens easily with tools from two libraries, since the numbers of both often start at 1. Change the number in [the Tools window](#the-tools-window). The same tool in two copies of a library, with the same number and sizes, counts as one tool.

**No number is no tool.** A tool with no `number` in its file, or with the number 0, can be calculated and simulated, but not posted. Its toolpaths have the warning `cam.tool.number_missing`, and **Post** stops with an error that names the tool, for every tool change style. On some controllers `T0` means an empty spindle, and `H0` applies no tool length.

`overall_length` is how far the tool sticks out of the holder: the holder starts there. Calculation keeps the holder, a shank wider than the cutter (`shank_diameter`) and the cutter above its `flute_length` off the model and off the stock (a shank as wide as the cutter may touch the walls that it has cut), and Simulate checks them against the stock as it is cut ([Calculate and simulate](Calculate-and-Simulate#the-holder-and-the-shank)).

**Give every tool its sizes.** What a tool does not say is not checked, by Calculate or by Simulate. FluutCAM names the tool once for each missing size, on the first toolpath where it matters, and the simulation of a Setup says it too:

| Missing | What is not checked | Warning |
|---|---|---|
| The holder | Whether the holder, the collet or its nut meets a wall, the top of the stock or a fixture | `cam.tool.holder_missing` |
| The overall length of a tool with a holder | The same, since the holder starts there | `cam.tool.length_missing` |
| The flute length | Whether the cutter above its flutes, or a shank wider than the cutter, rubs in the cut, and whether a depth or a step-down is more than the flutes | `cam.tool.flute_length_missing` |
| The shank diameter of a tool with a flute length | Whether a shank wider than the cutter meets a wall, the stock or a fixture. FluutCAM takes it to be as wide as the cutter | `cam.tool.shank_diameter_missing` |

There is no warning where the size cannot matter. The holder is not asked for when a holder 100 mm across, right above the flutes, would stay above the stock, the model and the fixtures. The overall length does not count here, because it is often the length in a catalogue and not how far the tool sticks out of the holder. The flute length is not asked for when nothing below the top of the stock is cut. The shank diameter is not asked for while the flutes reach above the stock, the model and any fixture near the tool, nor for a cutter of 12.7 mm (1/2 inch) or more.

**What to enter as the holder.** Measure what is on your spindle: the widest diameter of the collet nut or the holder, and its length from its lower face up. **Overall length** is the distance from the tip to that lower face with the tool clamped as you use it, not the length in the tool maker's catalogue: a part of that is inside the collet.

The starter tools have a flute length, an overall length and a shank diameter, but no holder, because FluutCAM does not know yours and a wrong one would give false safety. Copy the library ([The Tools window](#the-tools-window)), enter your holder and check the overall length of each tool.

**Cutting data** is a `[[tool.preset]]` table per material:

| Key | Unit | Meaning |
|---|---|---|
| `material` | | The name that a Setup's `material` selects (for example `MDF`) |
| `rpm` | rev/min | Spindle speed |
| `feed` | mm/min | Cutting feed |
| `plunge` | mm/min | Plunge feed |
| `stepover` | mm | Sideways step between passes of finishing types, and of the others when there is no `stepover_rough` |
| `stepover_rough` | mm | Sideways step between passes of the types that rough or clear (optional, see [The roughing stepover](#the-roughing-stepover)) |
| `step_down` | mm | Depth of each level |
| `optimal_load` | mm | Sideways width of cut for the optimised-load types (optional) |

A toolpath takes these as the defaults for its feeds and passes. If the tool has no preset for the Setup's material, the toolpath cannot find its feeds and says so (`param.required`) until you type the values.

## The roughing stepover

A ball or bull nose end mill needs two stepovers: a small one, which leaves a smooth surface when finishing, and a large one to take the bulk of the material away. A preset can hold both. Which one a toolpath takes, when you have typed none:

| Toolpath type | Takes |
|---|---|
| 3D pocket, Rotary rough | `stepover_rough` |
| 2D pocket, Face | `stepover_rough` with a flat, bull nose or other tool; `stepover` with a ball end mill, which leaves ridges on the floor that only a small step keeps low |
| Parallel, Horizontal, Spiral, Scallop, Steep and shallow, rotary finishing | `stepover` |
| 2D and 3D optimised load | neither: they have `optimal_load` |

A preset without `stepover_rough` gives `stepover` to every type: FluutCAM never takes a larger cut than you wrote. When a roughing toolpath with a ball or bull nose tool then takes less than 15 % of the diameter, the warning `param.passes.stepover.fine_for_roughing` says so. Type a **Stepover**, or give the preset a **Roughing stepover** in [The Tools window](#the-tools-window).

Of the starter tools, `ball-6` has a roughing stepover of 1.8 mm beside its 0.6 mm. If you changed the file of the starter tools before, your file is kept as it is and has no roughing stepover: add the line, or **Reset to original**.

## Add your own tools

Make a file `tools/shop.toml` in the project folder (beside the project file). For example:

```toml
format = "fluut.tools/1"
id     = "shop"
name   = "My shop"

[[tool]]
id            = "flat-6"
name          = "6 mm flat"
number        = 1
shape         = "flat"
diameter      = 6.0
flute_length  = 25
overall_length = 35
shank_diameter = 6
holder        = { diameter = 28, length = 40 }

  [[tool.preset]]
  material  = "MDF"
  rpm       = 18000
  feed      = 2000
  plunge    = 600
  stepover  = 2.4
  step_down = 4.0
```

Then open the project. The tool appears in the **Tool** list of a toolpath's Tool tab (see [Add a toolpath](Add-a-Toolpath)), as "shop: Flat 6 mm, ...". In the project file it is written `tool = "shop#flat-6"`. The full list of tool settings is in the [data format specification](https://github.com/martinlong1978/fluutcam/blob/main/docs/spec/02-data-formats.md).

The command-line programs also take extra tool files with `--tools <file>`, loaded after the project's `tools/` folder and after the libraries the project lists. See [Command line](Command-Line).

## Use a library from another folder

A library does not have to live in the project's `tools/` folder. A shop-wide library, such as one imported from Fusion, can stay where it is, and each project that uses it can **refer to it**.

1. Open the project, then on the **Library** tab click **Add tool library…**. Your system's file dialog opens; choose the library's `.toml` file. (You can also use **Add library…** under **Tool libraries** in the browser on the left.)
2. The library is loaded at once, with no need to reopen the project, and its tools appear in the Tool list. The browser's **Tool libraries** list now shows the file. The project is marked as changed, and **Undo** takes the library out again.
3. To stop using a library, click **Remove** beside it in that list. Or click the library's name to select it and use **Remove tool library**: on its right-click menu, in the inspector or on the Library tab. That is also one undo step.

In the [Tools window](#the-tools-window), right-click a library or a tool for the buttons of its pane (copy, **Add tool**, **Delete tool**).

The project file keeps the reference, not a copy: a line `tool_libraries = ["../shared/fusion-mill.toml"]`. The path is relative to the project file when the library and the project share a folder (so the two can move together), and a full path otherwise. When you **Save As** into another folder, the relative paths are rewritten so that they still point to the same files. See [Save, undo and recover](Save-Undo-Recover) for how projects are saved.

**Which library wins.** FluutCAM loads the project's `tools/` folder first, then the libraries in the list in the order shown, then any `--tools` files from the command line. If two libraries have the same id and version, the one loaded later replaces the earlier one, and a warning (`project.tools.replaces`) says so. A library with another version number is a different library.

**If a file is missing.** The project still opens. The browser marks the library, a warning (`project.tools.missing`) names the file, and a toolpath that used one of its tools shows a missing tool until the file is back. The reference stays in the project, so putting the file back is enough.

**Only files.** A reference is a path to a file on your computer or network drive that you can open. Web addresses (`https:`, `file:`) and network paths that start with `\` or `//` are not used (`project.tools.rejected`): opening a project never fetches anything from the network, and the library file is only read as data, never run.

A project that lists libraries is saved as format `fluut.project/1.1` or a later one. An older FluutCAM that opens such a project warns that newer fields will not be saved, because it does not know the list.

## The Tools window

![The Tools window](images/tools-window.png)

Open a project, then click **Tools** on the Library tab. The window lists every tool library the project can use, grouped by library, with its tools under it. Under each library's name are its id (with the major version, such as `shop@1`) and where it comes from: **Built-in**, **User folder** (the [user folder](Machines-and-Posts#the-user-folder-definitions-shared-by-all-projects), shared by all projects) or **Project** (the project's `tools/` folder, a library the project lists, or a `--tools` file). A library that a library of a folder earlier in the order (project, then user folder, then built-in) replaces says "Replaced" under its name, and its tools are marked replaced: projects use the other one.

Click a library to see it, or one of its tools to see its fields.

- **A built-in library** can be changed where it is: edit, add and delete its tools as those of your own, and [reset or compare it](Machines-and-Posts#reset-compare-and-newer-originals). A library whose file has an error has a row too. A copy is the better way for tools of your own: an update can then not touch them. **Make a copy** puts a copy in the project's `tools/` folder; **Make a copy in the user folder** puts it where every project can use it. A library of the project or the user folder has **Copy to the user folder** or **Copy to the project**. Under the list, **Copy a library to the project…** and **Copy a library to the user folder…** do the same from a menu of every library. A copy gets a new id, `user/<name>-copy`, and the name "Copy of …"; it is selected once it is made.
- **A tool of a library is edited in place.** The form has the name, the tool number, the shape, the sizes that apply to the shape, centre cutting, the holder and the cutting data for each material. Sizes are in millimetres, as in the file. A wrong entry shows its error in red under the field and stops **Save**. **Save** writes the library file, keeping its comments and everything the form does not show, and the project reads the library again at once, so the toolpaths' Tool lists and checks use the new values. The tool's id does not change, so toolpaths that use it keep it. Saving is not a change to the project, and the project's Undo does not undo it.
- **Save never writes old values back.** If the tool has changed in its file since you opened it here, for example in a text editor or in another window, **Save** writes nothing and says so. Click **Load the new values** to see what the file has now, and make your changes again.
- **Add tool** (shown when a library is selected) adds a 6 mm flat end mill called "New tool" to a library, and selects it. **Delete tool** asks first, then removes the tool from the file.
- **Undo change** and **Redo change**, or **Ctrl+Z** and **Ctrl+Y** while the window is open, step through the changes in the form. Typing in one field is one step.
- **Close** (or the cross) asks **Discard changes** or **Keep editing** if the tool has changes that are not saved. The same question comes when you click another tool.

The window works with the keyboard: **Tab** moves between the fields and buttons, **Space** or **Enter** presses a button.

There is no path field: copies go into the `tools/` folder under a name made from the library's id. To put a library from another place into the project, use **Add tool library…**.

## Import from Fusion

A Fusion tool library can be converted with **Import tools…** on the Library tab, or with `fluut tools import`. See [Import tools](Import-Tools).

## Not yet

- Picking a tool for a toolpath in the Tools window: the toolpath's Tool tab does that.
- Adding or removing the cutting data of a material in the window: add a `[[tool.preset]]` in the file with a text editor, and the window shows it.
- Changing a tool's id or moving a tool to another library in the window.
- Importing tool libraries from other CAM programs.

## Next

[Command line](Command-Line)
