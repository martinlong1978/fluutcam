// SPDX-License-Identifier: MIT OR Apache-2.0

//! Constant-Z CL contours (waterlines) from the drop function (D07 §7,
//! D09 §4.4).
//!
//! The contour at level z is the boundary of {τ > z}, where τ(x, y) is the
//! tip height of the drop with the axis through (x, y). It is found
//! without a plane section, so it is exact for any tool and wall shape:
//!
//! - **Seeds.** Lines along X across the region, at most `R/2` apart. Each
//!   line's τ profile is sampled once (chords within `tol/4`); every level
//!   crossing on a line is a seed. One profile serves every level.
//! - **Tracing.** Step along the contour, then correct along the contact
//!   direction (the unit XY vector from the axis to the contact, along
//!   which τ rises) by a bracketed root search to [`CUTOFF`]. No gradient is
//!   needed, so a flat tool against a wall, where τ jumps, is traced too.
//!   Each point is on the τ ≤ z side.
//! - **What the seed lines miss.** [`Waterline::seek`] looks between them for
//!   low bumps and for small pockets.
//! - **Tangent levels (CH-03).** A level at the Z of a horizontal face
//!   makes τ = z on an area. Every level is classified against z + δ
//!   ([`DELTA`]): the section just above.

use crate::cutter::Cutter;
use crate::drive::nest;
use crate::follow::{CUTOFF, Drive, LoopDrive};
use crate::layout::layout_even;
use crate::monitor::Steps;
use crate::region::{Inside, Loop2, Region2, Seg2, Vertex, seg_distance};
use crate::surface::{Probe, Side, SurfaceQuery};
use fluut_geom::{Point2, Vec2};
use rayon::prelude::*;
use std::f64::consts::FRAC_PI_2;

mod seek;
pub use seek::{Closely, Spot};

/// A probe this far above the level just inside the contour is on top of a
/// cliff (τ jumps), mm.
const CLIFF: f64 = 1e-3;
/// Levels are classified against z + δ (CH-03), mm.
pub const DELTA: f64 = 1e-6;
/// Most points one contour may have (a guard against a runaway trace).
const MAX_POINTS: usize = 2_000_000;
/// Most consecutive points at the smallest step: a kink takes a few, a
/// spot the trace cannot follow (a missed drop) takes many.
const MAX_TINY: usize = 64;
/// Classifying drops are exact within `WINDOW · max_step` of the level
/// and stop early beyond it.
const WINDOW: f64 = 4.0;

/// One contour point: on the τ ≤ z side within [`CUTOFF`] of the boundary,
/// with the slope and drive flag of the contact just inside.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct WPoint {
    pub p: Point2,
    pub slope: f64,
    pub drive: bool,
    /// Unit XY normal towards the material ({τ > z}).
    pub n: Vec2,
}

/// How an open contour ends.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum End {
    /// On the region boundary.
    Region,
    /// Tracing gave up inside the region (`cam.<type>.outline_lost`).
    Lost,
}

/// A traced contour, in climb order: the material on the right.
#[derive(Clone, PartialEq, Debug)]
pub struct Contour {
    pub pts: Vec<WPoint>,
    /// Closed loops repeat the first point at the end.
    pub closed: bool,
    /// For open contours: how the start and the end were reached.
    pub ends: (End, End),
}

impl Contour {
    /// Where the trace stopped inside the region.
    pub fn stops(&self) -> Vec<Point2> {
        let n = self.pts.len();
        if self.closed || n == 0 {
            return Vec::new();
        }
        [(self.ends.0, 0), (self.ends.1, n - 1)]
            .into_iter()
            .filter(|(e, _)| *e == End::Lost)
            .map(|(_, i)| self.pts[i].p)
            .collect()
    }

    /// Whether the trace stopped inside the region at either end.
    pub fn lost(&self) -> bool {
        !self.stops().is_empty()
    }
}

/// Where the tool may stand at a level ([`Waterline::reach`]).
#[derive(Clone, Debug)]
pub struct Reach {
    /// The region without the material, by the contours that are whole.
    pub region: Region2,
    /// The contours that are not. `region` takes no account of them, so it
    /// is wrong wherever one of them passes.
    pub broken: Vec<Contour>,
}

impl Reach {
    /// A place on each broken contour: where it stops, if it does.
    pub fn places(&self) -> impl Iterator<Item = Point2> + '_ {
        (self.broken.iter())
            .filter_map(|c| c.stops().first().copied().or(c.pts.first().map(|w| w.p)))
    }

    /// A place where a broken contour passes through `area` or along its
    /// edge (within `tol`): an end of the contour, if one is there.
    pub fn broken_in(&self, area: &Region2, tol: f64) -> Option<Point2> {
        let at = |p: Point2| area.contains(p) != Inside::Out || area.boundary_distance(p) <= tol;
        self.broken.iter().find_map(|c| {
            let on = c.pts.iter().map(|w| w.p).find(|&p| at(p)).or_else(|| {
                (c.pts.windows(2)).find_map(|w| {
                    let d = w[1].p - w[0].p;
                    let hits = area.clip_line(w[0].p, d);
                    hits.iter()
                        .find(|&&(a, b)| a <= 1.0 && b >= 0.0)
                        .map(|&(a, _)| w[0].p + d * a.max(0.0))
                })
            })?;
            let stops = c.stops();
            let near = |p: &&Point2| at(**p);
            Some(*stops.iter().find(near).or(stops.first()).unwrap_or(&on))
        })
    }
}

/// The τ profile of one seed line.
#[derive(Clone, Debug)]
struct SeedLine {
    y: f64,
    /// `(x, τ)` in order, τ = −∞ where nothing is under the tool.
    prof: Vec<(f64, f64)>,
}

