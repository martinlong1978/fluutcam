// SPDX-License-Identifier: MIT OR Apache-2.0

//! The union of many polygons at once, or what one set of polygons covers
//! beyond another, for the outline of the part seen from above
//! ([`crate::overhang`]).
//!
//! Each polygon is a closed loop that winds counter-clockwise round what it
//! covers (with clockwise loops for its holes), so a point is covered where
//! the sum of the windings is above zero, counted for each set by itself.
//! Points go on a grid of [`GRID`]⁻¹ mm. Edges that two polygons share run
//! both ways and cancel, so the work that is left grows with the outline,
//! not with the number of polygons. The rest are cut where they cross, with
//! the crossings put on the grid too, until no two edges meet but at their
//! ends. Then each edge has one winding on either side, found by counting in
//! whole numbers, and the edges with something wanted on one side only are
//! the outline. No step depends on a tolerance, so polygons that touch,
//! overlap, fold or run along each other at any distance are no special case.

use super::boolean::Indexed;
use super::{Loop2, Region2, RegionFailure, RegionOp, TIDY, Vertex};
use cavalier_contours::static_aabb2d_index::{StaticAABB2DIndex, StaticAABB2DIndexBuilder};
use fluut_geom::{Point2, Vec2};
use rayon::prelude::*;
use std::cmp::Ordering;
use std::collections::BTreeMap;

/// Grid points per mm.
const GRID: f64 = 1e6;
/// How far the outline may stand off the polygons' own, mm: a grid step for
/// each of the few times an edge is moved onto the grid, and the slivers
/// that [`Loop2::tidied`] drops.
pub const COVER_ERROR: f64 = 2.0 * super::TIDY;
/// Rounds of cutting edges where they cross. A few are enough; the limit
/// only guards against one that does not end.
const ROUNDS: usize = 64;
/// Rounds after which edges are also put through every point they pass
/// within half a grid step of ([`near_points`]); sooner when a round adds
/// many edges, and more than the one before it.
const PLAIN_ROUNDS: usize = 4;

type P = (i64, i64);
/// How many more loops of each set run along an edge one way than back, or
/// the winding of each set at a place.
type Count = [i64; 2];
/// An edge from its lower to its higher end.
type Edge = (P, P, Count);

fn plus(a: Count, b: Count) -> Count {
    [a[0] + b[0], a[1] + b[1]]
}

fn minus(a: Count) -> Count {
    [-a[0], -a[1]]
}

/// Two sets of polygons.
#[derive(Debug, Default)]
pub struct Cover {
    edges: Vec<Edge>,
}

impl Cover {
    /// Adds the closed loop through `pts` to `set` (0 or 1).
    pub fn add(&mut self, set: usize, pts: impl Iterator<Item = Point2>) {
        let mut one = [0; 2];
        one[set] = 1;
        let g = |v: f64| (v * GRID).round() as i64;
        let mut first: Option<P> = None;
        let mut last: Option<P> = None;
        for p in pts {
            let p = (g(p.x()), g(p.y()));
            if let Some(l) = last {
                self.edges.extend(edge(l, p, one));
            }
            first = first.or(Some(p));
            last = Some(p);
        }
        if let (Some(f), Some(l)) = (first, last) {
            self.edges.extend(edge(l, f, one));
        }
    }

    /// Adds the loops of `r` to `set`, its arcs as chords that stand off them
    /// by at most `chord`.
    pub fn add_region(&mut self, set: usize, r: &Region2, chord: f64) {
        for l in &r.loops {
            let pts = l.segs().flat_map(|s| {
                let n = s.arc().map_or(1, |a| {
                    // Sagitta = r · (1 − cos(step / 2)) ≤ r · step² / 8.
                    let step = (8.0 * chord / a.radius).sqrt().min(1.0);
                    (a.sweep.abs() / step).ceil().max(1.0) as usize
                });
                (0..n).map(move |k| s.point_at(k as f64 / n as f64))
            });
            self.add(set, pts);
        }
    }

