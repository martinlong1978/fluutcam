// SPDX-License-Identifier: MIT OR Apache-2.0

//! The exact medial axis of a [`Region2`] bounded by lines and arcs
//! (CH-17, D09 §2.6).
//!
//! The axis is traced edge by edge (plan
//! `docs/plan/2026-11-01-medial-axis-engrave.md`). The sites are the lines
//! and arcs of the boundary and its reflex vertices. Each edge is the
//! bisector of two sites, kept exactly as the pair and a parameter range
//! on the right-hand site: [`MedialAxis::eval`] gives the point and its
//! clearance radius in closed form. The curves are lines, parabolas,
//! hyperbolas and ellipses ([`Conic`]).
//!
//! Walking along an edge with site R on the right, the foot on R moves
//! forward along the boundary (loops are counter-clockwise, holes
//! clockwise) and the foot on the left site L moves backward. An edge ends
//! where a third site becomes as near (a branch vertex), where a foot
//! leaves its site (the edge goes on with the next site), or at a convex
//! corner (a leaf with clearance 0).

mod overcut;
mod site;

pub use overcut::overcut;
pub use site::{Geom, dir, equidistant, equidistant_where};

use super::{Loop2, Region2, Seg2};
use crate::path2::seg_tangent;
use fluut_geom::{Point2, Vec2};
use std::collections::{BTreeMap, VecDeque};
use std::f64::consts::{PI, TAU};
use std::fmt;

/// Joints that turn by less than this (radians) are tangent: no branch
/// starts there and no point site is made. What a branch into such a
/// corner would add is thinner than a rounding error.
const TANGENT: f64 = 0.5 * site::ASIDE;

/// Distances within this fraction of the region's size are equal.
///
/// Where the feet of a vertex are close together, points up to about
/// √`TOL` of the size away still have equal distances to a fourth site, so
/// a large value joins vertices that are apart.
const TOL: f64 = 1e-9;

/// Details of the boundary below this fraction of the region's size are
/// left out, and so are branches that would add less. The foot of a point
/// on two sites this far apart is known to about 1e-16 / `DETAIL` of the
/// size, which must be less than `TOL`.
const DETAIL: f64 = 2e-7;

/// Intervals an edge is split into for the search of third sites.
const SPANS: usize = 16;

/// A boundary element the axis keeps its distance from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Site {
    pub geom: Geom,
    /// Index of the loop in the region.
    pub loop_ix: usize,
    /// The next site along the boundary when the joint is reflex or
    /// tangent (a foot moving forward goes on there); `None` at a convex
    /// corner.
    pub next: Option<usize>,
    pub prev: Option<usize>,
    /// The next site beyond a convex corner.
    pub corner: Option<usize>,
    /// The site before a convex corner at the start.
    pub start: Option<usize>,
    /// `(min, max)` corners of the site's bounding box.
    pub bbox: (Point2, Point2),
}

/// A vertex of the axis: a branch point, a leaf, or a point where an edge
/// changes sites.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub p: Point2,
    /// Clearance radius: the distance to the nearest boundary point.
    pub radius: f64,
    /// The sites at that distance, sorted.
    pub sites: Vec<usize>,
}

/// An edge: the points at equal distance from sites `left` and `right`
/// whose foot on `right` has a parameter in `[u0, u1]`. On a `steep` edge
/// that foot hardly moves, and a parameter stands for the same fraction of
/// the way between the nodes instead.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Edge {
    pub left: usize,
    pub right: usize,
    pub u0: f64,
    pub u1: f64,
    pub steep: bool,
    /// Nodes at `u0` and `u1`.
    pub a: usize,
    pub b: usize,
}

/// The curve an edge lies on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conic {
    Line,
    Parabola,
    Hyperbola,
    /// Includes circles (concentric arcs).
    Ellipse,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MedialError {
    /// The trace did not finish within its step limit (a bug or input far
    /// outside the tolerances).
    Runaway,
    /// A branch leaves the box of the region: the loops do not bound it.
    Outside,
}

impl fmt::Display for MedialError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MedialError::Runaway => f.write_str("the medial axis trace did not finish"),
            MedialError::Outside => {
                f.write_str("the medial axis leaves the shape: look for curves that touch or cross")
            }
        }
    }
}

/// The medial axis of a region.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MedialAxis {
    /// The sites, in coordinates relative to `origin`.
    pub sites: Vec<Site>,
    /// The middle of the region. Far from it the calculation would lose
    /// digits.
    pub origin: Vec2,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    /// Distance tolerance used by the trace.
    pub tol: f64,
    /// Smaller details of the boundary are left out. The clearance is off
    /// by up to this near them.
    pub detail: f64,
}

impl MedialAxis {
    /// The point of edge `e` at parameter `u` (see [`Edge`]) and its
    /// clearance radius. The ends are the nodes, bit for bit.
    pub fn eval(&self, e: &Edge, u: f64) -> (Point2, f64) {
        if u == e.u0 {
            let n = &self.nodes[e.a];
            return (n.p, n.radius);
        }
        if u == e.u1 {
            let n = &self.nodes[e.b];
            return (n.p, n.radius);
        }
        let (p, rho) = self.eval_inside(e, u);
        (p + self.origin, rho.max(0.0))
    }

    /// [`MedialAxis::eval`] between the nodes, relative to `origin`.
    fn eval_inside(&self, e: &Edge, u: f64) -> (Point2, f64) {
        let f = (u - e.u0) / (e.u1 - e.u0);
        let (a, b) = (&self.nodes[e.a], &self.nodes[e.b]);
        let pa = a.p + self.origin * -1.0;
        let on_chord = pa + (b.p - a.p) * f;
        let mid = (on_chord, a.radius + (b.radius - a.radius) * f);
        let r = &self.sites[e.right].geom;
        let l = &self.sites[e.left].geom;
        if let (Geom::Line { .. }, Geom::Line { .. }) = (l, r) {
            // Point and radius are affine in u: interpolate the nodes,
            // which is exact and stays accurate between nearly parallel
            // lines.
            return mid;
        }
        if e.steep {
            return site::onto_bisector(l, r, on_chord);
        }
        // There is always a point on a traced edge.
        r.bisector_at(l, u, f64::INFINITY).unwrap_or(mid)
    }

    /// The feet of the point at `u` on the left and right sites.
    pub fn feet(&self, e: &Edge, u: f64) -> (Point2, Point2) {
        let p = self.eval(e, u).0 + self.origin * -1.0;
        let l = &self.sites[e.left].geom;
        let r = &self.sites[e.right].geom;
        let ul = l.param(p).clamp(0.0, l.len());
        let ur = if e.steep { r.param(p) } else { u }.clamp(0.0, r.len());
        (l.foot(ul) + self.origin, r.foot(ur) + self.origin)
    }

