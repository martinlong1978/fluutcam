// SPDX-License-Identifier: MIT OR Apache-2.0

//! Plane sections of the Setup's solids as exact 2-D regions (spec 04
//! §4.4, D03 §5.1, D08 §7.1).
//!
//! Each face's surface is cut by the plane `z` (D02 §5). The section curve
//! is split where the face's edges cross the plane, and the pieces whose
//! middle lies inside the face's trim are kept. The pieces of every face
//! are projected onto XY as lines and arcs and joined end to end, each at the
//! edge crossing it shares with the piece of the next face (`join.rs`).
//! Closed chains nest into a region by the even–odd rule.
//!
//! A plane at the height of a horizontal face touches it everywhere
//! (CH-03): callers take the section a little above such levels.

use crate::chain::{Piece, project_curve};
use crate::cutter::trim::Trim;
use crate::drive::nest;
use crate::geometry::{BodyGeom, SetupGeometry, face_id};
use crate::monitor::{Monitor, check};
use crate::region::Region2;
use fluut_geom::{
    Curve3, Interval, Point2, Point3, SectionCurve, SectionPlane, Surface, Tol, UvBox,
    plane_section,
};
use fluut_topo::BrepBody;
use join::{Part, closed_chains};

mod join;

/// The chord of the face trims, mm.
const TRIM_CHORD: f64 = 1e-5;
/// Edges crossed with a plane between two checks for a cancel.
const EDGE_CHECK: u32 = 256;
/// Ends of pieces that share no edge crossing are joined over this much at
/// least, and never over more than [`GAP_MOST`], mm.
const GAP_LEAST: f64 = 1e-3;
const GAP_MOST: f64 = 0.05;
/// The farthest that an edge may stand off its face, mm, and a crossing of it
/// off the section of that face, which is farther where the face is nearly
/// level.
const OFF_FACE_MOST: f64 = 0.1;
const OFF_CURVE_MOST: f64 = 1.0;

/// One face, ready to be sectioned.
#[derive(Debug)]
struct SFace {
    id: String,
    surface: Surface,
    trim: Trim,
    /// The trim's parameter box, grown so section curves reach past the
    /// face's edges.
    uv: UvBox,
    edges: Vec<u32>,
}

#[derive(Debug)]
struct SBody<'a> {
    body: &'a BrepBody,
    faces: Vec<SFace>,
}

/// The faces of a Setup's solids, prepared once for many sections.
#[derive(Debug)]
pub struct Sectioner<'a> {
    bodies: Vec<SBody<'a>>,
    tol: f64,
    monitor: Option<&'a dyn Monitor>,
}

/// A section: the material region and the pieces it is bounded by, with
/// the id of the face each comes from.
#[derive(Debug, Clone, Default)]
pub struct Section {
    pub region: Region2,
    pub pieces: Vec<(Piece, String)>,
}

impl<'a> Sectioner<'a> {
    /// Prepares every face of every solid of `g`; `tol` is the chord
    /// tolerance of non-circular section curves.
    pub fn new(g: &'a SetupGeometry, tol: f64) -> Result<Sectioner<'a>, String> {
        Sectioner::watched(g, tol, None)
    }

    /// As [`Sectioner::new`], looking for a cancel at every face, here and
    /// in each [`Sectioner::section`]: on a model of thousands of B-spline
    /// faces either takes seconds (#42).
    pub fn watched(
        g: &'a SetupGeometry,
        tol: f64,
        monitor: Option<&'a dyn Monitor>,
    ) -> Result<Sectioner<'a>, String> {
        let mut bodies = Vec::new();
        for b in &g.bodies {
            let BodyGeom::Brep(body) = &b.geom else {
                continue;
            };
            let mut faces = Vec::new();
            for (fi, f) in body.faces.iter().enumerate() {
                check(monitor);
                // The trim polygon stands inside curved edges by up to its
                // chord. A span of a section between two edge crossings is
                // kept when its middle is inside, so the chord is kept well
                // under the lengths pieces are joined across, whatever the
                // machining tolerance, and under the 1e-4 mm above
                // horizontal edges that 3-D roughing takes sections (#43).
                let trim = Trim::build(body, fi as u32, TRIM_CHORD).map_err(|e| {
                    format!(
                        "face {} cannot be sectioned: {e}",
                        face_id(&b.id, body.pick_id(fi as u32))
                    )
                })?;
                let t = trim.uv_box();
                // Not past a whole turn: the section of a round face would go
                // over itself at the seam (#243).
                let grow = |i: Interval, turn: Option<f64>| {
                    let g = 1e-2 * i.length() + 1e-6;
                    let g = turn.map_or(g, |t| g.min(0.5 * (t - i.length()).max(0.0)));
                    Interval {
                        lo: i.lo - g,
                        hi: i.hi + g,
                    }
                };
                let surface = body.surfaces[f.surface as usize].clone();
                let turn = surface.periodicity();
                let mut edges = Vec::new();
                for &l in &f.loops {
                    for &c in &body.loops[l as usize].coedges {
                        edges.push(body.coedges[c as usize].edge);
                    }
                }
                edges.sort_unstable();
                edges.dedup();
                faces.push(SFace {
                    id: face_id(&b.id, body.pick_id(fi as u32)),
                    surface,
                    uv: UvBox::new(grow(t.u, turn.0), grow(t.v, turn.1)),
                    trim,
                    edges,
                });
            }
            bodies.push(SBody { body, faces });
        }
        Ok(Sectioner {
            bodies,
            tol: tol.max(1e-4),
            monitor,
        })
    }

