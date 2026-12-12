// SPDX-License-Identifier: MIT OR Apache-2.0

//! How high the model of a rotary Setup comes under the tool while A turns,
//! for the bridges over the gaps the collision check leaves (#97).
//!
//! The model is in the part frame: the rotary axis is the X axis, and at A
//! (radians) a point at radius `r` and angle `γ = atan2(y, z)` is at height
//! `z = y·sin A + z·cos A = r·cos(γ − A)` in the machine frame
//! ([`turn_x`](crate::radial::turn_x) turns the part by A). Every primitive
//! of the drop query (faces or their Bézier patches, edges, vertices) is
//! covered by **pieces**, each with an X range and one of these shapes:
//!
//! - **A hull**: the piece lies within `g` of the convex hull of a few
//!   points. The height is linear in the point, so over the hull cut to an X
//!   slab its largest value at any A is at a point of the cut hull's own
//!   hull: a point between the slab's planes, or where the segment between
//!   two points crosses one ([`hull_top`]). Moving a point by up to `g`
//!   raises it by up to `g` (and the slab is widened by `g` for it). Exact
//!   for the hull. The points come from: a vertex; the ends of a line; three
//!   points round an arc of a circle or ellipse of at most 90° (its ends and
//!   the meeting point of its end tangents: their triangle holds the arc,
//!   and its affine image an arc of an ellipse); the Bézier points of a
//!   piece of a B-spline curve or patch (the convex hull property, positive
//!   weights); the corners of a cell of a cylinder, cone, sphere or torus
//!   whose axis is not the rotary axis, with `g = (Δu²·|S_uu| + Δv²·|S_vv|)
//!   / 8`, the bilinear interpolation bound (the bilinear patch of the
//!   corners lies in their hull); the segments of the trim loops of a plane
//!   face (below); the corners of a box where nothing tighter is known (an
//!   offset curve or surface, a surface of revolution about another axis:
//!   the same boxes as the drop query's own). Curve pieces and B-spline
//!   cells are halved until their points stand at most [`TOL`] off the
//!   chord or the bilinear patch of their ends or corners (which lie in
//!   their hull, so the hull's height is at most that above the curve's or
//!   the surface's own), and analytic cells are made that small.
//! - **A turned piece**: a cylinder, cone, sphere or torus (or a circle, or
//!   a surface of revolution) about the rotary axis itself. Its radius is a
//!   function of X alone, its meridian: a segment or a circular arc in the
//!   (X, radius) half plane, whose largest radius within an X range is
//!   exact (at the range's ends, at the arc's top, or where the arc meets
//!   them). Its angles are those of its parameter `u`, exactly. The bound is
//!   that radius times the largest `cos(γ − A)` over those angles and the A
//!   range, never below 0 (a radius between 0 and that one has `z ≤ 0`
//!   where the cosine is negative). A face takes the box of its trim loops,
//!   plus the trim chord: the loops are points on its edges, which stand off
//!   them by at most that. A frame within 1e-4 mm of the axis counts as on
//!   it, with what it is off added.
//!
//! A plane face is not covered by its own pieces: within any X slab the
//! highest point of a plane region at a given A is on its boundary (a
//! linear function on a compact plane set is largest at an extreme point
//! of the set's hull, and a point inside the region and inside the slab, or
//! on one of the slab's planes, is the middle of a short segment in both).
//! The boundary is the face's trim loops (the region the drop query uses),
//! and its edges, which are pieces of their own.
//!
//! **The bound for a move** ([`Radii::need`]). On a move from `a` to `b`, X
//! and A are linear in the move's parameter `t`. A point of a piece meets a
//! part of radius `ρ` at `t` only if `|x − x(t)| ≤ ρ`: so only while `t` is
//! in the interval `T` in which the piece's X range is within `ρ` of
//! `x(t)`, at an X within `ρ` of `x(T)`, and at an A that `T` passes
//! through. The piece's bound is taken over that slab and that A range, so
//! it is at least the height of each of its points at every position where
//! the part can reach it; every point of the model is in some piece, so no
//! part whose bottom is above the largest bound meets the model on the
//! move. The tool's offset along Y is not used: a point beside the part
//! counts as under it, which only errs high. Where X and A both change, a
//! piece's slab and A range are each its share of the whole move, so the
//! move is searched by branch and bound in pieces down to
//! [`BRIDGE_STEP`].

use super::{BRIDGE_STEP, BRIDGE_TOL};
use crate::cutter::geom::{Prim, QueryGeometry, curve_box, second_derivative_bounds, surface_box};
use crate::surface::SurfaceQuery;
use fluut_geom::{Aabb3, BSplineSurface, Curve3, Frame, Interval, Point3, Surface, UvBox, Vec3};
use fluut_path::AxisPos;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// The most a bound that is not exact stands above the model, mm: the
/// cells, arcs and curve pieces are made this fine (up to the caps below).
const TOL: f64 = 0.01;
/// A frame whose points are within this of the same shape turned about the
/// rotary axis counts as turned about it, mm.
const COAX: f64 = 1e-4;
/// The most cells one face primitive (a face, or a Bézier patch) is cut
/// into.
const MAX_CELLS: usize = 4096;
/// The most pieces one curve is cut into.
const MAX_ARCS: usize = 1024;

/// Upper bounds of the model's height under the tool as A turns, from its
/// faces, edges and vertices: see the module notes.
#[derive(Debug)]
pub(super) struct Radii {
    /// Largest radius first.
    pieces: Vec<Piece>,
    /// The points of the hulls.
    pts: Vec<Point3>,
    /// Bins along X from `x0`, `w` wide, each cut into [`SECTORS`] equal
    /// angles from 0: the pieces whose X range and angles meet each (at
    /// `x·SECTORS + s`, largest radius first), their largest radius, and
    /// their largest margin ([`Piece::slack`]).
    x0: f64,
    w: f64,
    bins: Vec<Vec<u32>>,
    bin_r: Vec<f64>,
    bin_slack: Vec<f64>,
    /// A piece is not known: every bound is +∞.
    unknown: bool,
}

/// Angle sectors of the bins.
const SECTORS: usize = 32;