    /// The kind of curve edge `e` lies on.
    pub fn conic(&self, e: &Edge) -> Conic {
        let l = self.sites[e.left].geom;
        let r = self.sites[e.right].geom;
        match (l, r) {
            (Geom::Line { .. }, Geom::Line { .. }) => Conic::Line,
            (Geom::Line { .. }, Geom::Circle { .. }) | (Geom::Circle { .. }, Geom::Line { .. }) => {
                Conic::Parabola
            }
            (Geom::Circle { c: c1, r: r1, .. }, Geom::Circle { c: c2, r: r2, .. }) => {
                if c1 == c2 || l.side() != r.side() {
                    Conic::Ellipse
                } else if r1 == r2 {
                    Conic::Line
                } else {
                    Conic::Hyperbola
                }
            }
        }
    }

    /// Parameters along `e`, from `u0` to `u1`, such that the polyline
    /// through the points in (x, y, `z_scale`·ρ) is within `tol` of the
    /// curve.
    pub fn sample(&self, e: &Edge, tol: f64, z_scale: f64) -> Vec<f64> {
        let at = |u: f64| -> [f64; 3] {
            let (p, rho) = self.eval(e, u);
            [p.x(), p.y(), rho * z_scale]
        };
        let mut out = vec![e.u0];
        let mut stack = vec![(e.u0, at(e.u0), e.u1, at(e.u1), 0u32)];
        while let Some((a, pa, b, pb, depth)) = stack.pop() {
            let flat = depth >= 24
                || [0.25, 0.5, 0.75].iter().all(|&f| {
                    let q = at(a + (b - a) * f);
                    let m = [
                        pa[0] + (pb[0] - pa[0]) * f,
                        pa[1] + (pb[1] - pa[1]) * f,
                        pa[2] + (pb[2] - pa[2]) * f,
                    ];
                    let d2 = (q[0] - m[0]).powi(2) + (q[1] - m[1]).powi(2) + (q[2] - m[2]).powi(2);
                    d2 <= tol * tol
                });
            if flat {
                out.push(b);
            } else {
                let m = 0.5 * (a + b);
                let pm = at(m);
                // Right half first on the stack, so the left half is
                // emitted first.
                stack.push((m, pm, b, pb, depth + 1));
                stack.push((a, pa, m, pm, depth + 1));
            }
        }
        out
    }

    /// Number of edges at each node.
    pub fn degrees(&self) -> Vec<usize> {
        let mut d = vec![0; self.nodes.len()];
        for e in &self.edges {
            d[e.a] += 1;
            d[e.b] += 1;
        }
        d
    }
}

/// The medial axis of `region`. Loops must not cross; they may touch.
pub fn medial_axis(region: &Region2) -> Result<MedialAxis, MedialError> {
    medial_axis_monitored(region, None)
}

/// As [`medial_axis`], stopping the calculation when `mon` says cancel.
pub fn medial_axis_monitored(
    region: &Region2,
    mon: Option<&dyn crate::Monitor>,
) -> Result<MedialAxis, MedialError> {
    let (lo, hi) = if region.is_empty() {
        (Point2::new(0.0, 0.0), Point2::new(0.0, 0.0))
    } else {
        region.bbox()
    };
    let scale = (hi.x() - lo.x()).max(hi.y() - lo.y()).max(1.0);
    let (tol, detail) = (TOL * scale, DETAIL * scale);
    let mid = lo + (hi - lo) * 0.5;
    let origin = Vec2::new(mid.x(), mid.y());
    let (lo, hi) = (lo + origin * -1.0, hi + origin * -1.0);
    let sites = build_sites(&region.translated(origin * -1.0), detail);
    let mut t = Tracer::new(sites, region.loops.len(), lo, hi, tol, detail);
    t.run(mon)?;
    for n in &mut t.nodes {
        n.p = n.p + origin;
    }
    Ok(MedialAxis {
        sites: t.sites,
        origin,
        nodes: t.nodes,
        edges: t.edges,
        tol,
        detail,
    })
}

fn bbox_of(s: &Seg2) -> (Point2, Point2) {
    let (x0, x1) = s.support_x();
    let (y0, y1) = s.support_y();
    (Point2::new(x0, y0), Point2::new(x1, y1))
}

fn left(v: Vec2) -> Vec2 {
    Vec2::new(-v.y(), v.x())
}

/// The segments of a loop without details smaller than `detail`: vertices
/// nearer than that to the one before are left out, and arcs that stand
/// off their chord by less than half of it become the chord. Both would
/// give sites whose bisectors cannot be computed to the tolerance of the
/// trace: the feet of a point on two very short sites are the same within
/// rounding, and the centre of a very flat arc is too far away.
///
/// With each segment comes the angle by which the boundary turns at its
/// start, the details left out there included. It tells the tip of a thin
/// spike of the region from the tip of a slit in it: without the detail at
/// the tip the sides can cross.
fn clean(l: &Loop2, detail: f64) -> Vec<(Seg2, f64)> {
    let mut out: Vec<(Seg2, f64)> = Vec::with_capacity(l.verts.len());
    // The segment before, as drawn.
    let mut before: Option<Seg2> = None;
    // Whether the last segment is too short to end at a vertex.
    let mut short = false;
    for s in l.segs() {
        let chord = s.a.distance(s.b);
        // The largest extent of an arc over a half circle is its diameter.
        let b = s.bulge.abs().max(1.0);
        let is_short = |s: &Seg2| s.a.distance(s.b) * (0.5 * (b + 1.0 / b)) <= detail;
        let s = if 0.5 * s.bulge.abs() * chord <= 0.5 * detail {
            Seg2 { bulge: 0.0, ..s }
        } else {
            s
        };
        if chord == 0.0 {
            continue;
        }
        let turn = before.map_or(0.0, |q| turn_between(&q, &s));
        before = Some(s);
        match out.last_mut() {
            Some((q, sum)) if short => {
                *q = Seg2 { a: q.a, ..s };
                *sum += turn;
                short = is_short(q);
            }
            _ => {
                short = is_short(&s);
                out.push((s, turn));
            }
        }
    }
    // A short rest goes to the segment before it.
    let mut rest = 0.0;
    if short
        && let Some((q, sum)) = out.pop()
        && let Some((p, _)) = out.last_mut()
    {
        p.b = q.b;
        rest = sum;
    }
    let first = l.segs().find(|s| s.a != s.b);
    if let (Some(q), Some(s), Some(o)) = (before, first, out.first_mut()) {
        o.1 += rest + turn_between(&q, &s);
    }
    out
}

