// SPDX-License-Identifier: MIT OR Apache-2.0

//! Booleans on multi-loop regions.
//!
//! `cavalier_contours` combines two single loops only, so regions with
//! several outer loops and holes are combined here by split and classify:
//! every segment of each region is split where it meets the other region,
//! each piece is kept or dropped by where its midpoint lies, and the kept
//! pieces are stitched into loops. A piece that matches a piece of the
//! other region end to end lies on both boundaries; it is classified by
//! whether the two run the same way or opposite ways, not by where its
//! midpoint lies. Orientation carries through: pieces keep their direction
//! (or are reversed for the subtracted region), so outer loops stay
//! counter-clockwise and holes clockwise.
//!
//! Segment pairs and point queries go through a bounding-box index of each
//! region, so the work grows as (n + m) log(n + m) plus the number of pairs
//! that actually meet. Where several kept pieces start at one point (regions
//! that touch there), stitching takes the sharpest left turn, and loops that
//! still pass a point twice are split there, so every loop is simple.

use super::{Inside, Loop2, Region2, Seg2, Vertex, contains_in, seg_distance};
use cavalier_contours::polyline::{PlineSegIntr, PlineVertex, pline_seg_intr};
use cavalier_contours::static_aabb2d_index::{StaticAABB2DIndex, StaticAABB2DIndexBuilder};
use fluut_geom::{Point2, Vec2};
use std::f64::consts::TAU;

/// Points closer than this are the same point when splitting and stitching,
/// and a loop of the result with an area this small (mm²) is left out.
pub(super) const JOIN: f64 = 1e-7;
/// How far apart a piece's end and the next piece's start may lie when
/// stitching finds no start within [`JOIN`], in [`Mode::Plain`]. In
/// [`Mode::Snapped`] it is [`SNAP`]: a vertex within `SNAP` of the other
/// region's segment cuts it at its foot, up to `SNAP` away.
const LOOSE: f64 = 1e-6;
/// Vertices and crossings closer than this are snapped together before
/// splitting, so that touching and nearly coincident boundaries are cut at
/// the same points. Below the clean-up tolerance of offsets
/// ([`super::TIDY`]), far above rounding.
const SNAP: f64 = 5e-6;
/// Distance of the side probes used to classify pieces near the other
/// boundary that have no matching piece there. Larger than [`SNAP`], so
/// that two boundaries that run together within it are coincident seen from
/// either side.
const PROBE: f64 = 1e-5;
/// Directions closer than this (radians) are the same when stitching.
const ANGLE: f64 = 1e-9;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Op {
    Union,
    Intersect,
    Subtract,
}

/// How a boolean treats touching and nearly coincident boundaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    /// Points within [`JOIN`] are one; a piece is coincident with the other
    /// boundary when its ends and midpoint lie within `JOIN` of it. Fast
    /// and right unless boundaries run together a little farther apart.
    Plain,
    /// Vertices and crossings within [`SNAP`] are snapped together, and
    /// pieces near the other boundary that match none of its pieces are
    /// classified by probes on both sides
    /// (docs/plan/2026-11-04-region-touching-booleans.md). The retry when a
    /// plain boolean gives an impossible area.
    Snapped,
}