#[derive(Copy, Clone, Debug)]
struct Piece {
    /// X range of the piece.
    x0: f64,
    x1: f64,
    /// Largest radius of the piece: no bound of it is higher.
    r: f64,
    /// The angles of its points (`None`: any), within `slack` of which
    /// they are: a point at angle `γ` and radius at most `r` is at most
    /// `r·cos(γ − A)` high where that is positive, else at most 0.
    arc: Option<(f64, f64)>,
    slack: f64,
    kind: Kind,
}

impl Piece {
    /// An upper bound of the piece's height at A from `al` to `ah`.
    fn quick(&self, al: f64, ah: f64) -> f64 {
        let c = self.arc.map_or(1.0, |(g0, g1)| maxcos(g0 - ah, g1 - al));
        self.r * c.max(0.0) + self.slack
    }
}

#[derive(Copy, Clone, Debug)]
enum Kind {
    /// Within `grow` of the hull of `pts[start..end]`.
    Hull { start: u32, end: u32, grow: f64 },
    /// Turned about the axis: radius from the meridian, angles in `arc`
    /// (`None`: every angle), everything within `margin` of that.
    Turned {
        m: Meridian,
        arc: Option<(f64, f64)>,
        margin: f64,
    },
    /// Not known (a coordinate that is not finite): the whole space.
    Everywhere,
}

/// The meridian of a turned piece in the (X, ρ) half plane; the radius is
/// `|ρ|`.
#[derive(Copy, Clone, Debug)]
enum Meridian {
    /// From `(x0, r0)` to `(x1, r1)`.
    Seg { x0: f64, r0: f64, x1: f64, r1: f64 },
    /// `(cx + m·sin v, cr + m·cos v)` for `v` from `v0` to `v1`.
    Arc {
        cx: f64,
        cr: f64,
        m: f64,
        v0: f64,
        v1: f64,
    },
    /// Radius at most `r` for X from `x0` to `x1`.
    Band { x0: f64, x1: f64, r: f64 },
}

impl Meridian {
    fn x_range(&self) -> (f64, f64) {
        match *self {
            Meridian::Seg { x0, x1, .. } | Meridian::Band { x0, x1, .. } => {
                (x0.min(x1), x0.max(x1))
            }
            Meridian::Arc { cx, m, v0, v1, .. } => {
                let x = |v: f64| cx + m * libm::sin(v);
                let (mut lo, mut hi) = (x(v0).min(x(v1)), x(v0).max(x(v1)));
                each_in(v0, v1, FRAC_PI_2, PI, |v| {
                    lo = lo.min(x(v));
                    hi = hi.max(x(v));
                });
                (lo, hi)
            }
        }
    }

    /// The largest radius at X from `xl` to `xh`; `None` when the meridian
    /// has no point there.
    fn top(&self, xl: f64, xh: f64) -> Option<f64> {
        match *self {
            Meridian::Band { x0, x1, r } => (x0 <= xh && x1 >= xl).then_some(r),
            Meridian::Seg { x0, r0, x1, r1 } => {
                let d = x1 - x0;
                if d.abs() <= 1e-12 * (1.0 + x0.abs()) {
                    return (x0.min(x1) <= xh && x0.max(x1) >= xl)
                        .then_some(r0.abs().max(r1.abs()));
                }
                let (ta, tb) = ((xl - x0) / d, (xh - x0) / d);
                let (t0, t1) = (ta.min(tb).max(0.0), ta.max(tb).min(1.0));
                if t0 > t1 {
                    return None;
                }
                // |ρ| is convex along the segment: largest at an end.
                let rho = |t: f64| (r0 + t * (r1 - r0)).abs();
                Some(rho(t0).max(rho(t1)))
            }
            Meridian::Arc { cx, cr, m, v0, v1 } => {
                // The v where x is within [xl, xh] are closed intervals
                // whose ends are v0, v1 or where x crosses xl or xh; |ρ| is
                // largest at their ends or where cos v = ±1.
                let eps = 1e-9 * (1.0 + cx.abs() + m);
                let mut best: Option<f64> = None;
                let mut at = |v: f64| {
                    let x = cx + m * libm::sin(v);
                    if x >= xl - eps && x <= xh + eps {
                        let r = (cr + m * libm::cos(v)).abs();
                        best = Some(best.map_or(r, |b| b.max(r)));
                    }
                };
                at(v0);
                at(v1);
                each_in(v0, v1, 0.0, PI, &mut at);
                for c in [(xl - cx) / m, (xh - cx) / m] {
                    if c.abs() <= 1.0 {
                        let b = libm::asin(c);
                        each_in(v0, v1, b, TAU, &mut at);
                        each_in(v0, v1, PI - b, TAU, &mut at);
                    }
                }
                best
            }
        }
    }
}

/// Calls `f(v)` for every `v = base + k·period` from `lo` to `hi`.
fn each_in(lo: f64, hi: f64, base: f64, period: f64, mut f: impl FnMut(f64)) {
    let k0 = ((lo - base) / period).ceil();
    let k1 = ((hi - base) / period).floor();
    if !(k0.is_finite() && k1.is_finite()) || k1 - k0 > 64.0 {
        return;
    }
    let mut k = k0;
    while k <= k1 {
        f(base + k * period);
        k += 1.0;
    }
}

/// The largest `cos θ` for `θ` from `lo` to `hi` (`lo ≤ hi`).
fn maxcos(lo: f64, hi: f64) -> f64 {
    if hi - lo >= TAU || (lo / TAU).ceil() * TAU <= hi {
        return 1.0;
    }
    // No top of the cosine inside: its largest value is at an end.
    libm::cos(lo).max(libm::cos(hi))
}

/// A move as the pieces see it: X and A (radians) at its ends.
struct Move {
    xa: f64,
    xb: f64,
    aa: f64,
    ab: f64,
}

impl Move {
    fn new(a: &AxisPos, b: &AxisPos) -> Move {
        Move {
            xa: a.xyz.x(),
            xb: b.xyz.x(),
            aa: a.a.unwrap_or(0.0).to_radians(),
            ab: b.a.unwrap_or(0.0).to_radians(),
        }
    }