/// The angle from the direction at the end of `a` to that at the start of
/// `b`, positive to the left.
fn turn_between(a: &Seg2, b: &Seg2) -> f64 {
    let (t_in, t_out) = (seg_tangent(a, 1.0), seg_tangent(b, 0.0));
    libm::atan2(t_in.perp_dot(t_out), t_in.dot(t_out))
}

/// Sites of every loop, in boundary order: for each segment, the reflex
/// point at its start (if any), then the segment.
fn build_sites(region: &Region2, detail: f64) -> Vec<Site> {
    let mut out: Vec<Site> = Vec::new();
    for (li, l) in region.loops.iter().enumerate() {
        let segs = clean(l, detail);
        let n = segs.len();
        if n == 0 {
            continue;
        }
        // (site index of segment i, joint kind at its start)
        let mut seg_site = Vec::with_capacity(n);
        let mut joint_site: Vec<Option<usize>> = Vec::with_capacity(n);
        let mut tangent = Vec::with_capacity(n);
        for i in 0..n {
            let prev = &segs[(i + n - 1) % n].0;
            let (s, drawn) = &segs[i];
            let t_in = seg_tangent(prev, 1.0);
            let turn = match turn_between(prev, s) {
                // Folded back: see `clean`.
                t if t > 0.75 * PI && *drawn < 0.0 => t - TAU,
                t if t < -0.75 * PI && *drawn > 0.0 => t + TAU,
                t => t,
            };
            tangent.push(turn.abs() <= TANGENT);
            if turn < -TANGENT {
                let nin = left(t_in);
                out.push(Site {
                    geom: Geom::Circle {
                        c: s.a,
                        r: 0.0,
                        start: libm::atan2(nin.y(), nin.x()),
                        sweep: turn,
                    },
                    loop_ix: li,
                    next: None,
                    prev: None,
                    corner: None,
                    start: None,
                    bbox: (s.a, s.a),
                });
                joint_site.push(Some(out.len() - 1));
            } else {
                joint_site.push(None);
            }
            let geom = match s.arc() {
                None => {
                    let d = s.b - s.a;
                    let len = d.length();
                    Geom::Line {
                        a: s.a,
                        t: d * (1.0 / len),
                        len,
                    }
                }
                Some(g) => Geom::Circle {
                    c: g.centre,
                    r: g.radius,
                    start: g.start,
                    sweep: g.sweep,
                },
            };
            out.push(Site {
                geom,
                loop_ix: li,
                next: None,
                prev: None,
                corner: None,
                start: None,
                bbox: bbox_of(s),
            });
            seg_site.push(out.len() - 1);
        }
        for i in 0..n {
            let a = seg_site[(i + n - 1) % n];
            let b = seg_site[i];
            if let Some(p) = joint_site[i] {
                out[a].next = Some(p);
                out[p].prev = Some(a);
                out[p].next = Some(b);
                out[b].prev = Some(p);
            } else if tangent[i] {
                out[a].next = Some(b);
                out[b].prev = Some(a);
            } else {
                out[a].corner = Some(b);
                out[b].start = Some(a);
            }
        }
    }
    out
}

/// A uniform grid of site bounding boxes.
#[derive(Debug)]
struct Grid {
    lo: Point2,
    cell: f64,
    nx: usize,
    ny: usize,
    cells: Vec<Vec<usize>>,
}

impl Grid {
    fn new(boxes: impl ExactSizeIterator<Item = (Point2, Point2)>, lo: Point2, hi: Point2) -> Grid {
        let n = boxes.len().max(1);
        let k = ((n as f64).sqrt().ceil() as usize).clamp(1, 256);
        let span = (hi.x() - lo.x()).max(hi.y() - lo.y()).max(1e-9);
        let cell = span / k as f64 * (1.0 + 1e-9);
        let mut g = Grid {
            lo,
            cell,
            nx: k,
            ny: k,
            cells: vec![Vec::new(); k * k],
        };
        for (i, b) in boxes.enumerate() {
            let (x0, y0, x1, y1) = g.range(b.0, b.1);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    g.cells[y * g.nx + x].push(i);
                }
            }
        }
        g
    }

    fn range(&self, a: Point2, b: Point2) -> (usize, usize, usize, usize) {
        let ix = |v: f64, o: f64, n: usize| -> usize {
            let f = ((v - o) / self.cell).floor();
            if f < 0.0 { 0 } else { (f as usize).min(n - 1) }
        };
        (
            ix(a.x(), self.lo.x(), self.nx),
            ix(a.y(), self.lo.y(), self.ny),
            ix(b.x(), self.lo.x(), self.nx),
            ix(b.y(), self.lo.y(), self.ny),
        )
    }

    /// Sites whose boxes may meet the box `a`–`b`, sorted.
    fn query(&self, a: Point2, b: Point2, stamp: &mut [u32], epoch: u32) -> Vec<usize> {
        let (x0, y0, x1, y1) = self.range(a, b);
        let mut out = Vec::new();
        for y in y0..=y1 {
            for x in x0..=x1 {
                for &i in &self.cells[y * self.nx + x] {
                    if stamp[i] != epoch {
                        stamp[i] = epoch;
                        out.push(i);
                    }
                }
            }
        }
        out.sort_unstable();
        out
    }
}

/// An angular gap between consecutive feet at a node: an outgoing edge.
#[derive(Debug, Clone, Copy)]
struct Gap {
    right: usize,
    left: usize,
    ur: f64,
    ul: f64,
    /// Start angle and width of the gap, counter-clockwise.
    a0: f64,
    width: f64,
    done: bool,
}

#[derive(Debug, Clone, Copy)]
enum Event {
    ExitR,
    /// A point where L ends or a third site (given) comes as near.
    At(Point2, f64, Option<usize>),
    Node(usize),
}

struct Tracer {
    sites: Vec<Site>,
    loops: usize,
    grid: Grid,
    stamp: Vec<u32>,
    epoch: u32,
    /// Third sites already tried on the current trace: `tried[i] ==
    /// traces`.
    tried: Vec<usize>,
    traces: usize,
    tol: f64,
    /// Branches that add less than this to the shape are left out.
    detail: f64,
    nodes: Vec<Node>,
    gaps: Vec<Vec<Gap>>,
    edges: Vec<Edge>,
    queue: VecDeque<(usize, usize)>,
    at: BTreeMap<(i64, i64), Vec<usize>>,
    /// Nodes that touch each site.
    touching: Vec<Vec<usize>>,
    /// Nodes in the middle of an edge (seeds): node and its two sites.
    seeds: Vec<(usize, usize, usize)>,
    lo: Point2,
    hi: Point2,
}