    /// Everything that a polygon of either set covers.
    pub fn union(self) -> Result<Region2, RegionFailure> {
        self.region(|w| w[0] > 0 || w[1] > 0)
    }

    /// What set 0 covers and set 1 does not.
    pub fn difference(self) -> Result<Region2, RegionFailure> {
        self.region(|w| w[0] > 0 && w[1] <= 0)
    }

    /// As [`Cover::union`], for a set 0 whose loops may cross themselves:
    /// what one of its loops winds round either way counts. So where a thin
    /// part of the outline is folded over, nothing of it is lost.
    pub fn union_of_folded(self) -> Result<Region2, RegionFailure> {
        self.region(|w| w[0] != 0 || w[1] > 0)
    }

    fn region(self, wanted: fn(Count) -> bool) -> Result<Region2, RegionFailure> {
        let mut edges = merged(self.edges);
        let mut round = 0;
        let (mut added, mut near) = (usize::MAX, false);
        while let Some(cut) = cut_once(&edges, near) {
            let before = edges.len();
            edges = merged(cut);
            let now = edges.len().saturating_sub(before);
            near |= (now > added && 4 * now > before) || round + 1 >= PLAIN_ROUNDS;
            added = now;
            round += 1;
            if round > ROUNDS {
                return Err(RegionFailure::new(
                    RegionOp::Boolean,
                    "the outline of the overhangs does not settle",
                ));
            }
        }
        Ok(trace(&outline(&edges, wanted)))
    }
}

fn edge(a: P, b: P, m: Count) -> Option<Edge> {
    match a.cmp(&b) {
        Ordering::Less => Some((a, b, m)),
        Ordering::Greater => Some((b, a, minus(m))),
        Ordering::Equal => None,
    }
}

/// The edges in order, those with the same ends as one, without those that
/// cancel.
fn merged(mut v: Vec<Edge>) -> Vec<Edge> {
    v.sort_unstable();
    let mut out: Vec<Edge> = Vec::new();
    for e in v {
        match out.last_mut() {
            Some(l) if (l.0, l.1) == (e.0, e.1) => l.2 = plus(l.2, e.2),
            _ => out.push(e),
        }
    }
    out.retain(|e| e.2 != [0; 2]);
    out
}

/// Twice the area of the triangle `a b c`: positive when `c` is on the left
/// of `a → b`.
fn orient(a: P, b: P, c: P) -> i128 {
    let d = |p: i64, q: i64| i128::from(p) - i128::from(q);
    d(b.0, a.0) * d(c.1, a.1) - d(b.1, a.1) * d(c.0, a.0)
}

fn index(edges: &[Edge]) -> Option<StaticAABB2DIndex<i64>> {
    if edges.is_empty() {
        return None;
    }
    let mut b = StaticAABB2DIndexBuilder::new(edges.len());
    for (p, q, _) in edges {
        b.add(p.0, p.1.min(q.1), q.0, p.1.max(q.1));
    }
    // Fails only when the number of boxes added differs from the count.
    Some(b.build().expect("one box per edge"))
}

/// Where edge `i` and those after it cross and where one ends on the other:
/// the edge to cut, and the point.
fn meetings(edges: &[Edge], ix: &StaticAABB2DIndex<i64>, i: usize) -> Vec<(usize, P)> {
    let mut out = Vec::new();
    let (a, b, _) = edges[i];
    for j in ix.query(a.0, a.1.min(b.1), b.0, a.1.max(b.1)) {
        if j <= i {
            continue;
        }
        let (c, d, _) = edges[j];
        let (oc, od) = (orient(a, b, c), orient(a, b, d));
        let (oa, ob) = (orient(c, d, a), orient(c, d, b));
        let mut cut = |k: usize, p: P| {
            if p != edges[k].0 && p != edges[k].1 {
                out.push((k, p));
            }
        };
        // An end on the other edge (their boxes meet, so on its line and
        // between its ends).
        for (k, p, o) in [(i, c, oc), (i, d, od), (j, a, oa), (j, b, ob)] {
            let (s, t, _) = edges[k];
            if o == 0 && (s.0..=t.0).contains(&p.0) && (s.1.min(t.1)..=s.1.max(t.1)).contains(&p.1)
            {
                cut(k, p);
            }
        }
        if oc.signum() * od.signum() < 0 && oa.signum() * ob.signum() < 0 {
            let t = oa as f64 / (oa as f64 - ob as f64);
            let at = |p: i64, q: i64| p + ((q - p) as f64 * t).round() as i64;
            let p = (at(a.0, b.0), at(a.1, b.1));
            cut(i, p);
            cut(j, p);
        }
    }
    out
}

