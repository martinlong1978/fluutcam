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
//! For the first bound below a plane face is not covered by pieces of its
//! own: within any X slab the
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
//! counts as under it, which only errs high (the check's first bound; the
//! bridges use the next one). Where X and A both change, a piece's slab and
//! A range are each its share of the whole move, so the move is searched by
//! branch and bound in pieces down to [`BRIDGE_STEP`].
//!
//! **The bound in the part's band** ([`Radii::need_in_band`], #104), for the
//! bridges. The part is a cylinder about the tool's axis, so a point meets it
//! at `t` only if `(x − x(t))² + (Y − y(t))² ≤ ρ²`, with
//! `Y = y·cos A − z·sin A = r·sin(γ − A)` its machine Y. With `d` the least
//! distance along X between the piece and the tool over `T`, that leaves
//! `|Y − y(t)| ≤ w = √(ρ² − d²) ≤ ρ`: over `T`, a **band** from the least
//! `y(t) − w` to the largest `y(t) + w`. The piece counts at the highest its
//! points in the slab and in the band come, over the A of `T`, by one of
//! these bounds (the least of those that apply, each being at least the true
//! height):
//!
//! - *The sector*: a point at angle `γ` of the piece's arc and radius at most
//!   `r` is at `φ = γ − A` from the top, with `φ` in the arc less the A
//!   range. [`sector_top`] is the highest such a point in the band can be,
//!   for all those `φ` at once. It is the only one for turned pieces, with
//!   the meridian's largest radius in the slab.
//! - *The cut hull*, at the middle `A` of `T`: the hull cut to the slab, then
//!   to the band ([`band_top`]). While A is within `δ` of that middle, a point
//!   at most `r` from the axis is within `e = r·δ` (an arc is longer than its
//!   chord) of where it is at the middle. So a point that is in the band at
//!   *any* A of `T` is, at the middle A, in the band grown by `e`, and is at
//!   most `e` higher than there: the hull is cut to the grown band and `e` is
//!   added. The same goes for the `g` that the piece stands off its hull.
//! - *The first bound*, without the band ([`Radii::z_max`]).
//!
//! Then, as above, no part whose bottom is above the largest bound meets the
//! model on the move. In particular:
//!
//! - **What comes into the band on the way.** Nothing is sampled: `T`, the
//!   band and the A range are intervals, and the pieces of the move that the
//!   search bounds cover it end to end. A feature beside the tool at both
//!   ends of a piece of the move, and under it for an instant between them, is
//!   in the band of that piece at an A of its range.
//! - **The inside of a plane face.** In an X slab the highest point of a
//!   plane face is on its boundary (above), but in a slab *and* a band it can
//!   be at a corner of the two, in the middle of the face. So here the face
//!   counts by its inside too: trapezoids that tile the region its trim loops
//!   bound ([`flat_pieces`]), grown by the trim chord for the slivers between
//!   the loops and the true edges. All other pieces hold all of their
//!   surface, not only its boundary. The highest point of a solid in a slab
//!   and a band is on its surface, so the surfaces are enough.
//! - **Rounding.** Bands are widened by [`BAND_EPS`] (1e-9 mm), far more than
//!   the rounding of a turned point; the height at a band's edge is the least
//!   of several lines each of which is above the hull, with its own rounding
//!   added ([`edge_top`]). The bridge is the safety distance above all this.
//! - **Never higher than the first bound.** Every piece's bound is at most its
//!   first one, and the answer is never above [`Radii::need`]: where the band
//!   takes no more than [`BRIDGE_TOL`] off that, it is that to the bit.
//! - **The stock** is not in the model's pieces: what earlier toolpaths and
//!   the moves before the gap left is a map of cells, with its own bound in
//!   the band ([`TopMap::top_in_band`](crate::stock::TopMap::top_in_band)).
//! - **What is not proven** keeps the first bound: a model with a coordinate
//!   that is not finite (+∞), and a move that turns A by a half turn or more,
//!   where a controller may go the other way round
//!   ([`short_turn`](super::short_turn)).

