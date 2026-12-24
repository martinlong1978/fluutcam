// SPDX-License-Identifier: MIT OR Apache-2.0

//! The checks of a rotary Setup, along the true radius at every angle
//! (D11 §5, #77).
//!
//! The stock is sampled on lines from the X axis: at the X of each column
//! of Z rays, and at [`angle_count`] equal angles about X, a multiple of
//! four whose arcs at the stock's largest radius are at most the ray
//! spacing. For each angle the part is turned so that the line points up
//! ([`TurnedPart`]); its top on the vertical line through the axis is then
//! the part's outermost point along the radius, the same radial drop the
//! rotary toolpaths use.
//!
//! The stock along a line from the axis is read from the cross-section of
//! the tri-dexel at that X. Inside and outside at the lattice points come
//! from the Z rays, as in the display mesh, and the boundary between them
//! crosses each lattice edge where the ray on that edge says (a Z ray on an
//! edge along Z, a Y ray on an edge along Y). In each lattice cell the
//! boundary is the segment between those crossings (marching squares), and
//! the line's first meeting with it from outside is the stock's radius at
//! that angle.
//!
//! - **Gouge:** the stock is inside the part along the radius by more than
//!   the threshold; the part is that far out at every point of a ring of
//!   that radius round the line, as for three-axis Setups; and so it is at
//!   the two crossings the segment joins. The ring keeps a line beside a
//!   wall of the part from counting; the crossings keep a line that grazes
//!   a sharp corner of the stock, which the segment cuts off, from
//!   counting.
//! - **Rest:** the stock outside the part along the radius by more than the
//!   tolerance. Its volume is the sector between the two radii; where the
//!   line misses the part, the sector from the axis out to the stock is
//!   stock off the part. Both take the stock inside its outer radius as
//!   solid.
//!
//! A part met only beyond the axis is on the other side: the line counts it
//! as the axis. Findings are in the stock frame (the part at A = 0).

pub mod faces;
pub(crate) mod quarters;

use super::{Part, RING, Rest, SAGITTA, maker};
use crate::dexel::{Spans, TriDexel};
use crate::mesh::{GOUGE, OFF, REST, WITHIN, crossing};
use crate::run::{Check, Finding, Simulation};
use crate::sim::ray_range;
use faces::{FaceCheck, PartFaces};
use glam::DVec3;
use rayon::prelude::*;
use std::f64::consts::{PI, TAU};

/// A rotary Setup's part, turned about X to any angle.
pub trait TurnedPart: Sync {
    /// The part turned by `theta` (radians) about X as `R_x(θ)` turns it:
    /// the direction `(0, sin θ, cos θ)` of the stock frame points up
    /// (`+Z`), and `θ` a quarter turn gives the part as
    /// [`super::quarter`] turns the stock. Its top on the vertical line
    /// through `(x, 0)` is the part's outermost point on the line from the
    /// axis at that angle.
    fn turned(&self, theta: f64) -> Box<dyn Part + '_>;

    /// Its faces as it stands at θ = 0.
    fn faces(&self) -> &dyn PartFaces;
}

/// The angles a rotary check samples for stock `d`: a multiple of four, so
/// that the quarter turns are among them, with arcs at most the ray
/// spacing at the largest radius of its material.
pub fn angle_count(d: &TriDexel) -> usize {
    let r = d.reach().map_or(0.0, |(r, _)| r) + d.res;
    4 * ((TAU * r / (4.0 * d.res)).ceil() as usize).max(2)
}

/// The progress steps of the checks of `part` in stock `d`: one per angle,
/// then one per row of Z rays of the four quarter views, then one per piece
/// of the part's faces.
pub(crate) fn rows(d: &TriDexel, part: &dyn TurnedPart) -> u64 {
    angle_count(d) as u64 + quarters::rows(d) + part.faces().count() as u64
}

/// The distance from the X axis of the point at `(y, z)`.
fn radius(y: f64, z: f64) -> f64 {
    (y * y + z * z).sqrt()
}

/// Where a line from the axis first meets the stock from outside.
#[derive(Copy, Clone, Debug)]
struct Hit {
    /// Its radius.
    r: f64,
    /// The crossings on the lattice edges (`(y, z)`) between which the
    /// stock's boundary runs there: exact points of the stock's surface.
    ends: [(f64, f64); 2],
}