pub(super) fn boolean(a: &Region2, b: &Region2, op: Op, mode: Mode) -> Region2 {
    let snapped = mode == Mode::Snapped;
    let snap = if snapped { SNAP } else { JOIN };
    // Vertices of `b` within SNAP of a vertex of `a` move onto it, so that
    // regions that touch at a corner, or whose edges run together, meet at
    // exactly the same points.
    let moved;
    let b = if snapped {
        moved = snapped_to(b, a);
        &moved
    } else {
        b
    };
    let ia = Indexed::new(a);
    let ib = Indexed::new(b);
    let mut cut_a = vec![Vec::new(); ia.segs.len()];
    let mut cut_b = vec![Vec::new(); ib.segs.len()];
    for (i, s) in ia.segs.iter().enumerate() {
        for j in ib.query(&ia.boxes[i]) {
            let t = &ib.segs[j];
            for p in intersections(s, t) {
                // A crossing next to an end of either segment is that end:
                // nearly coincident boundaries cross where they touch,
                // anywhere within the rounding, and both regions must be
                // cut at one point. Within JOIN, splitting and stitching
                // treat the points as one already.
                let ends = [s.a, s.b, t.a, t.b];
                let p = if !snapped || ends.iter().any(|q| q.distance(p) <= JOIN) {
                    p
                } else {
                    ends.into_iter()
                        .filter(|q| q.distance(p) <= SNAP)
                        .min_by(|q, r| q.distance(p).total_cmp(&r.distance(p)))
                        .unwrap_or(p)
                };
                cut_a[i].push(p);
                cut_b[j].push(p);
            }
        }
    }
    // Vertices of one region that lie within `snap` of a segment of the other
    // cut it too, even where the intersection test misses them (nearly
    // collinear edges), so that the pieces on both sides line up.
    for (cuts, own, other) in [(&mut cut_a, &ia, &ib), (&mut cut_b, &ib, &ia)] {
        for v in &other.segs {
            let p = v.a;
            let near = (p.x() - snap, p.y() - snap, p.x() + snap, p.y() + snap);
            for i in own.query(&near) {
                if let Some(q) = foot(&own.segs[i], p, snap) {
                    cuts[i].push(q);
                }
            }
        }
    }
    let pieces = |ix: &Indexed, cuts: &[Vec<Point2>], other: &Indexed| -> Vec<(Seg2, bool)> {
        ix.segs
            .iter()
            .zip(cuts)
            .flat_map(|(s, c)| split(s, c))
            .map(|piece| {
                // Only a piece whose midpoint is this near the other boundary
                // can match one of its pieces.
                let near = other.near_boundary(piece.point_at(0.5), snap);
                (piece, near)
            })
            .collect()
    };
    let (sa, sb) = (pieces(&ia, &cut_a, &ib), pieces(&ib, &cut_b, &ia));
    let near = |s: &[(Seg2, bool)]| {
        Indexed::from_segs(s.iter().filter(|(_, n)| *n).map(|(p, _)| *p).collect())
    };
    // A piece with a matching piece in the other region (#74) is classified
    // by their directions; any other by where it lies.
    let classified =
        |own: &[(Seg2, bool)], twins: &Indexed, other: &Indexed| -> Vec<(Seg2, Class)> {
            own.iter()
                .map(|&(piece, near)| {
                    let class = near
                        .then(|| matched(&piece, twins, snap))
                        .flatten()
                        .unwrap_or_else(|| classify(&piece, other, mode, near));
                    (piece, class)
                })
                .collect()
        };
    let (pa, pb) = (
        classified(&sa, &near(&sb), &ib),
        classified(&sb, &near(&sa), &ia),
    );
    // Coincident pieces are kept from one side only, so a piece taken as
    // coincident must have a coincident twin on the other side. Where two
    // boundaries part at a shallow angle, one side's piece can lie within
    // the tolerance of the other boundary at every sampled point and end on
    // it, while the twin ends at a vertex just beyond the tolerance and is
    // taken as in or out: both pieces were dropped and the loop was lost
    // (#73). A coincident piece without a coincident twin is classified by
    // the side it lies on instead.
    let (pa, pb) = (paired(&pa, &pb, &ib, snap), paired(&pb, &pa, &ia, snap));
    let mut kept = Vec::new();
    for (piece, class) in pa {
        let keep = matches!(
            (class, op),
            (Class::Out, Op::Union | Op::Subtract)
                | (Class::In, Op::Intersect)
                | (Class::Same, Op::Union | Op::Intersect)
                | (Class::Opposite, Op::Subtract)
        );
        if keep {
            kept.push(piece);
        }
    }
    for (piece, class) in pb {
        // Coincident pieces were decided on the `a` side.
        match (class, op) {
            (Class::Out, Op::Union) | (Class::In, Op::Intersect) => kept.push(piece),
            (Class::In, Op::Subtract) => kept.push(reverse(&piece)),
            _ => {}
        }
    }
    stitch(kept, if snapped { SNAP } else { LOOSE })
}

