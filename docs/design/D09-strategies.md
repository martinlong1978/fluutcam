# D09 — v1 Strategy Designs (`fluut-cam::strategies`)

Implements: [S 04 §4.4–4.8, §4.13] for the 22 v1 types (OQ-17). Builds on D07 (queries) and
D08 (framework). For each type: drive pattern, special rules, parameters beyond
[S 04 §4.13.7], and risks.

Notation: R = tool radius, s = stepover, Δz = step-down, `region` = tool-centre region from
D08 §3, `layout` = D08 §6, `sample` = D08 §4.2, `fit` = D08 §5, `link` = D08 §8.

## 1. Type registry

```rust
pub fn registry -> &'static [&'static dyn ToolpathType] { &[
    &Face, &OptimisedLoad2d, &Pocket2d, &Contour2d, &Trace, &Engrave, &Chamfer2d, &Bore,   // 2D
    &Drill,                                                                            // holes
    &OptimisedLoad3d, &Pocket3d, &Parallel, &Contour, &Horizontal, &Spiral,                 // 3D
    &Scallop, &SteepAndShallow,
    &RotaryRough, &RotaryAlongX, &RotaryAroundA, &RotarySpiral,                        // rotary
    &ManualNc,                                                                         // utility
]}
```

## 2. 2-D types

2-D types work on `Region2` built from selected curves (WireBody), B-rep edges, or planar faces
(pocket floor faces give region + floor Z; walls give side boundaries). Depths: top and bottom
heights (D06 §3.1). Levels: `layout` over [bottom, top] with Δz (even mode), always including
the exact bottom.

### 2.1 `face`

```
area = stock top outline (Setup stock) offset by overlap (param) ∪ selected faces' outline
levels from stock top down to the face height (bottom), Δz, final pass at bottom
per level: zig-zag passes at `pass_angle`, layout(area, s), clip exact, extend by R beyond area
link: stay down between zig-zag passes (always clear: above the part)
```

### 2.2 `pocket_2d`

```
per level z (top → bottom):
    clear = region(z)                            (selected pocket boundary, islands as holes)
    if rest: clear ∩= stock_in.remaining(z) offset by R
    pattern offset: rings = successive inward offsets of clear by −R, −R−s, … until empty;
                    the first ring is the finishing boundary at exactly −R − stock_to_leave
    pattern raster: layout lines at pass_angle across clear; final contour pass at the boundary
    order rings inside-out (entry in the centre: ramp helix there) or outside-in (param)
stock_out = stock_in minus swept
```

Ring offsets come from `Region2::offset`; ring endpoints are not needed (closed loops), and
the boundary ring is exact (D08 §3.1). Where part of the region runs out less than a stepover
inside ring k (a thin band between a wall and an island, or the middle), the loops of the ring
at −(k + ½)·s through that part are added after ring k, so no point is more than s/2 from a
pass along the ring normals. Where rings from two boundaries merge at an angle θ, the merged
corner is up to (s/2)/sin(θ/2) from a pass; with s ≤ R that stays within R for θ ≥ 60°.