/// The stock's cross-section at column `i` of X: the lattice of its Z rays
/// at `(y_j, z_k)`, with a lattice line of outside all round it.
struct Slice<'a> {
    d: &'a TriDexel,
    i: usize,
}

/// The lattice lines one family of a line from the axis crosses, from the
/// outside in.
struct Lines {
    next: i64,
    last: i64,
    step: i64,
    /// The line's component across the family, its origin and spacing.
    c: f64,
    origin: f64,
    res: f64,
}

impl Lines {
    /// Lines `origin + (j + ½)·res` that `r·c` crosses as `r` goes from `hi`
    /// down to `lo`.
    fn new(c: f64, origin: f64, res: f64, lo: f64, hi: f64) -> Lines {
        let l = |r: f64| (r * c - origin) / res - 0.5;
        let (a, b) = (l(hi), l(lo));
        let (next, last, step) = if c.abs() < 1e-12 {
            (0, -1, 1)
        } else if a > b {
            (a.floor() as i64, b.ceil() as i64, -1)
        } else {
            (a.ceil() as i64, b.floor() as i64, 1)
        };
        Lines {
            next,
            last,
            step,
            c,
            origin,
            res,
        }
    }

    /// The radius at the next line crossed, if any.
    fn peek(&self) -> Option<f64> {
        let more = if self.step > 0 {
            self.next <= self.last
        } else {
            self.next >= self.last
        };
        more.then(|| (self.origin + (self.next as f64 + 0.5) * self.res) / self.c)
    }

    fn advance(&mut self) {
        self.next += self.step;
    }
}

