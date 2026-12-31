# D07 — Tool Model and Cutter-Contact Queries (`fluut-cam::query`)

Implements: [S 04 §4.2, §4.7.2, §4.14], DC-01, DC-02. Depends on: `fluut-geom`, `fluut-topo`.

This is the kernel every strategy calls. It answers: "with the tool axis along **a** and the tool
centre line through point **q**, how far along **a** can the tool tip go before touching the
geometry, and where does it touch?"

## 1. Tool model

```rust
pub struct ToolAssembly {
    pub cutter: CutterProfile,
    pub parts: Vec<RevPart>,        // non-cutting parts, bottom to top
}

pub struct CutterProfile {          // generalised APT cutter [S 04 §4.2.1]
    pub diameter: f64,              // D
    pub corner_radius: f64,         // r  (0 = flat, D/2 = ball)
    pub taper: f64,                 // α half-angle (0 = straight)
    pub tip_diameter: f64,          // for V / tapered tools
    pub flute_length: f64,
}

pub struct RevPart {                // frustum between heights z0 < z1 above the tip
    pub z0: f64, pub z1: f64,
    pub r0: f64, pub r1: f64,
    pub kind: PartKind,             // Flute (non-cutting) | Neck | Shank | Holder
}
```

### 1.1 Lower-profile height function

For every tool, define `h(d)`: the height above the tip of the tool's lower surface at radial
distance `d` from the axis (0 ≤ d ≤ R, R = D/2). With `Rf = R − r` (flat part radius):

```
flat / bull / ball (α = 0):
    h(d) = 0                                 for d ≤ Rf
    h(d) = r − sqrt(r² − (d − Rf)²)          for Rf < d ≤ R
V / tapered (tip radius Rt, half-angle α):
    h(d) = 0                                 for d ≤ Rt
    h(d) = (d − Rt) / tan α                  for Rt < d ≤ R      (corner radius blends if r > 0)
```

`h` is continuous, monotone non-decreasing, and smooth except at `d = Rf` and `d = Rt`.

## 2. The unified drop formulation

For a tool with axis direction **a** (unit, pointing from tip to shank) and centre line through
**q**, the tool can move along −**a** until it touches. The tip position along the axis is:

```
τ(q, a) = max over geometry points p with d(p) ≤ R of   ( p·a − h(d(p)) )
where   d(p) = | (p − q) − ((p − q)·a) a |        (lateral distance to the axis)
```

The maximising point is the contact point. This single formula covers:

- 3-axis drop-cutter: **a** = +Z, q = (x, y, ·) [S 04 §4.2];
- rotary radial drop: **a** = radial unit vector at angle θ, q on the line through (x, θ)
  [S 04 §4.7.2], result r = τ;
- holder and shank checks with another profile function (§6).

All contact cases (face interior, edge, vertex [S 04 §4.2.2]) are the same maximisation
restricted to 2-D, 1-D and 0-D sets.

```rust
pub struct DropQuery<'a> {
    pub axis: UnitVec3,                 // a
    pub through: Point3,                // q
    pub profile: &'a dyn HeightProfile, // h(d), R
    pub floor: f64,                     // ignore contacts below this τ (region floor)
}

pub struct Contact {
    pub tau: f64,
    pub point: Point3,
    pub on: ContactOn,                  // Face{key, uv} | Edge{key, t} | Vertex{key} | Tri{idx, bary} | Floor
}

pub fn drop(geom: &QueryGeometry, q: &DropQuery, tol: &Tol) -> Result<Contact, QueryError>;
```

`QueryGeometry` = the Setup frame's bodies restricted to drive + check faces, minus excluded
faces [S 03 §3.3], with BVH.

## 3. Search: branch and bound over primitives

```
best = Contact::floor(q.floor)
cands = bvh.query_cylinder(axis a, line through q, radius R)            (D03 §4.2)
for c in cands: c.bound = upper bound of (p·a − h(d)) over c's AABB
                         = max over box corners of p·a  −  h(min lateral distance of box)
sort cands by bound descending
for c in cands:
    if c.bound ≤ best.tau + tol.solver: break           // nothing left can beat best
    r = solve(c)                                        // §4
    if r.tau > best.tau: best = r
return best
```

Most queries touch one or two primitives after sorting, so cost is dominated by one solve.

