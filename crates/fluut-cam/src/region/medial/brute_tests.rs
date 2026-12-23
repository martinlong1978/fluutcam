// SPDX-License-Identifier: MIT OR Apache-2.0

//! The axis of many random shapes, checked against brute-force distances,
//! and the shapes that went wrong once.
//!
//! `many_random_shapes` is the long run. It takes its settings from the
//! environment: `MEDIAL_CASES`, `MEDIAL_SEED` (the number of the first
//! case), `MEDIAL_KIND` (one kind only), `MEDIAL_THREADS` and `MEDIAL_SHOW`
//! (how many failures to shrink and print).

use super::tests::{close, pt, region_of, simple};
use super::*;
use std::f64::consts::PI;

/// Loops as `(x, y, bulge)`, the first one the outline.
type Shape = Vec<Vec<(f64, f64, f64)>>;

/// SplitMix64: a case is its number, so that a failure can be found again.
pub(super) struct Rnd(pub(super) u64);

impl Rnd {
    fn unit(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.unit()
    }

    fn below(&mut self, n: usize) -> usize {
        (self.unit() * n as f64) as usize
    }
}

/// How far the disc of the nearest axis point misses `q`: at most 0 when
/// a disc holds it. `segs` are chords of the axis with the radii at the
/// ends.
fn uncovered(segs: &[(Point2, f64, Point2, f64)], q: Point2) -> f64 {
    let mut best = f64::INFINITY;
    for &(a, ra, b, rb) in segs {
        let len = a.distance(b);
        let mut at = |t: f64| {
            let t = t.clamp(0.0, 1.0);
            let c = a + (b - a) * t;
            best = best.min(c.distance(q) - (ra + (rb - ra) * t));
        };
        if len == 0.0 {
            at(0.0);
            continue;
        }
        // |q − c(t)| − ρ(t) is convex in t: its minimum in closed form.
        let d = (b - a) * (1.0 / len);
        let along = (q - a).dot(d);
        let off = (q - a).perp_dot(d).abs();
        let k = ((rb - ra) / len).clamp(-1.0, 1.0);
        let w = (1.0 - k * k).sqrt();
        if w > 1e-12 {
            at((along + off * k / w) / len);
        }
        at(0.0);
        at(1.0);
    }
    best
}

/// Distance to the boundary from every segment, negative outside.
fn clearance(r: &Region2, p: Point2) -> f64 {
    let d = r.boundary_distance(p);
    if r.contains(p) == crate::region::Inside::Out {
        -d
    } else {
        d
    }
}