impl Slice<'_> {
    fn ny(&self) -> i64 {
        self.d.grids[2].nv as i64
    }

    fn nz(&self) -> i64 {
        self.d.grids[1].nu as i64
    }

    fn y(&self, j: i64) -> f64 {
        self.d.origin.y + (j as f64 + 0.5) * self.d.res
    }

    fn z(&self, k: i64) -> f64 {
        self.d.origin.z + (k as f64 + 0.5) * self.d.res
    }

    /// The Z ray at `y_j`, in the grid.
    fn z_ray(&self, j: i64) -> Option<&Spans> {
        (0..self.ny())
            .contains(&j)
            .then(|| self.d.grids[2].ray(self.i, j as usize))
    }

    /// The Y ray at `z_k`, in the grid.
    fn y_ray(&self, k: i64) -> Option<&Spans> {
        (0..self.nz())
            .contains(&k)
            .then(|| self.d.grids[1].ray(k as usize, self.i))
    }

    /// Material at lattice point `(j, k)`, by its Z ray as the mesh reads
    /// it.
    fn inside(&self, j: i64, k: i64) -> bool {
        let res = self.d.res;
        self.z_ray(j).is_some_and(|r| {
            r.iter().any(|s| {
                (f64::from(s.lo) / res - 0.5).ceil() as i64 <= k
                    && k <= (f64::from(s.hi) / res - 0.5).floor() as i64
            })
        })
    }

    /// Where the stock's boundary crosses the lattice edge from `a` to `b`
    /// along `spans` (a ray whose spans start at `origin`), or its middle
    /// if the ray has no end there.
    fn cross(spans: Option<&Spans>, origin: f64, a: f64, b: f64) -> f64 {
        spans
            .and_then(|r| crossing(r, a - origin, b - origin))
            .map_or(0.5 * (a + b), |t| origin + t)
    }

    /// Where the line from the axis along `u = (sin θ, cos θ)` first meets
    /// the stock from outside, or `None` when it meets none.
    fn cast(&self, u: (f64, f64)) -> Option<Hit> {
        let (res, o) = (self.d.res, self.d.origin);
        let (ny, nz) = (self.ny(), self.nz());
        // The radii of the line within the lattice and its ring of outside.
        let (mut lo, mut hi) = (0.0_f64, f64::INFINITY);
        for (c, a, b) in [(u.0, self.y(-1), self.y(ny)), (u.1, self.z(-1), self.z(nz))] {
            if c.abs() < 1e-12 {
                if a > 0.0 || b < 0.0 {
                    return None;
                }
                continue;
            }
            lo = lo.max((a / c).min(b / c));
            hi = hi.min((a / c).max(b / c));
        }
        if hi <= lo {
            return None;
        }
        let mut ys = Lines::new(u.0, o.y, res, lo, hi);
        let mut zs = Lines::new(u.1, o.z, res, lo, hi);
        let mut outer = hi;
        loop {
            let (ry, rz) = (ys.peek(), zs.peek());
            let inner = match (ry, rz) {
                (Some(a), Some(b)) if a >= b => {
                    ys.advance();
                    a
                }
                (Some(a), None) => {
                    ys.advance();
                    a
                }
                (_, Some(b)) => {
                    zs.advance();
                    b
                }
                (None, None) => lo,
            }
            .clamp(lo, outer);
            if outer - inner > 1e-12 * (1.0 + outer)
                && let Some(h) = self.cell(u, inner, outer)
            {
                return Some(h);
            }
            if inner <= lo && ry.is_none() && rz.is_none() {
                return None;
            }
            outer = inner;
        }
    }

    /// The line's first meeting with the stock's boundary in the lattice
    /// cell it crosses between radii `inner` and `outer`.
    fn cell(&self, u: (f64, f64), inner: f64, outer: f64) -> Option<Hit> {
        let (res, o) = (self.d.res, self.d.origin);
        let mid = 0.5 * (inner + outer);
        let a = (((mid * u.0 - o.y) / res - 0.5).floor() as i64).clamp(-1, self.ny() - 1);
        let b = (((mid * u.1 - o.z) / res - 0.5).floor() as i64).clamp(-1, self.nz() - 1);
        let corner = [
            self.inside(a, b),
            self.inside(a + 1, b),
            self.inside(a, b + 1),
            self.inside(a + 1, b + 1),
        ];
        let n = corner.iter().filter(|&&c| c).count();
        if n == 0 {
            return None;
        }
        if n == 4 {
            let p = (outer * u.0, outer * u.1);
            return Some(Hit {
                r: outer,
                ends: [p, p],
            });
        }
        let (y0, y1, z0, z1) = (self.y(a), self.y(a + 1), self.z(b), self.z(b + 1));
        // The crossings on the bottom, top, left and right edges.
        let edge = [
            (corner[0] != corner[1]).then(|| (Self::cross(self.y_ray(b), o.y, y0, y1), z0)),
            (corner[2] != corner[3]).then(|| (Self::cross(self.y_ray(b + 1), o.y, y0, y1), z1)),
            (corner[0] != corner[2]).then(|| (y0, Self::cross(self.z_ray(a), o.z, z0, z1))),
            (corner[1] != corner[3]).then(|| (y1, Self::cross(self.z_ray(a + 1), o.z, z0, z1))),
        ];
        let pairs: &[(usize, usize)] = if n == 2 && corner[0] == corner[3] {
            // A saddle: each inside corner cut off on its own.
            if corner[0] {
                &[(0, 2), (1, 3)]
            } else {
                &[(0, 3), (1, 2)]
            }
        } else {
            &[(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)]
        };
        let eps = 1e-9 * (1.0 + outer);
        let mut best: Option<Hit> = None;
        for &(e, f) in pairs {
            let (Some(q1), Some(q2)) = (edge[e], edge[f]) else {
                continue;
            };
            // r·u = q1 + t·(q2 − q1)
            let dq = (q2.0 - q1.0, q2.1 - q1.1);
            let den = u.0 * dq.1 - u.1 * dq.0;
            if den.abs() < 1e-15 {
                continue;
            }
            let t = (q1.0 * u.1 - q1.1 * u.0) / den;
            let r = (q1.0 * dq.1 - q1.1 * dq.0) / den;
            if (-1e-9..=1.0 + 1e-9).contains(&t)
                && r >= inner - eps
                && r <= outer + eps
                && best.is_none_or(|h| r > h.r)
            {
                best = Some(Hit {
                    r: r.clamp(inner, outer),
                    ends: [q1, q2],
                });
            }
        }
        best
    }
}

/// A line from the axis whose stock is gouged.
#[derive(Copy, Clone, Debug)]
struct Gouge {
    /// Angle and column.
    a: usize,
    i: usize,
    /// The part's and the stock's radius.
    part: f64,
    top: f64,
    depth: f64,
}