/// [`Class::Same`] or [`Class::Opposite`] when the piece matches pieces of
/// the other region, all running the same way as it or all the opposite
/// way; `None` when it matches none, or pieces running both ways.
///
/// Two pieces match when each end of one lies within `tol` of an end of the
/// other, the ends pair up one way round only, and their midpoints lie
/// within `tol` of each other. Both regions were cut where their boundaries
/// meet, so wherever the boundaries run together each has a piece there,
/// with the same ends up to the snapping. Each region has its interior on
/// the left of its pieces, so two matching pieces that run the same way
/// have both interiors on the same side. This is decided without looking
/// beside the pieces: side probes a fixed distance away cross a region
/// narrower than that distance, so both matching pieces of a narrow strip
/// were classed outside and the loop through them was lost (#74). The test
/// is symmetric, so the pieces of both regions get the same answer.
fn matched(piece: &Seg2, twins: &Indexed, tol: f64) -> Option<Class> {
    let m = piece.point_at(0.5);
    let near = |p: Point2, q: Point2| p.distance(q) <= tol;
    let mut found = None;
    for t in twins.query_segs(&(m.x() - tol, m.y() - tol, m.x() + tol, m.y() + tol)) {
        if !near(m, t.point_at(0.5)) {
            continue;
        }
        let same = near(piece.a, t.a) && near(piece.b, t.b);
        let opposite = near(piece.a, t.b) && near(piece.b, t.a);
        let class = match (same, opposite) {
            (true, false) => Class::Same,
            (false, true) => Class::Opposite,
            (false, false) => continue,
            // Pieces no longer than about `2 tol` match both ways round:
            // their direction says nothing.
            (true, true) => return None,
        };
        if found.is_some_and(|c| c != class) {
            // The other region lies on both sides (two of its loops share
            // this edge): leave it to the side probes.
            return None;
        }
        found = Some(class);
    }
    found
}

/// The classified `pieces`, with each coincident one that has no coincident
/// piece of `twins` within `snap` of its midpoint classified by its side of
/// `other` (the region that `twins` were cut from).
fn paired(
    pieces: &[(Seg2, Class)],
    twins: &[(Seg2, Class)],
    other: &Indexed,
    snap: f64,
) -> Vec<(Seg2, Class)> {
    let coincident = |c: Class| matches!(c, Class::Same | Class::Opposite);
    let on = Indexed::from_segs(
        twins
            .iter()
            .filter(|(_, c)| coincident(*c))
            .map(|(s, _)| *s)
            .collect(),
    );
    pieces
        .iter()
        .map(|&(piece, class)| {
            if coincident(class) && on.distance_within(piece.point_at(0.5), snap).is_none() {
                (piece, side_of(&piece, other))
            } else {
                (piece, class)
            }
        })
        .collect()
}

/// `r` with each vertex within [`SNAP`] of a vertex of `to`, but not within
/// [`JOIN`] of one, moved onto the nearest such vertex. Segments that this makes shorter than [`JOIN`] are
/// removed, and loops left without area are dropped.
fn snapped_to(r: &Region2, to: &Region2) -> Region2 {
    let pts: Vec<Point2> = to
        .loops
        .iter()
        .flat_map(|l| l.verts.iter().map(|v| v.p))
        .collect();
    let by_x = ByX::new(&pts);
    // Vertices within JOIN are one point for splitting and stitching
    // already, and stay as they are.
    let nearest = |p: Point2| {
        if by_x.within(&pts, p, JOIN).next().is_some() {
            return None;
        }
        by_x.within(&pts, p, SNAP).min_by(|&i, &j| {
            pts[i]
                .distance(p)
                .total_cmp(&pts[j].distance(p))
                .then(i.cmp(&j))
        })
    };
    if !r
        .segs()
        .any(|s| nearest(s.a).is_some_and(|k| pts[k] != s.a))
    {
        return r.clone();
    }
    let loops = r
        .loops
        .iter()
        .filter_map(|l| {
            let mut verts: Vec<Vertex> = l
                .verts
                .iter()
                .map(|v| Vertex {
                    p: nearest(v.p).map_or(v.p, |k| pts[k]),
                    ..*v
                })
                .collect();
            // A vertex on top of the next one starts a segment of no
            // length: it goes, and the next one (at the same point) stays.
            let mut i = 0;
            while verts.len() > 1 && i < verts.len() {
                if verts[i].p.distance(verts[(i + 1) % verts.len()].p) <= JOIN {
                    verts.remove(i);
                } else {
                    i += 1;
                }
            }
            let l = Loop2 { verts };
            (l.verts.len() >= 2 && l.area().abs() > JOIN).then_some(l)
        })
        .collect();
    Region2 { loops }
}

