// SPDX-License-Identifier: MIT OR Apache-2.0

//! Face trims in parameter space (spike version of D03 §3.1).
//!
//! The corpus has no p-curves (S1), so each loop is projected onto the
//! surface: edge points are tessellated, projected (closest point for the
//! first, then Gauss–Newton along the loop), unwrapped across seams and
//! filled in at poles. Points are classified even–odd with a ray along one
//! parameter direction ("b"); the other ("a") may be periodic.

use fluut_geom::{Curve3, Interval, Point3, Surface, Tol, UvBox, Vec3};
use fluut_topo::BrepBody;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

#[derive(Debug, Clone, PartialEq)]
pub enum TrimError {
    /// Loops wrap around both parameter directions (a full torus).
    WrapsBothWays,
    /// An odd number of loops wrap around the surface, but it has no pole
    /// on that side to close them.
    NoPole,
    /// The face has no loops and the surface is unbounded.
    Unbounded,
}

/// A face's trim loops as closed polylines in parameter space.
#[derive(Debug, Clone)]
pub struct Trim {
    /// Polylines in (a, b) coordinates; the last point closes the loop (one
    /// period away from the first if the loop wraps).
    loops: Vec<Vec<[f64; 2]>>,
    /// `(a, b) = (v, u)` instead of `(u, v)`.
    swap: bool,
    period_a: Option<f64>,
    period_b: Option<f64>,
    /// Lowest `b` on the loops, the start of the window `b` is wrapped into.
    b_lo: f64,
    /// Points above every loop (towards +b) are inside.
    top_inside: bool,
    /// No loops: the whole surface.
    all: bool,
    uv: UvBox,
    /// Runs of [`CHUNK`] segments with their range of `a`, so that
    /// [`Trim::contains`] skips the runs a vertical line cannot cross.
    chunks: Vec<Chunk>,
    /// How far the polylines may be from the edges.
    chord: f64,
    /// The edges in loop order, to decide exactly beside the polylines.
    /// Empty where the polylines are exact: straight edges of a plane.
    edges: Vec<TrimEdge>,
}

/// An edge of a face, as its loop runs along it.
#[derive(Debug, Clone)]
struct TrimEdge {
    curve: Curve3,
    range: Interval,
    /// +1 where the face is to the left of the curve's own direction, seen
    /// against `Su × Sv`; −1 where it is to the right.
    left: f64,
    forward: bool,
}

/// The edges of face `f`, or none if its polylines are exact.
fn trim_edges(body: &BrepBody, f: u32) -> Vec<TrimEdge> {
    let face = &body.faces[f as usize];
    let sense = if face.same_sense { 1.0 } else { -1.0 };
    let edges: Vec<TrimEdge> = face
        .loops
        .iter()
        .flat_map(|&l| &body.loops[l as usize].coedges)
        .filter_map(|&c| {
            let ce = &body.coedges[c as usize];
            let e = &body.edges[ce.edge as usize];
            Some(TrimEdge {
                curve: body.curves[e.curve? as usize].clone(),
                range: e.range,
                left: if ce.forward { sense } else { -sense },
                forward: ce.forward,
            })
        })
        .collect();
    let flat = matches!(body.surfaces[face.surface as usize], Surface::Plane { .. });
    if flat && edges.iter().all(|e| matches!(e.curve, Curve3::Line { .. })) {
        return Vec::new();
    }
    edges
}

/// Segments per [`Chunk`].
const CHUNK: usize = 16;

/// Segments `start..end` of loop `l`, which lie within `lo..=hi` in `a` and
/// `b_lo..=b_hi` in `b`.
#[derive(Debug, Clone, Copy)]
struct Chunk {
    l: usize,
    start: usize,
    end: usize,
    lo: f64,
    hi: f64,
    b_lo: f64,
    b_hi: f64,
}