/// The edges cut where they cross and where one ends on another, or `None`
/// when they meet only at their ends. With `near`, those that cross are cut
/// at the points near them too.
fn cut_once(edges: &[Edge], near: bool) -> Option<Vec<Edge>> {
    let ix = index(edges)?;
    let found: Vec<Vec<(usize, P)>> = (0..edges.len())
        .into_par_iter()
        .map(|i| meetings(edges, &ix, i))
        .collect();
    if found.iter().all(Vec::is_empty) {
        return None;
    }
    let mut cuts: Vec<Vec<P>> = vec![Vec::new(); edges.len()];
    for (k, p) in found.into_iter().flatten() {
        cuts[k].push(p);
    }
    if near {
        near_points(edges, &ix, &mut cuts);
    }
    let mut out = Vec::with_capacity(edges.len() + 16);
    for (&(a, b, m), mut c) in edges.iter().zip(cuts) {
        let d = (i128::from(b.0 - a.0), i128::from(b.1 - a.1));
        c.sort_by_key(|p| i128::from(p.0 - a.0) * d.0 + i128::from(p.1 - a.1) * d.1);
        let mut from = a;
        for p in c.into_iter().chain([b]) {
            out.extend(edge(from, p, m));
            from = p;
        }
    }
    Some(out)
}

/// Adds to the `cuts` of each edge the ends and cuts of all edges that it
/// passes in the same grid square.
///
/// Moving a crossing onto the grid bends two edges, which can then cross
/// others that run beside them. Where many edges lie almost on each other,
/// each round makes new crossings about as fast as it cuts the old ones, and
/// the outline does not settle (#237). Edges that go through the middle of
/// every square that holds a point (snap rounding) cannot pass over each
/// other, so one such round settles them.
fn near_points(edges: &[Edge], ix: &StaticAABB2DIndex<i64>, cuts: &mut [Vec<P>]) {
    let mut pts: Vec<P> = edges
        .iter()
        .flat_map(|e| [e.0, e.1])
        .chain(cuts.iter().flatten().copied())
        .collect();
    pts.sort_unstable();
    pts.dedup();
    let passed = |&p: &P| -> Vec<(usize, P)> {
        let mut by = ix.query(p.0, p.1, p.0, p.1);
        by.retain(|&k| {
            let (a, b, _) = edges[k];
            // Half the square's width across the edge, times its length.
            let half = i128::from(b.0 - a.0).abs() + i128::from(b.1 - a.1).abs();
            p != a && p != b && 2 * orient(a, b, p).abs() <= half
        });
        by.into_iter().map(|k| (k, p)).collect()
    };
    let found: Vec<Vec<(usize, P)>> = pts.par_iter().map(passed).collect();
    for (k, p) in found.into_iter().flatten() {
        cuts[k].push(p);
    }
}