/// A region's segments with a bounding-box index over them.
pub(crate) struct Indexed {
    pub(crate) segs: Vec<Seg2>,
    /// Segment boxes grown by [`JOIN`].
    boxes: Vec<Box2>,
    index: Option<StaticAABB2DIndex<f64>>,
}

impl Indexed {
    pub(crate) fn new(r: &Region2) -> Self {
        Self::from_segs(r.segs().collect())
    }

    fn from_segs(segs: Vec<Seg2>) -> Self {
        let boxes: Vec<Box2> = segs.iter().map(seg_box).collect();
        let index = if boxes.is_empty() {
            None
        } else {
            let mut builder = StaticAABB2DIndexBuilder::new(boxes.len());
            for b in &boxes {
                builder.add(b.0, b.1, b.2, b.3);
            }
            // Fails only when the number of boxes added differs from the count.
            Some(builder.build().expect("one box per segment"))
        };
        Indexed { segs, boxes, index }
    }

    /// Indices of the segments whose box meets `b`, in ascending order.
    pub(crate) fn query(&self, b: &Box2) -> Vec<usize> {
        let Some(index) = &self.index else {
            return Vec::new();
        };
        let mut found = index.query(b.0, b.1, b.2, b.3);
        found.sort_unstable();
        found
    }

    fn query_segs(&self, b: &Box2) -> impl Iterator<Item = Seg2> + Clone + '_ {
        self.query(b).into_iter().map(|i| self.segs[i])
    }

    /// The distance from `p` to the nearest boundary point, when that is
    /// within `r`.
    pub(crate) fn distance_within(&self, p: Point2, r: f64) -> Option<f64> {
        let b = (p.x() - r, p.y() - r, p.x() + r, p.y() + r);
        self.query_segs(&b)
            .map(|s| seg_distance(&s, p))
            .filter(|&e| e <= r)
            .min_by(f64::total_cmp)
    }

    /// The segments that cross `s` away from the ends of both, or run over
    /// it, and where.
    pub(crate) fn crossings<'a>(
        &'a self,
        s: &'a Seg2,
    ) -> impl Iterator<Item = (usize, Point2)> + 'a {
        self.query(&seg_box(s)).into_iter().filter_map(move |j| {
            let t = &self.segs[j];
            if t == s {
                return None;
            }
            let free = |p: &Point2| [s.a, s.b, t.a, t.b].iter().all(|q| q.distance(*p) > JOIN);
            let at = intersections(s, t);
            // Two points: two crossings, or the ends of what they share.
            let shared = match at[..] {
                [p, q] if p.distance(q) > JOIN => {
                    let m = p + (q - p) * 0.5;
                    (seg_distance(s, m) <= JOIN && seg_distance(t, m) <= JOIN).then_some(m)
                }
                _ => None,
            };
            shared.or(at.into_iter().find(free)).map(|p| (j, p))
        })
    }

    /// The segments that pass `p` within `r` and do not end near it.
    pub(crate) fn passed(&self, p: Point2, r: f64) -> impl Iterator<Item = usize> + '_ {
        let b = (p.x() - r, p.y() - r, p.x() + r, p.y() + r);
        self.query(&b).into_iter().filter(move |&j| {
            let s = &self.segs[j];
            s.a.distance(p) > r && s.b.distance(p) > r && seg_distance(s, p) <= r
        })
    }

    /// Whether `p` lies within `r` of the boundary.
    fn near_boundary(&self, p: Point2, r: f64) -> bool {
        let b = (p.x() - r, p.y() - r, p.x() + r, p.y() + r);
        self.query_segs(&b).any(|s| seg_distance(&s, p) <= r)
    }

    /// [`Region2::contains`], looking only at the segments that can change
    /// the answer: those near `p` and those that meet the ray to its right.
    pub(crate) fn contains(&self, p: Point2) -> Inside {
        let Some(index) = &self.index else {
            return Inside::Out;
        };
        let max_x = index.bounds().map_or(p.x(), |b| b.max_x);
        let ray = (
            p.x() - JOIN,
            p.y() - JOIN,
            max_x.max(p.x()) + JOIN,
            p.y() + JOIN,
        );
        contains_in(self.query_segs(&ray), p)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    In,
    Out,
    /// On the other region's boundary, with that region's interior on the
    /// same side as this piece's own interior.
    Same,
    Opposite,
}

