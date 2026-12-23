// SPDX-License-Identifier: MIT OR Apache-2.0

//! Query geometry (D07 §2): a body's faces, edges and vertices as
//! primitives with conservative boxes in a best-first BVH (D03 §4).

use super::proof::{Start, starts};
use super::trim::{Trim, TrimError};
use fluut_geom::{Aabb3, Curve3, Interval, Point3, Surface, UvBox, Vec3};
use fluut_topo::{BrepBody, Bvh};
use std::borrow::Cow;

/// A leaf primitive of the query BVH.
#[derive(Copy, Clone, PartialEq, Debug)]
pub enum Prim {
    /// Part of face `face` over parameter box `uv` (a whole analytic face,
    /// or one Bézier patch of a B-spline face).
    Face {
        face: u32,
        uv: UvBox,
    },
    Edge(u32),
    Vertex(u32),
}

/// Sub-boxes per side of a B-spline patch ([`SubBox`]).
pub const SUB_GRID: usize = 8;

/// The part of the box of a piece of a B-spline patch that bounds a drop:
/// its XY extent and its highest Z, as `f32` rounded outwards.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct SubBox {
    pub min_x: f32,
    pub min_y: f32,
    pub max_x: f32,
    pub max_y: f32,
    pub max_z: f32,
}

/// `x` as an `f32` not below it.
fn up(x: f64) -> f32 {
    let f = x as f32;
    if f64::from(f) < x { f.next_up() } else { f }
}

/// `x` as an `f32` not above it.
fn down(x: f64) -> f32 {
    let f = x as f32;
    if f64::from(f) > x { f.next_down() } else { f }
}

impl SubBox {
    fn new(b: &Aabb3) -> SubBox {
        SubBox {
            min_x: down(b.min.x()),
            min_y: down(b.min.y()),
            max_x: up(b.max.x()),
            max_y: up(b.max.y()),
            max_z: up(b.max.z()),
        }
    }

    /// Whether the XY box holds `p` and `p.z` is at most `max_z` (for tests).
    pub fn holds(&self, p: Point3, eps: f64) -> bool {
        p.x() >= f64::from(self.min_x) - eps
            && p.x() <= f64::from(self.max_x) + eps
            && p.y() >= f64::from(self.min_y) - eps
            && p.y() <= f64::from(self.max_y) + eps
            && p.z() <= f64::from(self.max_z) + eps
    }
}

/// Sub-boxes of the part `uv` of a B-spline patch: a `SUB_GRID`² grid of
/// cells, each the box of the Bézier points of the surface over the cell
/// (proven: `BSplineSurface::cell_bounds`), cut by `patch`, the box of the
/// patch, which contains the whole patch by the convex hull property.
/// Above degree 7 (no Bézier form) a cell is the hull of its four corner
/// points grown by the bilinear interpolation bound (as [`sampled_box`];
/// the second derivatives are sampled and doubled). Cells that miss the
/// patch box altogether are not possible, a cell of the patch is in it.
fn patch_sub_boxes(s: &Surface, uv: UvBox, patch: &Aabb3) -> Box<[SubBox]> {
    if let Surface::BSpline(b) = s
        && let Some(cells) = b.cell_bounds(uv, SUB_GRID)
    {
        return cells
            .iter()
            .map(|c| SubBox::new(&cut_box(c, patch)))
            .collect();
    }
    let (mut muu, mut mvv) = (0.0f64, 0.0f64);
    for i in 0..=4 {
        for j in 0..=4 {
            let d = s.derivs(uv.u.at(i as f64 / 4.0), uv.v.at(j as f64 / 4.0));
            muu = muu.max(d.suu.length());
            mvv = mvv.max(d.svv.length());
        }
    }
    let n = SUB_GRID;
    let (du, dv) = (uv.u.length() / n as f64, uv.v.length() / n as f64);
    let grow = (du * du * 2.0 * muu + dv * dv * 2.0 * mvv) / 8.0;
    let mut pts = Vec::with_capacity((n + 1) * (n + 1));
    for i in 0..=n {
        for j in 0..=n {
            pts.push(s.eval(uv.u.at(i as f64 / n as f64), uv.v.at(j as f64 / n as f64)));
        }
    }
    let mut out = Vec::with_capacity(n * n);
    for i in 0..n {
        for j in 0..n {
            let at = |a: usize, b: usize| pts[(i + a) * (n + 1) + j + b];
            let b = Aabb3::from_points(&[at(0, 0), at(1, 0), at(0, 1), at(1, 1)]).expand(grow);
            out.push(SubBox::new(&cut_box(&b, patch)));
        }
    }
    out.into_boxed_slice()
}