/// The slope and the drive flag of the wall beside the tool with its axis at
/// `p` and its tip at `z`, where the tip just inside, along `n`, is at `tip`.
/// `None` unless that is a cliff (τ jumps: a vertical wall). The probe there
/// touches the top of the wall, so they come from the wall face at the level:
/// the tool's side is at it when it is within the tolerance `tol`. The faces
/// of a real part meet only within a model gap, and the tool may be held off
/// the wall by one that stands out over it (#265). Where the wall goes back
/// below, as at a rounded lower edge, they are those of the lowest place above
/// the level that the side is at, a quarter of the radius at a time.
pub(crate) fn wall(
    q: &SurfaceQuery,
    p: Point2,
    n: Vec2,
    tip: f64,
    z: f64,
    tol: f64,
) -> Option<(f64, bool)> {
    if tip <= z + CLIFF {
        return None;
    }
    let step = 0.25 * q.radius();
    let n_up = ((tip - z) / step) as usize;
    (0..=n_up).find_map(|i| q.wall_at(p, n, z + i as f64 * step, tol))
}

/// Waterlines of one surface query over a region.
#[derive(Debug)]
pub struct Waterline<'a> {
    pub q: &'a SurfaceQuery<'a>,
    pub region: &'a Region2,
    pub tol: f64,
    /// Longest step along a contour and between profile samples.
    pub max_step: f64,
    /// Progress and cancel: a step per seed line and per level.
    steps: Option<&'a Steps<'a>>,
    /// Material on the contour over a length up to this is passed over: the
    /// tool goes at most `tol/4` into it.
    pinch: f64,
    lines: Vec<SeedLine>,
    y0: f64,
    dy: f64,
}

impl<'a> Waterline<'a> {
    /// How many seed lines [`Waterline::new`] samples over `region`.
    pub fn seed_lines(region: &Region2, spacing: f64) -> u64 {
        if region.is_empty() {
            return 0;
        }
        let (lo, hi) = region.bbox();
        layout_even(lo.y(), hi.y(), spacing).len() as u64
    }