    /// The section at height `z`. Fails when the pieces do not close
    /// (an open shell, or a face the plane only touches).
    pub fn section(&self, z: f64) -> Result<Section, String> {
        let plane = SectionPlane::horizontal(z);
        let mut region = Region2::empty();
        let mut all = Vec::new();
        for b in &self.bodies {
            let tol = Tol::for_machining(b.body.tol_model.max(1e-6), self.tol);
            let mut crossings = Vec::with_capacity(b.body.edges.len());
            let mut count = 0;
            for e in 0..b.body.edges.len() as u32 {
                if e % EDGE_CHECK == 0 {
                    check(self.monitor);
                }
                let of: Vec<Crossing> = edge_crossings(b.body, e, z)
                    .into_iter()
                    .enumerate()
                    .map(|(i, p)| Crossing { p, node: count + i })
                    .collect();
                count += of.len();
                crossings.push(of);
            }
            // Crossings at the same place of a curve are one.
            let mut same = Same::new(count);
            // How far the edges crossed stand off their faces.
            let mut off = 0.0f64;
            let mut parts = Vec::new();
            let mut ids = Vec::new();
            for f in &b.faces {
                check(self.monitor);
                let s = plane_section(&f.surface, f.uv, &plane, &tol);
                let mut curves: Vec<&SectionCurve> =
                    s.curves.iter().filter(|c| !c.tangent).collect();
                without_copies(&mut curves, &tol);
                let cuts = cuts(&curves, f, &crossings, &tol, &mut off);
                for (c, cuts) in curves.iter().zip(cuts) {
                    for (range, ends) in split(&c.curve, c.range, f, cuts, &tol, &mut same) {
                        let mut p = project_curve(&c.curve, range, self.tol);
                        snap(&mut p, ends);
                        let nodes = ends.map(|e| e.map(|c| c.node));
                        if !p.segs.is_empty() {
                            parts.push(Part { piece: p, nodes });
                            ids.push(f.id.clone());
                        } else if let [Some(a), Some(b)] = nodes {
                            same.join(a, b);
                        }
                    }
                }
            }
            for p in &mut parts {
                p.nodes = p.nodes.map(|n| n.map(|n| same.of(n)));
            }
            let pieces = parts.iter().map(|p| p.piece.clone()).zip(ids);
            all.extend(pieces);
            let gap = (4.0 * off).max(b.body.tol_model).clamp(GAP_LEAST, GAP_MOST);
            let Some(chains) = closed_chains(parts, gap, GAP_MOST) else {
                return Err(format!(
                    "the section of {} at Z {z} is not closed",
                    b.body.name
                ));
            };
            let r = nest(chains.iter().map(|c| c.ccw_loop()).collect());
            region = if region.is_empty() {
                r
            } else {
                region.union(&r)
            };
        }
        Ok(Section {
            region: snapped(&region),
            pieces: all,
        })
    }
}

/// Where an edge crosses the plane. `node` tells the crossings of a body
/// apart: the faces on both sides of the edge have the same one.
#[derive(Debug, Clone, Copy)]
struct Crossing {
    p: Point3,
    node: usize,
}

/// Which nodes are the same one.
struct Same(Vec<usize>);

impl Same {
    fn new(n: usize) -> Same {
        Same((0..n).collect())
    }

    fn of(&mut self, mut n: usize) -> usize {
        while self.0[n] != n {
            self.0[n] = self.0[self.0[n]];
            n = self.0[n];
        }
        n
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.of(a), self.of(b));
        self.0[a.max(b)] = a.min(b);
    }
}

