# D08 — Toolpath Framework (`fluut-cam`, `fluut-path`)

Implements: [S 03 §3.4, §3.10], [S 04 §4.1, §4.3, §4.12], OQ-05, OQ-06, OQ-11. Depends on:
`fluut-geom`, `fluut-topo`, `fluut-path`, `cavalier_contours`, `rayon`.

The framework turns a resolved toolpath definition into a `ToolpathResult`. Strategies (D09)
supply only their drive pattern and a few hooks; region building, CL computation, fitting,
collision trimming, linking and feeds are shared.

## 1. Strategy interface

```rust
pub trait ToolpathType: Send + Sync {
    fn id(&self) -> ToolpathTypeId;
    fn role(&self) -> Role;                                  // Rough | Finish | Hole | Utility
    fn allowed_setups(&self) -> &'static [SetupKind];        // from ToolpathTypeId, in one place
    fn fields(&self) -> &'static [FieldMeta];                // D06 §3.3
    fn validate(&self, p: &ResolvedParams, cx: &ValidateCx) -> Vec<Diagnostic>;
    fn generate(&self, input: &StrategyInput, cx: &JobContext) -> Result<ToolpathResult, CamError>;
}

pub struct StrategyInput {
    pub frame: Arc<SetupGeometry>,       // bodies in work frame W + BVH (D03 §4.3)
    pub faces: FaceSets,                 // drive, check, excluded → QueryGeometry (D07 §2)
    pub tool: ToolAssembly,              // D07 §1
    pub params: ResolvedParams,          // all groups, defaults applied
    pub tol: Tol,                        // machining tolerance from params, model tol from bodies
    pub region: Region2,                 // §3, already built
    pub heights: ResolvedHeights,        // absolute Z (or radii in rotary Setups)
    pub stock_in: Option<Arc<LayeredStock>>, // in-process stock before this toolpath (§7)
    pub setup_kind: SetupKind,
}
```

Most strategies implement `generate` by composing the stages below:

```
region (§3) → drive pattern (strategy) → CL along drive curves (§4) → collision trim (§4.4)
           → fit segments (§5) → order and link (§8) → feeds (§9) → result + stats
```

## 2. Result types (`fluut-path`)

```rust
pub struct ToolpathResult {
    pub passes: Vec<Pass>,               // in machining order, links included as Link passes
    pub stats: PathStats,                // cut length, rapid length, min/max per axis, est. time (D11)
    pub stock_out: Option<Arc<LayeredStock>>,   // for rest machining downstream (§7)
    pub fingerprint: Blake3Hash,
}

pub struct Pass { pub kind: PassKind, pub segments: Vec<Segment> }   // Cut | Lead | Link | Ramp | Retract

pub enum Segment {
    Line   { a: AxisPos, b: AxisPos, m: MotionInfo },
    Arc    { a: AxisPos, b: AxisPos, centre: Point3, normal: UnitVec3, sweep: f64, m: MotionInfo },
    Helix  { a: AxisPos, b: AxisPos, centre: Point3, normal: UnitVec3, sweep: f64, m: MotionInfo },
    Rotary { a: AxisPos, b: AxisPos, radius: f64, m: MotionInfo },            // S 04 §4.7.5
    Spline { a: AxisPos, b: AxisPos, curve: Arc<BSplineCurve3>, m: MotionInfo }, // not emitted in v1
    Cycle  { at: AxisPos, cycle: CycleParams, m: MotionInfo },                 // drilling (S 03 §3.4)
    Marker { kind: MarkerKind },          // manual_nc: stop, optional stop, comment, dwell, pass-through
}

pub struct AxisPos { pub xyz: Point3, pub a: Option<f64>, pub b: Option<f64> }
pub struct MotionInfo { pub motion: Motion, pub feed: FeedRef, pub tol: f32, pub face: Option<PersistId> }
```

Invariants (checked in debug builds and tests): consecutive segments share `b == a` bitwise
[S 03 §3.4]; no NaN; arc `|a−centre| = |b−centre|` within 1e-9 relative.

## 3. Region building [S 04 §4.12.2]

All 2-D region work uses one arc-aware library (OQ-06: `cavalier_contours`), wrapped as:

```rust
pub struct Region2 { pub loops: Vec<Loop2> }    // outer CCW, holes CW; lines and arcs only
pub struct Loop2 { pub segs: Vec<Seg2>, pub source: Vec<SourceRef> }   // per segment: exact source curve

impl Region2 {
    pub fn offset(&self, d: f64) -> Region2;
    pub fn union(&self, o: &Region2) -> Region2;
    pub fn intersect(&self, o: &Region2) -> Region2;
    pub fn subtract(&self, o: &Region2) -> Region2;
    pub fn contains(&self, p: Point2) -> Inside;
    pub fn support(&self, dir: Vec2) -> (f64, f64);      // exact min/max of p·dir (pass layout)
    pub fn clip_line(&self, line: Line2) -> Vec<Interval>;   // exact intervals, refined (§3.1)
}
```

Region for a toolpath:

```
R  = machining box (Setup region, lines)
R ∩= drive-face outline (D03 §5.3), if drive faces are selected
R ∩= boundary curve, offset per tool containment (inside / centre / outside)
R  = R offset by border settings
→ tool-centre region: offset by −tool radius where the strategy keeps the tool inside
```

### 3.1 Exactness of B-spline boundaries

`cavalier_contours` works on lines and arcs. B-spline boundary curves are biarc-fitted
(D02 §7) within `tol.machining / 4`. Every `Seg2` keeps a `SourceRef` to its exact curve and
parameter range. When a pass is clipped at a biarc segment, the clip point is refined by Newton
on the exact source curve (after any offset, using the exact offset point `C(t) + d·n(t)`), so
the endpoint satisfies [S 04 §4.12.1]. See CH-13.