/// `near` says whether the piece's midpoint lies within the coincidence
/// distance of the other boundary ([`JOIN`] in plain mode, [`SNAP`] in
/// snapped mode), as found when looking for a matching piece.
fn classify(piece: &Seg2, other: &Indexed, mode: Mode, near: bool) -> Class {
    let side = |p: Point2| match other.contains(p) {
        Inside::In => Class::In,
        _ => Class::Out,
    };
    if mode == Mode::Plain {
        return classify_plain(piece, other, near);
    }
    // A piece can lie on the other boundary only when its ends do too
    // (within SNAP); then the other region was cut at both ends and has a
    // matching piece. Any other piece is classified at a point away from
    // the boundary: one that leaves the other boundary at a shallow
    // crossing stays within PROBE of it for a while, but is in or out.
    let ends_on = other.near_boundary(piece.a, SNAP) && other.near_boundary(piece.b, SNAP);
    if !ends_on {
        return side_of(piece, other);
    }
    // Otherwise, where it runs within SNAP of the other boundary at its
    // midpoint and quarter points, it is classified by probes on either
    // side of a point on it: in the other region on both sides, on
    // neither, or on one side only (it runs along the other boundary). The test is
    // the same seen from either region, so where two boundaries run
    // together both take them as coincident, whichever lies inside the
    // other by a rounding error. Pieces that match a piece of the other
    // region end to end were classified already ([`matched`]), so this
    // takes those that run together with the other boundary over part of
    // their length only. When both probes agree the point itself
    // decides (a piece in a slot narrower than the probes is in it). A
    // piece coincident at its midpoint but not at a quarter point only
    // comes close (nearly collinear edges, or a corner of the other region
    // between its ends) and is classified there instead.
    let mut coincident = None;
    for t in [0.5, 0.25, 0.75] {
        let m = piece.point_at(t);
        if !other.near_boundary(m, SNAP) {
            return side(m);
        }
        let n = left_normal(piece, t) * PROBE;
        let left = other.contains(m + n) == Inside::In;
        let right = other.contains(m + n * -1.0) == Inside::In;

        if left == right {
            return side(m);
        }
        // The piece's own interior is on its left.
        coincident.get_or_insert(if left { Class::Same } else { Class::Opposite });
    }
    coincident.unwrap_or(Class::Out)
}

/// [`classify`] in [`Mode::Plain`].
fn classify_plain(piece: &Seg2, other: &Indexed, near: bool) -> Class {
    let m = piece.point_at(0.5);
    // A piece lies on the other boundary only when its ends do too; then
    // the other region was cut at both ends and has a matching piece. A
    // piece that only comes close (nearly collinear edges) is classified at
    // a point away from the boundary instead.
    let on = near
        && [piece.a, piece.b]
            .iter()
            .all(|&p| other.near_boundary(p, JOIN));
    if !on {
        return side_of(piece, other);
    }
    // The piece's own interior is on its left.
    let q = m + left_normal(piece, 0.5) * PROBE;
    if other.contains(q) == Inside::In {
        Class::Same
    } else {
        Class::Opposite
    }
}

/// In or out of `other`, for a piece that does not run along its boundary:
/// decided at the first of the midpoint and the quarter points that is not
/// within [`JOIN`] of the boundary, or at the midpoint when none is.
fn side_of(piece: &Seg2, other: &Indexed) -> Class {
    let p = [0.5, 0.25, 0.75]
        .into_iter()
        .map(|t| piece.point_at(t))
        .find(|&p| !other.near_boundary(p, JOIN))
        .unwrap_or(piece.point_at(0.5));
    match other.contains(p) {
        Inside::In => Class::In,
        _ => Class::Out,
    }
}