/// Segments per B-spline edge curve.
pub const SUB_SEGMENTS: usize = 32;

/// Sub-boxes of a B-spline edge curve over `range`: `SUB_SEGMENTS`
/// segments, each the box of the Bézier points of the curve over it
/// (proven), cut by `whole`, the box of the poles. Without a Bézier form
/// (degree above 7) a segment is the hull of its end points grown by the
/// linear interpolation bound `Δt² · |C″| / 8` (the second derivative
/// sampled and doubled).
fn curve_sub_boxes(curve: &Curve3, range: Interval, whole: &Aabb3) -> Box<[SubBox]> {
    let n = SUB_SEGMENTS;
    if let Curve3::BSpline(b) = curve
        && let Some(segs) = b.segment_bounds(range, n)
    {
        return segs
            .iter()
            .map(|c| SubBox::new(&cut_box(c, whole)))
            .collect();
    }
    let mut m = 0.0f64;
    for k in 0..=2 * n {
        let d = curve.derivs(range.at(k as f64 / (2 * n) as f64), 2);
        if let Some(d2) = d.get(2) {
            m = m.max(d2.length());
        }
    }
    let dt = range.length() / n as f64;
    let grow = dt * dt * 2.0 * m / 8.0;
    let pts: Vec<Point3> = (0..=n)
        .map(|k| curve.eval(range.at(k as f64 / n as f64)))
        .collect();
    (0..n)
        .map(|k| {
            let b = Aabb3::from_points(&[pts[k], pts[k + 1]]).expand(grow);
            SubBox::new(&cut_box(&b, whole))
        })
        .collect()
}

/// `b` cut by `whole`, or `b` itself if they do not overlap (rounding).
fn cut_box(b: &Aabb3, whole: &Aabb3) -> Aabb3 {
    let cut = Aabb3 {
        min: Point3::new(
            b.min.x().max(whole.min.x()),
            b.min.y().max(whole.min.y()),
            b.min.z().max(whole.min.z()),
        ),
        max: Point3::new(
            b.max.x().min(whole.max.x()),
            b.max.y().min(whole.max.y()),
            b.max.z().min(whole.max.z()),
        ),
    };
    if cut.min.x() <= cut.max.x() && cut.min.y() <= cut.max.y() && cut.min.z() <= cut.max.z() {
        cut
    } else {
        *b
    }
}

/// A face prepared for contact queries.
#[derive(Debug, Clone)]
pub struct QueryFace {
    pub trim: Trim,
    /// Parameter box of the face, slightly grown, inside the surface domain.
    pub uv: UvBox,
    /// The trim loops on the surface: the face's own boundary.
    pub rim: Vec<Rim>,
}

/// Points per box of a [`Rim`].
pub const RIM_CHUNK: usize = 16;

/// One trim loop as surface points `(u, v, S(u, v))`, with the XY box of
/// each run of [`RIM_CHUNK`] segments.
#[derive(Debug, Clone)]
pub struct Rim {
    pub pts: Vec<(f64, f64, Point3)>,
    /// `[x_lo, y_lo, x_hi, y_hi]` of points `k·RIM_CHUNK ..= (k+1)·RIM_CHUNK`.
    pub boxes: Vec<[f64; 4]>,
}

