# D19: 2D artwork: sheets, drawings, text and inlays

Status: design for #134 to #151. Built so far: the Sheet (#136; section 3.10 says where it differs), placed drawings (#137; section 3.11) and, without the window, `fluut-art` for text (first half of #140; see "Decided in #140"). Section 10 has the decisions of the maintainer.

Spec: 02 §2.1, §2.6; 03 §3.1, §3.5, §3.9, §3.10; 04 §4.8, §4.12, §4.13; 08 §8.2–8.10; 09 §9.4. These sections must be changed with the issue that builds the part (section 9.4).

Words used here. **Artwork**: a drawing, a shape or a text in the project. **Sheet**: a Setup for flat material. **Placed**: put on a Sheet at a position. **Curve**: one line that is not interrupted, open or closed. Lengths are in mm. Rust names are design intent.

## 1. Purpose

A user makes a sign, a panel or an inlay from flat material without a 3D model. The user gives the size of the sheet, puts a drawing or text on it, chooses toolpaths, simulates and posts. All of it uses the parts that FluutCAM has: machine, tools, posts, calculation, simulation, checks, undo.

**Part of this design:** the Sheet Setup, placed drawings, shapes, text, edits of curves, copies, selection by rule, pockets with several tools, better profiles, V-carving with flat areas, V inlays, straight inlays, the 2D view.

**Not part of it:**