impl Tracer {
    fn new(
        sites: Vec<Site>,
        loops: usize,
        lo: Point2,
        hi: Point2,
        tol: f64,
        detail: f64,
    ) -> Tracer {
        let grid = Grid::new(sites.iter().map(|s| s.bbox), lo, hi);
        let n = sites.len();
        Tracer {
            sites,
            loops,
            grid,
            stamp: vec![0; n],
            epoch: 0,
            tried: vec![0; n],
            traces: 0,
            tol,
            detail,
            nodes: Vec::new(),
            gaps: Vec::new(),
            edges: Vec::new(),
            queue: VecDeque::new(),
            at: BTreeMap::new(),
            touching: vec![Vec::new(); n],
            seeds: Vec::new(),
            lo,
            hi,
        }
    }

    fn query(&mut self, a: Point2, b: Point2) -> Vec<usize> {
        self.epoch = self.epoch.wrapping_add(1);
        if self.epoch == 0 {
            self.stamp.iter_mut().for_each(|s| *s = 0);
            self.epoch = 1;
        }
        self.grid.query(a, b, &mut self.stamp, self.epoch)
    }

    fn run(&mut self, mon: Option<&dyn crate::Monitor>) -> Result<(), MedialError> {
        let limit = 64 * self.sites.len() + 1024;
        let mut steps = 0usize;
        let mut covered = vec![false; self.loops];
        while let Some(li) = (0..self.loops).find(|&li| {
            !covered[li]
                && self
                    .sites
                    .iter()
                    .any(|s| s.loop_ix == li && s.geom.len() > 0.0)
        }) {
            // Not from a joint: where the boundary hardly turns there, the
            // sites beside it are as near as the joint over some length,
            // and no branch goes out from it.
            let mut from: Vec<usize> = (0..self.sites.len())
                .filter(|&i| self.sites[i].loop_ix == li && !is_point(&self.sites[i].geom))
                .collect();
            from.sort_by(|&i, &j| {
                arc_len(&self.sites[j].geom)
                    .total_cmp(&arc_len(&self.sites[i].geom))
                    .then(i.cmp(&j))
            });
            // Beside the centre of a round end or corner the directions of
            // the branches are uncertain: start elsewhere if possible.
            let mut found = None;
            for s in from.into_iter().take(8) {
                for f in [0.5, 0.3, 0.7, 0.1, 0.9, 0.4, 0.6] {
                    let at = self.seed(s, f);
                    if at.is_some_and(|(p, _)| !self.beside_centre(p)) {
                        found = at;
                        break;
                    }
                    found = found.or(at);
                }
                if found.is_some_and(|(p, _)| !self.beside_centre(p)) {
                    break;
                }
            }
            match found {
                None => covered[li] = true,
                Some((p, rho)) => {
                    self.check_place(p, rho)?;
                    let v = match self.lookup(p) {
                        Some(v) => v,
                        None => self.make_node(p, rho),
                    };
                    let n = &self.nodes[v];
                    if self.gaps[v].len() == 2 && n.sites.len() == 2 {
                        self.seeds.push((v, n.sites[0], n.sites[1]));
                    }
                    for k in 0..self.gaps[v].len() {
                        if !self.gaps[v][k].done {
                            self.queue.push_back((v, k));
                        }
                    }
                    while let Some((v, k)) = self.queue.pop_front() {
                        steps += 1;
                        if steps.is_multiple_of(16) {
                            crate::monitor::check(mon);
                        }
                        if steps > limit {
                            return Err(MedialError::Runaway);
                        }
                        self.trace(v, k)?;
                    }
                    for n in self.nodes.iter().filter(|n| n.radius > self.tol) {
                        for &s in &n.sites {
                            covered[self.sites[s].loop_ix] = true;
                        }
                    }
                    for e in &self.edges {
                        covered[self.sites[e.left].loop_ix] = true;
                        covered[self.sites[e.right].loop_ix] = true;
                    }
                    covered[li] = true;
                }
            }
        }
        Ok(())
    }

    /// The largest empty disc touching site `s` at the fraction `frac` of
    /// its length: a point of the axis. `None` when the disc found is not
    /// empty (the foot is where loops touch).
    fn seed(&self, s: usize, frac: f64) -> Option<(Point2, f64)> {
        let g = self.sites[s].geom;
        let u = frac * g.len();
        let tol = self.tol;
        let mut best = match g {
            Geom::Circle { r, .. } if g.is_concave() => r,
            _ => f64::INFINITY,
        };
        for (i, o) in self.sites.iter().enumerate() {
            if i == s {
                continue;
            }
            if let Some((p, rho)) = g.bisector_at(&o.geom, u, tol)
                && rho > tol
                && rho < best
                && o.geom
                    .cone_dist(p, tol)
                    .is_some_and(|d| (d - rho).abs() <= tol)
            {
                best = rho;
            }
        }
        if !best.is_finite() || best <= tol {
            return None;
        }
        let p = g.foot(u) + g.normal(u) * best;
        let clear = self
            .sites
            .iter()
            .filter_map(|o| o.geom.cone_dist(p, tol))
            .fold(f64::INFINITY, f64::min);
        ((clear - best).abs() <= tol).then_some((p, best))
    }

    /// Whether `p` is very near the centre of a concave arc.
    fn beside_centre(&self, p: Point2) -> bool {
        self.sites.iter().any(|s| {
            matches!(s.geom, Geom::Circle { c, r, .. }
                if s.geom.is_concave() && p.distance(c) < 1e-3 * r)
        })
    }

    /// An error if no disc of the region can have its centre at `p`: all of
    /// them are in the box of the region.
    fn check_place(&self, p: Point2, rho: f64) -> Result<(), MedialError> {
        let (lo, hi) = (self.lo, self.hi);
        let over = 0.1 * (hi.x() - lo.x()).max(hi.y() - lo.y());
        let within = |v: f64, lo: f64, hi: f64| v >= lo - over && v <= hi + over;
        if rho.is_finite() && within(p.x(), lo.x(), hi.x()) && within(p.y(), lo.y(), hi.y()) {
            Ok(())
        } else {
            Err(MedialError::Outside)
        }
    }

    fn key(&self, p: Point2) -> (i64, i64) {
        let cell = 4.0 * self.tol;
        ((p.x() / cell).floor() as i64, (p.y() / cell).floor() as i64)
    }