/// Checks an axis against brute-force distances: the clearance along every
/// edge, the number of cycles, and that the discs cover the region.
pub(super) fn audit(r: &Region2, m: &MedialAxis, rnd: &mut Rnd) -> Result<(), String> {
    let (lo, hi) = r.bbox();
    let scale = (hi.x() - lo.x()).max(hi.y() - lo.y()).max(1.0);
    let eps = 2.0 * DETAIL * scale;
    for (i, n) in m.nodes.iter().enumerate() {
        let d = clearance(r, n.p);
        if !close(d, n.radius, eps) {
            return Err(format!("clearance: node {i} {n:?}, really {d}"));
        }
    }
    let mut segs = Vec::new();
    for n in &m.nodes {
        segs.push((n.p, n.radius, n.p, n.radius));
    }
    for (k, e) in m.edges.iter().enumerate() {
        for j in 0..=16 {
            let u = e.u0 + (e.u1 - e.u0) * j as f64 / 16.0;
            let (p, rho) = m.eval(e, u);
            let d = clearance(r, p);
            if !close(d, rho, eps) {
                return Err(format!(
                    "clearance: edge {k} {e:?} at {u}: {p:?} has {rho}, really {d}"
                ));
            }
        }
        let us = m.sample(e, 1e-5 * scale, 1.0);
        for w in us.windows(2) {
            let (a, b) = (m.eval(e, w[0]), m.eval(e, w[1]));
            segs.push((a.0, a.1, b.0, b.1));
        }
    }
    let cover = |q: Point2| {
        let miss = uncovered(&segs, q);
        if miss > 3e-5 * scale {
            return Err(format!("cover: {q:?} is {miss} outside every disc"));
        }
        Ok(())
    };
    for _ in 0..60 {
        let q = pt(rnd.range(lo.x(), hi.x()), rnd.range(lo.y(), hi.y()));
        if r.contains(q) == crate::region::Inside::In {
            cover(q)?;
        }
    }
    for s in r.segs() {
        for _ in 0..4 {
            let f = rnd.unit();
            let n = left(seg_tangent(&s, f));
            let q = s.point_at(f) + n * (1e-4 * scale);
            if r.contains(q) == crate::region::Inside::In {
                cover(q)?;
            }
        }
    }
    let mut parent: Vec<usize> = (0..m.nodes.len()).collect();
    fn find(p: &[usize], mut i: usize) -> usize {
        while p[i] != i {
            i = p[i];
        }
        i
    }
    let mut comps = m.nodes.len() as i64;
    for e in &m.edges {
        let (a, b) = (find(&parent, e.a), find(&parent, e.b));
        if a != b {
            parent[a] = b;
            comps -= 1;
        }
    }
    let holes = r.loops.len() as i64 - 1;
    let cycles = m.edges.len() as i64 - m.nodes.len() as i64 + comps;
    if comps != 1 || cycles != holes {
        return Err(format!("structure: {comps} parts, {cycles} cycles"));
    }
    Ok(())
}

/// Points where two segments cross, from their lines and circles without
/// any tolerance.
fn crossings(s: &Seg2, t: &Seg2) -> Vec<Point2> {
    let on = |s: &Seg2, p: Point2| {
        let d = s.b - s.a;
        if s.is_line() {
            let f = (p - s.a).dot(d) / d.dot(d);
            (0.0..=1.0).contains(&f)
        } else {
            // An arc with a positive bulge lies on the right of its chord.
            d.perp_dot(p - s.a) * s.bulge <= 0.0
        }
    };
    let line_circle = |l: &Seg2, c: Point2, r: f64| {
        let d = l.b - l.a;
        let d = d * (1.0 / d.length());
        let m = l.a + d * (c - l.a).dot(d);
        let h2 = r * r - m.distance(c).powi(2);
        if h2 < 0.0 {
            return vec![];
        }
        let h = d * h2.sqrt();
        vec![m + h, m + h * -1.0]
    };
    let ps = match (s.arc(), t.arc()) {
        (None, None) => {
            let (d, e) = (s.b - s.a, t.b - t.a);
            let den = d.perp_dot(e);
            if den == 0.0 {
                vec![]
            } else {
                vec![s.a + d * ((t.a - s.a).perp_dot(e) / den)]
            }
        }
        (None, Some(g)) => line_circle(s, g.centre, g.radius),
        (Some(g), None) => line_circle(t, g.centre, g.radius),
        (Some(g), Some(k)) => {
            // Through the common chord.
            let w = k.centre - g.centre;
            let l = w.length();
            if l == 0.0 {
                vec![]
            } else {
                let x = 0.5 * (l + (g.radius - k.radius) * (g.radius + k.radius) / l);
                let m = g.centre + w * (x / l);
                let far = Seg2 {
                    a: m,
                    b: m + left(w * (1.0 / l)),
                    bulge: 0.0,
                };
                line_circle(&far, g.centre, g.radius)
            }
        }
    };
    ps.into_iter().filter(|&p| on(s, p) && on(t, p)).collect()
}

