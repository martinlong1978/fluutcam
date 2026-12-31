// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Setup's bodies as drop-query geometry for 3-D types (D07, D08 §4):
//! drive, check and excluded faces, the stock to leave as a grown cutter
//! profile, the slope at a contact, and a bound for links.

use crate::blind::{BlindFaces, QueryError};
use crate::cutter::geom::{BuildOptions, QueryGeometry, curve_box};
use crate::cutter::solve::{Contact, ContactOn, SolveStats};
use crate::cutter::{Cutter, DropOptions, drop};
use crate::geometry::{BodyGeom, SetupGeometry, face_id};
use fluut_geom::{Aabb3, Curve3, Interval, Point2, Point3, Surface, UvBox, Vec2, Vec3};
use std::collections::BTreeSet;
use std::f64::consts::FRAC_PI_2;
use std::sync::atomic::{AtomicU64, Ordering};

/// One body's query geometry and which of its primitives belong to drive
/// faces.
#[derive(Debug)]
struct BodyQuery<'a> {
    q: QueryGeometry<'a>,
    drive_face: Vec<bool>,
    drive_edge: Vec<bool>,
    drive_vertex: Vec<bool>,
    /// Edges and vertices with drive faces only round them.
    inner_edge: Vec<bool>,
    inner_vertex: Vec<bool>,
}

/// A CL point: where the tool tip stops, and what it touches.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct Hit {
    /// Tool tip Z.
    pub tip: f64,
    /// Angle between +Z and the normal of the tool's lower surface at the
    /// contact, in radians.
    pub slope: f64,
    /// The contact is on a drive face, or on an edge or vertex of one.
    pub drive: bool,
    /// The contact is on a drive face, or on an edge or vertex with no other
    /// face at it: not where the tool goes round the outline of the faces.
    pub inner: bool,
    /// Gradient of the tip height over the axis position at this point,
    /// from the contact (the envelope theorem: `τ` rises towards the
    /// contact, at the rate the contact's normal gives), each component
    /// within [`GRAD_MAX`]. Exact at a smooth point of the CL surface; at a
    /// crease it is one side's. Where the CL is a wall (a vertex, or an
    /// edge across the rim of a flat tool, an overhang) it is
    /// [`GRAD_MAX`] towards the contact.
    pub grad: Vec2,
}

/// The largest gradient [`Hit::grad`] reports (a slope of 89.94°).
pub const GRAD_MAX: f64 = 1e3;

/// A drop with what a waterline needs.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct Probe {
    pub tip: f64,
    /// As [`Hit::slope`], except that an edge or vertex on the rim of a
    /// flat tool counts as vertical.
    pub slope: f64,
    pub drive: bool,
    /// As [`Hit::inner`].
    pub inner: bool,
    /// Unit XY vector from the tool axis to the contact (zero when the
    /// contact is on the axis): τ rises along it.
    pub toward: Vec2,
}

/// A drop that decides the side of a level ([`SurfaceQuery::above`]).
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct Side {
    /// The tip is above the level.
    pub inside: bool,
    /// Tip − level, clamped to the window `[−w, w]`.
    pub g: f64,
    /// The probe, where the tip is within the window (exact there).
    pub probe: Option<Probe>,
    /// When inside: a contact that holds the tip above the level (above
    /// the window, not necessarily the highest one).
    pub contact: Option<Point3>,
}

/// Drop queries on the drive and check faces of a Setup (excluded faces
/// left out), for a cutter with `stock_to_leave` applied.
#[derive(Debug)]
pub struct SurfaceQuery<'a> {
    bodies: Vec<BodyQuery<'a>>,
    /// The cutter grown by the stock to leave.
    cutter: Cutter,
    stock: f64,
    opts: DropOptions,
    drops: AtomicU64,
}

/// Which faces a query uses, by id. `drive` empty means every face.
#[derive(Clone, Debug, Default)]
pub struct FaceSets {
    pub drive: BTreeSet<String>,
    /// `None`: every face that is not a drive or excluded face.
    pub check: Option<BTreeSet<String>>,
    pub excluded: BTreeSet<String>,
}

impl FaceSets {
    pub fn is_drive(&self, id: &str) -> bool {
        !self.excluded.contains(id) && (self.drive.is_empty() || self.drive.contains(id))
    }

    /// The face is in the query: a drive or check face, not excluded.
    pub fn is_queried(&self, id: &str) -> bool {
        !self.excluded.contains(id)
            && (self.is_drive(id) || self.check.as_ref().is_none_or(|c| c.contains(id)))
    }
}