/// One line's result: a gouge, or rest on or off the part.
#[derive(Copy, Clone, Debug, Default)]
struct Sample {
    gouge: Option<Gouge>,
    on: f64,
    off: f64,
    rest: f64,
    /// The stock's surface on the line.
    at: DVec3,
    /// The part's radius on the line.
    part: Option<f64>,
}

/// The part's radius on the lines from the axis of a rotary Setup's stock,
/// kept from the verification to paint the stock by its distance from the
/// part along the radius (D11 §5).
#[derive(Clone, Debug)]
pub struct RadialHeights {
    /// Gouge tolerance, mm.
    pub tol: f64,
    /// Ray spacing, mm: the width of a column of X.
    pub res: f64,
    /// The X where the first column starts.
    pub x0: f64,
    /// Columns of X.
    pub nx: usize,
    /// Equal angles from θ = 0 ([`angle_count`]).
    pub angles: usize,
    /// By angle, then column: the part's outermost radius on the line (0
    /// where it lies only beyond the axis); NaN where the line misses the
    /// part or the stock.
    pub radius: Vec<f32>,
}

impl RadialHeights {
    /// The rest class of the stock surface at `p` (stock frame): its radius
    /// against the part's on the nearest line from the axis. Depends on
    /// `p` only.
    pub fn class(&self, p: DVec3) -> u8 {
        let i = ((p.x - self.x0) / self.res).floor();
        if !(i >= 0.0 && i < self.nx as f64) || self.angles == 0 {
            return OFF;
        }
        let n = self.angles as f64;
        let a = (libm::atan2(p.y, p.z) / TAU * n).round().rem_euclid(n);
        let Some(&h) = self.radius.get(a as usize * self.nx + i as usize) else {
            return OFF;
        };
        if h.is_nan() {
            return OFF;
        }
        let gap = radius(p.y, p.z) - f64::from(h);
        if gap > self.tol {
            REST
        } else if gap < -self.tol * (1.0 + SAGITTA) {
            GOUGE
        } else {
            WITHIN
        }
    }
}