/// Whether `s` is a valid region: simple loops, the holes inside the
/// outline and all loops apart by about 1e-4 or more.
fn valid(s: &Shape) -> bool {
    let r = region_of(s.clone());
    let segs: Vec<(usize, Seg2)> = r
        .loops
        .iter()
        .enumerate()
        .flat_map(|(i, l)| l.segs().map(move |s| (i, s)))
        .collect();
    // The crossings of very flat arcs come out badly: take the chord.
    let flat: Vec<(Seg2, f64)> = segs
        .iter()
        .map(|(_, s)| {
            let height = 0.5 * s.bulge.abs() * s.a.distance(s.b);
            if s.bulge.abs() < 1e-4 {
                (Seg2 { bulge: 0.0, ..*s }, height)
            } else {
                (*s, 0.0)
            }
        })
        .collect();
    for (i, (a, ha)) in flat.iter().enumerate() {
        for (b, hb) in &flat[i + 1..] {
            let ends = [a.a, a.b]
                .into_iter()
                .filter(|&p| p == b.a || p == b.b)
                .collect::<Vec<_>>();
            let near = 1e-8 + 2.0 * (ha + hb);
            if crossings(a, b)
                .iter()
                .any(|p| !ends.iter().any(|e| e.distance(*p) < near))
            {
                return false;
            }
        }
    }
    if !simple(&r) {
        return false;
    }
    let one = |i: usize| Region2 {
        loops: vec![r.loops[i].clone()],
    };
    for i in 0..r.loops.len() {
        let ri = one(i);
        for (j, g) in &segs {
            if i == *j {
                continue;
            }
            for k in 0..64 {
                let q = g.point_at(k as f64 / 64.0);
                if ri.boundary_distance(q) < 1e-4 || ri.winding_inside(q) != (i == 0) {
                    return false;
                }
            }
        }
    }
    true
}

trait WindingInside {
    fn winding_inside(&self, q: Point2) -> bool;
}

impl WindingInside for Region2 {
    /// Whether `q` is inside the single loop, whatever its direction.
    fn winding_inside(&self, q: Point2) -> bool {
        let l = &self.loops[0];
        let l = if l.is_ccw() { l.clone() } else { l.reversed() };
        Region2 { loops: vec![l] }.contains(q) != crate::region::Inside::Out
    }
}

fn star_loop(rnd: &mut Rnd, n: usize, r0: f64, r1: f64, b: f64) -> Vec<(f64, f64, f64)> {
    (0..n)
        .map(|i| {
            let a = TAU * i as f64 / n as f64;
            let r = rnd.range(r0, r1);
            (r * libm::cos(a), r * libm::sin(a), rnd.range(-b, b))
        })
        .collect()
}

/// The shapes of `random_arc_shapes_with_holes`.
fn plain(rnd: &mut Rnd) -> Shape {
    let n = 4 + rnd.below(5);
    let outer = star_loop(rnd, n, 7.0, 10.0, 0.2);
    let n = 3 + rnd.below(4);
    let hx = rnd.range(-1.0, 1.0);
    let hole = star_loop(rnd, n, 1.0, 2.5, 0.3)
        .into_iter()
        .map(|(x, y, b)| (x + hx, y + 0.5 * hx, b))
        .collect();
    vec![outer, hole]
}

fn moved(l: Vec<(f64, f64, f64)>, dx: f64, dy: f64) -> Vec<(f64, f64, f64)> {
    l.into_iter().map(|(x, y, b)| (x + dx, y + dy, b)).collect()
}

fn round_hole(x: f64, y: f64, r: f64) -> Vec<(f64, f64, f64)> {
    vec![(x - r, y, 1.0), (x + r, y, 1.0)]
}

