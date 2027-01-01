# D20: Picking heights and closed loops

Status: design for #242 (pick a height on the model) and #239 (one picker for closed loops). Steps 1 and 2 of section 10 (tied heights, and the height picker for toolpaths) are built, and step 5 for the chamfer (its side `auto`); sections 12.3 to 12.5 say what they do differently from the first text. The rest is not built. Section 11 has the questions for the maintainer.

Spec: 02 §2.1; 03 §3.5, §3.9, §3.10; 04 §4.13; 08 §8.3–8.5; 09 §9.4. These sections, D12b and D15 change with the step that builds the part (section 10).

Words used here. **Height**: a Z in the work frame of the Setup. **Tied height**: a height that is taken from a face, an edge or a corner and follows it. **Corner**: a point where edges meet (a vertex). **Loop**: a closed line, seen from above. **Row**: one entry in the list of loops of a toolpath. **Slice**: the cut of the model with a level plane. Lengths are in mm. Names of Rust types and keys that do not exist yet are design intent and are marked *new*.

What is said about the code was read in the code. Nothing was measured and no test was run for this document. Assumptions are marked **(assumption)** and listed in section 12.2.

## 1. Purpose

Two things are hard today.

- **A height is a number.** The user measures the model, subtracts, and types. When the model changes, the number stays.
- **A closed shape is a list of edges.** The pickup pocket of the guitar test project (`crates/fluut-cli/tests/projects/guitar-body/guitar-body.fluut`, toolpath `t1`) has 26 picked edges. A curved channel crosses its flat floor, so no single face has the outline that the user wants. A slice 15 mm below the top has it as one loop.

After this design the user clicks a face, an edge or a corner wherever a height is asked. Every place that needs a closed shape has one picker, which takes loops from a face, from a slice or from a chain of edges.