    /// An existing node within the merge distance of `p`.
    fn lookup(&self, p: Point2) -> Option<usize> {
        let (kx, ky) = self.key(p);
        let mut best: Option<(f64, usize)> = None;
        for dy in -1..=1 {
            for dx in -1..=1 {
                if let Some(v) = self.at.get(&(kx + dx, ky + dy)) {
                    for &i in v {
                        let d = self.nodes[i].p.distance(p);
                        if d <= 4.0 * self.tol && best.is_none_or(|b| d < b.0) {
                            best = Some((d, i));
                        }
                    }
                }
            }
        }
        best.map(|b| b.1)
    }

    /// A new node at `p`: its clearance, touching sites and gaps.
    fn make_node(&mut self, p: Point2, rho_hint: f64) -> usize {
        let tol = self.tol;
        let reach = rho_hint.max(0.0) + 4.0 * tol;
        let near = self.query(
            Point2::new(p.x() - reach, p.y() - reach),
            Point2::new(p.x() + reach, p.y() + reach),
        );
        let ds: Vec<(usize, f64)> = near
            .iter()
            .filter_map(|&i| self.sites[i].geom.cone_dist(p, tol).map(|d| (i, d)))
            .collect();
        let rho = ds
            .iter()
            .map(|d| d.1)
            .fold(f64::INFINITY, f64::min)
            .max(0.0);
        let rho = if rho.is_finite() { rho } else { rho_hint };
        // The point can be past a site by a few rounding errors. The sites
        // it was found for touch it all the same.
        let past = rho_hint - rho;
        let reach = if past > 0.0 && past <= 8.0 * tol {
            past + tol
        } else {
            tol
        };
        let touching: Vec<usize> = ds
            .iter()
            .filter(|d| (d.1 - rho).abs() <= reach)
            .map(|d| d.0)
            .collect();
        let id = self.nodes.len();
        let mut gaps = Vec::new();
        if rho > tol {
            // (start angle, end angle, site, u at start, u at end)
            let mut feet: Vec<(f64, f64, usize, f64, f64)> = touching
                .iter()
                .map(|&i| {
                    let g = self.sites[i].geom;
                    match g {
                        Geom::Circle {
                            c, start, sweep, ..
                        } if g.is_concave() && p.distance(c) <= tol => {
                            let a = start.rem_euclid(TAU);
                            (a, a + sweep, i, 0.0, g.len())
                        }
                        _ => {
                            let u = g.param(p).clamp(0.0, g.len());
                            let f = g.foot(u);
                            let a = libm::atan2(f.y() - p.y(), f.x() - p.x()).rem_euclid(TAU);
                            (a, a, i, u, u)
                        }
                    }
                })
                .collect();
            feet.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
            // Gaps of the union of the foot intervals, going round twice
            // so that an interval across angle 0 covers the feet it holds.
            let m = feet.len();
            if m > 0 {
                let (mut end, mut right, mut ur) = (feet[0].1, feet[0].2, feet[0].4);
                for k in 1..2 * m {
                    let f = feet[k % m];
                    let off = if k >= m { TAU } else { 0.0 };
                    let (a0, a1) = (f.0 + off, f.1 + off);
                    let width = a0 - end;
                    // One arc about the node can be on both sides of the gap,
                    // when the feet beside its ends fall within it by
                    // rounding.
                    let ends = f.2 != right || m == 1 || f.1 > f.0;
                    if k >= m
                        && width * rho > 4.0 * tol
                        && ends
                        && !self.negligible(p, rho, (right, ur), (f.2, f.3))
                        && !(width < 1e-3 && self.negligible(p, rho, (f.2, f.3), (right, ur)))
                    {
                        gaps.push(Gap {
                            right,
                            left: f.2,
                            ur,
                            ul: f.3,
                            a0: end.rem_euclid(TAU),
                            width,
                            done: false,
                        });
                    }
                    if a1 >= end {
                        (end, right, ur) = (a1, f.2, f.4);
                    }
                }
            }
        }
        let mut sorted = touching;
        sorted.sort_unstable();
        self.nodes.push(Node {
            p,
            radius: rho,
            sites: sorted,
        });
        self.gaps.push(gaps);
        if rho > tol {
            let k = self.key(p);
            self.at.entry(k).or_default().push(id);
            for &s in &self.nodes[id].sites {
                self.touching[s].push(id);
            }
        }
        id
    }

    /// Whether the boundary from the foot `a` (site and parameter) forward
    /// to the foot `b` stays within `detail` of the disc about `p` that
    /// touches both. A branch between these feet would add nothing to the
    /// shape. At corners that hardly turn and near the centres of arcs it
    /// could not be traced either: at a corner that turns by θ, a rounding
    /// error ε moves the points of the branch by about ε / θ².
    fn negligible(&self, p: Point2, rho: f64, a: (usize, f64), b: (usize, f64)) -> bool {
        let limit = rho + self.detail;
        let (mut i, mut u) = a;
        for _ in 0..64 {
            let s = &self.sites[i];
            if i == b.0 && b.1 >= u {
                return s.geom.farthest(p, u, b.1) <= limit;
            }
            if s.geom.farthest(p, u, s.geom.len()) > limit {
                return false;
            }
            match s.next.or(s.corner) {
                Some(n) => (i, u) = (n, 0.0),
                None => return false,
            }
        }
        false
    }

    /// Whether `a` and `b` follow each other smoothly.
    fn linked(&self, a: usize, b: usize) -> bool {
        self.sites[a].next == Some(b) || self.sites[a].prev == Some(b)
    }

    /// Points nearer than this to a node of clearance `rho` are the node:
    /// where the boundary is taken as tangent, the ends of the bisectors on
    /// both sides of the joint are this far apart.
    fn near(&self, rho: f64) -> f64 {
        4.0 * self.tol + 2.0 * site::ASIDE * rho
    }

    /// The centre of a concave arc next to one of the sites `from`, if it is
    /// near `p` and as far from those sites as from its arc.
    fn centre_near(&self, p: Point2, rho: f64, from: [Option<usize>; 3]) -> Option<(Point2, f64)> {
        let tol = self.tol;
        let centre = |i: usize| match self.sites[i].geom {
            Geom::Circle { c, r, .. }
                if self.sites[i].geom.is_concave()
                    && c.distance(p) <= self.near(rho)
                    && from.iter().flatten().all(|&j| {
                        let d = self.sites[j].geom.cone_dist(c, tol);
                        d.is_some_and(|d| (d - r).abs() <= tol)
                    }) =>
            {
                Some((c, r))
            }
            _ => None,
        };
        from.into_iter().flatten().find_map(|i| {
            let s = &self.sites[i];
            [
                Some(i),
                s.next,
                s.next.and_then(|j| self.sites[j].next),
                s.prev,
                s.prev.and_then(|j| self.sites[j].prev),
            ]
            .into_iter()
            .flatten()
            .find_map(centre)
        })
    }

