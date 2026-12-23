// SPDX-License-Identifier: MIT OR Apache-2.0

//! The check of a rotary Setup's part face by face (D11 §5, #128).
//!
//! The lines from the axis and the quarter views look at the part from
//! outside, so a wall of a deep slot, or the floor beside it, can be out of
//! their sight. This check does not look from anywhere: it takes the points
//! where the stock's own rays cross each face of the part, and asks the
//! stock on that ray what is left just inside and just outside the face.
//!
//! - **Where.** A face is crossed squarely enough by the family of rays its
//!   normal is nearest to, so each place of a face, whichever way it faces,
//!   has crossings no further apart than √3 ray spacings. They are found by
//!   Newton steps from a grid on the face finer than the rays, and are
//!   exact points of the face; what the ray holds there is the exact cut,
//!   with nothing interpolated.
//! - **Gouge.** The start stock had material the threshold deep behind the
//!   face, the final stock has not, and that place is the threshold away
//!   from every face of the part. The last keeps a place beside an edge,
//!   where the face next to it was cut within its own tolerance, from
//!   counting.
//! - **Rest.** There is stock the tolerance outside the face. Where the
//!   lines from the axis measured it already it is left to them. Else its
//!   volume is the material on the ray that is nearer to this face than to
//!   any other, so that two walls of a slot share the stock between them.
//! - **Faces not checked** are named ([`FaceCheck::unchecked`]): those
//!   outside the stock, those whose shape cannot be read, those too small
//!   or thin for the threshold, and those under stock that no tool can see
//!   at any angle of A.
//!
//! A face so small that no ray crosses it is checked for gouges at points
//! of its own against the chords themselves.

use super::RadialHeights;
use crate::dexel::{Spans, TriDexel};
use crate::run::{Check, Finding, Simulation};
use crate::sim::ray_range;
use crate::verify::{SAGITTA, TurnedPart};
use glam::DVec3;
use rayon::prelude::*;
use std::f64::consts::TAU;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// A point of a face with its first derivatives and outward unit normal
/// (`None` where the surface has none, as at the tip of a cone).
#[derive(Copy, Clone, Debug)]
pub struct FacePoint {
    pub p: DVec3,
    pub du: DVec3,
    pub dv: DVec3,
    pub normal: Option<DVec3>,
}

/// The faces of a rotary Setup's part at A = 0, in the stock frame. A face
/// may be made of several pieces, such as the triangles of a mesh.
pub trait PartFaces: Sync {
    /// The pieces.
    fn count(&self) -> usize;

    /// The face that piece `f` belongs to, from 0 without gaps.
    fn face(&self, f: usize) -> usize;

    /// The parameter box `[u0, u1, v0, v1]` that holds piece `f`; `None` when
    /// its shape cannot be read, or its outside is not known.
    fn uv(&self, f: usize) -> Option<[f64; 4]>;

    /// Whether piece `f` is a plane.
    fn flat(&self, f: usize) -> bool;

    /// The surface of piece `f` at `(u, v)`, which may lie outside its trim.
    fn at(&self, f: usize, u: f64, v: f64) -> FacePoint;

    /// Whether `(u, v)` lies within the trim of piece `f`.
    fn holds(&self, f: usize, u: f64, v: f64) -> bool;

    /// The distance of `p` from the part's surface, or `within` when it is
    /// at least that.
    fn distance(&self, p: DVec3, within: f64) -> f64;
}

/// Why a face was not checked. In order: the first that holds for a piece
/// of the face is given.
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Unchecked {
    /// Its shape cannot be read.
    Shape,
    /// It is under stock, and no line at a right angle to the axis reaches
    /// it from outside: no tool can cut there at any angle of A.
    Hidden,
    /// It, or the part behind it, is too small or thin for a gouge of the
    /// threshold.
    Small,
    /// There is no stock at it.
    Outside,
}

/// What became of the part's faces in a rotary check.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct FaceCheck {
    /// Faces checked for gouges and rest.
    pub checked: usize,
    /// The others, by their number ([`PartFaces::face`]).
    pub unchecked: Vec<(usize, Unchecked)>,
}