/// The edges with something wanted on one side only, with it on their left.
/// `edges` meet only at their ends.
fn outline(edges: &[Edge], wanted: fn(Count) -> bool) -> Vec<(P, P)> {
    let Some(ix) = index(edges) else {
        return Vec::new();
    };
    let b = ix.bounds().expect("not empty");
    let one = |&(p, q, m): &Edge| {
        // The winding is 0 far away, and each edge a ray crosses changes it.
        // The ray starts at the middle of the edge, in half grid steps, and
        // goes up (to +X from an edge along Y); an edge counts when it holds
        // the ray's own coordinate, its lower end included.
        let mid = (p.0 + q.0, p.1 + q.1);
        let (left, right) = if p.0 != q.0 {
            let lo = mid.1.div_euclid(2);
            let mut w = [0; 2];
            for k in ix.query(mid.0.div_euclid(2), lo, mid.0.div_euclid(2) + 1, b.max_y) {
                let (c, d, n) = edges[k];
                if 2 * c.0 <= mid.0 && mid.0 < 2 * d.0 && side(c, d, mid) < 0 {
                    w = plus(w, minus(n));
                }
            }
            (w, plus(w, minus(m)))
        } else {
            let lo = mid.0.div_euclid(2);
            let mut w = [0; 2];
            for k in ix.query(lo, mid.1.div_euclid(2), b.max_x, mid.1.div_euclid(2) + 1) {
                let (c, d, n) = edges[k];
                let (c, d, n) = if c.1 <= d.1 {
                    (c, d, n)
                } else {
                    (d, c, minus(n))
                };
                if 2 * c.1 <= mid.1 && mid.1 < 2 * d.1 && side(c, d, mid) > 0 {
                    w = plus(w, n);
                }
            }
            (plus(w, m), w)
        };
        match (wanted(left), wanted(right)) {
            (true, false) => Some((p, q)),
            (false, true) => Some((q, p)),
            _ => None,
        }
    };
    edges.par_iter().filter_map(one).collect()
}

/// [`orient`] with the last point in half grid steps: positive on the left.
fn side(a: P, b: P, half: P) -> i128 {
    orient((2 * a.0, 2 * a.1), (2 * b.0, 2 * b.1), half)
}

/// The loops along `edges`, which have the cover on their left.
fn trace(edges: &[(P, P)]) -> Region2 {
    let mut from: BTreeMap<P, Vec<usize>> = BTreeMap::new();
    for (i, e) in edges.iter().enumerate() {
        from.entry(e.0).or_default().push(i);
    }
    // Where several loops meet, the next edge is the first one clockwise
    // from where this one came from: the other side of the same corner.
    let next = |i: usize| -> usize {
        let (p, q) = edges[i];
        let back = (p.0 - q.0, p.1 - q.1);
        *from[&q]
            .iter()
            .min_by(|&&a, &&b| {
                let v = |k: usize| (edges[k].1.0 - q.0, edges[k].1.1 - q.1);
                clockwise(back, v(a), v(b))
            })
            .expect("as many edges leave a point as reach it")
    };
    let mut used = vec![false; edges.len()];
    let mut loops = Vec::new();
    for s in 0..edges.len() {
        if used[s] {
            continue;
        }
        // The points of the loop so far; a loop that comes back to one of
        // them is split off there, so that every loop is simple.
        let mut path: Vec<P> = Vec::new();
        let mut at: BTreeMap<P, usize> = BTreeMap::new();
        let mut i = s;
        while !used[i] {
            used[i] = true;
            let p = edges[i].0;
            if let Some(&k) = at.get(&p) {
                let split: Vec<P> = path.drain(k..).collect();
                for q in &split {
                    at.remove(q);
                }
                loops.extend(simple(split));
            }
            at.insert(p, path.len());
            path.push(p);
            i = next(i);
        }
        loops.extend(simple(path));
    }
    Region2 { loops }
}

/// Orders the directions `a` and `b` by the angle clockwise from `back`.
fn clockwise(back: P, a: P, b: P) -> Ordering {
    let cross = |u: P, v: P| orient((0, 0), u, v);
    let half = |v: P| match cross(back, v).signum() {
        -1 => 0,
        0 if i128::from(back.0) * i128::from(v.0) + i128::from(back.1) * i128::from(v.1) < 0 => 1,
        1 => 2,
        _ => 3,
    };
    half(a).cmp(&half(b)).then_with(|| cross(a, b).cmp(&0))
}