- Constraints between shapes, dimensions that drive a drawing, layers with print styles. FluutCAM is not a drawing program. A user who needs that draws elsewhere and imports.
- PDF and EPS import (decision 21).
- Artwork wrapped round a cylinder (question 7).
- Nesting, several sheets, two sides, tiles and labels (#150), and the types of #151. The model in section 3 leaves room for them. Section 9.3 says how.

## 2. Decisions

### 2.1 The seven questions of #135

| # | Question | Decision | Reason | Also looked at | Cost to change later |
|---|---|---|---|---|---|
| 1 | What is a sheet? | A fourth Setup kind, `sheet`, shown as **Sheet**. For the machine, the post and the toolpath types it is `three_axis`. | The user sees fields that fit flat material. All checks of a 3-axis Setup stay. | A `three_axis` Setup with a new stock kind: fewer changes, but its picks of a tool axis and model bodies make no sense, and the rules below need the kind. | High: the kind is in every project file. |
| 2 | Model in the same project? | Allowed. A Sheet needs no model. 3-axis and indexed Setups may place artwork on the top of their stock. | A nameplate on a machined part is one job. | Two kinds of project: the user would have to choose too early. | Low |
| 3 | Who owns artwork? | The project. A Setup *places* it. | One drawing serves two sheets and both halves of an inlay. | A copy in each Setup: the copies would drift apart. | High |
| 4 | Are shapes and text curves? | No. Their settings are kept, and the curves are made from them. | The user can still change a word or a radius. | Curves at once: simple, but every change is a new drawing. | High |
| 5 | What does an edit make? | Offset, join, subtract, common part, round corners and copies are new artwork that remembers its parts. Trim, join ends, point edits, simplify and repair make plain curves. | The first group can be made again from its parts without a doubt. The second group cannot: its input is "this point". | A full history of edits: large, and it breaks when an early step changes. | Medium |
| 6 | Fonts? | Fonts of the computer. The project keeps the outlines of the letters that are used. A font file is never copied. | The job cuts the same on another computer. | Embed the font file: most licences do not allow that. | Medium |
| 7 | What is an inlay? | One object with two halves. Each half has a place on a Sheet. | The two halves cannot get different depths or tools. | Two toolpaths with a link: the user can change one and forget the other. | High |

### 2.2 Decisions that were missing

| # | Question | Decision | Reason | Also looked at; cost to change |
|---|---|---|---|---|
| 8 | Units | Files store mm, as today. The window shows the unit of the project. A drawing without a unit asks at import, and shows the size that each unit gives. | One rule in the whole program. | Unit per artwork: only at import. Low. |
| 9 | Origin of the sheet | The front left corner of the sheet. X to the right, Y to the back. All placements are measured from an anchor of the sheet (3.3). It does not depend on the work zero. | A new work zero must not move artwork on the sheet. | Measure from the work zero: a change of zero would move all numbers. High. |
| 10 | Z zero | `top` or `table`. Default `top`. The choice is shown in the Setup inspector, beside the zero mark in both views, on the Sheet row of the browser, and in the comment at the head of the program. | The wrong choice cuts the table by one sheet thickness. | A setting of the machine: hides it. Low. |
| 11 | Cutting into the table | `cut_through` on the Sheet: how far the lowest point of any tool may go below the sheet. Default 0 (question 1). Deeper is an **error**, not the warning that a 3-axis Setup gives today. | Nothing may be cut that the user was not told about. | A warning: is easy to miss in a list. Low. |
| 12 | Depth of a new toolpath | On a Sheet there is no default depth, except for cutting out (bottom of the sheet). The field is empty and marked until it has a value (question 2). | A flat drawing says nothing about depth. A guess would be cut. | A default of 1 mm. Low. |
| 13 | Artwork over the edge | Allowed. Edge and artwork outside are drawn in the warning colour with one message. Toolpaths follow the full curve. The program never clips on its own. | A border may run off the sheet on purpose. Clipping would cut a shape that the user did not draw. | Refuse: stops good jobs. Low. |
| 14 | Two sheets or a turned sheet | Later (#150). A second Sheet is a second Setup. | | Low |
| 15 | Layers, colours, groups | Kept as attributes of each curve from the file. The program never gives them a meaning. Rules (3.6) may use them. | Colours mean different things to different users. | "Red is cut out": a hidden rule. Low. |
| 16 | Precision | Lines and arcs stay exact. Splines stay splines. Lines and arcs for G-code are fitted when a toolpath is calculated, inside its machining tolerance. Text and shapes follow the same way. | It is the rule of the program today (`chain.rs`). A second fit would add a second error. | Fit once at import: smaller data, but the error adds up. Medium. |
| 17 | Doubled, touching and crossing curves | A **Check drawing** command lists them. Each has a repair (3.8). Messages of a stopped toolpath have a button to the same repair. | Today a stopped toolpath says "draw the two as one closed curve", and FluutCAM has no command that does it. | Repair silently: could change what is cut. Low. |
| 18 | Text without its font | It opens, shows, calculates and posts from the kept outlines. The words, letters and spacing cannot be edited: those fields are disabled and say which font is missing. The text can be moved, turned and scaled as a whole. With the font on the computer, everything can be edited (maintainer, question 4). | The job must cut the same, and never with another font. | Use a similar font: another shape. Low. |
| 19 | Undo of drawing edits | Every change is an `Edit` like all others. One drag is one step. One repair is one step. | `Session::apply` gives undo, journal and lock. | A second undo list in the drawing view: confusing. Low. |
| 20 | Formulas in sizes | The value is calculated once when it is typed, as in every field today. New names `sheet.width`, `sheet.length`, `sheet.thickness`. Artwork that must follow the sheet uses an anchor. | One rule for all fields. | Live formulas: a new system for the whole program. Medium. |
| 21 | PDF and EPS | Not now. | EPS was dropped before (CH-10). Both need a large reader that takes files from strangers. Drawing programs write SVG. | Revisit when users ask. Low. |
| 22 | Several tools in one toolpath | One saved toolpath, which the program divides into one toolpath per tool before it calculates (4.2). | The cache, the simulation, the collision check and the post all rely on "one result, one tool". | One result with several tools: changes every safety check. High. |
| 23 | Same artwork twice on one Sheet | Not as two placements. Use copies (3.4). | A pick on "curve 5 of this artwork" must have one answer. | Placement ids in every pick. Medium. |
| 24 | Pick of a curve in text | The pick has a fingerprint, as all picks. If the letter moves inside the text, the pick is not proven and the toolpath stops. A pick of the *whole* text follows every change. | Never another curve without a word. | Follow the letter by its number: "ABC" to "XABC" would cut another letter. Low. |
| 25 | Mirrored text | Allowed, with a sign on the row in the browser. The plug of an inlay is mirrored by the inlay, never by the user. | Mirrored text by mistake costs a sheet. | A question each time. Low. |

## 3. The model

### 3.1 Where things are

```
Project
├── geometry    files (STEP, DXF, SVG …), as today
├── artwork     new: drawings, shapes, text, combined shapes, copies
├── inlays      new: one object for each inlay
└── setups      a Setup places artwork; its toolpaths pick it
```

A project with artwork, an inlay or a Sheet is written as `fluut.project/1.5`. Others keep the version that they have. There is no conversion of older files.

`fluut-model` holds the settings only. The curves are made in a new crate, `fluut-art`, which uses the region code of `fluut-cam` (`region.rs`) and the fitting of `fluut-geom`. `fluut-core` calls it and puts the curves in the `ModelStore` beside the bodies that were loaded from files. `insert` in `store.rs` already takes a source from memory. In `xtask/layers.toml` the new crate gets number 6.

### 3.2 A Sheet

```toml
[[setup]]
id          = "s1"
name        = "Front"
kind        = "sheet"
material    = "Birch plywood"
work_offset = "G54"
sheet       = { width = 600, length = 400, thickness = 12 }   # X, Y, Z
zero        = { method = "sheet", at = "front_left", z = "top" }
cut_through = 0.3                    # allowed depth into the table; absent = 0
clearance   = { kind = "plane", offset = 10 }
fixtures    = []                     # as a three_axis Setup
```

- `at` is one of the four corners or `centre`; `z` is `top` or `table`. `ZeroSpec` has no centre at the bottom today, so this is a new method and not a list of old ones.
- A Sheet has no `geometry`, `orientation` or `stock`. The reader refuses them there.
- `SetupFrame::new` in `frame.rs` stops with `setup.geometry.empty` when there is no body, and takes the size of the stock from the model. A Sheet needs its own way: the box is the sheet.
- Heights: `stock_top` is the top of the sheet, `stock_bottom` its underside. `model_top`, `model_bottom` are not offered. Heights are references, so a new thickness moves them.
- New thickness: all toolpaths of the Setup go out of date. A depth typed from the top stays. If it is now deeper than allowed, the error of 11 appears before calculation.
- `region.floor_z` was not kept by any toolpath. #136 removed it: a file with it is refused. `cut_through` takes its place on a Sheet.
- `based_on` works between Sheets. A Sheet cannot be based on another kind, nor another kind on it.
- Toolpath types that need a model are shown grey with a reason, as `why_not` does now.

### 3.3 Artwork and its place

```toml
[[geometry]]                         # the file, as today
id   = "g1"
path = "art/border.svg"
kind = "svg"
hash = "sha256:…"

[[artwork]]
id     = "a1"
name   = "Border"
kind   = "file"
source = "g1"

[[artwork]]
id     = "a2"
name   = "Plate"
kind   = "rectangle"
size   = [200, 80]
corner = { style = "round", radius = 8 }   # square | round | chamfer | cut_in

[[setup.artwork]]                    # inside [[setup]]
artwork = "a2"
anchor  = "centre"                   # of the sheet: 4 corners, 4 middles, centre
at      = [0, 25]                    # from the anchor to the same anchor of the artwork
turn    = 0                          # degrees
scale   = [1, 1]
mirror  = false                      # left and right exchanged
locked  = false
hidden  = false
```

- The order of `[[setup.artwork]]` is the drawing order. It has no effect on cutting.
- An anchor keeps artwork in the middle, or at an edge, when the size of the sheet changes.
- Different factors in X and Y are allowed. Arcs and circles then become splines. The inspector says so. A text is made larger by its size, not by a factor.
- The box used for the anchor is the exact box of the curves, not of the control points.
- A hidden artwork is not drawn. It still cuts, because a toolpath may use it, and the browser shows an eye with a line on a row that toolpaths use. #137 "hidden stays hidden" means hidden in the *file*: those curves come in hidden and are left out of a pick of the whole artwork.

Kinds of artwork:

| `kind` | Settings |
|---|---|
| `file` | `source`; optional `layers` |
| `rectangle`, `circle`, `ellipse`, `polygon`, `star`, `slot` | sizes, corners, number of sides or points |
| `curves` | plain curves with ids (below) |
| `text` | 3.5 |
| `combine` | `op` = `join`, `subtract` or `common`; parts |
| `offset` | one part, distance, corner style; open curves with a width |
| `corners` | one part; round, dog-bone or T-bone; radius |
| `copies` | one part; grid, circle or along a curve |
| `group` | parts |

An artwork made from others lists its parts with their places: `parts = [{ artwork = "a2" }, { artwork = "a5", at = [40, 0] }]`. A circle of references is an error. A part is no longer placed by itself. It is changed inside its parent.

Plain curves:

```toml
[[artwork]]
id   = "a7"
name = "Leaf, repaired"
kind = "curves"
from = "a1"                          # for information: where it came from
  [[artwork.curve]]
  id    = "c1"
  layer = "Leaves"
  color = "#2b6e3f"
  path  = "M 0 0 L 40 0 A 45 5 90 L 45 30 …"
```

`path` is text with moves, lines, arcs (end point and angle) and cubic curves, in mm. Numbers are written so that they read back exactly. Splines of a higher degree or with weights need a form of their own; #141 defines it. The data stays in the project file, because then undo, the journal and the lock need nothing new. A drawing of 5,000 curves that was repaired once makes the file larger.
#141 must measure this; if it is too slow, the curves go to a file beside the project.

### 3.4 Copies

`copies` keeps the numbers (rows, columns, distances or gaps, angle, "turn with the circle"). The set is one artwork. Copy 0 is the original. The curve ids of copy *n* are the ids of the original with `@n`. A toolpath that picks a curve of the original has a check box **Also on the copies**, on by default. It is stored in the pick, so a new copy is cut too, and the toolpath goes out of date.

### 3.5 Text

```toml
[[artwork]]
id     = "a4"
name   = "Workshop"
kind   = "text"
text   = "Workshop\nOpen"
font   = { family = "Example Sans", style = "Bold", hash = "sha256:…" }
size   = 40                          # height of a capital letter, mm
align  = "centre"                    # left | centre | right
letter_spacing = 0
line_spacing   = 1.2
kerning = true
# fit   = { width = 180, height = 60 }
# along = { artwork = "a9", side = "outside", start = 0 }
  [[artwork.glyph]]
  glyph   = 58                       # number in the font
  text    = "W"
  advance = 0.93                     # parts of the capital height
  path    = "M 0 1 L …"
```

- `size` is the height of a capital letter, because that can be measured on the wood.
- `glyph` holds each outline once. The positions are stored as well (not shown), so that text is laid out the same without the font, and with a later version of the program.
- Outlines that overlap are united, so an accent on a letter does not stop a toolpath.
- `hash` is the hash of the font file. If the computer has another version of the font, the kept outlines stay. The inspector offers **Use the new version**.
- Single-line fonts give open curves. They are marked in the list of fonts, and `pocket_2d` says that it needs closed curves. `engrave` cuts them as lines (4.5).

#### Decided in #140

Where the text above was not precise, `fluut-art` does this.

- **Capital height.** `sCapHeight` of the font, when it is between 0.2 and 1.5 of the em. Else the top of H, I, E, T or X. Else 0.7 of the em.
- **Spacing.** `line_spacing` is a factor of the line height of the font (ascender, descender and line gap). `letter_spacing` is in mm. Letters that are spaced apart are not joined by ligatures.
- **Alignment** is about x = 0: a line starts there, is centred there or ends there. The first baseline is at y = 0. A tab counts as four spaces. Spaces at the end of a line do not count.
- **Fit.** `fit = { width, height, by }` with `by = "size"` (default) or `"spacing"`. By size, the text gets the largest size at which its outlines are inside the box, larger or smaller than `size`. By spacing, all lines get the same added spacing, so that the widest is as wide as the box; a height over the box is a warning.
- **Along a curve.** The middle of each letter is on the curve and the letter is turned, not bent; an accent stays with its letter. `start` is measured from the start of the curve for left aligned text, from its middle for centred and from its end for right aligned text; on a closed curve always from its start. `outside` is outside a closed curve, and on the left of an open one; `inside` of an open curve runs against its direction. Past an end of an open curve the letters go on along the tangent (`art.text.along.past_end`). In a tight bend letters run into each other; they are united (`art.text.along.crowded`).
- **Kept form.** `glyph` (number, characters, width, path, each once) and `letters` (`[glyph, line, x, y]`), in capital heights, and `size` after fitting. A project opens a text, scales it as a whole and puts it on another curve from this alone. Paths also have `Q x1 y1 x y` (TrueType curves are quadratic) and `Z`.
- **Missing sign.** A box stands in its place, with `art.font.glyph`. It is never left out without a word.
- **Contours** are cut where they cross themselves. The booleans of `region.rs` are used only where contours meet; elsewhere the lines and arcs of a letter are kept as fitted.
- **Single-line fonts** are files `*.linefont` (the format is in `linefont.rs`). All their curves are open, also an O.
- A variable font is read at its default instance. A run of text in one direction is shaped as one script, the first that it has.

### 3.6 How a toolpath refers to artwork

`Sel` has three forms today: `body`, `face` and `edge`. New forms, in the same fields (`geometry.drive_curves`, `geometry.boundary`):

```toml
drive_curves = [{ artwork = "a4" }]                       # all of it; follows every change
drive_curves = [{ artwork = "a1", curve = "e-g1.1.17" }]  # one curve, with a fingerprint
drive_curves = [{ rule = { layer = "Cut out", closed = true } }]
```

A rule may use `artwork`, `layer`, `color`, `name`, `closed`, `circle = [min, max]` (diameter) and `inside` or `outside` (an artwork). All given parts must hold. The inspector shows how many curves fit, and marks them in the view. A rule with no result is an error on that toolpath.

Ids that stay:

- Artwork `a1`, `a2` … and inlays `i1` … come from `free_id`, as `s1` and `t1` do.
- Body ids of DXF and SVG get the id of the file in them: `b-g1.1`, and curves `e-g1.1.17`. Today every drawing starts at `b-1`, so a second file is refused (`model.import.body_ids`). The test projects with drawings change with it.
- Curves of a shape have fixed names (`outline`). Curves of a text have line, letter and contour.
- An id says where to look. The **fingerprint** (`picks.rs`, `prints.rs`) proves that it is the same curve. For artwork it is taken in the artwork's own coordinates. So moving an artwork on the sheet does not touch its picks, and changing the curve itself does.

### 3.7 When artwork changes

"Out of date" is the state of today: the last result is shown dimmed and is not posted.

| The user … | Pick of the whole artwork, or a rule | Pick of one curve | Told |
|---|---|---|---|
| moves, turns or sizes it | out of date | out of date | state in the browser |
| changes settings or text | out of date; follows | fingerprint fits: out of date. Else not proven: error, nothing calculated | `model.pick.unproven` with **Pick again** and **Confirm** |
| hides or locks it, renames it, changes the drawing order | nothing (a rule by name is evaluated again) | nothing | – |
| takes it off the Sheet or deletes it | error on the toolpath; it stays | the same | a message names each toolpath, before the list changes; one undo step |
| imports the file again | evaluated again | matched by fingerprint, as today | the report of re-import (`model.reimport.unmatched`, `model.pick.moved`) |
| imports again, and a `curves` artwork came from that file | nothing changes | nothing | `art.source.changed`: made from an older version of the file |

An empty rule or a lost pick never means "nothing to do": the toolpath has an error, and the program of that Setup cannot be posted.

**Which toolpaths go out of date.** The hash of a Setup now holds *all* its sources (`graph.rs`), and each result holds the hash of the Setup. With that rule, moving one letter would make every toolpath of the Sheet out of date. For artwork the hash goes into the toolpath: only the resolved curves that it picks. Toolpaths that use the stock left by earlier ones already hold the hashes of those. This is a change in the code that decides what is out of date, so it needs tests that each change of input is seen (section 11).

### 3.8 Check drawing and repair

| Finding | Repair | Safe? |
|---|---|---|
| Exact copy of a curve | Delete the copy | yes |
| Open ends closer than 0.1 mm | Join the ends | yes |
| Piece shorter than 0.01 mm | Remove it and join | yes |
| Closed curves that touch or cross | Join shapes, or Subtract | no: the user chooses |
| Curve that crosses itself | Divide into simple loops | no |
| Curves nearer than 0.1 mm to each other | Move, or Join shapes | no |
| Many short lines | Simplify, with the largest distance typed | no |

**Repair all safe** does the first three, as one undo step, and says what was done with numbers. The limits are the ones that the toolpaths use now: `chain.rs` stops for closed curves at 0.1 mm or less. The check runs at import and before Calculate. Before Calculate it only reports. It never repairs by itself. A repair of a `file` artwork makes a `curves` artwork and puts it in the same place; picks move to it where the fingerprint fits.

### 3.9 Inlays

```toml
[[inlay]]
id      = "i1"
name    = "Star in the lid"
kind    = "v"                        # v | straight
artwork = "a6"
tool    = "user/router-bits#v-60"    # one V tool for both halves
pocket_depth = 5
glue_gap     = 0.5
surface_gap  = 1.0
border       = 8                     # around the plug
clear_tools  = ["user/router-bits#flat-6"]
pocket = { setup = "s1" }            # where the artwork is placed there
plug   = { setup = "s2", anchor = "centre", at = [0, 0], turn = 0 }
```

The browser shows the inlay as a row in both Setups, with its half ("pocket", "plug") and a link to the other. The toolpaths of each half are made from the inlay (4.2) and take their turn in the order of the Setup. The user moves the row like a toolpath. `plug` may be the same Sheet as the pocket.

### 3.10 As built: the Sheet (#136)

- **Where.** `fluut-model` `sheet.rs` (depth fields, height references, a new toolpath) and `params/meta.rs` (`allowed_setups`, `not_in`: the one place that decides the types). `fluut-core` `sheet.rs` (frame, depth limit, zero in words).
- **Depth limit.** `sheet::check` takes the lowest Z of the tip over all moves of the finished path. It runs last in the calculation, and again in `post_setups` on the very paths that the post gets. There is no second check of the typed depth before the calculation, as section 3.2 has it: a stock to leave on the floor could make it wrong. A new thickness makes every toolpath out of date, so the error comes with the next calculation, and always before a program.
- **Notes.** Messages have no level "note", so `cam.sheet.cuts_table` and `sim.part.none` are warnings.
- **`work_zero` as a height** is refused too, because of decision 9.
- **Clamps** are measured from the origin of the sheet, for the same reason.
- **Loops start at the same place for every zero.** On a Sheet `StrategyInput::near` takes the first of places that are equally near. In the other kinds the last digit still decides, so their programs stay as they are.
- **Drawings.** What lies on a Sheet, and where, is in 3.11.
- **Two Sheets in one program** with one work offset need a stop between them, since they are two pieces of material (`setup.sheet.change`, #232). It is given in place of `setup.zero.shared_offset`.

In the window:

- **An unfinished size is kept.** Each of the three sizes is optional in the file, so that they can be typed one after the other, each as one undo step. `setup.sheet.size` names those that are missing.
- **Nine places for the zero.** Besides the corners and `centre`, `at` takes `front`, `back`, `left` and `right`, the middles of the edges.
- **New Setup** is a menu with the four kinds in the menus of the Model and of the background. No context menu had the other kinds before.
- **Kind.** A Sheet keeps its kind, and no other Setup becomes one: a pick, a stock and an orientation mean nothing on the other side.
- **Rows.** `vm/setup/sheet.rs` has the size, the depth into the table and the zero. A new clamp is placed from the origin of the sheet.
- **No handles.** From above, a zero on the top and one on the table are the same point, so a drag could not say which. The 2D view (#138) has none for the sheet either; see 5.1.
- **Not built:** `sheet.width`, `sheet.length` and `sheet.thickness` as names in a typed number (decision 20).

### 3.11 As built: artwork and its place (#137)

- **Where.** `fluut-model`: `project/artwork.rs` (the tables), `edit/artwork.rs` (all edits). `fluut-io-2d`: `look.rs` and `svg/style.rs` (layer, group, name, colour, hidden, fill, line). `fluut-core`: `artwork.rs` (place, box, picks), `artwork/import.rs` (import, remove).
- **Order.** The artwork is scaled, mirrored (X), turned, and then moved, so that the anchor of its box lies at the anchor of the sheet plus `at`. The box is that of the curves that the drawing shows. Quarter turns are exact.
- **Anchors** are the nine places of the work zero: `front_left`, `front`, `front_right`, `left`, `centre`, `right`, `back_left`, `back`, `back_right`.
- **Different factors** in X and Y make parts of ellipses of circles and arcs, which is exact; splines stay splines. The message is `art.scale.arcs`.
- **Ids.** The bodies of a drawing are `b-g1.1`, its curves `e-g1.1.17`, so a project can have several drawings. On a Sheet they are `a1/b-g1.1` and `a1/e-g1.1.17`; in the file a pick is `{ artwork = "a1" }` or `{ artwork = "a1", curve = "e-g1.1.17" }`. STEP, STL and linked models keep their ids.
- **Fingerprints** are of the curve in its drawing, so a new place does not touch them. A pick of a whole artwork has none and follows every change of the file.
- **Hidden in the file.** SVG: `display`, `visibility`, an opacity of 0, and a shape without fill and line; also from simple CSS rules (`*`, element, `.class`, `#id`, and lists of these). DXF: a layer that is off or frozen, an invisible entity, and what is in a block on such a layer. A pick of the whole leaves these curves out, on a Sheet and in a 3-axis Setup. A single hidden curve can be picked.
- **What a toolpath takes.** `artwork::picked` makes two things of the picks at the same time: the curves that the calculation gets, and the text of them for the hash. The calculation gets no other curves, so it cannot use one that the hash does not have. The hash of the Setup no longer has the artwork; the node `Artwork` has it for the pictures of the window. The unit of a source is in its hash now: the same file read in inches is another drawing.
- **Later toolpaths.** Every 2D type looks at the stock that the toolpaths before it left, to go from cut to cut. So when one goes out of date, those after it on the same Sheet do too. Those before it stay current.
- **On a Sheet, artwork only.** A pick of a body, a face or an edge is an error there, and so is a pick of artwork in another kind of Setup (`art.unknown`). A pick of artwork that shows nothing is `art.empty`.
- **Past the edge.** `cam.sheet.beyond_edge` looks at the finished path with the width that the tool has as deep as it is in the sheet. A `face` is not looked at: it goes past every edge on purpose.
- **Notes.** Messages have no level "note", so `art.scale.arcs`, `art.text.ignored`, `art.hidden.imported`, `art.stroke.only` and `art.layer.missing` are warnings.
- **Removing** artwork takes its file out of the project too, unless other artwork shows it or there is a Setup that cuts the drawings of the project themselves. A new artwork never gets the id of a removed one that a toolpath still picks.
- **Templates** hold no artwork.

In the window:

- **Where.** `vm/artwork.rs` with `select.rs` (what is selected, 5.1), `edit.rs` (the edits of a place) and `place.rs` (the size before an import); `vm/ribbon/draw.rs` (the Draw stage); `ui/artwork.rs` and `ui/place.rs`. The size, the colour and the parts of an artwork come from `artwork/summary.rs` of `fluut-core`, made once for each version of a file.
- **Selection.** `Selection::Artwork` holds whole artworks of one Sheet, or curves of one artwork. `select.rs` knows no camera: a view gives the id of the curve under the pointer and how the user clicked. So the 2D view (#138) uses the same rules. `PickMode::click` has the same levels for the pick of a toolpath. A double click there makes two undo steps: its first click is a click.
- **A click and toolpaths.** On a Sheet the lines of the artwork can be picked. Of a toolpath and an artwork the nearer one is taken, and the toolpath where they lie on each other. On the Draw stage only artwork is taken.
- **Double click** beside the artwork still shows everything. On artwork the view stays.
- **Edits are made late.** A command sends what the user did, and the worker makes the edit from the project as it is then (#131). So **Turn 90°** twice during a calculation turns twice.
- **Mirror** changes left and right as they are seen on the sheet. The file mirrors before it turns, so the turn changes its sign too. **Turn 90°** and **Mirror** work about the anchor of each artwork by itself; several turn as one with the handle of the 2D view (5.1).
- **Centre on sheet** gives a single artwork the anchor `centre` and `at = [0, 0]`. Several move together: the box round all of them goes to the middle, and each keeps its anchor. Hidden artwork that is selected counts. Artwork without a curve, or whose file is not loaded, stays where it is.
- **Place artwork** reads the file as a job that changes nothing. A window has the units with the size of each, and a picture to scale. **Import model** goes the same way when the project has a Sheet. The size is worked out from one reading of the file.
- **Delete** of several artworks is one undo step, and names the toolpaths first. They stay, with the error `art.unknown` at once.
- **Commands inside an artwork** (curves selected) that act on the whole are grey, and say to press Esc.
- **Calculate selected** on an artwork takes the toolpaths of its Sheet that cut it.
- **Import again** has the name **Re-import** of today, and reads all files of the project, as before.
- **Not built yet:** artwork of some layers only, and artwork on a second Sheet, cannot be made in the window. The inspector of several artworks has the commands and no shared fields.

- **Tests:** `fluut-core/tests/artwork_out_of_date.rs` is the table of section 11. It also compares what stays current with what a session calculates that has nothing from before, after each change of the table and after random ones.

## 4. Toolpaths

### 4.1 Overview

| Type | Use on a Sheet |
|---|---|
| `face`, `trace`, `chamfer_2d`, `manual_nc` | as they are; depths from the top of the sheet |
| `drill`, `bore` | as they are; `drill` takes full circles of a drawing already (`holes.rs`), so "Drill from artwork" of #151 is a rule for circles by size |
| `optimised_load_2d` | as it is |
| `pocket_2d` | more tools, start depth, wall passes (4.3) |
| `contour_2d` | sides, order, tabs, last pass, skin (4.4) |
| `engrave` | flat areas, start depth, border, open curves (4.5) |
| V inlay, straight inlay | new (4.6, 4.7) |
| 3D and rotary types | not offered, with the reason |

### 4.2 One toolpath, several tools

A saved toolpath with a list of tools is a **plan**. Before the graph is built, `fluut-core` divides it into normal toolpaths with one tool each. Their ids are `t5~1`, `t5~2`. An inlay and a V-carve with flat areas are divided in the same way.

- The parts are never saved. They cannot be selected for editing. The browser shows them as rows under the plan, with their own state and time. The timeline shows a clip for each.
- Cache, stock left over, holder check, simulation, times, tool table and post see only the parts. None of them needs to know plans.
- A message on a part is shown on the plan, with the name of the tool.
- The parts stay together: nothing can be put between them. They run in the order of the list.
- Off, on, move and delete act on the plan. "Duplicate as" and templates keep the list.
- The feeds of each part come from the presets of its tool. An entry of the list may replace `spindle_rpm`, `feed`, `step_down` and `stepover`.
- A test proves the rule: the plan and the same toolpaths made by hand give the same G-code.

### 4.3 `pocket_2d`

```toml
[setup.toolpath.passes]
tools = [
  { tool = "user/router-bits#flat-12" },
  { tool = "user/router-bits#flat-3", stepover = 1.2 },
]
wall_allowance = 0.2                 # what all but the last tool leave on the wall
wall_pass = "last"                   # first | last | none
```

- The first tool takes the pocket. Each next tool cuts what is left (`rest_from = "previous"`).
- Tools should go from large to small. Another order is allowed, with a warning.
- Start depth: `heights.top` with an offset. It exists. The inspector shows it as **Start depth**. The user is told when no earlier toolpath cleared the material above.
- After the last tool: the area that is left in corners is calculated as a region. If it is larger than the tolerance, a warning gives its size and marks the places.
- `pass_angle_deg` takes any angle already. `stock_to_leave` may be negative already. #144 is smaller than its text.

#### As built (#144)

The plans of 4.2 and the settings above. Where the text was not precise:

- **Where.** `fluut-core/src/plan.rs`. `Divided::new` puts the parts in the place of the plan, and the session takes every toolpath that it calculates, simulates, times or posts from there. `parts` in it is the only place that knows how a type is divided: an inlay or a V-carve with flat areas adds its own list of toolpaths, each of any type.
- **Tool or list.** A toolpath has `tool` or `passes.tools`. Both together are the error `param.tools.single`. A spindle speed, a feed, a step down or a stepover of the toolpath beside a list is the error `param.tools.value`: it would not be clear for which tool it is. Plunge and ramp feeds come from the presets only.
- **Ids.** `~` is refused in every id of a project file and in every edit, so the id of a part cannot be that of a toolpath. The id of a deleted plan is not used again while the cache has results of its parts.
- **Errors.** A plan with an error in its list is not divided. It stays one toolpath, its validation always has the error, and nothing is posted.
- **Names.** A part is called "Pocket, 3 mm flat": the name of the plan and of the tool. It is in the comments of the program and in messages.
- **Out of date.** The hash of a part has whether it is the last one, and for that one how near each tool of the plan comes to the wall: its messages depend on that.
- **Messages.** What one tool of a plan does not do is no message when another one does it. `cam.pocket_2d.region.unreachable` is not given for parts, and `cam.pocket_2d.wall_left` only for the last one. `cam.pocket_2d.start_not_cleared` stays on every part: a later tool can reach a place that the first one did not open.
- **Wall.** All parts but the last have the allowance as more stock on the wall, not on the floor. The last one clears up to the allowance and then cuts it with a pass along the whole wall on each level, also where rest machining finds nothing to clear. So no pass along the wall is deeper than one step down. `first` puts that pass before the others on each level. `none` leaves the allowance on the wall, or with the raster pattern and no allowance the ridges between the lines, with a warning. The allowance cannot be more than the radius of the tool, so the passes always meet. All of it works with one tool too. Without an allowance the two settings change only the order of the passes that were there before.
- **Order of pockets.** `linking.order` was there (by level or by area). `passes.pocket_order` is new: `selection`, as before, or `shortest`, with the search that Drill uses.
- **Start depth.** `cam.pocket_2d.start_not_cleared` compares the stock left over above the top height with the area that the tool cuts, for every `pocket_2d`. A layer on the walls of up to a tenth of the tool does not count: roughing leaves it for the pass that finishes the wall.
- **What is left.** For each floor: the area that is wanted, less what each tool reaches (the area made smaller by radius and allowance, then larger by the radius). A place counts where material stands more than twice the tolerance off the tools. So a corner that is as round as the tool, and the facets of a curve that is drawn within the tolerance, never count. Material that is gone already, by the stock left over, does not count. Neither does what the machining boundary keeps the tools from. The tools are taken as flat. If the regions fail, `cam.pocket_2d.left_unknown` says that it is not known. Only the last part of a plan has this message, for all tools of the plan. See section 12 for the measurement.
- **Same tool twice.** Allowed. There is no tool change between two parts with the same tool.
- **A layer left on purpose.** With `wall_pass = "none"` the allowance is named by `cam.pocket_2d.wall_left` and is not in the size of `cam.pocket_2d.left`, which measures the pocket made smaller by it.
- **Places.** A `Diagnostic` can hold `places`, in the work frame. `cam.pocket_2d.left` gives all of them, the largest first, and the cache keeps them. The view draws a ring round each while the toolpath is selected, in 3D and in 2D. The message is a link in the inspector and in the Messages tab: each click goes to the next place.
- **State of a plan in the window.** The window asks the parts (`Snapshot.parts`). A plan is calculated only when every part is. Its state is the first of these that a part has: disabled, a broken pick, an error, out of date, not calculated, a warning, done. Counts of toolpaths count a plan once. Its time and length are the sums.
- **Selecting a part.** `Selection` stays the plan, so every command acts on it. Which tool is shown is a second value beside it (`UiState::part`).
- **Editor.** `vm/tool_list.rs` has the actions on a list, for every setting of the kind `Tables` that holds tools; `Change::Tools` makes each of them one undo step. From one tool to a list, the tool and its four values become the first entry, and back again. Typed plunge, ramp and lead feeds have no place in an entry: they are dropped, and a note names them. **Add tool** proposes the next smaller tool of the same shape, from the library of the last tool first; without one, the same tool again. Move and remove act on an entry, not on a selected object, so they are buttons of the editor and not commands (D13b).
- **Same messages.** A message that all tools give is shown once, at the toolpath; others are shown under their tool. `param.tools.order` is shown before a calculation too.
- **Start depth** is the label of the top height in `pocket_2d` only (`param-pocket_2d-heights-top-label`).

### 4.4 `contour_2d`

- **Side by itself:** for a shape with holes, outer curves are cut outside and holes inside. A new value `side = "auto"` uses the nesting of `drive.rs` (`nest`). It is the default on a Sheet. The view shows the side of each curve.
- **Order:** inside curves before the outer curve that holds them. Always, not a setting.
- **Tabs:** each automatic or placed tab can be dragged. A moved tab is stored as a point with the curve (`tabs.points`, which exists). Automatic tabs stay away from corners by the tool radius plus half the tab width. Sloped sides exist (`ramp_angle`).
- **Last pass:** its own allowance and direction. **Skin:** the last pass leaves a thickness at the bottom. A skin and tabs together are an error.
- **Through the sheet:** the bottom is `stock_bottom` with an offset that is typed as "below the sheet". It cannot pass `cut_through`.
- A part that is cut free without tabs or a skin gives the warning `cam.contour_2d.part_loose`.
- **Start point:** one for each curve, where `start_point` now holds one point for the toolpath.

#### As built (#145)

Where the text above was not precise, `contour_2d` does this.

- **Sides.** A closed curve held by an even number of closed curves is an outline (cut outside), by an odd number a hole (cut inside). `auto` with an open curve is `param.contour_2d.side.closure`; curves that cross, are nearly the same, or an island that touches its outline stop the toolpath with the messages of a pocket. A new contour on a Sheet gets `side = "auto"`; left empty it is as before.
- **Order.** Holds for every side. A curve is cut after all the curves inside it, their last and spring passes too. `by_level` cuts level by level only within the curves that are equally deep in this sense: first all that hold none, then those that hold these, and so on. `by_area` goes curve by curve, what a part holds just before the part. Without curves in curves the order is as before.
- **Keeping out of parts.** With `auto`, every move of the finished path below the top of the stock is measured against the curves. A tool that would be in a part (inside an odd number of closed curves, or nearer to a curve than its radius) is the error `cam.contour_2d.part_cut`. This is what happens to two parts closer together than the tool is wide. With a side set by hand the parts are not known, and nothing is measured.
- **Last pass.** `last_pass_allowance` and `last_pass_direction`. The other passes, finishing passes too, stay the allowance off the wall; the last pass is one pass at the full depth, ramping from the top if a ramp is set. A spring pass repeats it. There is a last pass when the allowance is above 0, the direction differs, or it cuts the skin.
- **Skin.** `skin` is measured up from the underside of the stock, not from the bottom height: all passes stop there and it stays. With `skin_cut_off = true` the last pass alone goes on to the bottom height and takes it away. Skin with tabs is `param.contour_2d.tabs.skin` in both cases.
- **A part that comes free.** `part_loose` is given when a closed curve is cut to the underside of the stock with no tab on it. A hole that the tool clears whole leaves nothing and does not count. On a Sheet, a finishing, spring or last pass that would follow the pass that frees a part is the error `cam.contour_2d.last_pass_loose`: a loose part is never cut again.
- **Tabs.** Automatic tabs keep the tool radius plus half the width, measured along the drawn curve, from a joint that turns more than 10 degrees and from an arc of more than 15 degrees with a radius below that distance. They keep a whole tab (width, tool diameter and both slopes) apart; a curve with less room gets fewer (`cam.contour_2d.tabs.dropped`), and one with bends all round keeps them where they are (`cam.contour_2d.tabs.corner`). `distance` gives a short curve one tab. A placed tab (`tabs.points`) goes to the one curve nearest to it. The height of a tab is the material left in it, in every kind of Setup: it is measured from the higher of the bottom of the cut and the underside of the stock. So a cut into the table does not make a tab thinner. It may not be more than the depth of the cut in the stock (`param.contour_2d.tabs.height`). On the inside of a hole the flat of a tab reaches past the rounded corner of the tool path.
- **Ramp.** A `profile` ramp on a closed curve goes over the tabs; before, such a level plunged.
- **Start points.** `start_points`, each taken by the closed curve nearest to it.
- **Not built.** Dragging tabs and start points in the 2D view (#138 did not build it either). Both are typed as points in the inspector.

### 4.5 `engrave`

Depth of the tip at a point with clearance ρ, half angle α and tip radius Rt is (ρ − Rt)/tan α, at most `max_depth` (D09 §2.6, D15b §2.4). New:

- **Flat areas.** Where the depth is limited to d, the floor is the shape made smaller by d·tan α. An end mill of radius r whose centre stays d·tan α + r inside the shape never touches the wall. `flat_tools` lists the tools. They run before the V tool, which then finishes the foot of the wall. If the list is empty, the V tool clears the floor itself. A pointed tool leaves ridges of height stepover / (2·tan α); the inspector shows this number.
- **Raised letters.** `border` is a distance or an artwork. The region is the border less the shape.
- **Start depth** moves the surface down. The walls keep their angle. The material above must be gone; if no earlier toolpath did it, there is a warning.
- **Open curves** are cut at a typed depth or width, one line. `engrave` takes closed curves only today; this uses the code of `trace`.
- **Tip.** Flat tips are exact now. How a round tip is treated was not verified; #146 must check it and either make it exact or refuse the tool.
- The largest depth is checked against the sheet, `cut_through` and the height of the cone before calculation (`param.engrave.max_depth.cone` exists for the last).

#### As built (#146)

- **Where.** `fluut-cam/src/strategy/vcarve.rs` works out the shapes, the walls, the floor and what is left of it; `strategy/engrave.rs` makes the passes. `Walls` holds the slope, the tip and the limit, and an edge that need not be at the surface: the inlay (4.6) can drive the plug by the same functions.
- **Parts.** An `engrave` with `flat_tools` is divided in `fluut-core/src/plan.rs`: one `pocket_2d` for each clearing tool, then the `engrave` itself with `rest_from = "previous"`. A clearing part has the curves, the border and the heights of the V-carving, `max_depth` as its floor, and d·tan α as stock to leave on the wall. So its G-code is that of a pocket made by hand. It gets the settings that both types have in common (tolerance, arcs, linking, coolant). The feeds, the step down and the stepover of the V tool are not used for it.
- **Walls above the floor.** The wall slopes outward from the floor up, and the side of an end mill is straight. So the distance d·tan α + r that is right at the floor is more than enough at every level above it.
- **What the V tool clears.** Without a clearing tool: the whole floor. After clearing tools: what the stock left over still has on the floor, for the V tool also in corners and in places that no end mill fits in. `clear_flat = false` turns that off. Only then is there `cam.engrave.flat_area`, with places. It is allowed together with `flat_tools`.
- **Ridges.** Between two straight passes a ridge is (stepover − 2·Rt) / (2·tan α) high; the 4.5 formula is that of a pointed tool. The inspector shows this number under the stepover. Where passes turn a corner, a ridge is up to (stepover − Rt) / tan α high. The default stepover, 1.7·Rt + 0.2 mm·tan α, keeps the straight ones below 0.1 mm. A stepover wider than the V at the full depth is an error, because strips would stay at their full height.
- **One floor.** All tools go to `top − max_depth`. No tool has an allowance on the floor.
- **Levels.** A pass that has its full depth on one level is not cut again on the next ones.
- **Border.** The curves of a border must be closed and go round every shape; otherwise it is an error. A distance is an offset of the shapes, so borders of letters that are close to each other run together. Raised shapes need one surface, so shapes with different heights inside one border are an error.
- **Lines.** With `lines = "open"`, the default, a closed curve is a shape and an open one a line. `lines = "all"` makes every curve a line: letters of a single-line font can be closed, like an O. The depth or the width must be typed. Without one of them an open curve is the error that it was before. A line with a gap of at most 2 % of its length gets the warning `cam.engrave.nearly_closed`: it is probably an outline that is not closed.
- **Start depth.** The warning compares the stock left over above the start depth, slab by slab, with the area that the cone needs there: it is wider higher up. Each part says it for its own tool.
- **Tip.** The depth is exact for a sharp and for a flat tip. A tool with a corner radius b is refused, with the flat tip that has the same walls in the message: 2·(Rt + b·(1 − sin α)/cos α), where Rt is the flat part inside the corner. The round tip lies inside the flat one of that size, so the walls are right and only the foot of a wall keeps a little material.
- **Depth limits.** Known before the calculation: the sheet and `cut_through`, and the cone (errors), and the flutes (a warning). In the other Setups a path below the stock is the warning `cam.engrave.below_stock`.
- **Out of date.** The clearing parts depend on every setting of the V-carving that changes its path, and on the shape of the V tool. That is more than needed: a new stepover of the V tool makes them out of date too.
- **Corner sharpening** is on for new toolpaths. Without it the corners of a flat area are as round as the V tool is wide at that depth.
- **Rest machining of `pocket_2d`.** Stock that is left on the wall by choice is no longer counted as something that a smaller tool has to cut.
- **Editor.** The list is under the picker of the V tool, with the actions of 4.2. **Add tool** proposes an end mill first, then the next smaller one. The last tool can be taken out too: the V tool then works alone.
- **Measured** on the G-code of 18 V-carvings (random shapes and letters, on a Sheet, 3-axis and indexed), with a tolerance of 0.01 mm: past the edge or the wall at most 0.0092 mm; below the floor 0.0000 mm; an end mill at least at its distance from the wall, less 0.0092 mm; the highest ridge 0.114 mm. For raised letters: 0.0002 mm past the wall. A longer run with 120 V-carvings (`PLAN_CASES=120`): 0.0100 mm past the edge or the wall, 0.0000 mm below the floor, an end mill nearer to the wall by at most 0.0104 mm, and the highest ridge 0.164 mm.

### 4.6 V inlay

![Cross-section of a V inlay](D19-v-inlay.svg)

Names: S the artwork; α half angle; t = tan α; Rt radius of the flat tip; Dp pocket depth; g glue gap; s surface gap. h is the depth below the surface of the *pocket* sheet.

**Pocket.** A V-carve of S with depth limit Dp and a cleared floor. With a pointed tool the hole at depth h is S made smaller by h·t.

**Plug.** The plug is turned over, so its face lies at h = Dp − g. It is a V-carve of the outside of S with

- start: the tool meets the line S at depth **u₀ = Dp − g** below the face of the plug;
- limit: **H = Dp − g + s** below the face.

At every depth 0 ≤ h ≤ Dp − g the plug is then exactly S made smaller by h·t, the same as the hole. Both walls touch over the whole height, and sharp corners stay sharp.

The plug must be driven by S at depth u₀. It must not be driven by the smaller outline of its face (S less (Dp − g)·t). That outline has the right size, but the tool goes round its corners in an arc, and the plug gets round corners of up to (Dp − g)·t. A check on a grid (wedge of 19°, 60° tool, Dp 4, g 0.5) gave gaps of up to 2.9 mm in depth, against 0 when driven by S.

**Flat tip.** A tip with radius Rt cannot reach into a sharp corner. Two corrections:

1. Both halves use S with its *inside* corners rounded by Rt. The outside of the plug cannot be cut sharper there.
2. **Ridge pass.** The plug would have sharp edges and thin ridges where the pocket is not as deep. The same V tool follows the middle line of S inside the plug, with its tip at pocket depth (ρ − Rt)/t, and at 0 where ρ < Rt. This cuts off what does not fit.

Without the ridge pass the plug stands too high by up to Rt/t, and in a corner of angle θ it is too long by up to Rt·(1/sin(θ/2) − 1). With a sharp inside corner of 90° in the pocket it stands too high by (√2 − 1)·Rt/t = 0.41·Rt/t. With both corrections the plug fits at every depth, and gaps of up to 2·Rt/t deep are left in those places only.

**Why it fits, for every shape** (checked for #147). Let S′ be S with its inside corners rounded by Rt.

- *Pocket.* At h the tool cuts what a disc of radius Rt reaches in S′ made smaller by h·t. With a pointed tool that is S′ made smaller by h·t.
- *Plug before the ridge pass.* The V tool round S′, with its tip at u₀ + (σ − Rt)/t at the distance σ from S′, leaves S′ made smaller by h·t. So a pointed tool gives the same region in both halves, and a flat tip leaves too much where no disc of radius Rt fits into it.
- *Ridge pass.* A point p of the middle line with the clearance ρ holds a disc of radius ρ − h·t at h, and that is too much when ρ < Rt + h·t. The cone of the ridge pass has the radius 2·Rt + h·t − ρ there, or Rt + h·t where ρ < Rt. Both are at least ρ − h·t. So all that is too much goes. The pass has to follow the middle line right to the end of each corner.
- *The gap.* What the ridge pass cuts at h has a clearance below 2·Rt + h·t, so the pocket is less than 2·Rt/t deeper there than the plug.

**Checked with exact regions** (`fluut-cam/src/strategy/inlay/tests.rs`), in place of the grid of an earlier draft of this section:

| Shape | Result |
|---|---|
| Strip 3 mm wide, 60° tool, Rt 0.25 | 0.433 mm too high without the ridge pass, 0 with it. Gaps at its corners of up to 0.61 mm; the limit 2·Rt/t is 0.87 mm |
| L shape, 60° tool, Rt 0.5, inside corner sharp in the pocket | 0.357 mm too high (0.41·Rt/t). Only if the tip also climbs into the corner as far as the cone has room is it 0.252 mm (0.29·Rt/t), the number of the draft. 0 when the corner is round in both |
| Wedge of 19°, pointed 60° tool, Dp 4, g 0.5 | gaps of up to 2.92 mm when driven by the outline of the face, which is u₀·(1 − sin(θ/2)). 0 when driven by S |
| 400 random shapes and letters, half angles of 10° to 60°, Rt 0 to 0.6, Dp 0.8 to 5 | the plug at most 0.000100 mm outside the hole (the arcs in the test stand for polygons that are up to 0.0003 mm off), 0.000000 mm of the hole not filled with a pointed tool, and the deepest gap 0.999 of 2·Rt/t |

**Limits, checked before calculation:**

| Limit | Result |
|---|---|
| H and Dp ≤ (R − Rt)/t, the height of the cone, and ≤ the flute length | error |
| Dp < thickness of the pocket sheet; H < thickness of the plug sheet | error |
| Detail with width w ≤ 2·Rt: the pocket has nothing there | warning with places |
| w < 2·(Rt + Dp·t): the pocket does not reach its floor; it ends in a V | note |
| w ≤ 2·(Dp − g)·t: the plug ends in a ridge without glue face | note |
| Border too small for the largest clearing tool | error |

Example: pointed 60° tool, Dp 5, g 0.5, s 1. H is 5.5. Strips narrower than 5.8 mm do not reach the floor. The browser of the inlay shows this number while the depth is changed.

**No setting "Fit".** For sloped walls, a plug smaller by f only sinks deeper by f/t. It takes that from the glue gap, and nothing gets looser. So the glue gap *is* the fit. A Z zero that is wrong by δ uses it up in the same way. The help text says so (question 3).

**Clearing.** The tools of `clear_tools` clear the pocket floor as in 4.5. Around the plug, their centres stay s·t + r or more away from S. The outer limit is the border.

**Kept in step.** Both halves are divided from one object. The hash of each part holds everything of the inlay that changes a path, S, and the V tool. A change of any of them makes both halves out of date. If the V tool in the library changes, the same happens. The plug is mirrored by the inlay.

#### As built (#147), the engine

The window is in 5.2.

- **Where.** `fluut-model` `project/inlay.rs` (the object, its halves, the order of rows) and `edit/inlay.rs`. `fluut-core` `inlay.rs` (the parts, the numbers, the errors), called by `plan.rs`; `session/inlays.rs` (halves that cut into each other, halves on no Sheet); `session/inlay_fit.rs` (Show fit); `session/program.rs` (the stop between the sheets). `fluut-cam` `strategy/inlay.rs` (the shapes) and `strategy/engrave.rs` (the passes).
- **Parts.** Each half is a `pocket_2d` for each clearing tool, then an `engrave` with the V tool; the plug has a second `engrave` for the ridge pass when the tip is flat. Their ids are `i1~pocket~1`, `i1~plug~2`. They are in the divided project only, at the place of their half, and everything that works with toolpaths works with them.
- **The plug's artwork** is `i1~plug` in the divided project: the artwork of the inlay in the size that it has in the pocket, mirrored, at the place of the plug. A new place of one half leaves the other one up to date.
- **Order.** A half names the row that it comes `after`. Without it the half is the first row. When that row is removed or moved to another Sheet, the half stays where it was.
- **Errors stop both halves**, also when only one could not be cut, because the correction changes the other one too. The half is then one toolpath with the errors on it, so no program is made without it. A half on no Sheet has the warning `inlay.half.missing`, on the other half; when both are on none, on the first toolpath of the project.
- **Ridges on the floor.** This was missing above. The V tool leaves ridges on a floor, up to (stepover − Rt) / tan α high where passes turn a corner (4.5). On the floor of the pocket they stand in the glue gap, and round the plug in the surface gap. So the stepover of the V tool is at most Rt + min(g, s)·tan α. FluutCAM takes a smaller one by itself. One that is typed too large is the error `inlay.stepover.ridges`. With a pointed tool and a gap near 0 no stepover is small enough: `inlay.gap.small`. Found by the measure below: 0.029 mm of overlap with a gap of 0.05 mm.
- **Floor round the plug.** It is flat up to the border. The V tool does not go along the border after end mills: the wall there is cut off with the rest of the sheet.
- **Halves on one Sheet.** What is cut at the surface is compared, with the slope of the plug's outer wall. Two plugs may share a floor. Otherwise `inlay.overlap`, an error on both, with the place. This is looked at in every calculation and is not kept with a result: another half may have moved.
- **Two Sheets in one program.** The Sheets of the two halves are two pieces of material, so the check for any two Sheets applies (`setup.sheet.change`, #232): a Manual NC stop between them, or a program for each Setup.
- **Numbers.** `pocket_depth` has no default. `glue_gap` 0.5, `surface_gap` 1, `border` 10. The border is one distance of the shapes: borders of letters that are close to each other run together. The largest clearing tool needs a border of more than its diameter + s·tan α.
- **Limits** are strict: a depth that is equal to the thickness of the sheet is an error. The flutes are an error here, not a warning as for `engrave`: the plug is cut deeper than the pocket, which is easy to miss.
- **Clearing tools** must be flat or bull nosed.
- **A V tool with a corner radius** is refused with `param.engrave.tip_shape`.
- **Show fit.** `Session::inlay_fit` reads the simulated stock of both halves and gives the gap at each place of a grid (`InlayFit::gaps`), what touches and what overlaps there (`contact`), and the numbers. It compares up to 1.5 cells short of the border, because the upright wall of an end mill is not known between two rays. `error` is how far the simulation can be wrong; `fits()` is false only beyond that. `fluut sim` prints it and exits with 1 on an overlap. Scripts have no simulation, so they have no fit.

**Measured** on the posted G-code of both halves (`fluut-core/tests/inlay.rs`), by a measure that shares no code with the calculation: it places the drawing itself, reads the program, and looks how deep the tools go at a point of the pocket and at the same point of the plug turned over. Random shapes and letters, six V tools (half angles of 10° to 45°, pointed and flat), with and without end mills, the plug on another Sheet or on the same one, both turned, moved and scaled. A run with 150 inlays and 455,000 points (`INLAY_CASES=150`), with a tolerance of 0.01 mm:

| | |
|---|---|
| The plug in the wall of the pocket | at most 0.0087 mm |
| One floor in the other | at most 0.0027 mm |
| Gap between the walls, pointed tool | at most 0.0046 mm deep |
| Gap beyond the typed ones, flat tip | at most 0.90 of 2·Rt/t |
| Glue gap | the typed one, or up to 0.142 mm less on the ridges of the V tool |
| Gap between the sheets | the typed one, or up to 0.146 mm less on the ridges |

One of the 150 (`INLAY_FIRST=112 INLAY_CASES=7`) was not calculated: a union of regions failed when the second end mill cleared round the plug, `cam.region.boolean_failed`. It is an error on the toolpath, and nothing is posted.

The measure also found a mistake in `engrave` from before the inlays: an arm of a larger shape that is exactly as wide as the V at full depth was not cut at all when rounding made it a hair wider. It was taken as a flat area without a floor. It is carved now, for every V-carving.

Three mistakes made on purpose (the wall of the plug 0.05 mm too deep, the ridge pass 0.1 mm too shallow, corners that are not rounded) each make this test fail.

Simulated at 0.2 mm, the star of the reference project has a glue gap of 0.41 to 0.50 mm for 0.5, 0.95 to 1.00 mm between the sheets for 1, and at most 0.11 mm across a wall; at 0.1 mm the widest gap across a wall is 0.04 mm.

### 4.7 Straight inlay

- Outside corners of S are rounded by r₁, the radius of the finishing tool of the *pocket*. Inside corners are rounded by r₂, that of the *insert*. Both halves use the result S′. It is not necessary to use the larger radius for all corners, as #148 says.
- Way: round the inside corners first, then the outside corners, then test that both tools reach all of S′. If a narrow place fails the test, it is an error with the place.
- `allowance` c: the pocket is S′ made larger by c. The insert is S′. One value, on one half, so that it cannot count twice. Default 0.1 mm, always shown.
- `insert_height`: how far the insert stands above the sheet; negative is below. The depth of the pocket follows from the thickness of the insert sheet and this value.
- `step`: optional; the pocket has a ledge, and the insert a rim. Both are the same S′ with an offset.
- The insert is held with tabs or a skin (4.4). A choice is required.
- Parts of S narrower than 2·r₁ disappear: warning with places. If the whole shape disappears: error.
- A corner of angle θ changes by r·(1/sin(θ/2) − 1). The view marks corners where this is more than a typed amount.
- The insert is not mirrored. If the user wants its good side down, `mirror_insert` does it.

## 5. The window

### 5.1 The 2D view

It is a mode of the one viewport (spec 08 §8.1), not a second window. A flat view from above, with no perspective. `camera.rs` has only a perspective camera, so this needs a second projection, with `ray` and `project` for it. Selecting a Sheet for the first time opens the 2D view. After that the window keeps what the user chose. Orbiting with the mouse goes to 3D.

```
┌ MODEL  SETUP  DRAW  TOOLPATHS  SIMULATE  POST  LIBRARY ───────────────────────┐
│ Place │ ▭ ○ ⬭ ⬠ ☆ ⬭ ╱ │ T Text │ Join Subtract Offset │ Points Check │ Align … │
├───────────────┬───────────────────────────────────────────────┬───────────────┤
│ ▾ Front Sheet │     0    100   200   300   400   500   600    │ TEXT          │
│   ⟂ Z0 top    │ 400 ┌───────────────────────────────────┐     │ Workshop      │
│  ▾ Artwork    │     │   ┌──▫────────────▫─────────────▫┐│     │ Font  Example▾│
│    ▭ Plate  👁│ 200 │   ▫     W o r k s h o p          ▫│     │ Height  40 mm │
│    T Workshop │     │   └──▫────────────▫─────────────▫┘│     │ ── Place ──   │
│  ▾ Toolpaths  │   0 ⊕───────────────────────────────────┘     │ Anchor centre │
│   ▸ Pocket    │                     [2D|3D] [Snap ✓] [Grid ✓]  │ X 0   Y 25    │
├───────────────┴───────────────────────────────────────────────┴───────────────┤
│ TIMELINE                                                                      │
└───────────────────────────────────────────────────────────────────────────────┘
⊕ work zero, with the words "Z0 top" or "Z0 table" beside it     ▫ handles
```

- **Drawn:** sheet, edge, rulers, grid, work zero, fixtures, artwork, toolpaths over it. Tabs, start points and sides of the selected toolpath.
- **Select:** a click takes the artwork. A double click goes inside it and takes one curve. Shift adds. A drag from an empty place makes a box: to the right takes what is fully inside, to the left takes what it touches. Esc goes one level up. `Selection` in `vm/mod.rs` holds one object, so a new value `Artwork(set)` is needed. It holds artwork only: no mix with Setups or toolpaths.
- **Handles:** move, turn, size at corners and sides. While a drag runs, the user can type a number, and Tab goes to the next one. Shift keeps the direction or the proportions; turning has steps of 15°. A drag changes nothing until it ends, as `vm/handles.rs` does now.
- **Snap:** grid, ends, middles, centres, crossings, the edges and centre of the sheet, and lines in step with other artwork. A sign and a word show what was found. Alt held turns it off, as in the index dial.
- **Speed:** the lines of an artwork are one buffer that stays on the graphics card; a drag changes only its matrix. The nearest curve is found with a grid of cells. Goal: a drawing of 5,000 curves moves at 60 frames a second, and a pick takes less than 10 ms. #138 measures both.
- **Colour is never the only sign** (spec 08 §8.9): "outside the sheet" has a hatch as well.

#### As built (#138)

- **Where.** `viewport/camera.rs` (the flat projection), `vm/view2d.rs` (the choice of the user, the steps of grid and rulers), `plane.rs` with `plane/cells.rs` (the lines of the artwork of one Sheet, their cells, places to catch at), `vm/artwork/drag.rs` and `snap.rs` (a drag; what it catches at), `ui/flat.rs` (sheet, grid, rulers, hatch, switches), `ui/arrange.rs` (the left button). `drag.rs` and `snap.rs` know no camera and no widgets.
- **The choice** of 2D or 3D is one for the window. It is not in the project, nor in the settings. A drag of the view cube, a click on one of its other sides, or Shift and the middle button turn the view, which goes to 3D. The left button is for the artwork in 2D, so it does not orbit.
- **Rulers and grid** count from the front left corner of the sheet, as artwork and clamps do (3.10), not from the work zero.
- **The hatch** past the edge covers the part of the convex outline of the artwork that is outside the sheet.
- **What is drawn.** The picture of the renderer has a clear background in 2D. The sheet and the grid are under it. Toolpaths are drawn over the artwork, and a pick outside the Draw stage takes the toolpath where the two lie on each other.
- **A drag is one map** of the sheet: a move by a vector, a turn about a place, or two factors along the axes of the frame about the place that stays. The view draws the lines that it has through this map (a matrix for each artwork in the shader). At the end the worker makes the new `at`, `turn` and `scale` from the same map, with the order of `fluut-core/src/artwork.rs` and its exact box. `the_view_shows_during_a_drag_what_the_engine_cuts_after_it` compares the lines with the curves of `on_sheet` for random places and drags: less than 0.001 mm apart.
- **Round numbers.** The pointer gives steps of a power of ten in the unit of the project, no larger than one point of the screen. `at` is rounded to 0.0001 mm after a turn or a size, because it follows from the new box.
- **Until the worker is there.** A drag that ended stays in the view as a map until the snapshot has its edit. So a drag during a calculation does not jump back, and the next one starts from there (#131).
- **Typed numbers** are "by how much" for a move and a turn, and the new width or height for a size. A text that is no number changes nothing when the drag ends, and a message says so. No key reaches a command while a drag runs.
- **One artwork** is sized along its own axes, also when it is turned. **Several** are sized along the axes of the sheet; when one of them is not at a quarter turn, only with one factor for both, because the model has no skew.
- **Snap.** The place where the user holds the artwork catches at ends, middles, centres, crossings, and at the grid. The sides and the middle of the frame catch at the edges and the centre of the sheet and go in line with other artwork, X and Y apart. The nearest wins, and the grid is last. A turn does not catch.
- **Hidden** artwork is not in the frame and does not move with it.
- **Speed**, measured with `examples/flat_bench.rs`: on a desktop graphics card, in a release build, with one artwork of 5,000 curves (11,938 lines). A step of a drag in the real window takes 1.6 ms (95 % under 2.7 ms, the longest 2.9 ms) until the picture is ready, the same as a pan; 60 frames a second need 16.7 ms. A pick takes less than 0.01 ms, and 0.2 ms for artwork whose drag waits for the worker; a pick that toolpaths count for is made by the graphics card, in 0.3 ms (the first one 7 ms). A drag of small artwork over the 5,000 curves with snap takes 0.2 ms a step. Once for each scene the cells take 3 ms, and once for each selection the frame takes 6 to 10 ms.
- **Not built:** handles for the size and the zero of the sheet; dragging tabs and start points of a toolpath, and showing its sides; handles for curves inside an artwork (#141).

### 5.2 Browser and inspector

- Browser: a Sheet has two lists, **Artwork** and **Toolpaths**. Artwork that is placed nowhere is under **Model**, with files. Rows can be dragged for the drawing order.
- Inspector of an artwork: *Settings* (of its kind), *Place*, *Used by* (toolpaths and Setups). When it is placed on two Sheets, the settings have the line "Also on Sheet 2".
- Inspector of a Sheet: size, thickness, material, zero (a small picture with nine places and **Top** or **Table**), cut into the table, fixtures.
- Several artworks: the fields that they share, and the commands for several.

Inspector of an inlay:

```
┌ INLAY  Star in the lid ────────┐
│ V tool        60° V, pointed ▾ │   ┌─ live cross-section ───────┐
│ Pocket depth  5.0 mm           │   │ ███████╲▒▒▒▒▒▒╱███████████ │
│ Glue gap      0.5 mm           │   │ ████████╲____╱████████████ │
│ Surface gap   1.0 mm           │   └────────────────────────────┘
│ Clear with    6 mm flat   [+]  │   Full depth from 5.8 mm wide
│ Pocket on     Front            │   3 places are narrower  [Show]
│ Plug on       Plug sheet  [▾]  │
│ [Show fit]                     │
└────────────────────────────────┘
```

#### As built (#147), the window

- **Where.** `fluut-app` `vm/inlay.rs` (what a new inlay needs, the edits of the plug's place), `vm/inspector/inlay.rs`, `vm/fit.rs`, `ui/inlay.rs` and `ui/fit.rs`. `fluut-core` `ops.rs` has the edits that make and copy an inlay.
- **Selection.** `Selection::Half` is an inlay and one of its halves. The row, the outline and the toolpaths of a half select it. The other half is marked, not selected.
- **V inlay** makes one inlay for each selected artwork, in one undo step. When nothing is missing and the project has exactly one other Sheet, it asks nothing. Otherwise a small window says what is missing, follows the selection, and offers the Sheets and a new one like the Sheet of the pocket. The depth stays empty, with the error of the engine on its row: there is no good guess (`pocket_depth` has no default).
- **One set of values.** The inspector has the same rows from both halves. The Sheet and the switch of a half, and the place of the plug, are in groups named after the half. There is no value "Fit" (question 3 in 10).
- **Tools** are the list of a pocket with several tools: the V tool, then the end mills for the floors, with the same commands.
- **The plug in the 2D view** is the artwork `i1~plug` of the divided project (`Session::drawn_on`), so it is there before a calculation. It moves and turns by the same drag as artwork. It has no handles for a size, because the size is that of the pocket.
- **Delete** asks: both halves (`InlayEdit::Remove`), or only take this one off its Sheet. A half on no Sheet is listed under Model.
- **Show fit** is a window beside the 2D and 3D views. A job puts the halves together (`Jobs::fit`), with progress and **Cancel**. The window starts it when both halves have a current simulation, and nothing is worked out while the window is closed. The result is kept until the inlay or a simulation changes. So a changed value takes the picture away at once and the window says that it is out of date. **Speed:** 200 letters on a sheet of 725 × 470 mm, 3.7 million places, take 0.9 s in a release build on a desktop computer (`many_letters_are_put_together` in `fluut-core/tests/inlay.rs`). The section (`InlayFit::section`) is at a line along X or Y that the user moves.
- **Not built:** the live cross-section in the inspector, and the button to the places that are too narrow. The numbers "Plug depth" and "Full depth from" are there, and the messages name the narrow places.

### 5.3 Commands

A new ribbon tab **Draw** stands between Setup and Toolpaths (question 5). All commands are values of `Command` in `vm/ribbon.rs`, with `targets()` for a new `Target::Artwork`. So label, reason when grey, undo step and shortcut are shared, and the command palette has all of them under the same name. R = ribbon place, M = context menu, I = inspector.

| Command (also its name in the palette) | R | M | I | Shortcut |
|---|---|---|---|---|
| New Sheet | Setup / New Setup | Model, background | – | – |
| Place artwork | Draw / Place; Model / Import | Sheet, background | Sheet | – |
| Rectangle | Draw / Shapes | background | – | R |
| Circle | Draw / Shapes | background | – | C |
| Line and arc | Draw / Shapes | background | – | L |
| Ellipse, Polygon, Star, Slot | Draw / Shapes | background | – | – |
| Text | Draw / Text | background | – | T |
| Turn text into curves | Draw / Text | artwork | text | – |
| Join shapes | Draw / Combine | artwork | several | – |
| Subtract | Draw / Combine | artwork | several | – |
| Keep common part | Draw / Combine | artwork | several | – |
| Offset | Draw / Combine | artwork | artwork | O |
| Round corners | Draw / Combine | artwork | artwork | – |
| Edit points | Draw / Edit | artwork | artwork | P |
| Join ends | Draw / Edit | artwork | artwork | – |
| Trim and extend | Draw / Edit | artwork | artwork | X |
| Simplify | Draw / Edit | artwork | artwork | – |
| Check drawing | Draw / Edit | artwork, Sheet | artwork, Sheet | – |
| Repair all safe | Draw / Edit | artwork | artwork | – |
| Align and space | Draw / Arrange | artwork | several | – |
| Centre on sheet | Draw / Arrange | artwork | artwork | – |
| Turn 90° | Draw / Arrange | artwork | artwork | – |
| Mirror | Draw / Arrange | artwork | artwork | M |
| Copies | Draw / Arrange | artwork | artwork | Ctrl+D |
| Group | Draw / Arrange | artwork | several | Ctrl+G |
| Ungroup | Draw / Arrange | artwork | group | Ctrl+Shift+G |
| Lock or unlock | Draw / Arrange | artwork | artwork | – |
| Bring forward, Send back | Draw / Arrange | artwork | artwork | – |
| Place on another Sheet | Draw / Arrange | artwork | artwork | – |
| Select the same (layer, colour, size) | Draw / Select | artwork | artwork | – |
| Select all artwork | Draw / Select | background | Sheet | Ctrl+A |
| 2D view | Draw / View; Setup / Workpiece | background | Sheet | D |
| Snap | Draw / View | background | – | S |
| Grid | Draw / View | background | – | G |
| V inlay | Toolpaths / 2D | artwork, Sheet | artwork | – |
| Other half | Toolpaths / Selected | inlay | inlay | – |
| Straight inlay | Toolpaths / 2D | artwork, Sheet | artwork | – |
| Show fit | Simulate / Simulation | inlay | inlay | – |
| Material look | Simulate / Show | background | Sheet | – |

Delete, Rename, Hide, Isolate, Show all, Calculate and Post are the commands of today. They get the new target. Drawing of a shape: choose it, drag it, or click once and type the size. **Esc** ends a tool.

**Shortcuts checked.** Defaults in use: Ctrl+N, O, S, Shift+S, I, Z, Shift+Z, Y, F2 and Del; Ctrl+K is reserved for the palette; copy, cut, paste, zoom of the window, Esc, Tab, Enter, Space and arrows cannot be given. No letter without Ctrl is in use as a default. The single letters in dialogs (`ui/project.rs`) work only while the dialog is open. Letters work only when no field has the focus and no tool waits for a number. Ctrl+A stays "select all text" inside a text field. #138 should check that a letter that is typed during a pick does nothing, as now.

#### As built (#139)

- **Where.** `fluut-model`: `project/shape.rs` (the kinds, their limits and the path of plain curves). `fluut-core`: `artwork/shape.rs` (the curves). `fluut-app`: `vm/artwork/draw.rs` (what a drag makes, the settings rows, the edits) and `ui/draw.rs` (the tools).
- **Sizes** of a polygon, a star and a circle are diameters; `inner` of a star is the inner diameter. A size is at most 1,000,000 mm; sides and points are 3 to 200. A round or chamfer radius may be half the short side; a cut-in one must be less. Sizes that are not possible are refused when a project is read and when a value is typed (`art.shape.*`).
- **Curve ids** are by role: side 0 of a rectangle is the front side, whatever the size is. A pick of one side holds by that role, not by its geometry (3.6): a change of size keeps the pick and makes the toolpath out of date. A change of the number of sides or points, or of the corner style, makes the pick unproven. Plain curves are held by their geometry.
- **Plain curves** have lines and arcs (`M`, `L`, `A`, `Z`). Cubic curves and splines come with #141.
- **Tools.** A drag, or one click and a small window with the sizes. The line tool takes a click for each point; an arc goes through three points. **Esc** gives up what is begun, then ends the tool.
- **Duplicate** makes one more of each selected artwork, 10 mm to the front and the right. Rows and circles of copies are #142.
- **Not built:** text, combine, offset, corners and groups.

### 5.4 Guide and start

The Getting started guide gets a second path: New project, New Sheet, Place artwork or Text, Toolpath, Calculate, Simulate, Post. It uses the same `Command` values (`vm/guide.rs`). Sample projects: a sign with text and a V inlay, made only with shapes and the font that comes with the program (#149).

## 6. Command line and scripts

- `calc`, `sim`, `post` and `run` take a project with a Sheet and need no new option. Plans are shown as the parts they become.
- `fluut artwork list <project>`: artwork, where it is placed, size, used by.
- `fluut artwork check <project>`: Check drawing. Exit codes as today: 0 nothing found, 1 findings, 2 error. It never repairs.
- `fluut model update` also imports drawings again, with the same report.
- No option of the command line chooses a font. Text is cut from the kept outlines.

Scripts (D12b; the same edits, so undo works):

```
let s = project.add_setup(#{ kind: "sheet", sheet: #{ width: 600, length: 400, thickness: 12 } });
let a = project.add_artwork(#{ kind: "text", text: "Hello", font: "Example Sans", size: 40 });
s.place(a, #{ anchor: "centre", at: [0, 25] });
s.add_toolpath(#{ type: "engrave", drive_curves: [#{ artwork: a.id }] });
```

New members: `project.artwork`, `project.add_artwork(map)`, `project.import_artwork(path, unit)`, `project.add_inlay(map)`, `setup.place(artwork, map)`, `setup.unplace(artwork)`, `artwork.curves()` (id, layer, colour, closed, length, box), `artwork.check()`, `artwork.repair()`, and the settings of an artwork as properties. A script can change the words, letters and spacing only if the font is on the computer. Else it gets the error `art.font.missing`. Example: one sign for each name in a list.

## 7. Simulation, checks and messages

### 7.1 Simulation

- The stock is the box of the sheet. The table is drawn under it. Cuts into the table are shown in their own colour, also when they are allowed.
- With only artwork there is no model to compare with. The gouge check has nothing to do, and an empty list would look like "all is well". The simulation says this in one line (`sim.part.none`). Holder, shank, fixtures, travel and table are checked as for each Setup.
- Resolution: a sheet of 600 × 400 mm is coarse inside the memory limit. A V-carve looks rough. #57 (finer cells near a view or a tool) decides how good text and inlays look. It does not decide what is safe: the depth checks of 7.2 use the toolpath, not the simulation.

**Show fit.** Both halves must have a current simulation. The height of each half is read from the vertical rays of the stock. The plug is turned over and put at its place with its walls on the walls of the pocket. The view shows the gap between them: touching, gap (with its size under the pointer), overlap. For V walls the gap across the wall is the gap in depth × tan α. The error of the simulation is written beside it. Show fit changes nothing.

### 7.2 New messages

`E` stops calculation or posting. `W` is a warning, `N` a note. Text is short here; the window adds the name and **Show**.

| Code | | Text |
|---|---|---|
| `setup.sheet.size` | E | The size of the sheet is not complete. Names what is missing. |
| `setup.sheet.key` | E | `{key}` cannot be used in a Sheet. |
| `param.type.sheet` | E | {type} needs a 3D model. It does not run on a Sheet. |
| `param.sheet.depth` | E | Give a depth. A drawing has none. |
| `cam.sheet.below_limit` | E | The tool goes {d} below the sheet. This Sheet allows {limit}. |
| `cam.sheet.cuts_table` | N | The tool cuts {d} into the table, as allowed. |
| `cam.sheet.beyond_edge` | W | The tool cuts past the {side} edge of the sheet by {d}. |
| `art.place.outside` | W | {name} hangs over the edge of the sheet by {d}. |
| `art.unknown` | E | Artwork `{id}` is not in the project, or not on this Sheet. |
| `art.cycle` | E | {name} contains itself. |
| `art.source.changed` | W | {name} was made from an older version of {file}. |
| `art.scale.arcs` | N | The arcs of {name} are now splines: X and Y have different factors. |
| `art.text.ignored` | W | {file} has {n} texts that are not outlines: "{first}". They are not cut. |
| `art.hidden.imported` | N | {n} curves are hidden in {file}. They stay hidden. |
| `art.stroke.only` | N | {n} lines have a width in {file}. The middle of the line is used. |
| `art.font.missing` | W/E | The font {font} is not on this computer. The kept outlines are used, and the text cannot be edited. (E when a script changes the words.) |
| `art.font.changed` | N | The font {font} has another version here. The kept letters are used. |
| `art.font.glyph` | E | {font} has no sign for "{char}". |
| `art.check.duplicate` | W | {n} curves lie exactly on another. |
| `art.check.open` | W | {n} curves are open. The gap is {d}. |
| `art.check.crosses` | W | The curve crosses itself, or another closed curve. |
| `art.check.touches` | W | Two closed curves touch or are nearer than 0.1 mm. |
| `art.check.short` | N | {n} pieces are shorter than 0.01 mm. |
| `cam.rule.empty` | E | No curve fits the rule of {toolpath}. |
| `param.tools.empty` | E | The list of tools is empty. |
| `param.tools.single` | E | The toolpath has a tool and a list of tools. |
| `param.tools.value` | E | {setting} is for one tool, and the toolpath has a list. |
| `param.tools.order` | W | Tool {n} is larger than the one before it. |
| `cam.pocket_2d.left` | W | {area} is left in {n} places: the smallest tool does not reach. |
| `cam.pocket_2d.left_unknown` | W | It is not known whether the smallest tool reaches everywhere. |
| `cam.pocket_2d.wall_left` | W | There is no pass along the wall: {allowance} stays on it. |
| `cam.pocket_2d.start_not_cleared` | W | No earlier toolpath cleared the material above the start depth. |
| `cam.contour_2d.part_loose` | W | The part comes free. It has no tabs and no skin. |
| `param.contour_2d.tabs.skin` | E | Use tabs or a skin, not both. |
| `cam.engrave.start_not_cleared` | W | Material above the start depth is not cleared by an earlier toolpath. |
| `cam.engrave.nearly_closed` | W | A curve is cut as a line, and it is nearly closed. Close the gap at {place}. |
| `cam.engrave.border.outside` | E | The border does not go round every shape: about {places}. |
| `param.engrave.tip_shape` | E | The tip of the tool is round. Use a flat tip of {d}. |
| `param.engrave.max_depth.sheet` | E | The max depth goes {d} below the sheet. This Sheet allows {limit}. |
| `inlay.half.missing` | W | The {half} of {name} is on no Sheet. |
| `inlay.tool.cone` | E | {name} needs {d} of cone. The tool has {h}. |
| `inlay.sheet.thin` | E | The {half} needs {d}. The sheet is {t}. |
| `inlay.border.small` | E | The border is {b}. The clearing tool needs {d}. |
| `inlay.artwork.missing`, `inlay.artwork.unplaced` | E | The artwork is not in the project, or not on the Sheet of the pocket. |
| `inlay.setup.kind` | E | The Setup of a half is not a Sheet. |
| `inlay.pocket_depth.missing`, `inlay.pocket_depth.range` | E | Give the depth of the pocket. |
| `inlay.glue_gap.range`, `inlay.surface_gap.range`, `inlay.border.range`, `inlay.plug.place` | E | The number is not possible. |
| `inlay.gap.small`, `inlay.stepover.ridges` | E | The ridges of the V tool are higher than the gap over them. |
| `inlay.tool.missing`, `inlay.tool.shape`, `inlay.tool.flute` | E | {name} needs a V tool with its angle, and with flutes that are long enough. |
| `inlay.clear_tools.missing`, `inlay.clear_tools.shape` | E | The clearing tool is in no library, or has no flat end. |
| `inlay.overlap` | E | The {half} of {name} cuts into the {half} of {other}. |
| `inlay.detail.none` | E | Nothing is wider than the tip. |
| `inlay.detail.lost` | W | {n} places are too narrow for the tool. They are not cut. |
| `inlay.detail.joined` | W | {n} pairs of edges are closer together than the tip is wide. |
| `inlay.detail.shallow` | W | {n} of {all} shapes do not reach the full depth. |
| `inlay.detail.sharp` | W | {n} of {all} shapes have no flat face on the plug. |
| `inlay.straight.reach` | E | A corner of {name} cannot be cut by both tools. |
| `inlay.missing` | E | The inlay is not in the project. |
| `inlay.fit.stale` | E | Simulate both halves first. |
| `sim.part.none` | N | There is no model to compare with. Cuts that are too deep in the drawing are not found. |

Codes of today that stay as they are: `model.pick.unproven`, `model.pick.moved`, `model.reimport.unmatched`, `cam.geometry.chain_self_intersects`, `chains_cross`, `chains_near`, `chains_touch`, `chains_double`, `cam.pocket_2d.region.open`, `cam.engrave.flat_area` (only when no tool clears the flat area). The messages about chains get a button to the repair.

`cam.sheet.below_limit` looks at the calculated path and the shape of the tool, so it also finds the tip of a drill or a V tool. It is tested once more before posting, for all toolpaths of the Setup.

## 8. Fonts and licences

| Need | Choice | Licence | In `Cargo.lock` now |
|---|---|---|---|
| Read outlines of TTF and OTF | `skrifa` 0.44.0 (with `read-fonts`, `font-types`) | MIT OR Apache-2.0 | yes, through `epaint` |
| Place letters: kerning, ligatures, scripts | `harfrust` 0.12.0 | MIT | yes, through `epaint` |
| Text from right to left | `unicode-bidi` 0.3.18 | MIT OR Apache-2.0 | no |
| Find the fonts of the computer | `fontdb` 0.24.0, or own search | MIT | no |

- `deny.toml` allows all these licences. `skrifa`, `read-fonts` and `harfrust` forbid unsafe code in their source. Use the versions that `egui` brings, so that there is one copy of each.
- `fontdb` pulls in more crates, which were not checked. The need is small: read the font folders of each system, and the names with `skrifa`. Start with own code; take `fontdb` if a system is hard. `fontique` 0.14.0 (Apache-2.0 OR MIT) was looked at too; it does much more than is needed.
- A new line in `Cargo.lock` means new `packaging/flatpak/cargo-sources.json`. Inside the Flatpak sandbox the fonts of the system may be at another place. This was not verified.
- A font file is input from strangers. `fluut-art` gets a fuzz target `font`. Limits: 64 MB a file, 10,000 letters in a text, 100,000 points in a letter.
- **Single-line font.** The program brings one of its own, drawn for FluutCAM under the licence of the project: basic Latin, digits, signs and the accents of western Europe. It is a text file with `path` lines as in 3.3. Users can add files in that format. No other format is read at first.
- **Kept in the project:** family, style, hash, and the outlines and widths of the letters in use. Never the font file, its tables or letters that are not used (question 4).
- Tests need a font. It must have a licence that `deny.toml` allows (OFL-1.1 is there), and its notice goes with the other notices.

## 9. Order of work

### 9.1 The issues

Size: S up to two days for one person, M up to a week, L more. "Files" names the places where two branches would meet.

| Issue | Size | Needs | Crates and files |
|---|---|---|---|
| #136 Sheet | L | – | `fluut-model` project.rs, setup.rs, validate.rs; `fluut-core` frame.rs, session.rs, ops.rs; `fluut-cam` (depth check); `fluut-post` job.rs; `fluut-app` vm/setup, ribbon.rs |
| #137 Placed files | L | #136 | `fluut-io-2d`; `fluut-topo` wire.rs (attributes); `fluut-model` new artwork.rs, edit.rs, picks.rs; `fluut-core` store.rs, graph.rs, prints.rs, reimport.rs |
| #138 2D view | L | #136; #137 for handles | `fluut-app` viewport/, new vm/draw, ui/draw, vm/mod.rs |
| #139 Shapes | M | #137, #138 | `fluut-art` shapes; `fluut-app` draw |
| #140 Text | L | #137; #138 for the window | `fluut-art` font, text; fuzz |
| #141 Edit, combine, check | L | #137; #138 for points | `fluut-art` combine, check, repair; `fluut-cam` region.rs |
| #142 Align, copies, groups | M | #139 | `fluut-art` copies; `fluut-model` artwork.rs; `fluut-app` draw |
| #143 Rules | M | #137 | `fluut-model` params (`Sel`), template.rs; `fluut-core`; inspector |
| #144 Several tools | L | #136 | `fluut-model` params; `fluut-core` new plan.rs, graph.rs; `fluut-cam` strategy pocket_2d; tree.rs, timeline.rs |
| #145 Profiles | M | #136 | `fluut-cam` strategy contour_2d; `fluut-model` params; handles |
| #146 V-carving | M | #144 | `fluut-cam` strategy engrave, region/medial.rs |
| #147 V inlay | L | #137, #146 | `fluut-model` inlay; `fluut-core` plan.rs; `fluut-cam`; `fluut-sim` (heights) |
| #148 Straight inlay | M | #144, #145, #147 for the object and Show fit | the same |
| #149 Whole | M | all above | `fluut-app` guide.rs; docs; samples |
| #150, #151 | L each | #149 | decided when they start |

### 9.2 What can run at the same time

| Step | Branch A | Branch B |
|---|---|---|
| 1 | #136 | `fluut-art`: fonts and letters without the window (first half of #140) |
| 2 | #137 | #145 (`contour_2d`) |
| 3 | #138 | #144 (plans, `pocket_2d`) |
| 4 | #139, then #142 | #146, then #147 |
| 5 | #141 | #143, then #148 |
| 6 | second half of #140 (window) | #149 starts |

- `fluut-art` is a new crate. Until step 2 it touches nothing but `Cargo.toml`, `layers.toml` and the lock file.
- Files that almost every branch touches: `vm/ribbon.rs`, `edit.rs`, `project.rs` and the texts of the window. #136 should put the Draw commands in a file of their own (`vm/ribbon/draw.rs`), and
  #137 all artwork edits in `edit/artwork.rs`. Then two branches meet only in the lists.
- #144 and #137 both change `graph.rs`. Merge #137 before #144 starts.
- The check of #141 is the repair for a stopped toolpath. If users meet this often after step 2, do Check drawing and Join shapes first, before #139.

### 9.3 Room for later

- Nesting and more sheets: placements are in the Setup, so a program can write them.
- Two sides: a Sheet based on another, with `flip = "x"` or `"y"`.
- Tiles: a part of the post, over the finished toolpaths.
- Artwork round a cylinder: a placement in a rotary Setup with X and angle.

### 9.4 Issue texts and spec that should change

| Text | Change |
|---|---|
| #134, #136, #146 | #129 and #133 are closed. They are no longer waited for. |
| #136 | A depth below the allowed one is an error, not a warning. No default depth. Remove `region`, which limits nothing today. |
| #137 | Say that only drawings get new body ids. No PDF or EPS. Hidden *in the file*. |
| #139 | Formulas are calculated once, as in all fields. An anchor follows the sheet. |
| #142, #143 | Selection by rule and the check box "Also on the copies" both change `Sel`: do them in one design of the field. |
| #144 | Any raster angle and allowance on the wall exist. New are the list, the wall pass and the message about what is left. |
| #147 | Drive the plug by the artwork at depth Dp − g. Add the ridge pass. Drop **Fit**. |
| #148 | Outside corners by the pocket tool, inside corners by the insert tool; not the larger one for all. |
| #151 | "Drill from artwork" is mostly there; what is left is a rule for circles by size. |
| Spec | 02 §2.1, §2.6 (#136, #137); 03 §3.1, §3.5, §3.9 (#136, #137), §3.10 (#144); 04 §4.8, §4.13 (#144 to #148); 08 §8.3–8.5, §8.8, §8.10 (#138, #149); 09 §9.4 (#137) |

## 10. Decisions of the maintainer

Asked and answered on 2026-12-24.

1. **May a new Sheet let the tool cut into the table?** No. The default is 0. The user types the depth once per Sheet, and a template can keep it.
2. **Must the user type the depth of each new toolpath on a Sheet?** Yes, except for cutting out.
3. **Can the setting "Fit" of the V inlay be dropped?** Yes. The glue gap is the only number.
4. **May a project file hold the outlines of the letters that are used?** Yes, next to the text itself. Where the font is on the computer, the text can be edited. Where it is not, editing is disabled and the saved outlines are used.
5. **Is a new ribbon tab "Draw" between Setup and Toolpaths right?** Yes.
6. **Do the 2D parts go out in each beta as they are finished?** Yes, from step 2, when a drawing can be placed and cut.
7. **Is artwork round a cylinder left for later?** Yes. The file format has room for it.

## 11. Tests

- **File:** each new table is read, written and read again without a change. Text, paths and numbers come back exactly. Unknown keys and forbidden keys give the named message.
- **Out of date:** a table of every input (place, setting, glyph, rule, source, tool, sheet size) against each toolpath: changed or not changed. A toolpath that wrongly stays current is the worst error of this design. This test comes before the change in `graph.rs`.
- **Never another curve:** random edits, deletions and re-imports of drawings and text. After each, a pick is the same curve by place and size, or the toolpath has an error.
- **Sheet:** random depths, thicknesses and tools. No program that is posted goes below the sheet more than `cut_through`, measured on the posted G-code.
- **Plans:** the G-code of a plan is the same as that of its parts made by hand.
- **V-carve floor:** no point of an end mill is nearer to the shape than d·tan α at the floor.
- **Inlay:** for random shapes, tips and angles, the plug is inside the pocket at each depth within the tolerance. With a pointed tool, the walls touch. Compare the regions, not the simulation.
- **Straight inlay:** both tools reach all of S′; insert plus allowance equals pocket.
- **Text:** accents, a ligature, one script that is not Latin, letters that overlap. A project opens and posts the same without the font. Fuzz `font`.
- **Repair:** safe repairs change no curve by more than the limit that they name.
- **Window:** each command of 5.3 is in ribbon, menu, inspector and palette as the table says; the defaults have no shortcut twice. Goals of 5.1 for 5,000 curves are measured.

## 12. Challenges

- **CH-29: hash by toolpath for artwork** (3.7). The Setup hash is a simple rule that cannot miss anything. The new rule is finer and can. Status: done in #137 (3.11). The table test came first.
- Answered in #146: a round tip was **not** treated. The corner radius of a V tool was read from the library and then ignored, in the depth and in the hash. A tip with the radius b is wider than the pointed tool that was assumed by up to b·(1 − sin α)/cos α on each side, at every depth below the tip: 0.29 mm for b = 0.5 mm on a tool of 60 degrees. `engrave` and `chamfer_2d` now refuse such a tool (4.5).
- Not verified, to be checked by the issue: the time and memory of a large `curves` artwork in the project file and the undo list (#141); font folders in the Flatpak sandbox and the crates that `fontdb` needs (#140); font licences (question 4).
- Answered in #144: the stock left over is **not** exact enough for the size in the message `cam.pocket_2d.left`. Along every wall it keeps slivers of up to the tolerance, and their area adds up: in pockets with 40 mm between the walls and a tolerance of 0.01 mm it gave 1.5 to 2.7 mm² too much, 7 % at large corners and up to 82 % at small ones. The region worked out from the curves was at most 0.6 % off the size by hand, r²·(cot(θ/2) − (π − θ)/2) for a corner θ and a tool radius r, for corners from 35 to 145 degrees. So the message uses the region, and the stock left over only to drop places that are cut already.
