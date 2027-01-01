# 03 — Data Model

## 3.1 Object hierarchy

FluutCAM uses the tree familiar from Fusion 360 and similar CAM products: **Setup →
Toolpath**.

```
Project
├─ machine               MachineDefinition ref, REQUIRED: the machine of every Setup
├─ Model                 imported geometry, not part of the machining tree
│  └─ GeometrySource[]   one per imported file (STEP, STL, DXF/SVG, bitmap)
│       └─ Body[]        model coordinates, see §3.2                        
├─ Artwork[]             a drawing, or some layers of one, for Sheets         (§3.9.9)
└─ Setup[]               ordered = machining order                          
   ├─ basedOn            optional earlier Setup; unset fields inherited (§3.9.4)
   ├─ kind               three_axis | rotary | indexed | sheet               (§3.9.2)
   ├─ geometry           bodies machined + scaling/mirror                    (§3.9.3)
   ├─ orientation        model axes → machine axes                           (§3.9.3)
   ├─ indexAngle         rotary position for kind = indexed                  (§3.9.5)
   ├─ stock              block | cylinder | body | from_previous             (§3.9.6)
   ├─ sheet, cutThrough  size of a sheet; allowed depth below it              (§3.9.9)
   ├─ artwork[]          artwork on a sheet and its place, in drawing order   (§3.9.9)
   ├─ zero               work-coordinate origin on model or stock            (§3.9.3)
   ├─ workOffset         G54 … (controller work offset)
   ├─ clearance          clearance plane or cylinder
   ├─ fixtures           chuck, tailstock, clamps and vises               (§3.9.8)
   └─ Toolpath[]         ordered                                            
      ├─ type            fixed at creation, e.g. optimised_load_3d, parallel     
      ├─ parameters      common groups + the type's own group (§3.10)      
      ├─ FaceSelection   drive faces, check faces, excluded faces      
      ├─ machiningTolerance                                           
      └─ ToolpathResult  computed passes and segments, see §3.4        
```

Naming: "Toolpath" is the tree item the user creates (tool + toolpath type + parameters). Its computed motion is the **ToolpathResult**.

Height-field and voxel structures MAY exist as caches; they are not part of the persistent
model.

## 3.2 Geometry model

The geometry model follows the STEP integrated resources ISO 10303-42 (geometry and topology),
as used by AP203, AP214 and AP242. Entity names in brackets are the STEP entities each type maps
from. The mapping is close to one-to-one, so that import loses nothing and export (if added)
round-trips.

### 3.2.1 Bodies

```
Body                                   abstract
├─ SolidBody      [MANIFOLD_SOLID_BREP, BREP_WITH_VOIDS]       closed shell(s)
├─ SheetBody      [SHELL_BASED_SURFACE_MODEL, OPEN_SHELL]      open surfaces
├─ WireBody       [GEOMETRIC_CURVE_SET, EDGE_BASED_WIREFRAME]  curves only (2D/3D)
└─ MeshBody       (STL)                                         triangles only
```

Each Body carries:

| Field | Type | Meaning |
|---|---|---|
| `id` | stable id | survives re-import where the source entity is unchanged (see §3.5) |
| `name` | string | from STEP `PRODUCT` / representation name, else file name |
| `sourceRef` | GeometrySource + entity id | traceability to the file |
| `unit` | length unit | from STEP `SI_UNIT`/`CONVERSION_BASED_UNIT`; STL: user-declared |
| `modellingTolerance` | length | from STEP uncertainty; default 1e-6 × body diagonal |
| `placement` | rigid transform | from STEP assembly placement (`AXIS2_PLACEMENT_3D` chain) |
| `colour` | optional RGB | from STEP presentation (AP214/242) |

### 3.2.2 Topology

```
SolidBody / SheetBody
└─ Shell[]            [CLOSED_SHELL, OPEN_SHELL]
   └─ Face[]          [ADVANCED_FACE, FACE_SURFACE]   surface + sameSense flag
      └─ Loop[]       [FACE_OUTER_BOUND, FACE_BOUND, EDGE_LOOP]  outer + inner (holes)
         └─ Coedge[]  [ORIENTED_EDGE]                  edge + orientation
            └─ Edge   [EDGE_CURVE]                     curve + start/end Vertex + sameSense
               └─ Vertex [VERTEX_POINT]                point
```

Adjacency (face ↔ edge ↔ face) MUST be queryable. Strategies need it for boundary following,
rest machining, and tangent-continuous chaining.

### 3.2.3 Surface types