/// The grid on a face over the ray spacing: a point of the face is then at
/// most half a ray spacing from the grid along each axis, so every ray that
/// crosses the face is the nearest to some point of the grid.
const STEP: f64 = 0.5;
/// The least part of a face's normal along a ray that counts as a crossing,
/// just under 1/√3, so that every normal has a family.
const SQUARE: f64 = 0.57;
/// Newton steps to a ray.
const NEWTON: usize = 12;
/// How near a ray a crossing must be, mm.
const ON_RAY: f64 = 1e-6;
/// How deep a gouge is looked for, over the threshold: a ray that crosses a
/// curved face at a slant is a little less deep than its length says.
const DEEPER: f64 = 1.05;
/// Points of a face tried for its sight from outside, and for whether the
/// part is thick enough behind it.
const SAMPLES: usize = 24;
/// Most points of a piece that no ray crosses.
const OWN: usize = 8;
/// How far off a face it is looked at from outside, mm.
const SIGHT_GAP: f64 = 0.01;
/// How near the part's surface a walk through the part ends, mm.
const NEAR: f64 = 2e-4;

/// Where a ray crosses a face.
#[derive(Copy, Clone, Debug)]
struct Crossing {
    /// The ray: its family and place.
    k: u8,
    i: u32,
    j: u32,
    /// Along the ray, from the grid's origin.
    t: f64,
    n: DVec3,
}

/// A gouge at a crossing.
#[derive(Copy, Clone, Debug)]
struct Gouge {
    at: Crossing,
    /// Along the ray where the material is missing.
    miss: f64,
    p: DVec3,
    depth: f64,
}

/// Stock outside a face.
#[derive(Copy, Clone, Debug, Default)]
struct Left {
    volume: f64,
    max: f64,
    at: DVec3,
}

/// What the check of one piece gave.
#[derive(Default)]
struct Piece {
    /// Its shape cannot be read.
    bad: bool,
    /// The start stock is at it.
    stock: bool,
    /// Some of it has no stock on it.
    open: bool,
    gouges: Vec<Gouge>,
    left: Left,
    /// Crossings spread over it: whether a tool can see the face, and the
    /// part is thick enough behind it.
    some: Vec<Crossing>,
}

fn holds(r: &Spans, t: f64) -> bool {
    r.iter()
        .any(|s| f64::from(s.lo) <= t && t <= f64::from(s.hi))
}

struct Checker<'a> {
    faces: &'a dyn PartFaces,
    fin: &'a TriDexel,
    init: &'a TriDexel,
    radial: &'a RadialHeights,
    tol: f64,
    limit: f64,
}