impl Rim {
    fn new(s: &Surface, uv: &[(f64, f64)]) -> Rim {
        let pts: Vec<(f64, f64, Point3)> = uv.iter().map(|&(u, v)| (u, v, s.eval(u, v))).collect();
        let mut boxes = Vec::new();
        let mut k = 0;
        while k + 1 < pts.len() {
            let mut b = [
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            ];
            for p in &pts[k..(k + RIM_CHUNK + 1).min(pts.len())] {
                b = [
                    b[0].min(p.2.x()),
                    b[1].min(p.2.y()),
                    b[2].max(p.2.x()),
                    b[3].max(p.2.y()),
                ];
            }
            boxes.push(b);
            k += RIM_CHUNK;
        }
        Rim { pts, boxes }
    }
}

/// Options for building the query geometry.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct BuildOptions {
    /// Chord of the trim polylines in mm; contacts this close to a face
    /// boundary may be classified either way (the edge contact covers them).
    pub trim_chord: f64,
    /// Slack allowed in sampled surface boxes before they are grown by the
    /// interpolation bound, in mm.
    pub box_slack: f64,
}

impl Default for BuildOptions {
    fn default() -> Self {
        BuildOptions {
            trim_chord: 1e-3,
            box_slack: 0.05,
        }
    }
}

#[derive(Debug)]
pub struct QueryGeometry<'a> {
    pub body: Cow<'a, BrepBody>,
    /// Per face; `None` when it is not in the query.
    pub faces: Vec<Option<QueryFace>>,
    pub prims: Vec<Prim>,
    /// Per primitive: the sub-boxes of a B-spline patch, else empty.
    subs: Vec<Box<[SubBox]>>,
    /// Per primitive: the smooth pieces of a face that is solved by Newton
    /// from seeds with some tool, else empty.
    starts: Vec<Box<[Start]>>,
    /// Per face: its first primitive and how many (a face's patches are
    /// contiguous).
    face_prims: Vec<(u32, u32)>,
    pub bvh: Bvh,
    /// The trim chord ([`BuildOptions::trim_chord`]).
    pub trim_chord: f64,
}

/// A face whose trim could not be built, so that no query sees it: a tool
/// goes through it (#165).
#[derive(Clone, PartialEq, Debug)]
pub struct BlindFace {
    pub face: u32,
    /// A place on it: on an edge, or of its surface when it has none.
    pub at: Point3,
    pub why: TrimError,
}

impl BlindFace {
    pub fn new(body: &BrepBody, face: u32, why: TrimError) -> BlindFace {
        let f = &body.faces[face as usize];
        let edge = f
            .loops
            .iter()
            .flat_map(|&l| &body.loops[l as usize].coedges)
            .map(|&c| &body.edges[body.coedges[c as usize].edge as usize])
            .next();
        let at = match (&why, edge) {
            (TrimError::Open(p) | TrimError::Off(p), _) => *p,
            (_, Some(e)) => body.vertices[e.v0 as usize].p,
            (_, None) => body.surfaces[f.surface as usize].eval(0.0, 0.0),
        };
        BlindFace { face, at, why }
    }
}

fn iv(lo: f64, hi: f64) -> Interval {
    Interval { lo, hi }
}

/// Exact box of `o + a·cos t·x + b·sin t·y` over `range`.
fn ellipse_box(o: Point3, x: Vec3, y: Vec3, a: f64, b: f64, range: Interval) -> Aabb3 {
    let at = |t: f64| {
        let (s, c) = libm::sincos(t);
        o + x * (a * c) + y * (b * s)
    };
    let mut bx = Aabb3::from_points(&[at(range.lo), at(range.hi)]);
    let comps = |v: Vec3| [v.x(), v.y(), v.z()];
    let (xs, ys) = (comps(x), comps(y));
    for k in 0..3 {
        // Extremes of coordinate k where tan t = b·y_k / (a·x_k).
        let t0 = libm::atan2(b * ys[k], a * xs[k]);
        let first = ((range.lo - t0) / std::f64::consts::PI).ceil() as i64;
        let last = ((range.hi - t0) / std::f64::consts::PI).floor() as i64;
        for n in first..=last.min(first + 4) {
            bx = bx.with_point(at(t0 + n as f64 * std::f64::consts::PI));
        }
    }
    bx
}