/// Whole-number radii and a few bulges: equal distances everywhere.
fn even(rnd: &mut Rnd) -> Shape {
    let snap = |rnd: &mut Rnd, n: usize, r0: f64, step: f64, k: usize| {
        let bs = [0.0, 0.0, 0.1, -0.1, 0.2, -0.2];
        (0..n)
            .map(|i| {
                let a = TAU * i as f64 / n as f64;
                let r = r0 + step * rnd.below(k) as f64;
                (r * libm::cos(a), r * libm::sin(a), bs[rnd.below(6)])
            })
            .collect::<Vec<_>>()
    };
    let n = [4, 6, 8, 12][rnd.below(4)];
    let mut s = vec![snap(rnd, n, 8.0, 1.0, 3)];
    match rnd.below(4) {
        0 => {}
        1 => s.push(round_hole(rnd.below(3) as f64, 0.0, 2.0)),
        _ => {
            let n = [3, 4, 6][rnd.below(3)];
            let h = snap(rnd, n, 1.0, 0.5, 4);
            s.push(moved(h, rnd.below(3) as f64, rnd.below(2) as f64));
        }
    }
    s
}

/// A rectangle whose corners are rounded by tangent arcs, some so large
/// that no line is left between them, with round holes.
fn rounded(rnd: &mut Rnd) -> Shape {
    let b = libm::tan(PI / 8.0);
    let (w, h) = (rnd.range(12.0, 24.0).round(), rnd.range(8.0, 16.0).round());
    let half = 0.5 * w.min(h);
    let mut l: Vec<(f64, f64, f64)> = Vec::new();
    let mut push = |x: f64, y: f64, b: f64| {
        if let Some(q) = l.last_mut()
            && q.0 == x
            && q.1 == y
        {
            q.2 = b;
        } else {
            l.push((x, y, b));
        }
    };
    let mut r = [0.0; 4];
    for q in &mut r {
        *q = match rnd.below(4) {
            0 => half,
            1 => 1.0 + rnd.below(3) as f64,
            2 => rnd.range(0.01, half),
            _ => 0.0,
        };
    }
    push(r[0], 0.0, 0.0);
    push(w - r[1], 0.0, b);
    push(w, r[1], 0.0);
    push(w, h - r[2], b);
    push(w - r[2], h, 0.0);
    push(r[3], h, b);
    push(0.0, h - r[3], 0.0);
    push(0.0, r[0], b);
    for q in 0..l.len() {
        let (a, c) = (l[q], l[(q + 1) % l.len()]);
        // A corner with radius 0.
        if a.2 != 0.0 && a.0 != c.0 && a.1 != c.1 {
            continue;
        }
        l[q].2 = 0.0;
    }
    let first = l[0];
    if l.last().is_some_and(|q| q.0 == first.0 && q.1 == first.1) {
        l.pop();
    }
    let mut s = vec![l];
    for _ in 0..rnd.below(3) {
        let r = rnd.range(0.5, 2.0);
        s.push(round_hole(
            rnd.range(2.0, w - 2.0),
            rnd.range(2.0, h - 2.0),
            r,
        ));
    }
    s
}

/// Two to four holes, some a hair apart.
fn holes(rnd: &mut Rnd) -> Shape {
    let n = 4 + rnd.below(5);
    let mut s = vec![star_loop(rnd, n, 9.0, 12.0, 0.2)];
    let r = rnd.range(0.5, 2.0);
    let (x, y) = (rnd.range(-2.0, 2.0), rnd.range(-2.0, 2.0));
    s.push(round_hole(x, y, r));
    let r2 = rnd.range(0.5, 2.0);
    let gap = libm::exp(rnd.range(-8.0, 1.0));
    let d = dir(rnd.range(0.0, TAU)) * (r + r2 + gap);
    s.push(round_hole(x + d.x(), y + d.y(), r2));
    for _ in 0..rnd.below(3) {
        let n = 3 + rnd.below(4);
        let h = star_loop(rnd, n, 0.5, 1.5, 0.3);
        s.push(moved(h, rnd.range(-5.0, 5.0), rnd.range(-5.0, 5.0)));
    }
    s
}