impl Checker<'_> {
    /// The point at `t` along ray `c`.
    fn on_ray(&self, c: &Crossing, t: f64) -> DVec3 {
        let k = c.k as usize;
        let mut p = self.fin.grids[k].ray_origin(self.fin, c.i as usize, c.j as usize);
        p[k] += t;
        p
    }

    /// Where ray `(i, j)` of family `k` crosses face `f` near `(u, v)`.
    /// `Err` when the search fails on the face.
    fn cross(
        &self,
        f: usize,
        k: usize,
        (i, j): (usize, usize),
        (mut u, mut v): (f64, f64),
    ) -> Result<Option<Crossing>, ()> {
        let ray = self.fin.grids[k].ray_origin(self.fin, i, j);
        let (a, b) = ((k + 1) % 3, (k + 2) % 3);
        let mut last = f64::INFINITY;
        for _ in 0..NEWTON {
            let q = self.faces.at(f, u, v);
            let (ea, eb) = (ray[a] - q.p[a], ray[b] - q.p[b]);
            let err = ea.abs().max(eb.abs());
            if err <= ON_RAY {
                let Some(n) = q.normal else {
                    return Ok(None);
                };
                if n[k].abs() < 0.5 || !self.faces.holds(f, u, v) {
                    return Ok(None);
                }
                return Ok(Some(Crossing {
                    k: k as u8,
                    i: i as u32,
                    j: j as u32,
                    t: q.p[k] - ray[k],
                    n,
                }));
            }
            let det = q.du[a] * q.dv[b] - q.dv[a] * q.du[b];
            if err >= last || det == 0.0 {
                break;
            }
            last = err;
            u += (ea * q.dv[b] - eb * q.dv[a]) / det;
            v += (eb * q.du[a] - ea * q.du[b]) / det;
        }
        // Held back at the end of the surface: the ray passes the piece.
        if self.faces.holds(f, u, v) {
            Err(())
        } else {
            Ok(None)
        }
    }

    /// Every crossing of face `f`, each once, and how many searches failed.
    fn crossings(&self, f: usize, uv: [f64; 4]) -> (Vec<Crossing>, usize) {
        let d = self.fin;
        let step = STEP * d.res;
        let [u0, u1, v0, v1] = uv;
        // Lengths along u and v over a cell, from points of it.
        let reach = |u: (f64, f64), v: (f64, f64)| {
            let (mut lu, mut lv) = (0.0_f64, 0.0_f64);
            for a in [0.0, 0.5, 1.0] {
                for b in [0.0, 0.5, 1.0] {
                    let q = self
                        .faces
                        .at(f, u.0 + (u.1 - u.0) * a, v.0 + (v.1 - v.0) * b);
                    lu = lu.max(q.du.length());
                    lv = lv.max(q.dv.length());
                }
            }
            (lu * (u.1 - u.0), lv * (v.1 - v.0))
        };
        // Cells: about 32 steps on a plane, and at least 8 a side on a
        // curved face, whose lengths change over it.
        let (lu, lv) = reach((u0, u1), (v0, v1));
        let least = if self.faces.flat(f) { 1 } else { 8 };
        let side = |l: f64| ((l / (32.0 * step)).ceil() as usize).clamp(least, 512);
        let (cu, cv) = (side(lu), side(lv));
        let cell = |c: usize| -> (Vec<Crossing>, usize) {
            let (ci, cj) = (c % cu, c / cu);
            let part = |a: f64, b: f64, i: usize, n: usize| {
                let at = |i: usize| a + (b - a) * i as f64 / n as f64;
                (at(i), at(i + 1))
            };
            let (u, v) = (part(u0, u1, ci, cu), part(v0, v1, cj, cv));
            let (lu, lv) = reach(u, v);
            // 1.1: the lengths between the points looked at.
            let n = |l: f64| ((1.1 * l / step).ceil() as usize).max(1);
            let (nu, nv) = (n(lu), n(lv));
            let mut out = Vec::new();
            let mut failed = 0;
            for b in 0..=nv {
                for a in 0..=nu {
                    let at = (
                        u.0 + (u.1 - u.0) * a as f64 / nu as f64,
                        v.0 + (v.1 - v.0) * b as f64 / nv as f64,
                    );
                    let q = self.faces.at(f, at.0, at.1);
                    let Some(m) = q.normal else { continue };
                    for k in 0..3 {
                        if m[k].abs() < SQUARE {
                            continue;
                        }
                        let g = &d.grids[k];
                        let near = |axis: usize, n: usize| {
                            let x = ((q.p[axis] - d.origin[axis]) / d.res).floor();
                            (x >= 0.0 && x < n as f64).then_some(x as usize)
                        };
                        let (Some(i), Some(j)) = (near((k + 1) % 3, g.nu), near((k + 2) % 3, g.nv))
                        else {
                            continue;
                        };
                        match self.cross(f, k, (i, j), at) {
                            Ok(c) => out.extend(c),
                            Err(()) => failed += 1,
                        }
                    }
                }
            }
            (out, failed)
        };
        let cells: Vec<(Vec<Crossing>, usize)> = (0..cu * cv).into_par_iter().map(cell).collect();
        let failed = cells.iter().map(|c| c.1).sum();
        let mut out: Vec<Crossing> = cells.into_iter().flat_map(|c| c.0).collect();
        out.sort_unstable_by(|a, b| {
            (a.k, a.j, a.i)
                .cmp(&(b.k, b.j, b.i))
                .then(a.t.total_cmp(&b.t))
        });
        out.dedup_by(|b, a| (a.k, a.i, a.j) == (b.k, b.i, b.j) && b.t - a.t <= 1e-3);
        (out, failed)
    }

    /// The distance from the part's surface of the place `to` along ray `c`
    /// behind the face, when it is in the part and at least the threshold
    /// from every face: a walk from the face, each step as long as the way
    /// is surely clear of the surface, gets there.
    fn behind(&self, c: &Crossing, to: f64) -> Option<f64> {
        let inward = -c.n[c.k as usize].signum();
        let whole = (to - c.t).abs();
        let mut gone = 5.0 * NEAR;
        for _ in 0..64 {
            let d = self
                .faces
                .distance(self.on_ray(c, c.t + inward * gone), 4.0 * self.limit);
            if d < NEAR {
                return None;
            }
            if gone >= whole {
                return (d >= self.limit).then_some(d);
            }
            gone = (gone + d).min(whole);
        }
        None
    }

    /// Where a gouge at crossing `c` is looked for, along its ray.
    fn miss(&self, c: &Crossing) -> f64 {
        let n = c.n[c.k as usize];
        c.t - n.signum() * DEEPER * self.limit / n.abs()
    }

    /// The gouge at crossing `c`, if there is one.
    fn gouge(&self, c: &Crossing) -> Option<Gouge> {
        let k = c.k as usize;
        let (i, j) = (c.i as usize, c.j as usize);
        let inward = -c.n[k].signum();
        let miss = self.miss(c);
        let fin = self.fin.grids[k].ray(i, j);
        if holds(fin, miss) || !holds(self.init.grids[k].ray(i, j), miss) {
            return None;
        }
        let first = self.behind(c, miss)?;
        // On along the ray to the material that is left, or to the other
        // side of the part: each step is as long as the way is surely
        // clear of the part's surface.
        let ends = fin.iter().flat_map(|s| [f64::from(s.lo), f64::from(s.hi)]);
        let left = ends
            .filter(|&e| (e - miss) * inward > 0.0)
            .map(|e| (e - miss) * inward)
            .fold(f64::INFINITY, f64::min);
        let far = self.fin.size.max_element();
        let (mut gone, mut depth) = (0.0, first);
        for _ in 0..64 {
            let d = self
                .faces
                .distance(self.on_ray(c, miss + inward * gone), far);
            depth = depth.max(d);
            if gone >= left || d < 0.5 * self.limit {
                break;
            }
            gone = (gone + d).min(left);
        }
        Some(Gouge {
            at: *c,
            miss,
            p: self.on_ray(c, miss + inward * gone),
            depth,
        })
    }

    /// Whether the line from the axis nearest to `p` passes through the part
    /// further out, in the columns of X on either side of `p`: the line then
    /// measured nothing of what is at `p`.
    fn out_of_sight(&self, p: DVec3) -> bool {
        let h = self.radial;
        let n = h.angles as f64;
        let a = (libm::atan2(p.y, p.z) / TAU * n).round().rem_euclid(n) as usize % h.angles;
        let i = ((p.x - h.x0) / h.res - 0.5).floor();
        let r = super::radius(p.y, p.z);
        [i, i + 1.0].iter().all(|&i| {
            i >= 0.0
                && i < h.nx as f64
                && f64::from(h.radius[a * h.nx + i as usize]) > r + self.limit
        })
    }

    /// Whether there is stock on the face at crossing `c`, and what of the
    /// stock outside the face the lines from the axis did not measure.
    fn rest(&self, c: &Crossing) -> (bool, Left) {
        let k = c.k as usize;
        let across = c.n[k].abs();
        let outward = c.n[k].signum();
        // The spans outside the face, from it on.
        let from = self.tol / across;
        let mut spans: smallvec::SmallVec<[(f64, f64); 4]> = self.fin.grids[k]
            .ray(c.i as usize, c.j as usize)
            .iter()
            .map(|s| {
                let (a, b) = (f64::from(s.lo) - c.t, f64::from(s.hi) - c.t);
                if outward > 0.0 { (a, b) } else { (-b, -a) }
            })
            .filter(|s| s.1 >= from)
            .collect();
        if outward < 0.0 {
            spans.reverse();
        }
        let on = spans.first().is_some_and(|s| s.0 <= from);
        let mut left = Left::default();
        // One family of rays per place.
        let most = c.n.abs().max_element();
        if (0..3).find(|&m| c.n[m].abs() >= most - 1e-9) != Some(k) {
            return (on, left);
        }
        // The material nearer to this face than to any other, as far as the
        // lines from the axis have not measured it.
        let mine = |l: f64| {
            let own = l * across;
            let p = self.on_ray(c, c.t + outward * l);
            self.out_of_sight(p) && self.faces.distance(p, own) >= own * (1.0 - 1e-3)
        };
        for (a, b) in spans {
            // From the face where the stock is on it; not within the
            // tolerance of the face next to it in a corner.
            if !mine(a.max(from)) {
                break;
            }
            let whole = mine(b);
            let (mut end, mut not) = if whole { (b, b) } else { (a.max(from), b) };
            for _ in 0..if whole { 0 } else { 12 } {
                let m = 0.5 * (end + not);
                if mine(m) {
                    end = m;
                } else {
                    not = m;
                }
            }
            left.volume += (end - a.max(0.0)) * self.fin.res * self.fin.res;
            if end * across > left.max {
                left.max = end * across;
                left.at = self.on_ray(c, c.t + outward * end);
            }
            if !whole {
                break;
            }
        }
        (on, left)
    }

    /// Checks piece `f`.
    fn piece(&self, f: usize) -> Piece {
        let bad = Piece {
            bad: true,
            ..Piece::default()
        };
        let Some(uv) = self.faces.uv(f) else {
            return bad;
        };
        let (cs, failed) = self.crossings(f, uv);
        // A search in twenty that fails is a shape that is not read well.
        if failed * 20 > cs.len() + failed {
            return bad;
        }
        let mut out = Piece {
            some: spread(&cs).collect(),
            ..Piece::default()
        };
        let done: Vec<(bool, Option<Gouge>, (bool, Left))> = cs
            .par_iter()
            .with_min_len(256)
            .map(|c| {
                let k = c.k as usize;
                let r = self.init.grids[k].ray(c.i as usize, c.j as usize);
                let by = self.limit / c.n[k].abs();
                // Stock at the face, on either side of it.
                let stock = holds(r, c.t - by) || holds(r, c.t + by);
                if !stock {
                    return (false, None, (false, Left::default()));
                }
                (true, self.gouge(c), self.rest(c))
            })
            .collect();
        for (stock, g, (on, l)) in &done {
            out.stock |= stock;
            out.gouges.extend(g);
            out.open |= *stock && !on;
            out.left.volume += l.volume;
            if l.max > out.left.max {
                (out.left.max, out.left.at) = (l.max, l.at);
            }
        }
        out
    }

    /// Points a little more than the threshold behind piece `f`, and as far
    /// from every face, each with the direction out of the face.
    fn own(&self, f: usize) -> Vec<(DVec3, DVec3)> {
        let Some(uv) = self.faces.uv(f) else {
            return Vec::new();
        };
        for n in [2usize, 5, 11, 23, 47] {
            let mut points = Vec::new();
            for b in 0..n {
                for a in 0..n {
                    let at =
                        |lo: f64, hi: f64, i: usize| lo + (hi - lo) * (i as f64 + 0.5) / n as f64;
                    let (u, v) = (at(uv[0], uv[1], a), at(uv[2], uv[3], b));
                    if points.len() < OWN && self.faces.holds(f, u, v) {
                        let q = self.faces.at(f, u, v);
                        points.extend(q.normal.map(|m| (q.p, m)));
                    }
                }
            }
            if points.is_empty() {
                continue;
            }
            return points
                .into_iter()
                .filter_map(|(p, n)| {
                    [1.0, 2.0, 4.0, 8.0]
                        .iter()
                        .map(|m| p - n * (DEEPER * self.limit * m))
                        .find(|&q| self.faces.distance(q, self.limit) >= self.limit)
                        .map(|q| (q, n))
                })
                .collect();
        }
        Vec::new()
    }

    /// Whether the start stock has material at `p`, by the rays round it.
    fn near_stock(&self, p: DVec3) -> bool {
        (0..3).any(|k| {
            let g = &self.init.grids[k];
            let at = |axis: usize, n: usize| {
                let x = ((p[axis] - self.init.origin[axis]) / self.init.res).floor();
                (x >= 0.0 && x < n as f64).then_some(x as usize)
            };
            match (at((k + 1) % 3, g.nu), at((k + 2) % 3, g.nv)) {
                (Some(i), Some(j)) => holds(g.ray(i, j), p[k] - self.init.origin[k]),
                _ => false,
            }
        })
    }
}