**Decided in the issues and not opened again:** a height stays tied until the user unties it. X and Y are those of the Setup. Slice loops are picked one by one. **All loops at a level** gives single loops that can be taken off again. There is one picker and no separate slice object. Open edges came first (#238, done).

**Not part of it:** heights in rotary Setups (4.5), drawing on a slice, 3D toolpaths that take their surfaces from a slice, and a saved section view.

## 2. What exists today, and what is used again

| Need | Exists | Used for |
|---|---|---|
| A height with a reference and an offset | `HeightSpec { reference, offset }` in `fluut-model/src/params/value.rs`, `HEIGHT_REFS` in `params/tables.rs`, `HeightsGroup::resolve` with `HeightEnv` in `resolve.rs` | The reference may also be a pick (4.1) |
| A direction that is an axis or a pick | `AxisPick { Axis, Face, Edge }` in `project.rs`, written `"+Z"` or `{ face = "f-3" }` | The pattern in the file for a tied height |
| The model in the work frame | `SetupFrame::geometry` in `fluut-core/src/frame.rs`: turned, scaled and indexed | Height of a pick in every Setup |
| A list of small tables in one field | `FieldKind::Tables` and `PValue::Tables`, used for the tools of a pocket. Unknown keys in it are errors | The list of loops (5.1) |
| Proof that a pick is the same thing | `PickKey`, `PickPrint` and `[[pick]]` (`picks.rs`), `fluut-core/src/prints.rs`, `unproven.rs`, **Confirm picks** | Tied heights and all parts of loops |
| Matching after a changed model | `match_bodies` and `match_list` in `fluut-core/src/reimport.rs` | One more pass (4.4) |
| Exact slices | `Sectioner::section(z)` in `fluut-cam/src/section.rs`. `Section::pieces` names the face that each piece lies on | Slice loops and their names (5.3) |
| Each loop cut to its own depth | `strategy/depths.rs` (`heights_at`, `bottom_at`, `level_within`) | A row has its own depth |
| Floors with open edges and lower faces | `floors.rs` (`picked_floors`), `strategy/open_edges.rs` | Rows from a face keep all of #238 |
| A plane through the view | `SectionState`, `SectionPlane` and `outline` in `fluut-app/src/vm/section.rs` | The plane and the quick outline of a slice |
| Snap to a corner | `nearest_point` in `vm/measure.rs`, 8 points round the pointer | The corner under the pointer |
| Pick mode, banner, Esc, offer of the rest of a loop | `PickMode` in `vm/pick.rs`, `ui/viewport.rs` | The base of both pickers |

## 3. What the user sees and does

### 3.1 The height row

Today a height row is a list of references and an offset. It gets one more control, **Pick**, at the right end of the line, in the same place as on the rows of a Setup.

```
 Heights
   Top       [ Stock top          v] + [   0.000 ]  ( Pick )     Z 0.000
   Bottom    [ Face at Z -15.000  v] + [   0.000 ]  ( Pick )     Z -15.000
```

- While a height is tied, the list shows the pick as its chosen entry. The other entries are the references of today. To choose one of them also unties the height.
- The offset works as on every other reference. `-0.5` below a face gives Z -15.500. A pick sets the offset to 0.
- The Z at the end is the result, in the unit of the project. It is there for every reference, not only for a pick.
- **⋯** of the row has **Pick height**, **Use the number only**, **Show on the model** and **Reset**.

**Use the number only** writes `{ ref = "model_top", offset = … }` with the same Z. Model top is also what the message of #240 proposes: a later change of the work zero or of the stock does not move the cut in the part.

### 3.2 Picking a height

```
 +-- banner ---------------------------------------------------------------+
 | Bottom of "Pickups": click a level face, a level edge or a corner.       |
 | Face at Z -15.000                                     Done    Cancel     |
 +-------------------------------------------------------------------------+
              .---------------------------.
             /   part                    /|     amber line: the height
            /      _______              / |     round the stock and round
           /      /_floor_/  <- blue   /  |     the cut of the model
          '---------------------------'   |
   - - - -|- - - - - - - - - - - - - -|- -'- - -  Z -15.000
          '---------------------------'
```

- Only what has one height lights up: a level face, a level edge (straight, round or free), any corner. A corner wins within 8 points of the pointer, as in **Measure**.
- While the pointer is on it, the height is shown as a number beside the pointer and as a line round the stock box.
- A click takes it and ends the pick. One click is one undo step.
- A click on a sloping face or edge is refused in the banner: "This face runs from Z -18.200 to Z -4.000, so it has no single height. Click one of its corners."
- **Esc** or **Cancel** ends the pick without a change. A new pick ends the running one, and Measure.
- The banner also takes a typed number. Then it is **Use the number only** without a pick.

### 3.3 The same control in every place

| Place | Row | Tied | From step |
|---|---|---|---|
| Toolpath: clearance, retract, feed, top, bottom | Inspector, Heights | yes | 2 |
| Message `cam.geometry.chain_heights` (#240) | Button **Pick height** on the message | as the row it belongs to | 2 |
| Work zero: Z | Setup inspector, new row **Z from** | yes | 4 |
| Block stock: top and bottom | Setup inspector, two optional rows | yes | 4 |
| Clamp: lowest and highest Z | Setup inspector, Fixtures | yes | 4 |
| Section view: plane Z | Section view panel | no: the section is a view and is not saved (#61) | 4 |
| Loop picker: height of the slice, and of a row | Loop picker, loop row | yes | 8, 9 |

All of them call one command, **Pick height**, and use the same banner and keys.

### 3.4 The list of loops

The rows **Drive faces** and **Drive curves** of the 2D toolpaths become one list.

```
 Loops                                                    ( Pick )  ⋯
   Floor at Z -20.000, 2 lower faces                             ⋯  x
       milled over: Face 26, Face 27
   Slice at Z -15.000, loop 1                                    ⋯  x
       height  [ Model top v ] + [ -15.000 ]  ( Pick )
   26 edges, closed                       Z -15.000              ⋯  x
   9 edges, open: gap of 4.2 at X 31.0 Y 12.5        !           ⋯  x
   All loops at Z 0.000: 98 of 100                               ⋯  x
```

- Hover over a row lights its loop in the viewport. A click on the row selects it and shows its fields under it.
- `x` removes the row. **⋯** has **Edit** (opens the picker with this row active), **Rename**, **Show on the model**, **Set depth**, **Use the number only** and **Remove**.
- Each row shows its depth. It is the height of its face, slice or edges. A row whose edges have different heights shows `depth?` until the user gives one (3.7).
- The list shows 12 rows and then "and 88 more", as the selection field does today.
- On a Sheet the rows are the artwork as today: "Logo", "Logo, curve 17". They look the same and have the same menu. Only **Pick** differs: it takes artwork (D19 §5.1).

### 3.5 The loop picker

```
 +-- banner ---------------------------------------------------------------+
 | Loops of "Pickups"   2 picked                                            |
 | [ Faces and edges ] [ Slice at  Model top v + -15.000  Pick ]            |
 | All loops at a level…   Take the way on: Left | Right     Done           |
 +-------------------------------------------------------------------------+
```

It starts with **Faces and edges**. No mode has to be chosen between a face and an edge: what is clicked decides.

**A level face.** Hover shows the whole loop round the face and the loops of its holes. A click makes one row. A click on one loop of a picked face takes that loop off, and a second click puts it back. In a pocket the outer loop of a floor cannot be taken off alone: the row would have no outside.

**An edge.** A click starts a chain. The chain goes on by itself as far as there is one way:

1. If the last edge is level, the next one is the only other edge at that corner which is level at the same height.
2. If there is none, it is the only edge that goes on without a bend (within 1 degree).
3. Otherwise the chain stops. The end is marked, the possible ways light up, and a click or the buttons of the banner choose one.

The banner and the row say whether the chain is closed, and if not where the gap is and how wide. A click on an edge of the chain takes that edge off. Edges at different heights make a chain as they do today, seen from above.

**A slice.** The button switches to the slice. The height is typed or picked, and is a height row as in 3.1. The part above the slice is cut away with the section view that exists, and all outlines of the slice are drawn. The user can turn the cut off. The section that was there before comes back at the end. Hover lights one loop, a click takes it, a second click takes it off. Loops from more than one height can be in one list: the height in the banner is that of the next click.

If a picked slice loop has loops inside it that are not picked, and there is material in them, the banner says so: "1 island inside this loop is not picked. It will be milled away." with the button **Take it too** (question 6).

**All loops at a level.** The user gives a height, by pick or number, and **Level faces** or **Slice**. All loops found light up. A click takes one off. The result is one row (5.5).

**Lower faces** (#238). Hover and click on the faces beside a picked floor work as today. The face goes into the row of its floor.

### 3.6 Commands, keys and where they are

Every command is a `Command` in `vm/ribbon.rs`, so label, state, undo and shortcut are the same everywhere (#27, D13b).

| Command (*new*) | Ribbon, Toolpaths stage | Menu of the toolpath (Browser, viewport, inspector ⋯) | Palette | Key |
|---|---|---|---|---|
| **Pick height ▸** Bottom, Top, Feed, Retract, Clearance | Selected | yes | each height | `H`: the height row used last, or Bottom |
| **Pick loops** | Selected | yes | yes | `P` |
| **All loops at a level…** | Selected, in the list of Pick loops | yes | yes | none |
| **Use the number only ▸** the tied heights | in the list of Pick height | yes | yes | none |
| **Pick lower faces** (exists) | unchanged | unchanged | unchanged | none |
| **Pick work zero height**, **Pick stock top** | Setup stage, lists of Work zero and Stock | menu of the Setup | yes | none |

- `H` and `P` have no default use in `Command::default_chords` today. The user can change them.
- On a Setup **Pick height** is greyed out with the reason, as `why_not` does for all commands.
- During a pick, the right-click menu of the viewport has what the banner has: **Done**, **Cancel**, the ways on, **Slice here** on a level face.
- **Enter** is Done. **Esc** ends the pick. What was picked stays, because each click was an edit of its own, as today.
- A face or an edge that is selected when a 2D toolpath is added goes into its first row. `seed` in `vm/pick.rs` does this today for the old fields.
- No row, banner or ribbon group has a path text box.

### 3.7 Depth of a row

Bottom stays one height row with the default `Selection`. `Selection` means "each loop at its own depth", as `depths.rs` cuts today. The inspector says it in words when the depths differ: "Selection: Z -15.000 to Z -20.000, each loop its own". Any other reference gives all rows one depth.

A chain of edges at different heights has no depth of its own. The row asks: `depth [ Pick ]`, and proposes the lowest and the highest edge. This takes the place of the refusal of #240 in most cases. The message stays for toolpaths without rows, and when the user leaves the depth empty.

## 4. Heights: how it works

### 4.1 In the file

```toml
[setup.toolpath.heights]
top    = { ref = "model_top" }
bottom = { ref = { face = "f-12019.67" }, offset = -0.5 }
feed   = { ref = { edge = "e-12019.194" } }
retract = { ref = { vertex = "v-12019.41" }, offset = 2.0 }
```

`ref` is a word or a pick, as `tool_axis` of a Setup is an axis or a pick. A pick may have `name`, as in `Sel` today. In Rust, `HeightSpec::reference` is `HeightRef::{Named(String), Pick(Sel)}`, and `Sel` has `Vertex`. Selections of faces, edges and bodies refuse a vertex.

The proof is a `[[pick]]` with `of = "t1"`, `field = "heights.bottom"`. Its `at` also keeps the old place, so a message can say the old height. `Params::selections` and `move_selections` walk the heights too. Lists of tables come with the loops (step 6).

`fluut-model` has no geometry. `fluut-core` (`heights.rs`, `Session::tied_heights`) finds the height of each pick with the transform of the Setup, and puts it in `HeightEnv::picked`, a sorted map from pick to Z. `HeightsGroup::resolve` reads it. A pick that is not in the map, or whose Z is not finite, is the error `model.pick.missing` there, never 0.

The hash of a toolpath has the text of the field (`class_text`) and the geometry of the Setup, so a changed height makes the toolpath out of date without a new rule.

| Approach | For | Against |
|---|---|---|
| **A pick in `ref`** (chosen) | One key, one offset. Same pattern as `AxisPick`. Old files read the same. | `ref` has two forms |
| `ref = "pick"` and a second key `pick` | `ref` stays a word | Two keys that can disagree |
| Named heights in a table of the project | One pick for many toolpaths | A new object to manage, which nobody asked for |

### 4.2 Names of corners

`v-<stem>.<n>`, like `f-` and `e-`. For an exact body `n` is the place in `BrepBody::vertices`. For a mesh `n` is a hash of the coordinates, as regions have a hash of their triangles (`Regions::id`).

A corner is matched after a model change in this order: by name, the one corner where the named faces meet, if they are three or more and every face has an exact name; else the one corner at the same place. The fingerprint has the kind `vertex`, the coordinates, and for models with named faces the names of the faces that meet there.

| Approach | For | Against |
|---|---|---|
| **Own id, matched by its faces** (chosen) | Follows the model. Any corner has one. | A new kind of pick |
| "Start" or "end" of an edge | No new id | The direction of an edge is not stable. A corner has three names. |
| Only coordinates | Simple | Does not follow: it is a typed number with more steps |

### 4.3 What is level

One rule for every kind of pick (`fluut-cam/src/level.rs`): the lowest and the highest point of it, in the work frame, lie within 0.01 mm. Its height is the highest point.

| Pick | Its lowest and highest point |
|---|---|
| Flat face, exact | of its edges, and the slope of the plane over its size |
| Other face, exact | of its edges and of points all over the inside, so that a dome is not level because its edge is |
| Region of a mesh | of its triangles |
| Edge | of the whole curve, not of its ends alone |
| Corner | its Z: always level |

A face that cannot be read for certain (a damaged one, for example) has no height and is refused.

The highest point is the safe side for a bottom: the tool cuts less, never more. The test is made again at each calculation. A face that is no longer level is an error and not a mean value. 0.01 mm is a choice: the notes in `depths.rs` say that edges of real files stand some micrometres off.

### 4.4 When the model changes

| Change | What happens |
|---|---|
| The face is the same | Nothing |
| The file has other numbers | The pick moves to the new number (`match_list` today) |
| The face moved up or down | **New pass**, see below. The height follows and the update report says "Bottom of Pickups: Z -15.000 is now Z -16.000" |
| The face is gone, or two faces can be meant | `model.pick.missing` or `model.pick.unproven`. The toolpath does not calculate. The row has **Pick again** |
| The face is there but slopes | `param.heights.pick.not_level`, error |
| The file changed while the project was closed | Unproven until **Confirm picks**, as all picks today. The message says the old and the new height before the user confirms |

A tied height is stricter than other picks, because a near miss is a wrong depth. A name counts only when exactly one thing has it and the design tool found it by its history: not a piece of a split face, not a merged one, and not one found by its shape. The same place counts only for the same kind of thing. An edge that another export wrote the other way round is the same edge.

**Why a new pass.** In a model without face names, `match_list` finds a face by its id with an equal shape, or by an equal surface. A flat floor that is 1 mm deeper has another plane, so nothing finds it, and its fingerprint does not fit either. The height would stop the toolpath, and not follow as #242 wants.

**The pass** (`MatchedBy::Neighbours` *new*). It runs last and only on faces that are left over. A level face takes a level face of the new model when all of this is true: both look the same way; the walls round both are matched with each other, every one; no other old or new face fits. Then an edge that is left over follows if it is the only edge between the same two matched faces, and a corner if it is the only one where the same faces meet. Anything less is not matched (question 1).

### 4.5 Turned Setups, rotary Setups, Sheets

- **Turned and indexed Setups.** Nothing special: the height is read in the work frame, where the tool axis is Z. A face that is level in one Setup can be upright in the next. A Setup based on another inherits its fields. If an inherited pick is not level there, that Setup has an error at that field.
- **Scale and mirror** are in `SetupFrame::geometry` already.
- **Rotary Setups.** Heights are radii there (`height_env`), and a tied height is the error `param.heights.pick.rotary`. A face, edge or corner has no one radius in general, and a flat on a shaft has a smallest one. That needs its own rules. **Pick** is greyed out: "Heights are radii in a rotary Setup." `x_range` of these Setups is not a height and stays as it is.
- **Sheets.** There is no model. A tied height is the error `param.heights.reference.sheet`. **Pick** is not shown. The references are those that `param.heights.reference.sheet` allows today.

### 4.6 Heights of a Setup

```toml
zero  = { method = "stock_top_corner", corner = "front_left", z = { ref = { face = "f-12" } } }
stock = { kind = "block", margin = [20.0, 20.0, 5.0], top = { ref = { face = "f-9" }, offset = 1.0 } }
```

| Field | Key (*new*) | Without it |
|---|---|---|
| Work zero | `z` on `stock_top_corner`, `stock_bottom_corner`, `stock_top_centre`. X and Y come from the method, Z from the pick | as today |
| Block stock | `top`, `bottom`. They win over the third number of `margin` or `size` | as today |
| Clamp | a height in place of the Z in `min` and `max` | a number |

Heights here may be tied to a pick, to `model_top` or to `model_bottom`. Stock references and `selection` are refused, because the stock and the zero would depend on themselves. They are found in the aligned frame, before the work zero is set (`SetupFrame::new` has that stage). A clamp comes last and is read in the work frame. The margin of the clearance plane, and the sizes of chuck, tailstock and vise, are lengths and not heights. They get no picker.

The row shows the resulting stock height, so that a wrong face is seen.

## 5. Loops: how it works

### 5.1 In the file

One list, `loops` *new*, in the group `geometry`. Each row has exactly one source.

```toml
[setup.toolpath.geometry]
loops = [
  { faces = [{ face = "f-12019.67" }, { face = "f-12019.26" }] },
  { faces = [{ face = "f-12019.93" }], without = [{ edge = "e-12019.301" }] },
  { slice = { ref = "model_top", offset = -15.0 }, walls = [{ face = "f-12019.50" }, { face = "f-12019.51" }] },
  { chain = [{ edge = "e-12019.194" }, { edge = "e-12019.202" }], z = { ref = "model_top", offset = -15.0 } },
  { level = { ref = { face = "f-12019.2" } }, from = "faces", faces = [{ face = "f-12019.2" }], count = 101, without = [{ edge = "e-12019.9" }] },
  { artwork = [{ artwork = "a1", curve = "e-g1.1.17" }] },
]
```

| Source | Keys | Meaning |
|---|---|---|
| Face | `faces`, `without` | One floor, and the lower faces beside it that are milled over (#238). `without`: one edge of each loop that is taken off |
| Chain | `chain`, `closed` | Edges, and upright walls. A wall stands for its foot in `contour_2d` and for its top in `chamfer_2d`, as `wall_edges` does today. `closed`: section 7 |
| Slice | `slice`, `walls`, `just` (`above`, `below`), `near` | One loop of a slice (5.3) |
| All loops | `level`, `from` (`faces`, `slice`), `faces` or `walls`, `count`, `without`, `outline` | Section 5.5 |
| Artwork | `artwork` | A curve or a whole artwork on a Sheet |
| All rows | `label`, `z` | The name that the user gave, and a depth in place of the own depth |

`loops` is a `FieldKind::Tables` with fields of the kinds that exist (`Selection`, `Height`, `Enum`, `Count`, `Point`, `Text`). So reading, writing, undo and the hash are there. The proof of each part is a `[[pick]]` with `field = "geometry.loops"`. Two rows with the same face share it.

The order of the rows is the order of the list. Where no order is asked, the strategies choose it as today.

| Approach | For | Against |
|---|---|---|
| **One list of rows in place of the two fields** (chosen) | One picker, one list, one order. A row knows its source. | Every 2D strategy and all its test projects change |
| Keep the fields and add `drive_slices` | Small first step | Three lists for one thing. A chain and a name per loop have no place. |
| A loop object in the project, used by toolpaths | One loop for a pocket and its chamfer | #239 decided: no separate object |

### 5.2 Which toolpath takes what

| Type | Today | New field | Sources | Needs closed |
|---|---|---|---|---|
| `pocket_2d`, `optimised_load_2d` | `drive_faces`, `drive_curves` | `loops` | all | yes |
| `contour_2d` | `drive_faces` (walls), `drive_curves` | `loops` | all | no |
| `chamfer_2d` | `drive_faces` (walls), `drive_curves` | `loops` | all, see 6 | no |
| `trace` | `drive_curves` | `loops` | all | no |
| `engrave` | `drive_curves`, `border.curves` | `loops`, `border.loops` | all | yes |
| Every type with `boundary` | `boundary.curves` | `boundary.loops` | all | yes |
| `drill`, `bore` | both | both stay | they take holes, not loops | – |
| `face` | `drive_faces` | stays | it takes an area, and `boundary.loops` | – |
| 3D and rotary types | `drive_faces` | stays | surfaces | – |

`check_faces`, `excluded_faces` and `open_edges` stay. `drive_faces` therefore goes away only where it means a loop.

**No compatibility.** An old file with `drive_curves` in a pocket does not open: `Params::from_toml` already answers "is not used by this toolpath type", because `drill` still has the key. But an old `boundary.curves` would only be a *warning* today: unknown keys in `geometry` are ignored with a note. The toolpath would then run without its boundary. So step 6 makes unknown keys in `geometry` errors, as they are in `passes`, and a boundary without loops an error (`param.geometry.boundary.empty` *new*).

**To change by hand with step 6:** the projects `block`, `boss`, `dome`, `flipside`, `guitar-body`, `plate`, `plate2d`, `ridge`, `sheet` (two files) and `vcarve` in `crates/fluut-cli/tests/projects`, where they hold a field of the table; the inlay (`fluut-core/src/inlay.rs` sets `geometry.drive_curves`); `fuzz/seeds/script/example.rhai`; the tests of `fluut-cam`, `fluut-core`, `fluut-model`, `fluut-script` and `fluut-app` that name the fields; the wiki pages of the types, `Scripting.md`, `Diagnostics.md` and `reference/advice.toml`. The maintainer's own projects: pick the loops again, or replace the lines in the file. Codes that hold `drive_faces` or `drive.empty` in their name get `loops`. The file format gets minor 6, written only when a new key is used.

### 5.3 The name of a slice loop

**A slice loop is the loop that runs along certain walls.** `Section::pieces` gives the face of each piece. The row stores the set of these faces in `walls`. Each has its fingerprint.

At a calculation the slice is made at the height of the row, and the loops are compared by their set of walls:

| Found | Result |
|---|---|
| One loop with exactly these walls | It is the loop |
| Two loops with exactly these walls (a ring of one round face gives two) | `near`, a point on the loop in the model frame, decides if one of them goes through it within 0.01 mm. Otherwise an error. `near` is only written in this case |
| A loop with some of these walls, others, or fewer | `cam.geometry.slice_loop.changed` *new*, error: "Slice at Z -12.000, loop 1 runs along 3 other walls than when it was picked. Look at it and confirm it, or pick it again." |
| Two loops share these walls: the loop was split | `cam.geometry.slice_loop.split` *new*, error with the places |
| Two rows are now one loop | `cam.geometry.slice_loop.merged` *new*, error |
| No loop along any of them | `cam.geometry.slice_loop.gone` *new*, error |

When the user changes the height in the window, the new loop is shown at once, and a changed set of walls asks for **Confirm picks** on the row. Nobody sees a change that comes from a new model file, so that one always stops the toolpath.

| Approach | For | Against |
|---|---|---|
| **The set of walls** (chosen) | Follows a model that moves or grows, and another height. A wrong loop cannot pass unseen. | Long rows. An added fillet asks for a confirmation. |
| "Loop 2", by size or place | Short | The number goes to another loop without a word |
| A point inside the loop | Short, survives new fillets | A loop that merges with its neighbour still has the point inside. The pocket grows without a word. |

Numbers such as "loop 2" are only for the eye. They count the rows from one slice.

**Meshes.** The walls are regions, whose ids are hashes of their triangles. Another height works. A new mesh file gives changed regions new ids, and the loop is then unproven.

### 5.4 A slice exactly at a flat face

A plane on a flat face touches it everywhere, and there is no one answer (CH-03 in `challenges.md`). Strategies take such slices a little higher today (`DELTA` = 0.0001 mm in `rough3d.rs`).

**Rule: a slice is taken just above its height** by that `DELTA`. The bottom of a tool at Z -15 cuts what is above Z -15, so this is the outline that the cut needs. On the floor of a pocket it gives the walls of the pocket. The depth of the row stays the exact height.

At the top of a part there is nothing above. The picker then says "Nothing is above Z 0.000" and offers **Just below**, stored as `just = "below"`. The row says "just below". The side is never chosen without the user. Without a flat face at the height both sides are the same, and the button is not shown.

### 5.5 All loops at a level

- **From level faces:** all faces that look up and are at the height within 0.01 mm. Each gives its outer loop and its holes. Loops of two faces that share an edge are joined there, so that a split face is one area.
- **From the slice:** all loops of the slice.
- The row stores the faces or walls that it found, and how many loops (`count`). `without` has one edge or one wall of each loop that was taken off.
- The outline of the part is in the list (question 3). `outline = false` leaves it out. It is the loop round a level face of which nothing is outside at that height: the outermost loops of the slice just below.
- In `chamfer_2d` a loop where the part goes up beside the edge cannot be chamfered: the inside corner of a step. These are left out, and the row counts them: "98 of 100, 2 at the foot of a wall".

**When the model changes:** the loops are found again. If the faces or walls and the count are as stored, nothing is said. Otherwise `cam.geometry.level_loops.changed` *new* stops the toolpath: "All loops at Z 0.000 found 104 loops, and 100 when it was picked." New and lost loops light up, and **Confirm picks** takes the new list (question 2).

### 5.6 Walls and open edges

The source decides, as #239 wants. A row from a **face** is a floor: its edges can be open (#238). Loops from a **chain**, a **slice** or artwork have walls all round. **All loops at a level** from faces gives floors in a pocket. The guitar pocket of `t1` therefore becomes one slice loop with closed walls, and stays above the channel.

In a pocket, a hole that is taken off a floor is milled over at the depth of the floor. If the part is higher there, the section in `open_edges.rs` still keeps the tool off it, and the picker says "The part goes up here, so the tool stays off it". Taking a loop off can never make the tool cut into a boss of a picked floor.

A slice or chain has no such guard today: a pocket of picked curves cuts what the curves say. So an island that is not picked is a warning in the picker and at the calculation (`cam.geometry.loop_inside` *new*, with the places).

### 5.7 Speed

The notes in `section.rs` say that a slice takes seconds on a model of thousands of free-form faces. So while the user drags or types a height, `outline` of `vm/section.rs` draws the cut of the display mesh. It has no loops with names and cannot be clicked. The exact slice runs in a job (`jobs.rs`) that can be cancelled. Its loops appear and can then be clicked. `Sectioner` is made once for a Setup and kept while the picker is open. The goal is 0.1 s for the outline and 1 s for the loops on the guitar body. Neither was measured.

## 6. The side of a chamfer: `auto`

`side` of `chamfer_2d` gets the value `auto`, and it becomes the default for closed loops. Open chains keep `right`.

**Rule: the tool goes where the part is not.** Per loop, the part is asked just below the height of the edge, by 0.01 mm **(assumption: enough on real files)**, whether it has material on the left and on the right of the loop.

| Material just below the edge | Side |
|---|---|
| Only inside the loop (a raised shape, the outline of the part) | `outside` |
| Only outside the loop (an opening, a pocket, a hole) | `inside` |
| On both sides (the foot of a wall, or a line in the middle of a face) | no chamfer there: error `cam.chamfer_2d.side.unclear` *new* with the place. In **All loops** the loop is left out and counted |
| On neither side, or it changes along the loop | the same error |

- **A loop from a face** needs no slice: material is under the face. The outer loop is `outside`, a hole is `inside`. Then one check is left: the part must not go up at the other side. This is the same check as for **All loops**.
- **A loop from a slice** has the region of the slice itself.
- **A chain of edges** takes one slice just below its height, and looks at points along both sides at the distance of the chamfer width.
- **A chain at different heights** is asked piece by piece at the height of each piece.
- **Artwork on a Sheet** has no part. There `auto` counts how the curves lie in each other, as `contour_2d` does: the outermost is cut outside, the next inside.

The gouge check stays and has the last word: `tip_gouges` compares the tip with the model for every path. Its message `cam.chamfer_2d.tip_gouge` has no place today. It gets the place and the name of the row, so that the user can take that one loop off in a long list.

`contour_2d` has `auto` already, but it counts only the picked curves (`side_of` in `contour_2d.rs`). One picked hole of a solid is the outermost picked curve, so `auto` cuts it outside, in the material round the hole. The same shared function can answer there (question 5).

| Approach | For | Against |
|---|---|---|
| **Ask the part** (chosen) | Right for one loop and for a hundred. Does not depend on what else is picked. | Needs a slice for chains |
| Count how the picked loops lie in each other | Exists | Wrong for a hole that is picked alone |
| Ask which face is upright beside the edge | No slice | Fails at fillets, at sloping walls and in meshes |

## 7. When a pick is wrong or old

A wrong height can damage a machine. The rule for all cases: **the toolpath stops, says what was picked and where it was, and keeps its row.** It never takes the next best thing. A Setup field with a lost pick stops all toolpaths of the Setup.

| Case | Code | The message names | What the user can do |
|---|---|---|---|
| Face, edge or corner is gone | `model.pick.missing` | row, old name, old height | Pick again, Use the number only (with the old height) |
| It cannot be proven to be the same | `model.pick.unproven` | row, old and new height | Confirm picks, Pick again |
| It moved and was found | `model.pick.moved` (note) | old and new height | nothing, or undo the update |
| It is no longer level | `param.heights.pick.not_level` | its lowest and highest Z | Pick a corner |
| The pick is in a body that is not in this Setup | `param.heights.pick.body` | body, Setup | Add the body, Pick again |
| The Setup is rotary | `param.heights.pick.rotary` | that heights are radii there | Another reference |
| The height is in the wrong order (top below bottom) | `param.heights.order` | both rows and their Z | Change one |
| Slice loop changed, split, merged, gone | `cam.geometry.slice_loop.*` *new* | height, row, place | Confirm picks where a loop is there, Pick again |
| The slice is not closed | `cam.geometry.slice_open` *new*, from the text that `Sectioner` gives | body, height | Another height, edges |
| Nothing at the height of the slice | `cam.geometry.slice_empty` *new* | height, Z range of the part | Just below, another height |
| Chain is open where a closed one is needed | `cam.pocket_2d.region.open`, `cam.engrave.border.open`, `param.geometry.boundary.open` | size and place of the gap | Take the way on |
| Chain at different heights without a depth | `cam.geometry.chain_heights` | lowest and highest edge | Set depth |
| More or fewer loops at the level | `cam.geometry.level_loops.changed` *new* | both numbers | Confirm picks |
| Loops cross or lie on each other | `cam.geometry.chains_cross`, `chains_double` | rows and place | Remove one |
| Side of a chamfer is not clear | `cam.chamfer_2d.side.unclear` *new* | row, place | Choose a side |

A chain of edges also keeps one thing that is not checked today. If all its edges are found again but no longer meet, the chain is open. That is an error for a pocket, and for `contour_2d` and `trace` it is now an error too when the row was closed when it was picked. The row stores this as `closed = true`.

**Two loops exactly over each other** at different heights count once today, at the lower height (known from #240). With rows, both heights are known. Two rows that are the same loop from above at two heights become an error in a pocket, with both heights, and stay allowed in the other types.

## 8. Scripts and templates

Scripts use the same maps as the file (D12b §5.2).

```rhai
tp.heights.bottom = #{ ref: #{ face: "f-12019.67" }, offset: -0.5 };
tp.geometry.loops = [ #{ faces: [ #{ face: "f-12019.93" } ] } ];
tp.geometry.loops = setup.loops_at(-15.0, "slice");   // rows, one per loop
let z = setup.height_at(#{ vertex: "v-12019.41" });   // number in the work frame
let h = ui.pick_height("Bottom of the pocket");       // a map for a height
```

`loops_at`, `height_at` and `pick_height` are new, beside `ui.pick_faces`. A script that sets a slice row without `walls` gets an error, not a guess. `loops_at` fills them in.

**Templates** hold no picks today (`drop_selections` in `template.rs`). Loops and tied heights are dropped in the same way. The height goes to the default of its type, and the message after **Save as template** says which ones.

## 9. Tests

**Unit**

- Every new key is read, written and read again without a change. Two sources in one row, none, and unknown keys give the named message.
- Level: faces, edges and corners 0.009 and 0.011 mm out of level. Exact bodies and meshes.
- Each line of the tables in 4.4, 5.3 and 7 is one test with its code.
- `auto` on a plate with a boss, a hole, a step and a hole in the boss; each loop picked alone, and all together in every order.

**Random parts** (the helpers in `crates/fluut-cam/tests/support`: `blocks`, `parts`, `prisms`, `turned`, `step`)

- The picked height is the height of the geometry within 0.01 mm, for every level face, edge and corner, in Setups turned six ways, indexed, scaled and mirrored.
- A floor is moved by a random distance and the numbers of the file are mixed. The height follows exactly, or the pick is refused. **It is never another height.** This is the most important test of this design. Two equal pockets side by side must be in the set.
- A slice at random heights, also exactly on faces. Every loop is picked; then the height or the model changes. The result is the loop of the same walls or an error. The area of a loop that passes without a message is compared with the area made by hand.
- A plate with a hundred equal shapes, half raised and half openings: one pick, all chamfered, no finding in Simulate.
- A pocket from a face row is the same, to the last digit, as the pocket from `drive_faces` before step 6.

**Guitar project.** `t1` becomes one slice loop at 15 mm below Model top, and its bottom is `Selection`. `guitar_body.rs` compares the cut with that of the 26 edges: the same outline within the tolerance. `every_toolpath_calculates_and_simulates_clean` and `a_floor_with_a_channel_is_cut_clean` stay green.

**Window** (`crates/fluut-app/src/ui/tests`): a click on a face, edge and corner in each place of 3.3; the refusal on a sloping face; Esc and undo; the line at the height; a chain with a fork; a slice loop on and off; All loops with two taken off; the section view is back after the picker; each command of 3.6 in ribbon, menu, inspector and palette (`reach.rs`).

**UAT**, in `docs/wiki`, with the next free numbers: UAT-TP pick a height, untie it, change the model; UAT-TP pick loops from each source; UAT-TP chamfer a hundred shapes; UAT-SET zero, stock and clamp from a face; UAT-MDL section at a picked height. The wiki gets a page **Pick heights and loops** with screenshots.

## 10. Steps

Each step is built, tested and merged alone. S is up to one day for one agent, M two to three, L four to five **(estimate)**.

Steps 1 and 2 are built.

| # | Step | Files | Size | Needs | Risk |
|---|---|---|---|---|---|
| 1 | Tied heights without the window: `HeightRef`, `v-` ids, heights in `selections`, fingerprints, `HeightEnv::picked`, messages, scripts read and write them | `fluut-model`: `params.rs`, `params/value.rs`, `resolve.rs`, `picks.rs`, `template.rs`, `project/write.rs`; `fluut-core`: `prints.rs`, `names.rs`, `unproven.rs`, `frame.rs`, `session.rs` | M | – | Medium: a height that is missed in one of the walks would not stop |
| 2 | Height picker in the window for toolpaths, and the button in the message of #240 | `fluut-app`: `vm/pick.rs`, `vm/inspector.rs`, `ui/inspector.rs`, `ui/viewport.rs`, `scene.rs`, `vm/ribbon.rs`; i18n, wiki | M | 1 | Low |
| 3 | Faces that moved: the new pass | `fluut-core/src/reimport.rs`, `linked.rs`, `tests/reimport.rs`, `tests/changed_files.rs` | M | 1 | **High: a wrong match is a wrong height.** Random test first |
| 4 | Heights of the Setup, and the section view. Closes #242 | `fluut-model`: `project.rs`, `project/*`, `setup.rs`; `fluut-core/src/frame.rs`; `fluut-app`: `vm/setup.rs`, `vm/setup/fixtures.rs`, `vm/section.rs`, `ui/model_tools.rs` | M | 2 | Medium: moves the zero |
| 5 | Side `auto` by the part in `chamfer_2d`, place in the gouge message (built, 12.5), and `contour_2d` after question 5 | `fluut-cam`: new `strategy/part_side.rs`, `strategy/chamfer_2d.rs`, `strategy/contour_2d.rs`; `params/tables.rs`, `resolve.rs` | M | – | Medium |
| 6 | `loops` with faces, chains and artwork in place of the old fields. Same toolpaths as before | `params/tables.rs`, `resolve.rs`, `validate.rs`; `fluut-cam`: `drive.rs`, `floors.rs`, `copies.rs`, `strategy/{boundary,pocket_2d,optimised_load_2d,contour_2d,chamfer_2d,trace,vcarve,inlay}.rs`; `fluut-core/src/inlay.rs`, `session/model_notes.rs`; test projects, wiki; in the window only the fields that exist, mapped to rows | L | 1, 5 | High: touches every 2D type. Guard: same result as before |
| 7 | List of loops, and the picker for faces and chains | `fluut-app`: new `vm/loops.rs`, `ui/loops.rs`; `vm/pick.rs`, `ui/viewport.rs`, `vm/ribbon.rs` | M | 2, 6 | Low |
| 8 | Slice loops without the window | `fluut-cam`: new `slice_loops.rs`, `section.rs`, `drive.rs`; `fluut-core`: `unproven.rs`, `session.rs` | M | 6 | Medium: names of loops |
| 9 | Slice in the picker | `fluut-app`: `vm/loops.rs`, `ui/loops.rs`, `vm/section.rs`, `jobs.rs` | M | 7, 8 | Medium: speed |
| 10 | All loops at a level. Closes #239 | `fluut-cam/src/slice_loops.rs`, `strategy/chamfer_2d.rs`; `fluut-app/src/vm/loops.rs`, `ui/loops.rs` | M | 5, 9 | Medium |
| 11 | `loops_at`, `height_at`, `pick_height` in scripts | `fluut-script/src/api`, D12b, `Scripting.md` | S | 8 | Low |

**At the same time without the same files:** 2 and 3; 5 beside 1, if 1 is merged first where both touch `resolve.rs`, and beside 2, 3 and 4; 7 and 8; 11 beside 9 and 10. Never beside another step: 6.

The user has something useful after step 2 (heights), after 5 (chamfer), and after 9 (the guitar pocket in one click). Each step that the user can see changes the wiki, the UAT cases and the screenshots, and runs `cargo xtask wiki-reference`.

## 11. Questions for the maintainer

Each answer changes what is built. The recommendation is the first choice.

1. **A floor moved in a new model file, and FluutCAM found it by the walls round it. May the height follow by itself?**
   - a) Yes, with a line in the update report that has the old and the new height. Least work, and what #242 describes. A wrong match is possible in theory, and the report is the only sign.
   - b) No, each moved height waits for **Confirm picks**. The safest. One more click after each model change.
   - c) By itself up to a distance, such as 5 mm, and confirm above it. In between. One more setting to explain.
2. **"All loops at a level" finds more or fewer loops after a model change. What then?**
   - a) Stop, show the new and lost ones, and wait for **Confirm picks**. Nothing is cut that nobody saw.
   - b) Follow, with a warning. No work with a part that often gets more holes. A new loop is cut without a look.
   - c) Keep only the loops that were there. Safe for the part, but a new hole stays without its chamfer, with only a note.
3. **Does "All loops at a level" take the outline of the part too?**
   - a) Yes, with a switch on the row to leave it out. It is a loop at that level, and its edge is often chamfered too.
   - b) No, with a switch to take it. Safer if clamps hold the part at its outside.
   - c) Ask each time. Clear, but one more question for each pick.