    /// Samples the seed lines. `spacing` is the largest gap between them.
    /// `steps` counts a step per seed line and per level of
    /// [`Waterline::levels`], and stops the work when cancelled.
    pub fn new(
        q: &'a SurfaceQuery<'a>,
        region: &'a Region2,
        tol: f64,
        max_step: f64,
        spacing: f64,
        steps: Option<&'a Steps<'a>>,
    ) -> Waterline<'a> {
        let mut w = Waterline {
            q,
            region,
            tol,
            max_step,
            steps,
            pinch: pinch(q.cutter(), tol).min(max_step),
            lines: Vec::new(),
            y0: 0.0,
            dy: 1.0,
        };
        if region.is_empty() {
            return w;
        }
        let (lo, hi) = region.bbox();
        let ys = layout_even(lo.y(), hi.y(), spacing);
        if ys.len() > 1 {
            w.dy = ys[1] - ys[0];
        }
        w.y0 = ys[0];
        // Lines are independent: in parallel, collected in order (D01 §6).
        let lines: Vec<SeedLine> = ys
            .par_iter()
            .map(|&y| {
                w.tick();
                let mut prof = Vec::new();
                for (t0, t1) in region.clip_line(Point2::new(0.0, y), Vec2::new(1.0, 0.0)) {
                    if t1 - t0 <= CUTOFF {
                        continue;
                    }
                    // A span boundary is not a crossing: separate spans by NaN.
                    if !prof.is_empty() {
                        prof.push((f64::NAN, f64::NAN));
                    }
                    w.profile(y, t0, t1, &mut prof);
                }
                SeedLine { y, prof }
            })
            .collect();
        w.lines = lines;
        w
    }

    /// The contours of each level of `zs`, in parallel, in the order of
    /// `zs` (D01 §6: levels are independent).
    pub fn levels(&self, zs: &[f64]) -> Vec<Vec<Contour>> {
        zs.par_iter()
            .map(|&z| {
                let c = self.level(z);
                self.tick();
                c
            })
            .collect()
    }

    /// The contours of a level the caller adds to the planned ones, and
    /// counts itself.
    pub fn extra_level(&self, z: f64) -> Vec<Contour> {
        self.check();
        self.level(z)
    }

    fn tick(&self) {
        if let Some(s) = self.steps {
            s.tick();
        }
    }

    fn check(&self) {
        if let Some(s) = self.steps {
            s.check();
        }
    }

    /// The tip height at `p`. Looks for a cancel, as [`Waterline::side`]
    /// does: every long loop here takes drops, so none runs on after one.
    fn tau(&self, p: Point2) -> f64 {
        self.check();
        self.q
            .drop(p.x(), p.y())
            .map_or(f64::NEG_INFINITY, |h| h.tip)
    }

    /// Adaptive τ profile of `y` over `[x0, x1]`.
    fn profile(&self, y: f64, x0: f64, x1: f64, out: &mut Vec<(f64, f64)>) {
        let a = (x0, self.tau(Point2::new(x0, y)));
        let b = (x1, self.tau(Point2::new(x1, y)));
        out.push(a);
        let mut stack = vec![(a, b)];
        while let Some((a, b)) = stack.pop() {
            let len = b.0 - a.0;
            let mx = 0.5 * (a.0 + b.0);
            let split = if len > self.max_step {
                true
            } else if len <= 0.25 * self.tol {
                false
            } else {
                let m = self.tau(Point2::new(mx, y));
                let dev = if a.1.is_finite() && b.1.is_finite() && m.is_finite() {
                    (m - 0.5 * (a.1 + b.1)).abs()
                } else if a.1.is_finite() == b.1.is_finite() && a.1.is_finite() == m.is_finite() {
                    0.0
                } else {
                    f64::INFINITY
                };
                dev > 0.25 * self.tol
            };
            if split {
                let m = (mx, self.tau(Point2::new(mx, y)));
                stack.push((m, b));
                stack.push((a, m));
            } else {
                out.push(b);
            }
        }
    }

    /// The side of level `z` at `p` (classified at z + δ), with τ − (z + δ)
    /// clamped to the window.
    fn side(&self, p: Point2, z: f64) -> Side {
        self.check();
        self.q
            .above(p.x(), p.y(), z + DELTA, WINDOW * self.max_step)
    }

    /// The boundary on the segment from `inn` (inside) to `out` (outside),
    /// to [`CUTOFF`]: the outside end and the full probe at the inside
    /// end.
    ///
    /// Regula falsi on τ − z (Illinois), with bisection when it stalls. At
    /// a cliff (the tip far above the level, so τ jumps) the inside end's
    /// contact `P` holds the tip up until it leaves the footprint, so the
    /// boundary is no nearer `out` than where |axis − P| = R. The trial is
    /// just beyond that point: outside, it closes the bracket at once;
    /// inside, its contact gives the next such point.
    fn bisect(
        &self,
        mut inn: Point2,
        mut out: Point2,
        z: f64,
        si: Side,
        so: Side,
    ) -> Option<(Point2, Probe)> {
        let (mut gin, mut gout) = (si.g, so.g);
        let mut cin = si.contact;
        let w = WINDOW * self.max_step;
        let mut side = 0i32;
        let mut width = (out - inn).length();
        let mut stall = 0;
        // Cliff steps, while those that land inside move the inside end by
        // less than half the move before (a steep wall, not a cliff: its
        // contact slides as the axis moves, and the steps barely shrink).
        let mut cliffs = true;
        let mut moved = f64::INFINITY;
        while (out - inn).length() > CUTOFF {
            let d = out - inn;
            let len = d.length();
            let cliff = cin.filter(|_| gin >= w && cliffs).and_then(|p| {
                let s = exit(inn, d * (1.0 / len), p, self.q.radius())?;
                (s > 0.5 * CUTOFF && s < len - 0.5 * CUTOFF).then_some(s / len)
            });
            let frac = if let Some(f) = cliff {
                f + 0.45 * CUTOFF / len
            } else if stall >= 2 || !(gin > 0.0 && gout <= 0.0) {
                0.5
            } else {
                (gin / (gin - gout)).clamp(0.05, 0.95)
            };
            let m = inn + d * frac;
            let sm = self.side(m, z);
            if sm.inside {
                if cliff.is_some() {
                    let mv = (m - inn).length();
                    cliffs = mv < 0.5 * moved;
                    moved = mv;
                }
                inn = m;
                gin = sm.g;
                cin = sm.contact;
                if side == 1 {
                    gout *= 0.5;
                }
                side = 1;
            } else {
                out = m;
                gout = sm.g.min(0.0);
                if side == -1 {
                    gin *= 0.5;
                }
                side = -1;
                if let (Some(f), Some(p)) = (cliff, cin) {
                    // Just inside the exit point P still holds the tip up.
                    let q = inn + d * (f - 0.45 * CUTOFF / len).max(0.0);
                    if self
                        .q
                        .tip_touching(q.x(), q.y(), p)
                        .is_some_and(|t| t > z + DELTA)
                    {
                        inn = q;
                    }
                }
            }
            let w = (out - inn).length();
            if w > 0.5 * width {
                stall += 1;
            } else {
                stall = 0;
                width = w;
            }
        }
        Some((out, self.q.probe(inn.x(), inn.y())?))
    }

    /// The boundary on the line through `c` along `dir` (unit, towards the
    /// material), within `reach` of `c`. A Newton step on τ − z first: τ
    /// rises at tan β along the contact direction, so where the probe at
    /// `c` is exact and not a cliff the root is about −(τ − z) / tan β
    /// away. A bracket of ±5 % around it, or else one grown from `guess`
    /// by doubling, then [`Waterline::bisect`].
    fn locate(
        &self,
        c: Point2,
        dir: Vec2,
        z: f64,
        guess: f64,
        reach: f64,
    ) -> Option<(Point2, Probe)> {
        let sc = self.side(c, z);
        // Towards the boundary.
        let sign = if sc.inside { -1.0 } else { 1.0 };
        let at = |s: f64| c + dir * s;
        let newton = sc.probe.and_then(|pr| {
            let along = pr.toward.dot(dir);
            if along < 0.5 || pr.slope < 1e-3 || pr.slope > FRAC_PI_2 - 1e-6 {
                return None;
            }
            let s = -sc.g / (libm::tan(pr.slope) * along);
            (s * sign >= 0.0 && s.abs() <= reach).then_some(s)
        });
        // The last point on c's side and the first beyond.
        let mut near = (0.0, sc);
        let mut far: Option<(f64, Side)> = None;
        let mut step = guess.max(4.0 * CUTOFF);
        if let Some(sn) = newton {
            let e = (0.05 * sn.abs()).max(4.0 * CUTOFF);
            let s1 = sn + sign * e;
            let a1 = self.side(at(s1), z);
            if a1.inside != sc.inside {
                far = Some((s1, a1));
                let s0 = sn - sign * e;
                if s0 * sign > 0.0 {
                    let a0 = self.side(at(s0), z);
                    if a0.inside == sc.inside {
                        near = (s0, a0);
                    } else {
                        far = Some((s0, a0));
                    }
                }
            } else {
                near = (s1, a1);
                step = step.max(e);
            }
        }
        while far.is_none() {
            let s = near.0 + sign * step;
            if s.abs() > reach * (1.0 + 1e-12) {
                return None;
            }
            let a = self.side(at(s), z);
            if a.inside != sc.inside {
                far = Some((s, a));
            } else {
                near = (s, a);
                step *= 2.0;
            }
        }
        let far = far?;
        let (inn, out) = if sc.inside { (near, far) } else { (far, near) };
        self.bisect(at(inn.0), at(out.0), z, inn.1, out.1)
    }

    /// The boundary on the circle of radius `r` about `p`, searched from
    /// the open side (−`n`) through the travel direction `t` to the
    /// material side (`n`): the fallback at inside corners, where the line
    /// along `n` runs parallel to the next wall.
    fn around(&self, p: Point2, t: Vec2, n: Vec2, r: f64, z: f64) -> Option<(Point2, Probe)> {
        const K: usize = 16;
        let at = |th: f64| {
            let (s, c) = libm::sincos(th);
            p + (t * c + n * s) * r
        };
        let half = std::f64::consts::FRAC_PI_2;
        let mut prev = (-half, self.side(at(-half), z).inside);
        for i in 1..=K {
            let th = -half + std::f64::consts::PI * i as f64 / K as f64;
            let cur = (th, self.side(at(th), z).inside);
            if !prev.1 && cur.1 {
                let (mut lo, mut hi) = (prev.0, cur.0);
                while (at(hi) - at(lo)).length() > CUTOFF {
                    let m = 0.5 * (lo + hi);
                    if self.side(at(m), z).inside {
                        hi = m;
                    } else {
                        lo = m;
                    }
                }
                let q = at(hi);
                return Some((at(lo), self.q.probe(q.x(), q.y())?));
            }
            prev = cur;
        }
        None
    }

    /// Whether the chord from `a` to `b`, which leaves the contour by up
    /// to `sag` on the material side (`n`), meets no other material: the
    /// outline of a second wall that the trace would step over. Material
    /// over a length up to [`Waterline::pinch`] may be missed.
    fn chord_clear(&self, a: Point2, b: Point2, n: Vec2, sag: f64, z: f64) -> bool {
        let d = b - a;
        let len = d.length();
        let k = (len / self.pinch).ceil() as usize;
        // Just off the contour, on the open side.
        let off = n * (-1.5 * sag - (0.02 * self.tol).min(1e-3 * len));
        (1..k).all(|i| {
            let p = a + d * (i as f64 / k as f64) + off;
            !self
                .q
                .above(p.x(), p.y(), z + DELTA, 0.25 * self.tol)
                .inside
        })
    }

    /// The contour beyond other material on the line ahead of `cur`, no
    /// longer than [`Waterline::pinch`]: two walls whose outlines overlap by
    /// `tol/4` at most.
    fn over_pinch(&self, cur: &WPoint, t: Vec2, z: f64) -> Option<WPoint> {
        let mut l = self.pinch;
        for _ in 0..4 {
            if let Some((p, pin)) = self.locate(cur.p + t * l, cur.n, z, 0.25 * self.tol, l) {
                let nxt = self.point(p, &pin, cur.n, z);
                let d = nxt.p - cur.p;
                let len = d.length();
                let turn = libm::atan2(cur.n.perp_dot(nxt.n), cur.n.dot(nxt.n));
                if d.dot(t) > 0.5 * len
                    && len <= 1.1 * self.pinch
                    && 0.125 * len * libm::fabs(turn) <= 0.26 * self.tol
                {
                    return Some(nxt);
                }
            }
            l *= 0.5;
        }
        None
    }

    /// The next wall round an inside corner at `cur`, where the outlines of
    /// two walls cross and the contour turns back by more than a step along
    /// `t` can follow (up to a half turn, in the cusp between two walls
    /// little less than the tool's width apart). The open side narrows to
    /// nothing ahead, so a line from `cur` a little to the open side of `t`
    /// meets the other wall, and stays in the open until it does.
    fn corner(&self, cur: &WPoint, t: Vec2, z: f64) -> Option<WPoint> {
        // `t` is as good as the contact direction, a few 1e-4 rad.
        for tilt in [2e-3, 0.05, 0.3, 0.8] {
            let (sn, cs) = libm::sincos(tilt);
            let u = t * cs - cur.n * sn;
            let mut near = (cur.p, self.side(cur.p, z));
            if near.1.inside {
                return None;
            }
            let mut s = 8.0 * CUTOFF;
            while s <= 4.0 * self.tol {
                let m = cur.p + u * s;
                let sm = self.side(m, z);
                if !sm.inside {
                    near = (m, sm);
                    s *= 2.0;
                    continue;
                }
                let (p, pin) = self.bisect(m, near.0, z, sm, near.1)?;
                let nxt = self.point(p, &pin, cur.n, z);
                if nxt.n.dot(cur.n) < 0.5 && nxt.p != cur.p {
                    return Some(nxt);
                }
                // The wall the contour is on: more to the open side.
                break;
            }
        }
        None
    }

    /// A contour point at `p` from the probe just inside; at a cliff the
    /// slope and the drive flag are those of the wall ([`wall`]).
    fn point(&self, p: Point2, pin: &Probe, n_old: Vec2, z: f64) -> WPoint {
        let n = if pin.toward.length() > 0.5 {
            pin.toward
        } else {
            n_old
        };
        let (slope, drive) =
            wall(self.q, p, n, pin.tip, z, self.tol).unwrap_or((pin.slope, pin.drive));
        WPoint { p, slope, drive, n }
    }

    /// Every contour of level `z` in the region, in seed order.
    pub fn level(&self, z: f64) -> Vec<Contour> {
        let mut out: Vec<Contour> = Vec::new();
        // Crossings already covered: per line, the traced segments that
        // cross it.
        let mut covered: Vec<Vec<(Point2, Point2)>> = vec![Vec::new(); self.lines.len()];
        for li in 0..self.lines.len() {
            self.check();
            let line = &self.lines[li];
            let th = z + DELTA;
            for w in line.prof.windows(2) {
                let ((xa, ta), (xb, tb)) = (w[0], w[1]);
                if xa.is_nan() || xb.is_nan() || (ta > th) == (tb > th) {
                    continue;
                }
                let lo = xa.min(xb) - self.tol;
                let hi = xa.max(xb) + self.tol;
                let crossing = |&(a, b): &(Point2, Point2)| {
                    let x = if (b.y() - a.y()).abs() < 1e-300 {
                        a.x()
                    } else {
                        a.x() + (b.x() - a.x()) * (line.y - a.y()) / (b.y() - a.y())
                    };
                    x >= lo && x <= hi
                };
                if covered[li].iter().any(crossing) {
                    continue;
                }
                let (pa, pb) = (Point2::new(xa, line.y), Point2::new(xb, line.y));
                let (inn, outp) = if ta > th { (pa, pb) } else { (pb, pa) };
                // The profile may be off by its chord error: check.
                let (si, so) = (self.side(inn, z), self.side(outp, z));
                if !si.inside || so.inside {
                    continue;
                }
                let Some((p, pin)) = self.bisect(inn, outp, z, si, so) else {
                    continue;
                };
                let n0 = if inn.x() > outp.x() {
                    Vec2::new(1.0, 0.0)
                } else {
                    Vec2::new(-1.0, 0.0)
                };
                // A contour nearly along the line crosses it far from the
                // profile's crossing: check the distance too. The chord
                // rule keeps traced segments within tol/4 of the contour.
                if covered[li]
                    .iter()
                    .any(|&(a, b)| seg_dist(p, a, b) <= 0.5 * self.tol)
                {
                    continue;
                }
                let seed = self.point(p, &pin, n0, z);
                let c = self.trace(seed, z);
                self.cover(&c, &mut covered);
                if !self.thin(&c, z) {
                    out.push(c);
                }
            }
        }
        drop_retraced(out, self.tol)
    }

    /// A lost contour around material less than `tol/4` above the level
    /// for `max_step` inwards: noise at a tangent level (CH-03), such as a
    /// wall's top edge a micron above the flat it meets (a model gap).
    /// Leaving it uncut leaves less than the tolerance.
    fn thin(&self, c: &Contour, z: f64) -> bool {
        if !c.lost() {
            return false;
        }
        c.pts.iter().all(|w| {
            let q = w.p + w.n * self.max_step;
            self.q
                .drop(q.x(), q.y())
                .is_none_or(|h| h.tip <= z + 0.25 * self.tol)
        })
    }

    /// Marks the seed-line crossings of `c`.
    fn cover(&self, c: &Contour, covered: &mut [Vec<(Point2, Point2)>]) {
        if self.lines.is_empty() {
            return;
        }
        for w in c.pts.windows(2) {
            let (a, b) = (w[0].p, w[1].p);
            let (ylo, yhi) = (a.y().min(b.y()), a.y().max(b.y()));
            let j0 = ((ylo - self.y0) / self.dy - 1.0).floor().max(0.0) as usize;
            let j1 = (((yhi - self.y0) / self.dy + 1.0).ceil().max(0.0) as usize)
                .min(self.lines.len() - 1);
            for (j, cov) in covered.iter_mut().enumerate().take(j1 + 1).skip(j0) {
                let y = self.lines[j].y;
                if y < ylo || y > yhi {
                    continue;
                }
                cov.push((a, b));
            }
        }
    }

    /// The contour through `seed`: forward (climb) until it closes or ends,
    /// then backward from the seed if it did not close.
    fn trace(&self, seed: WPoint, z: f64) -> Contour {
        let (fwd, f_end) = self.march(seed, z, 1.0);
        let Some(f_end) = f_end else {
            return closed(fwd);
        };
        let (back, b_end) = self.march(seed, z, -1.0);
        let mut c = join(fwd, f_end, back, b_end);
        // Both halves stopped at one spot from either side (an inside
        // corner neither could turn): close across it, if the gap is open.
        if let Some(mid) = meeting(&c, self.tol)
            && !self.side(mid, z).inside
        {
            c.pts.push(c.pts[0]);
            c.closed = true;
            c.ends = (End::Region, End::Region);
        }
        c
    }

    /// Steps along the contour from `seed`: `sign` 1 keeps the material on
    /// the right. `None` as the end: closed back at the seed.
    fn march(&self, seed: WPoint, z: f64, sign: f64) -> (Vec<WPoint>, Option<End>) {
        let mut pts = vec![seed];
        let min_step = (self.tol / 16.0).max(4.0 * CUTOFF);
        let mut step = (0.25 * self.max_step).max(min_step);
        let mut travelled = 0.0;
        let limit = 8.0 * self.region.perimeter() + 1e3 * self.max_step;
        // Consecutive points at the smallest step: thrashing, not tracing.
        let mut tiny = 0;
        // Turn of the contact direction per mm over the last step (signed),
        // and how far the last point was from its prediction.
        let mut kappa = 0.0;
        let mut miss = self.tol;
        let mut iters = 0usize;
        loop {
            iters += 1;
            if iters.is_multiple_of(64) {
                self.check();
            }
            if pts.len() >= MAX_POINTS || travelled > limit || tiny > MAX_TINY {
                return (pts, Some(End::Lost));
            }
            let cur = pts[pts.len() - 1];
            let t = Vec2::new(-cur.n.y(), cur.n.x()) * sign;
            // Predict along the arc of the last step's curvature: the chord
            // turns by half the expected turn, the normal by all of it.
            let th = (kappa * step).clamp(-0.5, 0.5);
            let c = cur.p + rotate(t, 0.5 * th) * step;
            let found = self
                .locate(c, rotate(cur.n, th), z, 2.0 * miss, 2.0 * step)
                .or_else(|| self.around(cur.p, t, cur.n, step, z));
            let ok = found.and_then(|(p, pin)| {
                let nxt = self.point(p, &pin, cur.n, z);
                let d = nxt.p - cur.p;
                let len = d.length();
                if len <= 0.0 || d.dot(t) <= 0.25 * len || len > 3.0 * step {
                    return None;
                }
                let turn = libm::atan2(cur.n.perp_dot(nxt.n), cur.n.dot(nxt.n));
                // Every bit of material is round and wider than a step: a
                // sharp turn to its side is another wall across a gap.
                if turn * sign < -1.0 {
                    return None;
                }
                let sag = 0.125 * len * libm::fabs(turn);
                if step > min_step
                    && (sag > 0.25 * self.tol || !self.chord_clear(cur.p, nxt.p, cur.n, sag, z))
                {
                    return None;
                }
                Some((nxt, len, sag, turn))
            });
            // Nothing within the smallest step: a corner, or a pinch.
            let ok = ok.or_else(|| {
                if step > min_step {
                    return None;
                }
                let nxt = self
                    .over_pinch(&cur, t, z)
                    .or_else(|| self.corner(&cur, t, z))?;
                let turn = libm::atan2(cur.n.perp_dot(nxt.n), cur.n.dot(nxt.n));
                Some((nxt, (nxt.p - cur.p).length(), 0.0, turn))
            });
            let Some((mut nxt, len, sag, turn)) = ok else {
                if step <= min_step {
                    return (pts, Some(End::Lost));
                }
                step = (0.5 * step).max(min_step);
                continue;
            };
            // Out of the region: end on its boundary.
            if self.region.contains(nxt.p) == Inside::Out {
                let d = nxt.p - cur.p;
                let t1 = self
                    .region
                    .clip_line(cur.p, d)
                    .into_iter()
                    .find(|&(a, b)| a <= 1e-9 && b >= -1e-9)
                    .map_or(0.0, |iv| iv.1.clamp(0.0, 1.0));
                if t1 * d.length() > CUTOFF {
                    nxt.p = cur.p + d * t1;
                    pts.push(nxt);
                }
                return (pts, Some(End::Region));
            }
            // Back at the seed, heading the same way: close. A lap that
            // misses the seed by a little (drop noise on free-form faces)
            // still closes; without that it ran on to the length limit.
            if pts.len() >= 3
                && travelled > 4.0 * self.tol
                && seg_dist(seed.p, cur.p, nxt.p) <= (0.5 * self.tol).max(0.25 * len)
                && seed.n.dot(nxt.n) > 0.5
            {
                // The last chord goes to the seed, not to the point found:
                // it keeps the chord rule too.
                let last = (seed.p - cur.p).length();
                let turn = libm::atan2(cur.n.perp_dot(seed.n), cur.n.dot(seed.n));
                let sag = 0.125 * last * libm::fabs(turn);
                if step <= min_step
                    || (sag <= 0.25 * self.tol && self.chord_clear(cur.p, seed.p, cur.n, sag, z))
                {
                    pts.push(seed);
                    return (pts, None);
                }
                step = (0.5 * step).max(min_step);
                continue;
            }
            travelled += len;
            miss = (nxt.p - c).length();
            // A kink (an inside corner) is not a curvature to predict with.
            kappa = if libm::fabs(turn) < 0.5 {
                turn / len
            } else {
                0.0
            };
            pts.push(nxt);
            tiny = if step <= min_step { tiny + 1 } else { 0 };
            if sag < 0.1 * self.tol {
                step = (1.5 * step).min(self.max_step);
            }
            // The chord rule ahead: sagitta κ L² / 8 within 0.2 tol.
            if kappa != 0.0 {
                let fit = libm::sqrt(1.6 * self.tol / libm::fabs(kappa));
                step = step.min(fit).max(min_step);
            }
        }
    }

    /// Where the tool may stand at level `z`, whose contours are `cs`: the
    /// region without the material they go round. A contour that leaves the
    /// region goes on along the region's boundary, with the material on the
    /// right, to where one comes back in. A contour that stops inside the
    /// region is never closed, by a chord or otherwise: it is handed back.
    pub fn reach(&self, cs: &[Contour], z: f64) -> Reach {
        let (broken, whole): (Vec<&Contour>, Vec<&Contour>) = cs.iter().partition(|c| c.lost());
        let mut broken: Vec<Contour> = broken.into_iter().cloned().collect();
        let line = |c: &Contour| c.pts.iter().map(|w| w.p).collect::<Vec<_>>();
        let loops: Vec<Loop2> = whole
            .iter()
            .filter(|c| c.closed && c.pts.len() >= 3)
            .filter_map(|c| polygon(&line(c)))
            .collect();
        let open: Vec<&Contour> = whole.into_iter().filter(|c| !c.closed).collect();
        let edges: Vec<LoopDrive> = self.region.loops.iter().map(LoopDrive::new).collect();
        // The region's own loops that no contour meets are in the open or in
        // the material as a whole.
        let ends: Vec<[(usize, f64); 2]> = open
            .iter()
            .map(|c| [c.pts[0].p, c.pts[c.pts.len() - 1].p].map(|p| self.on_edge(p)))
            .collect();
        let met = |i: usize| ends.iter().flatten().any(|e| e.0 == i);
        let clear = |d: &LoopDrive| !self.side(d.at(0.0), z).inside;
        let free: Vec<bool> = (edges.iter().enumerate())
            .map(|(i, d)| !met(i) && clear(d))
            .collect();
        if open.is_empty() && free.iter().all(|&f| f) {
            return Reach {
                region: self.region.subtract(&nest(loops)),
                broken,
            };
        }
        let mut out: Vec<Loop2> = (self.region.loops.iter().zip(&free))
            .filter(|(_, f)| **f)
            .map(|(l, _)| l.clone())
            .chain(loops)
            .collect();
        match joined(&open, &ends, &edges) {
            Some(v) => out.extend(v),
            None => {
                // The ends do not pair up (a contour was missed, or stops):
                // nothing is known.
                out.clear();
                broken.extend(open.into_iter().cloned());
            }
        }
        Reach {
            region: Region2 { loops: out }.intersect(self.region),
            broken,
        }
    }

    /// The loop of the region nearest to `p`, and how far along it.
    fn on_edge(&self, p: Point2) -> (usize, f64) {
        let mut best = (f64::INFINITY, 0, 0.0);
        for (i, l) in self.region.loops.iter().enumerate() {
            let mut at = 0.0;
            for s in l.segs() {
                let d = seg_distance(&s, p);
                let len = s.length();
                if d < best.0 {
                    best = (d, i, at + len * seg_param(&s, p));
                }
                at += len;
            }
        }
        (best.1, best.2)
    }

    /// A seed-line sample well inside `area` (more than `tol` from its
    /// edge) that is above level `z` by more than `tol`: a check of areas
    /// that owes nothing to the traces.
    pub fn material_in(&self, area: &Region2, z: f64) -> Option<Point2> {
        if area.is_empty() {
            return None;
        }
        let (lo, hi) = area.bbox();
        let lines = self
            .lines
            .iter()
            .filter(|l| l.y > lo.y() + self.tol && l.y < hi.y() - self.tol);
        for l in lines {
            let mut above = l.prof.iter().filter(|(_, t)| *t > z + self.tol).peekable();
            if above.peek().is_none() {
                continue;
            }
            let spans = area.clip_line(Point2::new(0.0, l.y), Vec2::new(1.0, 0.0));
            for &(x, _) in above {
                let p = Point2::new(x, l.y);
                if spans
                    .iter()
                    .any(|&(a, b)| x > a + self.tol && x < b - self.tol)
                    && area.boundary_distance(p) > self.tol
                {
                    return Some(p);
                }
            }
        }
        None
    }

    /// The point where the classification `cut` changes between contour
    /// points `a` (whose class it is) and `b`, to [`CUTOFF`]: chord
    /// midpoints projected back onto the contour.
    pub fn cutoff(
        &self,
        mut a: WPoint,
        mut b: WPoint,
        z: f64,
        cut: impl Fn(&WPoint) -> bool,
    ) -> WPoint {
        let ca = cut(&a);
        while (b.p - a.p).length() > CUTOFF {
            let d = b.p - a.p;
            let len = d.length();
            let n = Vec2::new(d.y(), -d.x()) * (1.0 / len);
            // Project along the side the material is on.
            let n = if n.dot(a.n) < 0.0 { n * -1.0 } else { n };
            let mid = a.p + d * 0.5;
            let m = match self.locate(mid, n, z, 0.125 * len, len) {
                Some((p, pin)) => self.point(p, &pin, a.n, z),
                None => break,
            };
            if (m.p - a.p).length() >= len || (m.p - b.p).length() >= len {
                break;
            }
            if cut(&m) == ca {
                a = m;
            } else {
                b = m;
            }
        }
        a
    }
}

