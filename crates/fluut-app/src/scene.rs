// SPDX-License-Identifier: MIT OR Apache-2.0

//! Display geometry (D13 §5.1): what the viewport draws for a Setup and its
//! toolpaths, in the Setup's work frame W, in `f32`.
//!
//! Built on the worker thread, so the UI thread only uploads buffers. Display
//! values never reach an output, so `f32` and coarse sampling are fine here.
//!
//! Faces are triangulated in (u, v): a constrained Delaunay triangulation of
//! the trim loops' polylines (`fluut_topo::trim`) and of a grid of points
//! inside them, keeping the triangles inside the loops. The mesh therefore
//! meets each edge's polyline exactly; the exact edges are drawn on top.

use crate::plane::Plane;
use fluut_cam::drive::is_horizontal_plane;
use fluut_cam::geometry::{BodyGeom, SetupGeometry, edge_id, face_id};
use fluut_core::fixture::{FixtureShape, Held};
use fluut_geom::{Aabb3, Curve3, Point2, Point3, Surface, Vec3};
use fluut_model::project::Fixture;
use fluut_path::{Motion, Segment, ToolpathResult, linearize};
use fluut_topo::BrepBody;
use fluut_topo::region::{SMOOTH_COS, border_edges, rings};
use fluut_topo::trim::{loop_polyline, winding};
use rayon::prelude::*;
use spade::{ConstrainedDelaunayTriangulation, Triangulation};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A face mesh: triangles with a pick index per vertex.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// Index into [`SetupScene::faces`] for every vertex.
    pub face: Vec<u32>,
    pub indices: Vec<u32>,
    /// Vertex range `[start, end)` of each face, by pick index.
    pub ranges: Vec<[u32; 2]>,
}

/// A line list: each pair of points is one segment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lines {
    pub points: Vec<[f32; 3]>,
    /// One value per point (both ends of a segment carry the same value).
    pub tag: Vec<u32>,
    /// Edge pick index + 1 per point, 0 for none; empty for toolpaths.
    pub pick: Vec<u32>,
    /// Point range `[start, end)` of each pickable edge, by pick index.
    pub ranges: Vec<[u32; 2]>,
}

impl Mesh {
    /// Adds the triangles of `m` as those of the face with pick index
    /// `pick`. What would not fit in the `u32` vertex numbers is left out.
    fn append(&mut self, m: Mesh, pick: u32) {
        let base = self.positions.len();
        if u32::try_from(base + m.positions.len()).is_err() {
            return;
        }
        self.face
            .extend(std::iter::repeat_n(pick, m.positions.len()));
        self.indices
            .extend(m.indices.iter().map(|i| base as u32 + i));
        self.positions.extend(m.positions);
        self.normals.extend(m.normals);
    }
}

impl Lines {
    fn push(&mut self, a: [f32; 3], b: [f32; 3], tag: u32) {
        self.points.extend([a, b]);
        self.tag.extend([tag, tag]);
    }

    fn polyline(&mut self, pts: &[[f32; 3]], tag: u32) {
        for w in pts.windows(2) {
            self.push(w[0], w[1], tag);
        }
    }

    /// A pickable edge: the next pick index.
    pub(crate) fn edge(&mut self, pts: &[[f32; 3]], tag: u32) {
        let start = self.points.len() as u32;
        self.polyline(pts, tag);
        let index = self.ranges.len() as u32;
        self.pick.resize(self.points.len(), index + 1);
        self.ranges.push([start, self.points.len() as u32]);
    }

    pub fn segment_count(&self) -> usize {
        self.points.len() / 2
    }
}

/// An axis-aligned box in `f32`.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Bounds {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

impl Bounds {
    pub const EMPTY: Bounds = Bounds {
        min: [f32::INFINITY; 3],
        max: [f32::NEG_INFINITY; 3],
    };

    pub fn is_empty(&self) -> bool {
        (0..3).any(|i| self.min[i] > self.max[i])
    }

    pub fn add(&mut self, p: [f32; 3]) {
        for (i, v) in p.into_iter().enumerate() {
            self.min[i] = self.min[i].min(v);
            self.max[i] = self.max[i].max(v);
        }
    }

    pub fn union(mut self, o: &Bounds) -> Bounds {
        if !o.is_empty() {
            self.add(o.min);
            self.add(o.max);
        }
        self
    }

    pub(crate) fn of(points: &[[f32; 3]]) -> Bounds {
        let mut b = Bounds::EMPTY;
        for p in points {
            b.add(*p);
        }
        b
    }

    fn from_aabb(a: &Aabb3) -> Bounds {
        Bounds {
            min: f(a.min),
            max: f(a.max),
        }
    }
}

/// What a pick filter needs to know about a face.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum FaceKind {
    Plane,
    Cylinder,
    #[default]
    Other,
}

impl FaceKind {
    fn of(s: &Surface) -> FaceKind {
        match s {
            Surface::Plane { .. } => FaceKind::Plane,
            Surface::Cylinder { .. } => FaceKind::Cylinder,
            _ => FaceKind::Other,
        }
    }
}

/// Everything the viewport draws for one Setup, except toolpaths.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SetupScene {
    pub mesh: Mesh,
    /// B-rep edges (tag 0) and wire curves (tag 1).
    pub edges: Lines,
    /// Face ids (`f-<stem>.<i>`) by pick index. A face of a mesh is a region
    /// of its triangles (D03 §1.2).
    pub faces: Vec<String>,
    /// By pick index.
    pub face_kinds: Vec<FaceKind>,
    /// Edge and wire curve ids (`e-<stem>.<i>`) by pick index.
    pub edge_ids: Vec<String>,
    /// Closed loops of edges, by pick index: loops of horizontal planes
    /// first, then other face loops and closed chains of wire curves.
    pub edge_loops: Vec<Vec<u32>>,
    pub stock: Option<Bounds>,
    pub bounds: Option<Bounds>,
    /// Model vertices and arc centres the work zero can snap to.
    pub snap: Vec<SnapPoint>,
    /// The directions in W of the model's +X, +Y and +Z (unit vectors);
    /// `None` when W is the model frame.
    pub model_axes: Option<[[f32; 3]; 3]>,
    /// By face pick index: the direction in W a face gives as an
    /// orientation pick (a plane's normal, a cylinder's or cone's axis).
    pub face_dirs: Vec<Option<[f32; 3]>>,
    /// By edge pick index: the direction of a straight edge or wire line.
    pub edge_dirs: Vec<Option<[f32; 3]>>,
    /// The display chord tolerance of the bodies, mm: 1/1000 of their size
    /// (the most a face's triangles stand off it), which rotary toolpaths
    /// are drawn to as well.
    pub chord: f64,
    /// The body ids of the scene, in order; `face_body` and `edge_body`
    /// index them.
    pub body_ids: Vec<String>,
    /// By face pick index: its body, in [`SetupScene::body_ids`].
    pub face_body: Vec<u32>,
    /// By edge pick index: its body, in [`SetupScene::body_ids`].
    pub edge_body: Vec<u32>,
    /// By face pick index: its exact shape, for Measure (#61).
    pub face_geom: Vec<FaceGeom>,
    /// By edge pick index: its exact shape, for Measure (#61).
    pub edge_geom: Vec<EdgeGeom>,
    /// The points Measure snaps to: the vertices and circle centres of the
    /// exact bodies, and the ends of wire curves.
    pub points: Vec<MeasurePoint>,
    /// The artwork of a Sheet in its plane, for the 2D view; empty for the
    /// other Setups.
    pub plane: Plane,
}

/// The exact shape of a face, for Measure (#61), in the scene's frame, mm.
#[derive(Copy, Clone, Debug, PartialEq, Default)]
pub enum FaceGeom {
    /// A point of the plane and its outward unit normal.
    Plane {
        point: [f64; 3],
        normal: [f64; 3],
    },
    /// A point of the axis, the unit axis and the radius.
    Cylinder {
        origin: [f64; 3],
        axis: [f64; 3],
        radius: f64,
    },
    Sphere {
        centre: [f64; 3],
        radius: f64,
    },
    /// Any other surface: Measure gives nothing for it.
    #[default]
    Other,
}

/// The exact shape of an edge or wire curve, for Measure (#61), in the
/// scene's frame, mm.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum EdgeGeom {
    Line {
        a: [f64; 3],
        b: [f64; 3],
    },
    /// A circle, or an arc of one, from `a` to `b`.
    Circle {
        centre: [f64; 3],
        normal: [f64; 3],
        radius: f64,
        a: [f64; 3],
        b: [f64; 3],
    },
    /// Any other curve: its ends and its length along the drawn points.
    Curve {
        a: [f64; 3],
        b: [f64; 3],
        length: f64,
    },
}

/// A point Measure snaps to, with its body in [`SetupScene::body_ids`].
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct MeasurePoint {
    pub at: [f64; 3],
    pub body: u32,
}

fn arr(p: Point3) -> [f64; 3] {
    [p.x(), p.y(), p.z()]
}

fn arr_v(v: fluut_geom::Vec3) -> [f64; 3] {
    [v.x(), v.y(), v.z()]
}

impl FaceGeom {
    fn of(s: &Surface, same_sense: bool) -> FaceGeom {
        match s {
            Surface::Plane { frame } => {
                let sign = if same_sense { 1.0 } else { -1.0 };
                FaceGeom::Plane {
                    point: arr(frame.origin),
                    normal: arr_v(frame.z.get()).map(|v| v * sign),
                }
            }
            Surface::Cylinder { frame, r } => FaceGeom::Cylinder {
                origin: arr(frame.origin),
                axis: arr_v(frame.z.get()),
                radius: *r,
            },
            Surface::Sphere { frame, r } => FaceGeom::Sphere {
                centre: arr(frame.origin),
                radius: *r,
            },
            _ => FaceGeom::Other,
        }
    }
}