/// The loop through `pts` without points in the middle of a straight run;
/// `None` when it encloses nothing wider than the clean-up tolerance.
fn simple(pts: Vec<P>) -> Option<Loop2> {
    let mut v: Vec<P> = Vec::with_capacity(pts.len());
    for p in pts {
        while v.len() > 1 && orient(v[v.len() - 2], v[v.len() - 1], p) == 0 {
            v.pop();
        }
        v.push(p);
    }
    while v.len() > 2 && orient(v[v.len() - 2], v[v.len() - 1], v[0]) == 0 {
        v.pop();
    }
    while v.len() > 2 && orient(v[v.len() - 1], v[0], v[1]) == 0 {
        v.remove(0);
    }
    let mm = |p: P| Point2::new(p.0 as f64 / GRID, p.1 as f64 / GRID);
    let verts = v
        .into_iter()
        .map(|p| Vertex {
            p: mm(p),
            bulge: 0.0,
        })
        .collect::<Vec<_>>();
    if verts.len() < 3 {
        return None;
    }
    Loop2 { verts }.tidied()
}

/// `r`, a region of polygons, with every gap up to `gap` wide between two
/// edges that run along each other filled in, and nothing else changed by
/// more than [`COVER_ERROR`].
///
/// The outlines of two things that touch, each within a tolerance, leave
/// slits between them that are narrower than that and that the part does not
/// have (#237).
pub fn without_slits(r: &Region2, gap: f64) -> Result<Region2, RegionFailure> {
    let ix = Indexed::new(r);
    let mut fill: Vec<[Point2; 4]> = Vec::new();
    for (i, e) in ix.segs.iter().enumerate() {
        let len = e.a.distance(e.b);
        if len == 0.0 {
            continue;
        }
        let d = (e.b - e.a) * (1.0 / len);
        let (x0, x1) = (e.a.x().min(e.b.x()), e.a.x().max(e.b.x()));
        let (y0, y1) = (e.a.y().min(e.b.y()), e.a.y().max(e.b.y()));
        for j in ix.query(&(x0 - gap, y0 - gap, x1 + gap, y1 + gap)) {
            let f = &ix.segs[j];
            // The other side of a gap runs the other way.
            if j == i || (f.b - f.a).dot(d) > -AGAINST * f.a.distance(f.b) {
                continue;
            }
            // Along the edge, and off it to its right, where the region is
            // not; `f` from its end to its start, so that it runs along too.
            let at = |p: Point2| ((p - e.a).dot(d), -d.perp_dot(p - e.a));
            let (mut p, mut q) = (at(f.b), at(f.a));
            let cut = |p: (f64, f64), q: (f64, f64), t: f64| {
                (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t)
            };
            // What is beside the edge and no farther from it than `gap`.
            let mut whole = true;
            for in_by in [
                |x: (f64, f64), _: f64, _: f64| x.0,
                |x: (f64, f64), len: f64, _: f64| len - x.0,
                |x: (f64, f64), _: f64, _: f64| x.1,
                |x: (f64, f64), _: f64, gap: f64| gap - x.1,
            ] {
                let (a, b) = (in_by(p, len, gap), in_by(q, len, gap));
                whole &= a >= 0.0 || b >= 0.0;
                if a < 0.0 && b >= 0.0 {
                    p = cut(p, q, a / (a - b));
                } else if b < 0.0 && a >= 0.0 {
                    q = cut(p, q, a / (a - b));
                }
            }
            if !whole || q.0 <= p.0 {
                continue;
            }
            // A little into both sides, so that no thinner slit is left.
            let to = |s: f64, h: f64| e.a + d * s + Vec2::new(d.y(), -d.x()) * h;
            fill.push([
                to(p.0 - TIDY, p.1 + TIDY),
                to(q.0 + TIDY, q.1 + TIDY),
                to(q.0 + TIDY, -TIDY),
                to(p.0 - TIDY, -TIDY),
            ]);
        }
    }
    if fill.is_empty() {
        return Ok(r.clone());
    }
    let mut c = Cover::default();
    c.add_region(0, r, TIDY);
    for f in fill {
        c.add(1, f.into_iter());
    }
    c.union()
}