| Type | STEP entity | Parameters | Evaluation |
|---|---|---|---|
| Plane | `PLANE` | origin, normal, ref dir | closed form |
| Cylinder | `CYLINDRICAL_SURFACE` | axis placement, radius | closed form |
| Cone | `CONICAL_SURFACE` | axis placement, radius at origin, semi-angle | closed form |
| Sphere | `SPHERICAL_SURFACE` | centre, radius | closed form |
| Torus | `TOROIDAL_SURFACE`, `DEGENERATE_TOROIDAL_SURFACE` | axis placement, major R, minor r | closed form |
| Extrusion | `SURFACE_OF_LINEAR_EXTRUSION` | profile curve, direction | via profile curve |
| Revolution | `SURFACE_OF_REVOLUTION` | profile curve, axis | via profile curve |
| B-spline | `B_SPLINE_SURFACE_WITH_KNOTS`, `RATIONAL_B_SPLINE_SURFACE`, `BEZIER_SURFACE` | degrees, knots, poles, weights | de Boor; tolerance-driven |
| Offset | `OFFSET_SURFACE` | basis surface, distance | basis + normal × d |
| Trimmed rect | `RECTANGULAR_TRIMMED_SURFACE` | basis, u/v bounds | basis |
| Triangle | (MeshBody only) | 3 vertices | planar |

Every surface type MUST implement:

```
evaluate(u, v) -> Point3
derivatives(u, v, order) -> (Su, Sv, Suu, Suv, Svv)
normal(u, v) -> Vec3                 // respects Face.sameSense
closestPoint(p) -> (u, v, distance)
bounds -> AABB                      // of the trimmed face, not the infinite surface
kind -> SurfaceKind                 // lets strategies take analytic fast paths
```

### 3.2.4 Curve types

| Type | STEP entity | Notes |
|---|---|---|
| Line | `LINE` | point + direction |
| Circle | `CIRCLE` | placement + radius; maps directly to G2/G3 (05) |
| Ellipse | `ELLIPSE` | placement + semi-axes |
| Parabola / Hyperbola | `PARABOLA`, `HYPERBOLA` | rare; MAY be converted to B-spline on import |
| B-spline | `B_SPLINE_CURVE_WITH_KNOTS`, `RATIONAL_B_SPLINE_CURVE`, `BEZIER_CURVE` | general |
| Polyline | `POLYLINE` | MAY be stored as line chain |
| Trimmed | `TRIMMED_CURVE` | basis + parameter or point trims |
| Offset | `OFFSET_CURVE_3D` | basis + distance |
| Surface curve | `SURFACE_CURVE`, `SEAM_CURVE`, `PCURVE` | 3D curve + p-curves in face (u,v) |

2D vector input (DXF/SVG) maps into the same curve types inside a WireBody.
Arcs in DXF become `Circle` trims, not polylines.

### 3.2.5 MeshBody

STL triangles are held as an indexed mesh (shared vertices, welded within modelling tolerance).
Each triangle is a planar face. The triangles MUST be grouped at import into regions (flats and
smooth surfaces), and a region is what the user picks as one face (design D03 §1.2). Mesh
adjacency MUST be built at import, so mesh bodies support the same edge/face queries as B-rep
bodies.

Mesh-to-analytic recognition (fitting planes, cylinders, and similar to triangle groups)
**[DECIDED — OQ-02]**: not in v1. When added, it is an explicit, opt-in user action. It MUST
produce a new SheetBody/SolidBody alongside the mesh, MUST show the fit deviation per face, and
MUST NOT silently replace the mesh.

## 3.3 Toolpath fields

Toolpath parameters are arranged in typed parameter groups (DC-06, §3.10). The table below lists
fields introduced by DC-01 and DC-02; §3.10 places them in groups.

| Field | Change | Notes |
|---|---|---|
| `machiningTolerance` | new | Max deviation of CL path from ideal (default 0.01 mm). |
| `maxSegmentLength` | new | Optional maximum segment length cap. |
| `driveFaces` | new | Faces the strategy machines. Empty = all faces of the Setup's bodies. |
| `checkFaces` | new | Faces the tool MUST NOT gouge but does not machine. Default: all remaining faces. |
| `excludedFaces` | new | Faces ignored entirely (e.g. fixture bodies imported with the model). |
| `outputArcs` | new | Fit arcs/helices in output (default true; post capability permitting). |
| `passLayout` | new | `even` (default) \| `fixedFromEdge`; see 04 §4.12.4 |
| `boundary` | new | optional containment curve (WireBody ref) + side (inside/outside) + tool-position (centre/inside/outside) |

## 3.4 ToolpathResult model

```
ToolpathResult                    (computed; coordinates in the Setup's work frame, §3.9.3)
└─ Pass[]                         (one Z level, one raster line, …)
   └─ Segment[]                   (one typed move: line, arc, helix, rotary, …)
```

```
Segment                                   abstract
  start: AxisPosition                     // X Y Z (+ A, B when multi-axis)
  end:   AxisPosition
  motion: Rapid | Feed | Plunge | LeadIn | LeadOut | Link
  feed:   value (resolved)
  sourceFace: FaceId?                     // CC face, for traceability / display

LineSegment     : Segment
ArcSegment      : Segment   centre, axis (plane normal), sweep angle (signed), radius
HelixSegment    : Segment   ArcSegment + axial pitch
RotarySegment   : Segment   rotary axis sweep (A or B) with linear axes held or
                            linearly interpolated; see 04 §4.7
SplineSegment   : Segment   B-spline CL curve; emitted only if post supports it (05 §5.5)
CycleSegment    : Segment   one drilling cycle at one hole: cycle kind, hole top, depth,
                            retract plane, peck/dwell parameters; post emits a
                            canned cycle or expands it (05 §5.5)
```