    /// The parameters at which X is from `lo` to `hi`.
    fn within(&self, lo: f64, hi: f64) -> Option<(f64, f64)> {
        let d = self.xb - self.xa;
        if d.abs() <= 1e-12 * (1.0 + self.xa.abs()) {
            let (x0, x1) = (self.xa.min(self.xb), self.xa.max(self.xb));
            return (x0 <= hi && x1 >= lo).then_some((0.0, 1.0));
        }
        let (ta, tb) = ((lo - self.xa) / d, (hi - self.xa) / d);
        // A little wider, against rounding.
        let (t0, t1) = ((ta.min(tb) - 1e-12).max(0.0), (ta.max(tb) + 1e-12).min(1.0));
        (t0 <= t1).then_some((t0, t1))
    }

    /// The part of the move from `t0` to `t1`.
    fn part(&self, t0: f64, t1: f64) -> Move {
        let x = |t: f64| self.xa + t * (self.xb - self.xa);
        let a = |t: f64| self.aa + t * (self.ab - self.aa);
        Move {
            xa: x(t0),
            xb: x(t1),
            aa: a(t0),
            ab: a(t1),
        }
    }

    /// The A range from `t0` to `t1`, low first.
    fn angles(&self, t0: f64, t1: f64) -> (f64, f64) {
        let (p, q) = (
            self.aa + t0 * (self.ab - self.aa),
            self.aa + t1 * (self.ab - self.aa),
        );
        (p.min(q), p.max(q))
    }

    /// The X range from `t0` to `t1`, low first.
    fn xs(&self, t0: f64, t1: f64) -> (f64, f64) {
        let (p, q) = (
            self.xa + t0 * (self.xb - self.xa),
            self.xa + t1 * (self.xb - self.xa),
        );
        (p.min(q), p.max(q))
    }
}

impl Radii {
    pub(super) fn new(q: &SurfaceQuery) -> Radii {
        let mut acc = Acc::default();
        for g in q.geometries() {
            acc.body(g);
        }
        let Acc { mut pieces, pts } = acc;
        let unknown = pieces.iter().any(|p| matches!(p.kind, Kind::Everywhere));
        pieces.retain(|p| !matches!(p.kind, Kind::Everywhere));
        pieces.sort_by(|p, q| q.r.total_cmp(&p.r));
        let lo = pieces.iter().map(|p| p.x0).fold(f64::INFINITY, f64::min);
        let hi = pieces
            .iter()
            .map(|p| p.x1)
            .fold(f64::NEG_INFINITY, f64::max);
        let n = (pieces.len() / 64).clamp(1, 128);
        let (x0, w) = if lo < hi {
            (lo, (hi - lo) / n as f64)
        } else {
            (lo.min(0.0), 1.0)
        };
        let mut r = Radii {
            pieces: Vec::new(),
            pts,
            x0,
            w,
            bins: vec![Vec::new(); n * SECTORS],
            bin_r: vec![f64::NEG_INFINITY; n * SECTORS],
            bin_slack: vec![0.0; n * SECTORS],
            unknown,
        };
        let sw = TAU / SECTORS as f64;
        for (i, p) in pieces.iter().enumerate() {
            let (s0, count) = match p.arc {
                Some((g0, g1)) if g1 - g0 < TAU - 2.0 * sw => {
                    let s0 = (g0 / sw).floor();
                    (s0, ((g1 / sw).floor() - s0) as usize + 1)
                }
                _ => (0.0, SECTORS),
            };
            for xb in r.bin(p.x0)..=r.bin(p.x1) {
                for k in 0..count.min(SECTORS) {
                    let sec = (s0 as i64 + k as i64).rem_euclid(SECTORS as i64) as usize;
                    let at = xb * SECTORS + sec;
                    r.bins[at].push(i as u32);
                    r.bin_r[at] = r.bin_r[at].max(p.r);
                    r.bin_slack[at] = r.bin_slack[at].max(p.slack);
                }
            }
        }
        r.pieces = pieces;
        r
    }

    /// The X bin of X `x` (the first or last beyond the ends).
    fn bin(&self, x: f64) -> usize {
        let k = ((x - self.x0) / self.w).floor();
        if k.is_nan() || k < 0.0 {
            0
        } else {
            (k as usize).min(self.bins.len() / SECTORS - 1)
        }
    }

    /// The lowest tip height at which none of `parts` (radius, bottom above
    /// the tip) meets the model on the move from `a` to `b`, in the machine
    /// frame (−∞ when no part comes near the model). Never below the true
    /// one: see the module notes.
    ///
    /// Branch and bound along the move, as for the bridges of other Setups:
    /// a piece of the move whose bound could raise the answer by more than
    /// [`BRIDGE_TOL`] is halved, with the bound at its middle, until it is
    /// shorter than [`BRIDGE_STEP`] along X and turns A by less than that
    /// at the model's largest radius. The answer is the largest bound of the
    /// pieces of the move left, so never below the true need: every piece's
    /// bound holds for all of it.
    pub(super) fn need(&self, a: &AxisPos, b: &AxisPos, parts: &[(f64, f64)]) -> f64 {
        let mv = Move::new(a, b);
        let reach = self.pieces.first().map_or(0.0, |p| p.r).max(1e-3);
        if self.unknown {
            return f64::INFINITY;
        }
        let small = |m: &Move| {
            (m.xb - m.xa).abs() <= BRIDGE_STEP && (m.ab - m.aa).abs() * reach <= BRIDGE_STEP
        };
        let mut seen = Seen {
            at: vec![0; self.pieces.len()],
            stamp: 0,
        };
        let mut best = self
            .bound(&mv.part(0.0, 0.0), parts, &mut seen)
            .max(self.bound(&mv.part(1.0, 1.0), parts, &mut seen));
        let mut out = best;
        let mut stack = vec![(0.0f64, 1.0f64, 0u32)];
        while let Some((t0, t1, depth)) = stack.pop() {
            let m = mv.part(t0, t1);
            let u = self.bound(&m, parts, &mut seen);
            if u <= best + BRIDGE_TOL || small(&m) || depth >= 40 {
                out = out.max(u);
                continue;
            }
            let tm = 0.5 * (t0 + t1);
            best = best.max(self.bound(&mv.part(tm, tm), parts, &mut seen));
            stack.push((tm, t1, depth + 1));
            stack.push((t0, tm, depth + 1));
        }
        out.max(best)
    }