/// The checks of a rotary Setup (D11 §5) against `part`, along the radius
/// at [`angle_count`] angles of its initial stock, with the gouges of the
/// four quarter views merged in, then face by face ([`faces`]); [`rows`]
/// progress steps.
pub(crate) fn gouges_and_rest_around(
    sim: &Simulation,
    part: &dyn TurnedPart,
    tol: f64,
    stop: &(dyn Fn() -> bool + Sync),
) -> Option<(Vec<Finding>, Rest, RadialHeights, FaceCheck)> {
    let fin = sim.stock_final();
    let init = sim.stock_initial();
    let n = angle_count(init);
    let nx = fin.grids[2].nu;
    let (res, o) = (fin.res, fin.origin);
    let limit = tol * (1.0 + SAGITTA);
    let step = TAU / n as f64;
    // Volume per mm² of r² of one line's sector: ½·Δθ·Δx.
    let sector = 0.5 * step * res;
    let sample = |part: &dyn Part, a: usize, u: (f64, f64), i: usize| -> Sample {
        let x = o.x + (i as f64 + 0.5) * res;
        // The start stock holds the final one: it is read only where the
        // line meets no final stock, and for a gouge.
        let first = || (Slice { d: init, i }).cast(u);
        let hit = (Slice { d: fin, i }).cast(u);
        if hit.is_none() && first().is_none() {
            return Sample::default();
        }
        let s = hit.map_or(0.0, |h| h.r);
        let Some(pt) = part.top(x, 0.0) else {
            return Sample {
                off: s * s * sector,
                ..Sample::default()
            };
        };
        let p = pt.max(0.0);
        let mut out = Sample {
            part: Some(p),
            ..Sample::default()
        };
        let gap = s - p;
        if gap > tol {
            out.on = (s * s - p * p) * sector;
            out.rest = gap;
            out.at = DVec3::new(x, s * u.0, s * u.1);
        }
        if gap < -limit && first().is_some_and(|f| s < f.r) {
            // How far the part reaches beyond the stock on the ring, the
            // least of it; −∞ where the part is missing.
            let ring = (0..RING)
                .map(|k| {
                    let (sn, cs) = libm::sincos(k as f64 * TAU / RING as f64);
                    let yr = limit * sn;
                    part.top(x + limit * cs, yr)
                        .map_or(f64::NEG_INFINITY, |h| radius(yr, h.max(0.0)) - s)
                })
                .fold(f64::INFINITY, f64::min);
            // The crossings, in the turned part's frame.
            let ends = || {
                hit.is_none_or(|h| {
                    h.ends.iter().all(|&(qy, qz)| {
                        let (ty, tz) = (qy * u.1 - qz * u.0, qy * u.0 + qz * u.1);
                        part.top(x, ty).is_some_and(|h| {
                            radius(ty, h.max(0.0)) - radius(ty, tz.max(0.0)) >= limit
                        })
                    })
                })
            };
            if ring >= limit && ends() {
                // The depth all round: a line that grazes an edge of the
                // part thinner than a ray spacing, which the stock's
                // segments cut off, sees through to the stock beyond it;
                // its ring sees the part there.
                out.gouge = Some(Gouge {
                    a,
                    i,
                    part: p,
                    top: s,
                    depth: ring.min(-gap),
                });
            }
        }
        out
    };
    let rows: Option<Vec<Vec<Sample>>> = (0..n)
        .into_par_iter()
        .map(|a| {
            if stop() {
                return None;
            }
            let theta = a as f64 * step;
            let u = libm::sincos(theta);
            let turned = part.turned(theta);
            Some((0..nx).map(|i| sample(turned.as_ref(), a, u, i)).collect())
        })
        .collect();
    let rows = rows?;
    let mut rest = Rest::default();
    let mut gouges = Vec::new();
    // In order, so the sums do not depend on the thread count.
    for s in rows.iter().flatten() {
        rest.on_part += s.on;
        rest.off_part += s.off;
        if s.rest > rest.max {
            rest.max = s.rest;
            rest.at = s.at;
        }
        gouges.extend(s.gouge);
    }
    let heights = RadialHeights {
        tol,
        res,
        x0: o.x,
        nx,
        angles: n,
        radius: rows
            .iter()
            .flatten()
            .map(|s| s.part.map_or(f32::NAN, |p| p as f32))
            .collect(),
    };
    let radial = attribute(sim, &gouges, n, limit);
    // The quarter views as well, for slot floors that face one of them
    // beside their walls, where no line from the axis reaches.
    let quarter = quarters::gouges(sim, part, tol, stop)?;
    let mut gouges = quarters::merge(radial, quarter, 2.0 * res);
    // Then every face for itself, for walls and floors that none of the
    // lines above reaches.
    let found = faces::check(sim, part, (tol, n), (&gouges, &heights), stop)?;
    gouges.extend(found.gouges);
    // Deepest first, so that it is the one kept per segment.
    gouges.sort_by(|a, b| b.depth.total_cmp(&a.depth));
    rest.on_part += found.volume;
    if found.max > rest.max {
        (rest.max, rest.at) = (found.max, found.at);
    }
    Some((gouges, rest, heights, found.faces))
}

/// The angles `a` (of `n`) whose lines from the axis can pass through the
/// box `[lo, hi]`, given that the box's `(y, z)` does not hold the axis.
fn angles_through(lo: DVec3, hi: DVec3, n: usize) -> impl Iterator<Item = usize> {
    let corners = [(lo.y, lo.z), (hi.y, lo.z), (lo.y, hi.z), (hi.y, hi.z)];
    let t0 = libm::atan2(corners[0].0, corners[0].1);
    let (mut a, mut b) = (0.0_f64, 0.0_f64);
    for &(y, z) in &corners[1..] {
        let d = (libm::atan2(y, z) - t0 + PI).rem_euclid(TAU) - PI;
        a = a.min(d);
        b = b.max(d);
    }
    let k = n as f64 / TAU;
    let (first, last) = (((t0 + a) * k).ceil() as i64, ((t0 + b) * k).floor() as i64);
    (first..=last).map(move |a| a.rem_euclid(n as i64) as usize)
}

/// The chord to name for a gouge on a straight line through the part, from
/// the chords offered in their order.
///
/// The line goes on past the axis, where a tool wider than the part's radius
/// reaches below the part without coming near the gouge (#211). So the first
/// chord that took material between the stock and the part is named. Should
/// none be found, the first one that cut the line below the part is, or
/// failing that down to the stock: a gouge is not dropped for want of a name.
#[derive(Copy, Clone, Debug)]
struct Maker {
    took: u32,
    below: u32,
    down: u32,
}