/// [`plain`] with very short edges at some corners.
fn short(rnd: &mut Rnd) -> Shape {
    let mut s = plain(rnd);
    for l in &mut s {
        let mut out = Vec::new();
        for &(x, y, b) in l.iter() {
            if rnd.below(3) == 0 {
                let e = libm::exp(rnd.range(-14.0, -1.0));
                let d = dir(rnd.range(0.0, TAU)) * e;
                out.push((x + d.x(), y + d.y(), rnd.range(-0.3, 0.3)));
            }
            out.push((x, y, b));
        }
        *l = out;
    }
    s
}

/// A slot along a circle: concentric arcs with round or square ends, and
/// maybe a hole on its middle line.
fn sector(rnd: &mut Rnd) -> Shape {
    let (r0, r1) = (rnd.range(3.0, 8.0).round(), rnd.range(9.0, 14.0).round());
    let sweep = rnd.range(0.4, 5.5);
    let b = libm::tan(sweep / 4.0);
    let (a, c) = (dir(0.0), dir(sweep));
    let end = [0.0, 1.0, 0.5, -0.3][rnd.below(4)];
    let mut s = vec![vec![
        (a.x() * r1, a.y() * r1, b),
        (c.x() * r1, c.y() * r1, end),
        (c.x() * r0, c.y() * r0, -b),
        (a.x() * r0, a.y() * r0, end),
    ]];
    if rnd.below(2) == 0 {
        let m = dir(rnd.range(0.1, 0.9) * sweep) * (0.5 * (r0 + r1));
        s.push(round_hole(m.x(), m.y(), rnd.range(0.1, 0.45) * (r1 - r0)));
    }
    s
}

/// The other kinds turned, moved and scaled, with every number off by a
/// tiny amount or rounded as in a drawing file: joints that are nearly
/// tangent, distances that are nearly equal.
fn nudged(rnd: &mut Rnd) -> Shape {
    let make: [fn(&mut Rnd) -> Shape; 4] = [even, rounded, holes, sector];
    let s = make[rnd.below(4)](rnd);
    let turn = [0.0, 0.5 * PI, 0.3, 1.0][rnd.below(4)];
    let (sn, cs) = libm::sincos(turn);
    let f = [1.0, 0.1, 10.0][rnd.below(3)];
    let (dx, dy) = (rnd.range(-500.0, 500.0), rnd.range(-500.0, 500.0));
    let e = f * libm::exp(rnd.range(-30.0, -5.0));
    let round = [0.0, 1e3, 1e4, 1e6][rnd.below(4)];
    let mut off = |x: f64, e: f64| {
        if round > 0.0 {
            (x * round).round() / round
        } else {
            x + rnd.range(-e, e)
        }
    };
    s.into_iter()
        .map(|l| {
            l.into_iter()
                .map(|(x, y, b)| {
                    (
                        off(f * (x * cs - y * sn) + dx, e),
                        off(f * (x * sn + y * cs) + dy, e),
                        if b == 0.0 { 0.0 } else { off(b, e / f) },
                    )
                })
                .collect()
        })
        .collect()
}

fn run_case(s: &Shape) -> Result<(), String> {
    let r = region_of(s.clone());
    let got = std::panic::catch_unwind(|| {
        let m = medial_axis(&r).map_err(|e| format!("error: {e}"))?;
        audit(&r, &m, &mut Rnd(1))
    });
    got.unwrap_or_else(|_| Err("panic".into()))
}