    /// As [`Radii::need`], every piece of the model over the whole move at
    /// once. The bins are taken highest bound first (their largest radius
    /// times the largest cosine of their angles less the move's A, plus
    /// their margin), and each piece in them largest radius first, until no
    /// bin or piece left can raise the answer; a piece in several bins is
    /// worked out once.
    fn bound(&self, mv: &Move, parts: &[(f64, f64)], seen: &mut Seen) -> f64 {
        if parts.is_empty() {
            return f64::NEG_INFINITY;
        }
        if self.unknown {
            return f64::INFINITY;
        }
        let low = parts.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
        let rho = parts.iter().map(|p| p.0).fold(0.0, f64::max);
        let (xl, xh) = (mv.xa.min(mv.xb) - rho, mv.xa.max(mv.xb) + rho);
        let n = self.bins.len() / SECTORS;
        if !(xh >= self.x0 && xl <= self.x0 + n as f64 * self.w) {
            return f64::NEG_INFINITY;
        }
        let (al, ah) = (mv.aa.min(mv.ab), mv.aa.max(mv.ab));
        let sw = TAU / SECTORS as f64;
        let sector: Vec<f64> = (0..SECTORS)
            .map(|k| maxcos(k as f64 * sw - ah, (k + 1) as f64 * sw - al).max(0.0))
            .collect();
        let mut order: Vec<(f64, usize)> = Vec::new();
        for xb in self.bin(xl)..=self.bin(xh) {
            for (k, c) in sector.iter().enumerate() {
                let at = xb * SECTORS + k;
                if !self.bins[at].is_empty() {
                    order.push((self.bin_r[at] * c + self.bin_slack[at], at));
                }
            }
        }
        order.sort_by(|a, b| b.0.total_cmp(&a.0));
        seen.stamp += 1;
        let mut best = f64::NEG_INFINITY;
        for (ub, at) in order {
            // No bin from here on can raise the answer.
            if ub - low <= best {
                break;
            }
            for &i in &self.bins[at] {
                let p = &self.pieces[i as usize];
                if p.r + self.bin_slack[at] - low <= best {
                    break;
                }
                if seen.at[i as usize] == seen.stamp {
                    continue;
                }
                seen.at[i as usize] = seen.stamp;
                let q = p.quick(al, ah);
                for &(rho, bottom) in parts {
                    if q - bottom > best
                        && let Some(z) = self.z_max(p, mv, rho)
                    {
                        best = best.max(z - bottom);
                    }
                }
            }
        }
        best
    }

    /// The highest point of piece `p` within `rho` of the tool's axis along
    /// X on the move, at the A the move has there; `None` when the move
    /// does not come within `rho` of it.
    fn z_max(&self, p: &Piece, mv: &Move, rho: f64) -> Option<f64> {
        let (t0, t1) = mv.within(p.x0 - rho, p.x1 + rho)?;
        let (al, ah) = mv.angles(t0, t1);
        let (xl, xh) = mv.xs(t0, t1);
        Some(match p.kind {
            Kind::Hull { start, end, grow } => {
                let ps = &self.pts[start as usize..end as usize];
                hull_top(ps, xl - rho - grow, xh + rho + grow, al, ah)? + grow
            }
            Kind::Turned { m, arc, margin } => {
                let top = m.top(xl - rho - margin, xh + rho + margin)?;
                let c = arc.map_or(1.0, |(g0, g1)| maxcos(g0 - ah, g1 - al));
                top * c.max(0.0) + margin
            }
            Kind::Everywhere => f64::INFINITY,
        })
    }
}

/// The highest point at A from `al` to `ah` of the hull of `ps` cut to X
/// from `xl` to `xh` (`None` when the cut is empty). The cut hull is the
/// hull of the points between the planes and of where the segments between
/// two points cross them; the height `y·sin A + z·cos A` is linear, so its
/// largest value is at one of those, and for one point at angle `γ` and
/// radius `r` it is `r` if some A in the range is `γ` (a whole number of
/// turns apart), else at an end of the range.
fn hull_top(ps: &[Point3], xl: f64, xh: f64, al: f64, ah: f64) -> Option<f64> {
    let (sl, cl) = libm::sincos(al);
    let (sh, ch) = libm::sincos(ah);
    let w = ah - al;
    // In the (z, y) plane, `b` turned from `a` the way A grows.
    let turn = |ay: f64, az: f64, by: f64, bz: f64| az * by - ay * bz;
    let top = |y: f64, z: f64| -> f64 {
        let r = (y * y + z * z).sqrt();
        let inside = if w >= TAU {
            true
        } else if w <= PI {
            turn(sl, cl, y, z) >= 0.0 && turn(y, z, sh, ch) >= 0.0
        } else {
            // Not strictly in the rest of the turn, which is under a half.
            !(turn(sh, ch, y, z) > 0.0 && turn(y, z, sl, cl) > 0.0)
        };
        if inside {
            r
        } else {
            (y * sl + z * cl).max(y * sh + z * ch)
        }
    };
    let mut best: Option<f64> = None;
    let mut add = |v: f64| best = Some(best.map_or(v, |b| b.max(v)));
    for (i, p) in ps.iter().enumerate() {
        if p.x() >= xl && p.x() <= xh {
            add(top(p.y(), p.z()));
        }
        for q in &ps[i + 1..] {
            for c in [xl, xh] {
                if (p.x() - c) * (q.x() - c) < 0.0 {
                    let t = (c - p.x()) / (q.x() - p.x());
                    add(top(
                        p.y() + t * (q.y() - p.y()),
                        p.z() + t * (q.z() - p.z()),
                    ));
                }
            }
        }
    }
    best
}

/// The pieces one search along a move has worked out already.
struct Seen {
    at: Vec<u32>,
    stamp: u32,
}