/// Points where edge `e` crosses the plane `z`.
fn edge_crossings(b: &BrepBody, e: u32, z: f64) -> Vec<Point3> {
    let ed = &b.edges[e as usize];
    let Some(ci) = ed.curve else {
        return Vec::new();
    };
    let c = &b.curves[ci as usize];
    let pts = c.tessellate(ed.range, 1e-3);
    let mut out = Vec::new();
    for w in pts.windows(2) {
        let (t0, p0) = w[0];
        let (t1, p1) = w[1];
        let (f0, f1) = (p0.z() - z, p1.z() - z);
        if f0 == 0.0 {
            out.push(p0);
            continue;
        }
        if f0 * f1 >= 0.0 {
            continue;
        }
        let (mut lo, mut hi, mut flo) = (t0, t1, f0);
        for _ in 0..80 {
            let mid = 0.5 * (lo + hi);
            let fm = c.eval(mid).z() - z;
            if (fm < 0.0) == (flo < 0.0) {
                lo = mid;
                flo = fm;
            } else {
                hi = mid;
            }
        }
        let p = c.eval(0.5 * (lo + hi));
        out.push(Point3::new(p.x(), p.y(), z));
    }
    if let Some(&(_, p)) = pts.last()
        && p.z() == z
    {
        out.push(p);
    }
    out
}

/// Leaves out the curves that run along another one all the way. Marching a
/// free-form face can find one curve from two seeds, and the crossings at its
/// ends would go to one copy each, so that neither was ended (#243).
fn without_copies(curves: &mut Vec<&SectionCurve>, tol: &Tol) {
    /// Places looked at along a curve.
    const AT: usize = 8;
    let along = |a: &SectionCurve, b: &SectionCurve| {
        let within = 2.0 * fit(&a.curve, tol).min(fit(&b.curve, tol));
        within > 0.0
            && (0..=AT).all(|k| {
                let p = a.curve.eval(a.range.at(k as f64 / AT as f64));
                b.curve.closest(p, b.range, tol).1 <= within
            })
    };
    let mut i = 0;
    while i < curves.len() {
        let c = curves[i];
        let copy = (curves.iter().enumerate()).any(|(j, o)| {
            // Of two that run along each other the longer one stays.
            let (a, b) = (c.range.length(), o.range.length());
            j != i && (a < b || (a == b && j < i)) && along(c, o)
        });
        if copy {
            curves.remove(i);
        } else {
            i += 1;
        }
    }
}

/// How far a section curve may stand off the true section. Closed-form
/// sections are exact. Marched ones (B-splines) are exact at their nodes
/// only, and stand off by up to half the machining tolerance between them
/// (#43).
fn fit(c: &Curve3, tol: &Tol) -> f64 {
    if matches!(c, Curve3::BSpline(_)) {
        tol.machining
    } else {
        0.0
    }
}

/// The crossings of face `f`'s edges that end each of its section
/// `curves`, with their parameters there. `off` grows to how far the edges
/// stand off the face.
///
/// Each crossing goes to the curve nearest to it, if that is as near as it
/// can be ([`reach`]). Edges written by CAD systems often leave their faces by
/// more than the model tolerance; a crossing that missed its curve would
/// leave the piece running on past the face's edge (#43).
fn cuts(
    curves: &[&SectionCurve],
    f: &SFace,
    crossings: &[Vec<Crossing>],
    tol: &Tol,
    off: &mut f64,
) -> Vec<Vec<(f64, Crossing)>> {
    let mut out = vec![Vec::new(); curves.len()];
    for &e in &f.edges {
        for &x in &crossings[e as usize] {
            let mut best: Option<(usize, f64, f64)> = None;
            for (i, c) in curves.iter().enumerate() {
                let (t, d) = c.curve.closest(x.p, c.range, tol);
                if best.is_none_or(|(.., bd)| d < bd) {
                    best = Some((i, t, d));
                }
            }
            let Some((i, t, d)) = best else { continue };
            let fit = fit(&curves[i].curve, tol);
            // A face next to upright or level gets the section of one that is
            // (`tol.angle`), which leaves the plane by that angle over its
            // size: only the way across counts, and what the height makes of
            // it.
            let q = curves[i].curve.eval(t);
            let d = if d > NEAR { across(x.p, q) } else { d };
            // Nearly on it: there is no need to look at the face.
            if d > NEAR {
                let Some((stands_off, reach)) = reach(f, x.p, (q.z() - x.p.z()).abs(), tol) else {
                    continue;
                };
                if d > 2.0 * (reach + fit) + GAP_LEAST || d > OFF_CURVE_MOST + fit {
                    continue;
                }
                *off = off.max(stands_off);
            }
            out[i].push((t, x));
        }
    }
    out
}