/// A box containing `curve` over `range`.
pub fn curve_box(curve: &Curve3, range: Interval) -> Aabb3 {
    match curve {
        Curve3::Line { .. } => Aabb3::from_points(&[curve.eval(range.lo), curve.eval(range.hi)]),
        Curve3::Circle { frame, radius } => ellipse_box(
            frame.origin,
            frame.x.get(),
            frame.y().get(),
            *radius,
            *radius,
            range,
        ),
        Curve3::Ellipse { frame, a, b } => {
            ellipse_box(frame.origin, frame.x.get(), frame.y().get(), *a, *b, range)
        }
        Curve3::BSpline(b) => {
            // The Bézier points of the curve cut to the range: a box that
            // shrinks with the range, also inside one span, so that halving
            // an edge (`solve::edge_split`) leaves the halves out of reach.
            let d = b.domain();
            let r = Interval {
                lo: range.lo.clamp(d.lo, d.hi),
                hi: range.hi.clamp(d.lo, d.hi),
            };
            if let Some(bx) = b.segment_bounds(r, 1).and_then(|v| v.first().copied()) {
                return bx;
            }
            // Poles of every span the range touches (convex hull property).
            let (k, poles, p) = (b.knots(), b.poles(), b.degree() as usize);
            let mut bx = Aabb3::empty();
            for i in p..poles.len() {
                if k[i + 1] > k[i] && k[i + 1] >= range.lo && k[i] <= range.hi {
                    for q in &poles[i - p..=i] {
                        bx = bx.with_point(*q);
                    }
                }
            }
            bx
        }
        Curve3::Offset { .. } => {
            // Spike: sampled, grown by the chord (not a proven bound).
            let chord = 1e-3;
            let pts: Vec<Point3> = curve
                .tessellate(range, chord)
                .into_iter()
                .map(|x| x.1)
                .collect();
            Aabb3::from_points(&pts).expand(10.0 * chord)
        }
    }
}

/// Bounds on `|Suu|` and `|Svv|` over `uv`, if known in closed form.
pub(crate) fn second_derivative_bounds(s: &Surface, uv: UvBox) -> Option<(f64, f64)> {
    Some(match s {
        Surface::Plane { .. } => (0.0, 0.0),
        Surface::Cylinder { r, .. } => (*r, 0.0),
        Surface::Cone { r, semi_angle, .. } => {
            let t = libm::tan(*semi_angle);
            ((r + uv.v.lo * t).abs().max((r + uv.v.hi * t).abs()), 0.0)
        }
        Surface::Sphere { r, .. } => (*r, *r),
        Surface::Torus { major, minor, .. } => (major + minor, *minor),
        _ => return None,
    })
}

/// A box containing `s` over `uv`: grid samples grown by the bilinear
/// interpolation error `(Δu²·|Suu| + Δv²·|Svv|) / 8`. Kinds without a
/// closed-form bound use the largest sampled second derivative times 2
/// (spike; not a proven bound).
fn sampled_box(s: &Surface, uv: UvBox, slack: f64) -> Aabb3 {
    let (muu, mvv) = second_derivative_bounds(s, uv).unwrap_or_else(|| {
        let (mut a, mut b) = (0.0f64, 0.0f64);
        for i in 0..=8 {
            for j in 0..=8 {
                let d = s.derivs(uv.u.at(i as f64 / 8.0), uv.v.at(j as f64 / 8.0));
                a = a.max(d.suu.length());
                b = b.max(d.svv.length());
            }
        }
        (2.0 * a, 2.0 * b)
    });
    let steps =
        |len: f64, m: f64| ((len * (m / (8.0 * slack)).sqrt()).ceil() as usize).clamp(1, 256);
    let (nu, nv) = (steps(uv.u.length(), muu), steps(uv.v.length(), mvv));
    let (du, dv) = (uv.u.length() / nu as f64, uv.v.length() / nv as f64);
    let grow = (du * du * muu + dv * dv * mvv) / 8.0;
    let mut bx = Aabb3::empty();
    for i in 0..=nu {
        for j in 0..=nv {
            bx =
                bx.with_point(s.eval(uv.u.at(i as f64 / nu as f64), uv.v.at(j as f64 / nv as f64)));
        }
    }
    bx.expand(grow)
}