impl EdgeGeom {
    /// The shape of `curve`, drawn through `pts` (at least one point).
    fn of(curve: Option<&Curve3>, pts: &[Point3]) -> EdgeGeom {
        let a = pts.first().copied().map_or([0.0; 3], arr);
        let b = pts.last().copied().map_or(a, arr);
        match curve {
            Some(Curve3::Line { .. }) => EdgeGeom::Line { a, b },
            Some(Curve3::Circle { frame, radius }) => EdgeGeom::Circle {
                centre: arr(frame.origin),
                normal: arr_v(frame.z.get()),
                radius: *radius,
                a,
                b,
            },
            _ => EdgeGeom::Curve {
                a,
                b,
                length: pts.windows(2).map(|w| (w[1] - w[0]).length()).sum(),
            },
        }
    }
}

/// The direction of a face as an orientation pick (spec 03 §3.9.3): the
/// normal of a plane, on its outward side, or the axis of a cylinder or
/// cone.
fn face_dir(s: &Surface, same_sense: bool) -> Option<[f32; 3]> {
    let (z, sign) = match s {
        Surface::Plane { frame } => (frame.z.get(), if same_sense { 1.0 } else { -1.0 }),
        Surface::Cylinder { frame, .. } | Surface::Cone { frame, .. } => (frame.z.get(), 1.0),
        _ => return None,
    };
    Some([z.x(), z.y(), z.z()].map(|v| (v * sign) as f32))
}

/// The direction of a straight curve.
fn line_dir(c: &Curve3) -> Option<[f32; 3]> {
    match c {
        Curve3::Line { dir, .. } => {
            let d = dir.get();
            Some([d.x() as f32, d.y() as f32, d.z() as f32])
        }
        _ => None,
    }
}

/// A point of the model the work zero snaps to (S 08 §8.4): a vertex of a
/// B-rep body or wire, or the centre of a circle or arc.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct SnapPoint {
    /// In the Setup's work frame W.
    pub at: [f32; 3],
    /// In the model frame M, mm: what a `point` zero holds.
    pub model: [f64; 3],
    /// Rotary and indexed Setups: its X in the aligned frame, which is what
    /// an `at` zero holds.
    pub axis_x: f64,
}

/// The most snap points a scene keeps; a model with more is a mesh or a
/// very large part, and the ones kept are the first.
pub const MAX_SNAP: usize = 4000;

/// Motion classes for toolpath colours (S 08 §8.9 "by motion type").
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum MotionClass {
    Rapid = 0,
    Cut = 1,
    Plunge = 2,
    Lead = 3,
}

impl MotionClass {
    pub fn of(m: Motion) -> MotionClass {
        match m {
            Motion::Rapid | Motion::Retract => MotionClass::Rapid,
            Motion::Cut | Motion::Link => MotionClass::Cut,
            Motion::Plunge | Motion::Ramp => MotionClass::Plunge,
            Motion::LeadIn | Motion::LeadOut => MotionClass::Lead,
        }
    }
}

/// Where a rotary toolpath is drawn (#44).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum PathFrame {
    /// Wrapped round the part: each tool position turned by −A about the
    /// rotary axis, so the path lies on the model where it cuts.
    #[default]
    Part,
    /// As the machine moves: X, Y and Z with A turning the part, to check
    /// the X and Z travel.
    Machine,
}

/// A toolpath as lines tagged with their [`MotionClass`].
///
/// A rotary toolpath has both drawings: [`ToolpathLines::lines`] in the
/// part's frame and [`ToolpathLines::machine`] in machine space. Simulate
/// playback of a rotary Setup (#45) places the tool with the same
/// functions, [`fluut_path::AxisPos::part_tip`] and
/// [`fluut_path::part_points`], so in the part frame the tool runs along the
/// drawn path; in the machine frame it stays on the `xyz` lines and the
/// part turns by A instead.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToolpathLines {
    /// The default drawing: in W, and for a rotary toolpath in the part's
    /// frame.
    pub lines: Lines,
    pub bounds: Option<Bounds>,
    /// A rotary toolpath's machine-space drawing; `None` for the others.
    pub machine: Option<Lines>,
}

/// Chord for edge polylines and linearised arcs, mm.
const CHORD: f64 = 0.02;
/// Cells along the longer side of a face in 3-D.
const GRID: usize = 24;
/// Grid points closer than this many cells to a loop are left out, so the
/// triangles along the border are not slivers.
const NEAR_LOOP: f64 = 0.3;
/// The display chord tolerance as a fraction of a body's size: the most a
/// triangle may stand off its surface.
const CHORD_FRACTION: f64 = 1e-3;
/// The finest display chord tolerance, mm.
const MIN_CHORD: f64 = 1e-3;
/// The cosine of the most the surface may turn across one triangle (20
/// degrees: a quarter turn gets at least five triangles), however small its
/// radius.
const FACET_COS: f64 = 0.939_692_620_785_908_4;
/// The display chord tolerance of a body as a fraction of the size of all
/// bodies together: a small part of a large assembly is not seen as finely
/// as the large ones.
const SCENE_CHORD_FRACTION: f64 = 2e-4;
/// The most triangles the B-rep faces of a scene are meant to have. Above
/// it every body is meshed more coarsely, one of [`LEVELS`] at a time.
pub const TRIANGLE_BUDGET: usize = 1_500_000;
/// Grid cells along a face and the cosine of the most a surface may turn
/// across one triangle (20, 30, 40, 50 and 60 degrees), by how coarse the
/// mesh is; the chord doubles from each to the next.
const LEVELS: [(usize, f64); 5] = [
    (GRID, FACET_COS),
    (16, 0.866_025_403_784_438_6),
    (10, 0.766_044_443_118_978),
    (6, 0.642_787_609_686_539_4),
    (4, 0.5),
];
/// The smallest grid cell of a coarsened body, in chords.
const MIN_CELL_CHORDS: f64 = 8.0;

/// How finely the faces of one body are meshed.
#[derive(Copy, Clone, Debug, PartialEq)]
struct Detail {
    /// The most a triangle may stand off its surface, mm.
    chord: f64,
    /// Grid cells along the longer side of a face.
    grid: usize,
    /// The cosine of the most the surface may turn across one triangle.
    facet_cos: f64,
    /// Coarser than a body on its own is drawn: the loops are thinned to
    /// the chord, cells are no smaller than some chords, and a turn alone
    /// does not split a triangle that stands off by less than a quarter of
    /// the chord.
    coarse: bool,
}

impl Detail {
    /// A body whose own display chord is `own`, in a scene that asks for no
    /// less than `floor`, at coarseness `level`.
    fn of(own: f64, floor: f64, level: usize) -> Detail {
        let (grid, facet_cos) = LEVELS[level];
        Detail {
            chord: own.max(floor) * (1 << level) as f64,
            grid,
            facet_cos,
            coarse: level > 0 || floor > own,
        }
    }

    fn min_cell(&self) -> f64 {
        if self.coarse {
            MIN_CELL_CHORDS * self.chord
        } else {
            0.0
        }
    }
}

/// How far the border of a face may stand off its edges, in chords. Finer
/// than the face, because the lines of the edges are drawn along it and the
/// next face ends there too.
const BORDER_CHORDS: f64 = 0.1;

/// A triangle between points of the border that is narrower than this, in
/// chords, is not drawn.
const NO_WIDTH: f64 = 1e-3;

/// Rounds of refinement of a face, and the most points it may add.
const REFINE_ROUNDS: usize = 8;
const REFINE_POINTS: usize = 20_000;

fn f(p: Point3) -> [f32; 3] {
    [p.x() as f32, p.y() as f32, p.z() as f32]
}

fn class_of(s: &Segment) -> u32 {
    s.motion()
        .map_or(MotionClass::Cut, |m| MotionClass::of(m.motion)) as u32
}

/// The lines of `r` as the machine moves: the tool tip at `xyz`.
fn machine_lines(r: &ToolpathResult) -> Lines {
    let mut lines = Lines::default();
    for s in r.segments() {
        let class = class_of(s);
        let parts = match s {
            Segment::Arc { .. } | Segment::Helix { .. } => linearize(s, CHORD),
            _ => vec![s.clone()],
        };
        for p in &parts {
            if let (Some(a), Some(b)) = (p.start(), p.end()) {
                lines.push(f(a.xyz), f(b.xyz), class);
            }
        }
    }
    lines
}

/// The lines of a rotary toolpath in the part's frame: every move, rapids
/// and links included, turned by −A, with moves that turn A split so each
/// chord stands off the true path by at most `chord` mm.
fn part_lines(r: &ToolpathResult, chord: f64) -> Lines {
    let mut lines = Lines::default();
    for s in r.segments() {
        let class = class_of(s);
        let pts: Vec<[f32; 3]> = fluut_path::part_points(s, chord)
            .into_iter()
            .map(f)
            .collect();
        if let [p] = pts[..] {
            // A cycle: its point, as the machine drawing has it.
            lines.push(p, p, class);
        }
        lines.polyline(&pts, class);
    }
    lines
}

impl ToolpathLines {
    /// A toolpath of a three-axis or indexed Setup: in W, which for an
    /// indexed Setup is already the part turned by its index angle.
    pub fn new(r: &ToolpathResult) -> ToolpathLines {
        ToolpathLines::from_lines(machine_lines(r), None)
    }

    /// A toolpath of a rotary Setup: wrapped round the part by default
    /// (#44), with the machine-space drawing as the option. `chord` is the
    /// display chord of the Setup's bodies ([`SetupScene::chord`]).
    pub fn rotary(r: &ToolpathResult, chord: f64) -> ToolpathLines {
        ToolpathLines::from_lines(part_lines(r, chord), Some(machine_lines(r)))
    }