/// Two edges whose directions have a cosine below minus this run along each
/// other.
const AGAINST: f64 = 0.9;

#[cfg(test)]
mod tests {
    use super::super::Inside;
    use super::*;
    use crate::cutter::synth::Lcg;

    fn cover(polys: &[&[(f64, f64)]]) -> Region2 {
        let mut c = Cover::default();
        for p in polys {
            c.add(0, p.iter().map(|&(x, y)| Point2::new(x, y)));
        }
        c.union().unwrap()
    }

    const SQUARE: [(f64, f64); 4] = [(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)];

    #[test]
    fn polygons_that_share_an_edge_become_one() {
        let r = cover(&[&SQUARE, &[(4.0, 0.0), (8.0, 0.0), (8.0, 4.0), (4.0, 4.0)]]);
        assert_eq!(r.loops.len(), 1, "{r:?}");
        assert_eq!(r.loops[0].verts.len(), 4);
        assert_eq!(r.area(), 32.0);
        // Of different lengths too.
        let r = cover(&[&SQUARE, &[(4.0, 1.0), (8.0, 1.0), (8.0, 2.0), (4.0, 2.0)]]);
        assert_eq!((r.loops.len(), r.area()), (1, 20.0));
        assert_eq!(r.loops[0].verts.len(), 8);
    }

    #[test]
    fn overlaps_count_once_and_holes_stay() {
        let r = cover(&[&SQUARE, &[(2.0, 2.0), (6.0, 2.0), (6.0, 6.0), (2.0, 6.0)]]);
        assert_eq!((r.loops.len(), r.area()), (1, 28.0));
        // A clockwise loop is a hole; another polygon over it closes it.
        let hole = [(1.0, 1.0), (1.0, 3.0), (3.0, 3.0), (3.0, 1.0)];
        assert_eq!(cover(&[&SQUARE, &hole]).area(), 12.0);
        let r = cover(&[&SQUARE, &hole, &SQUARE]);
        assert_eq!((r.loops.len(), r.area()), (1, 16.0));
        assert!(cover(&[]).is_empty());
    }

    #[test]
    fn corners_that_touch_give_simple_loops() {
        let r = cover(&[&SQUARE, &[(4.0, 4.0), (8.0, 4.0), (8.0, 8.0), (4.0, 8.0)]]);
        assert_eq!((r.loops.len(), r.area()), (2, 32.0));
        // Four squares round a hole they only close at its corners.
        let sq = |x: f64, y: f64| [(x, y), (x + 1.0, y), (x + 1.0, y + 1.0), (x, y + 1.0)];
        let (a, b, c, d) = (sq(1.0, 0.0), sq(0.0, 1.0), sq(2.0, 1.0), sq(1.0, 2.0));
        let r = cover(&[&a, &b, &c, &d]);
        assert_eq!(r.area(), 4.0);
        assert!(r.contains(Point2::new(1.5, 1.5)) == Inside::Out, "{r:?}");
    }

    #[test]
    fn a_difference_along_nearly_the_same_circle_is_a_thin_ring() {
        // Circles 1e-4 mm apart, with chords that cross each other.
        let mut c = Cover::default();
        c.add_region(0, &Region2::circle(0.0, 0.0, 10.0), 1e-3);
        c.add_region(1, &Region2::circle(1e-4, 0.0, 10.0), 0.9e-3);
        let r = c.difference().unwrap();
        assert!(r.area() < 0.08, "{}", r.area());
        // A square less a disc keeps its corners.
        let mut c = Cover::default();
        c.add_region(0, &Region2::rect(-5.0, -5.0, 5.0, 5.0), 1e-3);
        c.add_region(1, &Region2::circle(0.0, 0.0, 6.0), 1e-4);
        let r = c.difference().unwrap();
        assert_eq!(r.loops.len(), 4, "{r:?}");
        assert!(r.contains(Point2::new(4.9, 4.9)) == Inside::In);
    }