## 4. CL computation along drive curves

### 4.1 Drive curves

A strategy produces drive curves in the region: 2-D lines, arcs, spirals, or 3-D curves (rotary
lines, waterline contours). Each has exact start and end parameters (from region clipping).

### 4.2 Adaptive sampling [S 04 §4.3.2]

```
sample(curve, t0, t1):
    c0 = drop(curve(t0)), c1 = drop(curve(t1))         (D07)
    stack = [(t0,c0,t1,c1)]
    while stack:
        (ta,ca,tb,cb) = pop
        if ca.on ≠ cb.on and both are real contacts:     // contact changed
            (tm, cm) = transition(...)                    (D07 §5, exact)
            emit split at tm; push both halves; continue
        tm = (ta+tb)/2; cm = drop(curve(tm))
        if deviation(cm, chord(ca,cb)) > tol/2 or |tb−ta| > max_step: push halves
        else accept chord
```

- `max_step` bounds sample spacing so features smaller than the spacing are not jumped over:
  `max_step = min(tool radius / 2, region feature size)`.
- Points come out in curve order with exact first, last and transition points.
- *As built (2026-11-11,* [adaptive sampling](../plan/2026-11-11-adaptive-sampling.md)*):* the chord
  test is `tol/4`, not `tol/2`, and the samples are merged within `tol/4`; the middle drop of an
  accepted chord is kept as a check the merge must hold (not a vertex); on a curved drive the check is the drop at the chord's own
  middle (both sides) plus the drive's sagitta.
- *Crease checks (2026-11-11,* [crease checks](../plan/2026-11-11-crease-checks.md)*):* every drop
  also gives the CL's gradient (from its contact), and a cut chord longer than `tol/4` is split when
  the gradients at its ends and middle bound the CL's distance from it above `tol/2` (the tent of
  the end tangents when the CL bends one way, half the larger tangent offset for an S of two
  creases): the creases of flat and bull CLs that the middle drop cannot see. With the merge's
  `tol/4`, the output is within `3/4·tol` of the CL wherever the CL between two drops bends one way
  or is such an S; more creases between two drops, and drops that miss a contact, are not covered.

### 4.3 Direct emission [S 04 §4.3.1]

Before sampling, a strategy may ask `direct(curve, face)`: if the drive curve is a line or arc,
the whole curve lies over a single analytic face (checked by drops at both ends and one middle
point, plus a no-other-candidate bound check from the BVH), and the face/tool/curve combination
is in the closed-form table, the CL curve is produced directly as a line, arc or rotary segment.

### 4.4 Collision trimming [S 04 §4.14]

For each accepted sample, `collides` (D07 §6) is evaluated for each non-cutting part. Changes
of the predicate between neighbouring samples are bisected to `tol.solver`. Colliding intervals
are removed from the pass, recorded as `Diagnostic { code: "cam.collision.trimmed", location }`
with the minimum stick-out that would clear (max over the zone of required part bottom height).