/// The length of contour over which other material goes unseen, so that the
/// tool cuts at most `tol/4` into it. What the tool must keep out of is a
/// union of discs. For a flat tool they have its radius, and one that covers
/// a chord `s` reaches `s²/8R` over it. For a ball, one of diameter `s` is
/// where a peak stands `s²/8R` above the level. A bull nose tool has the
/// one or the other for the larger of its flat and corner radius.
fn pinch(c: &Cutter, tol: f64) -> f64 {
    let r = c.corner().max(c.radius() - c.corner());
    libm::sqrt(2.0 * r * tol)
}

fn closed(pts: Vec<WPoint>) -> Contour {
    Contour {
        pts,
        closed: true,
        ends: (End::Region, End::Region),
    }
}

/// The contour from a forward trace that ended at `f_end` and the
/// backward trace from the same seed. A backward trace that closed went
/// round the whole loop (the forward one stopped at a spot it could not
/// pass): it is the contour, in climb order.
fn join(fwd: Vec<WPoint>, f_end: End, mut back: Vec<WPoint>, b_end: Option<End>) -> Contour {
    back.reverse();
    let Some(b_end) = b_end else {
        return closed(back);
    };
    back.pop();
    back.extend(fwd);
    Contour {
        pts: back,
        closed: false,
        ends: (b_end, f_end),
    }
}