Every Segment MUST record the machining tolerance it was fitted to. The fitter MUST guarantee
that the segment deviates from the ideal CL path by no more than that tolerance.

Segment start and end positions are full-precision `f64`, solved as defined in 04 §4.12.
Adjacent segments share their junction point exactly (bitwise equal), so no gaps or overlaps
come from storage.

Serialization of computed toolpaths **[DECIDED — OQ-03]**: a sidecar folder
`<project>.fluut-cache/` next to the project, one file per ToolpathResult, `serde` binary
encoding (e.g. `postcard`). Each file holds a schema version and a hash of every input (geometry
hashes, Setup, the Toolpath parameters that affect the result, tool, FluutCAM version).
Feeds, spindle speed and other parameters applied only at post time are not in this hash: changing
them invalidates the post output, not the ToolpathResult (D15 §1.8). The cache is disposable: deleting
it loses nothing but calculation time. The project file stays small and diffable.

The folder also keeps an index: for each toolpath, the hash of its last result. On load, each toolpath
gets one of these states (08 §8.6):

- **Done**: the cache has a result for the toolpath's inputs as they are now.
- **Stale**: it does not, but it has the result the index names. That result is drawn dimmed, as after
  an edit in a running session, until the toolpath is calculated again.
- **Not calculated**: the cache has neither. A file or an index that is missing, damaged or from another
  FluutCAM build counts as absent.

A stale result is for looking at only. It MUST NOT be posted, simulated, used as the stock a later
toolpath or Setup starts from, or counted in a machining time. The index only says which result to
show: only the hash of the inputs makes a result current.

## 3.5 Re-import and identity

STEP files change during design iteration. On re-import:

1. Match bodies and faces by STEP entity name and persistent id where present (AP242
   persistent ids), else by geometric signature (surface kind + parameters + bounds within
   modelling tolerance).
2. Toolpaths keep face selections for matched faces. Edges and WireBody curves selected as drive
   curves (`{ edge = id }`, 02 §2.1) get persistent ids by the same scheme and are matched the
   same way.
3. Unmatched selected faces MUST be reported to the user. They MUST NOT be silently dropped.
4. **Named models (linked `.craftx` files, and STEP files whose faces carry names).** A pick
   stores the face or edge name beside its id (02 §2.1). Re-import finds a named pick by its
   name first, then by the matching above, with one of these outcomes (SolidCraft RFC 0001 §4):

   | Outcome | Meaning | FluutCAM does |
   |---|---|---|
   | exact | a face has the name | keeps the pick on it |
   | merged | another face answers to the name as an alias | keeps the pick on that face, notes it |
   | split | several pieces carry the name | picks all the pieces, warns (the meaning may change) |
   | by geometry | the name is only on a face marked `exact: false` | keeps the pick, flags "check this" |
   | missing | no face answers to the name | the toolpath is **broken** |

   An edge pick is the edge between its two named faces, so it survives a split of one of them.
   For linked models "reported" is strengthened: a broken toolpath keeps its last result for
   viewing, but calculation and posting MUST refuse it, naming the face, where it was and the
   toolpath, until the face is picked again. The pick is never dropped.

   **Update** (the window's notice and Model panel, `fluut model update`, the script's
   `model.reimport`) gives one report: every named pick with its outcome, its toolpath's name and
   what the outcome means in plain words. Toolpaths whose inputs changed are stale; a broken one
   shows its own state in the browser (08 §8.6), and the inspector offers to pick it again.
   `fluut model update` exits 0 when every pick resolved, 1 when one is missing, 2 on an error.

5. **Fingerprints.** The project stores a fingerprint of every pick by number: its kind, place and
   size, in one list for all pick fields (02 §2.1). It is made when the pick is made or changed,
   and missing ones are added when the project is saved, if the loaded file is the one the
   project remembers.
   - When a project opens on a file that has changed, a pick whose fingerprint fits the entity with
     its number is **proven**. Else the one entity that fits, in its body or else in the whole
     file, takes the pick, as one undoable edit with a message (`model.pick.moved`). Else the pick
     is **unproven**.
   - A pick without a fingerprint is proven only while the file is the one the project remembers.
   - Re-import compares with the old model only when that is the file the picks were made on.
     Otherwise it uses the fingerprints. It MUST NOT report a pick as found that it cannot prove.
     A pick not found stays unproven after the re-import.
   - Calculation, simulation and posting MUST refuse a toolpath with an unproven pick, of its own
     or in its Setup (bodies, orientation, body stock, inherited ones included), and name the
     toolpath or the Setup (`model.pick.unproven`).
   - A height that is tied to a face, edge or corner (§3.10.2) is a pick like any other here, and its
     messages name the height it had. For a height a name counts only when exactly one entity has
     it, by its history: not a split, merged or "by geometry" one.
   - The user picks again, or confirms the picks of one toolpath or Setup as they are. That is
     one command and one undo step.
   - A copy of an unproven pick is unproven.
   - The fingerprint of a curve of artwork is that of the curve in its drawing. A new place on the
     Sheet MUST NOT change it. A pick of a whole artwork has no fingerprint: it follows the file.
   - Places and lengths fit within 0.005 mm and directions within 0.0001 rad. An open curve that
     runs the other way does not fit: it has its left and right side exchanged. A solid is known
     by its name and bounds, a layer of a drawing by its name, a body of a linked model by its id.