/// The unit normal on the left of the segment at parameter `t`.
fn left_normal(s: &Seg2, t: f64) -> Vec2 {
    let n = match s.arc() {
        None => {
            let d = s.b - s.a;
            Vec2::new(-d.y(), d.x())
        }
        Some(g) => {
            let m = s.point_at(t);
            let towards_centre = g.centre - m;
            if g.sweep > 0.0 {
                towards_centre
            } else {
                towards_centre * -1.0
            }
        }
    };
    n * (1.0 / n.length())
}

fn reverse(s: &Seg2) -> Seg2 {
    Seg2 {
        a: s.b,
        b: s.a,
        bulge: -s.bulge,
    }
}

fn to_vertex(p: Point2, bulge: f64) -> PlineVertex<f64> {
    PlineVertex::new(p.x(), p.y(), bulge)
}

fn intersections(s: &Seg2, t: &Seg2) -> Vec<Point2> {
    let r = pline_seg_intr(
        to_vertex(s.a, s.bulge),
        to_vertex(s.b, 0.0),
        to_vertex(t.a, t.bulge),
        to_vertex(t.b, 0.0),
        1e-9,
    );
    let p = |v: cavalier_contours::core::math::Vector2<f64>| Point2::new(v.x, v.y);
    match r {
        PlineSegIntr::NoIntersect => vec![],
        PlineSegIntr::TangentIntersect { point } | PlineSegIntr::OneIntersect { point } => {
            vec![p(point)]
        }
        PlineSegIntr::TwoIntersects { point1, point2 }
        | PlineSegIntr::OverlappingLines { point1, point2 }
        | PlineSegIntr::OverlappingArcs { point1, point2 } => vec![p(point1), p(point2)],
    }
}

/// The point of the segment nearest to `p` when that is within `r` and
/// not an end point.
fn foot(s: &Seg2, p: Point2, r: f64) -> Option<Point2> {
    let q = match s.arc() {
        None => {
            let d = s.b - s.a;
            let t = (p - s.a).dot(d) / d.dot(d);
            if t <= 0.0 || t >= 1.0 {
                return None;
            }
            s.a + d * t
        }
        Some(g) => {
            let rv = p - g.centre;
            let len = rv.length();
            if len == 0.0 || !g.contains_angle(libm::atan2(rv.y(), rv.x())) {
                return None;
            }
            g.centre + rv * (g.radius / len)
        }
    };
    (q.distance(p) <= r).then_some(q)
}

/// Parameter in [0, 1] of a point on the segment.
fn param(s: &Seg2, p: Point2) -> f64 {
    match s.arc() {
        None => {
            let d = s.b - s.a;
            (p - s.a).dot(d) / d.dot(d)
        }
        Some(g) => {
            let ang = libm::atan2(p.y() - g.centre.y(), p.x() - g.centre.x());
            let mut d = ang - g.start;
            let tau = std::f64::consts::TAU;
            if g.sweep > 0.0 {
                d = d.rem_euclid(tau);
            } else {
                d = -((-d).rem_euclid(tau));
            }
            d / g.sweep
        }
    }
}

/// The segment split at the given points (which lie on it), in order.
fn split(s: &Seg2, cuts: &[Point2]) -> Vec<Seg2> {
    let mut ts: Vec<(f64, Point2)> = cuts
        .iter()
        .filter(|p| p.distance(s.a) > JOIN && p.distance(s.b) > JOIN)
        .map(|&p| (param(s, p), p))
        .filter(|(t, _)| *t > 0.0 && *t < 1.0)
        .collect();
    ts.sort_by(|x, y| x.0.total_cmp(&y.0));
    ts.dedup_by(|x, y| x.1.distance(y.1) <= JOIN);
    let mut out = Vec::with_capacity(ts.len() + 1);
    let (mut t0, mut p0) = (0.0, s.a);
    let sweep = s.arc().map(|g| g.sweep);
    for (t1, p1) in ts.into_iter().chain([(1.0, s.b)]) {
        let bulge = match sweep {
            None => 0.0,
            Some(sw) => libm::tan(sw * (t1 - t0) / 4.0),
        };
        out.push(Seg2 {
            a: p0,
            b: p1,
            bulge,
        });
        (t0, p0) = (t1, p1);
    }
    out
}