4. **You expect one depth in a 2D pocket. What happens with loops at different depths in one 2D pocket?**
   - a) Each loop is cut to its own depth, as today, and the Bottom row says so in words. One toolpath for several floors.
   - b) Refuse, and ask for one depth or two toolpaths. One pocket is always one depth. Toolpaths with floors at several depths must be split.
   - c) Allow it only after a switch "Each loop its own depth". Both are possible, with one more field.
5. **Side `auto` in 2D contour counts only the picked curves, and cuts a hole that is picked alone on its outside, into the part. Change it too?**
   - a) Yes, ask the part, as the chamfer does, and keep the counting only for drawings. One rule in both. Toolpaths with `auto` on a solid can change their side.
   - b) Leave it. Nothing changes, and two types have two meanings of `auto`.
   - c) Leave it, and warn when the part says something else. No change of a cut, but a warning that must be read.
6. **A slice loop is picked and an island of material inside it is not. What then?**
   - a) Warn, in the picker and at the calculation, and offer **Take it too**. Flat tops of islands can be milled away on purpose.
   - b) Take the islands inside by themselves. Nothing is milled away by mistake. Each can be taken off again. It is no longer "one click, one loop".
   - c) Refuse until each island is taken or refused. The safest, with one click for each island.

## 12. Decided here