## 3.6 Scriptable object model

Defined in [09 §9.4](09-scripting.md): `Project`, `Model`, `Body`,
`Face`, `Setup`, `Toolpath`, `Library`, `Ui`, with the same keys as the project file.

## 3.7 Definitions: machines, posts, tools

Machines, posts and tools are layered definitions. Formats are in [02 §2.2–2.4](02-data-formats.md); the post engine is
in [05](05-postprocessor-engine.md).

```
DefinitionLibrary
├─ PostDefinition[]      layered: each has optional `extends` parent + `mixins`
├─ MachineDefinition[]   layered the same way; references one PostDefinition
└─ ToolLibrary[]
     └─ Tool[]           geometry (04 §4.2.1), holder, cutting data presets

Resolved views (computed, not stored by the user):
ResolvedPost      = merge(parent chain, mixins, own layer, machine overrides)
ResolvedMachine   = merge(parent chain, own layer)
```

Each definition has:

| Field | Meaning |
|---|---|
| `id` | stable, namespaced, e.g. `fluut/fanuc`, `user/my-router` |
| `version` | `major.minor`; a saved edit bumps the minor; a change that alters output bumps the major (decided 2026-10-31) |
| `origin` | `builtin` \| `user` \| `imported` (+ source format and file hash) |
| `extends` | parent id + version: `id` (latest), `id@3` (latest 3.x), `id@3.2` (exact) |