/// The pieces as they are made.
#[derive(Default)]
struct Acc {
    pieces: Vec<Piece>,
    pts: Vec<Point3>,
}

/// `|p_yz|`.
fn radius(p: Point3) -> f64 {
    (p.y() * p.y() + p.z() * p.z()).sqrt()
}

fn yz(v: Vec3) -> f64 {
    (v.y() * v.y() + v.z() * v.z()).sqrt()
}

impl Acc {
    fn everywhere(&mut self) {
        self.pieces.push(Piece {
            x0: f64::NEG_INFINITY,
            x1: f64::INFINITY,
            r: f64::INFINITY,
            arc: None,
            slack: 0.0,
            kind: Kind::Everywhere,
        });
    }

    /// A piece within `grow` of the hull of `ps`.
    fn hull(&mut self, ps: &[Point3], grow: f64) {
        if ps.is_empty() {
            return;
        }
        if !ps.iter().all(|p| p.0.is_finite()) || !grow.is_finite() {
            return self.everywhere();
        }
        let start = self.pts.len() as u32;
        let (mut x0, mut x1, mut r) = (f64::INFINITY, f64::NEG_INFINITY, 0.0f64);
        for &p in ps {
            x0 = x0.min(p.x());
            x1 = x1.max(p.x());
            r = r.max(radius(p));
            self.pts.push(p);
        }
        self.pieces.push(Piece {
            x0: x0 - grow,
            x1: x1 + grow,
            r: r + grow,
            arc: cone_arc(ps, grow),
            slack: 0.0,
            kind: Kind::Hull {
                start,
                end: self.pts.len() as u32,
                grow,
            },
        });
    }

    /// The corners of `b`.
    fn boxed(&mut self, b: &Aabb3) {
        let (lo, hi) = (b.min, b.max);
        let mut c = [Point3::ORIGIN; 8];
        for (k, p) in c.iter_mut().enumerate() {
            *p = Point3::new(
                if k & 1 == 0 { lo.x() } else { hi.x() },
                if k & 2 == 0 { lo.y() } else { hi.y() },
                if k & 4 == 0 { lo.z() } else { hi.z() },
            );
        }
        self.hull(&c, 0.0);
    }

    fn turned(&mut self, m: Meridian, arc: Option<(f64, f64)>, margin: f64) {
        let (x0, x1) = m.x_range();
        let r = m.top(f64::NEG_INFINITY, f64::INFINITY).unwrap_or(0.0);
        if !(x0.is_finite() && x1.is_finite() && r.is_finite() && margin.is_finite()) {
            return self.everywhere();
        }
        self.pieces.push(Piece {
            x0: x0 - margin,
            x1: x1 + margin,
            r,
            arc,
            slack: margin,
            kind: Kind::Turned { m, arc, margin },
        });
    }

    fn body(&mut self, g: &QueryGeometry) {
        let b = &*g.body;
        for (i, prim) in g.prims.iter().enumerate() {
            match *prim {
                Prim::Vertex(v) => self.hull(&[b.vertices[v as usize].p], 0.0),
                Prim::Edge(e) => {
                    let e = &b.edges[e as usize];
                    if let Some(c) = e.curve {
                        self.curve(&b.curves[c as usize], e.range);
                    }
                }
                Prim::Face { face, uv } => self.face(g, face, uv, g.prim_box(i as u32)),
            }
        }
    }

    fn face(&mut self, g: &QueryGeometry, fi: u32, uv: UvBox, bx: &Aabb3) {
        let b = &*g.body;
        let s = &b.surfaces[b.faces[fi as usize].surface as usize];
        // A face turned about the axis is bounded exactly over the box of
        // its trim loops, not `uv` (grown by a thousandth of its size for
        // the drops' boxes), plus the trim chord: the loops are points on
        // its edges, and its edges and faces stand off them by at most that.
        let chord = g.trim_chord;
        let tuv = match g.faces[fi as usize].as_ref() {
            Some(f) => {
                let t = f.trim.uv_box();
                match s {
                    Surface::Sphere { .. } => UvBox::new(
                        t.u,
                        Interval {
                            lo: t.v.lo.max(-FRAC_PI_2),
                            hi: t.v.hi.min(FRAC_PI_2),
                        },
                    ),
                    _ => t,
                }
            }
            None => uv,
        };
        match s {
            Surface::Plane { .. } => match g.faces[fi as usize].as_ref() {
                // Its boundary, the trim loops on the plane (module notes).
                Some(f) if f.rim.iter().any(|r| r.pts.len() > 1) => {
                    for rim in &f.rim {
                        for w in rim.pts.windows(2) {
                            self.hull(&[w[0].2, w[1].2], 0.0);
                        }
                    }
                }
                _ => self.boxed(bx),
            },
            Surface::Cylinder { frame, r } => {
                let (v0, v1) = (tuv.v.lo, tuv.v.hi);
                let h = v0.abs().max(v1.abs());
                match Axial::of(frame, *r, h) {
                    Some(ax) => {
                        let m = Meridian::Seg {
                            x0: ax.x(v0),
                            r0: *r,
                            x1: ax.x(v1),
                            r1: *r,
                        };
                        self.turned(m, ax.arc(tuv.u), ax.margin + chord);
                    }
                    None => self.cells(s, uv),
                }
            }
            Surface::Cone {
                frame,
                r,
                semi_angle,
            } => {
                let (v0, v1) = (tuv.v.lo, tuv.v.hi);
                let t = libm::tan(*semi_angle);
                let (r0, r1) = (r + v0 * t, r + v1 * t);
                let h = v0.abs().max(v1.abs());
                match Axial::of(frame, r0.abs().max(r1.abs()), h) {
                    Some(ax) => {
                        let m = Meridian::Seg {
                            x0: ax.x(v0),
                            r0,
                            x1: ax.x(v1),
                            r1,
                        };
                        self.turned(m, ax.arc(tuv.u), ax.margin + chord);
                    }
                    None => self.cells(s, uv),
                }
            }
            Surface::Sphere { frame, r } => match Axial::of(frame, *r, *r) {
                Some(ax) => {
                    let m = ax.arc_meridian(0.0, *r, tuv.v);
                    self.turned(m, ax.arc(tuv.u), ax.margin + chord);
                }
                None => self.cells(s, uv),
            },
            Surface::Torus {
                frame,
                major,
                minor,
            } => match Axial::of(frame, major + minor, *minor) {
                Some(ax) => {
                    let m = ax.arc_meridian(*major, *minor, tuv.v);
                    self.turned(m, ax.arc(tuv.u), ax.margin + chord);
                }
                None => self.cells(s, uv),
            },
            Surface::BSpline(bs) => self.bezier(bs, uv, bx),
            Surface::Extrusion { profile, dir } => {
                let d = dir.get();
                for (ps, grow) in curve_hulls(profile, uv.u) {
                    let mut all = Vec::with_capacity(2 * ps.len());
                    for p in &ps {
                        all.push(*p + d * uv.v.lo);
                        all.push(*p + d * uv.v.hi);
                    }
                    self.hull(&all, grow);
                }
            }
            Surface::Revolution {
                profile,
                axis_origin,
                axis,
            } => self.revolution(s, profile, *axis_origin, axis.get(), uv),
            Surface::Offset { .. } => self.boxed_cells(s, uv),
        }
    }