/// Unit tangent at the start of a segment and its signed curvature
/// (positive when it turns left), computed from the bulge without
/// trigonometry: the tangents make the angle sweep / 2 = 2·atan(bulge)
/// with the chord.
fn start_dir(s: &Seg2) -> (Vec2, f64) {
    let (chord, k, c, sn) = turn_parts(s);
    (rotate(chord, c, -sn), k)
}

/// Unit tangent at the end of a segment and its signed curvature.
fn end_dir(s: &Seg2) -> (Vec2, f64) {
    let (chord, k, c, sn) = turn_parts(s);
    (rotate(chord, c, sn), k)
}

/// Unit chord, curvature, and cos and sin of half the sweep.
fn turn_parts(s: &Seg2) -> (Vec2, f64, f64, f64) {
    let d = s.b - s.a;
    let len = d.length();
    let chord = d * (1.0 / len);
    let b = s.bulge;
    let q = 1.0 + b * b;
    (chord, 4.0 * b / (len * q), (1.0 - b * b) / q, 2.0 * b / q)
}

fn rotate(v: Vec2, c: f64, s: f64) -> Vec2 {
    Vec2::new(c * v.x() - s * v.y(), s * v.x() + c * v.y())
}

/// How far clockwise the piece `next` leaves a junction, measured from the
/// way back along the piece `inc` that arrived there, in [0, 2π]. The
/// smallest value is the sharpest left turn. Equal directions are ordered by
/// curvature: the piece that bends further left comes first.
fn turn_key(inc: &Seg2, next: &Seg2) -> (f64, f64) {
    let (t_in, k_in) = end_dir(inc);
    let (back, k_back) = (t_in * -1.0, -k_in);
    let (t, k) = start_dir(next);
    let mut cw = libm::atan2(-back.perp_dot(t), back.dot(t)).rem_euclid(TAU);
    if cw < ANGLE || cw > TAU - ANGLE {
        // Leaving the way it came in: just clockwise of the way back when it
        // bends further right than the way back does, else all the way round.
        cw = if k < k_back { 0.0 } else { TAU };
    }
    (cw, -k)
}

/// Whether key `x` comes before key `y`.
fn turns_before(x: (f64, f64), y: (f64, f64)) -> bool {
    if (x.0 - y.0).abs() > ANGLE {
        x.0 < y.0
    } else {
        x.1 < y.1
    }
}

/// Points sorted by x, for finding the points near a given one.
struct ByX {
    order: Vec<usize>,
    xs: Vec<f64>,
}

impl ByX {
    fn new(pts: &[Point2]) -> Self {
        let mut order: Vec<usize> = (0..pts.len()).collect();
        order.sort_by(|&i, &j| {
            let (p, q) = (pts[i], pts[j]);
            p.x().total_cmp(&q.x()).then(p.y().total_cmp(&q.y()))
        });
        let xs = order.iter().map(|&i| pts[i].x()).collect();
        ByX { order, xs }
    }

    /// Indices of the points within [`JOIN`] of `p`.
    fn near<'a>(&'a self, pts: &'a [Point2], p: Point2) -> impl Iterator<Item = usize> + 'a {
        self.within(pts, p, JOIN)
    }

    /// Indices of the points within `r` of `p`.
    fn within<'a>(
        &'a self,
        pts: &'a [Point2],
        p: Point2,
        r: f64,
    ) -> impl Iterator<Item = usize> + 'a {
        let lo = self.xs.partition_point(|&x| x < p.x() - r);
        self.order[lo..]
            .iter()
            .copied()
            .take_while(move |&i| pts[i].x() <= p.x() + r)
            .filter(move |&i| pts[i].distance(p) <= r)
    }
}