/// A contact this close to the edge of the flat bottom counts as on the
/// flat (ball and bull tools) or on the rim (flat tools).
const FLAT_EPS: f64 = 1e-9;
/// The normals of the tool and of the face may be this far apart where the
/// tool lies on the face.
const TANGENT: f64 = 0.01;

impl<'a> SurfaceQuery<'a> {
    /// The whole model for `cutter`, but for the faces that cannot be seen.
    /// `None` if the cutter is not valid.
    ///
    /// Only for work inside [`crate::toolpath::calculate`]: that has refused
    /// every such face but the ones the user left out, and has the warning
    /// about those (#165).
    pub(crate) fn of_seen(g: &'a SetupGeometry, cutter: Cutter) -> Option<SurfaceQuery<'a>> {
        let mut sets = FaceSets::default();
        match SurfaceQuery::new(g, &sets, cutter, 0.0) {
            Ok(q) => return Some(q),
            Err(QueryError::Cutter) => return None,
            Err(QueryError::Blind(b)) => {
                sets.excluded = b.places().map(|(id, _)| id.to_string()).collect();
            }
        }
        match SurfaceQuery::new(g, &sets, cutter, 0.0) {
            Ok(q) => Some(q),
            Err(QueryError::Cutter) => None,
            Err(QueryError::Blind(b)) => b.raise(),
        }
    }

    /// `cutter` is the tool; `stock` the stock to leave, above `−corner`
    /// (or ≥ 0 for a flat tool).
    ///
    /// # Errors
    /// The grown cutter is not valid, or the query cannot see one of its
    /// faces: a tool would go through it (#165). Every caller has to say so.
    pub fn new(
        g: &'a SetupGeometry,
        sets: &FaceSets,
        cutter: Cutter,
        stock: f64,
    ) -> Result<SurfaceQuery<'a>, QueryError> {
        if cutter.corner() + stock < 0.0 {
            return Err(QueryError::Cutter);
        }
        let grown = Cutter::new(2.0 * (cutter.radius() + stock), cutter.corner() + stock)
            .ok_or(QueryError::Cutter)?;
        let opts = BuildOptions::default();
        let mut bodies = Vec::new();
        let mut blind = None;
        for b in &g.bodies {
            let BodyGeom::Brep(body) = &b.geom else {
                continue;
            };
            let mut queried = vec![false; body.faces.len()];
            let mut drive_face = vec![false; body.faces.len()];
            for pick in body.pick_faces() {
                let id = face_id(&b.id, pick.id);
                let (in_query, drive) = (sets.is_queried(&id), sets.is_drive(&id));
                for &f in pick.faces.iter() {
                    queried[f as usize] = in_query;
                    drive_face[f as usize] = drive;
                }
            }
            let q = match QueryGeometry::with_faces(body, &opts, |f| queried[f as usize]) {
                Ok(q) => q,
                Err(found) => {
                    blind = BlindFaces::join(blind, BlindFaces::of(&b.id, body, found));
                    continue;
                }
            };
            let mut drive_edge = vec![false; body.edges.len()];
            for (fi, f) in body.faces.iter().enumerate() {
                if !drive_face[fi] {
                    continue;
                }
                for &l in &f.loops {
                    for &c in &body.loops[l as usize].coedges {
                        drive_edge[body.coedges[c as usize].edge as usize] = true;
                    }
                }
            }
            let mut drive_vertex = vec![false; body.vertices.len()];
            for (ei, e) in body.edges.iter().enumerate() {
                if drive_edge[ei] {
                    drive_vertex[e.v0 as usize] = true;
                    drive_vertex[e.v1 as usize] = true;
                }
            }
            let mut inner_edge = drive_edge.clone();
            for (fi, f) in body.faces.iter().enumerate() {
                if drive_face[fi] {
                    continue;
                }
                for &l in &f.loops {
                    for &c in &body.loops[l as usize].coedges {
                        inner_edge[body.coedges[c as usize].edge as usize] = false;
                    }
                }
            }
            let mut inner_vertex = drive_vertex.clone();
            for (ei, e) in body.edges.iter().enumerate() {
                if !inner_edge[ei] {
                    inner_vertex[e.v0 as usize] = false;
                    inner_vertex[e.v1 as usize] = false;
                }
            }
            bodies.push(BodyQuery {
                q,
                drive_face,
                drive_edge,
                drive_vertex,
                inner_edge,
                inner_vertex,
            });
        }
        if let Some(b) = blind {
            return Err(b.into());
        }
        Ok(SurfaceQuery {
            bodies,
            cutter: grown,
            stock,
            opts: DropOptions::default(),
            drops: AtomicU64::new(0),
        })
    }

