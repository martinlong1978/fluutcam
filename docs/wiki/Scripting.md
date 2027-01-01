# Scripting

A **script** is a short program that drives FluutCAM: it opens a project, changes settings, calculates, posts and saves, without you clicking. Use scripts to repeat a job on many projects, to change a setting across many toolpaths, or to build a project from a table.

Scripts are written in [Rhai](https://rhai.rs), a small language that looks like Rust and JavaScript. Files end in `.rhai`.

> **Today scripts run from the command line only**: `fluut run script.rhai project.fluut`. Running a script from the window, and the dialogs scripts can ask for (`fluut.ui`), are **not yet** available. See [Known limits](Known-Limits).

## A first script

Save this as `job.rhai` next to a copy of the `block` reference project:

```rhai
// Make the pockets coarser, calculate, post, save.
let p = fluut.project;
fluut.log(`${p.name} has ${p.setups.len} Setup(s)`);
for t in p.toolpaths {
    if t.type == "pocket_2d" {
        t.passes.stepover = 2.0;
    }
}
for r in p.calculate_all() {
    fluut.log(`${r.toolpath}: ${r.state}`);
}
let cut = p.toolpath("t3");
fluut.log(`${cut.name}: ${cut.state}, cut ${cut.result_summary.cut_length} mm`);
let out = p.post("all", fluut.args[0], #{ post: "fluut/linuxcnc" });
fluut.log(`wrote ${out.files.len} file(s)`);
p.save();
```

Run it:

```
fluut run job.rhai block.fluut -- out.ngc
```

```
Block has 1 Setup(s)
t1: calculated
t2: calculated
t3: calculated
Cut out: done, cut 1899.3057424164053 mm
wrote 1 file(s)
```

Everything after `--` goes to the script as `fluut.args` (here `out.ngc`) and the script may write those paths. The whole run is one undo step, but a headless run keeps no undo history, so call `p.save()` to keep your changes.

## The language in a minute

- `let x = 5;` makes a variable. `if`, `for item in list { }`, `while`, functions (`fn name(a) { }`) work as you expect.
- Text in backticks can hold `${expressions}`: `` `cut ${n} mm` ``.
- Lists are `[1, 2, 3]`. Maps are `#{ key: value }`. Both are written in file order.
- `try { ... } catch (e) { ... }` catches an error.
- One quirk: you cannot assign to the result of a call. Write `let t = p.toolpath("t2"); t.enabled = false;`, not `p.toolpath("t2").enabled = false;`. A property chain works: `t.passes.stepover = 2.0`.

## Values

A setting reads and writes the same value the project file holds, in the same units: millimetres, mm/min, rev/min, degrees and seconds. Where the file takes a length, a script may give text with a unit: `"0.25in"`, `"6mm"`.

| In the file | In a script |
|---|---|
| text | text |
| whole number | int |
| decimal number | float |
| true or false | bool |
| list | array |
| inline table | map |

## What a script can use

### `fluut`

| Member | What it is |
|---|---|
| `fluut.version` | The FluutCAM version as text |
| `fluut.require("1.2")` | Stops with an error unless the version is at least that |
| `fluut.project` | The current project (an error when none is open) |
| `fluut.has_project` | True when a project is open |
| `fluut.open(path)` | Opens a project file and makes it current (headless only) |
| `fluut.new_project("mm")` | A new project in memory, `"mm"` or `"inch"`, on the generic 3-axis router; it has no folder until `save_as` |
| `fluut.new_project("mm", "fluut/generic-4axis-router@1")` | The same, on that machine. A machine FluutCAM does not have is an error |
| `fluut.log(x)`, `fluut.warn(x)` | Print a line (`print(x)` works too) |
| `fluut.args` | The arguments after `--` |
| `fluut.exit(code)` | Ends the run with that exit code (0 to 255); the edits are kept |
| `fluut.read_csv(path)` | Reads a CSV file into a list of maps, from the header row. Numbers become numbers |
| `fluut.library` | The tools, machines, posts and templates the project can see |

### Project

| Member | What it does |
|---|---|
| `name`, `units` | Read or set. `units` is `"mm"` or `"inch"` and is for display only |
| `machine` | The project's machine, such as `"fluut/generic-3axis-router@1"`, which every Setup uses. Read or set; it cannot be empty, a machine FluutCAM does not have is an error, and so is a machine without a rotary axis while the project has rotary or indexed Setups. Adding a rotary or indexed Setup, or setting a Setup's `kind` to one, on a machine without a rotary axis is an error too |
| `path` | The project file |
| `setups`, `setup(name_or_id)` | The Setups, in order, and one by id or name |
| `toolpaths`, `toolpath(name_or_id)` | Every toolpath, and one by id or name |
| `model` | The model (below) |
| `add_setup(map)` | Adds a Setup; `map` holds Setup keys. The id and name are made up if you leave them out |
| `apply_template(ref)` | Adds a Setup from a template |
| `calculate_all()` | Calculates what is out of date; one report per toolpath |
| `post(target, path, opts)` | Calculates what is out of date, then posts. `target` is `"all"` or a Setup. `opts` can hold `post` (without it, the project's post: the one chosen, else its machine's), `date`, `time`, `notes`. Returns `#{ files: [...], leftover: [...], warnings: [...] }`; `leftover` holds the [files of an earlier program](Post-G-code#files-of-an-earlier-program) that are still in the folder |
| `save()`, `save_as(path)` | Saves the project |

### Setup

Its keys are properties: `id` (read only), `name`, `based_on`, `kind`, `material`, `work_offset`, `geometry`, `orientation`, `index_angle`, `stock`, `sheet`, `zero`, `cut_through`, `clearance`, `fixtures`. Reading gives the value the Setup really uses (its own, the parent's, or the default). Writing makes the value the Setup's own. Writing `()` goes back to inheriting.

Also: `is_inherited(key)`, `origin(key)` (`"local"`, `"default"` or the Setup it comes from), `reset(key)`, `toolpaths`, `toolpath(name)`, `add_toolpath(type, map)`, `apply_template(ref)`, `calculate()`, `remove()`.

#### Make a sheet

A [Sheet](Setups-Stock-and-Zero#a-sheet) is a Setup for flat material. This one takes a project with a tool library, adds a Sheet, puts a drawing in the middle of it, cuts the outline out and writes the program:

```
let p = fluut.project;
let s = p.add_setup(#{
    name: "Panel", kind: "sheet", material: "Plywood",
    sheet: #{ width: 600, length: 400, thickness: 12 },
    zero: #{ method: "sheet", at: "front_left", z: "top" },
});
let sign = p.import_artwork("sign.dxf", "mm");
let edge = p.add_artwork(#{ name: "Edge", source: sign.source, layers: ["Edge"] });
let hollow = p.add_artwork(#{ name: "Hollow", source: sign.source, layers: ["Hollow"] });
s.place(edge);
s.place(hollow, #{ anchor: "front_left", at: [40, 30] });
s.add_toolpath("contour_2d", #{
    name: "Cut out", tool: "shop#flat-6",
    geometry: #{ drive_curves: [edge] },
});
s.add_toolpath("pocket_2d", #{
    name: "Pocket", tool: "shop#flat-6",
    geometry: #{ drive_curves: [hollow] },
    heights: #{ bottom: #{ ref: "stock_top", offset: -5 } },
});
p.post("all", "panel.ngc");
p.save();
```

A contour cuts through the sheet if you give no bottom height. Every other type needs its depth.

### Artwork

[Artwork](Setups-Stock-and-Zero#artwork-on-a-sheet) is a drawing or a [shape](Draw-Shapes) for Sheets.

| Member | What it does |
|---|---|
| `project.import_artwork(path, unit)` | Imports a DXF or SVG file and makes artwork of it, named after the file. A DXF file needs `unit` |
| `project.add_artwork(map)` | Makes artwork: of a drawing that is in the project (`name`, `source`, `layers`), or a shape (`kind` and its settings, below) |
| `project.artwork`, `project.artwork(name)` | All artwork, or one by its name or id |
| `setup.place(artwork, map)` | Puts it on a Sheet, in the middle if `map` does not say otherwise. If it is there already, changes the keys of `map`: `anchor`, `at`, `turn`, `scale`, `mirror`, `locked`, `hidden` |
| `setup.unplace(artwork)` | Takes it off the Sheet |
| `setup.artwork` | The places on the Sheet, for reading |

| `kind` | Settings |
|---|---|
| `"rectangle"` | `size: [w, h]`; optional `corner: #{ style: "round", radius: 8 }`, with `square`, `round`, `chamfer` or `cut_in` |
| `"circle"` | `diameter` |
| `"ellipse"` | `size: [w, h]` |
| `"polygon"` | `sides`, `diameter` (through the corners) |
| `"star"` | `points`, `diameter`, `inner` (the inner diameter) |
| `"slot"` | `length` (end to end), `width` |
| `"curves"` | `curve`: a list of `#{ id: "c1", path: "M 0 0 L 40 0 A 40 20 180 Z" }`. `M` moves, `L x y` is a line, `A x y degrees` an arc to x, y that turns by that angle (counter-clockwise), `Z` closes |

Lengths take units: `diameter: "2in"`. The settings are properties of the artwork and can be set.

```rhai
let plate = project.add_artwork(#{ name: "Plate", kind: "rectangle", size: [200, 80],
                                   corner: #{ style: "round", radius: 8 } });
let hole = project.add_artwork(#{ kind: "circle", diameter: 6 });
let sheet = project.setup("Front");
sheet.place(plate, #{});
sheet.place(hole, #{ at: [-80, 0] });
```

An artwork has `id`, `name`, `kind`, `source`, `layers` and `remove()`. A shape has no `source`. `curves()` gives a map for each curve: `id`, `layer`, `group`, `name`, `color`, `hidden`, `fill`, `stroke` (the width of its line), `kind` (`"line"`, `"circle"`, `"arc"`, `"ellipse"` or `"curve"`), `radius`, `bounds` and `pick`. Use `pick` for a toolpath: `t.geometry.drive_curves = a.curves().filter(|c| c.layer == "Holes").map(|c| c.pick)`.

### Inlays

An [inlay](Make-an-Inlay) is a pocket and the plug that fits in it.

| Member | What it does |
|---|---|
| `project.add_inlay(map)` | Makes an inlay from `artwork`, `tool` and `pocket_depth`, and gives it an id |
| `project.inlays`, `project.inlay(name)` | All inlays, or one by its name or id |

The keys are those of the [project file](Make-an-Inlay#the-numbers): `name`, `artwork`, `tool`, `pocket_depth`, `glue_gap`, `surface_gap`, `border`, `clear_tools`, and for the V tool `rpm`, `feed`, `step_down` and `stepover`. What you leave out gets its usual value. Lengths take units: `glue_gap: "0.02in"`.

`pocket` and `plug` say where the halves are: a Setup, or a map with `setup`, `after` (the id of the toolpath that comes before the half) and `enabled`. `plug` also has its place on the sheet: `anchor`, `at` and `turn`. When you set `pocket` or `plug` later, only the keys of the map change.

All keys are properties that can be read and set. An inlay also has `id`, `calculate()` (both halves), `state`, `diagnostics` and `remove()`. The page [Make an inlay](Make-an-Inlay#with-a-script) has a whole script. A script cannot simulate, so use `fluut sim` to see how the halves fit.

### Toolpath

`id` and `type` are read only. `name`, `tool` (as `"library#tool"`) and `enabled` can be set. `setup` is the Setup it is in.

The five groups `tool_params`, `geometry`, `heights`, `passes`, `linking` are objects: `t.passes.stepover = 2.0` sets a value, `t.passes.stepover` reads the value you set (or `()` when it takes its default), `t.passes.stepover = ()` goes back to the default. `group.keys()` lists what you set, `group.fields()` lists everything the type has, and `group.to_map()` gives the values. A key the type does not have is an error: "`passes.stepover_x` is not a field of pocket_2d". The setting names are the ones on the [toolpath type pages](Toolpath-Types).

A height is a map with a reference and an offset. The reference is a name, or a level face, edge or corner of the model. Then the height follows the model when it changes. A `Face` object does for its id:

```
t.heights.bottom = #{ ref: "stock_top", offset: -5 };
let floor = fluut.project.model.bodies[0].faces.filter(|f| f.kind == "plane" && f.params.normal_is_vertical)[0];
t.heights.bottom = #{ ref: floor, offset: "0.2 mm" };
t.heights.top = #{ ref: #{ edge: "e-494.3" } };
print(t.heights.bottom.ref.face);
```

A corner is `#{ vertex: "v-494.3" }`. See [Add a toolpath](Add-a-Toolpath#heights-tied-to-the-model) for the rules.

A **2D pocket** can have a [list of tools](Add-a-Toolpath#a-pocket-with-several-tools) in place of its one tool. Set the whole list at once, and clear `tool`:

```
t.tool = "";
t.passes.tools = [
    #{ tool: "shop#flat-12" },
    #{ tool: "shop#flat-3", stepover: "1mm", feed: 900 },
];
```

`t.calculate()` then gives the sums of all the tools, and `parts` has the report of each one. A **V-carving** keeps its V tool in `tool`, and has the tools for its [flat areas](Add-a-Toolpath#a-v-carving-with-flat-areas) in `t.passes.flat_tools`, a list of the same kind. `state`, `result_summary` and `diagnostics` are about all the tools together.

`t.calculate()` calculates that toolpath. `t.state` is `"not_calculated"`, `"done"`, `"stale"` or `"error"`. `t.result_summary` has `cut_length`, `rapid_length`, `min_z`, `max_z`, `min` and `max` when the state is `"done"`. `t.diagnostics` lists the last calculation's messages, each with `code`, `severity`, `message` and `field`. `t.remove()` deletes the toolpath.

### Model, bodies and faces

`project.model` has `import_file(path)` (and `import_file(path, unit)`; STL and DXF need the unit), `reimport(source_id)`, `sources`, `bodies` and `body(name)`. `reimport` returns a map with `matched`, `unmatched`, `diagnostics` and, for a [linked model](Linked-Models), `picks` (one map per named pick: `toolpath`, `toolpath_name`, `field`, `name`, `outcome` (`exact`, `merged`, `split`, `by_geometry` or `missing`), `ids`, `at` and `text`), `broken` (the broken toolpath ids), `revision`, `unchanged` and `text`, the report `fluut model update` prints. A body has `id`, `name`, `kind` (`"solid"` or `"wire"`), `faces`, `bounds`. A face has `id`, `kind` (`"plane"`, `"cylinder"`, `"cone"`, `"sphere"`, ..., or `"mesh"` for a round face of an STL mesh), `params` (for a plane: `normal`, `origin`; for a cylinder: `axis`, `radius`, `diameter`, `inside`, ...) and `bounds`. These are for looking at the model, for example to pick all the holes of one diameter; they never change it.

### Library

`fluut.library.tools("fluut/starter")` lists a library's tools, `fluut.library.tool("fluut/starter#flat-6")` gives one, and `library.machines`, `library.posts` and `library.templates` list the ids.

## Errors, limits and safety

- An error names what went wrong in the same words as the project file reader. Catch it with `try`.
- A script may read and write the **project folder** and the paths given after `--`. Anything else is denied: "permission denied: the script may not write ...". It may load modules (`import "name" as m;`) from the project's `scripts/` folder only.
- A script cannot read the clock, the environment or random numbers. The same script on the same project gives the same result on every computer.
- Limits stop a runaway script: 50 million operations, call depth 64, strings of 1 MiB, arrays of about a million items, and 300 seconds in script code. A limit ends the run and cannot be caught.
- A project is not read or written outside the paths above, and scripts cannot start programs or use the network.

## Not yet

- Running a script from the window, and `fluut.ui` (dialogs for a script that asks you for a number, a choice or faces).
- Edges as script objects, moving a Setup or toolpath, and duplicating one.
- Cancelling a calculation that a script started, before the call returns.
- Generated reference documentation for every function; the member list above follows the [design](https://github.com/martinlong1978/fluutcam/blob/main/docs/design/D12b-scripting-api.md).

## Next

[Settings and updates](Settings-and-Updates)