use super::{BRIDGE_STEP, BRIDGE_TOL};
use crate::cutter::geom::{Prim, QueryGeometry, curve_box, second_derivative_bounds, surface_box};
use crate::radial::{BAND_EPS, sector_top};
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
/// The most trapezoids the inside of one plane face is cut into.
const MAX_FLAT: usize = 16384;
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
    /// The largest radius of the pieces.
    reach: f64,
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
    /// The inside of a plane face: only [`Radii::need_in_band`] needs it
    /// (module notes).
    inside: bool,
    kind: Kind,
}

impl Piece {
    /// An upper bound of the piece's height at A from `al` to `ah`.
    fn quick(&self, al: f64, ah: f64) -> f64 {
        let c = self.arc.map_or(1.0, |(g0, g1)| maxcos(g0 - ah, g1 - al));
        self.r * c.max(0.0) + self.slack
    }

    /// As [`Piece::quick`], of its points at machine Y from `y0` to `y1`.
    fn quick_in(&self, (al, ah): (f64, f64), (y0, y1): (f64, f64)) -> f64 {
        let s = self.slack;
        sector_top(self.r, seen_from(self.arc, al, ah), (y0 - s, y1 + s)) + s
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

/// The angles from the top of the points at angles `arc` (`None`: any) as A
/// goes from `al` to `ah`.
fn seen_from(arc: Option<(f64, f64)>, al: f64, ah: f64) -> (f64, f64) {
    arc.map_or((-PI, PI), |(g0, g1)| (g0 - ah, g1 - al))
}

/// A move as the pieces see it: X, Y and A (radians) at its ends.
struct Move {
    xa: f64,
    xb: f64,
    ya: f64,
    yb: f64,
    aa: f64,
    ab: f64,
}

impl Move {
    fn new(a: &AxisPos, b: &AxisPos) -> Move {
        Move {
            xa: a.xyz.x(),
            xb: b.xyz.x(),
            ya: a.xyz.y(),
            yb: b.xyz.y(),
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
        let y = |t: f64| self.ya + t * (self.yb - self.ya);
        let a = |t: f64| self.aa + t * (self.ab - self.aa);
        Move {
            xa: x(t0),
            xb: x(t1),
            ya: y(t0),
            yb: y(t1),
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

    /// The Y range from `t0` to `t1`, low first.
    fn ys(&self, t0: f64, t1: f64) -> (f64, f64) {
        let (p, q) = (
            self.ya + t0 * (self.yb - self.ya),
            self.ya + t1 * (self.yb - self.ya),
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
        let reach = pieces.iter().find(|p| !p.inside).map_or(0.0, |p| p.r);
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
            reach: reach.max(1e-3),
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

    /// The model is nowhere farther from the axis than this between X `lo`
    /// and `hi`.
    pub(super) fn reach_near(&self, lo: f64, hi: f64) -> f64 {
        if self.unknown {
            return f64::INFINITY;
        }
        let bins = self.bin(lo) * SECTORS..(self.bin(hi) + 1) * SECTORS;
        let far = self.bin_r[bins.clone()].iter().zip(&self.bin_slack[bins]);
        far.map(|(r, slack)| r + slack).fold(0.0, f64::max)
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
        if self.unknown {
            return f64::INFINITY;
        }
        let small = |m: &Move| {
            (m.xb - m.xa).abs() <= BRIDGE_STEP && (m.ab - m.aa).abs() * self.reach <= BRIDGE_STEP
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
                if p.inside {
                    continue;
                }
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

    /// As [`Radii::need`], with each part as wide in Y as it is: what is
    /// beside a part at the A the move has there does not count for it.
    /// Never below the true need, and never above [`Radii::need`], which it
    /// is to the bit where the band leaves at most [`BRIDGE_TOL`] off it.
    ///
    /// The search is that of [`Radii::need`], with [`Radii::bound_in_band`]
    /// as its bound. A piece of a move whose tool goes along Y is halved
    /// until that is short too.
    pub(super) fn need_in_band(&self, a: &AxisPos, b: &AxisPos, parts: &[(f64, f64)]) -> f64 {
        let any = self.need(a, b, parts);
        if !any.is_finite() {
            return any;
        }
        let mv = Move::new(a, b);
        let small = |m: &Move| {
            (m.xb - m.xa).abs() <= BRIDGE_STEP
                && (m.yb - m.ya).abs() <= BRIDGE_STEP
                && (m.ab - m.aa).abs() * self.reach <= BRIDGE_STEP
        };
        let mut seen = Seen {
            at: vec![0; self.pieces.len()],
            stamp: 0,
        };
        let mut best = self
            .bound_in_band(&mv.part(0.0, 0.0), parts, &mut seen)
            .max(self.bound_in_band(&mv.part(1.0, 1.0), parts, &mut seen));
        let mut out = best;
        let mut stack = vec![(0.0f64, 1.0f64, 0u32)];
        while let Some((t0, t1, depth)) = stack.pop() {
            // Nothing to gain any more.
            if out.max(best) + BRIDGE_TOL >= any {
                return any;
            }
            let m = mv.part(t0, t1);
            let u = self.bound_in_band(&m, parts, &mut seen);
            if u <= best + BRIDGE_TOL || small(&m) || depth >= 40 {
                out = out.max(u);
                continue;
            }
            let tm = 0.5 * (t0 + t1);
            best = best.max(self.bound_in_band(&mv.part(tm, tm), parts, &mut seen));
            stack.push((tm, t1, depth + 1));
            stack.push((t0, tm, depth + 1));
        }
        let out = out.max(best);
        if out + BRIDGE_TOL >= any { any } else { out }
    }

    /// As [`Radii::bound`], of the points in each part's band along Y. The
    /// bins and pieces are ordered and left out in the same way, by the
    /// highest their sectors come within the widest part's band.
    fn bound_in_band(&self, mv: &Move, parts: &[(f64, f64)], seen: &mut Seen) -> f64 {
        if parts.is_empty() {
            return f64::NEG_INFINITY;
        }
        let low = parts.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
        let rho = parts.iter().map(|p| p.0).fold(0.0, f64::max);
        let (xl, xh) = mv.xs(0.0, 1.0);
        let (xl, xh) = (xl - rho, xh + rho);
        let n = self.bins.len() / SECTORS;
        if !(xh >= self.x0 && xl <= self.x0 + n as f64 * self.w) {
            return f64::NEG_INFINITY;
        }
        let (al, ah) = mv.angles(0.0, 1.0);
        let (yl, yh) = mv.ys(0.0, 1.0);
        let widest = (yl - rho, yh + rho);
        let sw = TAU / SECTORS as f64;
        let mut order: Vec<(f64, usize)> = Vec::new();
        for xb in self.bin(xl)..=self.bin(xh) {
            for k in 0..SECTORS {
                let at = xb * SECTORS + k;
                if self.bins[at].is_empty() {
                    continue;
                }
                let arc = (k as f64 * sw - ah, (k + 1) as f64 * sw - al);
                let s = self.bin_slack[at];
                let top = sector_top(self.bin_r[at], arc, (widest.0 - s, widest.1 + s));
                order.push((top + s, at));
            }
        }
        order.sort_by(|a, b| b.0.total_cmp(&a.0));
        seen.stamp += 1;
        let mut best = f64::NEG_INFINITY;
        for (ub, at) in order {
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
                if p.quick_in((al, ah), widest) - low <= best {
                    continue;
                }
                for &(rho, bottom) in parts {
                    if let Some(z) = self.z_max_in_band(p, mv, rho) {
                        best = best.max(z - bottom);
                    }
                }
            }
        }
        best
    }

    /// As [`Radii::z_max`], of the points of the piece within reach along Y
    /// too: within `√(ρ² − d²)` of the tool's axis, `d` the least distance
    /// along X from the piece to where the move has the tool.
    fn z_max_in_band(&self, p: &Piece, mv: &Move, rho: f64) -> Option<f64> {
        let any = self.z_max(p, mv, rho)?;
        let (t0, t1) = mv.within(p.x0 - rho, p.x1 + rho)?;
        let (al, ah) = mv.angles(t0, t1);
        let (xl, xh) = mv.xs(t0, t1);
        let (yl, yh) = mv.ys(t0, t1);
        let d = (p.x0 - xh).max(xl - p.x1).max(0.0);
        let w = (rho * rho - d * d).max(0.0).sqrt();
        let (yl, yh) = (yl - w, yh + w);
        let z = match p.kind {
            Kind::Hull { start, end, grow } => {
                let quick = p.quick_in((al, ah), (yl, yh));
                // Over the A range each point of the hull (at most `p.r` from
                // the axis) is within `e` of where it is at the middle A.
                let e = p.r * 0.5 * (ah - al);
                let g = grow + e;
                let ps = &self.pts[start as usize..end as usize];
                let x = (xl - rho - grow, xh + rho + grow);
                let top = band_top(ps, x, 0.5 * (al + ah), (yl - g, yh + g))? + g;
                quick.min(top)
            }
            Kind::Turned { m, arc, margin } => {
                let top = m.top(xl - rho - margin, xh + rho + margin)?;
                let band = (yl - margin, yh + margin);
                sector_top(top, seen_from(arc, al, ah), band) + margin
            }
            Kind::Everywhere => f64::INFINITY,
        };
        Some(z.min(any))
    }
}

/// The highest point at A `a` of the hull of `ps` cut to X from `x.0` to
/// `x.1` and to machine Y from `y.0` to `y.1` (`None` when the cut is
/// empty).
///
/// The hull cut along X is the hull of the points between the planes and of
/// where the segments between two points cross them, as in [`hull_top`];
/// turned by `a` and seen along X it is the hull of those points in the
/// (Y, Z) plane. If its highest point is outside the band, the highest in the
/// band is on the band's near edge ([`edge_top`]), the hull being convex.
fn band_top(ps: &[Point3], x: (f64, f64), a: f64, y: (f64, f64)) -> Option<f64> {
    let (s, c) = libm::sincos(a);
    let (y0, y1) = (y.0 - BAND_EPS, y.1 + BAND_EPS);
    let mut flat: Vec<(f64, f64)> = Vec::with_capacity(2 * ps.len());
    let mut add = |y: f64, z: f64| flat.push((y * c - z * s, y * s + z * c));
    for (i, p) in ps.iter().enumerate() {
        if p.x() >= x.0 && p.x() <= x.1 {
            add(p.y(), p.z());
        }
        for q in &ps[i + 1..] {
            for k in [x.0, x.1] {
                if (p.x() - k) * (q.x() - k) < 0.0 {
                    let t = (k - p.x()) / (q.x() - p.x());
                    add(p.y() + t * (q.y() - p.y()), p.z() + t * (q.z() - p.z()));
                }
            }
        }
    }
    let &(hy, hz) = flat.iter().max_by(|p, q| p.1.total_cmp(&q.1))?;
    if hy < y0 {
        edge_top(&flat, y0, 1.0)
    } else if hy > y1 {
        edge_top(&flat, y1, -1.0)
    } else {
        Some(hz)
    }
}

/// The highest point of the hull of the (Y, Z) points `ps` where Y is `k`;
/// `None` when they are all on one side of it. `side` is 1 when the hull's
/// highest point is at a smaller Y, −1 when at a larger one.
///
/// For any slope `m`, every point of the hull is on or below the line of that
/// slope through the point of `ps` that is highest over it, so that line's
/// height at `k` is an upper bound; the least over all slopes is the hull's
/// own height. The search takes the line through a point on each side, and
/// while a point is above it swaps it in. The answer is the lowest line seen,
/// so it is an upper bound wherever the search stops.
fn edge_top(ps: &[(f64, f64)], k: f64, side: f64) -> Option<f64> {
    // Steeper than this only the rounding grows.
    const STEEP: f64 = 1e6;
    // Points on the near side (with the highest point) and the far side.
    let highest = |near: bool| {
        ps.iter()
            .filter(|p| ((k - p.0) * side > 0.0) == near)
            .max_by(|p, q| p.1.total_cmp(&q.1))
            .copied()
    };
    let mut far = highest(false)?;
    let Some(mut near) = highest(true) else {
        return Some(far.1);
    };
    let size = ps
        .iter()
        .map(|p| p.0.abs().max(p.1.abs()))
        .fold(k.abs(), f64::max);
    let mut best = f64::INFINITY;
    for _ in 0..64 {
        let m = ((far.1 - near.1) / (far.0 - near.0)).clamp(-STEEP, STEEP);
        let m = if m.is_finite() { m } else { 0.0 };
        let over = |p: &(f64, f64)| p.1 + m * (k - p.0);
        let top = ps
            .iter()
            .max_by(|p, q| over(p).total_cmp(&over(q)))
            .copied()?;
        let round = 1e-15 * size * (1.0 + m.abs());
        let was = best;
        best = best.min(over(&top) + round);
        if over(&top) <= over(&near).max(over(&far)) + round || best >= was {
            break;
        }
        if (k - top.0) * side > 0.0 {
            near = top;
        } else {
            far = top;
        }
    }
    Some(best)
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
            inside: false,
            kind: Kind::Everywhere,
        });
    }

    /// A piece within `grow` of the hull of `ps`.
    fn hull(&mut self, ps: &[Point3], grow: f64) {
        self.hull_of(ps, grow, false);
    }

    fn hull_of(&mut self, ps: &[Point3], grow: f64, inside: bool) {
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
            inside,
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
            inside: false,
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
                    // Its inside, for the bounds in a band. The face's true
                    // edges stand off the loops by at most the trim chord.
                    let loops: Vec<&[Uvp]> = f.rim.iter().map(|r| r.pts.as_slice()).collect();
                    for ps in flat_pieces(&loops, MAX_FLAT, &|u, v| s.eval(u, v)) {
                        self.hull_of(&ps, chord, true);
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

/// A point `(u, v, S(u, v))` of a trim loop.
type Uvp = (f64, f64, Point3);
/// `S(u, v)`.
type Eval2<'a> = dyn Fn(f64, f64) -> Point3 + 'a;

/// The closed trim loops of a plane, cut into pieces whose hulls cover the region they bound (even–odd, as
/// [`Trim`](crate::cutter::trim::Trim) has it).
///
/// Between two neighbouring values of `u` of the loops' points no segment
/// starts or ends, so the segments there cut the strip into trapezoids that
/// are inside and outside by turns: the pieces are the inside ones, exactly.
/// Where the segments cross each other or do not pair up, the hull of them
/// all is the piece. When there would be more than `max` pieces, the region
/// is covered by 256 strips instead, each from its lowest to its highest `v`.
/// Values of `u` within 1e-9 count as one.
fn flat_pieces(loops: &[&[Uvp]], max: usize, point: &Eval2) -> Vec<Vec<Point3>> {
    const SAME: f64 = 1e-9;
    // Segments from the smaller u to the larger; none along v.
    let mut segs: Vec<(Uvp, Uvp)> = Vec::new();
    let mut us: Vec<f64> = Vec::new();
    for l in loops {
        for w in l.windows(2) {
            us.extend([w[0].0, w[1].0]);
            if (w[0].0 - w[1].0).abs() > SAME {
                segs.push(if w[0].0 < w[1].0 {
                    (w[0], w[1])
                } else {
                    (w[1], w[0])
                });
            }
        }
    }
    segs.sort_by(|p, q| p.0.0.total_cmp(&q.0.0));
    us.sort_by(f64::total_cmp);
    us.dedup_by(|b, a| *b - *a <= SAME);
    let at = |(p, q): &(Uvp, Uvp), u: f64| -> (f64, Point3) {
        let t = ((u - p.0) / (q.0 - p.0)).clamp(0.0, 1.0);
        (p.1 + t * (q.1 - p.1), p.2.lerp(q.2, t))
    };
    let mut out: Vec<Vec<Point3>> = Vec::new();
    let mut next = 0;
    let mut open: Vec<(Uvp, Uvp)> = Vec::new();
    for w in us.windows(2) {
        let (a, b) = (w[0], w[1]);
        while next < segs.len() && segs[next].0.0 <= a + SAME {
            open.push(segs[next]);
            next += 1;
        }
        open.retain(|s| s.1.0 >= b - SAME);
        let mut row: Vec<[(f64, Point3); 2]> = open.iter().map(|s| [at(s, a), at(s, b)]).collect();
        row.sort_by(|p, q| (p[0].0 + p[1].0).total_cmp(&(q[0].0 + q[1].0)));
        let ordered = row
            .windows(2)
            .all(|r| r[0][0].0 <= r[1][0].0 + SAME && r[0][1].0 <= r[1][1].0 + SAME);
        if ordered && row.len().is_multiple_of(2) {
            for r in row.chunks(2) {
                out.push(vec![r[0][0].1, r[0][1].1, r[1][0].1, r[1][1].1]);
            }
        } else {
            out.push(row.iter().flat_map(|r| [r[0].1, r[1].1]).collect());
        }
        if out.len() > max {
            return flat_strips(&segs, &us, point);
        }
    }
    out
}

/// [`flat_pieces`] in at most 256 strips.
fn flat_strips(segs: &[(Uvp, Uvp)], us: &[f64], point: &Eval2) -> Vec<Vec<Point3>> {
    const N: usize = 256;
    let (lo, hi) = (us[0], us[us.len() - 1]);
    let w = (hi - lo) / N as f64;
    // Per strip, the loops' points with the lowest and the highest v at each
    // of its sides and inside it: the corners of a box round them, from the
    // plane's own axes.
    let mut range = vec![(f64::INFINITY, f64::NEG_INFINITY); N];
    for (p, q) in segs {
        let k = |u: f64| (((u - lo) / w).floor().max(0.0) as usize).min(N - 1);
        // One strip more each side, against rounding.
        let (k0, k1) = (k(p.0).saturating_sub(1), (k(q.0) + 1).min(N - 1));
        for (i, r) in range.iter_mut().enumerate().take(k1 + 1).skip(k0) {
            let (a, b) = (lo + i as f64 * w, lo + (i + 1) as f64 * w);
            for u in [a, b] {
                let t = ((u - p.0) / (q.0 - p.0)).clamp(0.0, 1.0);
                let v = p.1 + t * (q.1 - p.1);
                *r = (r.0.min(v), r.1.max(v));
            }
        }
    }
    range
        .iter()
        .enumerate()
        .filter(|(_, r)| r.0 <= r.1)
        .map(|(i, r)| {
            let (a, b) = (lo + i as f64 * w, lo + (i + 1) as f64 * w);
            vec![point(a, r.0), point(b, r.0), point(a, r.1), point(b, r.1)]
        })
        .collect()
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

#[cfg(test)]
mod tests {
    use super::*;

    fn point(u: f64, v: f64) -> Point3 {
        Point3::new(u, v, 0.0)
    }

    fn ring(ps: &[(f64, f64)]) -> Vec<Uvp> {
        let mut out: Vec<Uvp> = ps.iter().map(|&(u, v)| (u, v, point(u, v))).collect();
        out.push(out[0]);
        out
    }

    /// Whether `p` is in the hull of `ps` (in XY, to 1e-9).
    fn holds(ps: &[Point3], p: (f64, f64)) -> bool {
        // The hull's top and bottom at the point's X.
        let flat: Vec<(f64, f64)> = ps.iter().map(|q| (q.x(), q.y())).collect();
        let down: Vec<(f64, f64)> = flat.iter().map(|q| (q.0, -q.1)).collect();
        let top = |f: &[(f64, f64)]| edge_top(f, p.0, 1.0);
        match (top(&flat), top(&down)) {
            (Some(t), Some(b)) => {
                flat.iter().any(|q| q.0 <= p.0 + 1e-9) && p.1 <= t + 1e-9 && -p.1 <= b + 1e-9
            }
            _ => false,
        }
    }

    #[test]
    fn a_flat_face_is_cut_into_the_trapezoids_that_tile_it() {
        // An L with a round hole in one arm and a square one in the other.
        let l = ring(&[
            (0.0, 0.0),
            (40.0, 0.0),
            (40.0, 12.0),
            (14.0, 12.0),
            (14.0, 30.0),
            (0.0, 30.0),
        ]);
        let hole: Vec<(f64, f64)> = (0..40)
            .map(|k| {
                let (s, c) = libm::sincos(-TAU * k as f64 / 40.0);
                (30.0 + 4.0 * c, 6.0 + 4.0 * s)
            })
            .collect();
        let (hole, square) = (
            ring(&hole),
            ring(&[(3.0, 20.0), (3.0, 26.0), (9.0, 26.0), (9.0, 20.0)]),
        );
        let loops: [&[Uvp]; 3] = [&l, &hole, &square];
        let inside = |u: f64, v: f64| {
            let mut odd = false;
            for r in loops {
                for w in r.windows(2) {
                    let (p, q) = (w[0], w[1]);
                    if (p.0 > u) != (q.0 > u) && v < p.1 + (u - p.0) / (q.0 - p.0) * (q.1 - p.1) {
                        odd = !odd;
                    }
                }
            }
            odd
        };
        let exact = flat_pieces(&loops, MAX_FLAT, &point);
        let coarse = flat_pieces(&loops, 1, &point);
        assert!(exact.len() > 1 && coarse.len() == 256, "{}", coarse.len());
        // The trapezoids have the region's own area.
        let area = |loops: &[&[Uvp]]| -> f64 {
            loops
                .iter()
                .map(|l| {
                    l.windows(2)
                        .map(|w| 0.5 * (w[0].0 * w[1].1 - w[1].0 * w[0].1))
                        .sum::<f64>()
                })
                .sum()
        };
        let cut: f64 = exact
            .iter()
            .map(|p| 0.5 * (p[1].x() - p[0].x()) * ((p[2].y() - p[0].y()) + (p[3].y() - p[1].y())))
            .sum();
        assert!((cut - area(&loops)).abs() < 1e-9, "{cut} {}", area(&loops));
        // Every point of the region is in a piece, and with the trapezoids
        // no point well outside it is.
        for i in 0..=120 {
            for j in 0..=90 {
                let (u, v) = (0.0101 + i as f64 / 3.0, 0.0103 + j as f64 / 3.0);
                let is = inside(u, v);
                let found = |ps: &[Vec<Point3>]| ps.iter().any(|p| holds(p, (u, v)));
                assert_eq!(found(&exact), is, "{u} {v}");
                assert!(!is || found(&coarse), "{u} {v}");
            }
        }
    }

    #[test]
    fn the_band_cuts_a_hull_at_its_edges() {
        // A square standing on its corner: top (0, 10), sides (±10, 0).
        let sq = [
            Point3::new(0.0, 0.0, 10.0),
            Point3::new(0.0, 10.0, 0.0),
            Point3::new(0.0, 0.0, -10.0),
            Point3::new(0.0, -10.0, 0.0),
        ];
        let x = (-1.0, 1.0);
        let top = |a: f64, y: (f64, f64)| band_top(&sq, x, a, y);
        assert_eq!(top(0.0, (-1.0, 2.0)), Some(10.0));
        for (y, want) in [((4.0, 6.0), 6.0), ((-9.0, -3.0), 7.0), ((9.5, 20.0), 0.5)] {
            let got = top(0.0, y).unwrap();
            assert!((got - want).abs() < 1e-8, "{got} {want}");
        }
        assert_eq!(top(0.0, (10.1, 12.0)), None);
        // Turned by 45° it lies flat: the same height all over.
        let got = top(0.25 * PI, (3.0, 4.0)).unwrap();
        assert!((got - 50f64.sqrt()).abs() < 1e-8, "{got}");
        // An upright side: just past it nothing, on it its top.
        let got = top(0.25 * PI, (50f64.sqrt(), 20.0)).unwrap();
        assert!((got - 50f64.sqrt()).abs() < 1e-8, "{got}");
        assert_eq!(top(0.25 * PI, (50f64.sqrt() + 1e-6, 20.0)), None);
    }

    #[test]
    fn a_sector_counts_at_its_highest_point_in_the_band() {
        use crate::radial::sector_top;
        // Against every point of the sector on a fine grid.
        let mut lcg = crate::cutter::synth::Lcg(3);
        for _ in 0..2000 {
            let mut u = || lcg.uniform();
            let r = 1.0 + 20.0 * u();
            let p0 = 40.0 * (u() - 0.5);
            let p1 = p0 + 7.0 * u() * u();
            let y0 = 50.0 * (u() - 0.5);
            let y1 = y0 + 20.0 * u() * u();
            let got = sector_top(r, (p0, p1), (y0, y1));
            let mut want = 0.0f64;
            for i in 0..=100 {
                let (s, c) = libm::sincos(p0 + (p1 - p0) * i as f64 / 100.0);
                for j in 0..=50 {
                    let d = r * j as f64 / 50.0;
                    if (y0..=y1).contains(&(d * s)) {
                        want = want.max(d * c);
                    }
                }
            }
            assert!(got >= want - 1e-12 && got <= r, "{got} {want}");
        }
    }
}