*As built (2026-12-01, #46):* one framework step after every type (D07 §6 as built), so 2-D, 3-D,
indexed and rotary types are covered without changes to the strategies. Cut, lead and ramp passes
keep their clear pieces; arcs, helices and splines that are cut become lines within their
tolerance. A link or retract that collides is left out whole. Wherever the moves no longer join,
the tool retracts to the toolpath's own top (its clearance, or clearance radius), moves across
(turning A in a rotary Setup) and plunges at the plunge feed; straight up and down is clear where
its ends are. One warning `cam.collision.trimmed` per part (holder; flute or shank) gives the
number of places, the length of cutting moves left out, the first place, and the stick-out (holder)
or flute length that would clear every place, rounded up to 0.1 mm. Where a quarter or more of the
cutting is left out, `cam.collision.mostly_left_out` comes first, with the share and what to do
(#268); when that is in more than 1000 places too, every gap is crossed at the toolpath's top, as
such a toolpath is of no use and the lowest way over each gap takes long to find. When the check runs, the type's
progress fills 90 % of the bar and the check the rest. Viewport markers for the zones are not built.
The parts are checked against the Setup's stock too (D07 §6 as built): the toolpath's in-process
stock where it is given one (a child Setup's carried stock), else the stock box, or in a rotary
Setup the stock cylinder. Body stock counts as its box. The in-process stock is the one D08 §7
keeps; since #47 every toolpath that cuts takes material out of it, 3-D finishing and rotary types
too.

*Stock trims (2026-12-02, #47).* The stock now trims like the model (`collision::TRIM_STOCK` is
true). The model is checked first, in parallel over the passes. The stock is then checked in order,
a piece of at most 20 mm of cutting at a time, each piece against a working copy of the stock's top
map (§7) into which the kept moves of the pieces before it have been carved: the toolpath's own
earlier passes count, so a roughing or waterline toolpath does not see its own upper levels as
uncut. The warning names the model, the stock, or both. With `TRIM_STOCK` false the stock places
keep their moves and are only reported.

*Contact and entry (2026-12-31, #248).* The cutter above its flutes is as wide as the cut, so it
touches every wall that the upper levels made. The top map cannot tell that from entry, since a
cell counts as cut only when all of it is. For this part a second answer decides where the map says
that there may be stock (`collision/contact.rs`): from the toolpath's own cuts as lines and arcs.
A column is free when a chain of cuts takes it away from the part's bottom up to the top of the
stock, each cut only as high as its flutes reach. The proof is in the module's text. So contact to
0.02 mm is allowed at each level and does not add up over the levels: a cell that a cut reaches
only with what is above its flutes, in the outer 0.02 mm, stays as it is in the map too
(`Profile::flutes`). The map is still the first answer and the only one for the holder and a wider
shank. In a rotary Setup only a move the same way again, at the same A, is proved free. The flute
length in the warning is worked out with the same cuts, those left out included, so it is the length
of one step where one step is what is missing. Simulate probes this part 0.02 mm slimmer too
(`fluut_path::FLUTE_GAP`).

*Bridges at the lowest safe height (2026-12-03, #92).* A gap is no longer crossed at the
toolpath's top. The tool lifts to the lowest tip height from which every non-cutting part and the
cutter itself (0.02 mm narrower, its own flat, ball or bull shape; other shapes as a cylinder)
clear the model and the stock along the straight move across, plus the toolpath's
`safety_distance`, and never below either end; the top stays the fallback. Planar model: a branch
and bound along the move, the primitive boxes bounding each piece and drops at most 0.2 mm apart,
each part widened from ρ to √(ρ² + 0.2²) so the drops at the ends of a piece cover every position
between them (a ball or bull by its corner, about the same centre). The stock: a copy of the top
map the check started from, into which the builder carves every kept pass before each bridge, with
the in-process layers sampled 0.04 mm apart. Rotary: the move turns A, so the model's largest
primitive-box radius and the stock map's largest radius near the move's X range count. After the
move across the tool rapids down to `safety_distance` above the highest model and stock within its
radius at the re-entry point (but not above the type's highest plunge start, and never below that
material), then plunges. The rotary types have no such highest start since #217: they rapid down to
`safety_distance` above what is left at each place, so the bridges do too, also at the first entry.
The model's share is worked out in parallel before the builder runs; the stock's in order.

*Rotary bridges over round faces (2026-12-10, #97).* The rotary model's share no longer takes the
largest primitive-box radius at every A (a round face's box reaches √2 times its radius). The
query's primitives are covered by pieces (`collision/radii.rs`): faces about the rotary axis
(cylinder, cone, sphere, torus, circle edges, coaxial surfaces of revolution) by their meridian in
the (X, radius) half plane and their angle range, exact over any X range; everything else by a
few points whose hull, grown by a known amount, holds the piece (line ends, three points round an
arc of at most 90°, Bézier points of B-spline pieces, corners of analytic cells with the bilinear
interpolation bound, boxes where the drop query itself has nothing better), each made to within
0.01 mm. Plane faces count by their trim loops and edges: within an X slab a plane region's
highest point at any A is on its boundary. A piece counts only while the move is within a part's
radius of its X range, at the A of that stretch of the move; the height `y·sin A + z·cos A` is
linear, so a hull's bound is exact. Moves that turn A while moving along X are searched by branch
and bound down to 0.2 mm (and 0.2 mm of arc at the model's largest radius). The tool's Y offset is
not used (a point beside a part counts as under it), and the stock counts at every angle; #104
(below) changed both.

*The check's bound from the same pieces (2026-12-17, #105).* The rotary collision check's first
bound ([`World::clear`]) is [`Radii::need`] over the parts, as the bridges use: the model at its
true radius near the move and only at the A angles the move turns through, within 0.01 mm. It
replaces the per-X-bin primitive-box radii, which counted every angle and a round face's box
(√2 times its radius). On the shaft and holder cases the trimmed moves and times are unchanged
within noise; the turned frames of the drops still decide where a move is trimmed, safe by up to
0.05 mm.

*Rotary bridges beside a feature (2026-12-22, #104).* A part of the tool is a cylinder, so on a
bridge a point meets it only while it is within the part's radius ρ along X *and* along Y: at a
distance d along X, within √(ρ² − d²) of the tool's axis along Y. What is outside that band at the A
the move has there no longer lifts the bridge, for the cutter, the shank and the holder each by its
own width (`Radii::need_in_band`). Over a stretch of the move the band and the A range are intervals
that hold every position of the stretch, so nothing that comes under the tool between two angles is
missed. A piece of the model counts at the least of three bounds: its sector of angles cut to the
band, its hull cut to the slab along X and the band at the middle A (grown by the most the rest of
the A range moves it), and the bound of #97. So a bridge only gets lower, and one over a feature that
is under the tool stays as it was. The search refines moves along Y too, down to 0.2 mm.

The boundary of a plane face is no longer enough: in a slab and a band the highest point can be at a
corner of the two, in the middle of the face. The face's inside counts as trapezoids that tile the
region of its trim loops (up to 16384 for one face, else 256 strips that cover it), grown by the trim
chord of 0.001 mm.

The stock is clipped in the same way (`TopMap::top_in_band`): each cell of the map counts at its
radius, at the A the move turns through and in the band. It has to be, for the stock always reaches
at least as far out as the model: with it at every angle no bridge of the test part came down. Its bound
takes the ranges of X, Y and A of the whole move, whichever of them go together, so it holds on a
machine whose rapids do not move the axes in step.

A move that turns A by a half turn or more keeps the bounds of before, with the stock at every angle:
some controllers can turn a rapid the shorter way round (Mach3 and UCCNC settings, D18), through
angles the bridge does not have. The check's first bound (#105) is unchanged, so the same moves are
trimmed. The module notes of `collision/radii.rs` have the whole argument, and random tests hold both
bounds against dense samples of the model and the stock. On a 3 mm fin 30 mm out on a Ø16 bar, with
the holder of a 5 mm stick-out (Ø20), the bridge past the fin at A 40° goes from radius 24.9 to 10.3.

## 5. Segment fitting [S 04 §4.3.3]

Input: CL point sequence with flags (exact endpoints, transitions). Output: segments within
`tol/2` of the samples, with exact points kept as segment ends.

```
i = 0
while i < n:
    j = longest k such that points i..k lie within tol/2 of chord(i,k)   (exponential + binary search)
    k = longest such that points i..k lie within tol/2 of a circle through i, mid, k
        and the arc plane is allowed (XY/XZ/YZ, or any if the post allows; D10 decides later)
    choose the longer of line/arc (arc must cover ≥ 4 points and sweep < 359°)
    helix: if arc test fails only by a linear axial term, fit helix
    never cross a point flagged exact-transition unless both sides belong to the same primitive
    emit segment; i = end
```

Tangent continuity [S 04 §4.3.3]: when two consecutive fitted pieces meet with a tangent change
below 0.5° and the underlying samples are smooth, the junction is adjusted (biarc join) within
the tolerance budget, so controllers do not decelerate.

## 6. Pass layout [S 04 §4.12.4]

```rust
pub fn layout(region: &Region2, dir: Vec2, stepover: f64, mode: PassLayout) -> Vec<f64>;
```

```
(a, b) = region.support(normal(dir))                 // exact extent across passes
W = b − a
even:            n = ceil(W / s);  return [a + i·W/n for i in 0..=n]
fixed_from_edge: return [a + i·s for i in 0..=floor(W/s)] + [b] if not already included
```

The same function lays out Z levels (with the exact flat-face heights inserted, then each gap
filled evenly so no gap exceeds step-down) and rotary X positions.

## 7. In-process stock (OQ-11, OQ-15)

```rust
pub struct LayeredStock {
    pub kind: StockFrame,                       // Planar (Z levels) | Cylindrical (radii, unrolled)
    pub levels: BTreeMap<OrdF64, Region2>,      // material remaining at each level
    pub top: f64,                               // stock top (or outer radius)
}

impl LayeredStock {
    pub fn initial(stock: &StockSpec, levels: &[f64]) -> Self;
    pub fn ensure_level(&mut self, z: f64);               // insert a level, cloning the next level above
    pub fn remove_swept(&mut self, z: f64, swept: &Region2);
    pub fn remaining(&self, z: f64) -> &Region2;
    pub fn reframed(&self, turn: f64) -> Self;   // carry into a child Setup turned about X (S 03 §3.9.6)
    pub fn revolved(pieces: &[(f64, f64, f64)]) -> Self;   // planar slices of a solid of revolution
    pub fn top_near(&self, p: Point2, r: f64) -> Option<f64>;   // highest material within r of p
}
```

- Roughing and 2-D toolpaths update the stock: at each level, swept region = union over passes
  at or above that level of (pass centre-line region offset by tool radius at that height).
  A cut at level z also clears every level between z and the level above it.
- **Top map (2026-12-02, #47, CH-14).** Beside its layers each stock has a `TopMap`
  (`stock/map.rs`): per grid cell, a height above which the cell holds no material: Z over XY for
  planar stock, the radius over (X, θ) for a rotary Setup's (θ the part angle A turns to the
  top). Every type that cuts lowers it (`updates_stock`: all but `manual_nc`), 3-D finishing and
  rotary types too; the 2-D and roughing types also cut the layers (`updates_layers`). Cells are
  square, at least 0.2 mm, at most about a million per map, with 1.5 cells of margin round the
  stock. A straight piece of a cutting move lowers a cell only where the whole cell lies in the
  tool's footprint, to the height one real tool position clears over the whole cell (the
  position nearest the cell's centre, or the piece's lower end, at the distance of the cell's
  farthest corner, widened by the chord tolerance for arcs); the profile is an upper bound of the
  tool's (flat, ball and bull exact; V, taper and drill as cones). Pieces that join end to end
  with a turn of less than a right angle carve past the joint only by `reach · sin(turn)` and a
  cell's diagonal, so a path of short pieces does not carve its many round ends again; leaving a
  cell to the neighbour only ever leaves more material. Planar carving runs in parallel bands of
  rows. Rotary moves along X at one A, or round A at one X, are carved whole (each cell from the
  position of the run nearest its middle); other rotary positions are sampled at most half a cell
  apart; a cell is lowered to the radius from which every point of it, out to its current radius,
  lies inside the tool. Values are `f32` rounded up, so the map never lies below
  the material. A max pyramid answers the highest material within a radius of a point or a
  segment, and in a rotary Setup within a radius of a vertical line at any A.
- Queries take the lower of the layers and the map: `top_near` and `top_along` (links, rapid
  floors, the holder check) the smaller answer; `at`, `above`, `between` and `windows` (rest
  roughing) the layer regions without the cells the map has cleared to the level (traced from the
  cell mask; the outer ring of cells is left out, so no edge lies on the stock's), opened by half a
  cell in planar stock so that the cells' staircase along a finishing cut is not rest material.
- The simulation's tri-dexel stock is not reused: fluut-cam cannot depend on fluut-sim (same
  layer), the strategies need tops and regions only, and a 2-D grid costs far less to update.
- Rest roughing: at each level, the region to clear = `remaining(z) ∩ machinable(z)`.
  `remaining` is read from `rest_level(z, tol) = z + 2·tol` (2026-12-10, #55): material less
  than twice the tolerance above a level is not rest, as `rest_material` drops slivers that
  narrow beside a wall. For both, `tol` is `LayeredStock::rest_tolerance`: the largest of the
  toolpath's own machining tolerance and those of every stock-updating toolpath that shaped the
  stock, which `shaped_to` records and `reframed` carries into a child Setup (2026-12-19).
  `rotary_rough` does not use it: the radii its earlier layers leave are exact. A swept region is the tool radius less the tolerance, so a
  wall an earlier toolpath cut lies up to a tolerance past the tool; turned a quarter into a
  child Setup it is a floor, and without the margin the child's level on that face would see
  that sliver and cut a pass over the whole face.
- Reframing for an indexed child at a different angle: the parent stock is converted to a 3-D
  solid approximation (prisms between levels), rotated, and re-sliced at the child's levels.
  This is exact for prism stacks and conservative (keeps material) elsewhere (CH-15). Since #47
  the layers are first cut by the map (`baked`: each slab without the cells cleared to its floor),
  and the child gets the parent's map turned into its frame (`TopMap::turned`): each parent column
  (from the stock bottom to its top), or each rotary wedge (as a quadrilateral round it), is turned
  and clipped to each child column, which takes the highest corner of the clipped polygon. At the
  same angle the map is kept as it is.

**Carried stock (2026-11-01).** A `from_previous` child shares its parent's rotary axis and
zero (S 03 §3.9.4), so its W is the parent's turned about X by the difference of their index
angles (a rotary or three-axis Setup counts as 0°). The child starts from the parent's stock
after the parent's last enabled stock-updating toolpath:
- same angle: unchanged; a half turn: exact (slab (z₀, z₁] becomes [−z₁, −z₀), mirrored in Y);
- a quarter turn (2026-12-10, #55): child slabs at most 1 mm † high; for each child slab and parent
  slab, the parent region is cut to the Y range of the YZ points that turn into the child slab,
  and each outer loop of the cut gives a box (its X range by the turned Y range). Holes are
  ignored, so the result always holds the parent's material. The child's slabs also end at the
  turned height of every straight edge along X of the parent's (baked) regions at least 0.5 mm
  long (the longest first, at most four per millimetre of height). At a quarter turn a parent
  slab turns into a prism along the child's Y, so a child slab between two such heights holds
  exactly the X range of the parent's material: walls along X that the 2-D and roughing types
  cut are exact floors of the child, and a level on them has no material above it. Sloped and
  curved walls stay conservative within a slab, and walls known only to the map (finishing) to
  a cell. A loop of the cut with no height in Y is an edge of the cut, not material, and gives no
  box;
- other angles, and a planar child of a cylindrical (rotary) parent (2026-12-22, #106): not
  re-sliced, see below;
- a rotary child of a rotary parent: unchanged;
- a planar parent under a rotary child: the child's own cylinder.

An indexed Setup with cylinder stock starts from `revolved` slices of its cylinder.

**Stock turned by any angle (2026-12-22, #106).** Layers are thin along Z only, so a turned slope is
a staircase in them. The child therefore keeps the stock each earlier Setup left (its layers and its
map) in that Setup's own frame, with the turn from there, and answers a query for the heights
(lo, hi] from them (`stock::prism`). Its own layers are a block round the material, less its own
cuts, so slabs lie only at the levels it cuts.
- X is cut into strips: the columns of the map, and at every straight wall across X at least 0.5 mm
  long (the longest 512). In a strip a slab covers the ranges of Y its region has at **any** X of the
  strip; each range, cut down to the map's cells, is a rectangle of YZ. A rotary Setup gives wedges
  round the axis, one per cell of its radius map, no higher than its layers.
- Each rectangle is turned, clipped to lo ≤ z ≤ hi, and gives its exact range of Y. The union over
  the rectangles is what one Setup left; the ranges of the Setups are intersected, in slices at most
  0.5 mm † high, because all of them hold the material.
- *Safe side.* Every step rounds outward (strips, arcs by 0.0075 mm, ends of ranges to 1/8192 mm), so
  the answer holds all the material of each Setup's stock. A point of it lies within one strip, at
  most a cell of the map, along X of a point of that stock. Each stock is turned once from its own
  frame, so this does not grow with the number of Setups.
- The child's map is the highest corner of the clipped rectangles over each cell, the least over the
  Setups. Rapids and holder checks read it as before. The cells the map clears are taken out of a
  region only when the child itself has carved its map.
- Setups that cut nothing are left out of the chain. A child that comes back to a quarter turn from
  the only Setup that cut is re-sliced from it, so 45° and 45° again is exactly the quarter turn.

**Turning between Setups (2026-11-02).** A turn of A swings everything on the table about the
axis, so a clearance plane above the stock top is not enough: the stock's corners rise above it.
Every rotary and indexed Setup has a **turn radius**, the largest distance from the axis of its
stock (the block at A = 0, or the cylinder) and its bodies' box. The in-process stock is never
larger than the stock, so it lies inside that cylinder at any moment, and so does the volume any
turn sweeps. The **turn clearance** is the turn radius + the clearance offset (the plane's
`offset`, else 10 mm), as the clearance plane keeps the offset above the stock top. Before A
turns at a Setup start (an indexed Setup, or a rotary one after another Setup) the post raises
the tool to the larger turn clearance of that Setup and the one before it (spec 05 §5.6). The
zero lies on the axis, so Z alone is the height above it, and a tool pointing up from a tip at
that height has all of its assembly outside the cylinder, wherever it is in X and Y. The
retract is in the post, not in the results: the toolpaths and their cache keys do not depend on
the next Setup. The machine's Z travel limits the spindle gauge line, not the tip (spec 02
§2.3, 2026-11-03): when the turn height + the gauge length of the tool in the spindle
(overall length + holder length) is above the travel the post fails
(`setup.clearance.index_travel`); with no `centre.z` in the machine this is not checked (#215). The axis is the first one parallel to X, as for the toolpaths, the
simulation and the post, wherever the machine file lists it (`Machine::turning_axis`, #164). Fixtures that turn with A (spec 03 §3.9.8: chuck, tailstock, clamps, vises) count in the turn radius
over the X range the tools of the Setup reach: the stock's range widened by the largest cutter
radius (`SetupFrame::turn_radius_reaching`). The session passes that reach; the frame's own
`turn_radius` uses the stock's range alone. A fixture beyond the range, or smaller than the part,
changes nothing. In
a rotary Setup A turns on rapids at the clearance cylinder, which the post cannot change, so a
clearance cylinder not larger than the turn radius is refused (`setup.clearance.index_unsafe`).
A fixture that does not turn (`turns = false`) is not in the turn radius; the turn clearance is the
offset above its top where that is higher.

**Moves between cuts over the fixtures (2026-12-23, #129).** Code: `fluut-core`, `fixture::clear`, a
pass over the finished result of any toolpath type in any Setup kind, so that no strategy knows of
fixtures. The result it changes is the one that is cached, simulated and posted.
- *Raised.* Rapids, retracts and stay-down links that go sideways. Those that follow each other are
  one way. When the tool (cutter, shank from the flute length up, holder) would meet a fixture on it,
  the whole way is made at one height, the toolpath's `safety_distance` above every fixture under it,
  between a move straight up and one straight down. X, Y and A stay as they are and Z only grows, so
  what was clear of the model and the stock still is.
- *How near.* A rapid keeps the safety distance beside a fixture too. A link follows the wall that was
  just cut, so it is raised only when it would meet the fixture. It comes down at the rapid rate to
  the safety distance above the stock top, and at the plunge feed from there.
- *Ends.* A toolpath starts and ends at least the safety distance above the highest fixture of the
  Setup: what comes before and after it goes from there. Where the toolpath's clearance height is not
  above the fixtures that stand still, the user gets the warning `cam.fixture.clearance`. It is no
  error, since the toolpath is safe.
- *Kept.* Cuts, ramps, leads, plunges and drilling cycles. `fixture::check` (D11 §5) then goes over
  the result, and a hit is the warning `cam.fixture.cut`. It is a warning here because a post refuses
  a project with errors and the check errs towards a hit; Simulate reports the same hit as an error.
- *Shapes.* A fixture counts as an upright block: its box, or for one that turns about the axis in a
  rotary Setup, its largest radius to both sides and up at every A.

**From one Setup to the next (2026-12-23, #158).** Code: `fluut-core`, `session::table`
(`Table::approaches`), and `fluut-post`, `Approach`. A toolpath starts and ends above the fixtures of
its own Setup only, and the straight way between two Setups could pass through a fixture of either.
- *What is on the table.* The fixtures of the Setup and of every Setup before it since the last stop,
  and always those of the Setup just before.
- *Over.* With T the highest top of these, and s the `safety_distance` of the first toolpath, the way
  changes when the end before, the start after or the turn height is below T + s. The tool then rises
  to the highest of the three and T + s before anything else (a tool change, a turn), goes across at
  that height, and comes straight down. After a tool change, a manual NC item or in a new file it
  first goes to that height again: the operator may have moved it. A fixture that turns with A counts by its largest radius where
  it turns under the tool, else by its top at the angle it stands at.
- *Top.* With another work offset no height of the one Setup is known in the other (unless both have
  the same rotary axis, where Z is the height above it): `G53` to the top of the travel, before the
  offset changes.
- *Else* the program does not change, nor in a program with no fixtures.
- *No stop is added.* A stop is for the user to place: it may not be needed, and one that nobody
  expects holds up a program that was meant to run on. `setup.fixtures.change` says when one is missing.
  Where the part must be held another way the program cannot be right without one, so the post is
  refused (`setup.part.turned`, #168). An optional stop or another work offset does not count.
- *Test.* Programs of random clamps are read back from their text, and the tool is placed every
  0.05 mm from the last move of the one Setup to the first cut of the next.

**Against the travel of the machine (2026-12-23, #163).** Code: `fluut-core`, `session::travel`,
after the approaches are known. `travel` limits the gauge line (spec 02 §2.3); the gauge line is
above the tip by what the tool sticks out, more than 0 and at most `overall_length` + holder; the
place of the work zero is not known, but for Y and Z of a rotary or indexed Setup, each where the
machine gives it in the axis's `centre`.
- *The position of the axis (#215).* Y and Z are known or unknown one by one: each is measured by
  itself and serves one check, so a user with a measured Z need not invent a Y. X, along the axis,
  serves none. Unknown: `setup.travel.span` and `setup.travel.zero` as for any Setup, and no other
  message. Known: `setup.travel.outside`, `setup.travel.stickout` and
  `setup.clearance.index_travel`, each naming the field and the machine that gave the number.
  `Machine::resolve` drops a position that comes from another layer than a later `travel`. The
  position goes into no result, cache key or program.
- *Errors, only what nothing can put right.* `setup.travel.span`: in one Setup, the Z of one tool
  (results with their arcs and cycles, the turn height, the approach, `[ZH]` where the post writes
  it) or the X or Y of all tools further apart than the travel. `setup.travel.outside`: about the
  axis, Y outside; the tip alone above the Z travel; the gauge line below it with the whole length
  out; a `G53` park position outside X or Y. `setup.travel.angle`: an index angle beyond
  `limits_deg`.
- *Warnings.* `setup.travel.zero`: the Setups of one work offset take more than half of the Z travel
  or 90 % of X or Y; it gives the range the machine position may read at the work zero, which holds
  for any tool length. `setup.travel.stickout`: about the axis, a height that depends on how far the
  tool sticks out. Warnings also go on a calculation, which is what the window shows.
- *Across Setups* of one offset there is no error: the operator may set the zero again between them.
- *No travel* for an axis: nothing is checked for it, and one warning, `setup.travel.missing`, names the
  machine and the axes (#179). `setup.travel.limits_missing` does so for a turning axis that is not
  continuous and has no limits, when a rotary or an indexed Setup uses it (#199).

## 7.1 Machinable region at a level

`machinable(z)` = region where the tool can reach depth z without gouging = complement of
(section of the bodies at z offset by tool radius + stock_to_leave). Uses D03 §5.1 sections
(with CH-03 handling of flats).

## 8. Ordering and linking

### 8.1 Ordering

- Within a level or a set of parallel passes: strategy decides (zig-zag, one-way, climb).
- Across regions: nearest-neighbour from the current end point, then 2-opt improvement bounded
  to 50 ms per toolpath.
- Levels: top to bottom by default; `order = by_area` finishes each area through all levels
  first [S 04 §4.13.7].

### 8.2 Links

For each gap between consecutive cut passes:

```
if retract policy allows staying down and the straight link at max(end z, start z) is clear:
    // clear = drop along the link segment never exceeds link height (sampled + bound check),
    //         and holder check passes, and (roughing) the link does not cut uncut stock
    link = feed move along the straight line (or smooth S-link if transitions = smooth)
elif minimum retract: retract to (highest drop along the link) + safety distance, move, plunge
else: retract to retract height (or clearance if crossing Setup clearance), rapid, descend
```

Rapids are checked against model and stock with the full tool assembly; if blocked, raised to
clearance [S 04 §4.14].

M3 (2-D types, before the S2 drop queries): "clear" means the link stays inside the
tool-centre region of the same area and level; `minimum` stays down only for links up to one
tool diameter (D15 §2.6), and its retract height is `min(retract, max(stock top, top) +
safety_distance)`, the material bound standing in for the drops along the link. Every
toolpath starts above its first entry at its `clearance` height and ends there.

M3 `parallel` (with the S2 drop queries): a link stays down and follows the surface (drops
along it) when the policy allows it (`stay_down`, or `minimum` up to one tool diameter), the
straight link lies in the region and every point of it would be cut. Otherwise the tool lifts
to `safety_distance` above a conservative bound of the geometry under the link (the highest
primitive box within the tool radius), capped at `retract` for `minimum`. It then rapids down to the feed
height, or to `safety_distance` above the entry when the link is already below the feed
height, and plunges. Leads are in the vertical plane of the pass, tangent to it in 3-D, and dropped if
drops along them show a gouge.

**Rapid floor (2026-11-01, simulation findings).** A rapid on the way down to an entry stops at
`max(feed, material top + safety_distance)`; below that the tool feeds (`Plunge`). The material
top is the stock top, or `top` when that is higher. A toolpath whose `top` is below the stock
top (a floor pass, a hole under an unmachined counterbore) cannot tell, without the in-process
stock, whether an earlier toolpath cleared the material above `top`, so the safe choice is to
feed through it. The drill's R plane takes the same floor, since canned cycles rapid to it, and
so does `bore`'s approach. Toolpaths whose `top` is the stock top are unchanged. The
in-process stock lowers the floor where it is known to be clear (below). The 3-D
finishing linker (`follow.rs`) takes the same floor ([waterline plan](../plan/2026-11-01-waterline-robust.md)):
its lifts between runs go at least `safety_distance` above the material top, and its descents
stop there and plunge.

**Rapid floor from the in-process stock (2026-11-01).** The 2-D types, `optimised_load_3d`,
`pocket_3d`, `drill` and `bore` get the in-process stock (`links_over_stock`). A rapid down to
an entry at p then stops at `max(feed, top_near(p, R) + safety_distance)`: the key of the
highest slab whose material comes within the tool radius R of p, or the feed height when none
does. Material in a slab lies at or below its key, and the stock never holds less than the real
material, so the tool keeps `safety_distance` above everything under it. The floor is never
higher than the plain one. The drill's R plane and `bore`'s approach use it per hole; moves
between holes at the R plane still check against the stock top. The result hash of these types
includes the earlier stock-updating toolpaths of the Setup and of its `from_previous` ancestors.

**Finishing links at a level (2026-12-23, #155).** `contour` and `steep_and_shallow` stay down
between passes only where drops along the straight link, close enough together that nothing deeper
than tol/4 fits between them, all stay below the level, and the link crosses no outline (D09 §4.4).

**Finishing links over the stock (2026-11-03).** The 3-D finishing types (`parallel`, `contour`,
`horizontal`, `spiral`, `scallop`, `steep_and_shallow`) get the in-process stock too
(`links_over_stock`; their result hash includes the earlier stock-updating toolpaths, as above). The
surface-following linker (`follow.rs`) then takes the material top of a link from the stock: a lift
between runs goes `safety_distance` above the highest slab with material within the tool radius of
the straight link from the end of one run to the start of the next (`LayeredStock::top_along`), as
well as above the geometry bound. The segment is sampled at most half a radius apart, and each
sample looks a little further out than the radius, so the floor is never lower than the exact one.
This covers the rapid across and the lift and descent at its ends, which stay inside the swept
stadium. The rapid down to an entry stops at the same floor as above (`stock_rapid_floor`, shared
with `link.rs`). Neither is higher than without the stock, and where the tool meets no material
the lift is the geometry bound + `safety_distance`. `full` retracts do not change, and nothing changes
without the in-process stock.

**2-D lifts over the stock (2026-11-03).** The 2-D linker (`link.rs`: every type that links with
`link_over`, so `horizontal` and the roughers too) lifts the same way. With planar in-process
stock, a `minimum` or `stay_down` lift for the link from the end of one pass to the next entry
goes to `max(feed, top_along(end, entry, R) + safety_distance)` (the feed height when the tool
meets no material), never above the lift without the stock (`min(retract, material top +
safety_distance)`) and never below the pass Z. `full` retracts, stay-down links that stay in
the region and the case without stock are unchanged. The formula is shared with the rapid floor
(`stock_lift_height`, `stock_rapid_floor` in `link.rs`).

**Optimised-load links (2026-11-01).** The straight entry move of an optimised-load pass, its sliver moves
and the safe regions its stay-down links use are kept inside the tool-centre region; the shrunk
cleared region alone can reach across an island.

**Rotary links over what is left (#217).** The rotary types take their lifts and their rapids down
from the bounds of the collision bridges (§4), with the cutter at its full width: D09 §5.6.

### 8.3 Leads and ramps

- Lead-in/out: tangent arc of the given radius in the plane of the pass (or vertical arc for
  3-D finishing), checked for gouge; shortened, turned or dropped if it gouges (diagnostic).
  Vertical leads are checked by drops along them and dropped (`cam.<type>.lead.dropped`).
- **Leads in the plane of the pass** (`leads.rs`, #132). Until 2026-12-23 they were not checked at
  all, for any type. Each lead now has to pass two checks, within half the machining tolerance:
  - *From above:* the tool centre stays in the region the strategy cleared or may clear at that
    level (`pocket_2d`, `optimised_load_2d`, `horizontal`, `pocket_3d`, `optimised_load_3d`, and
    `face` with a boundary), or as far from every selected curve as the pass is from its own
    (`contour_2d`, `chamfer_2d`, a boss of `bore`, and `trace` with a side offset: #187). The distance to a region or a curve changes by
    no more than the way along the lead, so steps as long as the room left check every point. A
    lead starts on the right side of a curve and cannot get behind it without coming too near.
  - *Against the model:* drops of the tool along the lead, for the types that only know what was
    picked: `contour_2d`, `trace`, `chamfer_2d`, `face`, `bore`. The lead may go no further down
    into the model than the pass does where it joins it, since these types can cut the model on
    purpose. A V tool counts as a stack of discs that holds the cone.
  - A lead of an optimised-load pass also stays in what is cleared already, since the tool
    goes down at its start without a ramp. A contour's leads keep off its tabs.
  - A lead that does not fit is tried at 1/2 and 1/4 of its size, then turned about the point where
    it joins the pass by 30°, 60° and 90° towards the side the tool is on (in a corner only a
    turned one fits), at the same three sizes, and then left out. `cam.linking.lead.changed` and
    `cam.linking.lead.dropped` count them. The entry (ramp, helix or plunge), the lift after a
    lead-out and stay-down links start from the lead that was made.
  - With `control` compensation the path is not the way of the tool: the check follows the tool
    as the control moves it aside along the straight part of the lead-in, and beside the
    lead-out to its end and from there back to the programmed point. An arc stays wider than the
    tool. The control moves the tool aside on a straight move only, so both leads must have one
    (D15 §3.2, `param.contour_2d.compensation.lead`). Without a lead the tool would go down on the edge, so where none
    fits the toolpath is refused (`cam.linking.lead.compensation`). A ramp comes before the
    control moves the tool aside, so it falls back to a plunge at the start of the lead-in. A pass
    that the holder check (§4.4) would cut up is refused (`cam.collision.compensation`).
  - The stock after a level counts the passes only, not the leads: never less than what is left.
- Ramps for entries into stock (roughing): helix (preferred; radius from param, clipped to the
  region), zig-zag along the first pass, profile ramp along the region boundary, or plunge.
  Ramp angle from linking group.

## 9. Feeds and motions

Each segment gets `Motion` (Rapid, Cut, Plunge, Ramp, LeadIn, LeadOut, Link, Retract) and a
`FeedRef` (symbolic: cut, plunge, ramp, lead_in, lead_out, transition). Numeric feeds are
resolved at post time from the tool group, so a feed change does not need recalculation.
Plunge feed applies to moves whose tool-axis component is downward and exceeds 45° from the
horizontal.

## 10. Parallelism and determinism

Passes (or levels) are independent until ordering: computed with `rayon` `par_iter`, collected
in index order. Ordering and linking are sequential. Branch-and-bound order ties are broken by
primitive index. Same inputs → identical result (D01 §6).

## 11. Tests

- Pass endpoint test [S 04 §4.12.7 (1)]: every pass endpoint lies on a region boundary, a
  contact transition, or a collision trim point, within `tol.solver`.
- Stepover test [S 04 §4.12.7 (2)].
- Translation invariance [S 04 §4.12.7 (3)] for every v1 strategy.
- Fitting: random smooth curves; max deviation ≤ tol/2 with the sampled points; fitted count
  near the minimum (within 20 % of an optimal dynamic-programming fit on small cases).
- Gouge check: dense sampling of the final segments against D07 drop (no point below τ − tol).
- Links: synthetic parts with walls; stay-down links never cross geometry or uncut stock.

## 12. Challenges

- CH-13 B-spline boundaries through a lines-and-arcs offset library (deferred).
- CH-14 3-D finishing toolpaths do not update in-process stock (resolved by the top map, #47).
- CH-15 Reframing layered stock between indexed Setups (conservative reframe; quarter turns
  exact at walls along X since #55; other angles from the turned layers since #106).