/// Joins directed pieces end to start into closed loops. At a point where
/// several pieces start, the loop takes the sharpest left turn: with the
/// interior on the left of every piece, this traces each piece of interior
/// on its own and never crosses another loop.
fn stitch(pieces: Vec<Seg2>, loose: f64) -> Region2 {
    let starts: Vec<Point2> = pieces.iter().map(|s| s.a).collect();
    let by_start = ByX::new(&starts);
    let mut used = vec![false; pieces.len()];
    let mut loops = Vec::new();
    for first in 0..pieces.len() {
        if used[first] {
            continue;
        }
        used[first] = true;
        let mut verts = vec![Vertex {
            p: pieces[first].a,
            bulge: pieces[first].bulge,
        }];
        let mut cur = first;
        let closed = loop {
            let mut best: Option<(usize, (f64, f64))> = None;
            for k in by_start.near(&starts, pieces[cur].b) {
                // The first piece is still a candidate: taking it closes the loop.
                if used[k] && !(k == first && verts.len() > 1) {
                    continue;
                }
                let key = turn_key(&pieces[cur], &pieces[k]);
                if best.is_none_or(|(_, b)| turns_before(key, b)) {
                    best = Some((k, key));
                }
            }
            // No piece starts within JOIN: at a near-tangent crossing the
            // two regions can be cut a few 1e-7 mm apart (a cut point that
            // one side drops next to a vertex), and the loop would be lost
            // (a union of a dome section came back empty;
            // docs/plan/2026-11-04-region-empty-growth.md). Take the nearest
            // free start within LOOSE.
            if best.is_none() {
                let end = pieces[cur].b;
                best = by_start
                    .within(&starts, end, loose)
                    .filter(|&k| !used[k] || (k == first && verts.len() > 1))
                    .min_by(|&i, &j| {
                        starts[i]
                            .distance(end)
                            .total_cmp(&starts[j].distance(end))
                            .then(i.cmp(&j))
                    })
                    .map(|k| (k, (0.0, 0.0)));
            }
            match best {
                None => break false,
                Some((k, _)) if k == first => break true,
                Some((k, _)) => {
                    used[k] = true;
                    verts.push(Vertex {
                        p: pieces[k].a,
                        bulge: pieces[k].bulge,
                    });
                    cur = k;
                }
            }
        };
        if closed {
            for verts in split_touching(verts) {
                let l = Loop2 { verts };
                if l.area().abs() > JOIN {
                    loops.push(l);
                }
            }
        }
    }
    Region2 { loops }
}

/// Splits a closed loop wherever it passes the same point twice.
pub(super) fn split_touching(verts: Vec<Vertex>) -> Vec<Vec<Vertex>> {
    let mut out = Vec::new();
    let mut todo = vec![verts];
    while let Some(v) = todo.pop() {
        match repeated(&v) {
            None => out.push(v),
            Some((i, j)) => {
                let inner = v[i..j].to_vec();
                let outer = v[j..].iter().chain(&v[..i]).copied().collect();
                todo.push(outer);
                todo.push(inner);
            }
        }
    }
    out
}

/// The first pair `i < j` of vertices at the same point, if any.
fn repeated(v: &[Vertex]) -> Option<(usize, usize)> {
    let mut order: Vec<usize> = (0..v.len()).collect();
    order.sort_by(|&i, &j| v[i].p.x().total_cmp(&v[j].p.x()).then(i.cmp(&j)));
    let mut best: Option<(usize, usize)> = None;
    for (n, &i) in order.iter().enumerate() {
        for &j in &order[n + 1..] {
            if v[j].p.x() - v[i].p.x() > JOIN {
                break;
            }
            if v[i].p.distance(v[j].p) <= JOIN {
                let pair = (i.min(j), i.max(j));
                if best.is_none_or(|b| pair < b) {
                    best = Some(pair);
                }
            }
        }
    }
    best
}

pub(crate) type Box2 = (f64, f64, f64, f64);

fn seg_box(s: &Seg2) -> Box2 {
    let (x0, x1) = s.support_x();
    let (y0, y1) = s.support_y();
    (x0 - JOIN, y0 - JOIN, x1 + JOIN, y1 + JOIN)
}