/// `cs` without the open contours that lie on a whole one (within
/// `tol / 2`, with the material on the same side): a trace that stopped
/// where another, seeded later, passed, or one from the seed line on the
/// region's edge, which the first trace ends on and does not cross.
fn drop_retraced(cs: Vec<Contour>, tol: f64) -> Vec<Contour> {
    if cs.iter().all(|c| c.closed) {
        return cs;
    }
    let on = |c: &Contour, d: &Contour| {
        c.pts.iter().all(|w| {
            d.pts.windows(2).any(|s| {
                seg_dist(w.p, s[0].p, s[1].p) <= 0.5 * tol && s.iter().any(|v| v.n.dot(w.n) > 0.0)
            })
        })
    };
    let keep: Vec<bool> = (cs.iter().enumerate())
        .map(|(i, c)| {
            c.closed
                || !(cs.iter().enumerate()).any(|(k, d)| {
                    // Of two that lie on each other, the first stays.
                    i != k && !d.lost() && on(c, d) && (k < i || c.lost() || !on(d, c))
                })
        })
        .collect();
    cs.into_iter()
        .zip(keep)
        .filter_map(|(c, k)| k.then_some(c))
        .collect()
}

/// The midpoint between the ends of a contour lost at both ends whose
/// ends are within `tol / 4` of each other.
fn meeting(c: &Contour, tol: f64) -> Option<Point2> {
    let (a, b) = (c.pts.first()?.p, c.pts.last()?.p);
    (!c.closed
        && c.ends == (End::Lost, End::Lost)
        && c.pts.len() >= 3
        && (a - b).length() <= 0.25 * tol)
        .then(|| b + (a - b) * 0.5)
}