    /// A cylinder, cone, sphere or torus not about the axis: cells whose
    /// corners, grown by the bilinear interpolation bound, hold them.
    fn cells(&mut self, s: &Surface, uv: UvBox) {
        let Some((muu, mvv)) = second_derivative_bounds(s, uv) else {
            return self.boxed_cells(s, uv);
        };
        // Each direction adds at most half of TOL.
        let count = |len: f64, m: f64| {
            let n = (len * (m / (4.0 * TOL)).sqrt()).ceil();
            if n.is_finite() {
                (n as usize).clamp(1, 256)
            } else {
                1
            }
        };
        let (mut nu, mut nv) = (count(uv.u.length(), muu), count(uv.v.length(), mvv));
        while nu * nv > MAX_CELLS {
            if nu >= nv {
                nu = nu.div_ceil(2);
            } else {
                nv = nv.div_ceil(2);
            }
        }
        let (du, dv) = (uv.u.length() / nu as f64, uv.v.length() / nv as f64);
        let mut pts = Vec::with_capacity((nu + 1) * (nv + 1));
        for i in 0..=nu {
            for j in 0..=nv {
                pts.push(s.eval(uv.u.at(i as f64 / nu as f64), uv.v.at(j as f64 / nv as f64)));
            }
        }
        let scale = pts
            .iter()
            .map(|p| p.0.abs().max_element())
            .fold(0.0, f64::max);
        // The bound, and a little for rounding.
        let grow = (du * du * muu + dv * dv * mvv) / 8.0 + 1e-12 * (1.0 + scale);
        for i in 0..nu {
            for j in 0..nv {
                let at = |a: usize, b: usize| pts[(i + a) * (nv + 1) + j + b];
                self.hull(&[at(0, 0), at(1, 0), at(0, 1), at(1, 1)], grow);
            }
        }
    }

    /// Kinds with no proven bound of their own: cells of the boxes the drop
    /// query uses for them.
    fn boxed_cells(&mut self, s: &Surface, uv: UvBox) {
        let n = 8;
        for i in 0..n {
            for j in 0..n {
                let cell = UvBox::new(
                    sub(uv.u, i as f64 / n as f64, (i + 1) as f64 / n as f64),
                    sub(uv.v, j as f64 / n as f64, (j + 1) as f64 / n as f64),
                );
                self.boxed(&surface_box(s, cell, 0.05));
            }
        }
    }

    /// A Bézier patch of a B-spline face: cells of its Bézier points,
    /// halved while a point is more than [`TOL`] off the bilinear patch of
    /// the cell's corners (which lies in their hull, so the hull's bound is
    /// at most that far above the corners'). Above degree 7, the patch's
    /// box.
    fn bezier(&mut self, s: &BSplineSurface, uv: UvBox, bx: &Aabb3) {
        let (pu, pv) = (s.degrees().0 as usize, s.degrees().1 as usize);
        let Some(first) = s.cell_hulls(uv, 2) else {
            return self.boxed(bx);
        };
        let quarters = |c: UvBox| -> [UvBox; 4] {
            let (u0, u1) = (sub(c.u, 0.0, 0.5), sub(c.u, 0.5, 1.0));
            let (v0, v1) = (sub(c.v, 0.0, 0.5), sub(c.v, 0.5, 1.0));
            [
                UvBox::new(u0, v0),
                UvBox::new(u0, v1),
                UvBox::new(u1, v0),
                UvBox::new(u1, v1),
            ]
        };
        let mut stack: Vec<(UvBox, Vec<Point3>)> = quarters(uv).into_iter().zip(first).collect();
        let mut made = 0usize;
        while let Some((c, ps)) = stack.pop() {
            if ps.len() != (pu + 1) * (pv + 1) {
                self.hull(&ps, 0.0);
                continue;
            }
            let at = |i: usize, j: usize| ps[i * (pv + 1) + j];
            let (c00, c01, c10, c11) = (at(0, 0), at(0, pv), at(pu, 0), at(pu, pv));
            let mut off = 0.0f64;
            for i in 0..=pu {
                for j in 0..=pv {
                    let (a, b) = (i as f64 / pu.max(1) as f64, j as f64 / pv.max(1) as f64);
                    let bl = c00.to_vec() * ((1.0 - a) * (1.0 - b))
                        + c01.to_vec() * ((1.0 - a) * b)
                        + c10.to_vec() * (a * (1.0 - b))
                        + c11.to_vec() * (a * b);
                    off = off.max((at(i, j).to_vec() - bl).length());
                }
            }
            if off > TOL
                && made + stack.len() + 4 <= MAX_CELLS
                && let Some(subs) = s.cell_hulls(c, 2)
            {
                stack.extend(quarters(c).into_iter().zip(subs));
                continue;
            }
            // Rounding of the Bézier points.
            let scale = ps
                .iter()
                .map(|p| p.0.abs().max_element())
                .fold(0.0, f64::max);
            self.hull(&ps, 1e-12 * (1.0 + scale));
            made += 1;
        }
    }