    fn from_lines(lines: Lines, machine: Option<Lines>) -> ToolpathLines {
        let b = Bounds::of(&lines.points);
        ToolpathLines {
            bounds: (!b.is_empty()).then_some(b),
            lines,
            machine,
        }
    }

    /// The drawing for `frame`: only a rotary toolpath has two.
    pub fn get(&self, frame: PathFrame) -> &Lines {
        match (frame, &self.machine) {
            (PathFrame::Machine, Some(m)) => m,
            _ => &self.lines,
        }
    }

    pub fn is_rotary(&self) -> bool {
        self.machine.is_some()
    }
}

impl SetupScene {
    /// The scene of a Setup's bodies, already in its work frame, with its
    /// stock box.
    pub fn new(geometry: &SetupGeometry, stock: Option<&Aabb3>) -> SetupScene {
        SetupScene::with_progress(geometry, stock, &|_, _| {})
    }

    /// As [`SetupScene::new`], telling `progress` how many of how many faces
    /// are meshed. A scene over [`TRIANGLE_BUDGET`] is meshed again, so the
    /// count may start over.
    pub fn with_progress(
        geometry: &SetupGeometry,
        stock: Option<&Aabb3>,
        progress: &(dyn Fn(usize, usize) + Sync),
    ) -> SetupScene {
        let mut s = SetupScene {
            stock: stock.map(Bounds::from_aabb),
            ..SetupScene::default()
        };
        let (mut flat, mut other) = (Vec::new(), Vec::new());
        let breps: Vec<Option<Cow<'_, BrepBody>>> = geometry
            .bodies
            .par_iter()
            .map(|body| match &body.geom {
                BodyGeom::Brep(b) => Some(with_pcurves(b)),
                BodyGeom::Wire(_) => None,
            })
            .collect();
        let mut meshes = mesh_faces(&breps, progress).into_iter();
        for (body, brep) in geometry.bodies.iter().zip(&breps) {
            let body_index = s.body_ids.len() as u32;
            s.body_ids.push(body.id.clone());
            match &body.geom {
                BodyGeom::Brep(_) => {
                    let b: &BrepBody = brep.as_deref().expect("a B-rep");
                    for face in b.pick_faces() {
                        let pick = s.faces.len() as u32;
                        s.faces.push(face_id(&body.id, face.id));
                        s.face_body.push(body_index);
                        // A curved face of a mesh has no surface.
                        let surface = b.pick_surface(&face);
                        let surface = surface.as_ref().map(|(s, sense)| (&**s, *sense));
                        s.face_kinds
                            .push(surface.map_or(FaceKind::Other, |x| FaceKind::of(x.0)));
                        s.face_dirs
                            .push(surface.and_then(|(s, sense)| face_dir(s, sense)));
                        s.face_geom.push(
                            surface.map_or(FaceGeom::Other, |(s, sense)| FaceGeom::of(s, sense)),
                        );
                        let start = s.mesh.positions.len() as u32;
                        if let Some(m) = meshes.next() {
                            s.mesh.append(m, pick);
                        }
                        s.mesh.ranges.push([start, s.mesh.positions.len() as u32]);
                    }
                    let base = s.edge_ids.len() as u32;
                    let drawn = b.from_mesh.then(|| drawn_edges(b));
                    for e in 0..b.edges.len() as u32 {
                        // A mesh draws only the borders of its faces; the
                        // other edges keep their pick index but no line.
                        let exact = b.edge_points(e, CHORD);
                        let pts: Vec<[f32; 3]> = if drawn.as_ref().is_none_or(|s| s[e as usize]) {
                            exact.iter().copied().map(f).collect()
                        } else {
                            Vec::new()
                        };
                        s.edge_ids.push(edge_id(&body.id, e));
                        let curve = b.edges[e as usize].curve;
                        s.edge_body.push(body_index);
                        s.edge_geom
                            .push(EdgeGeom::of(curve.map(|c| &b.curves[c as usize]), &exact));
                        s.edge_dirs
                            .push(curve.and_then(|c| line_dir(&b.curves[c as usize])));
                        s.edges.edge(&pts, 0);
                    }
                    brep_loops(b, base, &mut flat, &mut other);
                    if !b.from_mesh {
                        let mut pts: Vec<Point3> = b.vertices.iter().map(|v| v.p).collect();
                        pts.extend(b.curves.iter().filter_map(|c| match c {
                            Curve3::Circle { frame, .. } => Some(frame.origin),
                            _ => None,
                        }));
                        add_points(&mut s.points, &pts, body_index);
                    }
                }
                BodyGeom::Wire(w) => {
                    let base = s.edge_ids.len() as u32;
                    let mut ends = Vec::with_capacity(w.curves.len());
                    let mut snap = Vec::new();
                    // What the drawing hides is not drawn and not clicked.
                    let shown = w.curves.iter().enumerate();
                    for (i, c) in shown.filter(|(i, _)| !w.is_hidden(*i)) {
                        let exact: Vec<Point3> = c
                            .curve
                            .tessellate(c.range, CHORD)
                            .into_iter()
                            .map(|(_, p)| p)
                            .collect();
                        let pts: Vec<[f32; 3]> = exact.iter().copied().map(f).collect();
                        s.edge_body.push(body_index);
                        s.edge_geom.push(EdgeGeom::of(Some(&c.curve), &exact));
                        snap.extend(exact.first().copied());
                        snap.extend(exact.last().copied());
                        if let Curve3::Circle { frame, .. } = &c.curve {
                            snap.push(frame.origin);
                        }
                        s.edge_ids.push(edge_id(&body.id, w.number(i)));
                        s.edge_dirs.push(line_dir(&c.curve));
                        s.edges.edge(&pts, 1);
                        ends.push(pts.first().copied().zip(pts.last().copied()));
                    }
                    wire_loops(&ends, base, &mut other);
                    add_points(&mut s.points, &snap, body_index);
                }
            }
        }
        flat.extend(other);
        s.edge_loops = flat;
        s.chord = chord_of(&Bounds::of(&s.mesh.positions).union(&Bounds::of(&s.edges.points)));
        let b = Bounds::of(&s.mesh.positions)
            .union(&Bounds::of(&s.edges.points))
            .union(&s.stock.unwrap_or(Bounds::EMPTY));
        s.bounds = (!b.is_empty()).then_some(b);
        s
    }
}

/// `b` with p-curves: moving a body into W drops them, and the trim
/// polylines need them.
fn with_pcurves(b: &BrepBody) -> Cow<'_, BrepBody> {
    if b.pcurves.len() == b.coedges.len() {
        return Cow::Borrowed(b);
    }
    let mut owned = b.clone();
    fluut_topo::pcurve::compute(&mut owned);
    Cow::Owned(owned)
}