/// A closed polyline as a loop of lines, in its own direction.
fn polygon(pts: &[Point2]) -> Option<Loop2> {
    let mut pts = pts.to_vec();
    pts.dedup();
    if pts.len() > 1 && pts.first() == pts.last() {
        pts.pop();
    }
    let verts = pts.iter().map(|&p| Vertex { p, bulge: 0.0 }).collect();
    (pts.len() >= 3).then_some(Loop2 { verts })
}

/// The loops that `open` contours make with the loops `edges` of the region:
/// from the end of each along the edge to the next start. `ends` holds the
/// edge and the length along it of each start and end. `None` when starts
/// and ends do not take turns along an edge.
fn joined(
    open: &[&Contour],
    ends: &[[(usize, f64); 2]],
    edges: &[LoopDrive],
) -> Option<Vec<Loop2>> {
    // Per contour, the one that comes back in after it.
    let mut next = vec![0; open.len()];
    for i in 0..edges.len() {
        let mut on: Vec<(f64, bool, usize)> = (ends.iter().enumerate())
            .flat_map(|(k, e)| [(e[0], true, k), (e[1], false, k)])
            .filter(|(e, ..)| e.0 == i)
            .map(|(e, start, k)| (e.1, start, k))
            .collect();
        on.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for (k, a) in on.iter().enumerate() {
            let b = on[(k + 1) % on.len()];
            if a.1 == b.1 {
                return None;
            }
            if !a.1 {
                next[a.2] = b.2;
            }
        }
    }
    let mut done = vec![false; open.len()];
    let mut out = Vec::new();
    for first in 0..open.len() {
        let mut pts: Vec<Vertex> = Vec::new();
        let mut k = first;
        while !done[k] {
            done[k] = true;
            pts.extend(open[k].pts.iter().map(|w| Vertex { p: w.p, bulge: 0.0 }));
            let ((e, from), (_, to)) = (ends[k][1], ends[next[k]][0]);
            // The edge's segments between the two, whole or in part.
            pts.pop();
            pts.extend(edges[e].between(from, to));
            k = next[k];
        }
        if pts.len() >= 2 {
            out.push(Loop2 { verts: pts });
        }
    }
    Some(out)
}