    /// A surface of revolution: about the rotary axis, turned pieces of its
    /// profile's hulls; else boxes.
    fn revolution(&mut self, s: &Surface, profile: &Curve3, o: Point3, axis: Vec3, uv: UvBox) {
        let sign = if axis.x() >= 0.0 { 1.0 } else { -1.0 };
        let off = (axis - Vec3::new(sign, 0.0, 0.0)).length();
        let o_yz = (o.y() * o.y() + o.z() * o.z()).sqrt();
        if off > 1e-6 {
            return self.boxed_cells(s, uv);
        }
        for (ps, grow) in curve_hulls(profile, uv.v) {
            let d = ps.iter().map(|p| (*p - o).length()).fold(0.0, f64::max) + grow;
            // A point turned about the true axis is within this of the same
            // point turned about X (‖R_a − R_x‖ ≤ 2·|a − x|).
            let margin = 2.0 * o_yz + 2.0 * off * d + 1e-12 * (1.0 + d + o.0.abs().max_element());
            if margin > COAX {
                return self.boxed_cells(s, uv);
            }
            let (x0, x1) = ps
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
                    (a.min(p.x()), b.max(p.x()))
                });
            let r = ps.iter().map(|p| radius(*p)).fold(0.0, f64::max) + grow;
            // Turning by u about +X takes angle γ to γ − u (about −X, γ + u).
            let arc = if uv.u.length() >= TAU {
                None
            } else {
                cone_arc(&ps, grow).map(|(g0, g1)| {
                    if sign > 0.0 {
                        (g0 - uv.u.hi, g1 - uv.u.lo)
                    } else {
                        (g0 + uv.u.lo, g1 + uv.u.hi)
                    }
                })
            };
            let m = Meridian::Band {
                x0: x0 - grow,
                x1: x1 + grow,
                r,
            };
            self.turned(m, arc, margin);
        }
    }

    fn curve(&mut self, c: &Curve3, range: Interval) {
        if let Curve3::Circle { frame, radius } = c
            && let Some(ax) = Axial::of(frame, *radius, 0.0)
        {
            let x = ax.x(0.0);
            let m = Meridian::Seg {
                x0: x,
                r0: *radius,
                x1: x,
                r1: *radius,
            };
            return self.turned(m, ax.arc(range), ax.margin);
        }
        for (ps, grow) in curve_hulls(c, range) {
            self.hull(&ps, grow);
        }
    }
}

/// `iv` cut to the share from `a` to `b` of its length.
fn sub(iv: Interval, a: f64, b: f64) -> Interval {
    Interval {
        lo: iv.at(a),
        hi: iv.at(b),
    }
}

/// Pieces of `c` over `range`, each within its `grow` of the hull of its
/// points (module notes).
fn curve_hulls(c: &Curve3, range: Interval) -> Vec<(Vec<Point3>, f64)> {
    match c {
        Curve3::Line { .. } => vec![(vec![c.eval(range.lo), c.eval(range.hi)], 0.0)],
        Curve3::Circle { frame, radius } => arc_hulls(
            frame.origin,
            frame.x.get(),
            frame.y().get(),
            *radius,
            *radius,
            range,
        ),
        Curve3::Ellipse { frame, a, b } => {
            arc_hulls(frame.origin, frame.x.get(), frame.y().get(), *a, *b, range)
        }
        Curve3::BSpline(b) => {
            let flat = |ps: &[Point3]| {
                let (p0, p1) = (ps[0], ps[ps.len() - 1]);
                ps.iter().map(|p| seg_dist(*p, p0, p1)).fold(0.0, f64::max)
            };
            let Some(first) = b.segment_hulls(range, 1) else {
                return box_hulls(c, range);
            };
            let mut out = Vec::new();
            let mut stack: Vec<(Interval, Vec<Point3>)> =
                first.into_iter().map(|ps| (range, ps)).collect();
            while let Some((r, ps)) = stack.pop() {
                if ps.is_empty() {
                    continue;
                }
                if flat(&ps) > TOL
                    && out.len() + stack.len() + 2 <= MAX_ARCS
                    && let Some(halves) = b.segment_hulls(r, 2)
                {
                    let mid = r.at(0.5);
                    let mut h = halves.into_iter();
                    let (lo, hi) = (h.next().unwrap_or_default(), h.next().unwrap_or_default());
                    stack.push((Interval { lo: mid, hi: r.hi }, hi));
                    stack.push((Interval { lo: r.lo, hi: mid }, lo));
                    continue;
                }
                let scale = ps
                    .iter()
                    .map(|p| p.0.abs().max_element())
                    .fold(0.0, f64::max);
                out.push((ps, 1e-12 * (1.0 + scale)));
            }
            out
        }
        Curve3::Offset { .. } => box_hulls(c, range),
    }
}

/// The corners of the boxes of 32 parts of `c` over `range`, as the drop
/// query bounds the curve.
fn box_hulls(c: &Curve3, range: Interval) -> Vec<(Vec<Point3>, f64)> {
    let n = 32;
    (0..n)
        .map(|k| {
            let b = curve_box(
                c,
                sub(range, k as f64 / n as f64, (k + 1) as f64 / n as f64),
            );
            let mut ps = Vec::with_capacity(8);
            for k in 0..8 {
                ps.push(Point3::new(
                    if k & 1 == 0 { b.min.x() } else { b.max.x() },
                    if k & 2 == 0 { b.min.y() } else { b.max.y() },
                    if k & 4 == 0 { b.min.z() } else { b.max.z() },
                ));
            }
            (ps, 0.0)
        })
        .collect()
}