/// The most steps of a look along a line; one that takes more is blocked.
const LOOK: usize = 4000;

/// Whether the way from `p` along the unit vector `u` is clear of the part
/// up to `far` from the axis: a walk whose steps are as long as the way is
/// surely clear.
fn clear(faces: &dyn PartFaces, p: DVec3, u: DVec3, far: f64) -> bool {
    let mut q = p;
    for _ in 0..LOOK {
        if super::radius(q.y, q.z) >= far {
            return true;
        }
        let d = faces.distance(q, far);
        if d < NEAR {
            return false;
        }
        q += u * d;
    }
    false
}

/// For each list of points, whether a line at a right angle to the axis
/// reaches one of them from outside radius `far` at one of `n` angles. The
/// part's top says where to look; the way is then followed from the point.
fn seen(part: &dyn TurnedPart, points: &[&[DVec3]], n: usize, far: f64) -> Vec<bool> {
    let seen: Vec<AtomicBool> = points.iter().map(|_| AtomicBool::new(false)).collect();
    if points.is_empty() {
        return Vec::new();
    }
    (0..n).into_par_iter().for_each(|a| {
        if seen.iter().all(|s| s.load(Ordering::Relaxed)) {
            return;
        }
        let theta = a as f64 * TAU / n as f64;
        let (sn, cs) = libm::sincos(theta);
        let turned = part.turned(theta);
        for (ps, s) in points.iter().zip(&seen) {
            if s.load(Ordering::Relaxed) {
                continue;
            }
            let open = ps.iter().any(|&p| {
                let (y, z) = (p.y * cs - p.z * sn, p.y * sn + p.z * cs);
                turned.top(p.x, y).is_none_or(|top| top <= z + 1e-6)
                    && clear(part.faces(), p, DVec3::new(0.0, sn, cs), far)
            });
            if open {
                s.store(true, Ordering::Relaxed);
            }
        }
    });
    seen.iter().map(|s| s.load(Ordering::Relaxed)).collect()
}