    #[test]
    fn narrow_slits_close_and_wide_ones_stay() {
        // Two bars, the gap between them from 0 to `wide` mm.
        let bars = |wide: f64| {
            cover(&[
                &[(0.0, 0.0), (20.0, 0.0), (20.0, 5.0), (0.0, 5.0)],
                &[(0.0, 5.0), (20.0, 5.0 + wide), (20.0, 10.0), (0.0, 10.0)],
            ])
        };
        let r = without_slits(&bars(1e-3), 2e-3).unwrap();
        assert_eq!((r.loops.len(), r.crossing()), (1, None), "{r:?}");
        assert!((r.area() - 200.0).abs() < 1e-3, "{}", r.area());
        // Only its narrow end.
        let (was, r) = (bars(1.0), without_slits(&bars(1.0), 2e-3).unwrap());
        assert!((r.area() - was.area()).abs() < 1e-3);
        assert!(r.contains(Point2::new(10.0, 5.2)) == Inside::Out);
        // Without a slit nothing changes.
        let square = cover(&[&SQUARE]);
        assert_eq!(without_slits(&square, 2e-3).unwrap(), square);
    }

    #[test]
    fn edges_that_lie_almost_on_each_other_settle() {
        // Fans of long edges through nearly the same points, which made new
        // crossings in every round of cutting (#237).
        let mut rng = Lcg(237);
        for round in 0..30 {
            let mut c = Cover::default();
            let mut area = 0.0f64;
            for _ in 0..10 {
                let mut u = || 3e-6 * rng.uniform();
                let t = [
                    (u(), u()),
                    (40.0 + u(), 0.3 + u()),
                    (20.0 + u(), 0.15 + 1e-6 + u()),
                ];
                area += Region2::polygon(&t).area();
                c.add(0, t.iter().map(|&(x, y)| Point2::new(x, y)));
            }
            let r = c.union().unwrap_or_else(|e| panic!("round {round}: {e}"));
            assert!(r.area() <= area + 1e-3);
        }
    }

    #[test]
    fn random_triangles_cover_what_each_covers() {
        let mut rng = Lcg(124);
        for round in 0..60 {
            // Half of the rounds on a coarse grid: points on edges, shared
            // corners and edges along one line are then common.
            let coarse = round % 2 == 0;
            let mut u = || {
                let v = 10.0 * rng.uniform();
                if coarse { v.round() } else { v }
            };
            let mut tris = Vec::new();
            for _ in 0..40 {
                let mut t = [(u(), u()), (u(), u()), (u(), u())];
                let o =
                    (t[1].0 - t[0].0) * (t[2].1 - t[0].1) - (t[1].1 - t[0].1) * (t[2].0 - t[0].0);
                if o < 0.0 {
                    t.swap(1, 2);
                }
                // Small ones, so that the union has gaps and holes.
                let c = t[0];
                let k = if coarse { 1.0 } else { 0.4 };
                tris.push(t.map(|p| (c.0 + k * (p.0 - c.0), c.1 + k * (p.1 - c.1))));
            }
            tris.truncate(if coarse { 6 } else { 40 });
            let refs: Vec<&[(f64, f64)]> = tris.iter().map(|t| &t[..]).collect();
            let r = cover(&refs);
            for _ in 0..400 {
                let p = Point2::new(11.0 * rng.uniform() - 0.5, 11.0 * rng.uniform() - 0.5);
                let inside = tris
                    .iter()
                    .any(|t| Region2::polygon(t).contains(p) != Inside::Out);
                if r.boundary_distance(p) > 1e-4 {
                    assert_eq!(r.contains(p) == Inside::In, inside, "{p:?} {tris:?}");
                }
            }
        }
    }
}