impl Maker {
    const NONE: Maker = Maker {
        took: u32::MAX,
        below: u32::MAX,
        down: u32::MAX,
    };

    /// Takes chord `ci`, which cuts the ranges `cut` of the line. The line
    /// is gouged from the stock at `top` outwards; a cut that starts under
    /// `below` reaches below the part.
    fn offer(&mut self, ci: u32, cut: &[(f64, f64)], below: f64, top: f64) {
        let Some(&(bottom, _)) = cut.first() else {
            return;
        };
        if cut.iter().any(|&(a, b)| a < below && b >= top - 1e-3) {
            self.took = self.took.min(ci);
        } else if bottom < below {
            self.below = self.below.min(ci);
        } else if bottom <= top + 1e-3 {
            self.down = self.down.min(ci);
        }
    }

    /// Whether no later chord can change the name.
    fn done(&self) -> bool {
        self.took != u32::MAX
    }

    /// The chord named, `u32::MAX` for none.
    fn chord(&self) -> u32 {
        [self.took, self.below, self.down]
            .into_iter()
            .find(|&c| c != u32::MAX)
            .unwrap_or(u32::MAX)
    }
}

/// The chord that cut each gouged line ([`Maker`]), as findings in the stock
/// frame.
fn attribute(sim: &Simulation, gouges: &[Gouge], n: usize, limit: f64) -> Vec<Finding> {
    if gouges.is_empty() {
        return Vec::new();
    }
    let d = sim.stock_final();
    let nx = d.grids[2].nu;
    let (res, o) = (d.res, d.origin);
    let step = TAU / n as f64;
    let mut index = vec![u32::MAX; n * nx];
    for (k, g) in gouges.iter().enumerate() {
        index[g.a * nx + g.i] = k as u32;
    }
    let mut makers = vec![Maker::NONE; gouges.len()];
    let mut left = gouges.len();
    let highest = gouges
        .iter()
        .map(|g| g.part)
        .fold(f64::NEG_INFINITY, f64::max);
    for (ci, c) in sim.chords.iter().enumerate() {
        let s = &c.sweep;
        if left == 0 {
            break;
        }
        // The box's nearest distance from the axis.
        let near = |a: f64, b: f64| a.max(-b).max(0.0);
        let (dy, dz) = (near(s.min.y, s.max.y), near(s.min.z, s.max.z));
        if radius(dy, dz) > highest {
            continue;
        }
        let Some((i0, i1)) = ray_range(s.min.x, s.max.x, o.x, res, nx) else {
            continue;
        };
        let all = dy == 0.0 && dz == 0.0;
        let angles: Box<dyn Iterator<Item = usize>> = if all {
            Box::new(0..n)
        } else {
            Box::new(angles_through(s.min, s.max, n))
        };
        for a in angles {
            let (sn, cs) = libm::sincos(a as f64 * step);
            for i in i0..=i1 {
                let k = index[a * nx + i];
                if k == u32::MAX || makers[k as usize].done() {
                    continue;
                }
                let g = &gouges[k as usize];
                let axis = DVec3::new(o.x + (i as f64 + 0.5) * res, 0.0, 0.0);
                let cut = s.parts(axis, DVec3::new(0.0, sn, cs));
                let maker = &mut makers[k as usize];
                maker.offer(ci as u32, &cut, g.part - limit, g.top);
                if maker.done() {
                    left -= 1;
                }
            }
        }
    }
    let mut out: Vec<Finding> = gouges
        .iter()
        .zip(&makers)
        .filter_map(|(g, m)| {
            let c = maker(&sim.chords, m.chord())?;
            let (sn, cs) = libm::sincos(g.a as f64 * step);
            Some(Finding {
                check: Check::Gouge,
                toolpath: c.toolpath as usize,
                segment: c.segment as usize,
                position: DVec3::new(o.x + (g.i as f64 + 0.5) * res, g.top * sn, g.top * cs),
                depth: g.depth,
            })
        })
        .collect();
    // Deepest first, so that it is the one kept per segment.
    out.sort_by(|a, b| b.depth.total_cmp(&a.depth));
    out
}

#[cfg(test)]
mod tests;