/// How far along `s`, 0 to 1, its point nearest to `p` is.
fn seg_param(s: &Seg2, p: Point2) -> f64 {
    match s.arc() {
        None => {
            let d = s.b - s.a;
            let l2 = d.dot(d);
            if l2 > 0.0 {
                ((p - s.a).dot(d) / l2).clamp(0.0, 1.0)
            } else {
                0.0
            }
        }
        Some(g) => {
            let (a, v) = (s.a - g.centre, p - g.centre);
            let turn = libm::atan2(a.perp_dot(v), a.dot(v)) * g.sweep.signum();
            let all = g.sweep.abs();
            // Beyond the ends: to the nearer one.
            let spare = 0.5 * (std::f64::consts::TAU - all);
            let t = if turn < -spare {
                turn + std::f64::consts::TAU
            } else {
                turn
            };
            (t / all).clamp(0.0, 1.0)
        }
    }
}

/// How far from `a` along `u` (unit) the point `p` leaves the disc of
/// radius `r` about the axis, in XY; `None` if `a` is not in it.
fn exit(a: Point2, u: Vec2, p: fluut_geom::Point3, r: f64) -> Option<f64> {
    let w = Vec2::new(a.x() - p.x(), a.y() - p.y());
    let b = w.dot(u);
    let disc = b * b - w.dot(w) + r * r;
    (w.dot(w) <= r * r && disc >= 0.0).then(|| -b + libm::sqrt(disc))
}

