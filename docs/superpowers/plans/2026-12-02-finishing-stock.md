# Finishing toolpaths update the in-process stock: implementation plan

**Goal:** Every toolpath that cuts takes its material out of the in-process stock, so the next
toolpath in the Setup and the next Setup see it (issue #47, D08 §7, CH-14). That includes the 3-D
finishing types and every rotary type. The holder and shank check (#46) then trims at the stock
too (`TRIM_STOCK`), counting the toolpath's own earlier passes.

**Representation.** The layered regions of `LayeredStock` stay as they are: exact 2-D regions per
level, updated by the 2-D and roughing types, read by rest roughing. Beside them each stock gets a
**top map** (`stock/map.rs`): a grid that holds, per cell, a height above which there is no
material.

- *Planar* stock: Z over XY cells. *Cylindrical* (rotary) stock: the radius over (X, θ) cells,
  θ the part angle that A turns to the top (the convention of the cylindrical layers).
- Cells are square, at least 0.2 mm, sized so a map has at most about a million cells, with one
  cell of margin round the stock. Values are `f32`, rounded up.
- **Never below the material.** A cut lowers a cell only to a height that one real tool position
  clears over the whole cell: for a straight piece of a move, the position nearest the cell's
  centre (or the lower end), at the distance of the cell's farthest corner, with the radius and
  the distance widened by the chord tolerance for arcs. A cell is lowered only where the whole
  cell lies inside the tool's footprint. The tool profile is an upper bound of the true one
  (flat, ball and bull exact; V, taper and drill as cones). Rotary positions are sampled along each
  move at most half a cell apart; a cell is lowered to the radius from which every point of the
  cell, out to its current radius, lies inside the tool. Rapids do not cut.
- A max pyramid over the cells answers "the highest material within r of p" in about
  O(r / cell) and lets the holder check skip blocks below the part.
- The simulation's tri-dexel stock (fluut-sim) is not reused: fluut-cam cannot depend on
  fluut-sim (same layer), the strategies only need tops and regions, and a tri-dexel update per
  toolpath costs far more than a 2-D grid.

**Queries.** Every query takes the lower of the layers and the map:

- `top_near`, `top_along` (links, rapid floors): the smaller of the two answers, which is never
  below the material (the highest material under a disc is at most either bound).
- `at`, `above`, `between`, `windows` (rest roughing): the layer regions minus the cells cleared
  to the level (a region traced from the cell mask, grown past the stock edge so no edge
  coincides).
- Carried stock (D08 §7): at the same angle the map is kept. At another angle the layers are
  first reduced by the map (`baked`, extra levels every 1 mm where the map is lower), then
  re-sliced as today; the child gets its own map, built from the parent map turned into its
  frame (each parent column, or each rotary wedge, turned and clipped to each child column). A
  rotary parent's map is baked into the revolved layers the same way.

**Who updates.** All types except `manual_nc` lower the map (`updates_stock`); the 2-D and
roughing types also cut the layers, as today (`updates_layers`). The session feeds the stock with
every such toolpath while a later toolpath, or a child Setup, reads it.

**Who reads.** A toolpath depends on the in-process stock when its type reads it (rest, links) or
its tool has a part the holder check avoids (flute length, wider shank, holder). The result cache
key then includes the earlier stock-updating toolpaths of the Setup and of its `from_previous`
ancestors (graph and session share one rule), so an edit of an earlier toolpath recalculates the
later ones. Rotary types get the cylindrical stock for the check.

**A toolpath's own earlier passes.** Included, for the holder check only. The model check runs as
today, in parallel over the passes. The stock check then walks the passes in order with a working
copy of the map: each pass (split into pieces of at most 20 mm of cutting) is checked against the
map left by the pieces before it, trimmed, and its kept cutting moves are carved into the map.
Without its own passes a toolpath would see its own cleared material as uncut, and a roughing or
waterline toolpath would trim every level below the first. Within one piece the stock is the
stock before the piece; the tool's own cut never reaches above the tip of its profile, so this
only matters where a holder passes over material the same piece cut a moment earlier. The
strategies themselves still see the stock at the toolpath's start (rest roughing tracks its own
levels as today).

**`TRIM_STOCK`.** On. Places that meet the stock are trimmed and linked round like places that
meet the model; the warning names the model, the stock, or both. The kept-moves wording and its
caveat go.

**Progress and Cancel.** Carving runs in the session after each toolpath (cached or not) and in
the check; the check looks for a cancel at every piece as before.

**Tests first.**

- `stock/map` unit tests: carving a flat line, a ball pass, an arc, a plunge, a cycle never takes
  away material outside the tool (dense check against the exact tool volume), and lowers cells
  inside it; `top_near` against a brute force; `cleared` region; turned maps against a brute
  force; rotary carving and the machine-frame query.
- `LayeredStock`: combined `top_near`, `above` after a map cut; `reframed` with a map.
- `fluut-cam/tests/holder.rs`: update the stock tests (trimmed now), add a waterline/pocket whose
  holder passes over its own earlier levels (kept), and the rotary short holder (trimmed at the
  uncut cylinder, kept after a rotary rough).
- `fluut-core/tests`: two finishing toolpaths where the second sees the first's result (its rapids
  stop lower, less feed in air); a rotary Setup's second toolpath sees the first's cut (holder
  kept); an indexed Setup after a rotary one starts below the stock cylinder where the rotary
  finishing cut; an edit of the first finishing toolpath recalculates the second; cancel still
  works.

**Docs:** D08 §7 and §8.2, CH-14 (resolved), D15/D15b "updates stock" tables, Known-Limits,
Calculate-and-Simulate, Toolpath-Types where it says finishing does not update the stock, UAT-TP
43, 45, 46 updated and new UAT cases.

**Timing:** sample projects (release build, best of 3) before and after, and the dense dome
parallel (0.1 mm stepover, 0.005 mm tolerance) with and without a short holder; carving time
alone.