**S2 (2026-11-01).** Implemented as a best-first search over the BVH nodes themselves (a heap
ordered by the same bound), not a cylinder query followed by a sort: nodes whose bound cannot
beat the best contact are never opened. The bound needs only conservative boxes: line and arc
boxes are exact, B-spline curves and patches use their poles, analytic patches a sample grid
grown by the bilinear interpolation error `(Δu²·max|Suu| + Δv²·max|Svv|)/8`. On corpus parts a
drop solves about 2 primitives; on dense free-form models about 8 ([S2 report](../plan/spikes/s2-cutter-queries.md) §2).


## 4. Per-primitive solvers

### 4.1 Vertex (0-D)

Closed form: `τ = p·a − h(d(p))` if d(p) ≤ R.

### 4.2 Edge (1-D)

Maximise `f(t) = C(t)·a − h(d(C(t)))` over the edge's parameter range clipped to the footprint
(`d ≤ R`).

| Edge curve × tool | Method |
|---|---|
| Line × ball | closed form (cylinder of radius R around the line ∩ axis line → quadratic) |
| Line × flat | closed form (ellipse in the plane through the line) |
| Line × bull, V | 1-D: stationary point of f on each smooth piece of h (Brent's method on f′, brackets from the pieces) |
| Circle, ellipse, B-spline × any | 1-D: split the range at footprint entry/exit and at h-kinks (where d = Rf, Rt); on each piece, find stationary points of f (Brent on f′, with sign-change seeding from 16 samples); compare with piece ends |

Endpoints of the range are vertices (covered by §4.1), so the solver only reports interior
maxima.

**S2 (2026-11-01).** On a line, f is concave for flat, ball and bull tools (`h` convex and
non-decreasing, `d(t)` convex), so one Brent maximisation on the exactly clipped range is
enough; no closed form was needed. Curves are sampled at most R/4 apart on the pieces whose
box reaches the footprint; local minima of `d` within a sample spacing of the rim are refined
so that a curve grazing the footprint is not missed; rim crossings use false position. The
spike includes the range ends instead of relying on §4.1.

**Edges near the rim (2026-12-23, #153).** The half chord of a line that a tool only grazes is
measured from the line's point nearest the axis; from the line's origin it was lost in rounding.
A dip of a curve into the footprint is also looked for between an end and the first sample, and so
is the opposite, an edge that leaves the footprint between two samples that are both inside.

### 4.3 Face interior (2-D)

Maximise `F(u,v) = S(u,v)·a − h(d(S(u,v)))` over the face, interior points only (boundary maxima
are edge contacts).

**Analytic fast paths** [S 04 §4.2.3]. For a ball tool, the interior contact is where the
offset surface S + R·n meets the axis line; for analytic faces this is the analytic offset
(D02 §4.3) ∩ line → closed form (plane: linear; cylinder, cone, sphere: quadratic; torus:
quartic). For flat and bull tools on planes and on cylinders/cones parallel or perpendicular to
**a**: closed form. Every closed-form solution is checked with the trim classifier (D03 §3);
`OnBoundary` or `Out` results are discarded (the edge case covers them).

**General case** (free-form faces, other combinations). Stationary point of F:

```
∇F = 0  ⇔  the surface normal n at the contact, the axis a, and the tool's lower-surface
          normal at radius d are consistent:
          contact point P = S(u,v); with m = unit lateral direction of (P − q):
          tool surface normal at d:  t(d) = (−h′(d)·m + a) / |…|
          condition: n(u,v) ∥ t(d)   (two equations)
```

Solve with damped 2-D Newton in (u,v), seeded from:

1. the closest point on the face to the tool's lowest point at the current best τ (D02);
2. for B-spline faces, the centre of each Bézier patch in the candidate (D03 §4.1).

Converged when the 3-D step < `tol.solver` and the residual angle < `tol.angle`. Check the
trim. If no seed converges for a candidate whose bound exceeds the current best, return
`QueryError::NoConvergence { face, q }`: the caller reports it at the location rather than
emitting a gouging point [S 04 §4.2.4].

**S2 (2026-11-01): what was built and what changed.**

- *Contact map.* For a vertical axis the two equations are `G(u,v) = q_xy` with
  `G = S_xy + (R − r)·n̂_xy + r·n_xy`, n the upward unit normal and `n̂_xy` its unit horizontal
  part (D07 §1.1 profile; flat: r = 0, ball: R − r = 0). Its Jacobian follows from the second
  derivatives of S. Damped Newton with backtracking on `|G − q|`.
- *Flat bottom.* Flat and bull tools also touch where the surface is horizontal under the flat
  part (`d ≤ R − r`, where `G` is singular). Solved as a stationary point of `z − ε·d²` with a
  tiny ε, so that a horizontal ridge (singular Hessian of z) gives its point nearest the axis.
- *Any face point is a valid answer.* Every candidate is a real point p of the face in the
  footprint, scored `τ = p_z − h(d(p))`. A solver can therefore miss a contact (then the tool is
  too low: the reason for §4.5) but never place the tool too high, and extra candidates (both signs of the ball offset, minima of F) are
  harmless. Closed forms built: planes (all tools), ball on sphere and cylinder; the rest use
  Newton.
- *Seeding (replaces 1 and 2 above).* Targets in the footprint (the axis point and two rings of
  8) are projected vertically onto the surface (Newton on `S_xy = target`). Starts: for
  analytic faces the closed-form closest point to the target at the top of the primitive's box,
  retried from mid and bottom height if the projection does not converge; for B-spline patches
  the nearest of a 4 × 4 sample. Projections that do not converge are dropped. Newton runs from
  the candidate (projection or sample; the 3 best before #153) with the highest `τ`, points outside the footprint
  ranked down. Four seeding bugs found on the corpus show where this is fragile: a sample of the
  whole face misses small tools on large faces; a start at mid height lands on the underside of
  a horizontal cone; a start on the vertical side of a torus fillet is singular for the
  projection; a projection stuck on a face edge outranks the good seeds. Each gave misses of
  0.3–30 mm before it was fixed ([S2 report](../plan/spikes/s2-cutter-queries.md) §3).
- *Non-convergence is normal.* About half of all Newton runs do not converge, because most
  candidate primitives have no interior contact (it is on an edge). Non-convergence alone
  therefore cannot raise `NoConvergence`. Until #153 such a face was left out without a word;
  the test that separates "no interior contact" from "missed contact" is now §4.5 (CH-12).

**M6 (2026-11-01).** Flat and bull tools on the outside of a sphere now have a closed form:
the sphere grown by r touches the flat disc of radius R − r. The numeric seeding missed the
contact near the sphere's seam (2 of 2 000 drops on the dome reference part, 18 mm low), and
the waterline turned those misses into stray loops. For the waterline at a cliff,
`SurfaceQuery::wall_at` finds the face the side of the tool touches at a given tip height:
the nearest face point to the side, at the top of the corner. Its trim test uses
parameters in the face's base period, as the drop solvers do. Since #265 "at the side" allows for
twice the model tolerance of the body, by which two faces that meet can be apart, and a point no
further than that past the edge of a face counts if no face has the point inside its trim (beside a
corner of the part the point is on the edge, and rounding decided).

**Patch solve cost (2026-11-02,** [plan](../plan/2026-11-02-waterline-flat-levels.md)**).** Most of a
B-spline patch solve is surface evaluation: the vertical projections of the seed targets
(about 70 evaluations) and Newton's line search (about 37 contact-map evaluations, three
quarters of them rejected trial points). `BSplineSurface::eval` and `derivs1` evaluate only
the orders needed, with the same bits as `derivs`; projections use first derivatives, and a
trial point computes `G` alone, the Jacobian only once accepted. Every drop is bit-identical;
a patch solve takes about 40 µs instead of 54 µs (NIST body, B-spline areas, Ø6 ball).

**Trim classification without p-curves (S2, 2026-11-01).** The corpus has none (S1), so each face's loops are
projected into (u,v) once: closest point for the first edge point, then Gauss–Newton along the
loop, unwrapped across seams, filled in at poles and apexes (free parameter taken from the
neighbours), and closed through a pole when an odd number of loops wrap around the surface
(which pole follows from the loop direction and face sense). Points are classified even–odd
with a ray along the non-periodic parameter. All 7 902 corpus faces get a trim. Accuracy is
the polyline chord (1e-3 mm by default): a contact up to about `chord × slope` outside the true
face may be accepted, which showed up once on the corpus as a 1.5e-4 mm difference to the
reference. Exact edge geometry near the boundary (or p-curves, M4) removes this. Where an
edge curve lies off its face (a model gap, S1 §1), the highest face point near the boundary
can be above the edge, and the drop misses by up to the gap (2.8e-5 mm seen).

**Corners of the outline (2026-12-23, #188).** On a periodic face the place and the loops can be whole
periods apart. The turns to look at came from one sum and the test against each segment from another,
so by rounding a place exactly at a corner could be on neither of the two segments that meet there,
and count as off the face. Now each corner is in one turn as seen from the place, the same for both its
segments. That leaves corners that are one place on the surface but a period apart in the loop, at a
seam. So a place within 1e-9 turns of a corner, or of a segment in a periodic `b`, is on the face if
the places 1e-8 turns to either side are. `Trim::meets` takes its box larger by the same 1e-9 turns.

**Faces without a trim (2026-12-23, #165).** A face whose loops do not say which part of the surface
it is has no trim, and drops passed through it with nothing but a list that no caller read. Now
`QueryGeometry::new` and `SurfaceQuery::new` are not built with such a face: they return the faces
(`BlindFaces`), and the calculation stops with `cam.geometry.face_unusable`. A query built late, for
a turned part, stops it by unwinding, as a failed region does. Only `QueryGeometry::partial` gives a
query that lacks faces, and it returns them beside it: the simulation uses it and reports them.
`calculate` also looks at every face before any type runs (`blind::check`), so a type without a query
stops as well: the height of the model, and so of the moves and of the holder check, depends on its
faces. Only faces in `excluded_faces` may be blind, with the warning `cam.geometry.face_unchecked`.

**Parts that the import lost (2026-12-24, #189).** A face that the importer cannot read is not in the
body, so no query can miss it. The reader therefore notes it in the body: `BrepBody::lost`, with what
it is (a face, a shell, the whole body, triangles), its number in the file, a place on its edges and
the reason (D04 §5.3). `BlindFaces::lost` turns the notes into the same value as faces without a
trim, and `blind::check`, the holder check, the leads and the other queries of the whole model give
it back, so the calculation stops with `cam.geometry.body_incomplete`. A lost face has the id
`f-<body>.lost-<number>`. It has no index, since the faces after it have moved up. `excluded_faces`
may name it, with the same warning as above; nothing else may.

The reasons are: an edge missing at an end that is not a point (the end of a tube was taken for a
pole), loops in both directions, no loops on a surface without an end, edges that end more than
0.1 mm apart, and edges farther than that from the surface (0.05 mm is the most in the corpus). The
last two gave a trim before, of any shape.

These faces of sound models had a trim that was empty or lacked a part, and are whole now:
- *Splines that are closed without saying so* (6 in the corpus). The two ends of the domain meet, but
  the surface is not flagged periodic and the face has no edge there. Its loops now unwrap over the
  domain as over a period; the parameters stay inside it, and a crease where the ends meet counts as
  one (`proof::starts`).
- *Loops beside a pole* (16 half cones in the corpus, whose edges end 3e-6 mm from the apex). A turn
  round the pole shorter than 1e-4 mm is at the pole, and a loop gets more points where the straight
  way in (u,v) leaves its edge.
- *All of a closed surface but a hole in its side.* The direction of the largest loop decides
  between the inside of the loops and the rest.
- *A ring between two circles round its tube*, where the face lies across the start of the window.

The tests compare the area of each trim with the area known from the shape.

**Projection of the edges (2026-12-23, #153).** Three things put a part of a face outside its own
trim, so that contacts there were thrown away: a search that stopped at the side of its box just
across the seam from the point; a search on a B-spline that stopped at another nearest point, up to
2.9 mm off; and loops that run round a whole sphere or a whole ring. A projected point farther from
its edge point than ten chords (plus the model's own gap) is now looked for again, across the seam
and then in the cells of the B-spline nearest to the point first. A sphere whose loop goes up and
down its one seam is the whole sphere, not an empty lune: the direction of the loop decides. A search
that steps over a pole is brought back to a latitude of the sphere. The parameters of a cone end at
its apex, or a contact on its other half would count as the face's own highest place. A
contact just outside a polyline, by no more than its chord, is held against the edges themselves
(`Trim::may_hold`): it is on the face if it lies on the face's side of the nearest edge. Straight
edges of a plane need no such question, as their polylines are exact. A contact just inside a
polyline is still taken as on the face, so beside a hollow edge a drop can be too high by up to
`chord × slope`, never too low.

**Drop misses (2026-11-12,** [plan](../plan/2026-11-12-drop-misses.md)**).** Where a B-spline face is
nearly level at a contact on a flat tool's rim, or on a bull-nose's corner just beyond its flat, the
contact map's `(R − r)·∂n̂_xy` grows as `κ/|∇z|` and Newton fails from every start. Two climbs from
chosen places covered it until #153. §4.5 finds these contacts too, so the climbs are gone.

### 4.4 Triangles (mesh bodies)

Classic drop-cutter cases: triangle plane (closed form per tool), three edges (§4.2 line cases),
three vertices (§4.1). Barycentric test for the plane contact.

### 4.5 Proof that nothing is higher (2026-12-23, #153)

A face solve starts Newton from a seed, and no seed need lead to the highest contact. Where Newton
failed, the drop took the next best contact of the whole part, however far below. On a round bar
with a slot, a flat tool of radius 0.5 mm beside the slot's edge came to rest on the lower side of
the bar: the seed on the upper side did not converge, the slot's edge was outside the tool's small
footprint, and no vertex was near. Nothing told the caller.

So the seeds now only give a good first guess, and `cutter/proof.rs` proves it. After the search of
§3, each face that was solved from seeds (and whose bound is over the best contact) is covered with
cells in (u, v), first the pieces between the knots and their sub-boxes. A cell is let go when, over
the whole cell,

1. it is outside the footprint (exactly along one side of the cell, so that a tool a few
   nanometres beside the straight side of a bar is seen to miss it in tens of cells, not thousands);
2. no point of it can hold the tool more than 1e-7 mm above the best contact;
3. no point of it can be a contact, because by its normals the tool's axis would have to be
   elsewhere (`G` of §4.3 with the normal's cone); the highest point is then on the side of the cell
   or on an edge, which others look at; or
4. it does not meet the face's trim.

Other cells are halved along the side that loosens the bounds more, each bound counted by how much
of what it misses the way across the cell can make up. A cell whose middle holds the
tool higher than the best contact raises it, and Newton runs from there.

*The bounds.* All come from the point and the first derivatives at the cell's middle and a bound of
the second derivatives over the cell: from the radii for cylinder, cone, sphere and torus, from the
profile for swept surfaces, from the Bézier points for B-splines (`derivative_bounds`; the bounds of
a small part of a patch are taken again as the cells get smaller). Near the contact itself bound 2
only shrinks with the size of the cell, and thousands of cells would be needed. There the tool's
profile is replaced by the paraboloid about the axis that touches it at the contact and lies below
it everywhere (`Bowl`; `h` is convex in `d²`). Height minus paraboloid is a quadratic to third order,
with its top at the contact, so a cell of a hundredth of the radius goes at once.

*Beside a wall (2026-12-31, #265).* A waterline takes nearly all its drops within a few nanometres of
a wall, and bound 1 had the same fault as bound 2: from the first derivatives alone it is of the first
order along at least one side of the cell. Round the place where a free-form rounding is nearest to a
tool that just misses it, the cells became ever narrower strips; 40 000 were not enough. The square of
the distance from the axis is a quadratic to third order too, so its least value over the cell is taken
the same way (`nearest`), for cells whose middle is beside the tool: 29 cells at 1 nm in place of
40 000. A tool that just goes into an upright free-form wall rests on the top of the wall, on the trim.
Where a model gap keeps the edge there out of reach, halving came to that place only after up to
20 000 cells. After 64 cells the face's own boundary is now searched (`rim_of`): at most 464.

*When it is not needed.* A plane, a ball on a sphere or cylinder and any tool on the outside of a
sphere have closed forms. On the outside of a cylinder or cone `z − h(d)` is concave over the upper
side, so a contact Newton found there is the only one. The proof still runs if the place is at the
point of a cone, where the derivatives along the circles vanish and a false top can come out, or if
the surface under the flat bottom is not level to 1e-8 mm over the tool's width. An upright cylinder
or extrusion has no contact above its edges.

*When it does not end.* After 40 000 cells the highest bound of what is left is the answer: the tool
is then too high, not too low. It goes on with the highest bound first for the second half, so this
is close. In the random test (§9) it has not happened in 3.9 million drops.

*Not proven.* Offset surfaces and B-splines of a degree above 7 have no such derivative bounds; twice
the largest of a grid of samples stands in for them. The turn of a B-spline surface at a crease is
looked for at 12 places along it. The cells are held against the trim's polylines, so of a strip of
the face outside them, at most a chord wide, only the edge and the contacts Newton finds are known.

## 5. Transitions between contacts

Along a drive curve, the contact moves from primitive to primitive. Where it changes (e.g. from
face A interior to edge e), the CL path has a kink or a change of curve type. Strategies need the
exact transition parameter [S 04 §4.12.3].

```rust
pub fn transition(geom, curve: &DriveCurve, t0: f64, c0: &Contact, t1: f64, c1: &Contact,
                  tol: &Tol) -> (f64, Contact);
```

```
// c0 on primitive P0 at t0, c1 on P1 at t1, P0 ≠ P1
solve g(t) = τ_P0(t) − τ_P1(t) = 0 on [t0, t1]   (τ_Pi = drop restricted to primitive i)
Brent's method to |Δt|·|curve'| ≤ tol.solver
```

Restricting to a primitive gives smooth functions, so the root is well-defined. If more than
two primitives are involved, bisect the interval first.

## 6. Holder and shank collision [S 04 §4.14]

A non-cutting part is a frustum `RevPart {z0, z1, r0, r1}`. Treat it as a "tool" whose lower
profile is `h_part(d) = z0 + (z1 − z0)·max(0, d − r0)/(r1 − r0)` (flat bottom at z0 out to r0,
conical to r1), radius `max(r0, r1)`.

```
collides(part, q, a, τ_tip) =
    drop(geom, profile = h_part, through = q, axis = a).tau  >  τ_tip + z0 − ε
```

That is: if the part, placed at the height it has when the tip is at τ_tip, would have to sit
higher, it intersects the model. The same branch-and-bound machinery applies, so this costs about
one extra drop per part.

Against the in-process stock (layered 2-D regions, D08 §7): for each stock layer between the
part's z0 and z1 (in work frame), test whether the disc of the part's radius at that height
intersects the remaining region (2-D distance from the axis point to the region, D08 §6).

**Collision zones along a pass**: `collides(t)` is evaluated with the adaptive sampling of D08;
where it changes value between samples, the transition parameter is found by bisection to
`tol.solver` (the predicate is not smooth, so Brent does not apply). These are the exact trim
points of [S 04 §4.14].

**As built (2026-12-01, #46,** [plan](../superpowers/plans/2026-12-01-holder-collision.md)**).**
`fluut_cam::collision` runs after every type in `calculate`. The parts come from
`fluut_model::tools::Tool::parts`, which Simulate's probes use too: the cutter above its flute
length (radius R − 0.02 mm, so a wall the cutter only touches is clear) or a wider shank from the
flute length up, and the holder from the overall length up, each a vertical cylinder (frustums are
not used yet). The check is a flat-cutter drop of the part's diameter (`SurfaceQuery::top_with`,
with the part's bottom as the drop's floor, so most drops stop at the bound), against every face of
the Setup's bodies. Where the model is more than 0.05 mm above
the tip straight above it (a 2-D toolpath cutting a feature the model does not have) the model is
not the material, and that place is not checked. Instead of D08's samples the moves are halved
while a bound (`SurfaceQuery::bound_within`, the highest primitive box within the radius) does not
clear them; changes are bisected to 1 µm. From half the smallest part radius down, a piece that the
bound does not clear is also tried with wider and lower parts at its ends (`World::covered`, #201).
They are wider by all that a point of the model or the tool can move on the piece: `√(r² + (d/2)²)`
for the way `d` across, plus the turn times the largest radius of the model near the parts. If they
are clear, so is every place between. If not, the piece is halved, unless both ends collide, until
its ends see every contact deeper than 0.02 mm (`World::fine`): in a rotary Setup that is one step
of the grid below. So the pieces are short only where the clearance is small. Links and rapid moves
are searched in the same way. In a rotary
Setup the bodies are turned by A on a lazily built grid of A whose step moves the model by at most
0.05 mm at its largest radius; the parts are widened and lowered by that much. A move's bound
before the drops is the first bound of the bridges (`collision/radii.rs`, #97): the model's true
radius near the move and only the A angles it turns through (#105). It does not use the tool's Y; the
bridges also leave out what is beside each part (#104, D08 §4.4).

The parts are also checked against the stock (`collision::Stock`): the in-process stock the
toolpath is given (`StrategyInput::in_process`: the stock after the earlier toolpaths of the Setup
and of a `from_previous` parent, planar or, in a rotary Setup, cylindrical), else the block
(`StrategyInput::stock`) or the rotary cylinder (`RotaryInfo::stock_radius`, `stock_x`), each as a
top map (D08 §7). A part meets the stock where the stock top within its radius is above its
bottom: `TopMap::top_near` and `top_along` with the layers' `layers_top_near` and
`layers_top_along` in a planar Setup, `TopMap::machine_top` (the radii turned by the position's
A), `radius_near` and, for short pieces, `top_in_band` in a rotary one; no pin filter applies. Since #47 the stock trims like the
model (`TRIM_STOCK`): after the model check, the stock is checked in order, a piece of at most
20 mm of cutting at a time, against a working copy of the map into which the kept moves of the
earlier pieces have been carved (D08 §4.4).

## 7. Push queries for waterline

Waterline (D09 §3.4) needs the CL contour at fixed tip height z: the set of (x, y) where
τ(x, y) = z. The design marches along that contour rather than building fibre grids:

```rust
pub fn level_residual(geom, xy: Point2, z: f64) -> (f64, Vec2);   // τ(xy) − z and ∇τ (from contact normal)
```

∇τ follows from the contact: for an interior face contact with surface normal n,
`∇τ = −(n_x, n_y)/n_z` (generalised for edges and vertices via the tool surface normal at the
contact). The waterline tracer in D09 uses predictor–corrector on `level_residual = 0`.

**Waterline follow-up (2026-11-02,** [plan](../plan/2026-11-01-waterline-robust.md)**).**
- *Window.* `DropOptions` has a `ceiling` beside `floor`: the search stops at the first
  contact at or above it. A waterline classifies with floor and ceiling a few steps either side
  of the level: the side is always right and τ is exact inside the window.
- *Face boundaries.* A face whose best stationary point falls outside its trim searches its
  own boundary (the trim loops mapped onto the surface; segments bounded from their ends,
  refined by Brent, footprint crossings bisected). The result is used only where it beats
  every other contact by more than the trim chord, where the edge solvers missed it (CH-12).

## 8. Performance targets (single thread)

| Query | Target |
|---|---|
| Drop, ball, analytic part (1 000 faces) | ≤ 2 µs median |
| Drop, bull, B-spline faces | ≤ 20 µs median |
| Drop, mesh 1 M triangles | ≤ 5 µs median |
| Holder check (3 parts) | ≤ 3× drop |

**S2 (2026-11-01), measured** (median, one thread):
- ball on the NIST corpus parts: 4.6 µs over all 63 bodies, 12.3 µs on a 5 967-face array;
- bull-nose on a dense synthetic B-spline model: 321 µs.

The targets are 2.3× and 16× away. The cost model is about 2 primitive solves per drop on analytic parts and about 8 on dense free-form geometry, with 40 µs per B-spline patch solve. The speed work and the decision to keep "no grids" are in the [S2 report](../plan/spikes/s2-cutter-queries.md) §5. Mesh and holder targets are not measured yet.

**2026-11-04:** B-spline patches and edges keep sub-boxes and are queued again under their bound; patches beside a face boundary that found nothing as high as the best contact are solved again with richer seeds (`drop_bench`, one thread, median / p99 us): rough synthetic 5 000 faces, ball 6, 170 / 467 to 120 / 371; smooth `sculpted` 4 900 faces of 3 mm, ball 6, 255 / 558 to 184 / 406, bull 6 r1 488 to 337; 12 mm faces, ball 6, 345 to 103. Patch solves per drop 5-16 to 1.3-3.6 plus 0.5-2.2 re-solves, about 20 us each; 0 misses against the full scan in 9 000 drops per tool and model. Warm starts from the previous drop were built and gave nothing (even an oracle floor): the contact's patch is always solved and the rest are bounded by the sub-boxes. The 20 us target is still 5-9 times away. Sub-boxes cost 1.3 kB per patch. [Plan](../plan/2026-11-04-drop-bspline-speed.md).

**2026-11-11:** B-spline surfaces and curves evaluate from cached Bézier forms (`derivs` 350 to 77 ns); patch boxes and patch sub-boxes come from Bézier points (proven; the sub-boxes were sampled); the flat-bottom Newton stops when its iteration cycles and the contact Newton when a trial is the current point (both proven, same results); a suspect patch is solved again from the centres of its (at most 8) cells whose bounds beat the best contact instead of richer seeds. `drop_bench`, one thread, median / p99 µs: rough synthetic 5 000 faces, ball 6, 117 / 365 to 30 / 79; `sculpted` 4 900 faces of 3 mm, ball 6, 177 / 392 to 52 / 132, bull 6 r1 333 to 66; 12 mm faces, ball 6, 101 to 28; flat and bull 5.1 to 6.2 times faster. A patch solve 10 µs (`s2_cost`). 0 misses against the full scan in 72 000 drops, S2 references unchanged; analytic parts unchanged. The 20 µs target is 1.2 to 3.3 times away. [Plan](../plan/2026-11-11-bspline-speed.md).

**2026-11-11, round 2:** the flat-bottom Newton gives up at its second clamped step (heuristic, verified drop by drop against the base); B-spline edge sub-boxes from Bézier points (proven). `drop_bench`, one thread, median / p99 µs: `sculpted` 4 900 faces of 3 mm, flat 6 39 / 117 to 30 / 89, bull 6 r1 68 / 216 to 54 / 156, ball unchanged (54); 12 mm faces, flat 31 to 22, bull 43 to 31; rough synthetic 5 000 faces 24-31 (1.0-1.07 times). 0 misses against the full scan in 72 000 drops, S2 references unchanged; analytic parts unchanged. The 20 µs target is 1.1 to 2.7 times away. Whole finishing toolpaths spend 91-99 % of their time in drops on free-form parts. [Plan](../plan/2026-11-11-drop-speed-2.md).

**2026-11-02:** drops near B-spline faces of the largest NIST body (Ø6 ball, 20 000 drops
on short lines, 0.48 patch solves per drop): 54 µs per drop before the patch-solve change,
46 µs after; a patch solve 51–57 µs before, 40 µs after.

**2026-12-23 (#153):** the proof of §4.5 on every face solved from seeds. `drop_bench`, one thread, the least of 5 runs in turn with the version before: the mean time of a drop is 1.24 times as long on average, from 0.87 times (rough synthetic B-splines, flat 6, 34 to 29 µs) to 1.8 times (`sculpted` with 12 mm faces, ball 6, 47 to 84 µs); on a NIST body with free-form faces 1.0 to 1.4 times (10 to 20 µs). Newton runs per drop fall to about a quarter, as the richer seeds and the climbs are gone, and 10 to 80 proof cells per drop take their place. In the random test a proof takes about 55 cells. Finishing toolpaths take about as long as before (`finishing_bench`, one thread): `parallel` 0.5 to 1.6 times, the most on the sculpted model, and `contour` 0.65 to 1.1 times.

## 9. Tests

- Brute-force reference: dense sampling of every primitive (10⁶ points) for τ; solver result
  must be ≥ reference − 1e-9 and within 1e-7 of it (the solver may only find a higher, more
  exact maximum).
  **S2:** sampling alone cannot get within 1e-7, least of all for flat tools, which touch on the
  footprint rim. The reference (`fluut-cam::cutter::reference`) samples every primitive near
  the axis and refines the best samples by compass search inside the face and footprint, and
  by a compass search along the rim `d = R`. The tests require τ ≥ reference − 1e-7 and that
  the reported contact is a real point of its primitive in the footprint with `τ = p_z − h(d)`;
  the solver may be above the reference.
- Analytic: ball on sphere, cylinder, torus; flat on tilted plane; V-tool on edges — compared
  with hand-derived closed forms.
- Mesh vs B-rep: a fine tessellation of a B-rep part gives τ within chord error of the B-rep τ.
- Transition: synthetic two-face cases with known kink positions.
- Gouge property: for random q, no geometry point lies strictly inside the tool at τ (sampled).
  **As built (#153):** `tests/drop_random.rs`. Random parts of every kind of surface, in every
  direction and cut by parameter lines, often with a window, so that the points of a face are known
  without the program's trims; random meshes; flat, ball and bull-nose tools of a radius from 0.0005
  to 40 mm. The tool is set over a known point, most often where it would rest on just that point.
  Each point gives a lower bound of the drop with no solver. The drop must also name a contact that
  is on the part, at the height it gives. `DROP_RANDOM_CASES` sets the number of parts.
  The solver before the proof, with 146 000 drops of this test: more than 0.01 mm too low in 12 of
  1000 for tools under 0.5 mm, 5 for 0.5 to 1 mm and 3 for each band above (1 to 3, 3 to 6, 6 to
  12, over 12 mm); on spheres 50 down to 19. Flat, ball and bull-nose tools were alike.

## 10. Challenges

- CH-12 Face contact convergence and seeding (resolved: §4.5).