    /// The open gap of node `w` that an edge with `l` on its left and `r`
    /// on its right arrives through: seen from `w` the sides are swapped.
    /// At a joint both sites have the same foot, so either may be named.
    fn gap_of(&self, w: usize, l: usize, r: usize) -> Option<usize> {
        self.exact_gap(w, l, r).or_else(|| self.loose_gap(w, l, r))
    }

    fn exact_gap(&self, w: usize, l: usize, r: usize) -> Option<usize> {
        self.gaps[w]
            .iter()
            .position(|g| !g.done && g.right == l && g.left == r)
    }

    fn loose_gap(&self, w: usize, l: usize, r: usize) -> Option<usize> {
        self.gaps[w]
            .iter()
            .position(|g| !g.done && self.same_foot(w, g.right, l) && self.same_foot(w, g.left, r))
    }

    /// Whether `a` and `b` are the same site or have the same foot at a
    /// joint, seen from node `w`.
    fn same_foot(&self, w: usize, a: usize, b: usize) -> bool {
        // The feet may differ by as much as two points of one vertex (see
        // `known`).
        let (p, rho) = (self.nodes[w].p, self.nodes[w].radius);
        let touches = |i: usize| {
            let d = self.sites[i].geom.cone_dist(p, self.spread(rho));
            d.is_some_and(|d| (d - rho).abs() <= 4.0 * self.tol)
        };
        // Around a joint point both its neighbours can be named.
        let beside = || {
            let s = &self.sites[a];
            [s.next, s.prev]
                .into_iter()
                .flatten()
                .any(|j| j == b || is_point(&self.sites[j].geom) && self.linked(j, b))
        };
        a == b || beside() && touches(a) && touches(b)
    }

    /// The two gaps of node `w` that stand for the one an edge from node
    /// `v` between `l` and `r` came through, when a third site that touched
    /// `v` is still within the tolerance at `w`. It lies behind.
    fn split_gap(&self, w: usize, v: usize, l: usize, r: usize) -> Option<(usize, usize)> {
        let (n, m) = (&self.nodes[w], &self.nodes[v]);
        if n.p.distance(m.p) > self.spread(n.radius) {
            return None;
        }
        let gaps = &self.gaps[w];
        let first = gaps.iter().position(|g| {
            !g.done && self.same_foot(w, g.right, l) && m.sites.binary_search(&g.left).is_ok()
        })?;
        let second = gaps
            .iter()
            .position(|g| !g.done && g.right == gaps[first].left && self.same_foot(w, g.left, r))?;
        Some((first, second))
    }

    /// Marks the gap of node `w` that the edge between `l` and `r` arriving
    /// node `v` arrived through; `back` is a point on that edge.
    fn arrive(&mut self, w: usize, back: Point2, (v, l, r): (usize, usize, usize)) {
        if let Some(k) = self.exact_gap(w, l, r) {
            self.gaps[w][k].done = true;
            return;
        }
        let p = self.nodes[w].p;
        // No gap was made there if its branch would add nothing. Another
        // gap must not be closed in its place: that would lose a branch.
        let foot = |i: usize| {
            let g = &self.sites[i].geom;
            (i, g.param(p).clamp(0.0, g.len()))
        };
        if self.negligible(p, self.nodes[w].radius, foot(l), foot(r)) {
            return;
        }
        if let Some(k) = self.loose_gap(w, l, r) {
            self.gaps[w][k].done = true;
            return;
        }
        if let Some((i, j)) = self.split_gap(w, v, l, r) {
            self.gaps[w][i].done = true;
            self.gaps[w][j].done = true;
            return;
        }
        let a = libm::atan2(back.y() - p.y(), back.x() - p.x()).rem_euclid(TAU);
        let gaps = &mut self.gaps[w];
        let mut best: Option<(f64, usize)> = None;
        for (k, g) in gaps.iter().enumerate() {
            if g.done {
                continue;
            }
            let rel = (a - g.a0).rem_euclid(TAU);
            // Angular distance outside the gap (0 inside).
            let off = if rel <= g.width {
                0.0
            } else {
                (rel - g.width).min(TAU - rel)
            };
            if best.is_none_or(|b| off < b.0) {
                best = Some((off, k));
            }
        }
        if let Some((off, k)) = best
            && off < 0.1
        {
            gaps[k].done = true;
        }
    }

    /// How far apart two points found for one vertex of clearance `rho` can
    /// be: where feet are close together, the distances to four sites agree
    /// within the tolerance over this length.
    fn spread(&self, rho: f64) -> f64 {
        4.0 * (self.tol * rho).sqrt()
    }

    /// The node where the edge between `l` and `r` meets site `c`, when
    /// another edge found it already: edges from different sides can stop
    /// at different points of the same vertex (see `spread`).
    fn known(&self, p: Point2, rho: f64, l: usize, r: usize, c: usize) -> Option<usize> {
        let tol = self.tol;
        let reach = self.spread(rho);
        let mut best: Option<(f64, usize)> = None;
        for &w in &self.touching[c] {
            let n = &self.nodes[w];
            let d = n.p.distance(p);
            if d > reach || best.is_some_and(|b| b.0 <= d) || self.gap_of(w, l, r).is_none() {
                continue;
            }
            let near = [0.25, 0.5, 0.75].iter().all(|&f| {
                let q = p + (n.p - p) * f;
                let ds = [l, r, c].map(|i| self.sites[i].geom.cone_dist(q, reach));
                let (lo, hi) = ds.iter().fold((f64::INFINITY, 0.0f64), |(a, b), d| {
                    let d = d.unwrap_or(f64::INFINITY);
                    (a.min(d), b.max(d))
                });
                hi - lo <= 4.0 * tol
            });
            if near {
                best = Some((d, w));
            }
        }
        best.map(|b| b.1)
    }