A Setup references a MachineDefinition. A Toolpath references a Tool. When a project is posted,
the **resolved** post and machine (with every layer's id and version) are recorded with the
output (05 §5.9). Later edits to a base layer therefore never change the meaning of an already
posted program without notice.

## 3.8 Implementation note

Types in this section are logical. They are implemented as Rust types: enums for closed sets
(`SurfaceKind`, `Segment` variants, `Body` variants), `serde` derive for persisted types, and
newtype ids (`FaceId(u64)`, `BodyId(u128)`). Field names follow Rust `snake_case` in code and
persisted formats.

## 3.9 Setup model

### 3.9.1 Purpose

A Setup is one way of holding the work on the machine. It defines everything the Toolpaths in it
share:

- which geometry is machined, and its scaling;
- how model axes align with machine axes;
- the stock;
- the work zero;
- the setup kind: plain 3-axis, rotary (rotary axis moves while cutting), indexed (rotary
  axis locked at an angle), or sheet (flat material, no model).

Toolpaths hold only what differs per cut: tool, toolpath type, parameters, face selection.

### 3.9.2 Setup kinds

| Kind | Rotary axis during cutting | Toolpath strategies allowed | Output |
|---|---|---|---|
| `three_axis` | not used (or absent) | 3-axis strategies (04 §4.3–4.6, §4.8) | X Y Z |
| `rotary` | moves (simultaneous 4-axis) | rotary strategies (04 §4.7) | X Y Z A (Y usually constant) |
| `indexed` | locked at `indexAngle` | 3-axis strategies, in the rotated frame | retract to the turn clearance (§3.9.5), A once at setup start, then X Y Z |
| `sheet` | not used (or absent) | 2D, hole and utility types (§3.9.9) | X Y Z |

`rotary` and `indexed` need a project machine with a rotary axis (02 §2.3). An edit that adds
such a Setup, or changes a kind to one, on a project whose machine has none is refused; so is a
change of the project machine to one without a rotary axis while such Setups exist (#95). A 5-axis machine's second
rotary axis (B) follows the same pattern as `indexed` with two angles (3+2 machining). Full
5-axis setup kinds **[DECIDED — OQ-16]**: v1 has `three_axis`, `rotary` and `indexed` (one rotary
axis, A), and `sheet`, which is 3-axis. Indexed with two angles (A + B, 3+2) follows in the next release. Simultaneous 5-axis
is future work.

### 3.9.3 Frames and transforms

Two frames:

- **Model frame M**: body coordinates after import (unit conversion and STEP assembly
  placements, 02 §2.6). The user never edits model coordinates to set up machining.
- **Work frame W**: machine-aligned axes, origin at the work zero. ToolpathResult coordinates are
  in W, and the post emits them directly.

```
p_W = R_index(θ) · ( R_align · S · p_M  −  z )

S        scale and mirror (diagonal), about the model origin
R_align  orientation: rotation taking model directions to machine directions
z        work zero, in the aligned frame
R_index  rotation by θ about the rotary axis line (through the W origin);
         identity for three_axis; θ = indexAngle for indexed;
         for rotary, θ is the per-segment A value inside the toolpath (04 §4.7)
```

**Orientation (`R_align`)** is picked from geometry, not typed as angles:

| Kind | User picks | Result |
|---|---|---|
| `three_axis` | tool axis (+Z of W): a planar face normal, cylinder axis, edge, or ±X/±Y/±Z of M; then +X of W the same way | `R_align` |
| `rotary`, `indexed` | rotary axis line: axis of a cylindrical/conical face (04 §4.7.3), an edge, two points, or an M axis; then the A = 0 reference: which model direction points to +Z of W | `R_align` and axis line |

**Work zero (`z`)**:

| Kind | Allowed zero |
|---|---|
| `three_axis` | stock box point (corner, centre, top centre, …), model point (vertex, arc centre), or explicit coordinates |
| `rotary`, `indexed` | Y and Z MUST lie on the rotary axis line. X is free (stock end, model point, explicit) |
| `sheet` | a corner, the middle of an edge or the centre of the sheet; Z on its top or on the table (§3.9.9) |

Putting Y and Z on the rotary axis means every rotary and indexed Setup on the same fixture can
share one work offset. Indexing never moves the zero.

Inside FluutCAM a positive A turns the part by the right-hand rule about +X. The machine's
`axis.rotary.direction` (default `right_hand`) says which way its own positive A turns the part;
for `left_hand` the post writes A with the other sign (05 §5.6, #69).

### 3.9.4 Inheritance ("based on")

A Setup MAY name an earlier Setup as `basedOn`. Then:

1. Every Setup field is either **set locally** or **inherited** from the parent. Inherited fields
   follow later changes to the parent.
2. The UI shows which fields are inherited and offers "reset to inherited".
3. Toolpaths are never inherited. Each Setup has its own list.
4. The parent MUST come earlier in machining order. Cycles are impossible as a result.
5. Chains may be any length: Setup C based on B based on A.
6. The machine is not a Setup field: every Setup uses the project's machine. A project without
   one, or naming a machine the library cannot load, is an error when it is opened (#95).

Validation rule: when `stock = from_previous`, the Setup MUST keep the parent's geometry,
scaling, rotary axis line and work zero. Only `kind`, `indexAngle` and clearance may
change. Otherwise the carried-over stock would not line up with the part. This is
a validation error, not a warning.

### 3.9.5 Index angle

```
indexAngle = { mode = "absolute" | "relative", value = degrees }

resolved(setup) =
    mode = absolute:  value
    mode = relative:  resolved(parent) + value       // parent of kind rotary resolves to 0
```

The resolved angle MUST lie within the machine's rotary limits (02 §2.3), unless the axis is
continuous.

At the start of an indexed Setup, the post emits the machine's unclamp code, if it has one, the
rotary positioning move to the resolved angle, and the clamp code (05 §5.6, "Clamp").

**Turn clearance.** A turn swings the stock's corners above a clearance plane. Before A turns at
a Setup start (an indexed Setup, or a rotary one after another Setup), once the tool has moved,
the post raises it to the **turn clearance**: the largest distance from the rotary axis of the
stock, the bodies and the fixtures that turn with A (§3.9.8; fixture bodies imported with the
model are bodies), plus the clearance offset (the plane's `offset`, else 10 mm), the larger of
the Setup's and the previous Setup's (05 §5.6, D08 §7). The user sets no radius. The machine's
`travel.z` limits the spindle gauge line (02 §2.3), so with the tool in the spindle (the tool
of the last toolpath before the Setup that moves; one with nothing left to cut is not in the
program) the gauge line is at the turn clearance + the tool's
gauge length; above `travel.z[1] − centre.z` of the rotary axis it is an error,
`setup.clearance.index_travel`, which gives the tip's Z and the gauge line's. Where the machine
does not give `centre.z` (02 §2.3), nothing is said about the travel here. A tool with no
`overall_length` has a gauge length of 0, and the user gets the warning `cam.tool.length_missing`
(once per tool and calculation; also for a holder, which starts at the overall length). In a
`rotary` Setup A turns on rapids at the clearance cylinder, so a clearance cylinder not larger than
the stock and the bodies' radius is an error, `setup.clearance.index_unsafe`.

In FluutCAM the geometry is never rotated by the user. The index angle is one Setup parameter, and both the toolpath frame and the A output
derive from it, so they cannot disagree.

### 3.9.6 Stock

| Stock kind | Meaning | Default for |
|---|---|---|
| `block` | box, from model bounds + margins, or explicit size | `three_axis` |
| `cylinder` | coaxial with rotary axis; radius and length | `rotary`, `indexed` |
| `body` | a body from the Model (e.g. a casting or prior-op STEP) | — |
| `from_previous` | material left after the parent Setup's toolpaths | Setups with `basedOn` |

For simulation and display, `from_previous` stock MAY be the parent's discretized simulation
stock (04 §4.10). For toolpath computation it MUST be geometric (DC-02, 01 §1.2a).
**[DECIDED — OQ-15]**: the in-process stock model of 04 §4.12.6 (layered exact 2D regions) is
carried from the parent Setup, transformed into the child's frame. For an `indexed` child of a
different angle, the stock of every earlier Setup is turned into the child's frame: a quarter turn
re-slices the parent's layers, and at any other angle each query reads the turned layers directly
(method detailed in D08 §7). The child starts from the
parent's stock after the parent's last stock-updating toolpath, and its toolpaths that read the
stock go stale when the parent Setup or its toolpaths change. The carried stock is never smaller than the
parent's material, and what it has more does not grow along a chain of Setups (D08 §7). A simulation
of the child starts from the parent's simulated stock at any angle (D11 §2).

### 3.9.7 Example: rotary, then two indexed sides

```
Setup 1  "Turn profile"   kind = rotary
         geometry = [shaft], rotary axis = axis of face F12, A0 reference = +Z of model
         stock = cylinder r 26 × 120, zero = left end of stock on axis
         Toolpaths: rotary rough, rotary finish

Setup 2  "Flat at 0°"     basedOn = 1, kind = indexed, indexAngle = absolute 0
         stock = from_previous                     (everything else inherited)
         Toolpaths: pocket flat, drill holes

Setup 3  "Flat at 90°"    basedOn = 2, indexAngle = relative +90
         stock = from_previous
         Toolpaths: pocket flat, chamfer
```

Setups 2 and 3 set one or two fields each. The post output is: Setup 1 rotary moves; then
`A0` + clamp, Setup 2 cuts; then unclamp, `A90`, clamp, Setup 3 cuts. All three use the same work
offset. The project file form is in 02 §2.1.

### 3.9.8 Fixtures

A Setup lists what holds its stock: `fixtures = [ ... ]`, any number of them. Positions are in the
Setup's work frame W, sizes in mm. The list is inherited as a whole (§3.9.4); an empty list says
"none".

| Kind | Setup kinds | Keys | Shape |
|---|---|---|---|
| `chuck` | `rotary`, `indexed` | `diameter`, `length` | a cylinder about the axis against the stock's start face (its lowest X), reaching `length` outward |
| `tailstock` | `rotary`, `indexed` | `diameter`, `length`, optional `tip_diameter` | a cylinder, or a cone, about the axis against the stock's end face (its highest X); `diameter` is the width at the far end, `tip_diameter` (default `diameter`) the width at the stock |
| `clamp` | all | `min`, `max`, optional `turns` | a box between two corners in W; in a `sheet` from the origin of the sheet (§3.9.9) |
| `vise` | all | `opens` (`"X"` or `"Y"`), `width`, `height`, `thickness`, `depth`, optional `opening`, optional `turns` | two boxes, the jaws, on both sides of the middle of the stock |

**Vise.** The jaws move along `opens`. Each is `width` long across that direction, `thickness` thick
along it and `height` high. Their top is `depth` above the bottom of the stock: that much of the stock
they hold. `opening` is the distance between them; without it they touch the stock, so the vise
follows a change of the stock. All sizes are above 0. A vise resolves to its two boxes
(`Fixture::boxes`), and everything after that knows only boxes. The bed and the screw are not part of
it.

**Turning with A.** In a `rotary` or `indexed` Setup a fixture turns with the part: a clamp or a vise
is given at A = 0, and in an `indexed` Setup it turns with the index angle. With `turns = false` a
clamp or a vise stands on the table: it is given as the Setup is cut, it stays where it is when A
turns, and a vise goes by the stock as it lies at the index angle. `turns` says nothing in a
`three_axis` Setup, where nothing turns; its chuck and tailstock are ignored with the warning
`setup.fixtures.ignored`.

**Turn radius.** The turn radius is the larger of the stock and bodies radius and the radius
(largest distance from the axis) of every fixture that turns **over the X range the tool visits**: the
stock's X range widened at both ends by the largest cutter radius of the Setup's toolpaths. A fixture
outside that range is never near the tool and does not raise the turn. A fixture within the range
but smaller than the part changes nothing. A fixture that only touches the stock's end face is not
in the range of a tool that stays within the stock. The turn clearance is the clearance offset above
the turn radius, or above the top of a fixture that stands still where that is higher.

**Calculation.** Every toolpath goes over the fixtures between its cuts, by its safety distance, and
starts and ends above all of them, whatever its clearance height (D08 §7). A clearance height that is
not above the fixtures that stand still gives the warning `cam.fixture.clearance`. A move that cuts is
never changed: where one meets a fixture the toolpath has the warning `cam.fixture.cut`.

**Over the program.** A fixture is on the table from the last stop before its Setup to the first one
after it. A stop is an enabled `manual_nc` toolpath with `kind = "stop"`; an optional stop and a tool
change do not count. What turns with A must miss what stands on the table (D11 §5):

| Code | Sev | Rule |
|---|---|---|
| `setup.fixtures.turn` | error or warning | the stock, the part or a fixture that turns meets one that stands on the table, on the turn to the index angle or on a turn in a rotary Setup. A warning in a calculation; an error in a simulation when it happens in any case, and in a post when it happens in that program |
| `setup.fixtures.overlap` | warning | a fixture on the table is more than 0.1 mm inside the Setup's own stock at the index angle |
| `setup.fixtures.change` | warning | the clamps and vises of two Setups that follow each other differ, with no stop between them |
| `setup.part.turned` | warning, error in a post | two Setups that follow each other in a program hold the part in different ways (the directions at A = 0, mirroring, the axis line, or the table against a rotary axis), with no stop between their moves (#168) |
| `setup.zero.shared_offset` | warning, error in a post | a Setup has the work offset of an earlier Setup of the program and another work zero (more than 0.01 mm apart in the model), with no stop since the last cut in that offset (#194) |
| `setup.sheet.change` | warning, error in a post | two Sheets of a program have the same work offset, with no stop between the last cut of the first and the first cut of the second; it is given in place of `setup.zero.shared_offset` (#232) |
| `setup.fixtures.left` | warning | a toolpath meets a fixture of an earlier Setup, with no stop since then |

**Simulation.** `Session::simulate` checks the tool against the fixtures, reporting `sim.fixture` (an
error on the toolpath) where the cutter, a wider shank (from the flute length up) or the holder (a
vertical cylinder from the overall length up) meets one. The check covers every move over its whole
length, arcs, helices, turns of A and drilling cycles too, and misses no hit; it takes a box as its
bounding box and the tool as a cylinder, so it errs towards a hit (D11 §5).

### 3.9.9 Sheets

A Setup of the kind `sheet` is for flat material without a model (D19 §3.2, #136). The box of the
stock is the sheet.

- **Size.** A new Sheet has no size, and none is guessed. Until its width, length and thickness are
  given it is unfinished: the error `setup.sheet.size` names what is missing, and nothing is
  calculated on it.
- **Two places.** The origin of the sheet is its front left corner, on the top. Drawings and clamps
  are placed from it. The work zero is where the machine counts from. A new work zero MUST NOT move
  anything on the sheet; it changes only the numbers of the program. The height reference `work_zero`
  is therefore refused.
- **Heights.** `stock_top` and `stock_bottom` are the top and the underside of the sheet. A new
  thickness moves every height that refers to them. `model_top` and `model_bottom` are refused.
- **Depth limit.** The lowest point of the tool on a finished toolpath MUST NOT be deeper than
  `cut_through` below the sheet. Deeper is the error `cam.sheet.below_limit`: no result is kept, and
  nothing is posted. It is checked on the calculated path (all its moves, drill cycles included) after
  the calculation, and again for each path of a program right before the post writes it. A depth equal
  to the limit is allowed; 10⁻⁶ mm is the slack for rounding, as for the travel of the machine. The
  place of the work zero does not enter into it. Manual NC has no path and is not checked.
- **No default depth.** A new toolpath has no depth, except `contour_2d`, which cuts to
  `stock_bottom`. Without a depth, a toolpath has the error `param.sheet.depth` on the missing field.
- **Program.** The head of every file says in words where X, Y and Z zero are, for each Sheet. The
  window MUST show whether Z zero is on the top or on the table: in the inspector, beside the zero
  mark in the view and on the row of the Sheet in the browser.
- **Artwork** (#137). A Sheet shows the artwork that is placed on it, and nothing else of the
  project's geometry. It is scaled, mirrored in X and turned, in this order, and then moved so that
  the anchor of its box lies at the same anchor of the sheet plus `at`. The box is the exact one of
  the curves that the drawing shows. With another size of the sheet the artwork keeps to its anchor.
- **Over the edge.** Artwork MAY hang over the edge of the sheet (`art.place.outside`). Toolpaths
  follow all of it and MUST NOT be clipped. A cut past an edge has the warning
  `cam.sheet.beyond_edge`.
- **Out of date.** A result depends on the curves that its toolpath picks, where they lie, and not
  on the other artwork of the Sheet. Lock, hide, a new name and the drawing order change no result.
- **Inlays** (#147). An inlay is one object of the project with two halves, each on a Sheet. Both
  halves are calculated from the same artwork, V tool and numbers. A change of any of them MUST put
  both out of date, and an error MUST stop both. A half on no Sheet has the warning
  `inlay.half.missing`.

## 3.10 Toolpath types and parameters

### 3.10.1 Principle

The user adds a **specific toolpath type** (e.g. "3D Optimised Load Clearing",
"Parallel", "2D Contour"), as in Fusion. Then:

1. The type is fixed at creation. Changing type means creating a new toolpath; "Duplicate as…"
   copies the parameters the two types share.
2. The editor shows only the parameters of that type.
3. Roughing (bulk stock removal) and finishing are separate toolpaths. No finishing type has a
   roughing option (§3.10.4).

The catalogue of types is in [04 §4.13](04-toolpath-algorithms.md).

### 3.10.2 Parameter groups

Every type's parameters are arranged in the same five groups (the editor shows them as tabs,
like Fusion). A type declares which fields of each group it uses.

| Group | Contents (fields used vary by type) |
|---|---|
| **Tool** | tool ref; spindle rpm; feeds: cutting, lead-in, lead-out, ramp, plunge, transition; coolant |
| **Geometry** | drive faces / curves / holes; check faces; excluded faces; boundary + tool containment; rest machining source (§3.10.5) |
| **Heights** | clearance, retract, feed, top, bottom. Each is "reference + offset"; references: stock top/bottom, model top/bottom, selection, Setup clearance, work zero, or a level face, edge or corner of the model (a tied height, D20). Rotary Setups use radii instead of Z (03 §3.9) |
| **Passes** | the type's own pattern parameters (stepover, step-down, angle, direction, pass layout, stock to leave radial/axial, machining tolerance, spring passes, …) |
| **Linking** | retract policy (full / minimum / stay down); lead-in/out (arc, linear, radius); ramp type (plunge, zigzag, helix, profile) and angle; transitions; ordering |

Defaults: feeds, speeds, stepover and step-down come from the tool's cutting-data preset for
the Setup's material (the Setup's `material` key, 02 §2.1, §2.4). Heights default from the Setup's stock and clearance.

### 3.10.3 Implementation

```rust
pub struct Toolpath {
    pub id: ToolpathId,
    pub name: String,
    pub tool: ToolRef,
    pub common: CommonParams,   // Tool, Geometry, Heights, Linking groups
    pub kind: ToolpathKind,     // type + its own Passes group
    pub result: Option<ToolpathResult>,
}

#[serde(tag = "type")]
pub enum ToolpathKind {
    Face(FaceParams),
    OptimisedLoad2d(OptimisedLoad2dParams),
    Pocket2d(Pocket2dParams),
    Contour2d(Contour2dParams),
    Parallel(ParallelParams),
    // … one variant per catalogue entry (04 §4.13)
}
```

Each `*Params` struct holds only that type's pass parameters. A parameter that does not apply
cannot be set, stored or shown. Each type also declares:

- which Setup kinds allow it (03 §3.9.2; e.g. rotary types only in `rotary` Setups, 3D types not in a `sheet`);
- which common fields it uses (e.g. Drill has no stepover; Face has no check faces);
- validation rules (ranges, cross-field rules) with user-facing messages;
- the editor layout (field order, labels, help text), generated from the struct metadata.

Unknown keys for a type in the project file are errors (02 §2.0).

### 3.10.4 Roughing and finishing separated

| Role | Types | Rule |
|---|---|---|
| Roughing | `face`, `optimised_load_2d`, `pocket_2d`, `optimised_load_3d`, `pocket_3d`, `rotary_rough` | Remove bulk stock, in layers, down to `stock_to_leave`. |
| Finishing | all 3D finishing, rotary finishing, `contour_2d`, `trace`, `engrave`, `chamfer_2d`, `bore` | Cut to the final surface (`stock_to_leave` default 0). No stock-clearing layers. |

A finishing type MAY have repeated passes of its own pattern: multiple depths on a 2D contour,
or spring passes. These follow the finished geometry; they never clear stock.

### 3.10.5 Rest machining between toolpaths

A roughing or rest-finishing toolpath MAY take its starting stock from earlier toolpaths in the
same Setup (Fusion "rest machining"). The stock is the in-process stock model of 04 §4.12.6
(OQ-11), updated by each earlier toolpath.

### 3.10.6 Templates

The user SHOULD be able to save a toolpath (type + parameters, without geometry selection) as a
template, and to save an ordered set of toolpaths as a Setup template. Templates are TOML files
in the definition library (02 §2.0), layered like other definitions (05 §5.2): a template MAY
`extends` another template. **[DECIDED — OQ-18]** Toolpath and Setup templates are in v1.

A Setup template names no other Setup. From a Setup with `based_on`, the values that it takes from
the chain (§3.9.4) MUST be written as its own, so that a Setup made from the template resolves to
the same values; an added index angle is written as the whole angle, and `from_previous` stock as
the stock that it carries on. A setting that no Setup of the chain sets is left out.

### 3.10.7 Several tools in one toolpath

A `pocket_2d` toolpath MAY have an ordered list of tools (`passes.tools`) in place of its one
tool. Such a toolpath is a **plan** (D19 §4.2): before the calculation it is divided into
toolpaths with one tool each, its parts.

- The parts MUST NOT be saved. Their ids are the id of the plan, `~` and a number (`t5~1`). No
  id in a project file may have a `~`.
- Each part after the first has `rest_from = "previous"`.
- The feeds of a part come from the preset of its tool. An entry of the list MAY replace the
  spindle speed, the cut feed, the step down and the stepover.
- Cache, in-process stock, simulation, times and posts see the parts only. A plan MUST give the
  same program as its parts made by hand.
- Nothing can come between the parts. On, off, move, copy and delete act on the plan.
- The window MUST show each part with its own state and time, and MUST NOT let the user edit
  one. A plan is up to date only when all its parts are.
- A plan with an error in its list MUST NOT be divided, and MUST NOT be posted.