### 12.1 Decisions

| # | Decision | Reason | Cost to change |
|---|---|---|---|
| 1 | Pick in `ref`, same key for all kinds (4.1) | Pattern of `AxisPick` | Medium |
| 2 | **Use the number only** goes to Model top | Same as the message of #240 | Low |
| 3 | A pick sets the offset to 0 | An old offset under a new face is a wrong height | Low |
| 4 | 0.01 mm is level, and the highest point counts | The safe side for a bottom | Low |
| 5 | Corners have ids `v-` | They must follow the model | Medium |
| 6 | No picker in rotary Setups | Heights are radii there | Low |
| 7 | Heights of Setups are tied too, and only to picks or the model | No circle between stock and zero | Medium |
| 8 | Section view takes the height but is not tied | It is a view (#61) | Low |
| 9 | `loops` replaces `drive_faces` and `drive_curves` where they mean loops; holes and surfaces keep them | One list for one thing, and no change in what the other types cut | High |
| 10 | Lower faces are in the row of their floor | They have no loop of their own | Low |
| 11 | A slice loop is named by its walls; any other set of walls asks | Never another loop without a word | High |
| 12 | A slice is taken just above, and below only by a button | What the cut needs | Low |
| 13 | Rows from faces can have open edges; slices, chains and artwork have walls | Decided in #239 | Low |
| 14 | The outer loop of a pocket floor cannot be taken off alone | The row would mean "everything outside" | Low |
| 15 | `auto` is the default of closed loops in `chamfer_2d` | With the default `outside` of today a picked hole gets the tool on the side of the material, and only the gouge check is left to stop it (read, not tried) | Low |
| 16 | Unknown keys in `geometry` are errors | A boundary must not vanish with a note | Low |
| 17 | Keys `H` and `P` | Free today, and the user can change them | Low |
| 18 | Templates hold no loops and no tied heights | Same rule as picks today | Low |
| 19 | Depth of a row is the key `z`, empty as long as the source has one height | Most rows never need it | Low |

### 12.2 Assumptions, to be checked by the step that needs them

- 0.01 mm is enough to call edges of real files level, and to look below an edge (steps 1 and 5). To be tried on the files of the corpus.
- The exact slice of the guitar body takes less than a second (step 9).
- In step 3 the walls round a floor are mostly matched by their surface, because a deeper pocket makes them longer and not different. Read in `match_list`, not tried.
- A free-form face that is level within 0.01 mm is rare enough to need no special name.

### 12.3 Step 1 as built

What is not as the first text of this design had it:

- **One rule for level** in place of `is_horizontal_plane` and `Regions::is_flat` (4.3). A plane within the angle that `is_horizontal_plane` allows can still fall by more than 0.01 mm over a large face.
- **The map goes from pick to Z**, not from id to Z, so that a face and an edge can never be mixed up.
- **Names are stricter** for heights than for other picks (4.4), and a corner needs three named faces (4.2).
- **Codes.** `param.heights.pick.rotary` and `param.heights.reference.unknown` (a word that is no reference) are new and were not in section 7.
- **A tied bottom of a drill** is the depth of the hole, also where the hole ends in a cone. Without that rule the cone tip would win over what the user tied the height to.
- **The window** shows a tied height in words and can untie it. It has no **Pick** and no **Pick again** for a height until step 2. The message says to choose another reference.
- **`setup.height_at` and `ui.pick_height`** are not built (step 11). In a script a height also takes a `Face` object in `ref`.

### 12.4 Step 2 as built

What is not as the first text of this design had it:

- **Place of Pick.** **Pick**, the Z and **⋯** are on a line of their own under the row, not at its right end. The inspector is too narrow for one line.
- **⋯ of a row.** Its entries name the row, for example "Use the number only: Top", as in the palette.
- **Hidden corners.** A corner that the model hides is not offered.
- **Right-click during a pick.** The viewport menu does not yet have the entries of the banner.
- **The banner** covers the top of the viewport. What is under it is reached by turning or zooming the view.
- **Pick again** for a lost height starts the height pick. The height stays an error until a new one is picked.

### 12.5 Step 5 as built, for the chamfer

`contour_2d` is as it was: question 5 is open. What is not as the first text of this design had it:

- **Where the part is looked at.** 0.05 mm beside the edge, or the machining tolerance if that is more, and not the width of the chamfer. With a wide chamfer the look would go past a thin web or into the next wall. The depth is 0.01 mm below the edge, as in section 6. Where the section cannot be made exactly there, it is tried up to three times as deep.
- **All along the edge, not at points.** Each piece of the chain is moved aside and cut at the outline of the section, so a short piece of wall beside a long edge is found.
- **What is further off than that** has its own check: `cam.chamfer_2d.part_cut`. A wall, a step or a neighbour within the reach of the cone is an error where `auto` chose the side, and a warning where the side is set. The gouge checks stay as they were and run too. The check of all 2D types lets cuts pass that are not wider than the chamfer.
- **Open chains can have `auto`** when it is set. Their default stays `right`.
- **Another side than before is said.** A project without a side had `outside`. Where that went through, and the tool now goes inside, there is the warning `cam.chamfer_2d.side.inside` until the side is set. That is the case for curves in curves on a Sheet. In a part, `outside` on an opening was the error `tip_gouge`.
- **A loop too small for the tool** is said (`cam.chamfer_2d.offset_empty`). Before, it was left out without a word.
- **Messages name the loop by its number** in the order of the picks, and a place. Rows with names come with step 7.
- **Edges that run into a fillet, and rounded outlines** have the part on both sides just below them. They give the error, also with a large fillet.
- **Not checked:** on a Sheet there is no part, so nothing says that the cone goes into the shape beside. A piece of a loop in a slot narrower than twice the offset of the axis has no chamfer, and only the whole loop is reported.

## 13. Challenges

- **CH-03** (slices that touch a face) is answered for pickers by 5.4. It stays open for a slice that touches a *curved* face from above, such as the top of a ball. The loop is then a point or very small. A loop smaller than 0.1 mm across is not offered.
- **Overhangs.** A slice is the part at one height. Above it the part can hang over the loop. The gouge checks of the 2D types see that today for picked curves only as far as Simulate does. `overhang.rs` has the outline from above, and the warning `cam.geometry.loop_inside` can use it later.
- **Long files.** A row with 100 loops stores up to some hundred walls, each with a fingerprint. That is the size of today's project with the same edges picked one by one.
- **Bodies on top of each other.** `Sectioner` unites the bodies. A loop can then run along walls of two bodies. That is right for the cut. Hiding a body does not change the slice, and the picker says so.