    /// The node at the end of an edge between `l` and `r` that left node
    /// `v`: where it meets the third site `c`, if any.
    fn find_or_make(
        &mut self,
        p: Point2,
        rho: f64,
        back: Point2,
        (v, l, r): (usize, usize, usize),
        c: Option<usize>,
    ) -> usize {
        // Leaves are never shared: loops may touch at a corner.
        if rho > self.tol {
            let known = c.and_then(|c| self.known(p, rho, l, r, c));
            let near = self.nodes[v].p.distance(p) <= self.near(rho);
            // A node without one of the sites is another vertex close by.
            let whole = |w: usize| {
                [Some(l), Some(r), c].into_iter().flatten().all(|i| {
                    let sites = &self.nodes[w].sites;
                    sites.iter().any(|&j| self.same_foot(w, j, i))
                })
            };
            let found = known.or_else(|| self.lookup(p).filter(|&w| !(near && w == v) && whole(w)));
            if let Some(w) = found {
                self.arrive(w, back, (v, l, r));
                return w;
            }
        }
        let w = self.make_node(p, rho);
        self.arrive(w, back, (v, l, r));
        for k in 0..self.gaps[w].len() {
            if !self.gaps[w][k].done {
                self.queue.push_back((w, k));
            }
        }
        w
    }

    /// Traces the edge leaving node `v` through gap `k`.
    fn trace(&mut self, v: usize, k: usize) -> Result<(), MedialError> {
        if self.gaps[v][k].done {
            return Ok(());
        }
        self.gaps[v][k].done = true;
        let tol = self.tol;
        let g = self.gaps[v][k];
        let (mut l, mut r, mut ul, mut ur) = (g.left, g.right, g.ul, g.ur);
        let p0 = self.nodes[v].p;
        // Points nearer than this to p0 are taken as p0.
        let near = self.near(self.nodes[v].radius);
        let near0 = near;
        // A foot already at the end of its site goes on to the next site.
        for _ in 0..8 {
            let rg = self.sites[r].geom;
            let lg = self.sites[l].geom;
            // The foot leaves its site at p0, or so near it that the point
            // where it does is the same node. At a convex corner that is
            // the end of the edge if the other foot arrives there too.
            let same = |q: Option<(Point2, f64)>| q.is_some_and(|q| q.0.distance(p0) <= near);
            let (after, before) = (&self.sites[r], &self.sites[l]);
            if ur >= rg.len() - rg.slack(p0, tol) || same(rg.bisector_at(&lg, rg.len(), tol)) {
                match after.next.or(after.corner.filter(|&n| n != l)) {
                    Some(n) => (r, ur) = (n, 0.0),
                    None => return Ok(()),
                }
                continue;
            }
            if ul <= lg.slack(p0, tol) || same(lg.bisector_at(&rg, 0.0, tol)) {
                match before.prev.or(before.start.filter(|&n| n != r)) {
                    Some(n) => (l, ul) = (n, self.sites[n].geom.len()),
                    None => return Ok(()),
                }
                continue;
            }
            break;
        }
        // Between neighbours there is nothing: all points as near to both
        // have their feet at the joint.
        if l == r || self.sites[r].next == Some(l) {
            return Ok(());
        }
        let rg = self.sites[r].geom;
        let lg = self.sites[l].geom;
        let len_r = rg.len();
        let mut ev_u = len_r;
        let mut ev = Event::ExitR;
        let ahead = |u: f64, q: Point2| u > ur && q.distance(p0) > near;
        // R and L meet in a convex corner: the edge ends there, unless a
        // third site cuts it off.
        let corner = self.sites[r].corner.filter(|&c| c == l);
        // The foot on L reaches the start of L.
        let before = self.sites[l].prev.or(self.sites[l].start);
        if corner.is_none()
            && let Some((q, rho)) = lg.bisector_at(&rg, 0.0, tol)
        {
            let u = rg.param(q);
            if ahead(u, q) && u < ev_u {
                ev_u = u;
                ev = Event::At(q, rho.max(0.0), before);
            }
        }
        // The edge passes through the centre of a concave L.
        if let Geom::Circle { c, r: rad, .. } = lg
            && lg.is_concave()
            && rg.cone_dist(c, tol).is_some_and(|d| (d - rad).abs() <= tol)
        {
            let u = rg.param(c);
            if ahead(u, c) && u < ev_u {
                ev_u = u;
                ev = Event::At(c, rad, None);
            }
        }
        // A seed in the middle of this edge.
        for &(sv, sa, sb) in &self.seeds {
            if sv != v && ((sa == l && sb == r) || (sa == r && sb == l)) {
                let q = self.nodes[sv].p;
                let u = rg.param(q);
                if ahead(u, q) && u <= ev_u {
                    ev_u = u;
                    ev = Event::Node(sv);
                }
            }
        }
        // Third sites, searched interval by interval along the edge so
        // that the boxes stay small; the search stops at the first
        // interval that holds an event.
        // The sites linked to L and R meet them where a foot leaves its
        // site: those are the exit events above, not branch vertices.
        let linked = [
            self.sites[l].prev,
            self.sites[l].next,
            self.sites[r].prev,
            self.sites[r].next,
        ];
        let us: Vec<f64> = (0..=SPANS)
            .map(|i| ur + (ev_u - ur) * (i as f64 / SPANS as f64))
            .collect();
        let discs: Vec<Option<(Point2, f64)>> =
            us.iter().map(|&u| rg.bisector_at(&lg, u, tol)).collect();
        self.traces += 1;
        let mark = self.traces;
        for i in 0..SPANS {
            if ev_u <= us[i] {
                break;
            }
            // Sites that may come as near within this interval.
            let (blo, bhi, near): (Point2, Point2, Vec<(Point2, f64)>) =
                match (discs[i], discs[i + 1]) {
                    (Some(a), Some(b)) => {
                        let grow = 2.0 * (a.0.distance(b.0) + (a.1 - b.1).abs()) + 8.0 * tol;
                        let (ra, rb) = (a.1.max(0.0) + grow, b.1.max(0.0) + grow);
                        (
                            Point2::new(
                                (a.0.x() - ra).min(b.0.x() - rb),
                                (a.0.y() - ra).min(b.0.y() - rb),
                            ),
                            Point2::new(
                                (a.0.x() + ra).max(b.0.x() + rb),
                                (a.0.y() + ra).max(b.0.y() + rb),
                            ),
                            vec![(a.0, ra), (b.0, rb)],
                        )
                    }
                    _ => (self.lo, self.hi, Vec::new()),
                };
            let cands = self.query(blo, bhi);
            for c in cands {
                if c == l || c == r || linked.contains(&Some(c)) || self.tried[c] == mark {
                    continue;
                }
                let cg = self.sites[c].geom;
                // A site that does not touch p0 can come as near at any
                // distance from it; one that does is met there already.
                let met = self.nodes[v].sites.binary_search(&c).is_ok();
                // The bisector can start beside p0 by a rounding error, and
                // so beyond the point where this site comes as near.
                let passed = !met
                    && discs[0]
                        .is_some_and(|(q, rho)| cg.cone_dist(q, tol).is_some_and(|d| d < rho));
                // A site clear of both discs (grown to cover the discs
                // between them) cannot become as near here.
                if !near.is_empty() && !near.iter().any(|&(q, reach)| cg.distance_lb(q) <= reach) {
                    continue;
                }
                self.tried[c] = mark;
                // Raw solutions behind the start or past the current
                // end are not worth polishing.
                let slack = 1e-6 * (1.0 + len_r);
                let (lo_u, hi_u) = (ur - slack, ev_u + slack);
                let mut pts = equidistant_where([&lg, &rg, &cg], p0, tol, |q, rho| {
                    let u = rg.param(q);
                    rho > -1e-6 * (1.0 + rho.abs()) - tol && u > lo_u && u < hi_u
                });
                if let Geom::Circle { c: cc, r: rad, .. } = cg
                    && cg.is_concave()
                {
                    pts.push((cc, rad));
                    // Close beside the centre the distance to the arc
                    // hardly changes along the edge, and the solution above
                    // can miss the cone. The edge meets the arc no later
                    // than where its foot comes onto the arc.
                    for end in [0.0, cg.len()] {
                        pts.extend(cg.bisector_at(&lg, end, tol));
                        pts.extend(cg.bisector_at(&rg, end, tol));
                    }
                }
                for (q, rho) in pts {
                    if rho < -tol {
                        continue;
                    }
                    let ok = |g: &Geom, slack: f64| {
                        g.cone_dist(q, slack)
                            .is_some_and(|d| (d - rho).abs() <= tol)
                    };
                    // The feet on L and R can start as far as this outside
                    // their sites.
                    if !(ok(&lg, near0) && ok(&rg, near0) && ok(&cg, tol)) {
                        continue;
                    }
                    // A site that is as near a little after p0, but from
                    // then on farther away than L and R, was met at p0: that
                    // is still the vertex there.
                    let centre = matches!(cg, Geom::Circle { c, .. } if q.distance(c) <= near0);
                    let leaves = !centre
                        && q.distance(p0) <= self.spread(rho)
                        && site::moves_away(&lg, &rg, &cg, q);
                    if leaves {
                        continue;
                    }
                    let u = rg.param(q);
                    let behind = passed
                        && discs[0].is_some_and(|(s, rho)| q.distance(s) <= self.spread(rho));
                    if (ahead(u, q) || !met && u > ur || behind) && u < ev_u {
                        ev_u = u.max(ur);
                        ev = Event::At(q, rho.max(0.0), Some(c));
                    }
                }
            }
        }
        // The third site at the end of the edge, and whether it does not
        // touch p0.
        let mut third = None;
        let (pe, rhoe, node) = match ev {
            Event::Node(n) => (self.nodes[n].p, self.nodes[n].radius, Some(n)),
            Event::At(q, rho, c) => {
                third = c;
                (q, rho, None)
            }
            Event::ExitR if corner.is_some() => (rg.foot(len_r), 0.0, None),
            Event::ExitR => match rg.bisector_at(&lg, len_r, tol) {
                Some((q, rho)) => (q, rho.max(0.0), None),
                None => {
                    // The bisector ends before R does; take its last
                    // valid point.
                    let (mut a, mut b) = (ur, len_r);
                    for _ in 0..60 {
                        let m = 0.5 * (a + b);
                        if rg.bisector_at(&lg, m, tol).is_some() {
                            a = m;
                        } else {
                            b = m;
                        }
                    }
                    ev_u = a;
                    match rg.bisector_at(&lg, a, tol) {
                        Some((q, rho)) => (q, rho.max(0.0), None),
                        None => return Ok(()),
                    }
                }
            },
        };
        if let Event::ExitR = ev {
            third = self.sites[r].next.or(self.sites[r].corner);
        }
        let new_site = third.is_some_and(|c| {
            !linked.contains(&Some(c)) && self.nodes[v].sites.binary_search(&c).is_err()
        });
        // At a rounded corner or end the edge stops at the centre of the
        // arc, which the exits next to it only approach.
        let (pe, rhoe) = match self.centre_near(pe, rhoe, [Some(l), Some(r), third]) {
            Some(q) if node.is_none() && q.0.distance(p0) > near => q,
            _ => (pe, rhoe),
        };
        // A leaf is a corner of the boundary: take it exactly.
        let (pe, rhoe) = if rhoe <= tol && node.is_none() {
            (rg.foot(ev_u.clamp(0.0, len_r)), 0.0)
        } else {
            (pe, rhoe)
        };
        if pe.distance(p0) <= near && !new_site {
            return Ok(());
        }
        let back = rg
            .bisector_at(&lg, 0.5 * (ur + ev_u), tol)
            .map_or(p0, |b| b.0);
        let w = match node {
            Some(n) => {
                self.arrive(n, back, (v, l, r));
                n
            }
            None => {
                self.check_place(pe, rhoe)?;
                self.find_or_make(pe, rhoe, back, (v, l, r), third)
            }
        };
        let steep = steep(&lg, &rg, ev_u - ur, p0, self.nodes[w].p);
        self.edges.push(Edge {
            steep,
            left: l,
            right: r,
            u0: ur,
            u1: ev_u,
            a: v,
            b: w,
        });
        Ok(())
    }
}

