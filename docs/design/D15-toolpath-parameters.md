# D15 — Toolpath Parameter Definitions (`fluut-model`, `fluut-cam`)

Implements: [S 02 §2.1], [S 03 §3.3, §3.10], [S 04 §4.3.4, §4.12.4, §4.13.7], [S 08 §8.5,
§8.10a]. Builds on D06 §3 (parameter storage and field metadata), D08 (framework) and D09 §2.2,
§2.4, §4.3, §7 (strategies). Covers the common parameters and the first three types needed by
M3: `contour_2d`, `pocket_2d`, `parallel`. The other v1 types follow in M6 in the same form.
The other 19 v1 types are in [D15b](D15b-toolpath-parameters-2.md).

## 1. Conventions

### 1.1 How a field is described

Each field table gives:

| Column | Meaning |
|---|---|
| Key | TOML key inside its group table (`tool_params`, `geometry`, `heights`, `passes`, `linking`) [S 02 §2.1]; also the script key [S 09] |
| Type | Value kind (§1.3) and unit (§1.2) |
| Range | Allowed values. A value outside the range is a validation error unless the rule says warning |
| Default | Value used when the key is absent (§1.5) |
| Expr | **yes**: the inspector accepts an expression for it (§1.6); **—**: it does not |
| Depends on | Other fields this field's default, range, visibility or meaning depends on |

Validation rules are listed per section with a stable code and a severity (§1.7).

### 1.2 Units: stored and displayed

| Quantity | In the file and in code | In the inspector |
|---|---|---|
| Length | mm, `f64`, always, whatever the project `units` [S 02 §2.1] | project unit (`mm` or `inch`); an explicit unit in the entry wins (`6mm`, `0.25in`) [S 08 §8.10a] |
| Feed | mm/min | mm/min or in/min, by project unit |
| Spindle speed | rev/min | rev/min |
| Angle | degrees in the file (keys end in `_deg`, as `angle_deg` in [S 02 §2.1]); radians in code (design conventions) | degrees |
| Count | integer | integer |
| Ratio | plain number | plain number |

The writer stores lengths with shortest round-trip formatting (D06 §7.2). A value entered in
inches is converted once, at entry, and stored in mm. Re-display may therefore show a rounded
inch value; the stored mm value is the truth.

### 1.3 Value kinds

| Kind | TOML | `FieldKind` (D06 §3.3) |
|---|---|---|
| Length | float (integer accepted) | `Length { min, max }` |
| Angle | float (integer accepted) | `Angle` |
| Feed, Speed | float (integer accepted) | `Length`-like with feed unit |
| Count | integer | `Count` |
| Bool | boolean | `Bool` |
| Enum | snake_case string | `Enum` |
| Height | inline table `{ ref, offset }` (§2.4) | `Height` |
| Selection | array of inline tables (§2.3.1) | `FaceSet` / `Curve` |
| Point | array of 3 floats, model frame M, mm | `Point` |

A wrong TOML type is a load error (D06 §7.2), not a validation diagnostic.

### 1.4 Absent, default and set

- Every parameter is `Option<T>` in the document (D06 §3.1). Absent = `None` = use the default.
- A key present in the file is a local value, even when it equals the default. The writer never
  writes defaults.
- Unknown keys in `passes` are errors; in the other groups they are warnings (D06 §7.2). A key
  that belongs to a group but that the type does not declare (e.g. `boundary` on `contour_2d`)
  is an error [S 03 §3.10.3].

### 1.5 Default rules

Defaults use the `DefaultRule` forms of D06 §3.3:

| Form in the tables | Rule |
|---|---|
| `0.01` | `Const` |
| preset `step_down` | `FromTool`: the tool's cutting-data preset for the Setup's material [S 02 §2.4, S 03 §3.10.2] |
| Setup `…` | `FromSetup` |
| text with a formula | `Computed`, evaluated on the resolved values at calculation time |

Defaults are resolved at calculation time, so a preset edit changes every toolpath that uses
the default (D06 §3.1). A default marked **†** is a constant the spec does not fix. It was
accepted with the §7 decisions (decision 15) and may be tuned during M3 against real cuts.

When a `FromTool` default has no preset to come from (no matching preset, or the preset lacks
the key) and the key is absent, the field has no value. This is validation error
`param.required` (§1.7).

### 1.6 Expressions

Every Length, Angle, Feed, Speed and Ratio field accepts an expression in the inspector:
arithmetic, units, and the names `tool.diameter`, `tool.radius`, `tool.corner_radius`,
`tool.flute_length` [S 08 §8.5]. In v1 the inspector evaluates the expression at entry and stores
the number (D13 §4). Templates may store an expression as a string (D06 §4.4); it is evaluated
when the template is applied, against the tool chosen then. A project file holds numbers only.

### 1.7 Validation codes and messages

- Rules run on resolved parameters (defaults applied) in `ToolpathType::validate` (D08 §1),
  after every edit and before calculation. Rules that need geometry (chaining, closed regions)
  run at calculation start and are reported as calculation diagnostics.
- Severity **E** (error): the toolpath cannot be calculated; the inspector shows the message
  under the field. **W** (warning): calculation runs; the message is shown.
- Codes: `param.<key>.<rule>` for common fields, `param.<type>.<key>.<rule>` for type fields.
  Calculation diagnostics keep the `cam.` prefix (D08 §4.4).
- The Fluent message id is the code with `.` replaced by `-` (Fluent ids do not allow dots),
  e.g. `param.heights.order` → `param-heights-order`. Messages take the field values as
  arguments. Field labels and help use `param-<key>-label` and `param-<key>-help`.

### 1.8 Invalidation classes

Each field belongs to one class. The class decides which cached results change when the field
changes (D01 §4, D06 §6.1):

| Class | Invalidates | Keeps |
|---|---|---|
| **R** (result) | this toolpath's `ToolpathResult`; through it, its simulation, its post output, and — if the type updates in-process stock (§1.9) — every later toolpath in the Setup with `rest_from` set, and child Setups with `stock = from_previous` | earlier toolpaths |
| **P** (post) | post output and time estimate only. Numeric feeds are resolved at post time (D08 §9) | `ToolpathResult` and its cache file |
| **N** (none) | nothing computed (display only) | everything |

The `ToolpathResult` node hash covers R fields only, so P fields keep the cache (D01 §4,
[S 03 §3.4]; §7, decision 1). P fields feed the `PostOutput` node.

### 1.9 Types and in-process stock