/// What [`check`] found: gouges that none of the other checks found, the
/// rest that the lines from the axis did not measure, and the faces.
pub(crate) struct Found {
    pub gouges: Vec<Finding>,
    pub volume: f64,
    pub max: f64,
    pub at: DVec3,
    pub faces: FaceCheck,
}

/// The gouges at `points`, each inside the part with a direction: the first
/// chord that holds each.
fn at_points(c: &Checker<'_>, sim: &Simulation, mut points: Vec<(DVec3, DVec3)>) -> Vec<Finding> {
    points.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    let owner: Vec<AtomicU32> = points.iter().map(|_| AtomicU32::new(u32::MAX)).collect();
    if !points.is_empty() {
        sim.chords.par_iter().enumerate().for_each(|(ci, ch)| {
            let s = &ch.sweep;
            let from = points.partition_point(|p| p.0.x < s.min.x);
            for (&(q, n), o) in points[from..].iter().zip(&owner[from..]) {
                if q.x > s.max.x {
                    break;
                }
                if q.cmpge(s.min).all()
                    && q.cmple(s.max).all()
                    && s.ray(q, n).is_some_and(|(a, b)| a < -1e-3 && b > 1e-3)
                {
                    o.fetch_min(ci as u32, Ordering::Relaxed);
                }
            }
        });
    }
    points
        .iter()
        .zip(&owner)
        .filter_map(|(&(q, _), o)| {
            let ch = sim.chords.get(o.load(Ordering::Relaxed) as usize)?;
            Some(Finding {
                check: Check::Gouge,
                toolpath: ch.toolpath as usize,
                segment: ch.segment as usize,
                position: q,
                depth: c.faces.distance(q, 8.0 * c.limit),
            })
        })
        .collect()
}