    /// The same query with its own copy of the bodies, for a query that
    /// outlives the geometry it was built from.
    pub fn into_owned(self) -> SurfaceQuery<'static> {
        SurfaceQuery {
            bodies: self
                .bodies
                .into_iter()
                .map(|b| BodyQuery {
                    q: b.q.into_owned(),
                    drive_face: b.drive_face,
                    drive_edge: b.drive_edge,
                    drive_vertex: b.drive_vertex,
                    inner_edge: b.inner_edge,
                    inner_vertex: b.inner_vertex,
                })
                .collect(),
            cutter: self.cutter,
            stock: self.stock,
            opts: self.opts,
            drops: AtomicU64::new(self.drops.into_inner()),
        }
    }

    /// The cutter with the stock to leave applied.
    pub fn cutter(&self) -> &Cutter {
        &self.cutter
    }

    /// Number of drops so far.
    pub fn drops(&self) -> u64 {
        self.drops.load(Ordering::Relaxed)
    }

    /// The highest tool position with its axis through `(x, y)`; `None`
    /// if nothing is under the tool.
    pub fn drop(&self, x: f64, y: f64) -> Option<Hit> {
        let (b, c) = self.best(x, y)?;
        let (slope, grad) = self.slope_grad(b, x, y, &c);
        Some(Hit {
            tip: c.tau + self.stock,
            slope,
            drive: self.is_drive(b, &c),
            inner: self.is_inner(b, x, y, &c),
            grad,
        })
    }

    /// As [`SurfaceQuery::drop`], with the contact direction and the slope
    /// a waterline uses (D09 §4.4).
    pub fn probe(&self, x: f64, y: f64) -> Option<Probe> {
        let (b, c) = self.best(x, y)?;
        Some(self.probe_of(b, x, y, &c))
    }

    fn probe_of(&self, b: &BodyQuery, x: f64, y: f64, c: &Contact) -> Probe {
        let (dx, dy) = (c.point.x() - x, c.point.y() - y);
        let d = libm::hypot(dx, dy);
        let toward = if d > 1e-12 {
            Vec2::new(dx / d, dy / d)
        } else {
            Vec2::new(0.0, 0.0)
        };
        let mut slope = self.slope(b, x, y, c);
        // On the rim of a flat tool an edge or a vertex is a wall: τ jumps
        // there.
        if self.cutter.corner() == 0.0
            && d - self.cutter.radius() >= -FLAT_EPS
            && !matches!(c.on, ContactOn::Face { .. })
        {
            slope = FRAC_PI_2;
        }
        Probe {
            tip: c.tau + self.stock,
            slope,
            drive: self.is_drive(b, c),
            inner: self.is_inner(b, x, y, c),
            toward,
        }
    }

    /// The face the side of the tool touches when its tip is at `z` with
    /// the axis at `p`, facing `n` (unit XY, towards the material): for a
    /// waterline at a cliff, where the drop's contact is on top of the wall,
    /// not at the level. The nearest face point within `eps` of the side of
    /// the (grown) cutter at the top of its corner, on the face or no more
    /// than `eps` past its edge. The faces of a body meet only within its
    /// model tolerance, so `eps` is as much larger as two of them can be
    /// apart. `(slope, drive)`.
    pub fn wall_at(&self, p: Point2, n: Vec2, z: f64, eps: f64) -> Option<(f64, bool)> {
        let c = &self.cutter;
        let q = Point3::new(
            p.x() + n.x() * c.radius(),
            p.y() + n.y() * c.radius(),
            z - self.stock + c.corner(),
        );
        let tol = fluut_geom::Tol::for_machining(1e-6, 1e-3);
        // Whether it is past the edge, the distance, and what is asked for.
        let mut best: Option<(bool, f64, f64, bool)> = None;
        for b in &self.bodies {
            let eps = eps + 2.0 * b.q.body.tol_model;
            let bx = Aabb3 {
                min: Point3::new(q.x() - eps, q.y() - eps, q.z() - eps),
                max: Point3::new(q.x() + eps, q.y() + eps, q.z() + eps),
            };
            for i in b.q.bvh.query(&bx) {
                let crate::cutter::geom::Prim::Face { face, uv } = b.q.prims[i as usize] else {
                    continue;
                };
                let Some(qf) = &b.q.faces[face as usize] else {
                    continue;
                };
                let f = &b.q.body.faces[face as usize];
                let srf = &b.q.body.surfaces[f.surface as usize];
                let cp = srf.closest(q, uv, &tol);
                if cp.dist > eps {
                    continue;
                }
                // The trim takes analytic parameters in their base period.
                let (u, v) = match srf {
                    fluut_geom::Surface::BSpline(_)
                    | fluut_geom::Surface::Extrusion { .. }
                    | fluut_geom::Surface::Revolution { .. }
                    | fluut_geom::Surface::Offset { .. } => (cp.u, cp.v),
                    _ => crate::cutter::solve::analytic_uv(srf, cp.point),
                };
                // On an edge, as beside a corner of the part, rounding says
                // which side of the trim it is: `eps` counts there too, if no
                // face has the point inside its trim.
                let past = !qf.trim.contains(u, v);
                if best.is_some_and(|(p, d, ..)| (p, d) <= (past, cp.dist)) {
                    continue;
                }
                if past {
                    let (_, su, sv) = srf.derivs1(cp.u, cp.v);
                    let near = |x: f64, along: Vec3| {
                        let half = (eps / along.length().max(1e-9)).min(1.0);
                        Interval {
                            lo: x - half,
                            hi: x + half,
                        }
                    };
                    if !qf.trim.meets(UvBox::new(near(u, su), near(v, sv))) {
                        continue;
                    }
                }
                // An overhanging wall counts as vertical: the tool meets
                // nothing steeper.
                let slope = srf.normal(cp.u, cp.v).map_or(FRAC_PI_2, |nn| {
                    let nz = if f.same_sense {
                        nn.get().z()
                    } else {
                        -nn.get().z()
                    };
                    libm::acos(nz.clamp(0.0, 1.0))
                });
                best = Some((past, cp.dist, slope, b.drive_face[face as usize]));
            }
        }
        best.map(|(_, _, s, d)| (s, d))
    }

    /// Whether the tip with the axis through `(x, y)` is above `z`, and
    /// `tip − z` clamped to `[−w, w]` (−w if nothing is under the tool),
    /// with the probe when the tip is within `w` of `z` (it is exact
    /// there). Cheaper than [`SurfaceQuery::probe`] away from `z`: the
    /// search stops at the first contact above `z + w` and skips everything
    /// below `z − w`. `w > 0`.
    pub fn above(&self, x: f64, y: f64, z: f64, w: f64) -> Side {
        let opts = DropOptions {
            floor: z - w - self.stock,
            ceiling: z + w - self.stock,
            ..self.opts
        };
        match self.best_with(x, y, &opts) {
            Some((b, c)) => {
                let g = c.tau + self.stock - z;
                Side {
                    inside: g > 0.0,
                    g: g.clamp(-w, w),
                    probe: (g.abs() < w).then(|| self.probe_of(b, x, y, &c)),
                    contact: (g > 0.0).then_some(c.point),
                }
            }
            None => Side {
                inside: false,
                g: -w,
                probe: None,
                contact: None,
            },
        }
    }

    /// The tip height of the tool with its axis through `(x, y)` touching
    /// `p`, if `p` is in the footprint (with the stock to leave).
    pub fn tip_touching(&self, x: f64, y: f64, p: Point3) -> Option<f64> {
        let d = libm::hypot(p.x() - x, p.y() - y);
        let r = self.cutter.radius();
        (d <= r).then(|| p.z() - self.cutter.h(d) + self.stock)
    }

    /// A height the tip is not below with the axis anywhere up to `e` from
    /// `(x, y)`: by a drop of a tool smaller by `e` all round, which is inside
    /// the tool at every such place when its tip is `e` higher. −∞ if nothing
    /// is under that tool.
    pub fn held(&self, x: f64, y: f64, e: f64) -> f64 {
        let (r, corner) = (self.cutter.radius() - e, self.cutter.corner());
        // Less than the corner is left of a small corner: a flat tool from the
        // top of the corner up.
        let up = e.min(corner);
        Cutter::new(2.0 * r, (corner - e).max(0.0))
            .and_then(|c| self.best_for(&c, x, y, &self.opts))
            .map_or(f64::NEG_INFINITY, |(_, c)| c.tau + self.stock - up)
    }

    /// Whether the tip is at `tip` or lower with the axis anywhere in the box
    /// from `lo` to `hi`, since nothing under the tool stands higher. By the
    /// boxes of the primitives, so `false` may be wrong; level planes count at
    /// their own height.
    pub fn none_above(&self, lo: Point2, hi: Point2, tip: f64) -> bool {
        let (r, z) = (self.cutter.radius(), tip - self.stock);
        let bx = Aabb3 {
            min: Point3::new(lo.x() - r, lo.y() - r, z),
            max: Point3::new(hi.x() + r, hi.y() + r, f64::INFINITY),
        };
        self.bodies.iter().all(|b| {
            b.q.bvh.query(&bx).into_iter().all(|i| {
                let level = match b.q.prims[i as usize] {
                    crate::cutter::geom::Prim::Face { face, .. } => {
                        let f = &b.q.body.faces[face as usize];
                        match &b.q.body.surfaces[f.surface as usize] {
                            Surface::Plane { frame }
                                if frame.z.get().x() == 0.0 && frame.z.get().y() == 0.0 =>
                            {
                                Some(frame.origin.z())
                            }
                            _ => None,
                        }
                    }
                    _ => None,
                };
                // A leaf's items are not all in the box.
                let of = b.q.prim_box(i);
                level.unwrap_or(of.max.z()) <= z
                    || of.min.x() > bx.max.x()
                    || of.max.x() < bx.min.x()
                    || of.min.y() > bx.max.y()
                    || of.max.y() < bx.min.y()
            })
        })
    }

    /// Radius of the cutter grown by the stock to leave.
    pub fn radius(&self) -> f64 {
        self.cutter.radius()
    }

    fn best(&self, x: f64, y: f64) -> Option<(&BodyQuery<'a>, Contact)> {
        self.best_with(x, y, &self.opts)
    }

    fn best_with(&self, x: f64, y: f64, opts: &DropOptions) -> Option<(&BodyQuery<'a>, Contact)> {
        #[cfg(feature = "bench-stats")]
        let t0 = std::time::Instant::now();
        let r = self.best_for(&self.cutter, x, y, opts);
        #[cfg(feature = "bench-stats")]
        stats::add(t0, x, y, r.as_ref().map(|(_, c)| c.tau + self.stock));
        r
    }

    fn best_for(
        &self,
        cutter: &Cutter,
        x: f64,
        y: f64,
        opts: &DropOptions,
    ) -> Option<(&BodyQuery<'a>, Contact)> {
        self.drops.fetch_add(1, Ordering::Relaxed);
        let mut best: Option<(&BodyQuery, Contact)> = None;
        let mut st = SolveStats::default();
        for b in &self.bodies {
            let Some(c) = drop(&b.q, cutter, x, y, opts, &mut st) else {
                continue;
            };
            if best.is_none_or(|(_, t)| c.tau > t.tau) {
                best = Some((b, c));
            }
        }
        best
    }

    fn is_drive(&self, b: &BodyQuery, c: &Contact) -> bool {
        match c.on {
            ContactOn::Face { face, .. } => b.drive_face[face as usize],
            ContactOn::Edge { edge, .. } => b.drive_edge[edge as usize],
            ContactOn::Vertex(v) => b.drive_vertex[v as usize],
        }
    }

    fn is_inner(&self, b: &BodyQuery, x: f64, y: f64, c: &Contact) -> bool {
        match c.on {
            ContactOn::Face { face, u, v } => {
                b.drive_face[face as usize]
                    && (self.is_tangent(b, x, y, c, (face, u, v)) || !beside_outer(b, c.point))
            }
            ContactOn::Edge { edge, .. } => b.inner_edge[edge as usize],
            ContactOn::Vertex(v) => b.inner_vertex[v as usize],
        }
    }

    /// Whether the tool lies on the face at the contact, and not on its rim:
    /// a drop may name the face for a contact on its edge, which it finds
    /// within rounding.
    fn is_tangent(
        &self,
        b: &BodyQuery,
        x: f64,
        y: f64,
        c: &Contact,
        (face, u, v): (u32, f64, f64),
    ) -> bool {
        if self.cutter.corner() == 0.0 {
            return true;
        }
        let f = &b.q.body.faces[face as usize];
        let Some(n) = b.q.body.surfaces[f.surface as usize].normal(u, v) else {
            return false;
        };
        let n = n.get() * if f.same_sense { 1.0 } else { -1.0 };
        let (dx, dy) = (x - c.point.x(), y - c.point.y());
        let d = libm::hypot(dx, dy);
        let s = ((d - self.cutter.flat_radius()) / self.cutter.corner()).clamp(0.0, 1.0);
        // The normal of the tool there, from the contact into the tool.
        let own = if d > 1e-12 {
            Vec3::new(dx / d * s, dy / d * s, (1.0 - s * s).sqrt())
        } else {
            Vec3::new(0.0, 0.0, 1.0)
        };
        (n - own).length() < TANGENT
    }

    /// Slope at contact `c` of the grown cutter with its axis at `(x, y)`.
    fn slope(&self, b: &BodyQuery, x: f64, y: f64, c: &Contact) -> f64 {
        self.slope_grad(b, x, y, c).0
    }

    /// [`SurfaceQuery::slope`] and the gradient of `τ` ([`Hit::grad`]).
    fn slope_grad(&self, b: &BodyQuery, x: f64, y: f64, c: &Contact) -> (f64, Vec2) {
        let cut = &self.cutter;
        let p = c.point;
        let (dx, dy) = (p.x() - x, p.y() - y);
        let d = libm::hypot(dx, dy);
        // `τ` rises towards the contact at `rate` (the Lagrange multiplier
        // of the contact constraint), capped.
        let along = |rate: f64| {
            if d <= 1e-12 || rate.is_nan() || rate <= 0.0 {
                return Vec2::new(0.0, 0.0);
            }
            let r = rate.min(GRAD_MAX);
            Vec2::new(dx / d * r, dy / d * r)
        };
        // A slope `s` of the tool's lower surface: `τ` rises at `tan s`.
        let tan = |s: f64| {
            if s >= FRAC_PI_2 {
                GRAD_MAX
            } else {
                libm::tan(s)
            }
        };
        let e = d - cut.flat_radius();
        if cut.corner() > 0.0 {
            if e <= FLAT_EPS {
                return (0.0, Vec2::new(0.0, 0.0));
            }
            let s = libm::asin((e / cut.corner()).clamp(0.0, 1.0));
            return (s, along(tan(s)));
        }
        if e < -FLAT_EPS {
            return (0.0, Vec2::new(0.0, 0.0));
        }
        // On the rim of a flat tool: the face's own slope; for an edge, the
        // angle at which it rises (0 if it lies flat under the tool);
        // vertical for a vertex.
        let (face, u, v) = match c.on {
            ContactOn::Face { face, u, v } => (face, u, v),
            ContactOn::Edge { edge, t } => {
                let ed = &b.q.body.edges[edge as usize];
                let Some(ci) = ed.curve else {
                    return (FRAC_PI_2, along(GRAD_MAX));
                };
                let dv = b.q.body.curves[ci as usize].derivs(t, 1)[1];
                let horiz = libm::hypot(dv.x(), dv.y());
                let s = libm::atan2(dv.z().abs(), horiz);
                // The rim meets the edge where `z` rises along it as fast
                // as the rim's distance grows: `τ` rises at `|z'|` over the
                // rate at which the edge leaves the axis.
                let out = if d > 1e-12 {
                    (dv.x() * dx + dv.y() * dy).abs() / d
                } else {
                    0.0
                };
                let rate = if dv.z().abs() <= GRAD_MAX * out {
                    dv.z().abs() / out
                } else {
                    GRAD_MAX
                };
                return (s, along(rate));
            }
            ContactOn::Vertex(_) => return (FRAC_PI_2, along(GRAD_MAX)),
        };
        let f = &b.q.body.faces[face as usize];
        let Some(n) = b.q.body.surfaces[f.surface as usize].normal(u, v) else {
            return (FRAC_PI_2, along(GRAD_MAX));
        };
        let nz = if f.same_sense {
            n.get().z()
        } else {
            -n.get().z()
        };
        let s = libm::acos(nz.clamp(-1.0, 1.0));
        (s, along(tan(s)))
    }

    /// An upper bound of the tip height that clears all geometry under the
    /// tool along the straight XY move from `a` to `b` (with the stock to
    /// leave), from the primitive boxes. −∞ if nothing is near.
    pub fn link_bound(&self, a: Point2, b: Point2) -> f64 {
        let grow = self.cutter.radius() - self.stock + self.stock.max(0.0);
        let q = Aabb3 {
            min: Point3::new(a.x().min(b.x()) - grow, a.y().min(b.y()) - grow, -1e300),
            max: Point3::new(a.x().max(b.x()) + grow, a.y().max(b.y()) + grow, 1e300),
        };
        let mut z = f64::NEG_INFINITY;
        for body in &self.bodies {
            for i in body.q.bvh.query(&q) {
                let bx = body.q.prim_box(i);
                if seg_box_distance(a, b, bx) <= grow {
                    z = z.max(bx.max.z());
                }
            }
        }
        z + self.stock.max(0.0)
    }

    /// The highest tip of cutter `c`, not grown by the stock to leave, with
    /// its axis through `(x, y)`, among contacts above `floor`; `None` when
    /// nothing above `floor` is under it. For a flat cutter that is the
    /// highest point of the bodies within its radius (D07 §6: a part of
    /// the tool assembly as a cutter).
    pub fn top_with(&self, c: &Cutter, x: f64, y: f64, floor: f64) -> Option<f64> {
        self.drops.fetch_add(1, Ordering::Relaxed);
        let opts = DropOptions { floor, ..self.opts };
        let mut st = SolveStats::default();
        let mut best: Option<f64> = None;
        for b in &self.bodies {
            if let Some(ct) = drop(&b.q, c, x, y, &opts, &mut st)
                && ct.tau >= floor
            {
                best = Some(best.map_or(ct.tau, |t| t.max(ct.tau)));
            }
        }
        best
    }

    /// Whether cutter `c`, not grown by the stock to leave, touches anything
    /// with its axis through `(x, y)` and its tip at `tip` or higher.
    pub(crate) fn any_above(&self, c: &Cutter, x: f64, y: f64, tip: f64) -> bool {
        self.drops.fetch_add(1, Ordering::Relaxed);
        let opts = DropOptions {
            floor: tip,
            ceiling: tip,
            ..self.opts
        };
        let mut st = SolveStats::default();
        (self.bodies.iter()).any(|b| drop(&b.q, c, x, y, &opts, &mut st).is_some())
    }

    /// As [`SurfaceQuery::link_bound`], for a flat cutter of radius `r`
    /// without the stock to leave: an upper bound of the bodies' height
    /// within `r` of the XY move from `a` to `b`. −∞ if nothing is near.
    pub fn bound_within(&self, r: f64, a: Point2, b: Point2) -> f64 {
        let q = Aabb3 {
            min: Point3::new(a.x().min(b.x()) - r, a.y().min(b.y()) - r, -1e300),
            max: Point3::new(a.x().max(b.x()) + r, a.y().max(b.y()) + r, 1e300),
        };
        let mut z = f64::NEG_INFINITY;
        for body in &self.bodies {
            for i in body.q.bvh.query(&q) {
                let bx = body.q.prim_box(i);
                if bx.max.z() > z && seg_box_distance(a, b, bx) <= r {
                    z = bx.max.z();
                }
            }
        }
        z
    }

    /// The query geometry of each body, for bounds other than drops (the
    /// model's radius about a rotary axis).
    pub(crate) fn geometries(&self) -> impl Iterator<Item = &QueryGeometry<'a>> + '_ {
        self.bodies.iter().map(|b| &b.q)
    }

    /// The boxes of every primitive of the bodies (faces or their patches,
    /// edges, vertices): together they hold the bodies.
    pub fn boxes(&self) -> impl Iterator<Item = &Aabb3> + '_ {
        self.bodies
            .iter()
            .flat_map(|b| (0..b.q.prims.len() as u32).map(move |i| b.q.prim_box(i)))
    }

    /// The boxes of the primitives of the drive faces (whole faces or their
    /// patches): together they hold the faces.
    pub(crate) fn drive_boxes(&self) -> impl Iterator<Item = &Aabb3> + '_ {
        self.bodies.iter().flat_map(|b| {
            (0..b.q.prims.len() as u32).filter_map(move |i| match b.q.prims[i as usize] {
                crate::cutter::geom::Prim::Face { face, .. } if b.drive_face[face as usize] => {
                    Some(b.q.prim_box(i))
                }
                _ => None,
            })
        })
    }

    /// XY box of the drive faces from their edges: exact for lines,
    /// circles and ellipses. A face that bulges sideways beyond its edges
    /// is not covered. `None` if there are no drive faces.
    pub fn drive_box(&self) -> Option<(Point2, Point2)> {
        let mut bb = Aabb3::empty();
        for b in &self.bodies {
            let body = &*b.q.body;
            for (fi, f) in body.faces.iter().enumerate() {
                if !b.drive_face[fi] || b.q.faces[fi].is_none() {
                    continue;
                }
                for &l in &f.loops {
                    for &c in &body.loops[l as usize].coedges {
                        let e = &body.edges[body.coedges[c as usize].edge as usize];
                        let eb = match e.curve {
                            Some(ci) => edge_box(&body.curves[ci as usize], e.range),
                            None => Aabb3::from_points(&[body.vertices[e.v0 as usize].p]),
                        };
                        bb = bb.with_point(eb.min).with_point(eb.max);
                    }
                }
            }
        }
        (!bb.is_empty()).then(|| {
            (
                Point2::new(bb.min.x(), bb.min.y()),
                Point2::new(bb.max.x(), bb.max.y()),
            )
        })
    }
}

