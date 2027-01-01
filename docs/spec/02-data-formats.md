# 02 — Data Formats


## 2.0 Format policy

FluutCAM uses its own TOML formats. Other products' formats are supported only as import
sources (§2.5).

| Data | Native format | Extension (provisional) | Authored by |
|---|---|---|---|
| Project | TOML | `.fluut` | application (diffable, hand-readable) |
| Post-processor definition | TOML | `.post.toml` | humans |
| Machine definition | TOML | `.machine.toml` | humans |
| Tool library | TOML | `.tools.toml` | humans and application |
| Computed toolpath cache | binary sidecar (03 §3.4) | `<project>.fluut-cache/` | application |
| Toolpath / Setup template | TOML | `.template.toml` | humans and application |
| G-code output | text | per post | application |

Rationale: TOML is readable, supports comments, diffs well in version control, and has mature
Rust support (`toml` + `serde`). Every native file starts with a `format` key giving the schema
name and version, e.g. `format = "fluut.post/1"`. Readers MUST reject unknown major versions
and MUST report unknown keys as warnings (typo protection), not ignore them silently.

**[DECIDED — OQ-12]** Extensions as listed: `.fluut` for projects, `*.toml` double extensions for
definitions so editors highlight them as TOML.

## 2.1 Project file

The project holds the Model (imported geometry) and an ordered list of Setups, each with an
ordered list of Toolpaths (03 §3.1, §3.9). Geometry placement and transforms are Setup fields.

```toml
format  = "fluut.project/1"
name    = "Shaft"
units   = "mm"                                 # display/entry units; internal is always mm
machine = "user/my-router@2"                   # REQUIRED: latest 2.x; every Setup uses it
# post  = "user/my-router@3"                   # optional: instead of the machine's post; see below (format 1.3)
# tool_libraries = ["../shared/fusion-mill.toml"]   # optional; see below (format is then fluut.project/1.1)

[[geometry]]                                   # Model: one per imported file  
id   = "g1"
path = "parts/shaft.step"                      # relative to project file
kind = "step"                                  # step | craftx | stl | dxf | svg | bitmap
hash = "sha256:…"                              # change detection (§2.6.3)
unit = "mm"                                    # REQUIRED for stl, dxf (no unit in file)
                                               # no placement: positioning is per Setup
# source_id = "3f6c…"                          # craftx only: the link (§2.6.4)
# revision  = "7"
  [[geometry.body]]
  id   = "b-7f3a…"                             # stable body id (03 §3.5)
  name = "Shaft"

# ── Setup 1: rotary ──────────────────────────────────────────────
[[setup]]
id          = "s1"
name        = "Turn profile"
kind        = "rotary"                         # three_axis | rotary | indexed | sheet   (03 §3.9.2)
material    = "MDF"                            # selects tool cutting-data presets (2.4)
work_offset = "G54"
geometry    = { bodies = ["b-7f3a…"], scale = [1, 1, 1], mirror = [false, false, false] }
orientation = { rotary_axis = { face = "f-12" }, a_zero_toward = "+Z" }   # 03 §3.9.3
stock       = { kind = "cylinder", radius = 26, length = 120 }
zero        = { x = "stock_left" }             # Y, Z fixed on rotary axis for rotary/indexed
clearance   = { kind = "cylinder", radius = 35 }
fixtures    = [{ kind = "chuck", diameter = 80, length = 40 }]   # what holds the stock (03 §3.9.8)

  [[setup.toolpath]]
  id   = "t1"
  name = "Rotary rough"
  type = "rotary_rough"                           # fixed at creation (04 §4.13)  
  tool = "user/router-bits#flat-6"                # tool library id + tool id

    [setup.toolpath.tool_params]                  # group: Tool   (03 §3.10.2)
    spindle_rpm = 18000
    feed        = { cut = 1500, plunge = 750, lead_in = 1500 }

    [setup.toolpath.heights]                      # group: Heights (radii in rotary Setups)
    clearance = { ref = "setup_clearance" }
    top       = { ref = "stock_top" }

    [setup.toolpath.passes]                       # group: Passes, rotary_rough's own fields
    machining_tolerance = 0.01                    # mm  
    radial_step_down    = 2.0
    stepover_x          = 2.4
    pass_layout         = "even"                  #
    stock_to_leave      = 0.3

    [setup.toolpath.linking]                      # group: Linking
    retract = "minimum"
    ramp    = { kind = "helix", angle_deg = 3 }

  [[setup.toolpath]]
  id   = "t2"
  name = "Rotary finish"
  type = "rotary_around_a"                        # separate toolpath, not a roughing option
  # …

# ── Setup 2: indexed at 0°, inherits everything else from s1 ─────
[[setup]]
id          = "s2"
name        = "Flat at 0°"
based_on    = "s1"                             # unset fields inherited   (03 §3.9.4)
kind        = "indexed"
index_angle = { mode = "absolute", value = 0 }
stock       = { kind = "from_previous" }

  [[setup.toolpath]]
  id   = "t3"
  name = "Pocket flat"
  type = "pocket_2d"
  # …

# ── Setup 3: indexed, 90° on from s2 ─────────────────────────────
[[setup]]
id          = "s3"
name        = "Flat at 90°"
based_on    = "s2"
index_angle = { mode = "relative", value = 90 }
stock       = { kind = "from_previous" }

  [[setup.toolpath]]
  id   = "t4"
  name = "Pocket flat"
  type = "pocket_2d"

[[view]]                                       # saved camera views
```