/// The mesh of every pick face of the bodies, in order, on all cores. Each
/// body is meshed for its own size and for that of all of them together,
/// and more coarsely while there are more than [`TRIANGLE_BUDGET`]
/// triangles.
fn mesh_faces(
    breps: &[Option<Cow<'_, BrepBody>>],
    progress: &(dyn Fn(usize, usize) + Sync),
) -> Vec<Mesh> {
    let mut all = Bounds::EMPTY;
    let mut jobs = Vec::new();
    for b in breps.iter().flatten() {
        for v in &b.vertices {
            all.add(f(v.p));
        }
        let own = display_chord(b);
        jobs.extend(b.pick_faces().map(|face| (&**b, own, face)));
    }
    let floor = if all.is_empty() {
        0.0
    } else {
        diagonal(&all) * SCENE_CHORD_FRACTION
    };
    let mut level = 0;
    loop {
        let last = level + 1 == LEVELS.len();
        let (triangles, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let meshes: Vec<Mesh> = jobs
            .par_iter()
            .map(|(b, own, face)| {
                let mut m = Mesh::default();
                // Once over, the rest is meshed again anyway.
                if last || b.from_mesh || triangles.load(Ordering::Relaxed) <= TRIANGLE_BUDGET {
                    let detail = Detail::of(*own, floor, level);
                    for &fi in face.faces.iter() {
                        face_mesh(b, fi, 0, &detail, &mut m);
                    }
                    if !b.from_mesh {
                        triangles.fetch_add(m.indices.len() / 3, Ordering::Relaxed);
                    }
                    progress(done.fetch_add(1, Ordering::Relaxed) + 1, jobs.len());
                }
                m
            })
            .collect();
        // Triangles of a mesh body are what they are: no level helps them,
        // and they do not coarsen the exact bodies beside them.
        let exact: usize = (jobs.iter().zip(&meshes))
            .filter(|(j, _)| !j.0.from_mesh)
            .map(|(_, m)| m.indices.len() / 3)
            .sum();
        let complete = done.load(Ordering::Relaxed) == jobs.len();
        if last || (complete && exact <= TRIANGLE_BUDGET) {
            return meshes;
        }
        level += 1;
    }
}

/// Adds `pts` of body `body` to the Measure points, without repeats, up to
/// [`MAX_SNAP`] in all.
fn add_points(out: &mut Vec<MeasurePoint>, pts: &[Point3], body: u32) {
    let mut seen = std::collections::BTreeSet::new();
    for p in pts {
        let key = arr(*p).map(|v| (v * 1e4).round() as i64);
        if out.len() < MAX_SNAP && seen.insert(key) {
            out.push(MeasurePoint { at: arr(*p), body });
        }
    }
}

/// The tag of the lines of fixtures in [`SetupScene::edges`].
pub const FIXTURE_TAG: u32 = 3;
/// Segments of a circle of a chuck or tailstock.
const FIXTURE_SEGMENTS: usize = 48;
/// Lines along a chuck or tailstock, between the circles.
const FIXTURE_RIBS: usize = 8;

impl SetupScene {
    /// Adds the wire frames of a Setup's `fixtures` in W, for the stock as
    /// it is `held`: a chuck at the start of the stock, a tailstock at its
    /// end, each clamp as its box and each vise as its two jaws. Those that
    /// turn with A are turned by the index angle, the way the part is. They
    /// are not pickable and not in the bounds.
    pub fn add_fixtures(&mut self, fixtures: &[Fixture], held: &Held) {
        self.edges
            .points
            .extend(fixture_lines(fixtures, held).points);
        self.edges.tag.resize(self.edges.points.len(), FIXTURE_TAG);
    }
}

/// The line list (pairs of points) of the fixtures; see
/// [`SetupScene::add_fixtures`].
pub fn fixture_lines(fixtures: &[Fixture], held: &Held) -> Lines {
    let mut out = Lines::default();
    for f in fixtures {
        for shape in FixtureShape::of(f, held) {
            if let FixtureShape::Revolved { x, r, .. } = shape {
                revolved_lines(&mut out, x, r);
            }
        }
        // The boxes as they are, not the boxes that bound them once turned.
        let (boxes, deg) = held.boxes(f);
        for (min, max) in boxes {
            box_lines(&mut out, min, max, deg);
        }
    }
    out
}

/// A cylinder or cone about X between `x.0` and `x.1`, of radius `r.0` at
/// the first and `r.1` at the second.
fn revolved_lines(out: &mut Lines, x: (f64, f64), r: (f64, f64)) {
    let ring = |x: f64, r: f64, k: usize| {
        let a = k as f64 * std::f64::consts::TAU / FIXTURE_SEGMENTS as f64;
        [
            x as f32,
            (r * libm::cos(a)) as f32,
            (r * libm::sin(a)) as f32,
        ]
    };
    for k in 0..FIXTURE_SEGMENTS {
        out.push(ring(x.0, r.0, k), ring(x.0, r.0, k + 1), FIXTURE_TAG);
        out.push(ring(x.1, r.1, k), ring(x.1, r.1, k + 1), FIXTURE_TAG);
    }
    for k in 0..FIXTURE_RIBS {
        let k = k * FIXTURE_SEGMENTS / FIXTURE_RIBS;
        out.push(ring(x.0, r.0, k), ring(x.1, r.1, k), FIXTURE_TAG);
    }
}

/// The twelve edges of a box turned by `deg` degrees about X.
fn box_lines(out: &mut Lines, min: [f64; 3], max: [f64; 3], deg: f64) {
    let (sn, cs) = fluut_cam::stock::sin_cos_deg(deg);
    let corner = |i: usize| {
        let p = |a: usize| if i >> a & 1 == 0 { min[a] } else { max[a] };
        let (y, z) = (p(1), p(2));
        [
            p(0) as f32,
            (cs * y - sn * z) as f32,
            (sn * y + cs * z) as f32,
        ]
    };
    for (a, b) in [
        (0, 1),
        (2, 3),
        (4, 5),
        (6, 7),
        (0, 2),
        (1, 3),
        (4, 6),
        (5, 7),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ] {
        out.push(corner(a), corner(b), FIXTURE_TAG);
    }
}

/// The vertices and circle or arc centres of the exact bodies of `g`, in
/// the frame of `g`, without repeats. Mesh bodies are left out: every
/// triangle corner would be one.
pub fn snap_points(g: &SetupGeometry) -> Vec<[f64; 3]> {
    let mut out: Vec<[f64; 3]> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut add = |p: Point3| {
        let key = [p.x(), p.y(), p.z()].map(|v| (v * 1e4).round() as i64);
        if out.len() < MAX_SNAP && seen.insert(key) {
            out.push([p.x(), p.y(), p.z()]);
        }
    };
    for body in &g.bodies {
        match &body.geom {
            BodyGeom::Brep(b) if !b.from_mesh => {
                for v in &b.vertices {
                    add(v.p);
                }
                for c in &b.curves {
                    if let Curve3::Circle { frame, .. } = c {
                        add(frame.origin);
                    }
                }
            }
            BodyGeom::Wire(w) => {
                for c in &w.curves {
                    if let Curve3::Circle { frame, .. } = &c.curve {
                        add(frame.origin);
                    }
                    let pts = c.curve.tessellate(c.range, CHORD);
                    if let (Some(a), Some(z)) = (pts.first(), pts.last()) {
                        add(a.1);
                        add(z.1);
                    }
                }
            }
            BodyGeom::Brep(_) => {}
        }
    }
    out
}

/// For each edge of a mesh body, whether it is drawn: the borders of its
/// faces, as a user picks them, and the creases that end inside one.
pub(crate) fn drawn_edges(b: &BrepBody) -> Vec<bool> {
    let mut out = border_edges(b);
    let mut first: Vec<Option<Vec3>> = vec![None; b.edges.len()];
    for face in &b.faces {
        let Surface::Plane { frame } = &b.surfaces[face.surface as usize] else {
            continue;
        };
        let n = frame.z.get();
        for &l in &face.loops {
            for &c in &b.loops[l as usize].coedges {
                let e = b.coedges[c as usize].edge as usize;
                match first[e] {
                    None => first[e] = Some(n),
                    Some(m) => out[e] |= m.dot(n) < SMOOTH_COS,
                }
            }
        }
    }
    out
}

/// The face loops of a B-rep with more than one edge, as pick indices. The
/// faces of a mesh are its regions, with the rings of their borders.
fn brep_loops(b: &BrepBody, base: u32, flat: &mut Vec<Vec<u32>>, other: &mut Vec<Vec<u32>>) {
    if b.from_mesh {
        for pick in b.pick_faces() {
            let surface = b.pick_surface(&pick);
            let horizontal = surface.is_some_and(|s| is_horizontal_plane(&s.0));
            let out = if horizontal { &mut *flat } else { &mut *other };
            for ring in rings(b, &pick.faces) {
                if ring.len() > 1 {
                    out.push(ring.iter().map(|x| base + x.1).collect());
                }
            }
        }
        return;
    }
    for face in &b.faces {
        let horizontal = is_horizontal_plane(&b.surfaces[face.surface as usize]);
        for &l in &face.loops {
            let edges: Vec<u32> = b.loops[l as usize]
                .coedges
                .iter()
                .map(|&c| base + b.coedges[c as usize].edge)
                .collect();
            if edges.len() > 1 {
                if horizontal { &mut *flat } else { &mut *other }.push(edges);
            }
        }
    }
}

/// A curve end, to the thousandth of a mm.
fn end_key(p: [f32; 3]) -> [i64; 3] {
    p.map(|v| (f64::from(v) * 1000.0).round() as i64)
}

/// Closed chains of wire curves whose ends meet, by walking from each
/// unused curve. `ends` are `(first, last)` of each curve.
fn wire_loops(ends: &[Option<([f32; 3], [f32; 3])>], base: u32, out: &mut Vec<Vec<u32>>) {
    let mut at: BTreeMap<[i64; 3], Vec<usize>> = BTreeMap::new();
    for (i, e) in ends.iter().enumerate() {
        if let Some((a, b)) = e {
            at.entry(end_key(*a)).or_default().push(i);
            at.entry(end_key(*b)).or_default().push(i);
        }
    }
    let mut used = vec![false; ends.len()];
    for start in 0..ends.len() {
        let Some((first, mut tip)) = ends[start] else {
            continue;
        };
        if used[start] || end_key(first) == end_key(tip) {
            continue;
        }
        let goal = end_key(first);
        let mut chain = vec![start];
        used[start] = true;
        while end_key(tip) != goal {
            let next = at[&end_key(tip)]
                .iter()
                .copied()
                .find(|&i| !used[i] && ends[i].is_some());
            let Some(n) = next else {
                break;
            };
            let Some((a, b)) = ends[n] else {
                break;
            };
            used[n] = true;
            chain.push(n);
            tip = if end_key(a) == end_key(tip) { b } else { a };
        }
        if end_key(tip) == goal && chain.len() > 1 {
            out.push(chain.into_iter().map(|i| base + i as u32).collect());
        }
    }
}

/// The trim region of a face in (u, v).
enum Region {
    /// Closed loop polylines; a point is inside when an odd number of them
    /// wind round it.
    Loops(Vec<Vec<Point2>>),
    /// A loop wraps round the surface (a band): the whole (u, v) box.
    Band,
}

impl Region {
    fn contains(&self, p: Point2) -> bool {
        match self {
            Region::Band => true,
            Region::Loops(ls) => ls.iter().filter(|l| winding(l, p) != 0).count() % 2 == 1,
        }
    }
}

/// Adds the triangles of face `fi` to `mesh`. Faces whose loops have no
/// p-curves are skipped (their edges still show).
fn face_mesh(b: &BrepBody, fi: u32, pick: u32, detail: &Detail, mesh: &mut Mesh) {
    let face = &b.faces[fi as usize];
    if b.from_mesh {
        return triangle(b, fi, pick, mesh);
    }
    let Some(loops) = face
        .loops
        .iter()
        .map(|&l| loop_polyline(b, fi, l, detail.chord * BORDER_CHORDS))
        .collect::<Option<Vec<_>>>()
    else {
        return;
    };
    let pts: Vec<Point2> = loops
        .iter()
        .flat_map(|l| l.points.iter().copied())
        .collect();
    if pts.len() < 3 {
        return;
    }
    let surface = &b.surfaces[face.surface as usize];
    let mut loops = loops;
    if detail.coarse {
        for l in &mut loops {
            l.points = thinned(surface, std::mem::take(&mut l.points), detail.chord);
        }
    }
    let region = if loops.iter().any(|l| l.wraps) {
        Region::Band
    } else {
        Region::Loops(
            loops
                .into_iter()
                .map(|l| l.points)
                .filter(|p| p.len() >= 3)
                .collect(),
        )
    };
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in &pts {
        lo = [lo[0].min(p.x()), lo[1].min(p.y())];
        hi = [hi[0].max(p.x()), hi[1].max(p.y())];
    }
    let span = [hi[0] - lo[0], hi[1] - lo[1]];
    if !span.iter().all(|s| *s > 0.0 && s.is_finite()) {
        return;
    }
    let flip = !face.same_sense;
    for tri in trim_triangles(surface, &region, lo, span, detail) {
        for (u, v) in tri {
            let n = surface.normal(u, v).map_or([0.0, 0.0, 1.0], |n| {
                let n = n.get();
                let s = if flip { -1.0 } else { 1.0 };
                [(s * n.x()) as f32, (s * n.y()) as f32, (s * n.z()) as f32]
            });
            mesh.indices.push(mesh.positions.len() as u32);
            mesh.positions.push(f(surface.eval(u, v)));
            mesh.normals.push(n);
            mesh.face.push(pick);
        }
    }
}

/// Adds face `fi` of a mesh body, which is a triangle already, to `mesh`.
fn triangle(b: &BrepBody, fi: u32, pick: u32, mesh: &mut Mesh) {
    let face = &b.faces[fi as usize];
    let Surface::Plane { frame } = &b.surfaces[face.surface as usize] else {
        return;
    };
    let corners: Vec<Point3> = face
        .loops
        .iter()
        .flat_map(|&l| &b.loops[l as usize].coedges)
        .map(|&c| b.vertices[b.coedge_ends(c).0 as usize].p)
        .collect();
    let [p, q, r] = corners[..] else { return };
    let n = frame.z.get();
    // The loops of a mirrored body run clockwise.
    let tri = if (q - p).cross(r - p).dot(n) < 0.0 {
        [p, r, q]
    } else {
        [p, q, r]
    };
    for c in tri {
        mesh.indices.push(mesh.positions.len() as u32);
        mesh.positions.push(f(c));
        mesh.normals
            .push([n.x() as f32, n.y() as f32, n.z() as f32]);
        mesh.face.push(pick);
    }
}

/// The 3-D lengths of the surface along u and along v across the box
/// `lo + [0, span]`: the longest of five lines in each direction.
fn lengths(s: &Surface, lo: [f64; 2], span: [f64; 2]) -> [f64; 2] {
    const N: usize = 4;
    let at = |i: usize, j: usize| {
        s.eval(
            lo[0] + span[0] * i as f64 / N as f64,
            lo[1] + span[1] * j as f64 / N as f64,
        )
    };
    let (mut len_u, mut len_v) = (0.0f64, 0.0f64);
    for k in 0..=N {
        let (mut along_u, mut along_v) = (0.0, 0.0);
        for m in 0..N {
            along_u += at(m, k).distance(at(m + 1, k));
            along_v += at(k, m).distance(at(k, m + 1));
        }
        len_u = len_u.max(along_u);
        len_v = len_v.max(along_v);
    }
    [len_u, len_v]
}

/// Cells along u and v over the face's `(u, v)` box, from the 3-D lengths
/// of the surface across the box: up to [`GRID`] along the longer
/// direction and proportionally fewer (at least one) along the shorter.
/// The parameter ranges alone mislead: SolidWorks writes B-spline faces
/// whose u range is a thousandth of their v range for a square patch.
fn cell_counts(s: &Surface, lo: [f64; 2], span: [f64; 2], detail: &Detail) -> [usize; 2] {
    let [len_u, len_v] = lengths(s, lo, span);
    let longest = len_u.max(len_v);
    if !(longest > 0.0 && longest.is_finite()) {
        return [detail.grid; 2];
    }
    let smallest = detail.min_cell();
    let n = |len: f64| {
        let n = (detail.grid as f64 * len / longest).ceil();
        // Zero, and so no limit, for a body that is not coarsened.
        let n = if smallest > 0.0 {
            n.min((len / smallest).ceil())
        } else {
            n
        };
        (n as usize).clamp(1, detail.grid)
    };
    [n(len_u), n(len_v)]
}

/// The triangles, in `(u, v)`, of the trim region over the box
/// `lo + [0, span]`. The loops' polylines are constraint edges of a
/// Delaunay triangulation, with the grid points of [`cell_counts`] that lie
/// inside the region; the triangles whose centroid is inside are kept. It
/// works in `(u, v)` scaled by the surface's 3-D lengths, so a face whose
/// parameter ranges differ by a thousand times still gets well-shaped
/// triangles.
fn trim_triangles(
    surface: &Surface,
    region: &Region,
    lo: [f64; 2],
    span: [f64; 2],
    detail: &Detail,
) -> Vec<[(f64, f64); 3]> {
    let chord = detail.chord;
    type P = spade::Point2<f64>;
    let [len_u, len_v] = lengths(surface, lo, span);
    let longest = len_u.max(len_v);
    let longest = if longest > 0.0 && longest.is_finite() {
        longest
    } else {
        1.0
    };
    // Roughly mm along u and v; a direction that collapses (a pole) keeps a
    // small length so its points stay apart.
    let k = [len_u, len_v].map(|l| {
        if l.is_finite() {
            l.max(longest * 1e-3)
        } else {
            longest
        }
    });
    let scale = [k[0] / span[0], k[1] / span[1]];
    let to = |u: f64, v: f64| P::new((u - lo[0]) * scale[0], (v - lo[1]) * scale[1]);
    let back = |p: P| (lo[0] + p.x / scale[0], lo[1] + p.y / scale[1]);

    let [nu, nv] = cell_counts(surface, lo, span, detail);
    let cell = [k[0] / nu as f64, k[1] / nv as f64];
    // The loops in scaled (u, v), their long segments split to the cell
    // size so the border triangles are no longer than the inner ones.
    let step = cell[0].max(cell[1]);
    let loops: Vec<Vec<P>> = match region {
        Region::Loops(ls) => ls
            .iter()
            .map(|l| {
                let mut out = Vec::with_capacity(l.len());
                for (i, a) in l.iter().enumerate() {
                    let z = l[(i + 1) % l.len()];
                    let (a, z) = (to(a.x(), a.y()), to(z.x(), z.y()));
                    let n = (((a.x - z.x).powi(2) + (a.y - z.y).powi(2)).sqrt() / step)
                        .ceil()
                        .max(1.0) as usize;
                    out.extend((0..n.min(10_000)).map(|m| {
                        let t = m as f64 / n as f64;
                        P::new(a.x + (z.x - a.x) * t, a.y + (z.y - a.y) * t)
                    }));
                }
                out
            })
            .collect(),
        Region::Band => Vec::new(),
    };
    let mut cdt = ConstrainedDelaunayTriangulation::<P>::new();
    for l in &loops {
        let handles: Vec<_> = l.iter().filter_map(|&p| cdt.insert(p).ok()).collect();
        for (i, &a) in handles.iter().enumerate() {
            let z = handles[(i + 1) % handles.len()];
            if a != z {
                // Leaves out an edge that crosses one already in (a loop
                // that touches itself); the centroid test still trims there.
                cdt.try_add_constraint(a, z);
            }
        }
    }
    let border = cdt.num_vertices();
    let near = NEAR_LOOP * cell[0].min(cell[1]);
    let segments: Vec<[P; 2]> = loops
        .iter()
        .flat_map(|l| (0..l.len()).map(move |i| [l[i], l[(i + 1) % l.len()]]))
        .collect();
    for i in 0..=nu {
        for j in 0..=nv {
            let q = P::new(i as f64 * cell[0], j as f64 * cell[1]);
            let (u, v) = back(q);
            if !region.contains(Point2::new(u, v))
                || segments.iter().any(|s| segment_distance(q, s) < near)
            {
                continue;
            }
            let _ = cdt.insert(q);
        }
    }
    // The points of the loops were added first.
    let on_loops = |t: &spade::handles::FaceHandle<'_, spade::handles::InnerTag, P, _, _, _>| {
        t.vertices().iter().all(|v| v.index() < border)
    };
    // A border that is straight in (u, v) to the last digits has triangles
    // with no width between its own points. Whether they are inside is up to
    // rounding, and where the border bends in space their long side cuts
    // straight across (#235).
    let has_width = |[a, b, c]: &[P; 3]| {
        let longest = [(a, b), (b, c), (c, a)]
            .map(|(p, q)| libm::hypot(p.x - q.x, p.y - q.y))
            .into_iter()
            .fold(0.0, f64::max);
        let area2 = ((b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y)).abs();
        area2 > longest * chord * NO_WIDTH
    };
    let inside = |cdt: &ConstrainedDelaunayTriangulation<P>| -> Vec<[P; 3]> {
        cdt.inner_faces()
            .filter(|t| !on_loops(t) || has_width(&t.positions()))
            .map(|t| t.positions())
            .filter(|[a, b, c]| {
                let (u, v) = back(P::new((a.x + b.x + c.x) / 3.0, (a.y + b.y + c.y) / 3.0));
                region.contains(Point2::new(u, v))
            })
            .collect()
    };
    // Refinement: a point at the centroid of each triangle that stands off
    // the surface by more than `chord` (at its centroid or the middle of a
    // side) or across which the surface turns more than FACET_COS allows.
    let at = |p: P| {
        let (u, v) = back(p);
        surface.eval(u, v)
    };
    // The cosine of the turn of the surface normal from `a` to `b`.
    let turn = |a: P, b: P| {
        let (ua, va) = back(a);
        let (ub, vb) = back(b);
        match (surface.normal(ua, va), surface.normal(ub, vb)) {
            (Some(n), Some(m)) => n.get().dot(m.get()),
            _ => 1.0,
        }
    };
    let mid = |a: P, b: P| P::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    let mut added = 0;
    for _ in 0..REFINE_ROUNDS {
        let mut wanted = Vec::new();
        for [a, b, c] in inside(&cdt) {
            let (pa, pb, pc) = (at(a), at(b), at(c));
            let centroid = P::new((a.x + b.x + c.x) / 3.0, (a.y + b.y + c.y) / 3.0);
            let flat = Point3::new(
                (pa.x() + pb.x() + pc.x()) / 3.0,
                (pa.y() + pb.y() + pc.y()) / 3.0,
                (pa.z() + pb.z() + pc.z()) / 3.0,
            );
            let sag = [(a, b, pa, pb), (b, c, pb, pc), (c, a, pc, pa)]
                .iter()
                .map(|&(x, y, px, py)| {
                    at(mid(x, y)).distance(Point3::new(
                        (px.x() + py.x()) / 2.0,
                        (px.y() + py.y()) / 2.0,
                        (px.z() + py.z()) / 2.0,
                    ))
                })
                .fold(at(centroid).distance(flat), f64::max);
            let bent = turn(a, b).min(turn(b, c)).min(turn(c, a)) < detail.facet_cos
                && (!detail.coarse || sag > chord / 4.0);
            if sag > chord || bent {
                wanted.push(centroid);
            }
        }
        if wanted.is_empty() || added >= REFINE_POINTS {
            break;
        }
        for q in wanted.into_iter().take(REFINE_POINTS - added) {
            if cdt.insert(q).is_ok() {
                added += 1;
            }
        }
    }
    inside(&cdt)
        .into_iter()
        .map(|[a, b, c]| [back(a), back(b), back(c)])
        .collect()
}

/// The points of a loop, thinned so that the drawn border stays within
/// `tol` mm of the true one: a point is kept when leaving it out would move
/// the border by more (Douglas and Peucker, measured on the surface).
fn thinned(s: &Surface, points: Vec<Point2>, tol: f64) -> Vec<Point2> {
    let n = points.len();
    if n <= 4 {
        return points;
    }
    let at = |p: Point2| s.eval(p.x(), p.y());
    let pts: Vec<Point3> = points.iter().map(|&p| at(p)).collect();
    // The ring from the first point to itself, cut in two at the point
    // farthest from it.
    let far = (1..n)
        .max_by(|&a, &b| pts[0].distance(pts[a]).total_cmp(&pts[0].distance(pts[b])))
        .unwrap_or(n / 2);
    let mut keep = vec![false; n];
    (keep[0], keep[far]) = (true, true);
    let mut spans = vec![(0, far), (far, n)];
    while let Some((a, z)) = spans.pop() {
        let (p, q) = (points[a], points[z % n]);
        let (du, dv) = (q.x() - p.x(), q.y() - p.y());
        let (from, along) = (pts[a], pts[z % n] - pts[a]);
        let len2 = along.dot(along);
        let off = |i: usize| {
            // From the chord in space, and from the surface under the
            // straight line in (u, v), which is what is drawn.
            let t = if len2 > 0.0 {
                ((pts[i] - from).dot(along) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let on_chord = pts[i].distance(from + along * t);
            let uv2 = du * du + dv * dv;
            let t = if uv2 > 0.0 {
                (((points[i].x() - p.x()) * du + (points[i].y() - p.y()) * dv) / uv2)
                    .clamp(0.0, 1.0)
            } else {
                0.0
            };
            let under = at(Point2::new(p.x() + du * t, p.y() + dv * t));
            on_chord.max(pts[i].distance(under))
        };
        let worst = (a + 1..z)
            .map(|i| (off(i), i))
            .max_by(|x, y| x.0.total_cmp(&y.0));
        if let Some((d, i)) = worst
            && d > tol
        {
            keep[i] = true;
            spans.extend([(a, i), (i, z)]);
        }
    }
    let out: Vec<Point2> = (points.iter().zip(&keep))
        .filter_map(|(p, k)| k.then_some(*p))
        .collect();
    // A loop that thins to nothing (a sliver narrower than the chord) stays
    // as it was.
    let area = |l: &[Point2]| {
        (0..l.len())
            .map(|i| {
                let (a, b) = (l[i], l[(i + 1) % l.len()]);
                a.x() * b.y() - b.x() * a.y()
            })
            .sum::<f64>()
            .abs()
    };
    if out.len() < 3 || area(&out) < 0.8 * area(&points) {
        return points;
    }
    out
}

/// The display chord tolerance of `b`: [`CHORD_FRACTION`] of the diagonal
/// of its vertices' box, at least [`MIN_CHORD`].
fn display_chord(b: &BrepBody) -> f64 {
    let mut bounds = Bounds::EMPTY;
    for v in &b.vertices {
        bounds.add(f(v.p));
    }
    chord_of(&bounds)
}

/// The display chord of geometry within `bounds`: [`CHORD_FRACTION`] of
/// its diagonal, at least [`MIN_CHORD`]; 0.05 mm when there is none.
fn chord_of(bounds: &Bounds) -> f64 {
    if bounds.is_empty() {
        return 0.05;
    }
    (diagonal(bounds) * CHORD_FRACTION).max(MIN_CHORD)
}

fn diagonal(b: &Bounds) -> f64 {
    (0..3)
        .map(|i| f64::from(b.max[i] - b.min[i]).powi(2))
        .sum::<f64>()
        .sqrt()
}

/// The distance from `p` to the segment `s`.
fn segment_distance(p: spade::Point2<f64>, s: &[spade::Point2<f64>; 2]) -> f64 {
    let [a, z] = *s;
    let (dx, dy) = (z.x - a.x, z.y - a.y);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    ((a.x + t * dx - p.x).powi(2) + (a.y + t * dy - p.y).powi(2)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One rectangular B-spline face, `w` by `h` mm, whose u parameter runs
    /// over `[0, du]` and v over `[0, 1]`, with its four edges and p-curves.
    fn stretched_face(w: f64, h: f64, du: f64) -> BrepBody {
        let p = |x, y| Point3::new(x, y, 0.0);
        polygon_face(w, h, du, &[p(0.0, 0.0), p(w, 0.0), p(w, h), p(0.0, h)])
    }

    /// A planar B-spline patch `w` by `h` mm (u over `[0, du]`, v over
    /// `[0, 1]`) trimmed by the polygon `corners`, with p-curves.
    fn polygon_face(w: f64, h: f64, du: f64, corners: &[Point3]) -> BrepBody {
        use fluut_geom::{BSplineSurface, Interval, UnitVec3, Vec3};
        use fluut_topo::brep::{Coedge, Edge, Face, Loop, Shell, Vertex};
        let p = |x, y| Point3::new(x, y, 0.0);
        let s = BSplineSurface::new(
            1,
            1,
            vec![0.0, 0.0, du, du],
            vec![0.0, 0.0, 1.0, 1.0],
            vec![p(0.0, 0.0), p(0.0, h), p(w, 0.0), p(w, h)],
            2,
            2,
            None,
        )
        .unwrap();
        let n = corners.len() as u32;
        let mut b = BrepBody {
            name: "polygon".into(),
            tol_model: 1e-5,
            surfaces: vec![Surface::BSpline(std::sync::Arc::new(s))],
            vertices: corners.iter().map(|&p| Vertex { p }).collect(),
            ..BrepBody::default()
        };
        for i in 0..n {
            let (a, z) = (corners[i as usize], corners[(i + 1) as usize % n as usize]);
            let d = z - a;
            let dir = UnitVec3::new(Vec3::new(d.x(), d.y(), d.z())).unwrap();
            b.curves.push(Curve3::line(a, dir));
            b.edges.push(Edge {
                curve: Some(i),
                range: Interval::new(0.0, d.length()).unwrap(),
                v0: i,
                v1: (i + 1) % n,
            });
            b.coedges.push(Coedge {
                edge: i,
                forward: true,
            });
        }
        b.loops.push(Loop {
            outer: true,
            coedges: (0..n).collect(),
        });
        b.faces.push(Face {
            surface: 0,
            same_sense: true,
            loops: vec![0],
        });
        b.shells.push(Shell {
            faces: vec![0],
            closed: false,
        });
        fluut_topo::pcurve::compute(&mut b);
        b
    }

    /// `n` flat 5 mm square bodies spread over a `spread` mm square.
    fn many_small_bodies(n: usize, spread: f64) -> fluut_cam::geometry::SetupGeometry {
        use fluut_cam::geometry::{BodyGeom, SetupBody, SetupGeometry};
        let side = (1..).find(|k| k * k >= n).unwrap();
        let step = spread / side as f64;
        let bodies = (0..n)
            .map(|i| {
                let at = [(i % side) as f64 * step, (i / side) as f64 * step];
                let a = fluut_geom::Affine::translation(Vec3::new(at[0], at[1], 0.0));
                let body = SetupBody {
                    id: format!("b-{i}"),
                    geom: BodyGeom::Brep(stretched_face(5.0, 5.0, 1.0)),
                };
                SetupGeometry::transformed(&[body], &a)
                    .unwrap()
                    .bodies
                    .remove(0)
            })
            .collect();
        SetupGeometry { bodies }
    }

    #[test]
    fn many_small_bodies_in_a_large_space_keep_to_the_triangle_budget() {
        let s = SetupScene::new(&many_small_bodies(2000, 2000.0), None);
        let triangles = s.mesh.indices.len() / 3;
        assert!(triangles <= TRIANGLE_BUDGET, "{triangles}");
        // Every body is still drawn, with its whole area, and in its place.
        assert!(s.mesh.ranges.iter().all(|r| r[1] > r[0]));
        let a = mesh_area(&s.mesh);
        assert!((a - 2000.0 * 25.0).abs() < 100.0, "{a}");
        assert!(s.mesh.face.windows(2).all(|w| w[0] <= w[1]));
    }

    #[test]
    fn a_small_body_far_from_the_others_is_drawn_more_coarsely() {
        let alone = SetupScene::new(&many_small_bodies(1, 1.0), None);
        let two = SetupScene::new(&many_small_bodies(2, 2000.0), None);
        assert!(two.mesh.indices.len() / 2 < alone.mesh.indices.len() / 4);
    }

    fn mesh_area(m: &Mesh) -> f64 {
        let p = |i: u32| {
            let q = m.positions[i as usize];
            Point3::new(f64::from(q[0]), f64::from(q[1]), f64::from(q[2]))
        };
        m.indices
            .chunks(3)
            .map(|t| 0.5 * (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0])).length())
            .sum()
    }

    #[test]
    fn a_face_with_a_narrow_parameter_range_is_drawn_whole() {
        // SolidWorks writes B-spline faces whose u range is a thousandth of
        // their v range; square (u, v) cells were wider than the face.
        for du in [1.0, 1e-3, 1e-5] {
            let b = stretched_face(10.0, 10.0, du);
            let mut m = Mesh::default();
            face_mesh(&b, 0, 0, &Detail::of(display_chord(&b), 0.0, 0), &mut m);
            let a = mesh_area(&m);
            assert!((a - 100.0).abs() < 0.5, "du {du}: area {a}");
        }
    }

    /// #235: with a fixed number of points for each edge the corners of the
    /// drawn border were centimetres off the edge, and triangles were
    /// missing where it cut across itself.
    #[test]
    fn a_face_inside_one_long_spline_is_drawn_whole() {
        let b = fluut_topo::synth::horned_face();
        let (c, range) = (&b.curves[0], b.edges[0].range);
        let edge: Vec<Point3> = (0..20_000)
            .map(|i| c.eval(range.at(f64::from(i) / 20_000.0)))
            .collect();
        let exact = 0.5
            * (0..edge.len())
                .map(|i| {
                    let (p, q) = (edge[i], edge[(i + 1) % edge.len()]);
                    p.x() * q.y() - q.x() * p.y()
                })
                .sum::<f64>()
                .abs();
        for level in 0..LEVELS.len() {
            let detail = Detail::of(display_chord(&b), 0.0, level);
            let mut m = Mesh::default();
            face_mesh(&b, 0, 0, &detail, &mut m);
            // A strip along the 2.7 m of the edge.
            let off = (mesh_area(&m) - exact).abs() / 2700.0;
            assert!(off < 0.5 * detail.chord, "level {level}: {off} mm");
        }
    }

    /// Seen in a STEP file (#235): a border that is straight in (u, v), but
    /// not quite along an axis, so its points are on it only to the last
    /// digits. On a rounding the triangles without width between them were
    /// drawn as large flat ones, up to 69 mm off the surface.
    #[test]
    fn a_straight_border_has_no_triangles_without_width() {
        let up = Vec3::new(0.0, 0.0, 1.0);
        let origin = Point3::new(0.0, 0.0, 0.0);
        let frame = fluut_geom::Frame::new(origin, up, Vec3::new(1.0, 0.0, 0.0)).unwrap();
        let tilt = 3e-8;
        let mut border: Vec<Point2> = (0..=48)
            .map(|i| f64::from(i) / 48.0)
            .map(|f| Point2::new(-tilt * f, 38.0 - 10.0 * f))
            .collect();
        border.extend([Point2::new(1.0, 28.0), Point2::new(1.0, 38.0)]);
        let tris = trim_triangles(
            &Surface::Plane { frame },
            &Region::Loops(vec![border]),
            [-tilt, 28.0],
            [1.0 + tilt, 10.0],
            &Detail::of(0.1, 0.0, 0),
        );
        assert!(!tris.is_empty());
        for t in tris {
            assert!(t.iter().any(|p| p.0 > 1e-6), "{t:?}");
        }
    }

    #[test]
    fn a_narrow_corner_of_a_face_is_drawn_to_its_tip() {
        // A wedge with a 1.7 degree corner at the origin: the grid cells
        // near the tip are wider than the wedge.
        let p = |x, y| Point3::new(x, y, 0.0);
        let b = polygon_face(
            100.0,
            100.0,
            1.0,
            &[p(0.0, 0.0), p(100.0, 0.0), p(100.0, 3.0)],
        );
        let mut m = Mesh::default();
        face_mesh(&b, 0, 0, &Detail::of(display_chord(&b), 0.0, 0), &mut m);
        let area = mesh_area(&m);
        assert!((area - 150.0).abs() < 0.15, "area {area}");
        let tip = m
            .positions
            .iter()
            .map(|q| {
                Point3::new(f64::from(q[0]), f64::from(q[1]), f64::from(q[2])).distance(p(0.0, 0.0))
            })
            .fold(f64::INFINITY, f64::min);
        assert!(tip < 1e-3, "the mesh stops {tip} mm short of the tip");
    }

    #[test]
    fn a_face_with_a_hole_keeps_the_hole_open() {
        // A square with a square hole, the hole loop running the other way.
        let p = |x, y| Point3::new(x, y, 0.0);
        let mut b = polygon_face(
            10.0,
            10.0,
            1.0,
            &[p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0), p(0.0, 10.0)],
        );
        let hole = polygon_face(
            10.0,
            10.0,
            1.0,
            &[p(3.0, 3.0), p(3.0, 7.0), p(7.0, 7.0), p(7.0, 3.0)],
        );
        let (nv, nc, ne, nl) = (
            b.vertices.len() as u32,
            b.curves.len() as u32,
            b.edges.len() as u32,
            b.coedges.len() as u32,
        );
        b.vertices.extend(hole.vertices.iter().cloned());
        b.curves.extend(hole.curves.iter().cloned());
        for e in &hole.edges {
            let mut e = e.clone();
            e.curve = e.curve.map(|c| c + nc);
            e.v0 += nv;
            e.v1 += nv;
            b.edges.push(e);
        }
        for c in &hole.coedges {
            b.coedges.push(fluut_topo::brep::Coedge {
                edge: c.edge + ne,
                forward: c.forward,
            });
        }
        b.loops.push(fluut_topo::brep::Loop {
            outer: false,
            coedges: (nl..nl + 4).collect(),
        });
        b.faces[0].loops.push(1);
        b.pcurves.clear();
        fluut_topo::pcurve::compute(&mut b);
        let mut m = Mesh::default();
        face_mesh(&b, 0, 0, &Detail::of(display_chord(&b), 0.0, 0), &mut m);
        let area = mesh_area(&m);
        assert!((area - 84.0).abs() < 0.05, "area {area}");
    }

    #[test]
    fn a_long_thin_face_gets_cells_along_its_length() {
        // 100 mm long in u and 1 mm wide in v, but with the shorter
        // parameter range along the length: the cells follow the 3-D shape.
        let b = stretched_face(100.0, 1.0, 0.05);
        let mut m = Mesh::default();
        face_mesh(&b, 0, 0, &Detail::of(display_chord(&b), 0.0, 0), &mut m);
        assert!((mesh_area(&m) - 100.0).abs() < 0.5);
        let longest = m
            .indices
            .chunks(3)
            .flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])])
            .map(|(i, j)| {
                let (a, c) = (m.positions[i as usize], m.positions[j as usize]);
                f64::from(((a[0] - c[0]).powi(2) + (a[1] - c[1]).powi(2)).sqrt())
            })
            .fold(0.0, f64::max);
        assert!(
            longest <= 100.0 / GRID as f64 * 1.5,
            "longest edge {longest}"
        );
    }

    #[test]
    fn wire_loops_find_closed_chains_and_skip_open_ones() {
        let p = |x: f32, y: f32| [x, y, 0.0];
        // A square in shuffled order, one curve reversed, and an open line.
        let ends = [
            Some((p(0.0, 0.0), p(1.0, 0.0))),
            Some((p(1.0, 1.0), p(0.0, 1.0))),
            Some((p(1.0, 1.0), p(1.0, 0.0))),
            Some((p(0.0, 1.0), p(0.0, 0.0))),
            Some((p(5.0, 5.0), p(6.0, 5.0))),
        ];
        let mut out = Vec::new();
        wire_loops(&ends, 10, &mut out);
        assert_eq!(out.len(), 1);
        let mut l = out[0].clone();
        l.sort_unstable();
        assert_eq!(l, [10, 11, 12, 13]);
    }

    #[test]
    fn edge_ranges_cover_the_points_of_their_edge() {
        let mut l = Lines::default();
        l.edge(&[[0.0; 3], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]], 0);
        l.edge(&[[0.0, 1.0, 0.0], [0.0, 2.0, 0.0]], 1);
        assert_eq!(l.ranges, [[0, 4], [4, 6]]);
        assert_eq!(l.pick, [1, 1, 1, 1, 2, 2]);
        assert_eq!(l.pick.len(), l.points.len());
    }

    #[test]
    fn a_mesh_is_drawn_by_its_triangles_and_the_borders_of_its_faces() {
        use fluut_cam::geometry::{BodyGeom, SetupBody, SetupGeometry};
        use fluut_topo::MeshBody;
        // A flat quad of two triangles, and a third triangle folded up
        // from its far edge.
        let p = |x, y, z| Point3::new(x, y, z);
        let m = MeshBody {
            name: "m".into(),
            tol_model: 1e-4,
            positions: vec![
                p(0.0, 0.0, 0.0),
                p(1.0, 0.0, 0.0),
                p(1.0, 1.0, 0.0),
                p(0.0, 1.0, 0.0),
                p(0.5, 1.0, 1.0),
            ],
            tris: vec![[0, 1, 2], [0, 2, 3], [3, 2, 4]],
            neighbours: Vec::new(),
        };
        let mut b = fluut_topo::mesh::to_breps(&m).remove(0);
        fluut_topo::pcurve::compute(&mut b);
        let drawn = drawn_edges(&b);
        assert_eq!(drawn.len(), 7);
        // The diagonal 0-2 is flat between its two triangles; the edge
        // 2-3 is a crease; the other five are borders.
        assert_eq!(drawn.iter().filter(|&&s| !s).count(), 1);
        let g = SetupGeometry {
            bodies: vec![SetupBody {
                id: "b-1".into(),
                geom: BodyGeom::Brep(b),
            }],
        };
        let s = SetupScene::new(&g, None);
        // Two faces to pick: the quad and the fold.
        assert_eq!(s.faces.len(), 2);
        assert_eq!(s.face_kinds, [FaceKind::Plane; 2]);
        assert_eq!(s.mesh.ranges, [[0, 6], [6, 9]]);
        assert_eq!(
            s.edge_loops.iter().map(Vec::len).collect::<Vec<_>>(),
            [4, 3]
        );
        assert_eq!(s.edge_ids.len(), 7);
        assert_eq!(s.edges.ranges.len(), 7);
        assert_eq!(s.edges.segment_count(), 6);
    }

    #[test]
    fn fixtures_are_wire_frames_in_the_setup_frame() {
        use fluut_model::params::Num;
        use fluut_model::project::Opens;
        let n = Num::float;
        let list = [
            Fixture::Chuck {
                diameter: n(40.0),
                length: n(30.0),
            },
            Fixture::Tailstock {
                diameter: n(20.0),
                length: n(15.0),
                tip_diameter: Some(n(4.0)),
            },
            Fixture::Clamp {
                min: [n(10.0), n(20.0), n(-5.0)],
                max: [n(20.0), n(30.0), n(5.0)],
                turns: true,
            },
        ];
        let stock = |y: f64, z: f64| Aabb3 {
            min: Point3::new(0.0, -y, -z),
            max: Point3::new(100.0, y, z),
        };
        // A stock 20 wide and 10 high, on edge at 90 degrees.
        let held = |deg: f64| Held {
            at_zero: stock(10.0, 5.0),
            stock: if deg == 0.0 {
                stock(10.0, 5.0)
            } else {
                stock(5.0, 10.0)
            },
            index_deg: deg,
            axis: true,
            clamps_from: [0.0; 3],
        };
        let l = fixture_lines(&list, &held(0.0));
        let per_revolved = FIXTURE_SEGMENTS * 2 + FIXTURE_RIBS;
        assert_eq!(l.segment_count(), 2 * per_revolved + 12);
        assert!(l.tag.iter().all(|t| *t == FIXTURE_TAG));
        let b = Bounds::of(&l.points);
        // The chuck reaches from -30 to 0 in X, the tailstock from 100 to
        // 115, the clamp 10 to 20; nothing is wider than the chuck.
        assert_eq!((b.min[0], b.max[0]), (-30.0, 115.0));
        assert!((b.max[1] - 30.0).abs() < 1e-4 && (b.min[1] + 20.0).abs() < 1e-4);
        // The tailstock narrows to its tip at the stock.
        let near_stock: Vec<&[f32; 3]> = l.points.iter().filter(|p| p[0] == 100.0).collect();
        let r = near_stock
            .iter()
            .map(|p| p[1].hypot(p[2]))
            .fold(0.0f32, f32::max);
        assert!((r - 2.0).abs() < 1e-4, "{r}");
        // The clamp turns with the index angle: 90 degrees takes its
        // y 20..30 to z -30..-20 (and z -5..5 to y 5..-5).
        let l = fixture_lines(&list[2..], &held(90.0));
        let b = Bounds::of(&l.points);
        assert!((b.min[1] + 5.0).abs() < 1e-4 && (b.max[1] - 5.0).abs() < 1e-4);
        assert!((b.min[2] - 20.0).abs() < 1e-4 && (b.max[2] - 30.0).abs() < 1e-4);
        // One that does not turn stays where it is; without an axis only
        // the clamp is left.
        let mut still = list[2].clone();
        if let Fixture::Clamp { turns, .. } = &mut still {
            *turns = false;
        }
        let l = fixture_lines(&[still], &held(90.0));
        assert_eq!(Bounds::of(&l.points).min, [10.0, 20.0, -5.0]);
        let l = fixture_lines(&list, &Held::flat(stock(10.0, 5.0)));
        assert_eq!(l.segment_count(), 12);
        // A vise is two jaws at the sides of the stock as it lies.
        let vise = |turns| Fixture::Vise {
            opens: Opens::Y,
            width: n(60.0),
            height: n(8.0),
            thickness: n(15.0),
            depth: n(2.0),
            opening: None,
            turns,
        };
        let l = fixture_lines(&[vise(false)], &held(90.0));
        assert_eq!(l.segment_count(), 24);
        let b = Bounds::of(&l.points);
        assert_eq!((b.min, b.max), ([20.0, -20.0, -16.0], [80.0, 20.0, -8.0]));
        // One that turns goes by the stock at A = 0, y -25..25, z -11..-3.
        let b = Bounds::of(&fixture_lines(&[vise(true)], &held(90.0)).points);
        assert!((b.min[1] - 3.0).abs() < 1e-4 && (b.max[1] - 11.0).abs() < 1e-4);
        assert!((b.min[2] + 25.0).abs() < 1e-4 && (b.max[2] - 25.0).abs() < 1e-4);
        let mut s = SetupScene::default();
        s.add_fixtures(&list, &held(0.0));
        assert_eq!(s.edges.points.len(), s.edges.tag.len());
        assert!(s.bounds.is_none(), "fixtures stay out of the bounds");
    }

    /// A rotary toolpath: a rapid down to radius 10 at A = 0, a full turn
    /// of A, then a cut along X at A = 90 after a quarter more.
    fn rotary_result() -> ToolpathResult {
        use fluut_path::{AxisPos, FeedRef, Motion, MotionInfo, Pass, PassKind};
        let m = |k| MotionInfo::new(k, FeedRef::Cut, 0.01);
        let at = |x, z, a| AxisPos {
            xyz: Point3::new(x, 0.0, z),
            a: Some(a),
            b: None,
        };
        let segs = vec![
            Segment::Line {
                a: at(0.0, 20.0, 0.0),
                b: at(0.0, 10.0, 0.0),
                m: m(Motion::Rapid),
            },
            Segment::Rotary {
                a: at(0.0, 10.0, 0.0),
                b: at(0.0, 10.0, 450.0),
                radius: 10.0,
                m: m(Motion::Cut),
            },
            Segment::Line {
                a: at(0.0, 10.0, 450.0),
                b: at(30.0, 10.0, 450.0),
                m: m(Motion::Cut),
            },
        ];
        ToolpathResult::new(vec![Pass {
            kind: PassKind::Cut,
            segments: segs,
            comp: None,
        }])
        .unwrap()
    }

    #[test]
    fn rotary_toolpaths_wrap_round_the_part() {
        let r = rotary_result();
        let l = ToolpathLines::rotary(&r, 0.01);
        assert!(l.is_rotary());
        let pts = &l.get(PathFrame::Part).points;
        // The rapid stays above the axis at A = 0.
        assert_eq!(pts[0], [0.0, 0.0, 20.0]);
        assert_eq!(pts[1], [0.0, 0.0, 10.0]);
        // The turn is drawn as a circle of radius 10 about X, ending a
        // quarter turn round, where the X cut runs on the part's +Y side.
        let radius = |p: &[f32; 3]| (p[1] * p[1] + p[2] * p[2]).sqrt();
        assert!(
            pts[1..pts.len() - 1]
                .iter()
                .all(|p| (radius(p) - 10.0).abs() < 1e-4)
        );
        let last = pts[pts.len() - 1];
        assert!((last[0] - 30.0).abs() < 1e-5 && (last[1] - 10.0).abs() < 1e-4);
        assert!(last[2].abs() < 1e-4);
        assert_eq!(l.lines.points.len(), l.lines.tag.len());
        // The rapid keeps its colour class; the turn and the cut theirs.
        assert_eq!(l.lines.tag[0], MotionClass::Rapid as u32);
        assert_eq!(*l.lines.tag.last().unwrap(), MotionClass::Cut as u32);
        // Its bounds are the wrapped drawing's.
        let b = l.bounds.unwrap();
        assert!(b.min[1] < -9.9 && b.max[1] > 9.9);
    }

    #[test]
    fn the_machine_drawing_is_the_machine_positions() {
        let r = rotary_result();
        let l = ToolpathLines::rotary(&r, 0.01);
        let m = l.get(PathFrame::Machine);
        // Three moves, three lines: the turn is a point in X and Z.
        assert_eq!(m.segment_count(), 3);
        assert_eq!(m.points[2], [0.0, 0.0, 10.0]);
        assert_eq!(m.points[3], [0.0, 0.0, 10.0]);
        assert_eq!(m.points[5], [30.0, 0.0, 10.0]);
        assert_eq!(*m, ToolpathLines::new(&r).lines);
    }

    #[test]
    fn rotary_turns_follow_the_display_chord() {
        let r = rotary_result();
        let coarse = ToolpathLines::rotary(&r, 0.1).lines.segment_count();
        let fine = ToolpathLines::rotary(&r, 0.001).lines.segment_count();
        assert!(fine > 5 * coarse, "{coarse} {fine}");
        // r·(1 − cos(δ/2)) ≤ 0.1 at r = 10: 450° in 28 chords, plus the
        // rapid and the cut.
        assert_eq!(coarse, 28 + 2);
    }

    #[test]
    fn other_toolpaths_have_one_drawing() {
        let r = rotary_result();
        let l = ToolpathLines::new(&r);
        assert!(!l.is_rotary());
        assert_eq!(l.get(PathFrame::Part), l.get(PathFrame::Machine));
    }

    #[test]
    fn the_scene_chord_is_a_thousandth_of_the_bodies() {
        use fluut_cam::geometry::{BodyGeom, SetupBody, SetupGeometry};
        let g = SetupGeometry {
            bodies: vec![SetupBody {
                id: "b-1".into(),
                geom: BodyGeom::Brep(stretched_face(30.0, 40.0, 1.0)),
            }],
        };
        let s = SetupScene::new(&g, None);
        assert!((s.chord - 0.05).abs() < 1e-6, "{}", s.chord);
    }
}