/// Up to [`SAMPLES`] of `v`, spread over it in steps of the golden ratio, so
/// that they do not all fall on the same place of its rows.
fn spread<T: Copy>(v: &[T]) -> impl Iterator<Item = T> + '_ {
    let n = v.len();
    let few = n <= SAMPLES;
    (0..n.min(SAMPLES)).map(move |i| {
        let at = ((i as f64 + 0.5) * 0.618_033_988_749_895).fract();
        v[if few { i } else { (at * n as f64) as usize }]
    })
}

/// Checks every face of `part`; `known` are the gouges found already, `n`
/// the angles of the check along the radius. One call of `stop` per piece.
pub(crate) fn check(
    sim: &Simulation,
    part: &dyn TurnedPart,
    (tol, n): (f64, usize),
    (known, radial): (&[Finding], &RadialHeights),
    stop: &(dyn Fn() -> bool + Sync),
) -> Option<Found> {
    let faces = part.faces();
    let c = Checker {
        faces,
        fin: sim.stock_final(),
        init: sim.stock_initial(),
        radial,
        tol,
        limit: tol * (1.0 + SAGITTA),
    };
    let pieces: Option<Vec<Piece>> = (0..faces.count())
        .into_par_iter()
        .map(|f| (!stop()).then(|| c.piece(f)))
        .collect();
    let pieces = pieces?;
    // The pieces of each face.
    let mut of: Vec<Vec<usize>> = Vec::new();
    for f in 0..pieces.len() {
        let g = faces.face(f);
        if of.len() <= g {
            of.resize(g + 1, Vec::new());
        }
        of[g].push(f);
    }
    // What each face is, and the points of its own where no ray crosses it.
    enum State {
        Done(Option<Unchecked>),
        /// All under stock: can a tool see it?
        Covered(Vec<DVec3>),
        Points(Vec<(DVec3, DVec3)>),
    }
    let states: Vec<State> = of
        .par_iter()
        .map(|of| {
            let has = |p: fn(&Piece) -> bool| of.iter().any(|&f| p(&pieces[f]));
            if has(|p| p.bad) {
                return State::Done(Some(Unchecked::Shape));
            }
            let some: Vec<Crossing> = of
                .iter()
                .flat_map(|&f| pieces[f].some.iter().copied())
                .collect();
            if some.is_empty() {
                let of: Vec<usize> = spread(of).collect();
                let points: Vec<_> = of.iter().flat_map(|&f| c.own(f)).collect();
                if points.is_empty() {
                    return State::Done(Some(Unchecked::Small));
                }
                let at: Vec<_> = points
                    .into_iter()
                    .filter(|&(q, _)| c.near_stock(q))
                    .collect();
                return if at.is_empty() {
                    State::Done(Some(Unchecked::Outside))
                } else {
                    State::Points(at)
                };
            }
            if !has(|p| p.stock) {
                return State::Done(Some(Unchecked::Outside));
            }
            if !has(|p| p.open) {
                return State::Covered(
                    spread(&some)
                        .map(|x| c.on_ray(&x, x.t) + x.n * SIGHT_GAP)
                        .collect(),
                );
            }
            // Any crossing with the part thick enough behind it will do.
            let thick = some.iter().any(|x| c.behind(x, c.miss(x)).is_some());
            State::Done((!thick).then_some(Unchecked::Small))
        })
        .collect();
    let covered: Vec<&[DVec3]> = states
        .iter()
        .filter_map(|s| match s {
            State::Covered(p) => Some(&p[..]),
            _ => None,
        })
        .collect();
    // Outside the start stock.
    let far = c.init.reach().map_or(0.0, |(r, _)| r) + c.init.res;
    let mut seen = seen(part, &covered, n, far).into_iter();
    let mut out = Found {
        gouges: Vec::new(),
        volume: 0.0,
        max: 0.0,
        at: DVec3::ZERO,
        faces: FaceCheck::default(),
    };
    let mut points = Vec::new();
    for (g, s) in states.into_iter().enumerate() {
        let why = match s {
            State::Done(why) => why,
            State::Covered(_) => (seen.next() != Some(true)).then_some(Unchecked::Hidden),
            State::Points(p) => {
                points.extend(p);
                None
            }
        };
        match why {
            Some(why) => out.faces.unchecked.push((g, why)),
            None => out.faces.checked += 1,
        }
        // Stock on a face that no tool sees is not rest.
        if why == Some(Unchecked::Hidden) {
            continue;
        }
        for &f in &of[g] {
            let l = &pieces[f].left;
            out.volume += l.volume;
            if l.max > out.max {
                (out.max, out.at) = (l.max, l.at);
            }
        }
    }
    // A gouge counts whatever else is said of its face.
    let near = 2.0 * sim.stock_final().res;
    let places = super::quarters::Places::new(known, near);
    out.gouges = at_points(&c, sim, points);
    out.gouges.retain(|g| places.nearest(g.position).is_none());
    let gouges: Vec<Gouge> = pieces
        .iter()
        .flat_map(|p| p.gouges.iter().copied())
        .filter(|g| places.nearest(g.p).is_none())
        .collect();
    out.gouges.extend(attribute(sim, &gouges));
    Some(out)
}