/// A smaller shape that still fails: corners dropped, bulges set to 0,
/// numbers rounded.
fn shrink(s: &Shape) -> Shape {
    let bad = |s: &Shape| valid(s) && run_case(s).is_err();
    let mut s = s.clone();
    loop {
        let mut smaller = None;
        'find: {
            for l in 1..s.len() {
                let mut t = s.clone();
                t.remove(l);
                if bad(&t) {
                    smaller = Some(t);
                    break 'find;
                }
            }
            for l in 0..s.len() {
                for i in 0..s[l].len() {
                    if s[l].len() > 3 {
                        let mut t = s.clone();
                        t[l].remove(i);
                        if bad(&t) {
                            smaller = Some(t);
                            break 'find;
                        }
                    }
                    if s[l][i].2 != 0.0 {
                        let mut t = s.clone();
                        t[l][i].2 = 0.0;
                        if bad(&t) {
                            smaller = Some(t);
                            break 'find;
                        }
                    }
                }
            }
            for l in 0..s.len() {
                for i in 0..s[l].len() {
                    for m in [1.0, 10.0, 100.0, 1e3, 1e4, 1e6] {
                        let v = s[l][i];
                        let f = |x: f64| (x * m).round() / m;
                        for w in [
                            (f(v.0), f(v.1), f(v.2)),
                            (f(v.0), f(v.1), v.2),
                            (f(v.0), v.1, v.2),
                            (v.0, f(v.1), v.2),
                            (v.0, v.1, f(v.2)),
                        ] {
                            let digits = |x: f64| format!("{x}").len();
                            let size = |v: (f64, f64, f64)| digits(v.0) + digits(v.1) + digits(v.2);
                            if size(w) < size(v) {
                                let mut t = s.clone();
                                t[l][i] = w;
                                if bad(&t) {
                                    smaller = Some(t);
                                    break 'find;
                                }
                            }
                        }
                    }
                }
            }
        }
        match smaller {
            Some(t) => s = t,
            None => return s,
        }
    }
}

/// A generator of random shapes.
type Make = fn(&mut Rnd) -> Shape;

/// The generators by name.
const KINDS: [(&str, Make); 7] = [
    ("plain", plain),
    ("even", even),
    ("rounded", rounded),
    ("holes", holes),
    ("short", short),
    ("sector", sector),
    ("nudged", nudged),
];

/// The random shape number `i` of a kind, if it is valid.
fn case(make: Make, i: u64) -> Option<Shape> {
    let s = make(&mut Rnd(i.wrapping_mul(0x2545_f491_4f6c_dd1d)));
    valid(&s).then_some(s)
}

#[test]
fn some_random_shapes_of_each_kind() {
    for (name, make) in KINDS {
        let shapes: Vec<Shape> = (0..24).filter_map(|i| case(make, i)).collect();
        assert!(shapes.len() >= 8, "{name}: {} valid", shapes.len());
        for s in shapes {
            if let Err(e) = run_case(&s) {
                panic!("{name}: {e}\n{s:?}");
            }
        }
    }
}