/// `v` turned by `th` radians (counter-clockwise).
fn rotate(v: Vec2, th: f64) -> Vec2 {
    let (s, c) = libm::sincos(th);
    Vec2::new(c * v.x() - s * v.y(), s * v.x() + c * v.y())
}

fn seg_dist(p: Point2, a: Point2, b: Point2) -> f64 {
    let d = b - a;
    let l2 = d.dot(d);
    let t = if l2 > 0.0 {
        ((p - a).dot(d) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a + d * t - p).length()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wp(x: f64, y: f64) -> WPoint {
        WPoint {
            p: Point2::new(x, y),
            slope: 0.0,
            drive: true,
            n: Vec2::new(1.0, 0.0),
        }
    }

    #[test]
    fn a_backward_trace_that_closes_is_the_contour() {
        // nist_ctc_02 at Z −185 (5 mm): the forward trace stopped at an
        // inside corner, the backward one went round and closed.
        let s = wp(0.0, 0.0);
        let fwd = vec![s, wp(0.0, -1.0)];
        let back = vec![s, wp(0.0, 1.0), wp(1.0, 1.0), wp(1.0, -1.0), s];
        let c = join(fwd.clone(), End::Lost, back.clone(), None);
        assert!(c.closed);
        let mut want = back.clone();
        want.reverse();
        assert_eq!(c.pts, want);
        // Neither closed: back reversed, then forward, sharing the seed.
        let c = join(fwd, End::Lost, back[..3].to_vec(), Some(End::Region));
        assert!(!c.closed);
        assert_eq!(c.ends, (End::Region, End::Lost));
        assert_eq!(c.pts, vec![wp(1.0, 1.0), wp(0.0, 1.0), s, wp(0.0, -1.0)]);
    }

    #[test]
    fn lost_traces_on_a_closed_contour_are_dropped() {
        // nist_ctc_02 at Z −232.232 (2 mm): a trace stopped at two inside
        // corners; a later seed traced the whole loop through them.
        let square = Contour {
            pts: vec![
                wp(0.0, 0.0),
                wp(4.0, 0.0),
                wp(4.0, 4.0),
                wp(0.0, 4.0),
                wp(0.0, 0.0),
            ],
            closed: true,
            ends: (End::Region, End::Region),
        };
        let part = |dy: f64| Contour {
            pts: vec![wp(4.0, 1.0 + dy), wp(4.0, 4.0), wp(1.0, 4.0)],
            closed: false,
            ends: (End::Lost, End::Lost),
        };
        let cs = drop_retraced(vec![part(0.0), square.clone(), part(0.0)], 0.01);
        assert_eq!(cs, vec![square.clone()]);
        // Off the loop by more than tol/2: kept.
        let off = Contour {
            pts: vec![wp(4.01, 1.0), wp(4.0, 4.0)],
            ..part(0.0)
        };
        let cs = drop_retraced(vec![off.clone(), square.clone()], 0.01);
        assert_eq!(cs, vec![off, square]);
    }

    #[test]
    fn an_open_contour_traced_twice_is_kept_once() {
        // From the seed line on the region's edge, which the first trace
        // ends on: the ends are a micron apart.
        let open = |dx: f64, side: f64| Contour {
            pts: vec![wp(0.0, 0.0), wp(4.0, 4.0), wp(8.0 + dx, 0.0)]
                .into_iter()
                .map(|w| WPoint {
                    n: Vec2::new(0.0, side),
                    ..w
                })
                .collect(),
            closed: false,
            ends: (End::Region, End::Region),
        };
        let cs = drop_retraced(vec![open(0.0, 1.0), open(0.001, 1.0)], 0.01);
        assert_eq!(cs, vec![open(0.0, 1.0)]);
        // The other side of a narrow gap is another contour.
        let two = vec![open(0.0, 1.0), open(0.001, -1.0)];
        assert_eq!(drop_retraced(two.clone(), 0.01), two);
    }

    #[test]
    fn lost_ends_that_meet_close_the_loop() {
        // nist_ctc_02 at Z −194.384 (2 mm): both halves of a trace stopped
        // at one inside corner, 0.14 µm apart.
        let lost = |a: WPoint, b: WPoint, ends| Contour {
            pts: vec![a, wp(5.0, 5.0), wp(0.0, 5.0), b],
            closed: false,
            ends,
        };
        let tol = 0.01;
        let (a, b) = (wp(0.0, 0.0), wp(1e-4, -1e-4));
        assert_eq!(
            meeting(&lost(a, b, (End::Lost, End::Lost)), tol),
            Some(b.p + (a.p - b.p) * 0.5)
        );
        // Too far apart, or one end on the region boundary.
        assert_eq!(
            meeting(&lost(a, wp(0.01, 0.0), (End::Lost, End::Lost)), tol),
            None
        );
        assert_eq!(meeting(&lost(a, b, (End::Region, End::Lost)), tol), None);
    }
}