/// The first chord that took the material at each gouge, as findings.
fn attribute(sim: &Simulation, gouges: &[Gouge]) -> Vec<Finding> {
    let d = sim.stock_final();
    // Per family, the gouges on each ray: the first, then the next of each.
    let mut first = [const { Vec::new() }; 3];
    for (k, f) in first.iter_mut().enumerate() {
        if gouges.iter().any(|g| g.at.k as usize == k) {
            *f = vec![u32::MAX; d.grids[k].ray_count()];
        }
    }
    let mut next = vec![u32::MAX; gouges.len()];
    let ray = |g: &Gouge| g.at.j as usize * d.grids[g.at.k as usize].nu + g.at.i as usize;
    for (n, g) in gouges.iter().enumerate() {
        let head = &mut first[g.at.k as usize][ray(g)];
        next[n] = std::mem::replace(head, n as u32);
    }
    let mut owner = vec![u32::MAX; gouges.len()];
    let mut left = gouges.len();
    for (ci, c) in sim.chords.iter().enumerate() {
        if left == 0 {
            break;
        }
        let s = &c.sweep;
        for (k, first) in first.iter().enumerate().filter(|(_, f)| !f.is_empty()) {
            let (a, b) = ((k + 1) % 3, (k + 2) % 3);
            let g = &d.grids[k];
            let (Some((i0, i1)), Some((j0, j1))) = (
                ray_range(s.min[a], s.max[a], d.origin[a], d.res, g.nu),
                ray_range(s.min[b], s.max[b], d.origin[b], d.res, g.nv),
            ) else {
                continue;
            };
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let mut n = first[j * g.nu + i];
                    let mut hit = None;
                    while n != u32::MAX {
                        let m = n as usize;
                        n = next[m];
                        if owner[m] != u32::MAX {
                            continue;
                        }
                        let (t0, t1) = *hit.get_or_insert_with(|| {
                            s.ray(g.ray_origin(d, i, j), DVec3::AXES[k])
                                .unwrap_or((f64::INFINITY, f64::NEG_INFINITY))
                        });
                        // The spans are `f32`.
                        if t0 - 1e-3 <= gouges[m].miss && gouges[m].miss <= t1 + 1e-3 {
                            owner[m] = ci as u32;
                            left -= 1;
                        }
                    }
                }
            }
        }
    }
    let last = sim.chords.len().saturating_sub(1);
    gouges
        .iter()
        .zip(owner)
        .filter_map(|(g, ci)| {
            // Some chord took it; were none found, the last one stands for
            // it rather than nothing being said.
            let c = sim.chords.get((ci as usize).min(last))?;
            Some(Finding {
                check: Check::Gouge,
                toolpath: c.toolpath as usize,
                segment: c.segment as usize,
                position: g.p,
                depth: g.depth,
            })
        })
        .collect()
}