/// A box containing `s` over `uv`.
pub fn surface_box(s: &Surface, uv: UvBox, slack: f64) -> Aabb3 {
    match s {
        Surface::Extrusion { profile, dir } => {
            let b = curve_box(profile, uv.u);
            let (lo, hi) = (dir.get() * uv.v.lo, dir.get() * uv.v.hi);
            Aabb3 {
                min: b.min + lo,
                max: b.max + lo,
            }
            .union(&Aabb3 {
                min: b.min + hi,
                max: b.max + hi,
            })
        }
        _ => sampled_box(s, uv, slack),
    }
}

fn intersect(a: Interval, b: Interval) -> Option<Interval> {
    Interval::new(a.lo.max(b.lo), a.hi.min(b.hi))
}

impl<'a> QueryGeometry<'a> {
    /// The query geometry of the whole body, or the faces it could not see.
    pub fn new(
        body: &'a BrepBody,
        opts: &BuildOptions,
    ) -> Result<QueryGeometry<'a>, Vec<BlindFace>> {
        QueryGeometry::with_faces(body, opts, |_| true)
    }

    /// The query geometry of the faces for which `keep` is true, with the
    /// edges and vertices that bound them, or those of them it could not
    /// see. Other faces are `None` in `faces`.
    pub fn with_faces(
        body: &'a BrepBody,
        opts: &BuildOptions,
        keep: impl Fn(u32) -> bool,
    ) -> Result<QueryGeometry<'a>, Vec<BlindFace>> {
        let (q, blind) = QueryGeometry::partial(body, opts, keep);
        if blind.is_empty() { Ok(q) } else { Err(blind) }
    }

    /// As [`QueryGeometry::with_faces`], but the faces it cannot see come
    /// beside a query that lacks them (their edges and vertices are in it).
    /// Only for a caller that tells the user about each of them, and drives
    /// no tool by the answers: those go through the faces.
    #[must_use]
    pub fn partial(
        body: &'a BrepBody,
        opts: &BuildOptions,
        keep: impl Fn(u32) -> bool,
    ) -> (QueryGeometry<'a>, Vec<BlindFace>) {
        let mut prims = Vec::new();
        let mut subs: Vec<Box<[SubBox]>> = Vec::new();
        let mut pieces: Vec<Box<[Start]>> = Vec::new();
        let mut face_prims: Vec<(u32, u32)> = vec![(0, 0); body.faces.len()];
        let mut boxes = Vec::new();
        let mut faces = Vec::with_capacity(body.faces.len());
        let mut blind = Vec::new();
        let mut edge_used = vec![false; body.edges.len()];
        for (fi, f) in body.faces.iter().enumerate() {
            if !keep(fi as u32) {
                continue;
            }
            for &l in &f.loops {
                for &c in &body.loops[l as usize].coedges {
                    edge_used[body.coedges[c as usize].edge as usize] = true;
                }
            }
        }
        let mut vertex_used = vec![false; body.vertices.len()];
        for (ei, e) in body.edges.iter().enumerate() {
            if edge_used[ei] {
                vertex_used[e.v0 as usize] = true;
                vertex_used[e.v1 as usize] = true;
            }
        }
        for (fi, f) in body.faces.iter().enumerate() {
            let fi = fi as u32;
            let first_prim = prims.len() as u32;
            if !keep(fi) {
                faces.push(None);
                continue;
            }
            let s = &body.surfaces[f.surface as usize];
            let trim = match Trim::build(body, fi, opts.trim_chord) {
                Ok(t) => t,
                Err(e) => {
                    blind.push(BlindFace::new(body, fi, e));
                    faces.push(None);
                    continue;
                }
            };
            // Grow the box: the trim polylines cut corners by up to a chord.
            let t = trim.uv_box();
            let gu = 1e-3 * t.u.length() + 1e-9;
            let gv = 1e-3 * t.v.length() + 1e-9;
            let mut uv = UvBox::new(iv(t.u.lo - gu, t.u.hi + gu), iv(t.v.lo - gv, t.v.hi + gv));
            if let Surface::Sphere { .. } = s {
                uv.v = intersect(
                    uv.v,
                    iv(-std::f64::consts::FRAC_PI_2, std::f64::consts::FRAC_PI_2),
                )
                .unwrap_or(uv.v);
            }
            if let Surface::Cone { r, semi_angle, .. } = s {
                // Not past the apex: a contact on the cone's other half
                // looks like the face's own (#153).
                let apex = -r / libm::tan(*semi_angle);
                if t.v.lo + gv >= apex {
                    uv.v.lo = uv.v.lo.max(apex);
                } else if t.v.hi - gv <= apex {
                    uv.v.hi = uv.v.hi.min(apex);
                }
            }
            match s {
                Surface::BSpline(b) => {
                    let d = b.domain();
                    // A face box beyond the domain (periodic surface across
                    // its seam) takes the whole domain.
                    let fu = intersect(uv.u, d.u)
                        .filter(|_| uv.u.hi <= d.u.hi + gu && uv.u.lo >= d.u.lo - gu)
                        .unwrap_or(d.u);
                    let fv = intersect(uv.v, d.v)
                        .filter(|_| uv.v.hi <= d.v.hi + gv && uv.v.lo >= d.v.lo - gv)
                        .unwrap_or(d.v);
                    uv = UvBox::new(fu, fv);
                    for (pb, bx) in b.patches() {
                        if let (Some(u), Some(v)) = (intersect(pb.u, uv.u), intersect(pb.v, uv.v))
                            && u.length() > 0.0
                            && v.length() > 0.0
                        {
                            let puv = UvBox::new(u, v);
                            prims.push(Prim::Face { face: fi, uv: puv });
                            subs.push(patch_sub_boxes(s, puv, bx));
                            pieces.push(starts(s, puv, uv, trim.closes(uv)).into());
                            boxes.push(*bx);
                        }
                    }
                }
                _ => {
                    prims.push(Prim::Face { face: fi, uv });
                    subs.push(Box::default());
                    pieces.push(match s {
                        Surface::Plane { .. } => Box::default(),
                        _ => starts(s, uv, uv, trim.closes(uv)).into(),
                    });
                    boxes.push(surface_box(s, uv, opts.box_slack).expand(opts.trim_chord));
                }
            }
            face_prims[fi as usize] = (first_prim, prims.len() as u32 - first_prim);
            let rim = trim.loops_uv().iter().map(|l| Rim::new(s, l)).collect();
            faces.push(Some(QueryFace { trim, uv, rim }));
        }
        for (ei, e) in body.edges.iter().enumerate() {
            let Some(c) = e.curve else { continue };
            if !edge_used[ei] {
                continue;
            }
            prims.push(Prim::Edge(ei as u32));
            let curve = &body.curves[c as usize];
            let whole = curve_box(curve, e.range);
            subs.push(match curve {
                Curve3::BSpline(_) if e.range.length() > 0.0 => {
                    curve_sub_boxes(curve, e.range, &whole)
                }
                _ => Box::default(),
            });
            boxes.push(whole);
        }
        for (vi, v) in body.vertices.iter().enumerate() {
            if !vertex_used[vi] {
                continue;
            }
            prims.push(Prim::Vertex(vi as u32));
            subs.push(Box::default());
            boxes.push(Aabb3::from_points(&[v.p]));
        }
        pieces.resize(prims.len(), Box::default());
        let q = QueryGeometry {
            body: Cow::Borrowed(body),
            faces,
            bvh: Bvh::new(&boxes),
            trim_chord: opts.trim_chord,
            prims,
            subs,
            starts: pieces,
            face_prims,
        };
        (q, blind)
    }

    /// The same geometry with its own copy of the body, for a query that
    /// outlives the body it was built from.
    pub fn into_owned(self) -> QueryGeometry<'static> {
        QueryGeometry {
            body: Cow::Owned(self.body.into_owned()),
            faces: self.faces,
            prims: self.prims,
            subs: self.subs,
            starts: self.starts,
            face_prims: self.face_prims,
            bvh: self.bvh,
            trim_chord: self.trim_chord,
        }
    }

    /// The smooth pieces of face primitive `i` (empty for planes, edges and
    /// vertices).
    pub(super) fn starts(&self, i: u32) -> &[Start] {
        &self.starts[i as usize]
    }

    /// Sub-boxes of B-spline patch primitive `i` (empty for other kinds).
    pub fn sub_boxes(&self, i: u32) -> &[SubBox] {
        &self.subs[i as usize]
    }

    /// The primitives of face `face` (its patches), as a range of indices.
    pub fn face_prims(&self, face: u32) -> std::ops::Range<u32> {
        let (a, n) = self.face_prims[face as usize];
        a..a + n
    }

    /// Box of primitive `i`.
    pub fn prim_box(&self, i: u32) -> &Aabb3 {
        self.bvh.item_box(i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cutter::synth::{Builder, bspline_square, tiled};
    use fluut_geom::{BSplineCurve3, Frame};
    use std::sync::Arc;

    fn contains_all(b: &Aabb3, pts: impl IntoIterator<Item = Point3>) {
        for p in pts {
            assert!(b.expand(1e-9).contains(p), "{p:?} outside {b:?}");
        }
    }

    #[test]
    fn arc_boxes_are_exact_and_contain_the_arc() {
        let f = Frame::new(
            Point3::new(1.0, 2.0, 3.0),
            Vec3::new(0.3, -0.2, 1.0),
            Vec3::new(1.0, 1.0, 0.0),
        )
        .unwrap();
        let c = Curve3::circle(f, 2.0).unwrap();
        for range in [iv(0.0, 6.2), iv(-1.0, 0.5), iv(2.0, 2.1)] {
            let b = curve_box(&c, range);
            let pts: Vec<Point3> = (0..=1000)
                .map(|i| c.eval(range.at(i as f64 / 1000.0)))
                .collect();
            contains_all(&b, pts.iter().copied());
            let tight = Aabb3::from_points(&pts);
            assert!((b.max - tight.max).length() < 1e-4 && (b.min - tight.min).length() < 1e-4);
        }
    }

    #[test]
    fn bspline_curve_box_contains_the_range() {
        let poles: Vec<Point3> = (0..7)
            .map(|i| Point3::new(i as f64, libm::sin(i as f64), 0.3 * i as f64))
            .collect();
        let k = vec![0.0, 0.0, 0.0, 0.0, 0.25, 0.5, 0.75, 1.0, 1.0, 1.0, 1.0];
        let c = Curve3::BSpline(Arc::new(BSplineCurve3::new(3, k, poles, None).unwrap()));
        let r = iv(0.3, 0.6);
        let b = curve_box(&c, r);
        contains_all(&b, (0..=500).map(|i| c.eval(r.at(i as f64 / 500.0))));
        assert!(b.max.x() < 6.0, "only spans touching the range");
    }

    /// A box of part of one span shrinks with the part (#32): with the
    /// span's poles alone, halving a one-span edge in `solve::edge_split`
    /// never left a half out of reach, and a clearance query with a small
    /// ball split it 2¹⁴ times, for seconds per query.
    #[test]
    fn bspline_curve_box_shrinks_inside_one_span() {
        let poles = vec![
            Point3::new(0.0, 0.0, 0.0),
            Point3::new(2.0, 3.0, 1.0),
            Point3::new(4.0, -3.0, 2.0),
            Point3::new(6.0, 0.0, 0.5),
        ];
        let k = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
        let c = Curve3::BSpline(Arc::new(BSplineCurve3::new(3, k, poles, None).unwrap()));
        for r in [iv(0.0, 1.0), iv(0.2, 0.3), iv(0.5, 0.501), iv(0.999, 1.0)] {
            let b = curve_box(&c, r);
            let pts: Vec<Point3> = (0..=500).map(|i| c.eval(r.at(i as f64 / 500.0))).collect();
            contains_all(&b, pts.iter().copied());
            if r.length() > 0.1 {
                continue;
            }
            // A short part: close to the points' own box.
            let tight = Aabb3::from_points(&pts);
            let slack = 0.1 * (tight.max - tight.min).length() + 1e-9;
            assert!(
                (b.max - tight.max).length() <= slack && (b.min - tight.min).length() <= slack,
                "{r:?}: {b:?} against {tight:?}"
            );
        }
        // Out of the domain the curve is clamped: the end point.
        let b = curve_box(&c, iv(1.0, 1.5));
        contains_all(&b, [c.eval(1.0)]);
    }

    #[test]
    fn surface_boxes_contain_dense_samples() {
        let f = Frame::new(
            Point3::new(0.5, -1.0, 2.0),
            Vec3::new(0.2, 0.4, 1.0),
            Vec3::new(1.0, 0.0, 0.0),
        )
        .unwrap();
        let cases = [
            (
                Surface::cylinder(f, 3.0).unwrap(),
                UvBox::new(iv(0.1, 2.9), iv(-1.0, 2.0)),
            ),
            (
                Surface::cone(f, 1.0, 0.5).unwrap(),
                UvBox::new(iv(-1.0, 4.0), iv(0.0, 3.0)),
            ),
            (
                Surface::sphere(f, 2.0).unwrap(),
                UvBox::new(iv(0.3, 5.0), iv(-1.2, 1.4)),
            ),
            (
                Surface::torus(f, 4.0, 1.0).unwrap(),
                UvBox::new(iv(0.0, 3.0), iv(-2.0, 2.5)),
            ),
        ];
        for (s, uv) in cases {
            let b = surface_box(&s, uv, 0.05);
            contains_all(
                &b,
                (0..=200).flat_map(|i| {
                    let s = &s;
                    (0..=200)
                        .map(move |j| s.eval(uv.u.at(i as f64 / 200.0), uv.v.at(j as f64 / 200.0)))
                }),
            );
        }
    }

    #[test]
    fn query_geometry_of_a_tile_model() {
        let body = tiled(2, false);
        let g = QueryGeometry::new(&body, &BuildOptions::default()).unwrap();
        assert_eq!(body.faces.len(), 32);
        // Every face's primitive boxes contain dense samples of the trimmed face.
        for (i, p) in g.prims.iter().enumerate() {
            let Prim::Face { face, uv } = *p else {
                continue;
            };
            let q = g.faces[face as usize].as_ref().unwrap();
            let s = &body.surfaces[body.faces[face as usize].surface as usize];
            let b = g.prim_box(i as u32);
            for a in 0..=60 {
                for c in 0..=60 {
                    let (u, v) = (uv.u.at(a as f64 / 60.0), uv.v.at(c as f64 / 60.0));
                    if q.trim.contains(u, v) {
                        contains_all(b, [s.eval(u, v)]);
                    }
                }
            }
        }
    }

    #[test]
    fn bspline_face_is_split_into_patches() {
        let mut b = Builder::new("bump");
        let (s, bd) = bspline_square(Point3::ORIGIN, 10.0, 6, |i, j| ((i * j) % 3) as f64);
        b.bspline_patch(s, bd);
        let body = b.build();
        let g = QueryGeometry::new(&body, &BuildOptions::default()).unwrap();
        let n = g
            .prims
            .iter()
            .filter(|p| matches!(p, Prim::Face { .. }))
            .count();
        assert_eq!(n, 9);
    }
}