/// Box of an edge: exact for lines and conics, sampled otherwise.
fn edge_box(c: &Curve3, range: Interval) -> Aabb3 {
    match c {
        Curve3::Line { .. } | Curve3::Circle { .. } | Curve3::Ellipse { .. } => curve_box(c, range),
        _ => {
            let pts: Vec<Point3> = c.tessellate(range, 1e-4).into_iter().map(|x| x.1).collect();
            Aabb3::from_points(&pts)
        }
    }
}

/// Lateral distance from the segment `a`–`b` to the XY projection of `bx`
/// (0 if they overlap); a lower bound good enough for pruning.
fn seg_box_distance(a: Point2, b: Point2, bx: &Aabb3) -> f64 {
    let (x0, y0, x1, y1) = (bx.min.x(), bx.min.y(), bx.max.x(), bx.max.y());
    let inside = |p: Point2| p.x() >= x0 && p.x() <= x1 && p.y() >= y0 && p.y() <= y1;
    if inside(a) || inside(b) {
        return 0.0;
    }
    let corners = [
        Point2::new(x0, y0),
        Point2::new(x1, y0),
        Point2::new(x1, y1),
        Point2::new(x0, y1),
    ];
    let seg_pt = |p: Point2, q: Point2, c: Point2| -> f64 {
        let d = q - p;
        let l2 = d.dot(d);
        let t = if l2 > 0.0 {
            ((c - p).dot(d) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (p + d * t - c).length()
    };
    let mut best = f64::INFINITY;
    for k in 0..4 {
        let (p, q) = (corners[k], corners[(k + 1) % 4]);
        best = best
            .min(seg_pt(a, b, p))
            .min(seg_pt(p, q, a))
            .min(seg_pt(p, q, b));
        if segments_cross(a, b, p, q) {
            return 0.0;
        }
    }
    best
}

fn segments_cross(a: Point2, b: Point2, c: Point2, d: Point2) -> bool {
    let o = |p: Point2, q: Point2, r: Point2| (q - p).perp_dot(r - p);
    let (d1, d2) = (o(c, d, a), o(c, d, b));
    let (d3, d4) = (o(a, b, c), o(a, b, d));
    d1 * d2 < 0.0 && d3 * d4 < 0.0
}

/// Drop counts, times and points of every [`SurfaceQuery`], for
/// benchmarks (feature `bench-stats`; not part of a build otherwise).
#[cfg(feature = "bench-stats")]
pub mod stats {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::time::Instant;

    static COUNT: AtomicU64 = AtomicU64::new(0);
    static NANOS: AtomicU64 = AtomicU64::new(0);
    static RECORD: AtomicBool = AtomicBool::new(false);
    /// `[x, y, tip]` of every drop while recording (tip −∞ when nothing is
    /// under the tool), in call order.
    static POINTS: Mutex<Vec<[f64; 3]>> = Mutex::new(Vec::new());

    pub(super) fn add(t0: Instant, x: f64, y: f64, tip: Option<f64>) {
        let ns = t0.elapsed().as_nanos() as u64;
        COUNT.fetch_add(1, Ordering::Relaxed);
        NANOS.fetch_add(ns, Ordering::Relaxed);
        if RECORD.load(Ordering::Relaxed) {
            let tip = tip.unwrap_or(f64::NEG_INFINITY);
            POINTS.lock().expect("drop points").push([x, y, tip]);
        }
    }

    /// Clears the counters and the points; `record` turns point recording
    /// on or off.
    pub fn reset(record: bool) {
        COUNT.store(0, Ordering::Relaxed);
        NANOS.store(0, Ordering::Relaxed);
        RECORD.store(record, Ordering::Relaxed);
        POINTS.lock().expect("drop points").clear();
    }

    /// Drops and the time spent in them (summed over threads), ns.
    pub fn totals() -> (u64, u64) {
        (COUNT.load(Ordering::Relaxed), NANOS.load(Ordering::Relaxed))
    }

    /// The recorded points, taken out.
    pub fn take_points() -> Vec<[f64; 3]> {
        std::mem::take(&mut *POINTS.lock().expect("drop points"))
    }
}

#[cfg(test)]
mod tests;

/// Whether `p` is on an edge between a drive face and another one.
fn beside_outer(b: &BodyQuery, p: Point3) -> bool {
    const NEAR: f64 = 1e-3;
    let tol = fluut_geom::Tol::for_machining(1e-6, 1e-3);
    let eps = NEAR + b.q.body.tol_model;
    let bx = Aabb3 {
        min: Point3::new(p.x() - eps, p.y() - eps, p.z() - eps),
        max: Point3::new(p.x() + eps, p.y() + eps, p.z() + eps),
    };
    b.q.bvh.query(&bx).into_iter().any(|i| {
        let crate::cutter::geom::Prim::Edge(e) = b.q.prims[i as usize] else {
            return false;
        };
        let edge = &b.q.body.edges[e as usize];
        !b.inner_edge[e as usize]
            && edge.curve.is_some_and(|c| {
                let near = b.q.body.curves[c as usize].closest(p, edge.range, &tol);
                near.1 <= eps
            })
    })
}