/// Distance from `p` to the segment `a`–`b`.
fn seg_dist(p: Point3, a: Point3, b: Point3) -> f64 {
    let d = b - a;
    let l2 = d.dot(d);
    let t = if l2 > 0.0 {
        ((p - a).dot(d) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p - (a + d * t)).length()
}

/// The arc `o + a·cos t·x + b·sin t·y` over `range`, in parts of at most
/// 90° whose triangles (ends and the meeting point of the end tangents)
/// stand at most [`TOL`] off it: `max(a, b)·(1/cos(δ/2) − 1) ≤ TOL`.
fn arc_hulls(
    o: Point3,
    x: Vec3,
    y: Vec3,
    a: f64,
    b: f64,
    range: Interval,
) -> Vec<(Vec<Point3>, f64)> {
    let big = a.abs().max(b.abs());
    let fine = 2.0 * libm::acos(big / (big + TOL));
    let step = fine.min(FRAC_PI_2);
    let len = range.length();
    let n = if step > 0.0 && len.is_finite() {
        ((len / step).ceil() as usize).clamp(1, MAX_ARCS)
    } else {
        1
    };
    let at = |t: f64, k: f64| {
        let (s, c) = libm::sincos(t);
        o + x * (a * c * k) + y * (b * s * k)
    };
    let d = len / n as f64;
    // Above 90° (when capped) the triangle does not hold the arc: grow by
    // the sagitta instead.
    let (k, grow) = if d <= FRAC_PI_2 + 1e-12 {
        (1.0 / libm::cos(0.5 * d), 0.0)
    } else {
        (1.0, big)
    };
    (0..n)
        .map(|i| {
            let t0 = range.lo + i as f64 * d;
            let t1 = t0 + d;
            (vec![at(t0, 1.0), at(t1, 1.0), at(0.5 * (t0 + t1), k)], grow)
        })
        .collect()
}

/// The angles of the points within `grow` of the hull of `ps`, as one arc
/// shorter than a half turn; `None` when they may go all round.
fn cone_arc(ps: &[Point3], grow: f64) -> Option<(f64, f64)> {
    let mut angs = Vec::with_capacity(ps.len());
    for p in ps {
        if radius(*p) <= grow + 1e-12 {
            return None;
        }
        angs.push(libm::atan2(p.y(), p.z()).rem_euclid(TAU));
    }
    angs.sort_by(f64::total_cmp);
    // The arc is the circle less its largest gap between angles.
    let n = angs.len();
    let (mut gap, mut at) = (angs[0] + TAU - angs[n - 1], n - 1);
    for i in 0..n - 1 {
        if angs[i + 1] - angs[i] > gap {
            gap = angs[i + 1] - angs[i];
            at = i;
        }
    }
    let lo = angs[(at + 1) % n];
    let hi = if at + 1 == n {
        angs[at]
    } else {
        angs[at] + TAU
    };
    if hi - lo >= PI - 1e-9 {
        return None;
    }
    let mid = 0.5 * (lo + hi);
    let m = ps
        .iter()
        .map(|p| radius(*p) * libm::cos(libm::atan2(p.y(), p.z()) - mid))
        .fold(f64::INFINITY, f64::min);
    if m <= grow {
        return None;
    }
    let w = libm::asin(grow / m);
    (hi - lo + 2.0 * w < PI).then_some((lo - w, hi + w))
}

/// A frame (of a cylinder, cone, sphere, torus or circle) whose axis is the
/// rotary axis, with how far its points can be from the same shape turned
/// exactly about X.
struct Axial {
    ox: f64,
    /// `+1` when the frame's z is along +X.
    s: f64,
    /// Angle of the frame's x, and `±1`: the point at `u` is at angle
    /// `gx + sigma·u`.
    gx: f64,
    sigma: f64,
    margin: f64,
}

impl Axial {
    /// `rho` the largest radius of the shape about the frame's axis, `h`
    /// the largest distance along it from the origin.
    fn of(f: &Frame, rho: f64, h: f64) -> Option<Axial> {
        let (fx, fy, fz) = (f.x.get(), f.y().get(), f.z.get());
        if yz(fz) > 1e-6 {
            return None;
        }
        let gx = libm::atan2(fx.y(), fx.z());
        let n = yz(fx);
        if n <= 0.5 {
            return None;
        }
        // The orientation of (x, y) seen in the (z, y) plane of angles.
        let sigma = if fx.z() * fy.y() - fx.y() * fy.z() >= 0.0 {
            1.0
        } else {
            -1.0
        };
        // The exact pair: x's direction, and it turned a quarter.
        let (ey, ez) = (fx.y() / n, fx.z() / n);
        let (qy, qz) = (sigma * ez, -sigma * ey);
        let dx = ((fx.y() - ey).powi(2) + (fx.z() - ez).powi(2)).sqrt();
        let dy = ((fy.y() - qy).powi(2) + (fy.z() - qz).powi(2)).sqrt();
        let o = f.origin;
        let o_yz = (o.y() * o.y() + o.z() * o.z()).sqrt();
        let off_yz = o_yz + rho.abs() * (dx + dy) + h.abs() * yz(fz);
        let off_x = rho.abs() * (fx.x().abs() + fy.x().abs()) + h.abs() * (1.0 - fz.x().abs());
        let margin =
            off_yz.max(off_x) + 1e-12 * (1.0 + rho.abs() + h.abs() + o.0.abs().max_element());
        (margin <= COAX).then_some(Axial {
            ox: o.x(),
            s: if fz.x() >= 0.0 { 1.0 } else { -1.0 },
            gx,
            sigma,
            margin,
        })
    }

    /// X of the point `h` along the axis.
    fn x(&self, h: f64) -> f64 {
        self.ox + self.s * h
    }

    /// The angles of `u` over `range`; `None` for a whole turn.
    fn arc(&self, range: Interval) -> Option<(f64, f64)> {
        if range.length() >= TAU {
            return None;
        }
        let (a, b) = (
            self.gx + self.sigma * range.lo,
            self.gx + self.sigma * range.hi,
        );
        Some((a.min(b), a.max(b)))
    }

    /// The meridian `(x(m·sin v), cr + m·cos v)` for `v` over `range`.
    fn arc_meridian(&self, cr: f64, m: f64, range: Interval) -> Meridian {
        // x = ox + s·m·sin v: with s = −1 the same arc with v negated.
        let (v0, v1) = if self.s > 0.0 {
            (range.lo, range.hi)
        } else {
            (-range.hi, -range.lo)
        };
        Meridian::Arc {
            cx: self.ox,
            cr,
            m,
            v0,
            v1,
        }
    }
}