| Type | Updates in-process stock (D08 §7) | Reads it |
|---|---|---|
| `contour_2d` | yes (2-D types update stock) | no |
| `pocket_2d` | yes | when `rest_from` is set |
| `parallel` | yes (top map, #47) | no |

## 2. Common parameters

Each type declares which common fields it uses (§3–§5). This section defines them once.

### 2.1 Toolpath item keys

Keys directly in `[[setup.toolpath]]`, outside the groups.

| Key | Type | Range | Default | Expr | Depends on | Class |
|---|---|---|---|---|---|---|
| `id` | string | unique in project | assigned | — | — | N |
| `name` | string | non-empty | type label + number | — | — | P (comments in output) |
| `type` | Enum | catalogue ids [S 04 §4.13] | — (required) | — | Setup `kind` | fixed at creation |
| `tool` | DefRef `library#tool` | existing tool | — (required) | — | — | R |
| `enabled` | Bool | | `true` | — | — | R for downstream stock; P for itself |
| `template` | DefRef | | absent | — | — | N (informational, D06 §4.4) |

| Code | Sev | Rule |
|---|---|---|
| `param.type.setup_kind` | E | type allowed in the Setup's kind [S 03 §3.10.3]; all three types here: `three_axis`, `indexed`, `sheet` |
| `param.type.sheet` | E | the type needs a model or a rotary axis, and the Setup is a `sheet` (#136) |
| `param.sheet.depth` | E | the depth field is set, on a `sheet` (D19 §3.2, #136) |
| `param.heights.reference.sheet` | E | no `model_top`, `model_bottom`, `work_zero` or pick on a `sheet` (#136, #242) |
| `param.tool.missing` | E | `tool` resolves in the definition library |
| `param.tool.diameter` | E | tool diameter > 0 (D09 §7) |

### 2.2 Tool group — `tool_params`

| Key | Type | Range | Default | Expr | Depends on |
|---|---|---|---|---|---|
| `spindle_rpm` | Speed, rev/min | > 0 | preset `rpm` | yes | tool, Setup material |
| `feed.cut` | Feed, mm/min | > 0 | preset `feed` | yes | tool, Setup material |
| `feed.plunge` | Feed | > 0 | preset `plunge` | yes | tool, Setup material |
| `feed.ramp` | Feed | > 0 | `feed.cut` † | yes | `feed.cut` |
| `feed.lead_in` | Feed | > 0 | `feed.cut` † | yes | `feed.cut` |
| `feed.lead_out` | Feed | > 0 | `feed.lead_in` † | yes | `feed.lead_in` |
| `feed.transition` | Feed | > 0 | `feed.cut` † | yes | `feed.cut` |
| `coolant` | Enum `off` \| `flood` \| `mist` | | `off` † | — | post `coolant_on` event [S 05] |

`feed` is an inline table; each sub-key is optional on its own.

All Tool-group fields are class **P**.

| Code | Sev | Rule |
|---|---|---|
| `param.required` | E | a field with a `FromTool` default has neither a value nor a preset |
| `param.tool_params.spindle_rpm.machine_range` | W | `spindle_rpm` within the machine's `spindle.rpm` [S 02 §2.3] |
| `param.tool_params.feed.machine_max` | W | each feed ≤ machine `feed.max_cut` |
| `param.tool_params.coolant.unsupported` | W | coolant ≠ `off` and the resolved post has no `coolant_on` block |

### 2.3 Geometry group — `geometry`

#### 2.3.1 Selections

A selection is an array of inline tables, each naming one persistent entity:

```toml
drive_curves = [{ body = "b-91c0…" }, { edge = "e-3f2a…" }, { face = "f-12" }]
```

| Item | Meaning |
|---|---|
| `{ body = id }` | every curve of a WireBody, or every face of a Sheet/Solid body |
| `{ face = id }` | one face. In a curve selection, a planar face gives its loops |
| `{ edge = id }` | one B-rep edge or one WireBody curve |

Curve selections are chained: curves whose ends meet within modelling tolerance join into one
chain, in selection order. Chains are projected along the tool axis onto the XY plane of W for
2-D types; their Z is kept for the `selection` height reference (§2.4).

#### 2.3.2 Fields

| Key | Type | Range | Default | Expr | Depends on | Class |
|---|---|---|---|---|---|---|
| `drive_faces` | Selection (faces) | faces of the Setup's bodies | 3-D types: empty = all faces of the Setup's bodies [S 03 §3.3]; with picked faces the 3-D roughing types clear the stock over them only (D15b §4). 2-D types: empty = none | — | Setup `geometry` | R |
| `drive_curves` | Selection (curves) | edges, wire curves, planar faces | empty | — | Setup `geometry` | R |
| `check_faces` | Selection (faces) | | all faces not in `drive_faces` or `excluded_faces` [S 03 §3.3] | — | `drive_faces`, `excluded_faces` | R |
| `excluded_faces` | Selection (faces) | | empty | — | — | R |
| `open_edges` | Bool | | `true` | — | `drive_faces`; `pocket_2d`, `optimised_load_2d` and `horizontal` only | R |
| `boundary.curves` | Selection (curves) | closed chains | absent = no boundary | — | — | R |
| `boundary.side` | Enum `inside` \| `outside` | | `inside` † | — | `boundary.curves` | R |
| `boundary.tool_containment` | Enum `inside` \| `centre` \| `outside` | | `inside` † | — | `boundary.curves`, tool radius | R |
| `rest_from` | Enum `off` \| `previous` | | `off` | — | earlier toolpaths in the Setup | R |

- 2-D types take their chains from `drive_curves`, from `drive_faces`, or from both; each type
  says which faces it accepts (§3, §4). At least one of the two must be non-empty. "Empty = all
  faces" applies to 3-D types only, so a 2-D toolpath never machines every face by default.
- A chain that is there twice in the same place counts once (#207). For types that clear or carve
  a region (`pocket_2d`, `optimised_load_2d`, `engrave`) and for boundaries this is a closed chain
  that is the same seen from above; the one that stays has the Z range of both. For types that
  follow their chains (`contour_2d`, `trace`, `chamfer_2d`) the Z range must be the same too, and an
  open chain that lies on a part of another chain is left out as well. A closed chain in another one
  that is not a copy is an island.
- `open_edges` (#238, D09 §2.2): where the part beside a picked floor is lower than the floor, the edge
  is no wall, and the tool goes past it as far as it must to cut the floor clean. Other faces that lie
  below a floor and touch it can then be drive faces too: they are milled over at the depth of the
  floor, and what is below the floor is not cut. Picked curves are always walls. `false` makes every
  edge of a floor a wall.
- `boundary` is one inline table with the three keys [S 03 §3.3]. `tool_containment` offsets the
  boundary by −R, 0 or +R before it limits the region (D08 §3).
- `rest_from = "previous"` takes the starting stock from the in-process stock after all earlier
  enabled toolpaths in the Setup, including stock carried from a parent Setup [S 03 §3.10.5,
  §3.9.6]. Choosing a subset of earlier toolpaths is not in v1 (§7, decision 6).

| Code | Sev | Rule |
|---|---|---|
| `param.geometry.drive.empty` | E | a 2-D type has both `drive_curves` and `drive_faces` empty |
| `param.geometry.drive_faces.kind` | E | a 2-D type has a drive face it cannot use (`contour_2d`: not a vertical wall; `pocket_2d` with `open_edges = false`, or with no floor picked at all: not planar and horizontal) |
| `param.geometry.drive_faces.above_floor` | E | with `open_edges`, a drive face of `pocket_2d` or `optimised_load_2d` that is no floor reaches above the floor it touches; the message names the face (W in `horizontal`, which leaves the face out) |
| `param.geometry.drive_faces.apart` | E | with `open_edges`, a drive face of `pocket_2d` or `optimised_load_2d` that is no floor touches no picked floor, not even through other lower faces |
| `cam.geometry.rib_left` | W | material stands above a floor over lower ground that is not picked, between the passes on both sides; the message has the size, the places and the faces |
| `cam.geometry.edges_closed` | W | the part cannot be sectioned at a floor: the edges of the floors are walls there |
| `param.geometry.selection.missing` | E | a selected id is not in the model (after re-import, [S 03 §3.5]) |
| `param.geometry.overlap` | E | a face is in more than one of `drive_faces`, `check_faces`, `excluded_faces` |
| `param.geometry.boundary.open` | E | a `boundary` chain is not closed |
| `cam.geometry.chain_heights` | E | the bottom (the top of a V-carving) is `selection` and the edges of one picked loop or chain differ in height by more than the machining tolerance, at most 0.1 mm, and more than the model tolerance |
| `cam.geometry.chain_self_intersects` | E | a chain intersects itself, or a closed chain of a region or a boundary only goes forth and back along itself (at calculation start) |
| `cam.geometry.chains_cross` | E | two closed curves of `pocket_2d`, `optimised_load_2d` or `engrave`, or of a boundary, cross each other by more than half of `machining_tolerance`; the message names the places (#159) |
| `cam.geometry.chains_double` | W | a picked chain, or one of a boundary, runs within half of `machining_tolerance` of another one all along, whichever way it runs and wherever it starts, and is left out; the message says how many and where the first starts (#207) |
| `cam.geometry.chains_near` | E | two closed curves of `pocket_2d`, `optimised_load_2d` or `engrave`, or of a boundary, are no more than 0.1 mm apart all along but are not copies (#207) |
| `cam.geometry.chains_touch` | E | an island in the curves of `pocket_2d`, `optimised_load_2d` or `engrave`, or in a boundary, touches the outline around it or another island; the offsets of such a region can leave it out (#209) |
| `cam.geometry.drawing_incomplete` | W | the toolpath, or its boundary, picks single curves of a drawing file that has curves which could not be read, on any layer; the message names the layers (#206) |

### 2.4 Heights group — `heights`

Each height is `{ ref = <reference>, offset = <Length> }` [S 03 §3.10.2]. `offset` defaults to
0. Values resolve to Z in the work frame W.

| Reference | Resolves to |
|---|---|
| `setup_clearance` | Setup `clearance` plane |
| `stock_top`, `stock_bottom` | Setup stock bounds along the tool axis |
| `model_top`, `model_bottom` | bounds of the Setup's bodies along the tool axis |
| `work_zero` | Z = 0 of the work frame W (§7, decision 4) |
| `selection` | top/`feed`/`retract`/`clearance`: highest Z of the drive selection; `bottom`: lowest Z of the drive selection. The 2-D and hole types resolve `bottom` for each floor, chain or hole by itself (#169), and `chamfer_2d` and `engrave` their `top` |
| `{ face = id }`, `{ edge = id }`, `{ vertex = id }` | a **tied height** (#242, D20 §4): the Z of that face, edge or corner. It must be level within 0.01 mm; its highest point counts. Not in a rotary Setup and not on a Sheet |

| Key | Range | Default | Depends on |
|---|---|---|---|
| `clearance` | ≥ `retract` | `{ ref = "setup_clearance" }` | Setup clearance |
| `retract` | ≥ `feed` | `{ ref = "stock_top", offset = 5 }` † | stock |
| `feed` | ≥ `top` | `{ ref = "top", offset = 2 }` † (relative to resolved `top`) | `top` |
| `top` | > `bottom` (≥ for `parallel`) | per type | per type |
| `bottom` | | per type | per type |

`offset` is a Length (mm in the file), accepts expressions, and may be negative. All Heights
fields are class **R**: they move cuts or links.

A tied height that is missing (`model.pick.missing`) or not proven (`model.pick.unproven`) stops the
toolpath, as every pick does. It never falls back to the default.

`feed`'s default refers to the resolved `top`; this is the only height that may take `top` as a
reference. Users cannot choose `top` or another height as a reference (§7, decision 4).

| Code | Sev | Rule |
|---|---|---|
| `param.heights.order` | E | clearance ≥ retract ≥ feed ≥ top, and top > bottom (top ≥ bottom for `parallel`) |
| `param.heights.reference.empty` | E | `selection` used but the drive selection is empty |
| `param.heights.reference.unknown` | E | the reference is none of the above |
| `param.heights.pick.not_level` | E | the lowest and the highest point of what the height is tied to are more than 0.01 mm apart in this Setup |
| `param.heights.pick.body` | E | what the height is tied to is on a body that the Setup does not have |
| `param.heights.pick.rotary` | E | the height is tied to the model in a rotary Setup, where heights are radii |
| `param.heights.below_stock` | W | `bottom` below `stock_bottom` (cuts the fixture) |

### 2.5 Passes group — common fields

The type-specific Passes fields are in §3–§5. These are shared:

| Key | Type | Range | Default | Expr | Depends on | Class |
|---|---|---|---|---|---|---|
| `machining_tolerance` | Length | ≥ 1e-4 (D09 §7) | `0.01` [S 03 §3.3] | yes | — | R |
| `max_segment_length` | Length | > 0 | absent = no cap | yes | — | R |
| `output_arcs` | Bool | | `true` [S 03 §3.3] | — | post arc support | R |
| `pass_layout` | Enum `even` \| `fixed_from_edge` | | `even` [S 04 §4.12.4] | — | — | R |
| `stock_to_leave` | Length | 2-D types: > −R; 3-D types: > −r (corner radius; ≥ 0 for flat tools) (§7, decision 3) | `0` [S 03 §3.10.4] | yes | tool | R |
| `stock_to_leave_axial` | Length | ≥ 0 | `stock_to_leave` | yes | `stock_to_leave` | R |

A negative `stock_to_leave` cuts past the model, for inlays and press fits.
`stock_to_leave` is radial (walls) for 2-D types and a uniform normal offset for 3-D finishing
types. `stock_to_leave_axial` applies to floors and is used by 2-D types only.

| Code | Sev | Rule |
|---|---|---|
| `param.passes.machining_tolerance.min` | E | ≥ 1e-4 mm |
| `param.passes.stock_to_leave.range` | E | `stock_to_leave` at or below the lower bound for the type and tool |
| `param.passes.stock_to_leave.negative` | W | `stock_to_leave` < 0 (the cut goes past the model) |
| `param.passes.machining_tolerance.coarse` | W | > 0.1 mm † |
| `param.passes.max_segment_length.short` | W | < 10 × machining tolerance (very long output) |
| `param.passes.stepover.max` | E | stepover (given or computed) ≤ tool diameter (D09 §7) |
| `param.passes.stepover.flat_width` | W | flat and bull tools: stepover > D − 2·corner radius (floor cusps) |
| `param.passes.stepover.fine_for_roughing` | W | ball and bull tools in a type that takes the roughing stepover: nothing typed, the preset has no `stepover_rough`, and its `stepover` < 0.15 · D |
| `param.passes.step_down.flute` | W | step-down > tool flute length |

**Two stepovers in a preset (#246).** A preset may hold `stepover_rough` beside `stepover`.
Where nothing is typed, these types take `stepover_rough` when the preset has it:
`pocket_3d` and `rotary_rough` with any tool, `pocket_2d` and `face` with any tool but a ball
(its ridges stay on the floor that these finish). All others take `stepover`; the optimised
load types have `optimal_load`. Without `stepover_rough` every type takes `stepover`: no rule
from the diameter, for a cut larger than the user wrote can break a tool. The warning
`param.passes.stepover.fine_for_roughing` says so instead; 15 % of D lies between the usual
finishing steps (5 to 10 %) and roughing steps (30 to 50 %).

### 2.6 Linking group — `linking`

| Key | Type | Range | Default | Expr | Depends on |
|---|---|---|---|---|---|
| `retract` | Enum `full` \| `minimum` \| `stay_down` | | `minimum` † | — | — |
| `safety_distance` | Length | ≥ 0 | `1` † | yes | `retract` = `minimum` |
| `transitions` | Enum `direct` \| `smooth` | | `direct` † | — | `retract` ≠ `full` |
| `lead_in.kind` | Enum `none` \| `arc` \| `linear` | | per type | — | — |
| `lead_in.radius` | Length | > 0 | `0.5 · tool.diameter` † | yes | `lead_in.kind` = `arc` |
| `lead_in.length` | Length | ≥ 0 | `0` (arc) / `tool.radius` (linear) † | yes | `lead_in.kind` |
| `lead_out` | as `lead_in` | | same as `lead_in` | | `lead_in` |
| `ramp.kind` | Enum `plunge` \| `zigzag` \| `helix` \| `profile` | per type | per type | — | — |
| `ramp.angle_deg` | Angle | (0, 90] | `3` † (value in [S 02 §2.1] example) | yes | `ramp.kind` ≠ `plunge` |
| `ramp.radius` | Length | > 0 | `0.5 · tool.diameter` † | yes | `ramp.kind` = `helix` |
| `order` | Enum `by_level` \| `by_area` | | `by_level` (D08 §8.1) | — | types with levels |

- Leads: `arc` is a tangent quarter arc of `radius`, in the plane of the pass (2-D types) or
  vertical (3-D finishing) (D08 §8.3). `length` adds a straight tangent before an arc lead-in
  (after an arc lead-out); for `linear` it is the whole lead. `lead_out` absent copies `lead_in`;
  a `lead_out` table that sets only some keys takes the others from the resolved `lead_in`
  (`length` only when the kinds match). The arc comes from the side the tool is on, away from
  the material.
- A lead that would go into the part, or out of the area being cleared, is made shorter (1/2,
  1/4), turned towards the tool's side (30°, 60°, 90°) or left out (D08 §8.3). So the settings give the
  largest lead, not one that is always made.
- `safety_distance` is the clearance above the highest drop along a link for `minimum` retracts
  (D08 §8.2).
- Ramps apply to entries into material. If the chosen ramp does not fit the region, the
  framework falls back helix → zigzag → plunge and reports `cam.linking.ramp_fallback` (W).
  A ramp starts at the level above (the top for the first level); above that the tool plunges
  in cleared material. `profile` follows the pass backwards from its start (closed chains) or
  goes out and back along it (open chains), so it replaces the lead-in of that entry; over
  tabs it falls back to `plunge`. With `control` compensation every ramp does: the control is not
  yet beside the path, so the ramp would run on the edge.
- `retract`: `stay_down` keeps the tool down when the straight link stays inside the area's
  tool-centre region at the same level; `minimum` does so only for links up to one tool
  diameter, else retracts as below; `full` always retracts to `retract`.

All Linking fields are class **R**.

| Code | Sev | Rule |
|---|---|---|
| `param.linking.lead.radius` | E | `arc` lead with radius ≤ 0 |
| `cam.linking.lead.changed` | W | some leads did not fit and were made shorter or turned (2-D types, `horizontal` and 3-D roughing) |
| `cam.linking.lead.dropped` | W | some leads did not fit at any size or turn and were left out (the same types) |
| `cam.linking.lead.compensation` | E | `contour_2d` with `control` compensation has no room for a lead, or an entry or exit without one |
| `cam.linking.retract.raised` | W | `heights.retract` is not above the material on the way between two cuts: that rapid goes `safety_distance` above the material (#177) |
| `cam.linking.clearance.raised` | W | `heights.clearance` is not above the material: the toolpath starts and ends `safety_distance` above its top (#177) |
| `cam.model.cut_into` | W | a 2-D type (`contour_2d`, `pocket_2d`, `optimised_load_2d`, `trace`, `chamfer_2d`, `engrave`, `face`, `bore`) cuts into the model by more than 1.5 times `machining_tolerance`, apart from a negative stock to leave and the chamfer itself; the message gives the depth and the places. `trace` and `engrave` count only what is above their top (#171) |
| `cam.model.overhang` | W | the model hangs over the tool beside a shank narrower than the cutter, so what is below the overhang was not checked (#171) |
| `param.linking.ramp.angle` | E | angle outside (0, 90] |
| `param.linking.ramp.plunge_tool` | W | `plunge` ramp with a tool that has `centre_cutting = false` [S 02 §2.4] |

Every type's result is checked against the parts of the tool that do not cut (S 04 §4.14, D08
§4.4):

| Code | Sev | Rule |
|---|---|---|
| `cam.collision.trimmed` | W | the cutter above its flute length, a wider shank or the holder would meet the model (those cutting moves were left out and linked round) or the stock (left out and linked round the same way; the stock follows every earlier toolpath and the toolpath's own earlier passes, #47; the cutter above its flute length may touch the stock and only not go into it, #248) |
| `cam.collision.mostly_left_out` | W | a quarter or more of the cutting is left out for one of those reasons; the first message of the toolpath, with the share, the reason and what to do: clear the stock there first, or a longer tool (#268) |
| `cam.collision.compensation` | E | moves would be left out of a pass with `control` compensation (after the gap the control would put the tool down on the edge) |

## 3. `contour_2d`

Profile along curves, or along the projection of walls, at one or more depths, with optional
finishing passes and tabs (D09 §2.4). Finishing type: no stock-clearing layers
[S 03 §3.10.4].

**Common fields used:** item keys; all of `tool_params`; `drive_curves`, `drive_faces` (vertical
wall faces: their bottom edges are profiled), `excluded_faces`; all heights; `machining_tolerance`,
`max_segment_length`, `output_arcs`, `stock_to_leave`, `stock_to_leave_axial`; all of
`linking`. **Not used:** `check_faces` (§7, decision 5), `boundary`, `rest_from`, `pass_layout`
(depth levels are always `even`, D09 §2).

**Type defaults for common fields:** `heights.top = { ref = "stock_top" }`,
`heights.bottom = { ref = "selection" }`, `lead_in.kind = "arc"` †,
`ramp.kind = "plunge"` (allowed: `plunge`, `profile`).

### 3.1 Side and direction

Closed chains take `inside` or `outside`; open chains take `left` or `right`, seen along their
selection direction (§7, decision 14). Internally, closed chains are oriented counter-clockwise
seen from +Z of W, so `inside` is `left` and `outside` is `right`. The tool centre path is the
chain offset by R + `stock_to_leave` to the chosen side (`on`: no offset).

`direction` sets the travel direction along the chain. With the spindle turning clockwise (M3),
climb means the material is on the right of the tool in the direction of travel. `direction`
reverses the traversal when needed; it never changes `side`. With `side = "on"` both sides cut
and `direction` is not used; open chains are then cut in selection direction.

### 3.2 Fields (`passes`)

| Key | Type | Range | Default | Expr | Depends on |
|---|---|---|---|---|---|
| `side` | Enum `inside` \| `outside` \| `left` \| `right` \| `on` | `inside`/`outside` closed chains only; `left`/`right` open chains only | `outside` for closed chains, `right` for open † | — | chain closure |
| `direction` | Enum `climb` \| `conventional` | | `climb` | — | `side` ≠ `on` |
| `compensation` | Enum `computer` \| `control` \| `wear` | | `computer` | — | `side`, post |
| `step_down` | Length | > 0 | preset `step_down` | yes | tool, material |
| `depth_count` | Count | ≥ 1 | absent | — | replaces `step_down` |
| `finishing_pass_count` | Count | 0 … 10 † | `0` | — | — |
| `finishing_stepover` | Length | (0, D] | `0.1 · tool.diameter` † | yes | `finishing_pass_count` > 0 |
| `finish_every_level` | Bool | | `false` | — | `finishing_pass_count` > 0 |
| `spring_pass_count` | Count | 0 … 5 † | `0` | — | — |
| `start_point` | Point | | absent = nearest to the previous end (D09 §2.4) | — | closed chains |
| `tabs.mode` | Enum `off` \| `count` \| `distance` \| `points` | | `off` | — | — |
| `tabs.count` | Count | ≥ 1 | `4` † | — | `tabs.mode` = `count` |
| `tabs.distance` | Length | > `tabs.width` | `100` † | yes | `tabs.mode` = `distance` |
| `tabs.points` | array of Point | ≥ 1 point | — | — | `tabs.mode` = `points` |
| `tabs.width` | Length | > 0 | `tool.diameter` † | yes | `tabs.mode` ≠ `off` |
| `tabs.height` | Length | (0, top − bottom] | `1` † | yes | heights |
| `tabs.ramp_angle_deg` | Angle | (0, 90] | `45` † | yes | `tabs.mode` ≠ `off` |

- **Depths.** If `depth_count` is set, levels are `depth_count` even steps from top to bottom.
  Otherwise levels are `layout(top, bottom, step_down)` in even mode (D09 §2), so no step
  exceeds `step_down`. The last level is always exactly `bottom + stock_to_leave_axial`.
  `step_down ≥ top − bottom` gives one depth.
- **Finishing passes.** At each level, passes at offsets R + `stock_to_leave` +
  i·`finishing_stepover`, for i = `finishing_pass_count` … 0; the last pass is on the final
  offset (D09 §2.4). With `finish_every_level = false` (default), levels above the last are cut at
  the final offset only, and the finishing passes run at the last level. With `true`, every level
  gets them (§7, decision 7).
- **Spring passes** repeat the final pass at the final level, unchanged.
- **Compensation.** `computer`: the offset is in the path. `control`: the path is the chain
  offset by `stock_to_leave` only, and the post emits `cutter_comp_left/right` on the lead-in and
  `cutter_comp_off` after the lead-out (D10 §4.6). `wear`: as `computer`, and the post also emits
  the compensation events, so the operator can adjust wear.
- **Leads with `control`** (#156). The tool goes down with its centre on the start of the
  program's path, and the control moves it aside on the first move after G41. So the path must
  start and end away from the edge. Both leads must have a straight part, and an arc a radius, of at
  least the tool radius + 0.01 mm (rounded up to 0.01 mm); anything else is an error, also the
  default lead, an arc of the tool radius. The reasons, from the controls' own documents:
  - LinuxCNC refuses a first move that is not longer than the tool radius, and an inside arc that
    is not wider than it. It allows a first move on an arc, but moves the arc.
  - Fanuc controls stop with an alarm when the offset starts or is cancelled in G2 or G3 (alarm
    34), so an arc alone is not enough at either end.
  - After G40 LinuxCNC takes the programmed point as its position, so even a move along Z alone goes
    back to that point aslant; other controls go back with the next X or Y move. So the program goes
    up before G40 (D10 §4.6, #198). The place beside the end of the lead-out must be clear for that,
    so a missing lead-out is an error too: the tool would come up along the edge and mark the part.
  - Grbl has no G41, and its posts refuse the toolpath.
  `max_segment_length` may not cut the straight part into pieces that are too short.
- **Room for the tool with `control`** (#181, `control.rs`). The path is the edge itself, so nothing
  of it is lost where the tool does not fit, as an offset would. So the moves as they are posted
  (after tabs, `output_arcs` and `max_segment_length`) are followed as a control with one move of
  look-ahead does: each is moved aside by the tool radius, two moves are cut short where they meet
  in an inside corner, and the tool rolls round an outside corner. It is an error if
  - an inside arc is not wider than the tool radius + 0.01 mm;
  - nothing of a move is left between what its two neighbours take, for a tool that is as much
    wider, since the program rounds its numbers (also on the leads: an arc that is posted as short
    lines has less room inside it than the arc). Rounding also turns a very short move, by up to
    0.0036 mm over its length; what that can take of the move must be left too, so moves shorter
    than about 0.1 mm (6 mm tool) are refused unless they go round an outside corner;
  - the tool, on what is left or in a roll, is nearer to any other move of the pass than its radius,
    by more than half the machining tolerance (a neck).

  The places are sampled closely enough that the tool cannot pass a corner by more than a quarter of
  the tolerance between two of them (`leads::drop_spacing`). Each pass is checked against itself,
  not against the other picked chains, as with `computer`; the model check (`cam.model.cut_into`)
  has the tool at the side. This refuses more than `computer` does: a cut corner or a step smaller
  than the radius is no trouble for an offset, but it is for a control. The radius that the operator
  enters is not known, so every such toolpath has a warning that it must not be larger.
- **The stock after `control`** (#193, `control::surely_cut`). The in-process stock for later
  toolpaths loses only what the tool cuts for sure: the cuts moved aside by the tool radius of the
  project, without the ends that inside corners take, and at their higher end where they slope.
  Leads, plunges and rolls round corners count as uncut.
- **The way of the tool with `control`** (#197, `control::moved`). The checks against fixtures, of
  the holder, shank and flutes and of the machine's travel, and the simulation, have the tool where
  the control moves it: aside on the first move of the lead-in, beside each move after it, cut
  short at inside corners and rolled round outside ones. Heights stay those of the program, and
  the program keeps the path. After the lead-out the simulation takes the tool straight up and then
  across, as the program does. The checks take it back to the programmed point at the depth of the
  lead-out, which is more than the program does. Not known: the radius entered at the machine, and
  controls that go round an outside corner in straight lines, up to 0.42 radii farther out at a
  square one.
- **Tabs.** `count` places tabs evenly by arc length on each closed chain (and on each open
  chain, from its ends inward). `distance` places one tab every `distance` along each chain.
  `points` stores model-frame points; each snaps to the nearest point of the projected chains.
  Below tab top (`bottom + tabs.height`), the path rises to tab top over each tab, with ramps at
  `tabs.ramp_angle_deg` (D09 §2.4). Tab ends are exact. `tabs.width` is the length of the
  material bridge: the flat part of the tool-centre path at tab top is `width` + tool
  diameter long, centred on the tab point snapped to the pass.

All `contour_2d` fields are class **R**.

### 3.3 Validation

| Code | Sev | Rule |
|---|---|---|
| `param.contour_2d.depths.both` | E | `step_down` and `depth_count` both set locally |
| `param.contour_2d.depth.flute` | W | top − bottom > tool flute length |
| `param.contour_2d.compensation.on` | E | `compensation` ≠ `computer` with `side = "on"` |
| `param.contour_2d.compensation.post` | E | `control` or `wear` and the resolved post has no `cutter_comp_*` blocks |
| `param.contour_2d.compensation.lead` | E | `control` and the lead-in or the lead-out is `none`, or its straight part or arc radius is not more than the tool radius (the control moves the tool aside on it) |
| `param.contour_2d.compensation.wear_lead` | W | `wear` and the straight part of the lead-in is shorter than the tool radius (most controls need a linear move to start compensation) |
| `param.contour_2d.finishing_stepover.max` | E | `finishing_stepover` > tool diameter |
| `param.contour_2d.tabs.height` | E | `tabs.height` > top − bottom |
| `param.contour_2d.tabs.points.empty` | E | `tabs.mode = "points"` with no points |
| `cam.contour_2d.tabs.overlap` | W | tabs plus their ramps overlap on a chain; overlapping tabs merge |
| `cam.linking.lead.compensation` | E | `control` and no lead fits where the path starts or ends (the control moves the tool aside on the lead) |
| `cam.contour_2d.compensation.fit` | E | `control` and the tool does not fit beside the path at a neck, an inside arc or a short move (#181) |
| `cam.contour_2d.compensation.radius` | W | `control`: the radius entered at the machine must not be larger than the tool's in the project; the message also gives 0.42 times the radius, by which a control that goes round a square corner in straight lines goes farther out |
| `cam.contour_2d.offset_empty` | W | an inside offset vanishes (chain too small for the tool) |
| `param.contour_2d.side.closure` | E | `inside`/`outside` used with an open chain, or `left`/`right` with a closed chain |
| `cam.contour_2d.tabs.moved` | W | a `points` tab snapped more than one tool diameter from its stored point (the chain changed; §7, decision 13) |
| `param.contour_2d.start_point.open` | W | `start_point` set but every chain is open (ignored) |

### 3.4 Example

```toml
  [[setup.toolpath]]
  id   = "t5"
  name = "Profile outside"
  type = "contour_2d"
  tool = "user/router-bits#flat-6"

    [setup.toolpath.tool_params]
    spindle_rpm = 18000
    feed        = { cut = 2000, plunge = 600 }

    [setup.toolpath.geometry]
    drive_curves = [{ body = "b-91c0…" }]          # WireBody from a DXF outline

    [setup.toolpath.heights]
    top    = { ref = "stock_top" }
    bottom = { ref = "stock_bottom", offset = -0.2 }   # cut through into the spoilboard

    [setup.toolpath.passes]
    side                 = "outside"               # closed outline
    direction            = "climb"
    step_down            = 4.0
    finishing_pass_count = 1
    finishing_stepover   = 0.3
    stock_to_leave       = 0
    tabs                 = { mode = "count", count = 4, width = 8, height = 1.5, ramp_angle_deg = 45 }

    [setup.toolpath.linking]
    lead_in = { kind = "arc", radius = 3, length = 2 }
    ramp    = { kind = "profile", angle_deg = 5 }
```

## 4. `pocket_2d`

Clears closed regions in Z steps with an offset or raster pattern (D09 §2.2). Roughing type.

**Common fields used:** item keys; all of `tool_params`; `drive_curves` (closed chains; nested
chains become islands), `drive_faces` (planar floor faces: their loops give the region and their
Z the floor; with `open_edges` also lower faces beside them), `excluded_faces`, `open_edges`, `boundary`, `rest_from`; all heights; all common Passes fields;
all of `linking`. **Not used:** `check_faces` (§7, decision 5).

**Type defaults for common fields:** `heights.top = { ref = "stock_top" }`,
`heights.bottom = { ref = "selection" }`, `lead_in.kind = "none"`, `ramp.kind = "helix"`,
`stock_to_leave = 0` (§7, decision 2).

### 4.1 Fields (`passes`)

| Key | Type | Range | Default | Expr | Depends on |
|---|---|---|---|---|---|
| `pattern` | Enum `offset` \| `raster` | | `offset` † | — | — |
| `stepover` | Length | (0, D] | preset `stepover_rough`, else `stepover`; a ball end mill: `stepover` (§2.5) | yes | tool, material |
| `step_down` | Length | > 0 | preset `step_down` | yes | tool, material |
| `direction` | Enum `climb` \| `conventional` | | `climb` | — | — |
| `offset_order` | Enum `inside_out` \| `outside_in` | | `inside_out` (D09 §2.2) | — | `pattern` = `offset` |
| `pass_angle_deg` | Angle | any; stored as given, used mod 180 | `0` | yes | `pattern` = `raster` |
| `tools` | List of `{ tool, spindle_rpm, feed, step_down, stepover }` | one entry or more; not together with `tool` (D19 §4.2) | none | in each entry, for its tool | the tool of each entry, material |
| `pocket_order` | Enum `selection` \| `shortest` | | `selection` | — | — |
| `wall_allowance` | Length | 0 to the radius of the tool | `0` | yes | tool |
| `wall_pass` | Enum `first` \| `last` \| `none` | | as `pattern` and `offset_order` give it; `last` with a `wall_allowance` | — | — |

- **Levels:** `layout(top, bottom, step_down)` in even mode, plus the exact floor
  `bottom + stock_to_leave_axial` (D09 §2).
- **Offset:** rings at −(R + `stock_to_leave`) − k·`stepover` until the region is empty; the
  first ring is the finishing boundary (D09 §2.2). `pass_layout` does not apply. Where the
  region divides, one part is cleared before the next; `offset_order` is the order in each part.
- **Raster:** lines at `pass_angle_deg` laid out by `pass_layout` across the region, then a
  final contour pass on the boundary ring. Raster lines alternate direction (zig-zag), and where
  they are in several pieces, one side of a gap is cleared before the other (D09 §2.2);
  `direction` applies to the rings and the final contour pass. No one-way raster in v1 (§7,
  decision 9).
- **Wall:** with a `wall_allowance` the rings or lines clear a region that is smaller by it, and
  the pass along the wall follows the whole wall on each level, also with rest machining
  (D19 §4.3). It does not go along open edges.
- **Rest:** with `rest_from = "previous"`, the region at each level is intersected with the
  remaining stock grown by R (D09 §2.2).

All `pocket_2d` fields are class **R**. Because `pocket_2d` updates the in-process stock, a
change also makes later rest toolpaths in the Setup and `from_previous` child Setups stale.

### 4.2 Validation

| Code | Sev | Rule |
|---|---|---|
| `param.passes.stepover.max` | E | `stepover` > tool diameter |
| `param.passes.stepover.flat_width` | W | `stepover` > D − 2·corner radius |
| `param.passes.step_down.flute` | W | `step_down` > flute length |
| `param.pocket_2d.tool_shape` | W | tool is not flat or bull (floor will be scalloped) |
| `param.tools.empty` | E | the list of tools is empty |
| `param.tools.single` | E | `tool` and `tools` are both given |
| `param.tools.value` | E | a speed, feed, step down or stepover of the toolpath together with `tools` |
| `param.tools.order` | W | a tool of the list is larger than the one before it |
| `param.pocket_2d.wall_allowance.range` | E | `wall_allowance` below 0 or above the radius of the tool |
| `param.pocket_2d.wall_pass.offset` | E | `wall_pass` = `none` with `pattern` = `offset` and no `wall_allowance` |
| `cam.pocket_2d.left` | W | material stands more than twice the tolerance off all that the tools of a list reach |
| `cam.pocket_2d.left_unknown` | W | what the tools of a list reach could not be worked out |
| `cam.pocket_2d.wall_left` | W | `wall_pass` = `none` |
| `cam.pocket_2d.start_not_cleared` | W | there is stock above the top height where the tool cuts, more than a layer on the walls of a tenth of the tool |
| `cam.pocket_2d.region.open` | E | a drive chain is not closed |
| `cam.pocket_2d.region.unreachable` | W | a region (or part of one) is narrower than the tool and is left uncut |
| `cam.linking.ramp_fallback` | W | the helix ramp does not fit and a fallback was used |

### 4.3 Example

```toml
  [[setup.toolpath]]
  id   = "t3"
  name = "Pocket flat"
  type = "pocket_2d"
  tool = "user/router-bits#flat-6"

    [setup.toolpath.geometry]
    drive_faces = [{ face = "f-41" }]               # planar floor face: region + floor Z

    [setup.toolpath.heights]
    top    = { ref = "stock_top" }
    bottom = { ref = "selection" }

    [setup.toolpath.passes]
    pattern              = "offset"
    stepover             = 2.4
    step_down            = 3.0
    direction            = "climb"
    offset_order         = "inside_out"
    stock_to_leave       = 0.2
    stock_to_leave_axial = 0.1

    [setup.toolpath.linking]
    retract = "minimum"
    ramp    = { kind = "helix", angle_deg = 3, radius = 2.5 }
```

## 5. `parallel`

Parallel passes in XY that follow the surface in Z (D09 §4.3). Finishing type.

**Common fields used:** item keys; all of `tool_params`; `drive_faces`, `check_faces`,
`excluded_faces`, `boundary`; all heights; `machining_tolerance`, `max_segment_length`,
`output_arcs`, `pass_layout`, `stock_to_leave`; `retract`, `safety_distance`, `transitions`,
`lead_in`, `lead_out`. **Not used:** `drive_curves`, `rest_from`, `stock_to_leave_axial`,
`ramp`, `order`.

**Type defaults for common fields:** `heights.top = { ref = "model_top" }`,
`heights.bottom = { ref = "model_bottom" }`, `lead_in.kind = "none"` †. CL points below `bottom`
are raised to `bottom`; pass portions whose CL is above `top` are not cut and are linked over.

### 5.1 Fields (`passes`)

| Key | Type | Range | Default | Expr | Depends on |
|---|---|---|---|---|---|
| `stepover` | Length | (0, D] | preset `stepover` | yes | tool, material; not with `scallop_height` |
| `scallop_height` | Length | (0, r) where r = corner radius | absent | yes | tool shape |
| `pass_angle_deg` | Angle | any; used mod 180 | `0` † | yes | — |
| `direction` | Enum `zigzag` \| `climb` \| `conventional` | | `zigzag` † | — | — |
| `min_slope_deg` | Angle | [0, 90] | `0` | yes | `max_slope_deg` |
| `max_slope_deg` | Angle | [0, 90] | `90` | yes | `min_slope_deg` |

- **Scallop height.** If `scallop_height` is set, the stepover is computed once per toolpath
  from the worst-case convex curvature of the drive faces (OQ-05, D09 §4.3), using the tool's
  corner radius r in place of the ball radius (exact for ball tools, conservative for bull
  tools). The computed value is shown read-only in the inspector next to `stepover`.
- **Direction.** `zigzag` alternates passes. `climb` and `conventional` cut one way; climb puts
  the side of the next pass on the right of travel (spindle M3).
- **Slope** is the angle between the contact normal and +Z of W: 0° flat, 90° vertical. Only
  contacts with slope in [`min_slope_deg`, `max_slope_deg`] are cut; cut-off points are exact
  (D09 §4.3).
- **Stock to leave** is a uniform offset of the drive faces, computed as a drop with the cutter
  profile grown by `stock_to_leave` (D07 §1).

All `parallel` fields are class **R**. `parallel` lowers the in-process stock's top map (#47), so a
change recalculates the later toolpaths that read the stock.

### 5.2 Validation

| Code | Sev | Rule |
|---|---|---|
| `param.parallel.stepover_and_scallop` | E | `stepover` and `scallop_height` both set locally |
| `param.parallel.scallop.radius` | E | `scallop_height` set and the tool has no corner radius (flat, or V with r = 0) |
| `param.parallel.scallop.range` | E | `scallop_height` ≥ corner radius |
| `param.passes.stepover.max` | E | given or computed stepover > tool diameter |
| `param.parallel.slope.order` | E | `min_slope_deg` ≥ `max_slope_deg` |
| `param.parallel.slope.range` | E | a slope limit outside [0, 90] |
| `param.parallel.drive_faces.mesh_scallop` | W | `scallop_height` on mesh faces: curvature from triangles is zero inside facets, so the stepover is the flat-area value |
| `cam.parallel.scallop.concave` | W | a concave region has radius ≤ R and is reported as rest material [S 04 §4.3.4] |

### 5.3 Example

```toml
  [[setup.toolpath]]
  id   = "t6"
  name = "Parallel finish"
  type = "parallel"
  tool = "user/router-bits#ball-6"

    [setup.toolpath.tool_params]
    spindle_rpm = 18000
    feed        = { cut = 2500 }

    [setup.toolpath.geometry]
    drive_faces = [{ body = "b-7f3a…" }]
    boundary    = { curves = [{ body = "b-55e1…" }], side = "inside", tool_containment = "centre" }

    [setup.toolpath.heights]
    bottom = { ref = "model_bottom", offset = 0.5 }

    [setup.toolpath.passes]
    machining_tolerance = 0.005
    scallop_height      = 0.01
    pass_angle_deg      = 45
    direction           = "zigzag"
    pass_layout         = "even"
    max_slope_deg       = 80
    stock_to_leave      = 0

    [setup.toolpath.linking]
    retract     = "minimum"
    transitions = "smooth"
```

## 6. Implementation notes

- Each `*Passes` struct gets `#[derive(Params)]` attributes carrying the tables above: key,
  kind, range, default rule, `visible_if` (from the Depends on column), class (R/P/N) (D06 §3.3).
  The class is new metadata: the invalidation graph uses it to build the result hash (§1.8).
- Validation rules are plain functions over `ResolvedParams`, one per code, so each code has
  one test with a passing and a failing value.
- `visible_if` hides fields; a hidden field set in the file is kept and written back, but not
  used (e.g. `offset_order` while `pattern = "raster"`). It is not an error, so switching a
  pattern back and forth loses nothing.
- M3 keeps the field tables as data (`fluut-model::params`) instead of a derive macro;
  `visible_if` waits for the inspector (M5).
- A range in the tables without a code of its own reports `param.<scope>.<key>.range` (E),
  where the scope is the group for common fields and the type id for type fields, e.g.
  `param.contour_2d.tabs.distance.range`.
- Codes added while building M3: `param.geometry.rest_from.unsupported` (E, `rest_from =
  "previous"` until in-process stock exists), `cam.geometry.drive.empty` (E, the selection
  gives no curves, or a 3-D type has no drive faces), `cam.type.unavailable` (E, a type this
  build cannot calculate; none in M3 now that `parallel` is done).
- Codes added with `parallel` (M3): `cam.parallel.tool_shape` (E, the tool is not flat, ball
  or bull-nose), `cam.parallel.lead.dropped` (W, a lead would gouge and is left out),
  `cam.parallel.empty` (W, nothing in the region is cut).
- Code added with #161: `cam.geometry.face_open` (E, the edges of a drive face do not close in
  the model, so what may stand on it is not known; `pocket_2d`, `optimised_load_2d`, `face` and
  curves taken from a mesh face). The message names the face and the place.
- Codes added with #165: `cam.geometry.face_unusable` (E, a face of the model cannot be seen by the
  height queries because its edges do not bound it; every type, `face_open` instead when gaps in
  the edges are all that is wrong), `cam.geometry.face_unchecked` (W, such a face is in
  `excluded_faces`, so only its edges count for the heights and for the holder and shank).
- Code added with #189: `cam.geometry.body_incomplete` (E, a body lost a face, a shell, triangles or
  all of its shape when its file was read; every type). A lost face in `excluded_faces`, by the id
  that the message gives, has the warning `cam.geometry.face_unchecked` instead.
- `parallel` in M3: `param.parallel.drive_faces.mesh_scallop` treats a body whose faces are
  all planar triangles as a mesh; `cam.parallel.scallop.concave` is checked for every
  `parallel` toolpath, with or without a scallop height. The scallop stepover is the chord
  between contact points on level ground; across a slope θ the cusp grows (by about
  1/cos²θ on a plane), so it holds where the slope across the passes is small
  ([M3 parallel plan](../plan/2026-11-01-m3-parallel.md)).

Tests:

- Every example in this document parses, resolves and re-serialises byte-identically (D06 §8).
- Every validation code: one passing, one failing case.
- Changing each P field leaves the `ToolpathResult` hash unchanged; changing each R field
  changes it.
- Unit round trip: entering each Length field in inches and reading it back gives the same mm
  value to 1e-12.

## 7. Decisions

The spec did not settle these. The product owner accepted the answers below on 2026-11-01.
Decisions 1, 8, 10, 11, 12 and 14 changed the spec (and D01) the same day.

| # | Question | Decision |
|---|---|---|
| 1 | Does the result hash cover all toolpath parameters, or only those that change the result? | R fields only (§1.8). Spec 03 §3.4 and D01 §4 updated |
| 2 | Default `stock_to_leave` for roughing types (`pocket_2d`) | `0`; tool presets may override it later |
| 3 | Negative stock to leave, and its lower bound | Allowed: > −R for 2-D types, > −r (corner radius) for 3-D types; always a warning |
| 4 | Extra height references | `work_zero` added (spec 03 §3.10.2). `top` is not a user reference; only `feed` defaults to it |
| 5 | Do 2-D types gouge-check against `check_faces`? | Not in v1 |
| 6 | `rest_from`: all earlier toolpaths, or a chosen subset? | `off` \| `previous` in v1 |
| 7 | `contour_2d` finishing passes at every level or only the last? | Last level by default; `finish_every_level` turns on every level |
| 8 | No "centre cutting" flag on tools | `centre_cutting` added to the tool format (spec 02 §2.4), default `true` |
| 9 | One-way raster for `pocket_2d` | Zig-zag only in v1 |
| 10 | Key and ids for 2-D drive curves | `drive_curves`; `{ edge = id }` with ids from the same scheme as faces (spec 02 §2.1, 03 §3.5) |
| 11 | Where the Setup's material is stored | `material` key on the Setup (spec 02 §2.1), matched to `tool.preset.material`, inherited by child Setups |
| 12 | `boundary.side = "on"` | Dropped; use `tool_containment = "centre"` (spec 03 §3.3 updated) |
| 13 | Tab positions across re-import | Model-frame points snapped to the nearest chain point; warning when a point moves more than one tool diameter |
| 14 | `contour_2d` side naming | `inside`/`outside` for closed chains, `left`/`right` for open (spec 04 §4.13.7 updated) |
| 15 | Constants the spec does not fix (marked †) | As in the tables; tuned during M3 against real cuts |
| 16 | Spindle direction | M3 (clockwise) assumed; a spindle direction joins the machine format in M7 |

## 8. Challenges

- None new.