**Format minor 2.** A project with a `craftx` source, a `source_id`/`revision` link or a pick
`name` is written as `fluut.project/1.2`; other projects keep the version they had. Readers
before minor 2 refuse a selection item with a `name` key and the `craftx` kind, so the
version tells them why. Unknown keys elsewhere stay warnings (§2.0).

**The project's post.** `post` (optional, after `machine`) is the post the user chose instead of
the machine's (§2.3). Without it the post is the machine's `post`; with neither, posting is
refused (`post.none`) until a post is named. The window, `fluut post` and scripts share this
rule; a post named for one run (`--post`, the script's `post` option) wins and is not saved.
Choosing another machine removes `post` in the same undo step, because a post belongs to a
controller. A project with the key is written as `fluut.project/1.3`; others keep the version
they had.

**Fingerprints of picks.** `[[pick]]` tables after the Setups hold what each pick by number looked
like (03 §3.5 item 5):

```toml
[[pick]]
of    = "t1"                                   # the toolpath or Setup that holds the pick
field = "geometry.drive_curves"                # a Setup's: geometry, orientation, stock
id    = "e-g1.1.5"                             # as in the field; of artwork "a1/e-g1.1.5"
kind  = "circle"                               # plane, cylinder, line, arc, body, layer, …; unknown
in    = "g1"                                   # the geometry source
# name = "…"                                   # of a body, a layer or a named face
dir   = [0, 0, 1]                              # unit vectors and angles in radians
at    = [60, 30, 0, 15]                        # places and lengths in mm; the order depends on `kind`
```

A pick of kind `unknown` fits nothing. An entry whose pick is gone is dropped with the next edit.
A project with fingerprints is written as `fluut.project/1.4`.

**Tool library references.** `tool_libraries` (optional) lists tool library files outside the project's `tools/` folder, one path each: relative to the project file (written with `/`) or absolute. They load after `tools/` and before `--tools` files; a library with the same id and version as an earlier one replaces it. A missing file is a warning, not an error. URLs and network paths are not accepted. The writer writes `fluut.project/1.1` only when the list is not empty. Design: D06 §7.2.1.

A three-axis Setup uses `orientation = { tool_axis = …, x_axis = … }`, a `block` stock, and any
zero point (03 §3.9.3):

```toml
orientation = { tool_axis = { face = "f-3" }, x_axis = "+X" }
stock       = { kind = "block", margin = [2, 2, 1] }
zero        = { method = "stock_top_corner", corner = "front_left" }
```

A Setup for flat material, a **Sheet**, has no model. Its kind is `sheet` (03 §3.9.2):

```toml
[[setup]]
id          = "s1"
name        = "Front"
kind        = "sheet"
material    = "Plywood"
sheet       = { width = 600, length = 400, thickness = 12 }     # X, Y, Z; each above 0
zero        = { method = "sheet", at = "front_left", z = "top" }
cut_through = 0.3                              # allowed depth into the table; absent = 0
clearance   = { kind = "plane", offset = 10 }
```

- A size may be missing while the user has not typed it yet. Such a file opens, and the Setup has the
  error `setup.sheet.size`, which names what is missing. A size of 0 or less is refused.
- `at` is one of the four corners, the middle of an edge (`front`, `back`, `left`, `right`) or
  `centre`; `z` is `top` or `table`. Both have defaults:
  `front_left` and `top`.
- `sheet`, `cut_through` and the zero method `sheet` are for this kind only. `geometry`,
  `orientation`, `index_angle` and `stock` are refused in it. The error names the key.
- `based_on` works between Sheets only.
- Clamps are given from the front left corner of the sheet, on its top, and not from the work zero.
- A project with a Sheet is written as `fluut.project/1.5`; others keep the version they had.

**Artwork** is what lies on a Sheet: a drawing, with a place on each Sheet that shows it (D19 §3.3).

```toml
[[artwork]]                                    # after [[geometry]]
id     = "a1"
name   = "Border"
kind   = "file"                                # the only kind so far
source = "g1"                                  # a DXF or SVG [[geometry]]
layers = ["Frame", "Holes"]                    # absent = all; may not be empty

  [[setup.artwork]]                            # in a [[setup]] of the kind sheet
  artwork = "a1"
  anchor  = "centre"                           # the nine places of `zero.at`
  at      = [0, 25]                            # from the anchor of the sheet to that of the artwork
  turn    = 90                                 # degrees, counter-clockwise; absent = 0
  scale   = [1, 1]                             # X and Y, each above 0; absent = [1, 1]
  mirror  = true                               # left and right exchanged; absent = false
  locked  = true                               # absent = false
  hidden  = true                               # not drawn; it still cuts; absent = false
```

**An inlay** is a pocket and the plug that fits in it (D19 §4.6). Its toolpaths are not in the file.

```toml
[[inlay]]                                      # after [[artwork]]
id           = "i1"
name         = "Star"
kind         = "v"                             # the only kind so far
artwork      = "a1"
tool         = "fluut/starter#vbit-60"         # one V tool for both halves
pocket_depth = 5                               # no default
glue_gap     = 0.5                             # the default
surface_gap  = 1                               # the default
border       = 10                              # the default
clear_tools  = ["fluut/starter#flat-6"]        # absent = the V tool clears; tables as in `passes.tools`
rpm          = 18000                           # of the V tool, and so `feed`, `step_down`, `stepover`;
                                               # absent = as for a new `engrave`
pocket = { setup = "s1" }                      # where the artwork lies on that Sheet
plug   = { setup = "s2", after = "t1", anchor = "centre", at = [0, 0], turn = 0 }
                                               # `after`: the row before it, absent = the first;
                                               # `enabled = false` on either half
```

- An unknown key in either table is an error, and so is the same artwork twice on one Sheet.
- `[[setup.artwork]]` is not inherited. In a Setup of another kind it is refused.
- Its order is the drawing order. It MUST NOT have an effect on a toolpath.
- `/` is not allowed in the id of an artwork or a geometry source.
- A project with artwork is written as `fluut.project/1.5`.

**Removed: `region`.** No toolpath ever kept to it. A file that has it is refused, and the message
says what to do instead (#136).

Inheritance in the file: a key present in a Setup is a local value; an absent key is inherited
from `based_on`. The writer MUST NOT copy inherited values into the child. Otherwise later parent
edits would stop flowing to it.

Toolpath keys:

- `type` names the toolpath type (04 §4.13).
- Parameters sit in the five groups of 03 §3.10.2: `tool_params`, `geometry`, `heights`,
  `passes`, `linking`. Only fields the type declares are allowed; any other key is an error.
- Keys use plain CAM terms (`stock_to_leave`, `step_down`, `stepover`).
- Geometry-group keys not shown above: `drive_faces`, `drive_curves`, `check_faces`,
  `excluded_faces`, `boundary`, `rest_from` (03 §3.10.5). A selection is an array of
  `{ body = id }`, `{ face = id }` or `{ edge = id }` tables; `edge` names a B-rep edge or a
  WireBody curve (03 §3.5). A face or edge of a model whose file names its faces also carries
  that **name**: `{ face = "f-0.12", name = "F2:top" }`,
  `{ edge = "e-0.3", name = "F2:top|F4:side:l4" }`. The id says where the entity is in the
  loaded body; the name says which entity was meant, and re-import finds it by name first
  (03 §3.5). The application writes names; a hand-written selection may leave them out.
- A height is `{ ref = …, offset = … }`. `ref` is a name (03 §3.10.2) or a pick of the model, one of
  `{ face = id }`, `{ edge = id }` and `{ vertex = id }`, with its `name` as in a selection. `vertex`
  names a corner, `v-<body>.<n>`, and stands only in a height.
- In a Sheet a selection is `{ artwork = "a1" }`, everything that the artwork shows, or
  `{ artwork = "a1", curve = "e-g1.1.17" }`, one curve of it.
- `material` on a Setup selects the `[[tool.preset]]` with the same `material` (2.4). A child
  Setup inherits it.
- Full per-type key lists: [D15](../design/D15-toolpath-parameters.md) for the common
  parameters and the M3 types; the rest **[OPEN]** (04 §4.13.7).

## 2.2 Post-processor definition

Engine semantics, inheritance, and resolution rules are in
[05](05-postprocessor-engine.md). Example of a leaf post that inherits from a dialect:

```toml
format  = "fluut.post/1"
id      = "user/my-router"
version = "3.0"
name    = "My router (LinuxCNC, 4th axis)"
extends = "fluut/linuxcnc@1"                # parent: latest 1.x
mixins  = ["fluut/mixin/rotary-a"]

[output]
extension = "ngc"

[words.X]                                     # override one word format from the parent
decimals = 4

[blocks.header]
mode  = "append"                              # add to parent's header, don't replace it
lines = ["(Machine: [MACHINE_NAME])"]

[blocks.tool_change]                          # replace parent's block entirely (default mode)
lines = [
  "M5",
  "G53 G0 Z0",
  "T[T] M6",
  "G43 H[T]",
]
```

`[tested]` says who has run the programs of the post (#88): `by` is `interpreter` (a controller's own
interpreter, in a test of this repository), `tester` (a person, on a machine or the controller's
simulator) or `none` (the default), and `with` names what ran them, needed unless `by` is `none`. It
describes this one post: it is not inherited through `extends` or `mixins`, and not in the post hash.
A post with none is marked "untested" wherever posts are listed, with a note that asks for a report,
and `fluut post` prints that note. A table that cannot be read counts as none.

## 2.3 Machine definition

Machines are layered like posts (05 §5.2): a vendor model can
extend a generic machine type, and a user machine can extend the vendor model.

```toml
format  = "fluut.machine/1"
id      = "user/my-router"
version = "2.0"
name    = "My router"
extends = "fluut/generic-3axis-router@1"
post    = "user/my-router@3"

[travel]                                       # machine coordinates of the spindle gauge line
x = [0, 1220]
y = [0, 2440]
z = [-150, 0]

[spindle]
rpm   = [6000, 24000]
ranges = []                                    # optional gear ranges

[feed]
max_cut   = 10000                              # mm/min
max_rapid = 15000

[[axis.rotary]]
name        = "A"                              # A | B | C: its letter in the program (05 §5.6)
parallel_to = "X"                              # X | Y; rotary and indexed Setups need X
centre      = { y = 600, z = -75 }             # optional: where the axis stands, as far as known (#215)
continuous  = true
direction   = "right_hand"                     # or left_hand: how +A turns the part (03 §3.9.3)
clamp       = "M10"                            # optional, with unclamp; emitted once the axis has turned (05 §5.6)
unclamp     = "M11"                            # optional, with clamp; emitted before the axis turns
limits_deg  = []

[tool_changer]
kind   = "atc"                                 # none | manual | atc
slots  = 8
style  = "m6_tool_table"                       # one_file_per_tool | pause | m6_touch_off
                                               # | m6_tool_table (#80); default
                                               # one_file_per_tool
reprobe_z = true                               # pause: a Z re-probe after each change
                                               # (default true; always where the post has
                                               # no length offset)
z_probe = "touch_plate"                        # prompt | touch_plate; default prompt

[touch_plate]                                  # needed with z_probe = "touch_plate"
position   = [-20, -20]                        # X, Y over the plate, work coordinates, mm
thickness  = 12.7                              # mm; the work Z where the tool touches it
probe_feed = 60                                # mm/min
max_depth  = 50                                # mm the probing move may go down

[park]
at_end = false                                 # retract and park at each program end

[post_overrides]                               # machine-specific post tweaks (05 §5.2.3)
"words.F.decimals" = 0
```

The tool change style must be one the post offers (05 §5.6). The built-in machines are
`m6_tool_table`; a machine made from another in the Machines window inherits its style. A
`z_probe = "touch_plate"` without a `[touch_plate]` table is an error. The top of the Z travel is where a `G53` retract goes. `homed` (top level, default false) says
that the machine is homed before a program runs; a machine whose `tool_changer.kind` is `atc` is
always homed. A program for a machine that is not homed has no move in machine coordinates (05
§5.6, #172).

The Machines window edits the values of the options that the machine's `post` declares (05 §5.5.2),
the `"options.NAME.value"` entries of `post_overrides`, whether written as one quoted key, dotted
keys or tables. An option without an entry has the post's default; a value equal to the default is
written when it is given. When `post` is changed in the window, entries that the new post does not
declare and the old one did are removed, after the window names them; every other entry of
`post_overrides` is kept as written.

Travel limits and the rotary `centre` are machine coordinates of the **spindle gauge line**, the
point where a tool of zero length would have its tip, as the soft limits of most controls. Tool
length compensation moves the tip below the gauge line by the tool's gauge length (§2.4); it does
not change the limits. Posting compares the program with them (D08 §7, #163): it refuses what no
place of the work zero can hold, and warns where it depends on that place or on the tool.

`centre` is a point on the axis line. Each coordinate is given by itself, as a table with some of
`x`, `y` and `z`, or as a list of all three, and one that is not given is **not known** (#215).
Nothing MAY take a value for it: the checks that need it are not made, and the others stay (03
§3.9.5, D08 §7). `y` and `z` are measured one by one and serve one check each, so one can be known
without the other; the coordinate along the axis serves none. No built-in machine gives a position.
Only those checks read it, and no move and no number of a program depends on it. A machine that
extends another and has its own `travel` for a direction does not inherit the position in that
direction, which was measured against the travel of the other machine; it gives its own
`[[axis.rotary]]` instead. In the Machines window an empty field is "not known", also where the
machine that is extended has a value.

## 2.4 Tool library

One file holds many tools. Geometry uses the cutter profile of
04 §4.2.1.

```toml
format = "fluut.tools/1"
id     = "user/router-bits"
name   = "Router bits"

[[tool]]
id          = "flat-6"
name        = "6 mm 2-flute flat"
number      = 1                               # ATC / T-number
shape       = "flat"                          # flat | ball | bull | v | taper | drill
diameter    = 6.0
corner_radius = 0.0
flute_length  = 22
centre_cutting = true                         # can plunge straight down; default true
# point_angle_deg = 118                       # drill shape only; default 118
# half_angle_deg = 45                        # v and taper shapes: half the included angle
# tip_diameter   = 0.2                        # v and taper shapes: tip diameter; default 0
# pitch          = 1.0                        # taps only: thread pitch, mm
overall_length = 60
shank_diameter = 6.0
holder      = { diameter = 20, length = 40 }  # check geometry (04 §4.2.1); starts at overall_length
names       = { de = "6 mm Schaftfräser" }    # localized names

# gauge length (tip to spindle gauge line) = overall_length + holder.length

  [[tool.preset]]                             # cutting data per material
  material   = "MDF"
  rpm        = 18000
  feed       = 2500
  plunge     = 800
  stepover   = 2.4
  stepover_rough = 3.0                        # the types that rough or clear (optional; else `stepover`)
  step_down  = 3.0
  optimal_load = 0.6                          # radial engagement of the optimised-load types (optional)
```

## 2.5 Imported definition formats

Definitions from other CAM products are imported and converted to native definitions. Importer
details and fidelity rules are in [05 §5.10](05-postprocessor-engine.md).

| Product | Kind | File | Approach |
|---|---|---|---|
| Vectric (VCarve, Aspire, Cut2D, Cut3D) | post | `.pp` (declarative text) | full static conversion (built: `fluut posts import`) |
| DeskProto | post, machine, cutter | `.ppr`, `.mch`, `.ctr` (INI) | not planned |
| Autodesk Fusion, HSMWorks, Inventor CAM | post | `.cps` (JavaScript) | sandboxed execution, after v1 **[DECIDED — OQ-13]** |
| SheetCAM | post | `.scpost` (Lua) | not planned (OQ-13) |
| FreeCAD CAM | post | Python script | not planned (OQ-13) |
| Vectric | tools | `.vtdb` (SQLite) | static conversion |
| Autodesk Fusion | tools | tool library JSON | static conversion |

Other products' definition files are subject to their licences. FluutCAM imports
files the user supplies. It MUST NOT ship third-party post files unless their licence allows it.

## 2.6 Input geometry formats

| Format | Ext | Body kinds produced | Status |
|---|---|---|---|
| STEP | `.step`, `.stp`, `.stpz` (gzip) | SolidBody, SheetBody, WireBody | **primary** 3D input |
| Craft exchange | `.craftx` | SolidBody, SheetBody | linked model from SolidCraft (§2.6.4) |
| STL | `.stl` (ASCII + binary) | MeshBody | supported |
| DXF | `.dxf` | WireBody | 2D/3D curves; arcs kept as circles; a body for each layer (§2.6.5) |
| SVG | `.svg` | WireBody | 2D curves; replaces EPS (no EPS in v1, decided 2026-10-31) (§2.6.5) |
| Bitmap | `.png`, `.jpg` | relief height map | supported |

Bitmap relief is inherently a sampled height map (one Z per pixel). It is the only input whose
geometry is a grid. It is converted to a B-spline or bilinear sheet surface over the pixel
lattice, and toolpaths are then solved against that surface under the DC-02 rules. Pass
endpoints come from the region, not from pixel positions.

### 2.6.1 STEP reader requirements

- **Schemas:** AP203 (ed. 1 and 2), AP214, AP242 MUST be accepted. Part 21 clear-text encoding.
  Part 28 (XML) is not required.
- **Representations:** `ADVANCED_BREP_SHAPE_REPRESENTATION`, `MANIFOLD_SURFACE_SHAPE_REPRESENTATION`,
  `GEOMETRICALLY_BOUNDED_WIREFRAME_SHAPE_REPRESENTATION`, `SHAPE_REPRESENTATION` with
  `MANIFOLD_SOLID_BREP`/`SHELL_BASED_SURFACE_MODEL`. Faceted B-rep
  (`FACETED_BREP`) imports as MeshBody.
- **Entities:** all geometry and topology entities in 03 §3.2 MUST be read without loss.
  Unsupported entities MUST be reported by name and count. They MUST NOT be silently skipped.
  No toolpath may be calculated on a body that lost a face, a shell or triangles in this way,
  and the simulation MUST report such a body as an error.
- **Assemblies:** `NEXT_ASSEMBLY_USAGE_OCCURRENCE` + `CONTEXT_DEPENDENT_SHAPE_REPRESENTATION`
  placements MUST be applied. Each instance becomes a Body; the assembly tree is shown to the
  user for selection.
- **Units and tolerance:** read from the representation context
  (`GLOBAL_UNIT_ASSIGNED_CONTEXT`, `GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT`).
- **Validation:** after import, check each body for open shells, non-manifold edges, and edges
  with gaps above modelling tolerance. Report findings.
- **Healing [DECIDED — OQ-04]:** v1 sews edges whose gaps are within modelling tolerance and
  merges duplicate vertices. It does no deeper repair (no gap filling, no trim rebuilding). Faces
  that are still invalid are reported and excluded from machining, and the user is told which.
- **Untrusted input:** bounded memory, bounded entity count, bounded reference depth, cycle
  detection on entity references. Malformed files fail with a located error (line, entity id).

### 2.6.2 STL reader

Vertices are welded within modelling tolerance and mesh adjacency is built. Normal flipping is
per body. Skipping back faces is a per-Toolpath option.

`unit` is REQUIRED for STL and DXF, because those formats carry no unit. The importer MUST ask
the user and MUST NOT assume.

### 2.6.3 Geometry file change detection

On project load, each geometry file is hashed and compared with its stored `hash`. If it
differs, the user is offered a re-import, which follows the identity rules in 03 §3.5.

Linked models (§2.6.4) are also checked while the window is open: when the window gains focus,
and every 2 s while it has focus, each linked file's hash is compared with the project's. A file
is hashed again only when its size or modification time moved (or on gaining focus). A change
raises a non-blocking notice, "Linked model changed: Update"; nothing is re-read or recalculated
until the user chooses Update (03 §3.5 item 4). No file-system watcher is used.

### 2.6.4 Craft exchange files (linked models)

A `.craftx` file is SolidCraft's exchange format `craft-exchange/1` ([SolidCraft RFC 0001](https://github.com/tangency-labs/solidcraft/blob/main/docs/rfcs/0001-craft-bridge.md),
a draft): a ZIP archive with `manifest.json`, one STEP part per body (`bodies/<n>.step`), the
face table `faces.json` and the read-only `params.json` and `meta.json`. FluutCAM imports it
as a **linked** model: kind `craftx`, with the link `{ source_id, revision }` and the file
`hash` stored on the geometry source. The design behind the file owns the geometry and the
face names; FluutCAM holds a read-only copy and picks by name.

- The reader MUST accept any minor version of major 1 and refuse other majors; refuse a file
  whose `requires` lists a capability it cannot read; warn about parts it does not know and
  skip them; check every part it reads against its SHA-256 in the manifest.
- The archive is untrusted input: at most 1 000 entries, 1 GiB unpacked, a cap on the
  compression ratio, and no entry name that could leave the archive (`..`, absolute paths,
  drive letters). Problems are `import.craftx.*` diagnostics.
- Face names are opaque strings. The face table's index counts the `ADVANCED_FACE` entities of
  the body's STEP part in file order (the RFC leaves this open); a name in the STEP face
  itself wins over the table, and a table point that is not on its face marks the name as
  found by geometry (`exact: false`).
- Geometry is in mm in the design's world frame; the manifest's unit is the display unit only.
- A linked file is never copied into the project folder (unlike other geometry files): the
  source's `path` names the file where the design writes it, relative to the project file when
  they share a folder, else absolute. Save As rewrites the path to name the same file.
- `fluutcam <file.craftx>` and `fluutcam --open <file.craftx>` open the file in a new project
  (the save dialog offers `<stem>.fluut` beside it). When the open project already links the
  file's `source_id`, opening it (from the command line or Import model) offers to update that
  source from the file instead, which then refers to that file. A running window does not take a
  file over yet; each launch is a window of its own.

Design: D04 §12 (reader), D06 §5.1 (re-import by name).

### 2.6.5 Drawings

- **Ids.** A body of the source `g1` is `b-g1.1`, `b-g1.2`, …, and a curve of it `e-g1.1.0`,
  `e-g1.1.1`, …. So a project MAY have several drawings.
- **Attributes.** Each curve keeps its layer, its groups or blocks (joined with `/`), the name or id
  of its shape, its colour (`#rrggbb`), whether it is filled, and the width of its line. They have
  no meaning to the program (D19 decision 15).
- **Hidden.** A curve that the drawing does not show is read and marked. A pick of a whole body or
  artwork MUST leave it out. It can be picked by itself.
- **Not outlines.** Text is not read as curves. The warning `art.text.ignored` gives the number and
  the first words. A shape with a line and no fill is read as its centre line, with the warning
  `art.stroke.only` when the line has a width.
- **Unit.** An SVG file has its size. For a DXF file the user chooses the unit; what the file
  declares (`$INSUNITS`) is a suggestion.

## 2.7 Output format

G-code text, defined entirely by the resolved post definition (05). Each output file carries a
provenance header (05 §5.9).

## 2.8 Saved toolpaths

Toolpaths are not saved in the project. Results are cached in a sidecar (03 §3.4, OQ-03).