/// A crossing this near to a section curve is on it, mm. One on the curve can
/// be found farther off: the nearest point of an ellipse that is almost round
/// is found to about a millionth of a turn.
const NEAR: f64 = 1e-5;

/// How far `p`, a point of an edge of face `f`, is off the face, and how far
/// off a section of the face, itself `by` too high or too low, it is for that:
/// more, the more level the face is there. `None` when it is too far off to be
/// on the edge of `f`.
fn reach(f: &SFace, p: Point3, by: f64, tol: &Tol) -> Option<(f64, f64)> {
    let c = f.surface.closest(p, f.uv, tol);
    // Where the surface has no normal (the tip of a cone) any slope can be.
    let level = f.surface.normal(c.u, c.v).map_or(1.0, |n| n.get().z());
    let slope = (1.0 - level * level).max(0.0).sqrt();
    (c.dist <= OFF_FACE_MOST).then_some((c.dist, (c.dist + by) / slope.max(1e-9)))
}

fn across(a: Point3, b: Point3) -> f64 {
    Point2::new(a.x(), a.y()).distance(Point2::new(b.x(), b.y()))
}

/// Sub-ranges of a section curve that lie on face `f`, split at `cuts`
/// (from [`cuts`]), with those edge crossings at their ends.
fn split(
    c: &Curve3,
    range: Interval,
    f: &SFace,
    mut cuts: Vec<(f64, Crossing)>,
    tol: &Tol,
    same: &mut Same,
) -> Vec<(Interval, [Option<Crossing>; 2])> {
    // The middle of a span is on the face when the surface is found there
    // (not clamped at the parameter box) inside the trim.
    let near = 1e-6 + 10.0 * tol.model + fit(c, tol);
    cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
    cuts.dedup_by(|a, b| {
        let one = (a.0 - b.0).abs() <= 1e-12;
        if one {
            same.join(a.1.node, b.1.node);
        }
        one
    });
    let closed = c.eval(range.lo).distance(c.eval(range.hi)) <= 1e-9;
    let mut spans: Vec<(f64, f64, Option<Crossing>, Option<Crossing>)> = Vec::new();
    if cuts.is_empty() {
        spans.push((range.lo, range.hi, None, None));
    } else if closed {
        let period = range.hi - range.lo;
        for i in 0..cuts.len() {
            let (t0, p0) = cuts[i];
            let (mut t1, p1) = cuts[(i + 1) % cuts.len()];
            if t1 <= t0 {
                t1 += period;
            }
            spans.push((t0, t1, Some(p0), Some(p1)));
        }
    } else {
        let mut prev = (range.lo, None);
        for &(t, p) in &cuts {
            spans.push((prev.0, t, prev.1, Some(p)));
            prev = (t, Some(p));
        }
        spans.push((prev.0, range.hi, prev.1, None));
    }
    spans
        .into_iter()
        .filter(|(a, b, _, _)| b - a > 1e-12)
        .filter(|&(a, b, _, _)| {
            let m = c.eval(0.5 * (a + b));
            let cp = f.surface.closest(m, f.uv, tol);
            cp.dist <= near && f.trim.contains(cp.u, cp.v)
        })
        .map(|(a, b, p0, p1)| (Interval { lo: a, hi: b }, [p0, p1]))
        .collect()
}

/// The region with vertices on a 1e-9 mm grid and bulges to 1e-12.
/// Rounding differences from the work-frame transform then vanish, so a
/// part moved with its work zero gives bit-identical sections and paths
/// (spec 04 §4.12.7 (3)).
fn snapped(r: &Region2) -> Region2 {
    let q = |v: f64, k: f64| (v * k).round() / k + 0.0;
    Region2 {
        loops: r
            .loops
            .iter()
            .map(|l| crate::region::Loop2 {
                verts: l
                    .verts
                    .iter()
                    .map(|v| crate::region::Vertex {
                        p: Point2::new(q(v.p.x(), 1e9), q(v.p.y(), 1e9)),
                        bulge: q(v.bulge, 1e12),
                    })
                    .collect(),
            })
            .collect(),
    }
}

/// Moves a piece's ends onto the exact edge crossings.
fn snap(p: &mut Piece, ends: [Option<Crossing>; 2]) {
    let xy = |c: Crossing| Point2::new(c.p.x(), c.p.y());
    if let (Some(q), Some(s)) = (ends[0], p.segs.first_mut()) {
        s.a = xy(q);
    }
    if let (Some(q), Some(s)) = (ends[1], p.segs.last_mut()) {
        s.b = xy(q);
    }
}