/// Shapes that gave a wrong or incomplete axis at some time, shrunk.
#[test]
fn shapes_that_went_wrong_once() {
    const B: f64 = 0.41421356;
    let shapes: Vec<(&str, Shape)> = vec![
        (
            "an almost straight arc",
            vec![vec![(8.0, 0.0, 0.2), (0.0, 9.0, -1e-6), (0.0, -8.0, -0.18)]],
        ),
        (
            "a foot exit just after a branch vertex",
            vec![
                vec![
                    (-5.656854, 5.656854, -0.2),
                    (-9.0, 0.0, 0.0),
                    (-7.071068, -7.071068, 0.0),
                    (7.0, -7.0, 0.0),
                ],
                vec![
                    (-2.0, 0.0, 0.1),
                    (-1.0, -1.732050807568877, 0.0),
                    (1.0, -2.0, 0.0),
                ],
            ],
        ),
        (
            "a seed at the centre of a round end",
            vec![vec![
                (9.0, 0.0, 0.2),
                (7.0, 5.0, 1.0),
                (4.1, 2.8211361965461847, 0.0),
                (5.0, 0.0, 0.0),
            ]],
        ),
        (
            "a seed beside the centre of a rounded corner",
            vec![vec![
                (-488.1427125455487, -88.8786, 0.0),
                (-487.0, -88.8786, 0.0),
                (-487.0, -88.0, 0.0),
                (-487.19, -87.37856856097925, 0.0),
                (-488.253861313636, -87.37856858530168, 0.4),
                (-488.8927125450178, -88.12856858291141, 0.41421354940507976),
            ]],
        ),
        (
            "two half circles that are not quite one circle",
            vec![
                vec![
                    (142.0, -456.0, 0.0),
                    (130.0, -461.0, -0.1),
                    (130.0, -473.0, 0.0),
                    (142.0, -477.0, 0.0),
                ],
                vec![
                    (139.0, -468.4, 0.9999999636673889),
                    (140.0, -468.4, 1.0000000132630644),
                ],
            ],
        ),
        (
            "two vertices a rounding error apart",
            vec![
                vec![
                    (161.693632, -491.0, 0.0),
                    (157.693632, -492.432882, 0.0),
                    (153.0, -499.0, 0.0),
                    (157.0, -507.0, 0.0),
                    (166.0, -506.0, 0.0),
                    (171.0, -499.0, 0.0),
                    (165.693632, -492.432882, 0.0),
                ],
                vec![
                    (161.693632, -501.0, 1.0),
                    (161.693632, -497.0, 1.0000000187926845),
                ],
            ],
        ),
        (
            "an arc as wide as the shape",
            vec![vec![
                (60.0, 399.8, 0.0),
                (125.0, 420.0, 0.0),
                (171.0, 508.0, 0.0),
                (132.0, 569.0, 0.0),
                (36.1492, 539.0, 0.41421356365661366),
                (-10.037952242483053, 451.441969, 0.0),
                (-4.56, 433.7396596946261, 0.4),
            ]],
        ),
        (
            "round corners from a drawing with rounded numbers",
            vec![vec![
                (228.143, -270.46, 0.0),
                (232.465, -263.728, 0.0),
                (232.0, -260.0, 0.0),
                (219.0, -259.0, 0.0),
                (220.871, -266.979, 0.0),
                (226.761, -270.761, 0.414),
            ]],
        ),
        (
            "a very short edge beside a flat arc",
            vec![vec![
                (-7.0, 5.0, -0.0004),
                (-5.878306, -4.270839, 0.0),
                (-5.878302, -4.270836, 0.0),
                (2.0, -7.0, 0.0),
            ]],
        ),
        (
            "a short edge beside a very flat arc",
            vec![vec![
                (-2.0, 8.0, -1e-5),
                (-8.109, 3.905, 0.0),
                (-8.11, 3.905, 0.0),
                (5.0, -6.0, 0.0),
            ]],
        ),
        (
            "a square with one round corner to its middle",
            vec![vec![
                (0.0, 0.0, 0.0),
                (10.0, 0.0, 0.0),
                (10.0, 5.0, B),
                (5.0, 10.0, 0.0),
                (0.0, 10.0, 0.0),
            ]],
        ),
        (
            "the tip of a slit whose sides cross without its end",
            vec![
                vec![
                    (10.0, 0.0, 0.0),
                    (0.0, 9.0, 0.0),
                    (-9.0, 0.0, 0.0),
                    (0.0, -9.0, 0.0),
                ],
                vec![
                    (0.62, 1.825, -0.2823),
                    (-1.7067, 0.310489, 0.0),
                    (-1.7067, 0.31048867200265123, -0.248),
                    (0.62, -0.84, 0.0),
                ],
            ],
        ),
        (
            "four edges about one vertex, a little beside each other",
            vec![vec![
                (-224.13856325927475, 182.03336273651453, 0.0),
                (-224.1591404004316, 182.48336273903436, 0.0),
                (-224.53856327353623, 182.72618305128267, 0.0),
                (-224.93856326683877, 182.93336272018604, 0.0),
                (-225.4, 183.0, 0.0),
                (-226.0, 181.6, 0.0),
                (-225.0, 181.0, 0.0),
                (-224.15914040688656, 181.58336272551242, 0.0),
            ]],
        ),
        (
            "an edge that passes just beside the centre of a round corner",
            vec![vec![
                (435.0, -33.0, 0.0),
                (435.0, -32.0, 0.0),
                (434.0, -32.008, 0.0),
                (433.800876, -32.007998, 0.414214),
                (433.15087635265724, -32.658, 0.0),
                (433.0, -33.31, 0.0),
                (433.8009, -33.307997794123395, 0.4),
            ]],
        ),
        (
            "a round corner whose centre is as far from two sides",
            vec![vec![
                (434.451, -32.7, 0.0),
                (434.45, -32.2, 0.0),
                (434.0, -32.007997793704796, 0.0),
                (433.8008763529167, -32.0079977955358, 0.4142135553445867),
                (433.15087635265724, -32.657997794109306, 0.0),
                (433.15, -33.3079977939229, 0.0),
                (433.80087635411724, -33.307997794123395, 0.4),
            ]],
        ),
        (
            "a circle drawn as four arcs with rounded numbers",
            vec![vec![
                (350.45, 180.315, 0.4142),
                (357.95, 187.815, 0.4142),
                (350.45, 195.315, 0.414214),
                (342.95, 187.815, 0.414214),
            ]],
        ),
        (
            "a hole of two half circles, a joint of it at a vertex",
            vec![
                vec![
                    (-56.250197, -293.99144, 0.0),
                    (-58.05236957098912, -289.315159, 0.0),
                    (-71.0, -291.0, 0.0),
                    (-62.0, -305.0, 0.0),
                    (-55.09716752997774, -298.868524, 0.0),
                ],
                vec![
                    (-65.80356170787492, -296.946642, 0.9999999508855408),
                    (-61.98221580842654, -295.76456113921495, 1.0000000329960892),
                ],
            ],
        ),
    ];
    for (name, s) in &shapes {
        assert!(valid(s), "{name}: not valid");
        if let Err(e) = run_case(s) {
            panic!("{name}: {e}");
        }
    }
}