fn chunks(loops: &[Vec<[f64; 2]>]) -> Vec<Chunk> {
    let mut out = Vec::new();
    for (l, pts) in loops.iter().enumerate() {
        let n = pts.len().saturating_sub(1);
        let mut start = 0;
        while start < n {
            let end = (start + CHUNK).min(n);
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            let (mut b_lo, mut b_hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for p in &pts[start..=end] {
                lo = lo.min(p[0]);
                hi = hi.max(p[0]);
                b_lo = b_lo.min(p[1]);
                b_hi = b_hi.max(p[1]);
            }
            out.push(Chunk {
                l,
                start,
                end,
                lo,
                hi,
                b_lo,
                b_hi,
            });
            start = end;
        }
    }
    out
}

/// Whether the segment from `p` to `q` meets the box `a × b`.
fn segment_meets(p: [f64; 2], q: [f64; 2], a: Interval, b: Interval) -> bool {
    if p[0].max(q[0]) < a.lo
        || p[0].min(q[0]) > a.hi
        || p[1].max(q[1]) < b.lo
        || p[1].min(q[1]) > b.hi
    {
        return false;
    }
    // All four corners on one side of the segment's line: they miss.
    let (da, db) = (q[0] - p[0], q[1] - p[1]);
    let side = |x: f64, y: f64| da * (y - p[1]) - db * (x - p[0]);
    let s = [
        side(a.lo, b.lo),
        side(a.hi, b.lo),
        side(a.lo, b.hi),
        side(a.hi, b.hi),
    ];
    !(s.iter().all(|&x| x > 0.0) || s.iter().all(|&x| x < 0.0))
}

/// Twice the signed area of a closed loop.
fn signed_area(l: &[[f64; 2]]) -> f64 {
    let n = l.len();
    (0..n)
        .map(|i| {
            let (p, q) = (l[i], l[(i + 1) % n]);
            (p[0] - l[0][0]) * (q[1] - l[0][1]) - (p[1] - l[0][1]) * (q[0] - l[0][0])
        })
        .sum()
}

/// The closed loop `l` cut to where `side` is not negative; `cross` gives
/// the point a fraction of the way from one point to the next. Where the
/// loop leaves and comes back, the ends are joined along the cut, so the
/// windings of several loops still sum to what they did inside it.
pub(crate) fn clip_loop<T: Copy>(
    l: &[T],
    side: impl Fn(&T) -> f64,
    cross: impl Fn(&T, &T, f64) -> T,
) -> Vec<T> {
    let mut out = Vec::with_capacity(l.len() + 2);
    let Some(last) = l.last() else {
        return out;
    };
    let (mut p, mut sp) = (last, side(last));
    for q in l {
        let sq = side(q);
        if (sp < 0.0) != (sq < 0.0) {
            // From the inside out either way, so that two loops that share
            // the segment are cut at the same point.
            let c = if sp < 0.0 {
                cross(q, p, sq / (sq - sp))
            } else {
                cross(p, q, sp / (sp - sq))
            };
            out.push(c);
        }
        if sq >= 0.0 {
            out.push(*q);
        }
        (p, sp) = (q, sq);
    }
    out
}

/// Whether a parameter is free at a singular point (a pole or apex).
#[derive(Copy, Clone, PartialEq)]
enum Free {
    None,
    U,
    V,
}

/// Parameter box for closest-point projection.
fn search_box(s: &Surface, pts: &[Point3]) -> UvBox {
    let iv = |lo, hi| Interval { lo, hi };
    let big = iv(-1e7, 1e7);
    let turn = iv(0.0, TAU);
    match s {
        Surface::Plane { .. } => UvBox::new(big, big),
        Surface::Cylinder { .. } | Surface::Cone { .. } => UvBox::new(turn, big),
        Surface::Sphere { .. } => UvBox::new(turn, iv(-FRAC_PI_2, FRAC_PI_2)),
        Surface::Torus { .. } => UvBox::new(turn, turn),
        Surface::BSpline(b) => b.domain(),
        Surface::Revolution { profile, .. } => {
            UvBox::new(turn, profile.natural_range().unwrap_or(big))
        }
        Surface::Extrusion { profile, .. } => {
            let r = profile.natural_range();
            let p0 = profile.eval(r.map_or(0.0, |r| r.lo));
            let l = pts.iter().map(|p| p.distance(p0)).fold(1.0, f64::max) * 2.0;
            UvBox::new(r.unwrap_or(big), iv(-l, l))
        }
        Surface::Offset { basis, .. } => search_box(basis, pts),
    }
}

/// `(u, v)` moved to the side of the domain of `s` where it is beyond it. A
/// B-spline stays at its end point there, so a search that steps over the end
/// thinks it has arrived, and the trim would get a band of no width in space.
/// A search beside the pole of a sphere can step over it: the same point then
/// has a latitude beyond a quarter turn, and the loop ran round the sphere on
/// the wrong side.
fn into_domain(s: &Surface, (u, v): (f64, f64)) -> (f64, f64) {
    if matches!(s, Surface::Sphere { .. }) {
        let v = v - TAU * (v / TAU).round();
        return if v.abs() > FRAC_PI_2 {
            (u + PI, PI.copysign(v) - v)
        } else {
            (u, v)
        };
    }
    let (pu, pv) = s.periodicity();
    let (iu, iv) = match s {
        Surface::BSpline(b) => (Some(b.domain().u), Some(b.domain().v)),
        Surface::Extrusion { profile, .. } => (profile.natural_range(), None),
        Surface::Revolution { profile, .. } => (None, profile.natural_range()),
        _ => (None, None),
    };
    let into = |x: f64, i: Option<Interval>, period: Option<f64>| match (i, period) {
        (Some(i), None) => x.clamp(i.lo, i.hi),
        _ => x,
    };
    (into(u, iu, pu), into(v, iv, pv))
}

/// Gauss–Newton projection of `p` from `start`; `None` if it does not
/// converge to within `tol` of the closest point condition.
fn project_from(s: &Surface, p: Point3, start: (f64, f64), tol: f64) -> Option<(f64, f64)> {
    let (mut u, mut v) = start;
    for _ in 0..12 {
        let d = s.derivs(u, v);
        let r = p - d.p;
        let (a, b, c) = (d.su.dot(d.su), d.su.dot(d.sv), d.sv.dot(d.sv));
        let det = a * c - b * b;
        if det.is_nan() || det <= 1e-24 * (a * c).max(1e-300) {
            return None;
        }
        let (gu, gv) = (d.su.dot(r), d.sv.dot(r));
        let du = (c * gu - b * gv) / det;
        let dv = (a * gv - b * gu) / det;
        u += du;
        v += dv;
        if (d.su * du + d.sv * dv).length() < tol {
            let q = s.eval(u, v);
            let n = d.su.cross(d.sv);
            // At the closest point the residual is along the normal.
            let res = p - q;
            let tangential = res.length_squared() - sq(res.dot(n)) / n.length_squared();
            return (tangential.max(0.0).sqrt() < 10.0 * tol + 1e-9)
                .then(|| into_domain(s, (u, v)));
        }
    }
    None
}

/// Where to look for `p` on a swept surface, the nearest first. One parameter
/// follows from the other, which goes along the profile. A grid over both is
/// far too coarse for a thin tube.
fn swept_starts(s: &Surface, p: Point3, sbox: UvBox) -> Vec<(f64, f64)> {
    let (profile, range) = match s {
        Surface::Extrusion { profile, .. } => (profile, sbox.u),
        Surface::Revolution { profile, .. } => (profile, sbox.v),
        _ => return Vec::new(),
    };
    let start = |t: f64| match s {
        Surface::Extrusion { dir, .. } => (t, (p - profile.eval(t)).dot(dir.get())),
        Surface::Revolution {
            axis_origin, axis, ..
        } => {
            let out = |q: Point3| {
                let w = q - *axis_origin;
                w - axis.get() * w.dot(axis.get())
            };
            let (from, to) = (out(profile.eval(t)), out(p));
            let turn = libm::atan2(axis.get().dot(from.cross(to)), from.dot(to));
            (turn, t)
        }
        _ => unreachable!("not swept"),
    };
    let mut at: Vec<((f64, f64), f64)> = Vec::new();
    for w in profile.breaks(range).windows(2) {
        for i in 0..=16 {
            let st = start(w[0] + (w[1] - w[0]) * f64::from(i) / 16.0);
            at.push((st, s.eval(st.0, st.1).distance(p)));
        }
    }
    let mut lows: Vec<((f64, f64), f64)> = (0..at.len())
        .filter(|&i| {
            (i == 0 || at[i].1 <= at[i - 1].1) && (i + 1 == at.len() || at[i].1 <= at[i + 1].1)
        })
        .map(|i| at[i])
        .collect();
    lows.sort_by(|a, b| a.1.total_cmp(&b.1));
    lows.into_iter().map(|x| x.0).collect()
}

/// The parameters of edge point `p` on `s`, from those of the point before
/// it if there is one. `off` is how far that point was from the surface.
fn project(
    s: &Surface,
    p: Point3,
    prev: Option<(f64, f64)>,
    off: f64,
    sbox: UvBox,
    chord: f64,
) -> (f64, f64) {
    let gtol = Tol::for_machining(1e-7, 1e-4);
    let ptol = 1e-3 * chord.max(1e-6);
    let miss = |(u, v): (f64, f64)| s.eval(u, v).distance(p);
    // An edge lies on its surface, or all of it is about as far off in a
    // loose model: farther off than this, the search most likely stopped at
    // another nearest point (#153).
    let far = 10.0 * chord + 2.0 * off;
    let mut best: Option<(f64, f64)> = None;
    let take = |best: &mut Option<(f64, f64)>, r: (f64, f64)| {
        if best.is_none_or(|b| miss(r) < miss(b)) {
            *best = Some(r);
        }
        best.filter(|&b| miss(b) <= far)
    };
    if let Some(r) = prev.and_then(|st| project_from(s, p, st, ptol))
        && let Some(r) = take(&mut best, r)
    {
        return r;
    }
    let search = |best: &mut Option<(f64, f64)>, sbox: UvBox| {
        let c = s.closest(p, sbox, &gtol);
        let c = (c.u, c.v);
        if s.periodicity() != (None, None)
            && let Some(r) = project_from(s, p, c, ptol)
        {
            // The search can stop at the side of its box just across the
            // seam from the point.
            take(best, r);
        }
        take(best, c)
    };
    if let Some(r) = search(&mut best, sbox) {
        return r;
    }
    for start in swept_starts(s, p, sbox) {
        if let Some(r) = project_from(s, p, start, ptol)
            && let Some(r) = take(&mut best, r)
        {
            return r;
        }
    }
    if let Surface::BSpline(b) = s {
        // The cells nearest to the point first, each a quarter of the one
        // it is part of.
        let mut cells: Vec<(f64, UvBox)> = b
            .patches()
            .iter()
            .map(|(uv, bx)| (bx.distance(p), *uv))
            .collect();
        for _ in 0..200 {
            let Some(k) = (0..cells.len()).min_by(|&i, &j| cells[i].0.total_cmp(&cells[j].0))
            else {
                break;
            };
            let (near, uv) = cells.swap_remove(k);
            if best.is_some_and(|b| near >= miss(b) - far) {
                break;
            }
            if let Some(r) = search(&mut best, uv) {
                return r;
            }
            let Some(boxes) = b.cell_bounds(uv, 2) else {
                break;
            };
            let half = |r: Interval, i: usize| Interval {
                lo: r.at(i as f64 / 2.0),
                hi: r.at((i + 1) as f64 / 2.0),
            };
            cells.extend(boxes.iter().enumerate().map(|(k, bx)| {
                let part = UvBox::new(half(uv.u, k / 2), half(uv.v, k % 2));
                (bx.distance(p), part)
            }));
        }
    }
    best.unwrap_or_else(|| sbox.centre())
}

fn sq(x: f64) -> f64 {
    x * x
}

/// Which parameter is free at `(u, v)`: one whose derivative vanishes.
fn free_param(s: &Surface, u: f64, v: f64) -> Free {
    let d = s.derivs(u, v);
    let (lu, lv) = (d.su.length(), d.sv.length());
    let scale = lu.max(lv).max(1e-300);
    if lu < 1e-7 * scale {
        Free::U
    } else if lv < 1e-7 * scale {
        Free::V
    } else {
        Free::None
    }
}

/// Points of a loop in travel order, without repeated joints.
fn loop_points(body: &BrepBody, l: u32, chord: f64) -> Vec<Point3> {
    let mut out: Vec<Point3> = Vec::new();
    for &c in &body.loops[l as usize].coedges {
        let ce = &body.coedges[c as usize];
        let mut pts = body.edge_points(ce.edge, chord);
        if !ce.forward {
            pts.reverse();
        }
        for p in pts {
            if out.last().is_none_or(|q| q.distance(p) > 1e-9) {
                out.push(p);
            }
        }
    }
    if out.len() > 1 && out[0].distance(out[out.len() - 1]) <= 1e-9 {
        out.pop();
    }
    out
}

/// Unwraps coordinate `k` of `pts` (skipping points where it is free) so
/// that neighbours differ by less than half a period, and returns the
/// loop's drift (0 or a multiple of the period). A pole passage (free point
/// or a jump of more than a quarter period) is a free joint; if the loop
/// does not close, the points after the last free joint are shifted to
/// close it.
fn unwrap(pts: &mut [[f64; 2]], free: &[bool], k: usize, period: f64) -> f64 {
    let n = pts.len();
    let mut last: Option<f64> = None;
    let mut joint: Option<usize> = None;
    let mut after_free = false;
    for i in 0..n {
        if free[i] {
            after_free = true;
            continue;
        }
        if let Some(l) = last {
            let x = pts[i][k];
            let y = x + period * ((l - x) / period).round();
            pts[i][k] = y;
            if after_free || (y - l).abs() > period / 4.0 {
                joint = Some(i);
            }
        }
        after_free = false;
        last = Some(pts[i][k]);
    }
    let first = (0..n).find(|&i| !free[i]);
    let (Some(first), Some(l)) = (first, last) else {
        return 0.0;
    };
    if free[0] || free[n - 1] {
        // The closing joint passes a pole: it is free, so the loop closes.
        return 0.0;
    }
    let x = pts[first][k];
    let drift = period * ((l - x) / period).round();
    if drift != 0.0
        && let Some(j) = joint
    {
        for p in &mut pts[j..] {
            p[k] -= drift;
        }
        return 0.0;
    }
    drift
}

/// Puts right a loop that runs from one pole to the other and back, `uv`
/// with its `free` points and `out` with those filled in.
///
/// At a pole the turn is free, so [`unwrap`] cannot tell a lune from the
/// rest of the sphere, and takes the narrower. A whole sphere, whose loop
/// runs up and down its one seam, is a lune of no width that way: the face
/// was empty, and drops went through it (#153). The loop's direction
/// decides: the face lies on its left (on its right with `sense` −1). If
/// the loop goes round the wrong way, its second side is a turn further.
fn open_lune(uv: &mut [[f64; 2]], free: &[Free], out: &mut Vec<[f64; 2]>, per: f64, sense: f64) {
    let n = uv.len();
    let pole = |i: usize| free[i % n] == Free::U;
    // The sides: runs between poles, in travel order.
    let starts: Vec<usize> = (0..n).filter(|&i| pole(i) && !pole(i + 1)).collect();
    if starts.len() != 2 || signed_area(out) * sense > 1e-9 {
        return;
    }
    let second = starts[1] + 1;
    let mut side = Vec::new();
    for i in second..second + n {
        if pole(i) {
            break;
        }
        side.push(i % n);
    }
    let fill = |uv: &[[f64; 2]]| {
        let mut o = Vec::with_capacity(n + 4);
        for i in 0..n {
            if !pole(i) {
                o.push(uv[i]);
                continue;
            }
            let side = |step: usize| (1..n).map(|j| (i + step * j) % n).find(|&m| !pole(m));
            if let (Some(a), Some(b)) = (side(n - 1), side(1)) {
                o.push([uv[a][0], uv[i][1]]);
                o.push([uv[b][0], uv[i][1]]);
            }
        }
        o
    };
    for by in [per, -per] {
        let mut t = uv.to_vec();
        for &i in &side {
            t[i][0] += by;
        }
        let o = fill(&t);
        if signed_area(&o) * sense > 1e-9 {
            uv.copy_from_slice(&t);
            *out = o;
            return;
        }
    }
}

/// The parameter value of a pole of `s` at the high (`top`) or low end of
/// coordinate `k` (0 = u, 1 = v), if it has one there.
fn pole(s: &Surface, k: usize, top: bool) -> Option<f64> {
    match (s, k) {
        (Surface::Sphere { .. }, 1) => Some(if top { FRAC_PI_2 } else { -FRAC_PI_2 }),
        (Surface::Cone { r, semi_angle, .. }, 1) => {
            let apex = -r / libm::tan(*semi_angle);
            // The apex lies below v = 0 for a positive half-angle.
            ((apex > 0.0) == top).then_some(apex)
        }
        (Surface::BSpline(b), _) => {
            let d = b.domain();
            let iv = if k == 0 { d.u } else { d.v };
            Some(if top { iv.hi } else { iv.lo })
        }
        (Surface::Revolution { profile, .. }, 1) => {
            let r = profile.natural_range()?;
            Some(if top { r.hi } else { r.lo })
        }
        (Surface::Offset { basis, .. }, _) => pole(basis, k, top),
        _ => None,
    }
}

impl Trim {
    /// The trim of face `f`, from edge points about `chord` apart.
    pub fn build(body: &BrepBody, f: u32, chord: f64) -> Result<Trim, TrimError> {
        let face = &body.faces[f as usize];
        let s = &body.surfaces[face.surface as usize];
        let edges = trim_edges(body, f);
        let (pu, pv) = s.periodicity();
        let mut loops: Vec<Vec<[f64; 2]>> = Vec::new();
        let mut drifts: Vec<[f64; 2]> = Vec::new();
        for &l in &face.loops {
            let pts3 = loop_points(body, l, chord);
            if pts3.len() < 2 {
                // A vertex loop (cone apex): no area to bound.
                continue;
            }
            let sbox = search_box(s, &pts3);
            let mut uv: Vec<[f64; 2]> = Vec::with_capacity(pts3.len());
            let mut free: Vec<Free> = Vec::with_capacity(pts3.len());
            let mut prev: Option<(f64, f64)> = None;
            let mut off = 0.0;
            for &p in &pts3 {
                let r = project(s, p, prev, off, sbox, chord);
                off = s.eval(r.0, r.1).distance(p);
                let fp = free_param(s, r.0, r.1);
                free.push(fp);
                uv.push([r.0, r.1]);
                // Do not seed the next point from a singular one.
                prev = (fp == Free::None).then_some(r);
            }
            let mut drift = [0.0, 0.0];
            for (k, per) in [(0, pu), (1, pv)] {
                if let Some(per) = per {
                    let fk: Vec<bool> = free
                        .iter()
                        .map(|&x| x == if k == 0 { Free::U } else { Free::V })
                        .collect();
                    drift[k] = unwrap(&mut uv, &fk, k, per);
                }
            }
            // Fill free parameters at singular points from their neighbours.
            let mut out: Vec<[f64; 2]> = Vec::with_capacity(uv.len() + 4);
            let n = uv.len();
            for i in 0..n {
                let k = match free[i] {
                    Free::None => {
                        out.push(uv[i]);
                        continue;
                    }
                    Free::U => 0,
                    Free::V => 1,
                };
                let nb = |step: isize| {
                    (1..n).find_map(|j| {
                        let m = (i as isize + step * j as isize).rem_euclid(n as isize) as usize;
                        (free[m] == Free::None).then_some(uv[m][k])
                    })
                };
                if let (Some(a), Some(b)) = (nb(-1), nb(1)) {
                    let mut p = uv[i];
                    p[k] = a;
                    out.push(p);
                    p[k] = b;
                    out.push(p);
                }
            }
            if let Some(per) = pu
                && drift[0] == 0.0
            {
                let sense = if face.same_sense { 1.0 } else { -1.0 };
                open_lune(&mut uv, &free, &mut out, per, sense);
            }
            // Close explicitly: a wrapping loop ends one period from its start.
            if let Some(&first) = out.first() {
                out.push([first[0] + drift[0], first[1] + drift[1]]);
            }
            loops.push(out);
            drifts.push(drift);
        }
        let wraps = |k: usize| drifts.iter().filter(|d| d[k] != 0.0).count();
        let (wu, wv) = (wraps(0), wraps(1));
        if wu > 0 && wv > 0 {
            return Err(TrimError::WrapsBothWays);
        }
        let swap = wv > 0;
        let (ka, kb) = if swap { (1, 0) } else { (0, 1) };
        let (period_a, period_b) = if swap { (pv, pu) } else { (pu, pv) };
        if loops.is_empty() {
            let (lo_a, hi_a) = (pole(s, 0, false), pole(s, 0, true));
            let (lo_b, hi_b) = (pole(s, 1, false), pole(s, 1, true));
            let iu = match (pu, lo_a, hi_a) {
                (Some(p), _, _) => Interval { lo: 0.0, hi: p },
                (None, Some(lo), Some(hi)) => Interval { lo, hi },
                _ => return Err(TrimError::Unbounded),
            };
            let iv = match (pv, lo_b, hi_b) {
                (Some(p), _, _) => Interval { lo: 0.0, hi: p },
                (None, Some(lo), Some(hi)) => Interval { lo, hi },
                _ => return Err(TrimError::Unbounded),
            };
            return Ok(Trim {
                chord,
                edges,
                chunks: Vec::new(),
                loops,
                swap: false,
                period_a: pu,
                period_b: pv,
                b_lo: 0.0,
                top_inside: true,
                all: true,
                uv: UvBox::new(iu, iv),
            });
        }
        let mut ab: Vec<Vec<[f64; 2]>> = loops
            .into_iter()
            .map(|l| l.into_iter().map(|p| [p[ka], p[kb]]).collect())
            .collect();
        // Bring the loops into one b window (they may have been projected
        // a period apart).
        if let Some(pb) = period_b {
            let range = |l: &[[f64; 2]]| {
                l.iter()
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
                        (lo.min(p[1]), hi.max(p[1]))
                    })
            };
            // The loop round the others is the longest.
            let outer = ab
                .iter()
                .map(|l| range(l))
                .fold(
                    (0.0, 0.0),
                    |a: (f64, f64), r| {
                        if r.1 - r.0 > a.1 - a.0 { r } else { a }
                    },
                );
            let ref_b = ab[0][0][1];
            for l in &mut ab {
                let (lo, hi) = range(l);
                // Into the outer loop's range where it fits: beside a loop
                // that goes a whole turn, the nearest place may stick out
                // of it at one end, and then a band of the face was
                // outside its own trim (#153).
                let eps = 1e-9 * pb;
                let up = pb * ((outer.0 - eps - lo) / pb).ceil();
                let shift = if wu + wv == 0 && hi + up <= outer.1 + eps {
                    up
                } else {
                    pb * ((ref_b - l[0][1]) / pb).round()
                };
                for p in l.iter_mut() {
                    p[1] += shift;
                }
            }
        }
        if let Some(pa) = period_a {
            let ref_a = ab[0][0][0];
            for l in &mut ab {
                let shift = pa * ((ref_a - l[0][0]) / pa).round();
                for p in l.iter_mut() {
                    p[0] += shift;
                }
            }
        }
        // Orientation of the topmost wrapping loop decides the region above.
        let sense = if face.same_sense { 1.0 } else { -1.0 } * if swap { -1.0 } else { 1.0 };
        let mut top: Option<(f64, f64)> = None;
        for (l, d) in ab.iter().zip(&drifts) {
            if d[ka] != 0.0 {
                let mean = l.iter().map(|p| p[1]).sum::<f64>() / l.len() as f64;
                if top.is_none_or(|t| mean > t.0) {
                    top = Some((mean, d[ka].signum() * sense));
                }
            }
        }
        let top_inside = top.is_some_and(|t| t.1 > 0.0);
        let wrapping = wu.max(wv);
        let (mut a_lo, mut a_hi, mut b_lo, mut b_hi) = (
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        );
        for p in ab.iter().flatten() {
            a_lo = a_lo.min(p[0]);
            a_hi = a_hi.max(p[0]);
            b_lo = b_lo.min(p[1]);
            b_hi = b_hi.max(p[1]);
        }
        let (mut box_b_lo, mut box_b_hi) = (b_lo, b_hi);
        if top_inside {
            box_b_hi = pole(s, kb, true).ok_or(TrimError::NoPole)?;
        } else if wrapping % 2 == 1 {
            box_b_lo = pole(s, kb, false).ok_or(TrimError::NoPole)?;
        }
        let ia = Interval { lo: a_lo, hi: a_hi };
        let ib = Interval {
            lo: box_b_lo.min(b_lo),
            hi: box_b_hi.max(b_hi),
        };
        let uv = if swap {
            UvBox::new(ib, ia)
        } else {
            UvBox::new(ia, ib)
        };
        Ok(Trim {
            chord,
            edges,
            chunks: chunks(&ab),
            loops: ab,
            swap,
            period_a,
            period_b,
            b_lo,
            top_inside,
            all: false,
            uv,
        })
    }

    /// Parameter box containing the face (`u` may span a whole period).
    pub fn uv_box(&self) -> UvBox {
        self.uv
    }

    /// The boundary loops as `(u, v)` polylines.
    pub fn loops_uv(&self) -> Vec<Vec<(f64, f64)>> {
        self.loops
            .iter()
            .map(|l| {
                l.iter()
                    .map(|p| {
                        if self.swap {
                            (p[1], p[0])
                        } else {
                            (p[0], p[1])
                        }
                    })
                    .collect()
            })
            .collect()
    }

    /// The part of the face's parameter domain inside [`Trim::uv_box`] (one
    /// period of it, where a parameter wraps) as closed loops of `(u, v)`
    /// whose windings, counter-clockwise ones as +1, sum to 1 inside the
    /// face and to 0 outside.
    pub fn domain_loops(&self) -> Vec<Vec<[f64; 2]>> {
        let (ia, ib) = if self.swap {
            (self.uv.v, self.uv.u)
        } else {
            (self.uv.u, self.uv.v)
        };
        let a_hi = self.period_a.map_or(ia.hi, |p| ia.hi.min(ia.lo + p));
        let b_hi = self.period_b.map_or(ib.hi, |p| ib.hi.min(ib.lo + p));
        let window = |l: Vec<[f64; 2]>| {
            [
                (0, ia.lo, 1.0),
                (0, a_hi, -1.0),
                (1, ib.lo, 1.0),
                (1, b_hi, -1.0),
            ]
            .into_iter()
            .fold(l, |l, (k, at, sign)| {
                clip_loop(
                    &l,
                    |p| sign * (p[k] - at),
                    |a, b, t| {
                        let mut c = [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
                        c[k] = at;
                        c
                    },
                )
            })
        };
        let mut out = Vec::new();
        if self.all || self.top_inside {
            out.push(vec![
                [ia.lo, ib.lo],
                [a_hi, ib.lo],
                [a_hi, b_hi],
                [ia.lo, b_hi],
            ]);
        }
        for (i, l) in self.loops.iter().enumerate() {
            if self.all || l.len() < 3 {
                continue;
            }
            // Crossing the loop changes in to out. So the polygon under it
            // (or inside it) adds to the domain when the rest of the loops
            // have the points beside it outside, and takes away otherwise.
            // Asked at the middle of its longest segment.
            let long = |w: &&[[f64; 2]]| (w[1][0] - w[0][0]).abs();
            let w = l
                .windows(2)
                .max_by(|x, y| long(x).total_cmp(&long(y)))
                .expect("two points");
            let (a, b) = (0.5 * (w[0][0] + w[1][0]), 0.5 * (w[0][1] + w[1][1]));
            let adds = !self.inside_but(a, b, i);
            let (first, last) = (l[0], l[l.len() - 1]);
            let mut copies: Vec<Vec<[f64; 2]>> = Vec::new();
            let shifted = |k: i32| {
                let d = f64::from(k) * self.period_a.unwrap_or(0.0);
                l[..l.len() - 1].iter().map(move |p| [p[0] + d, p[1]])
            };
            let drift = last[0] - first[0];
            match self.period_a {
                Some(p) if drift.abs() > 0.5 * p => {
                    // It wraps: end to end, closed far below the window.
                    let step = if drift > 0.0 { 1 } else { -1 };
                    let mut c: Vec<[f64; 2]> = (-2..=2).flat_map(|k| shifted(k * step)).collect();
                    let low = c.iter().map(|p| p[1]).fold(ib.lo, f64::min) - 1.0;
                    let (s, e) = (c[0][0], c[c.len() - 1][0]);
                    c.push([e, low]);
                    c.push([s, low]);
                    copies.push(c);
                }
                Some(_) => copies.extend((-2..=2).map(|k| shifted(k).collect())),
                None => copies.push(shifted(0).collect()),
            }
            for mut c in copies {
                if (signed_area(&c) > 0.0) != adds {
                    c.reverse();
                }
                out.push(window(c));
            }
        }
        out.retain(|l| l.len() > 2);
        if self.swap {
            for l in &mut out {
                l.reverse();
                for p in l.iter_mut() {
                    p.swap(0, 1);
                }
            }
        }
        out
    }

    /// Whether `(a, b)` would be inside without loop `skip`.
    fn inside_but(&self, a: f64, b: f64, skip: usize) -> bool {
        let mut rest = self.clone();
        rest.loops[skip].clear();
        let (u, v) = if self.swap { (b, a) } else { (a, b) };
        rest.scan(u, v, false)
    }

    /// Whether `(u, v)` (any period) is inside the trimmed face. Points
    /// within about the projection chord of the boundary may go either way.
    pub fn contains(&self, u: f64, v: f64) -> bool {
        self.scan(u, v, true)
    }

    /// As [`Trim::contains`], but a point of the surface `s` just outside
    /// the polylines (by no more than their chord) is held against the
    /// edges themselves: it may be on the face, and a tool must rest on it
    /// then.
    pub fn may_hold(&self, s: &Surface, u: f64, v: f64) -> bool {
        if self.contains(u, v) {
            return true;
        }
        if self.edges.is_empty() {
            return false;
        }
        let d = s.derivs(u, v);
        // At a pole the chord is any part of a turn: a radian will do.
        let side = |along: Vec3| {
            let half = (self.chord / along.length().max(1e-9)).min(1.0);
            move |x: f64| Interval {
                lo: x - half,
                hi: x + half,
            }
        };
        self.meets(UvBox::new(side(d.su)(u), side(d.sv)(v)))
            && self.beside_edges(s.eval(u, v), d.su.cross(d.sv))
    }

    /// Whether the face is on `p`'s side of the edge nearest to `p`, a point
    /// of the surface with normal `Su × Sv` = `n`, close to an edge. Where
    /// the edges do not say, it is.
    fn beside_edges(&self, p: Point3, n: Vec3) -> bool {
        /// Closer than this is on the edge, or equally close, in mm.
        const SAME: f64 = 1e-9;
        let tol = Tol::for_machining(1e-7, 1e-4);
        let near: Vec<(f64, f64)> = self
            .edges
            .iter()
            .map(|e| e.curve.closest(p, e.range, &tol))
            .collect();
        let least = near.iter().map(|x| x.1).fold(f64::INFINITY, f64::min);
        let len = n.length();
        if least <= SAME || least > 4.0 * self.chord || len < 1e-12 {
            return true;
        }
        // Each nearest edge: its direction along the loop, and whether `p`
        // is on the face's side of it.
        let mut nearest = Vec::new();
        for (e, &(t, dist)) in self.edges.iter().zip(&near) {
            if dist > least + SAME {
                continue;
            }
            let d = e.curve.derivs(t, 1);
            let along = d[1] * if e.forward { 1.0 } else { -1.0 };
            let off = p.to_vec() - d[0];
            let left = e.left * n.cross(d[1]).dot(off);
            nearest.push((along, left >= -SAME * len * d[1].length(), e, t));
        }
        if nearest.windows(2).all(|w| w[0].1 == w[1].1) {
            return nearest[0].1;
        }
        // At a corner the sides may differ. What is nearest to the corner
        // itself is on the face if the face is the larger part around it.
        let [x, y] = &nearest[..] else {
            return true;
        };
        let ends = |e: &TrimEdge, t: f64| t == if e.forward { e.range.hi } else { e.range.lo };
        let (from, to) = match (ends(x.2, x.3), ends(y.2, y.3)) {
            (true, false) => (x.0, y.0),
            (false, true) => (y.0, x.0),
            _ => return true,
        };
        let sense = x.2.left * if x.2.forward { 1.0 } else { -1.0 };
        sense * from.cross(to).dot(n) <= 0.0
    }

    /// Whether any of the box `uv` is inside the trimmed face: its middle
    /// is, or a loop passes through it.
    pub fn meets(&self, uv: UvBox) -> bool {
        let (u, v) = uv.centre();
        if self.contains(u, v) {
            return true;
        }
        let (a, b) = if self.swap {
            (uv.v, uv.u)
        } else {
            (uv.u, uv.v)
        };
        // The places, whole periods apart, where `lo..=hi` reaches `i`.
        let places = |lo: f64, hi: f64, i: Interval, period: Option<f64>| match period {
            None => (0, i64::from(lo <= i.hi && hi >= i.lo) - 1),
            Some(p) => (
                ((i.lo - hi) / p).ceil() as i64,
                ((i.hi - lo) / p).floor() as i64,
            ),
        };
        let (pa, pb) = (self.period_a.unwrap_or(0.0), self.period_b.unwrap_or(0.0));
        for c in &self.chunks {
            let (i0, i1) = places(c.lo, c.hi, a, self.period_a);
            let (j0, j1) = places(c.b_lo, c.b_hi, b, self.period_b);
            for i in i0..=i1 {
                for j in j0..=j1 {
                    let (da, db) = (i as f64 * pa, j as f64 * pb);
                    let pts = &self.loops[c.l][c.start..=c.end];
                    if pts.windows(2).any(|w| {
                        let p = [w[0][0] + da, w[0][1] + db];
                        let q = [w[1][0] + da, w[1][1] + db];
                        segment_meets(p, q, a, b)
                    }) {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// [`Trim::contains`]; `skip` leaves out the runs of segments that a
    /// vertical line at `a` cannot cross (without it, every segment is
    /// looked at, to test that).
    fn scan(&self, u: f64, v: f64, skip: bool) -> bool {
        if self.all {
            return true;
        }
        let (a, mut b) = if self.swap { (v, u) } else { (u, v) };
        if let Some(pb) = self.period_b {
            b = self.b_lo + (b - self.b_lo).rem_euclid(pb);
        }
        let mut count = usize::from(self.top_inside);
        let mut run = |l: usize, start: usize, end: usize| {
            for w in self.loops[l][start..=end].windows(2) {
                let (p0, p1) = (w[0], w[1]);
                let (lo, hi) = if p0[0] <= p1[0] {
                    (p0[0], p1[0])
                } else {
                    (p1[0], p0[0])
                };
                let mut cross = |x: f64| {
                    // Half-open in a, so a shared vertex counts once.
                    if (p0[0] <= x && x < p1[0]) || (p1[0] <= x && x < p0[0]) {
                        let t = (x - p0[0]) / (p1[0] - p0[0]);
                        if p0[1] + t * (p1[1] - p0[1]) > b {
                            count += 1;
                        }
                    }
                };
                match self.period_a {
                    None => cross(a),
                    Some(pa) => {
                        let k0 = ((lo - a) / pa).ceil() as i64;
                        let k1 = ((hi - a) / pa).floor() as i64;
                        for k in k0..=k1 {
                            cross(a + k as f64 * pa);
                        }
                    }
                }
            }
        };
        if skip {
            for c in &self.chunks {
                let possible = match self.period_a {
                    None => c.lo <= a && a <= c.hi,
                    Some(pa) => ((c.lo - a) / pa).ceil() <= ((c.hi - a) / pa).floor(),
                };
                if possible {
                    run(c.l, c.start, c.end);
                }
            }
        } else {
            for (l, pts) in self.loops.iter().enumerate() {
                if pts.len() > 1 {
                    run(l, 0, pts.len() - 1);
                }
            }
        }
        count % 2 == 1
    }
}

#[cfg(test)]
mod tests;