**One place after the other** (#245, `strategy/pocket_2d/order.rs`). A region that shrinks divides
into parts. The loops of one part at one offset, its outline and its holes, are a node of a tree, and
the parts that are left of it one offset further in are below it. Inside out, a loop is cut after all
that is below it, so every branch is finished before the loop that joins it to others; outside in, a
loop is cut before what is below it, then one branch after the other. A pass then has behind it at
least the passes that its own part gave it when the rings were cut offset by offset over all parts,
so it never meets more stock than those left it. The pieces of a raster line wait for the pieces of
the lines before it that a tool of this diameter touches from there, and for no others. Whatever is
free to be next, a branch, a loop of one part, a piece of a line, or in 3-D roughing (§4.1) an area
of the level, the nearest is next. The passes themselves are the same as before; only their order
and the links between them differ.

**Open edges** (#238, `floors.rs`, `strategy/open_edges.rs`; `pocket_2d`, `optimised_load_2d` and
`horizontal`, with `geometry.open_edges`). Let S be the picked floors of a step with the lower faces
picked beside them, and W what the part has above the step, seen from above.

- **W** is the section a hair above the floor together with what hangs over it (§4.1). It is asked of
  the part, not of the faces that share an edge with the floor. W only grows downwards, so one W holds
  for all levels of a step, also for a wall that begins above the floor. Files with coarse edges can
  have a gap of some hundredths of a millimetre between a floor and its wall (#243), so the sections
  0.02 mm and 0.1 mm higher are added. What lies outside picked curves is W as well.
- **Centres.** The tool is free where its centre is R + stock to leave off W. There the centres are
  those of §4.1, *Over picked faces*: first R inside S, then, only for what those leave of S, farther
  out in steps of R/4. Two steps overlap by R/8, so that a corner needs no entry of its own. A ball or
  bull tool cuts clean with its flat part or half a stepover, and that counts as its radius here.
- **Steps.** A step gets the centres of the deeper steps of its pocket too, so that the tool never
  meets more than one step down beside a floor.
- **Nothing open.** Where the free centres are those R inside the floor, the old region is used, so
  the path is the same as with closed edges to the last digit.
- **A floor that is cut deeper than it lies** (a typed Bottom) stands over its own step. It is taken out
  of W, and what the part has over the floor itself stays in W.
- **Lower faces** (`join_lower`). A picked face joins S if it does not reach above a floor and touches
  it, directly or through other lower faces. A level lower face is a floor too and has its own depth.
- **Ribs** (`ribs`). What the lower faces cover, less what the tool sweeps, W and the stock that is gone,
  can hold ribs: places where two sides that the tool made are opposite each other. A rib is longer than
  it is wide, unless it is most of its area, and its width is that of the largest circle in it. Ribs
  thinner than 0.1 mm do not count. The message has the places and the faces under the ribs, for the
  command that picks them. A level face that lies under less than half of a rib is not among them: it is
  a large neighbour at the end of the rib, and the command would clear all of it.
- **Places behind a narrow strip.** Two parts of a floor can hang together only by a strip past an open
  edge that is too narrow for the load of `optimised_load_2d`. What its search leaves behind the strip
  gets an entry of its own if it is larger than two circles of the tool (`beyond`).
- **The pass along a wall** with an allowance keeps to the parts of its way that run along W.
- If the part has no whole section at a step, all edges are closed (`cam.geometry.edges_closed`).

### 2.3 `optimised_load_2d`

Constant-engagement clearing. The highest-risk v1 algorithm (CH-16).

```
inputs: clear region C at level z, target engagement angle φ* (from optimal load: φ* = acos(1 − load/R)),
        min cutting radius ρmin
state:  cleared region K (starts as: entry helix disc, or outside region if open pocket)
loop:
    find the boundary of K inside C; pick the start point nearest the current tool position
    march the tool centre p along a path that keeps engagement φ(p) = φ* :
        φ(p) = angular extent of the tool circle at p that lies in C \ K   (exact: circle ∩ region arcs)
        direction: follow the K boundary offset; step length ≤ min(R/4, curvature limit);
        corrector: adjust the offset distance by 1-D root finding so φ = φ*
        smooth: limit path curvature to 1/ρmin
    when the path closes or reaches the C boundary: K ∪= swept(path); link (stay down if inside K)
until C \ K is empty within tol
final pass: contour of C at stock_to_leave
```

Path points are designed (not contact points), so the DC-02 requirement applies to region
limits: start/end points on the C boundary are exact, and K is updated with exact arc geometry
(no pixel grid, unlike common implementations).

**Entry, load and what is left (2026-12-24, #202).** `plan_area` took a region as open when the
part of it outside the stock was larger than tolerance × perimeter. `rest_material` shrinks the
stock by twice the tolerance, which leaves a ring of about 2 × tolerance × perimeter along every
wall, so with rest machining, and always in 3-D, every closed pocket counted as open. The search
began from a ring thinner than the tool, found no start, and only the final contour was left: a
slot of the full width. Now the geometry decides (D15b §2.2). The rules that keep the load:

- `K` starts as the part outside the stock that the whole tool can sweep, not as all of it.
- A pass is looked for where the tool stands out of `K` by half the load. It starts at the
  upstream end of that stretch of the edge, so it takes the whole stretch, and at the nearest
  place where the tool is wholly in `K`. Until then each pass began R/2 inside the material and
  went there in a straight line, at up to the full width.
- A step that would go over φ* by more than 0.25 rad ends the pass. Where there is no room for a
  step of R/4, as in a corner, steps of R/16 and R/64 are tried. Where the turn limit of
  `min_cutting_radius` would keep the tool in more than that, it turns more sharply.
- A pass that takes less than a tenth of the load on average is not made: in a channel hardly
  wider than the tool there would be thousands. A pass has at most 300 steps, because the search
  compares each step with the way of its own pass; the next pass goes on beside its end.
- What is wider than the load after the search is left: the final contour and the sliver moves
  keep off it, and so do the levels below, which would otherwise go through two steps at once.

**Levels that do not close (2026-12-24, #208).** `rough3d` left out a level whose section does
not close (#43), and the next level then cut through two steps at once, or more. `close_levels`
now puts others in its place: the nearest height above it and the nearest below it that close,
looked for up to half way to the next level. Where more than a step is still between two levels,
it adds levels that keep clear of all that the lower one keeps clear of. That region holds
everything the part has above the lower level, so it is safe at each height over it. Below the
last level that closes nothing is cut. A fine level that does not close is left out: the main
levels do not depend on it.

**Outside corners of the part (2026-12-23, #155).** The points of a pass lie in the tool-centre
region, but the straight moves between them do not have to: round an outside corner of a wall the
region's edge is an arc of the tool's radius, and a step of R/4 across it is R/128 deep (0.02 mm
for a 6 mm tool, 0.05 mm for 12 mm). A move that leaves the region by more than tol/4 now gets
points on the edge.

### 2.4 `contour_2d`

```
path = boundary curve offset by R (side = left/right; on = 0), tool compensation:
    computer: offset applied here; control: path on the curve, post emits G41/G42 (D10);
    wear: offset applied and G41/G42 emitted for wear adjustment
depths: layout(top, bottom, Δz) when multiple depths; finishing passes: offsets R + i·s_f, last at R
tabs: intervals along the path (positions as curve parameters, from param or evenly spaced);
      within a tab interval, below tab height, the path rises to tab top:
      z(t) = max(level z, tab_top) inside, with ramps at tab_angle at both ends; tab ends exact
leads: from linking group (D08 §8.3): as far from every chain as the pass, off the model and the tabs;
    control: both leads are needed, each with a straight part longer than R, and the tool must fit
    beside the path (D15 §3.2)
```

Open curves are machined end to end; closed curves start at the point nearest the previous end
(or a user-picked start point).

### 2.5 `trace`

Follows selected curves at their own Z (3-D curves) or at a set depth, with optional side offset
(2-D offset of the projected curve). Multiple depths as `contour_2d`. No region clipping beyond
the Setup box.

### 2.6 `engrave` (V-carve)

```
region = closed text/shape curves
M = medial axis of region (exact for lines and arcs: CH-17)
for each medial-axis branch with clearance radius ρ(t):
    depth(t) = min(ρ(t) / tan α, max_depth)          (α = tool half-angle)
    path point = medial point at Z = top − depth(t)
where ρ(t)/tan α > max_depth: flat area → cleared at max_depth by the end mills of `flat_tools`,
    then by the V tool as far as something is left (D19 §4.5)
corner sharpening (option): extend branches into convex corners until depth reaches top
fit: segments along branches (depth varies linearly on line bisectors, parabolic on line/arc
     bisectors → fitted within tol)
```

Built (2026-11-01, [plan](../plan/2026-11-01-medial-axis-engrave.md)):
- The axis is traced edge by edge from a seed (CH-17). Edges are exact bisectors (lines, parabolas, hyperbolas, ellipses), sampled for output within `machining_tolerance / 4` in X, Y and depth.
- Depth is (ρ − Rt) / tan α, with Rt the tip radius (D15b §2.4). Ends of corner branches shallower than the tip are dropped.
- Corner branches are cut back while the material they alone remove is thinner than the tolerance: ρ·(1 / cos(φ/2) − 1), where φ is the angle between the two feet. This drops the long branches of nearly flat corners in fitted curves.
- The exact axis reaches every convex corner. So corner sharpening applies to flat areas: it adds the branches from a flat area's edge to a convex corner.
- Step-down levels stop at the deepest point of the path. A pass that is at its full depth on one
  level is not cut again on the next ones.
- Flat areas, borders, start depths and lines (2026-12-27, #146): D19 §4.5, "As built (#146)".
- The depth follows from the clearance, so a wrong clearance would cut into the walls. After sampling, every piece of the path is checked against the boundary segments alone (`region::medial::overcut`). More than about `machining_tolerance` past the edge is the error `cam.engrave.medial_axis`, and no path.

### 2.7 `chamfer_2d`

Tool: V or chamfer cutter with half-angle α. For an edge chamfer of horizontal width w at a 45°
edge, or generally a chamfer of width w for a tool angle matching the chamfer:

```
tip depth below the top edge   d = w / tan α + tip_offset
lateral offset of tool centre  o = d · tan α − w   (positive = away from the material)
path = edge curve offset by o (side away from material), at z = top − d
```

Fails with a diagnostic if `d` exceeds the tool's flute length or `tip_offset` would put the tip
into the part below.

**The side away from the material (2027-01-01, #239, D20 §6).** With `side = auto`, the default of
closed chains, `strategy/part_side.rs` cuts the part just below the edge and looks at both sides of
every piece of the chain, 0.05 mm off it. The pieces end where the outline of that section crosses
the line of the looks, so nothing between two looks is missed. Material must be on one side, the
same one all along; else there is no path and the error names the place.

**The cone beside and above the edge.** The tip check sees only the flat of the tip, and the check
of all 2-D types (`gouge.rs`) lets a cut as wide as the chamfer pass. So the cone is held against the
part every 0.1 mm of the path as well (`part_cuts`). Above the edge, discs as wide as the tool at
each height must be clear. Below it, the height of the part is taken on a line from the edge to where
the cone is as high as the edge. What falls away from the edge at least as steeply as before is the
wall under the edge, which the chamfer itself cuts. What comes out of it again is a step or a
neighbour. A cut into it of more than 0.05 mm in height is reported, or 0.1 mm at a sharp corner,
unless the chamfer of another picked edge takes it anyway.

### 2.8 `bore`

```
hole = selected cylindrical face (axis ∥ tool axis, else error) → centre c, radius rh, top, bottom (exact)
helix radius = rh − R − stock_to_leave;  error if ≤ 0
helix from top to bottom at `pitch` per turn (HelixSegment per turn, direction = climb by default)
bottom: full circle at bottom depth; finishing pass (optional): circle at rh − R
retract along the axis from the centre
```

## 3. Holes

### 3.1 `drill`

```
holes = selected cylindrical faces (or auto: all cylinders with axis ∥ Z whose diameter matches a
        filter), grouped by coaxial stacks (counterbores): one hole = axis, top Z, bottom Z, diameter
bottom: depth to cylinder bottom; if the bottom face is a cone, depth to the cone tip optionally;
        drill point compensation: + (D/2)/tan(point_angle/2) if "to full diameter" is chosen
order: shortest path (nearest neighbour + 2-opt) starting at the point nearest the last position
emit: one Cycle segment per hole with cycle kind, retract plane, peck, dwell (D10 §5 for output)
```

Diagnostics: holes whose diameter differs from the tool diameter by more than 5 % (wrong tool),
holes not parallel to the tool axis.

## 4. 3-D types

3-D types run in `three_axis` and `indexed` Setups on drive and check faces.

### 4.1 `pocket_3d` (roughing)

```
levels = layout over [stock top, region floor]: even Δz, plus exact flat-face heights (S 04 §4.4)
per level z (top → bottom):
    M = machinable(z)  = region \ (above(bodies, z) offset by R + stock_to_leave)    (D08 §7.1)
    clear = M ∩ stock_in.remaining(z) offset by R      (rest, or full stock)
    clear with the pocket_2d pattern (offset or raster) at level z, the nearest area next
    entries: helix ramp where the clear region is not reachable from outside the stock
stock_out = stock_in minus swept
```

Flat levels use CH-03 handling: the section is taken just above the flat, so the level cuts to
the flat face's exact height without the section degenerating.

**Over picked faces** (#241, D15b §4, `strategy/over_faces.rs`). Let S be the outline of what the picked
faces cover seen from above (the outline of the faces that look up, found as that of the overhangs
below) and F(z) = M(z). The centres of a level start as F(z) ∩ (S shrunk by R), which cut nothing beside S.
While something of S that F(z) reaches is left, centres of F(z) within R of it are added, first those deepest
in S, out to R beyond it in steps of R/4. Then, from the lowest level up, a level also gets the centres
of the level below it, and the area to clear there is S and all that the tool sweeps at the levels below.
Without that a wall that begins at a lower level would send the tool out of S there, through the
steps of all the levels above. Since F only shrinks downwards, these centres are in F(z) too. Only
the material in that area makes the tool come; but the optimised load is always given all the
material in its reach, for what is not in the area stands all the same. The outlines
of the part are cut to a window round S that nothing outside can reach into.

**A level that touches the part.** At the lowest line of a channel, which is where Bottom at `selection`
is when it is picked, the plane touches a face and the section does not close. Such a level keeps clear of the
section up to a tolerance below it, which holds all that the part has above the level but for what
hangs over between the two, and that is added as always. This is done only where the section a little
above the level shows that the tool has no room there that it would lose by this; else the levels beside it are cut in its
place, with a warning (D15b §4).

**The section** of a body is put together from pieces, one per face the plane goes through. A piece ends
where the plane crosses an edge of the body, and pieces are joined by that crossing, which the faces on
both sides of the edge share, not by how near their ends are (#243, `section/join.rs`). Only ends
without such a partner are joined by distance, the nearest first, over a gap of 0.001 to 0.05 mm that
comes from how far the crossed edges stand off their faces. The tolerance that the file states counts
for no more than 0.01 mm of it: files state anything. No piece longer than the gap is left out, but
for a spur of up to 0.05 mm behind a crossing; a level that does not close is not cut, with a warning.

**above(bodies, z)** is everything the bodies have above z, seen from above, not only their
section at z or at the levels: a lip whose widest point lies between two levels would else be cut
at the lower one (#124). It is the sections at z and at the levels above, joined with the outline
of the faces above z that look down. That is all of it: from any point of a body above z, the way
straight down either stays in the body to z, so the point is in the section there, or leaves it
through a face that looks down. The union is that of polygons on a 1 nm grid with whole-number
windings (`region/cover.rs`), since the outlines of many small pieces touch and overlap in every
way. Planes are exact; curved faces are cut into cells whose distance from the face is bounded by
the second derivatives. The outline may be off by about a third of the machining tolerance in all, and
R grows by the exact bound, so the error only leaves more. Where no face reaches more than a tenth
of the machining tolerance beyond the sections, the sections are used as they are. A round edge that
runs out on a wall has the same outline as the wall, each within the tolerance, so the union is full
of slits; those up to 2 µm wide are filled. The triangles beside such a wall are so thin that the outline has a
corner every few tenths of a micrometre, so its corners are thinned out first, within a tenth of
the bound of an outline, which is added to it. The outlines between two levels do not depend on each
other and are made four at a time. Lines and arcs are then fitted to the polygons, and where
two of them would cross, the edges of the polygon stay (#237): a loop that crosses itself cannot be
grown. The tool counts
as a cylinder of radius R from its tip up, which is on the safe side for ball and bull nose tools.
What lies under an overhang is left: a 3-axis tool cannot reach it.

**Leads** stay in the area of M(z) that is being cleared (D08 §8.3, #132), so they keep out of the same
forbidden region as the passes: walls, stock to leave, check faces and what hangs over the level.

### 4.2 `optimised_load_3d` (roughing)

As `pocket_3d`, but each level is cleared with the `optimised_load_2d` algorithm (§2.3). "Fine
step-down" adds intermediate levels between main levels that only clear the stepped material left
on shallow areas (where `stock_in.remaining(z)` differs from the part section by more than the
fine step). Its leads stay in what the passes before them cleared, too.

### 4.3 `parallel`

```
dir = (cos θ, sin θ) from pass_angle
positions = layout(region, s, normal(dir), pass_layout)
    where s = stepover, or from scallop height: s = worst-case over drive faces of
          sqrt(8 h R / (1 + R κ_max))   (OQ-05; κ_max = max convex normal curvature across passes,
          computed per face analytically or by sampling B-spline curvature)
per position (parallel, rayon): line = drive line at offset; intervals = region.clip_line(line)
    per interval: sample (D08 §4.2) with drop (D07) → CL points; direct emission where possible
slope limits: drop contacts whose surface normal angle to Z is outside [min, max] are removed;
    the cut-off points are found by bisection on the contact normal angle (exact to tol.solver)
direction: zig-zag (alternate) or one-way; climb/conventional only meaningful for one-way
```

**M3 (2026-11-01).** Built as above, with these choices ([plan](../plan/2026-11-01-m3-parallel.md)):
the region is the drive faces' XY box (from their edges), limited by the boundary; the scallop
stepover uses the exact two-ball cusp on a sphere of the worst convex curvature, sampled on a
9 × 9 grid per face; the slope is that of the tool's lower surface at the contact, so edges and
vertices have one too; cut-off points (slope, `top`, check faces) are bisected to 1e-7 mm;
output is lines only, within `tol/2`. Arc fitting, contact transitions (D07 §5) and `rayon`
are left for M6.

**Threads (2026-11-11,** [plan](../plan/2026-11-11-finishing-threads.md)**).** `parallel`, `spiral`
and `scallop` sample on all `rayon` threads, with the bits of the one-thread run for any thread
count. The adaptive sampler (`follow::Sampler::samples_on`) walks the bisection tree of a chord
level by level: whether a chord is split depends only on its two ends and its middle drop, so
the chords of a level are decided in parallel and the next level is built in order; the
accepted chords' end samples, left to right, are the output, the same points as the
depth-first walk. On top: the passes of `parallel`, the stretches of the spiral and of its
`machine_corners` loops, the loops of a `scallop` pass, the pieces of a drive between corners,
and the links and leads of the linker (`Linker::link`, which only reads them in order) run in
parallel and are collected in index order. Scallop's passes stay in sequence (each step
depends on the steepest contact of the pass before). Chords of a level are sampled on the calling
thread below 8 open chords. Drives are `Sync`; there is no shared mutable state.

**Adaptive sampling (2026-11-11,** [plan](../plan/2026-11-11-adaptive-sampling.md)**).** The middle drop
of every accepted chord is kept as a check: the merge keeps the output within `tol/4` of it but never
ends a chord at it, so every drop on the drive is within `tol/4` of the output (before: only the chord
ends). On curved drives a chord is checked by the drop
at its own middle, where the tool passes, within `tol/4` on both sides (was one-sided), with the
sagitta test as before; the drop at the drive's middle is taken first unless the parent chord's
error predicts the chord passes, and is otherwise only the new end of a split. Line drives keep the
bisection's acceptance and drops. `spiral` drops 14-31 % fewer, `scallop` 13-23 %; `parallel` the
same drops. Predicted step lengths (n-ary splits, marching with a check
drop per step) were measured and lose to the bisection on free-form parts: one real middle drop per
accepted chord costs 2 drops a chord whatever the sampler, and the bisection reuses every rejected
middle as an end.

**Crease checks (2026-11-11,** [plan](../plan/2026-11-11-crease-checks.md)**).** A flat or bull tool's
CL has creases where the contact jumps, and two of them in one chord (the tool climbing onto a
plateau) can cancel at its middle drop. The sampler now also checks a cut chord against the CL's
gradients at its ends and middle (`Hit::grad`, from the contact) and splits it when they bound the
CL's distance from it above `tol/2` (D08 §4.2). Quarter points off by more than the tolerance: none
on the sculpted and analytic models (11 before), none with the ball and one into the part with the
bull on the rough tiles (836 into the part before); the flat tool's worst cut depth on the tiles
falls from 0.08-0.16 to 0.010-0.020 mm at 4 points, each a drop that misses a contact. 0-3 % more
drops on free-form parts, none on analytic ones, 5-11 % on the tiles; output identical for any
thread count; no golden G-code changed.

**Progress (#42).** `parallel` and `spiral` know the length of their passes beforehand, so the
sampler counts the length of the chords it accepts, plus a quarter of what is left of a chord each
time it splits one at or below twice the longest chord. `scallop` finds its passes one by one, so it
counts the share of the region's area that they have covered. Sampling fills 97 % of the type's bar
and linking 3 %. Reports are made under a lock, in rising order, once per thousandth of the bar at
most, and nothing the sampler decides depends on them: with 1 thread the instruction count changes
by less than 0.05 %.

### 4.4 `contour` (waterline)

```
levels: adaptive (S 04 §4.5): θ = acos((R − tol)/R) chord rule per wall slope, bounded by max Δz,
        plus exact flat-face heights
per level z (parallel):
    seeds = section(bodies, z) offset in XY by R      (exact for vertical walls; seeds otherwise)
    for each seed loop: trace the CL contour τ(x,y) = z (D07 §7):
        predictor: step along the tangent ⟂ ∇τ, length from contour curvature so chord ≤ tol/2
        corrector: Newton on τ(x,y) − z along ∇τ
        stop when back at start (closed) or at a region limit (exact clip) or slope limit
    loops nested by containment → order (outside first, or by area)
slope limits: keep only portions whose contact normal is steeper than min angle
```

On vertical cylinders, cones and tori the trace detects a single analytic contact face and
emits an arc directly (D08 §4.3).

**M6 (2026-11-01).** Built without plane sections ([plan](../plan/2026-11-01-m6-3d-finishing.md), CH-03):
- *Seeds* come from the drop function, not from sections: lines along X at most R/2 apart.
  Each line's τ profile is sampled once (chords within tol/4) and gives the crossings of
  every level.
- *Tracing* corrects along the contact direction (axis to contact, where τ rises) with a
  bracketed regula falsi to 10⁻⁷ mm, keeping the point on the τ ≤ z side. It needs no
  gradient, so cliffs (a flat tool at a wall) are traced too. Near inside corners it falls
  back to a circle search.
- *Steps* are at most R/2; a step is halved while the turn of the contact direction implies
  a sagitta over tol/4.
- *Levels* are classified at z + 10⁻⁶ mm (CH-03).
- *Cliffs.* Where τ jumps, slope and drive face come from the wall at the level (#265 below).
- *Region:* the drive box grown by R + stock + tol, limited by the boundary.
- *Links* between levels go across at the upper level, checked against that level's traced
  contours, then straight down.
- *`by_area`* joins loops at adjacent levels whose boxes overlap.
- *Not built:* arcs from single analytic contacts.

**Follow-up (2026-11-02,** [plan](../plan/2026-11-01-waterline-robust.md)**).**
- *Corrector.* Classifying drops are exact within a window of 4 max steps about the level and
  stop early beyond it. A Newton step on τ − z from the contact slope (|∇τ| = tan β along the
  contact direction) with a ±5 % bracket comes first. At a cliff, the inside contact holds the
  tip up until it leaves the footprint, so the next trial is just past that exit point.
  Regula falsi and bisection finish the bracket to 10⁻⁷ mm.
- *Predictor.* Along the arc of the last step's curvature; steps obey the chord rule ahead.
- *Seeds* are skipped when they lie on a traced segment (a contour along a seed line was
  traced twice).
- *Slivers.* A lost contour around material less than tol/4 high is dropped (CH-03).
- *Parallel.* Seed lines and levels run on `rayon`, collected in order (D01 §6).
- *Linking.* Lifts and rapids keep the rapid floor of D08 §8.2.

**Flat levels (2026-11-02,** [plan](../plan/2026-11-02-waterline-flat-levels.md)**).**
- *Flat heights* are the plane's Z of each horizontal planar face, not the top of its edges,
  which may stand up to the model tolerance above it (CH-03). `horizontal` keeps the top of
  the flat's edges, so that its wall waterline is above them.
- *Closing.* A backward trace that closes is the contour, even if the forward one stopped.
  A trace lost at both ends whose ends are within tol/4, with the gap between them outside the
  material, is closed across it. A lost trace lying on a closed contour of the same level
  (traced later from another seed) is dropped.

**Corners and gaps (2026-12-23, #155).** The set {τ > z} is a union of discs: for a flat tool of
its own radius, about every point of the part above the level. Its outline has no sharp corner on
the material side, and a cusp on the open side wherever two discs cross.
- *Corners.* The trace only looked ahead, within 75° of its direction. An inside corner of up to
  about 105° was passed, and a sharper one, where the contour turns back by more, ended the trace.
  Such cusps stand at both ends of every gap narrower than the tool. When no point is found within
  the smallest step, a line from the last point, a little to the open side of its direction, now
  meets the other wall; the open side narrows to nothing ahead, so it always does. The trace goes
  on from there with the other wall's normal.
- *Other walls.* A chord along a straight wall could step over a second wall that shuts the way
  over a short length. Each chord is now checked by drops just off the contour on the open side,
  √(2ρ·tol) apart (ρ the larger of the tool's flat radius and corner radius). Material over a
  shorter length than that is passed over, from whichever side the trace comes to it, so that all
  traces of a level agree; the tool goes at most tol/4 into it.
- *The last chord* of a loop goes to its seed, and keeps the chord rule like the others.
- *Open contours.* A contour that stops inside the region is never closed, and what uses it says
  so (`outline_lost`) with the place.
- *Twice.* A second open trace along the first, from the seed line on the region's edge, is
  dropped.
- *Slots as wide as the tool.* When a gap differs from the tool's width by less than 0.1 µm, a
  trace can still stop in it, with the warning. `horizontal` gets round it (§4.5).
- *Links at a level* (`contour`, `steep_and_shallow`) were checked against the contours only. A
  link that starts on a contour, cuts across the corner of the wall and ends on the contour again
  crosses none away from its ends. Drops along the link, as close as above, now decide.

**What the seed lines miss (2026-12-23, #161).** The seed lines are R/2 apart, and so are the
samples on them. Two things are smaller than that. A *bump* of height b over the level holds a ball
up over a disc of radius √(2Rb) only: 0.24 mm for 0.01 mm under a 6 mm ball. And a pocket hardly
wider than the tool leaves the middle of the tool very little *room*. `Waterline::seek` looks for
both after the trace, by squares that it splits in four, from the tool's diameter down.
- *Done* is a square that no contour passes through and that is known all over. It is open when
  nothing under the tool anywhere in it stands higher than the level (by the boxes of the faces). It
  is closed when a tool smaller all round by e, half the square's diagonal, is held up at its centre
  by e more than the level: that tool is inside the real one wherever the axis is in the square.
- *Bumps* are looked for down to squares that lie within the disc of a bump `tol` high, and along
  the edges of the region and the area. One lower than tol/4 is left alone. So no bump that stands
  `tol` above the level is missed.
- *Room* is looked for down to squares of `tol` between upright walls, R/32 (`horizontal`) or R/8
  (`contour`, `steep_and_shallow`) next to a known contour, and the same between slopes.
- *What is found* is a seed. The contour from it is traced like any other, and the search is done
  again until it finds nothing. A contour round some room counts only if it is whole. Where there
  is none, `horizontal` leaves the area with a bump out (`outline_lost`), and a pocket is named
  (`pocket_missed`).
- *Noise.* At the level of a flat the first contours can go round noise in the drops. Room that is
  joined to the open but for less than tol/4 is passed over.
- *Cost.* On the largest body of the test parts (663 faces, 680 × 860 × 400 mm, 6 mm tool) 14 %
  more drops for `contour` and 15 % for `horizontal`.

**Rounded edges over a wall (2026-12-31, #265).** On a body whose rounded edges run into free-form
walls, a contour of the roundings did not finish in 25 minutes. Three causes:
- *Drops.* The proof of a drop beside such a wall took up to 40 000 cells (D07 §4.5).
- *Flicker.* Faces of a real part meet within a model gap only. The rounding stood 2 to 20 µm out over
  the wall, held the tool off it, and no wall was found within a tenth of the tolerance at the level.
  The point then had the drive flag of the rounding, tens of millimetres higher. So the contour was cut
  in up to 94 pieces a level, on a wall that was not selected. The wall is now looked for within the
  tolerance and the model gap. Where it goes back at the level, as at a rounded lower edge, the flags
  are those of the lowest place above that the tool's side is at.
- *One thread, no cancel.* The exact place where a cut starts or ends takes some hundred drops. These
  were looked for one after the other, without a look for a cancel. Now they are found in parallel, with
  a step of progress a level, and every drop of the waterline looks for a cancel.

`contour` looks for room only. Its passes stay on the contours and its links are checked by drops,
so a missed bump is not cut, only left.

### 4.5 `horizontal`

```
flats = planar faces among drive faces with normal within tol.angle of +Z (exact, from B-rep)
per flat (grouped by equal height): area = face region offset by −R (tool stays on the flat),
    minus areas where the tool collides with walls (section just above the flat, offset by R)
    clear with offset pattern at z = flat height + axial stock_to_leave
```

**M6 (2026-11-01).** The walls come from the waterline just above the flat with the cutter
grown by the stock to leave, not from a section offset by R ([plan](../plan/2026-11-01-m6-3d-finishing.md)). That is exact for
sloped walls too. Raster as well as offset; the 2-D linker.

**Outlines that are not whole (2026-12-23, #155).** Where the tool may stand at a flat
(`Waterline::reach`) comes from whole contours only. One that leaves the region is carried on along
the region's boundary, with the open side on the left as for the contour, to where a contour comes
back in. One that stops inside the region is not joined to anything: every area it touches is left
out, with `cam.horizontal.outline_lost`. Each area is also checked against the samples of the seed
lines, which owe nothing to the traces: an area with material inside it is left out in the same
way.
Before that, the flat is tried again with the tool kept tol/4 and then tol/2 further off the
walls. A gap as wide as the tool to within a micron, such as a 6 mm slot for a 6 mm tool, is open
to one trace and shut to the next, and the contours then do not fit together; a little further off
there is no gap.

**Edges that do not close (2026-12-23, #161).** The edge loops of a flat are joined within the
model tolerance, or else within tol/4. A loop that does not close even so may be the foot of an
island. The flat is then left out with `cam.horizontal.flat_open`; `pocket_2d`,
`optimised_load_2d` and `face` stop with `cam.geometry.face_open`. The border of a mesh region is
treated the same.

**Open edges (2027-01-01, #238).** With `geometry.open_edges` the centres may go past the edge of a
flat as §2.2 has it, inside what the waterline leaves free. The flat stays as it was where that cannot
be worked out. A rib is reported only when the stock that earlier toolpaths left is known, as this type
comes after roughing.

### 4.6 `spiral`

```
centre = param point, or centroid of region
r_max  = max distance from centre to region boundary (exact support)
drive  = Archimedean spiral r = s·φ/2π from 0 to r_max, as a G1 biarc chain within tol/4
         (designed pattern: approximation error is pattern, not part geometry)
clip spiral by region exactly (arc ∩ region boundary); sample CL along each kept piece
machine_corners: after the spiral, a contour pass along the region boundary to clear corners
direction: inside-out or outside-in
```

**M6 (2026-11-01).** The spiral is evaluated exactly rather than as a biarc chain, since the
output is lines through CL points ([plan](../plan/2026-11-01-m6-3d-finishing.md)). The region is the drive box (the silhouette,
D03 §5.3, is still owed). For curved drives the sampler also checks the drop at each chord's
middle.

### 4.7 `scallop`

Passes at a constant 3-D stepover, from the outline of the picked faces inwards over the
surface (#268, #49).

```
surface  = the tool-centre (CL) surface where the tool touches a picked face within the slope
           limits, the boundary and the heights, with its upright parts
pass 0   = the line where that surface ends
pass k+1 = the places, not yet passed, whose distance in space to pass k is the stepover s
until nothing is left; then one more pass where a place is farther than 0.55 s from all of them
continuous option: end each ring one step early and go on to the next along the surface
```

The outline belongs to the CL surface, not to the faces: it is the last place from which the tool
still touches a picked face, and not only an edge that the face shares with one that is not
picked. So a closed band of rounded edges gets closed rings, a pick of one face stays on that
face, and a wall is followed down to `bottom`. Without picks the faces are all faces of the
bodies, and the tool centre stays over them. The tool touches a face from up to its radius
beside it, so the outline of the passes is that much larger than the faces seen from above. A
boundary limits it.

**The surface as a mesh** (`skin.rs`). The height of a drop has one value over a point of the XY
plane, so passes that are laid out in XY cannot be spaced on a wall. The CL surface is made into
triangles whose sides are about as long on a wall as on a flat:

- A drop at each point of a square grid, cell `e = min(s / 2.2, r / 8)`, at most 8 million points.
- A cell side that rises by more than 1.5 `e` gets corners at each `e` of height. Where the drop
  jumps, the corners are beside the cliff, and what the tool touches there is asked as in
  `contour` (§4.4).
- The place where the cut ends is found to half the tolerance on each side between a corner that
  is cut and one that is not.

**The passes on the mesh** (`rings.rs`). The distance from each corner to the last pass is exact
and taken as linear along the sides. The next pass is a level line of it, so it is closed where
the surface is, it splits where two parts of it meet, and its number does not depend on the
slope. Two passes that meet have up to 2 `s` between them. A line along the middle, the places
whose nearest points of the passes are on two sides, is added where it is farther than 0.55 `s`
from all passes. A short one, as in a corner of the rings, is a way out and back of the pass next
to it, so the tool stays down.

**The path** (`Skin::trace`). The mesh only says where a pass goes. Each point is moved along the
normal of the mesh onto the true CL surface. A chord is kept when drops along it, close enough to
see every corner of the part, find it within a quarter of the tolerance of that surface, upright
parts included, and when the slopes of the surface at them leave no room for a crease between
them; else it is halved. Thus no error of the mesh can become a gouge.

**What it holds.**

- Neighbouring passes are `s` apart within about 3 %, on a flat as on a wall. No place of the cut
  is farther than about 0.7 `s` from a pass (0.55 `s` but in the corners of rings).
- The length of the passes is about the area of the CL surface divided by `s`, and up to half the
  length of the outline more.
- The distance is between places of the tool tip. The CL surface is larger than the part where
  the part is convex and smaller where it is concave. So the ridges between passes are a little
  lower on a rounded edge than on a flat, and a little higher in a hollow.
- A part of the cut that is narrower than a cell, or whose outline is shorter than `s` / 2, may
  get no pass.

**Before (M6, 2026-11-01).** Each pass was the box round the picked faces, offset inwards in XY
by `s`·cos θ, θ the steepest contact on it. One steep place slowed all passes down, up to ten
times, and the box cut a band of edges into thousands of pieces.

### 4.8 `steep_and_shallow`

```
classify drive-face area by slope: steep if contact normal angle to Z ≥ threshold, else shallow
    (per face for analytic faces with constant slope; by sampling + bisection for others);
    shallow region in XY = projection of shallow parts, unioned, offset by `overlap`
steep part: contour (§4.4) restricted to steep areas (slope limit = threshold)
shallow part: parallel (§4.3) restricted to the shallow region, or scallop (§4.7) up to the
              threshold
order: steep first by default (param)
```

With the pattern `scallop` the shallow part is §4.7 with the threshold as its upper slope limit.
Its outline is the threshold curve itself, moved outwards along the surface by `overlap`
(#268). What follows is for the pattern `parallel`.

**M6 (2026-11-01).** The shallow region is not traced as an iso-slope curve. It is the cut
runs of a probe `parallel` (slopes up to the threshold), widened into strips one stepover
wide, unioned and offset by `overlap`: exact along the probe passes, within the stepover
across them ([plan](../plan/2026-11-01-m6-3d-finishing.md)).

## 5. Rotary types

Run in `rotary` Setups. Work frame: rotary axis = X, tool axis = radial (D07 §2 with
**a** = (0, sin θ, cos θ)). The drive domain is the unrolled cylinder (x, θ).

### 5.1 `rotary_rough`

```
radii = layout over [stock radius, min part radius in region] with radial Δr, plus exact radii of
        coaxial cylindrical faces (S 04 §4.7.3, like flat-face heights)
per radius r:
    section = section_cylinder(bodies, r) (D03 §5.2), unrolled to (x, r·θ)
    M = region (x range × full θ) \ (section offset by R + stock_to_leave, in unrolled coordinates)
        — offset in unrolled space is exact only for small R/r; see CH-19
    clear M with passes along X (θ steps) or around A (x steps), stepover s converted to Δθ = s/r
stock: cylindrical LayeredStock updated per radius
order the sweeps of the layer, then cut them
```

**Order of a layer** (`rotary/order.rs`, #217). The sweeps of a layer are a fixed set: each at one X,
over a range of A. Only their order, the end they start from (with `zigzag`), and the whole turns
added to A are chosen. The way between two sweeps is `hypot(ΔX, r·ΔA)`. The shortest of these is
taken:

- always the nearest sweep that is left. This cuts one side of the part along X before the other;
- X after X from the first, at each X the nearest sweep;
- with `zigzag`, X after X from the last.

The last two are shorter where the nearest one leaves some sweeps behind. With one sense, a sweep
waits for those at a lower X that are closer than the tool's diameter and share an angle with it:
the uncut material must stay on the same side of the tool, or climb cutting would turn into
conventional cutting.

The whole turns: with one sense, on an axis that is `continuous` and has no `unwind`, the nearest
ones, without a limit. Else the nearest ones that keep the sweep within `limits_deg`, or within
±360° on an axis without limits. Where none fits, the sweep stays as it is and `param.rotary.limits`
says so.

### 5.2 `rotary_along_x`

```
θ positions = layout over [0, 2π) (or θ range) with Δθ = s / r_max (or from scallop height)
per θ: drive line along X between region x limits; radial drop sampling → CL points (x, θ, r)
emit Rotary-frame Line segments (X and Z vary, A fixed per pass)
```

### 5.3 `rotary_around_a`

```
x positions = layout over region x range with s (or from scallop height)
per x: drive = full circle θ ∈ [0, 2π); radial drop sampling;
       if the contact stays on one coaxial face: single RotarySegment (S 04 §4.7.3)
       else: CL points (θ, r) fitted to Rotary segments with linear r interpolation within tol
link between rings: step in X at the current θ (stay down) or helical transition (param)
```

### 5.4 `rotary_spiral`

```
drive = helix in (x, θ): x = x0 + p·θ/(2π), p = advance per revolution (s or from scallop)
radial drop sampling along the helix;
coaxial cylinder: whole spiral = one RotarySegment with X linear in A (S 04 §4.7.3, cone similar)
ends exact at region x limits (solve x(θ) = x_end)
```

### 5.5 Between two places (`between.rs`)

A drop is exact at one place. Between two places the path is a chord: X, A and the radius go
evenly. A probe in the middle does not show that the rest is free, so a thin fin or an edge beside
the middle was cut (#185). Now a chord is taken only with a **proof** that no point of the part
gets deeper into the tool than `safe` = 0.75 of the tolerance, anywhere on it. Without a proof the
chord is halved. The width of a feature plays no part in the proofs.

Depth is the distance from the tool's surface, with the stock to leave added to the tool. The
*core* is the tool without its outer `safe`: the chord is free when no point of the part gets into
the core.

Seen from the tool, a point of the part moves on a straight line, but for the arc of the turn: at
most `sag = far·Δ²/8` off it, where Δ is the angle of the chord and `far` the radius of the part
where the tool is. `far` comes from the boxes of the faces at every angle of the grid (`Reach`). At
both ends of the chord the point is outside the tool, since the path is nowhere below the drop
there. The tool is convex: a disc of radius `f` with all that is above it, and a ball of the corner
radius `c` rolled round that. One of these is enough:

1. **A short way.** A line of length 2e between two points outside the tool gets at most
   `c − √(c² − e²)` into it. A point deeper than that is in a ball of radius `c` within the tool, and
   the two parts of any line through it, up to the surface of that ball, have the product
   `c² − (distance to its middle)²`, more than e². Taken when this and `sag` together are at most
   `safe`. It needs no drop, and it always holds in the end for a tool with a corner.
2. **Nothing higher around.** A point that gets into the core on the chord is, at either end,
   within the radius of the core and its own way (`hypot(dx, far·Δ)`) of the tool's axis. When a flat
   tool of that radius shows nothing of the part higher than the tip plus `safe − sag` at both ends,
   the point is below the bottom of the core all the way. This is the usual case on round
   lengths, and where the highest edge is under the tool.
3. **A larger tool against the surface.** From each end to the middle of the chord: a ball with its
   middle on the normal of the contact, large enough to hold the core at every place of that half
   (its radius is worked out for the disc, the side of the tool as far as the part goes, and the
   arc). When a drop shows nothing in that ball, nothing is in the core. The ball only has to stand
   way²/2m off a surface that is flat or bulges, `m` being what it is larger by, so this holds on
   slopes with few chords. The smallest ball that leaves room is taken. Beside a wall, where the
   ball would reach below the tool, a wide flat tool does the same.

When a chord was halved as often as allowed (6 times for a grid step of A, 8 times for a step along
X) and still has no proof, the path goes over it at a radius that is proved: the drop, at the
middle, of the core made wider by all that it moves sideways, plus what its bottom tilts. Where the
drop at the middle is still off the chord, it jumps there, as beside a wall; then the whole tool is
taken instead of the core, so that the path does not cut the corner. So the path is never without a
proof; there it can leave more material than the tolerance: beside walls, and for flat tools where
the contact jumps.

The proved chords are then thinned: a point is left out when the path stays within a quarter of the
tolerance of it. Together: no deeper than the tolerance. A proved chord is also halved when the
drop at its middle is more than 0.75 of the tolerance off it, so that it does not leave too much.

**The way to the next ring** (`ring_link = "step"`) goes along X at one angle and one radius. That
radius holds for the whole way (#186): the way is covered by pieces, and the drop of a tool that is
wider by half a piece, at its middle, is a radius at which the core is free anywhere on the piece.
Pieces are halved while that is more than half the tolerance above the highest drop found.

**`rotary_rough`** turns at one radius from grid angle to grid angle. Each step of the grid has the
radius from which it is proved to be free, by the same arguments; a sweep ends where the layer is
below that. It is worked out only as far as it matters for the layers.

**Not proved.** The proofs stand on the drops being right (D07) and on the boxes of the faces and
edges holding the part. That little material is left is not proved: a groove narrower than the step
between two places can stay unseen where both places have the same radius and nothing is higher
around them, or beside the middle of a chord. Both leave material and cut nothing.

### 5.6 Between two cuts (`RotOut::approach`, #217)

`rotary_rough`, `rotary_along_x` and the first approach of `rotary_around_a` move from one cut to
the next in the same way: up, across (X and A together), down in rapid, and a plunge. The spiral has
no way between cuts and keeps its approach.

`need(a, b)` is the lowest radius of the tip at which no part of the tool meets anything on the move
from `a` to `b`. It comes from the bounds of the collision bridges (D08 §4), with one change: the
cutter has its full width, not 0.02 mm less.

- *The part:* `Radii::need_in_band`, a bound over the whole move and not over samples of it.
- *The stock:* `TopMap::top_in_band`, over the whole ranges of X and of A of the move, so it holds
  whatever way the axes take from one end to the other. The map starts as the stock of the Setup,
  or the in-process stock where the type has it, and each cut that was made is carved out of it
  before the next move. A cell gets lower only where one place of the tool clears all of it. So the
  map is never lower than the stock, and what the layer has not cut yet is in it.
- A move that turns A by a half turn or more counts everything at every angle, since some controls
  go the other way round.

Then, with `s` = `safety_distance`:

| | across | rapid down to |
|---|---|---|
| `full` | the clearance radius | `need(b, b) + s` |
| `minimum` | `need(a, b) + s`, at most the retract radius | the same |
| `stay_down` | the radius of the cut, at the transition feed, where `need(a, b)` is not above it; else as `minimum` | the same |

Never below either end, and the rapid down stops at the feed radius where that is lower. When the
stock is not known, or a part of the tool has no bound, the tool goes to the retract radius and
plunges from the feed radius, as it did before.

The other checks still run on the result. The collision check follows the links as it follows the
cuts: where the holder or the shank would meet something, the link is left out whole and replaced by
a bridge. Once a cut is left out, the check also looks at the cutter on the links after it, against
the stock that the cuts kept so far have left, since `need` took the cut for made; a link that meets
it is left out in the same way. The fixtures are not in `need`: the pass over the fixtures (D08 §7) lifts every sideways
move that is not a cut over the fixtures it passes, whatever its radius.

Beside a wall that the tool touches, `need` is the top of the wall. The plunge there is longer than
it has to be; that is left so.

## 6. Utility

### 6.1 `manual_nc`

No geometry. Result: one pass with a `Marker` segment (D08 §2). The post emits the matching
block (stop `M0`, optional stop `M1`, comment, dwell, pass-through text; [S 05 §5.4.1]).

## 7. Validation rules (examples)

| Type | Rule |
|---|---|
| all | tool diameter > 0; stepover ≤ tool diameter; machining tolerance ≥ 1e-4 mm |
| `engrave`, `chamfer_2d` | V or chamfer tool required |
| `bore` | hole radius > tool radius + stock_to_leave |
| `drill` | tool type drill (or warning for end mill) |
| `optimised_load_*` | optimal load ≤ 50 % of diameter (warning above 30 %) |
| rotary types | Setup kind = rotary; machine has a rotary axis |

## 8. Tests per strategy

- Golden toolpaths on a reference part set (prismatic block, pocketed plate, mould cavity,
  relief, turned shaft for rotary), compared by geometry (Hausdorff distance ≤ tol) not bytes.
- Gouge and endpoint checks (D08 §11) on every golden toolpath.
- Performance budget per strategy on the reference parts (tracked in CI).

## 9. Challenges

- CH-16 Constant-engagement clearing (optimised load) algorithm: robustness and speed (deferred).
- CH-17 Exact medial axis for lines and arcs (resolved: `region::medial`, edge tracing).
- CH-18 Scallop variable-distance offsetting (deferred).
- CH-19 Offsets in unrolled rotary coordinates (deferred).