/// The number of a case, what is wrong, and its shape.
type Failure = (u64, String, Shape);

/// `MEDIAL_CASES` random shapes of each kind from `MEDIAL_SEED` on.
#[test]
#[ignore = "long: run with --release"]
fn many_random_shapes() {
    let env = |k: &str, d: u64| {
        std::env::var(k)
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(d)
    };
    let (cases, seed, threads) = (
        env("MEDIAL_CASES", 5000),
        env("MEDIAL_SEED", 0),
        env("MEDIAL_THREADS", 4),
    );
    std::panic::set_hook(Box::new(|_| {}));
    let mut total = 0;
    let only = std::env::var("MEDIAL_KIND").ok();
    for (name, make) in KINDS {
        if only.as_deref().is_some_and(|k| k != name) {
            continue;
        }
        let found: Vec<(usize, Vec<Failure>)> = std::thread::scope(|sc| {
            let hs: Vec<_> = (0..threads)
                .map(|t| {
                    sc.spawn(move || {
                        let mut ran = 0;
                        let mut bad = Vec::new();
                        for i in (seed..seed + cases).filter(|i| i % threads == t) {
                            let Some(s) = case(make, i) else {
                                continue;
                            };
                            ran += 1;
                            if let Err(e) = run_case(&s) {
                                bad.push((i, e, s));
                            }
                        }
                        (ran, bad)
                    })
                })
                .collect();
            hs.into_iter().map(|h| h.join().unwrap()).collect()
        });
        let ran: usize = found.iter().map(|f| f.0).sum();
        let mut bad: Vec<_> = found.into_iter().flat_map(|f| f.1).collect();
        bad.sort_by_key(|b| b.0);
        println!("{name}: {ran} shapes, {} wrong", bad.len());
        for (i, e, s) in bad.iter().take(env("MEDIAL_SHOW", 5) as usize) {
            println!("case {i}: {e}");
            let t = shrink(s);
            println!("  {t:?}\n  {:?}", run_case(&t));
        }
        total += bad.len();
    }
    let _ = std::panic::take_hook();
    assert_eq!(total, 0, "wrong axes");
}