/// Whether the edge from `p0` to `p1`, along which the parameter on `r`
/// grows by `du`, runs almost straight away from its feet. The foot on `r`
/// then tells badly where on the edge a point is: at a corner that turns by
/// θ, an error ε of the foot moves the point by about ε / θ².
fn steep(l: &Geom, r: &Geom, du: f64, p0: Point2, p1: Point2) -> bool {
    let turn = |g: &Geom, du: f64| match g {
        Geom::Line { .. } => 0.0,
        Geom::Circle { .. } => du.abs(),
    };
    let across = match *r {
        Geom::Line { .. } => du,
        Geom::Circle { c, .. } => du * p0.distance(c).max(p1.distance(c)),
    };
    p0.distance(p1) > 30.0 * across && turn(r, du) < 0.1 && turn(l, l.param(p1) - l.param(p0)) < 0.1
}

/// Whether the site is a joint of the boundary.
fn is_point(g: &Geom) -> bool {
    matches!(*g, Geom::Circle { r: 0.0, .. })
}

/// Length of a site along the boundary (0 for points).
fn arc_len(g: &Geom) -> f64 {
    match *g {
        Geom::Line { len, .. } => len,
        Geom::Circle { r, sweep, .. } => r * sweep.abs(),
    }
}

#[cfg(test)]
mod brute_tests;
#[cfg(test)]
mod tests;
