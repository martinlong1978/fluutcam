// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a tool takes away while A turns the part (D11 §3, #205).
//!
//! The hull of the two ends of a chord is too large: between the edges of a
//! flat bottom it is up to `R·δ/2` lower than the tool was, for a turn by `δ`.
//! So the chord is looked at from the tool: there the tool stands still, it is
//! convex, and a point of the stock goes past it on an arc. The arc of a short
//! turn lies between its chord and its tangent, so where a face of the tool has
//! the point inside at any time, it has the point inside at one of the two ends
//! of the tangent (or misses it by a rounding that is added). That gives a
//! bound of the true cut on a line, in closed form, by one pass over the faces.
//!
//! The bound is never smaller than the true cut. It is halved in time where it
//! holds material that the tool, in the middle of that time, has not taken; it
//! is good to [`SLACK`] in the end. A line on which nothing is in doubt needs
//! no halving.

use super::Sweep;
use crate::tool::Tool;
use glam::{DVec2, DVec3};

/// How much more than the true cut may go, mm: along the line, or square to
/// the tool's surface where the line only grazes it.
pub(crate) const SLACK: f64 = 1e-4;

/// Most halvings of a chord: a chord of several mm is then in pieces of less
/// than [`SLACK`].
const LEVELS: usize = 16;

/// Most pieces looked at on one line. What is still in doubt then is cut.
const PIECES: usize = 512;

/// A chord on which the tool's axis turns about X.
#[derive(Copy, Clone, Debug)]
pub(crate) struct Turning {
    tool: Tool,
    /// Height of the tool's top over the tip.
    top: f64,
    /// The tip in machine coordinates in the middle of the chord, and its way
    /// from there to the end.
    m: DVec3,
    d: DVec3,
    /// Sine and cosine of the turn that makes the axis vertical in the middle.
    mid: (f64, f64),
    /// Sine and cosine of the turn from the middle of a piece to its end, by
    /// the number of halvings.
    half: [(f64, f64); LEVELS + 1],
}

/// A piece of the chord: a line in the machine's `(y, z)` in the middle of it,
/// where that is (−1 to 1) and how far the ends are from there.
#[derive(Copy, Clone)]
struct Piece {
    o: DVec2,
    e: DVec2,
    at: f64,
    width: f64,
    level: usize,
}

/// Ranges on a line, in order, that do not meet.
type Ranges = Vec<(f64, f64)>;

/// A range on a line, and whether no halving can make it better.
type Bound = ((f64, f64), bool);

fn turned(v: DVec2, (s, c): (f64, f64)) -> DVec2 {
    DVec2::new(v.x * c - v.y * s, v.x * s + v.y * c)
}

fn yz(p: DVec3) -> DVec2 {
    DVec2::new(p.y, p.z)
}

fn wide(p: DVec2) -> DVec3 {
    DVec3::new(0.0, p.x, p.y)
}

/// Where `a + b·t ≥ 0` within `lo..hi`.
fn side(a: f64, b: f64, (lo, hi): (f64, f64)) -> Option<(f64, f64)> {
    let r = if b > 0.0 {
        (lo.max(-a / b), hi)
    } else if b < 0.0 {
        (lo, hi.min(-a / b))
    } else if a >= 0.0 {
        (lo, hi)
    } else {
        return None;
    };
    (r.0 <= r.1).then_some(r)
}

fn hull(a: Option<(f64, f64)>, b: Option<(f64, f64)>) -> Option<(f64, f64)> {
    match (a, b) {
        (Some(a), Some(b)) => Some((a.0.min(b.0), a.1.max(b.1))),
        (a, b) => a.or(b),
    }
}

/// Adds a range to `to`.
fn join(to: &mut Ranges, (mut a, mut b): (f64, f64)) {
    let i = to.partition_point(|r| r.1 < a);
    let j = to.partition_point(|r| r.0 <= b);
    if i < j {
        a = a.min(to[i].0);
        b = b.max(to[j - 1].1);
    }
    to.splice(i..j, [(a, b)]);
}

/// Whether `(a, b)` holds material that is more than [`SLACK`] of it beside
/// the ranges `cut`.
fn open(cut: &[(f64, f64)], (a, b): (f64, f64), matter: &impl Fn(f64, f64) -> bool) -> bool {
    let mut from = a;
    for &(lo, hi) in cut {
        if lo > b {
            break;
        }
        if lo - from > SLACK && matter(from, lo) {
            return true;
        }
        from = from.max(hi);
    }
    b - from > SLACK && matter(from, b)
}

impl Turning {
    /// `None` for a chord on which the axis stands still, and for a ball: the
    /// hull of two balls has no flat bottom to be wrong about.
    pub fn new(s: &Sweep) -> Option<Turning> {
        if s.fixed_axis || s.tool.is_ball() {
            return None;
        }
        let (a, b) = (yz(s.p0.axis), yz(s.p1.axis));
        let mid = (a + b).normalize();
        let mut at = (b.perp_dot(mid), b.dot(mid));
        let half = std::array::from_fn(|i| {
            if i > 0 {
                let c = (0.5 * (1.0 + at.1)).sqrt();
                at = (0.5 * at.0 / c, c);
            }
            at
        });
        let (m0, m1) = (s.p0.machine_tip(), s.p1.machine_tip());
        Some(Turning {
            tool: s.tool,
            top: s.p0.length + s.tool.corner,
            m: 0.5 * (m0 + m1),
            d: 0.5 * (m1 - m0),
            mid: (mid.x, mid.y),
            half,
        })
    }

    /// Whether this can cut lines in direction `e`: along X or square to it.
    pub fn takes(e: DVec3) -> bool {
        e.x == 0.0 || (e.y == 0.0 && e.z == 0.0)
    }

    /// The ranges of the line `o + t·e` (`e` unit, see [`Turning::takes`])
    /// within `window` that the tool takes away, sorted into `out`: all of
    /// the true cut, and at most [`SLACK`] more where `matter` says that there
    /// is material.
    pub fn cuts(
        &self,
        (o, e): (DVec3, DVec3),
        window: (f64, f64),
        matter: impl Fn(f64, f64) -> bool,
        out: &mut Ranges,
    ) {
        out.clear();
        // What the tool takes for sure: at times that were looked at.
        let mut sure = Vec::with_capacity(4);
        let whole = Piece {
            o: turned(yz(o), self.mid),
            e: turned(yz(e), self.mid),
            at: 0.0,
            width: 1.0,
            level: 0,
        };
        let x = &Along { x: o.x, ex: e.x };
        let Some(all) = self.bound(x, &whole, window) else {
            return;
        };
        if !matter(all.0.0, all.0.1) {
            return;
        }
        let (s, c) = self.half[0];
        for (at, by) in [(-1.0, (-s, c)), (1.0, (s, c))] {
            if let Some(r) = self.still(x, &whole.moved(at, by), all.0) {
                join(&mut sure, r);
            }
        }
        let mut left = PIECES;
        self.halve(x, &whole, all, &matter, (&mut sure, out), &mut left);
    }

    /// Whether the tool takes away the point `p`.
    pub fn holds(&self, p: DVec3) -> bool {
        let mut out = Vec::new();
        let near = (-SLACK, SLACK);
        self.cuts((p, DVec3::X), near, |a, b| a <= 0.0 && b >= 0.0, &mut out);
        out.iter().any(|r| r.0 <= 0.0 && r.1 >= 0.0)
    }

    fn halve(
        &self,
        l: &Along,
        p: &Piece,
        (r, done): Bound,
        matter: &impl Fn(f64, f64) -> bool,
        (sure, out): (&mut Ranges, &mut Ranges),
        left: &mut usize,
    ) {
        if out.iter().any(|o| o.0 <= r.0 && r.1 <= o.1) {
            return;
        }
        if done || p.level == LEVELS || *left == 0 || !open(sure, r, matter) {
            return join(out, r);
        }
        *left -= 1;
        if let Some(s) = self.still(l, p, r) {
            join(sure, s);
            if !open(sure, r, matter) {
                return join(out, r);
            }
        }
        let (s, c) = self.half[p.level + 1];
        for (at, by) in [(-0.5, (-s, c)), (0.5, (s, c))] {
            let child = Piece {
                width: 0.5 * p.width,
                level: p.level + 1,
                ..p.moved(at, by)
            };
            if let Some(b) = self.bound(l, &child, r) {
                self.halve(l, &child, b, matter, (sure, out), left);
            }
        }
    }

    /// The part of the line in the tool in the middle of `p`.
    fn still(&self, l: &Along, p: &Piece, window: (f64, f64)) -> Option<(f64, f64)> {
        let p = Piece { width: 0.0, ..*p };
        Some(self.range(l, &p, (0.0, 1.0), window)?.0)
    }

    /// A range that holds all of the line that is in the tool at some time of
    /// `p`.
    fn bound(&self, l: &Along, p: &Piece, window: (f64, f64)) -> Option<Bound> {
        self.range(l, p, self.half[p.level], window)
    }

    fn range(&self, l: &Along, p: &Piece, half: (f64, f64), window: (f64, f64)) -> Option<Bound> {
        let (tool, r) = (&self.tool, self.tool.radius);
        let moves = p.width > 0.0;
        // 1 − cos of the turn from the middle to an end.
        let rise = half.0 * half.0 / (1.0 + half.1);
        // The line seen from the tip: in the middle, and where the tangent of
        // the way of its points there has it at the two ends.
        let line = |at: f64, sin: f64| Line {
            o: DVec3::new(l.x, 0.0, 0.0) + wide(p.o + p.o.perp() * sin) - (self.m + self.d * at),
            e: DVec3::new(l.ex, 0.0, 0.0) + wide(p.e + p.e.perp() * sin),
        };
        let mid = line(p.at, 0.0);
        let (a, b) = if moves {
            (line(p.at - p.width, -half.0), line(p.at + p.width, half.0))
        } else {
            (mid, mid)
        };
        let mut w = window;
        let far = |t: f64| (p.o + p.e * t).length();
        let far = far(w.0).max(far(w.1));
        // `sin α` against the even pace `α·sin η/η`: at most `η³/(9√3)`, for
        // `η` up to an eighth of a turn.
        let more = 0.09 * (half.0 * half.0 * half.0).abs() * far;
        // Keeps where `v·q ≤ c` holds at some time. A point that comes nearer
        // to the face as it leaves the tangent does so by at most `rise` of
        // its height over the axis.
        let clip = |w: &mut (f64, f64), v: DVec3, c: f64| {
            let height = |t: f64| yz(v).dot(p.o + p.e * t);
            let c = c + more + rise * height(w.0).max(height(w.1)).max(0.0);
            let keep = |l: &Line| side(c - v.dot(l.o), -v.dot(l.e), *w);
            let kept = if moves {
                hull(keep(&a), keep(&b))
            } else {
                keep(&mid)
            };
            kept.map(|r| *w = r)
        };
        clip(&mut w, DVec3::NEG_Z, 0.0)?;
        clip(&mut w, DVec3::Z, self.top)?;
        if l.ex == 0.0 {
            // The line stays as far from the axis in X, or passes it.
            let near = nearest(a.o.x, b.o.x);
            let low = tool.bottom(near)?;
            let beside = (r * r - near * near).max(0.0).sqrt();
            clip(&mut w, DVec3::Y, beside)?;
            clip(&mut w, DVec3::NEG_Y, beside)?;
            if low > 0.0 {
                clip(&mut w, DVec3::NEG_Z, -low)?;
            }
        } else {
            // The line stays at one height and as far from the axis in Y, but
            // for the turn.
            let by = rise * p.o.x.abs() + more;
            let near = (nearest(a.o.y, b.o.y) - by).max(0.0);
            let high = a.o.z.max(b.o.z) + rise * (-p.o.y).max(0.0) + more;
            let r = tool.radius_at(high.max(0.0));
            let beside = r * r - near * near;
            if beside < 0.0 {
                return None;
            }
            clip(&mut w, DVec3::X, beside.sqrt())?;
            clip(&mut w, DVec3::NEG_X, beside.sqrt())?;
        }
        // The faces of the tool's round side that are nearest to the ends of
        // the range, until they do not move.
        for _ in 0..8 {
            let was = w;
            for l in [&mid, &a, &b].iter().take(if moves { 3 } else { 1 }) {
                if let Some((v, c)) = tool.face(l.at(w.0)) {
                    clip(&mut w, v, c)?;
                }
                if let Some((v, c)) = tool.face(l.at(w.1)) {
                    clip(&mut w, v, c)?;
                }
            }
            if w.0 - was.0 <= 0.1 * SLACK && was.1 - w.1 <= 0.1 * SLACK {
                break;
            }
        }
        // Where the line goes past the tool in one direction only, along the
        // tool's axis or square to it, the bound is exact.
        let way = |t: f64| (b.at(t) - a.at(t)).abs();
        let way = way(window.0).max(way(window.1));
        let few = way.to_array().iter().filter(|m| **m > SLACK).count() <= 1;
        Some((w, few && rise * far + more <= SLACK))
    }
}

/// The least distance from 0 between two places.
fn nearest(a: f64, b: f64) -> f64 {
    if a * b <= 0.0 {
        0.0
    } else {
        a.abs().min(b.abs())
    }
}

/// A line seen from the tip of the tool, `z` along its axis.
#[derive(Copy, Clone)]
struct Line {
    o: DVec3,
    e: DVec3,
}

impl Line {
    fn at(&self, t: f64) -> DVec3 {
        self.o + self.e * t
    }
}

/// Where a line is along X, and its direction there.
struct Along {
    x: f64,
    ex: f64,
}

impl Piece {
    /// The place `at` widths from the middle, which is a turn of `by` away.
    fn moved(&self, at: f64, by: (f64, f64)) -> Piece {
        Piece {
            o: turned(self.o, by),
            e: turned(self.e, by),
            at: self.at + at * self.width,
            ..*self
        }
    }
}

impl Tool {
    /// The radius of the section at height `h` over the tip, below the top.
    fn radius_at(&self, h: f64) -> f64 {
        if let Some((tip, tan)) = self.cone {
            return self.radius.min(tip + h * tan);
        }
        let v = (self.corner - h).max(0.0);
        self.core() + (self.corner * self.corner - v * v).max(0.0).sqrt()
    }

    /// The face of the round side (with the corner or the cone below it) that
    /// has `q`, seen from the tip, outside: a `v` no longer than 1 and `c` with
    /// `v·p ≤ c` for all of the tool. `None` if `q` is inside of it.
    fn face(&self, q: DVec3) -> Option<(DVec3, f64)> {
        let rho2 = q.x * q.x + q.y * q.y;
        let within = self.radius_at(q.z.max(0.0));
        if rho2 <= within * within {
            return None;
        }
        let rho = rho2.sqrt();
        let v = |out: f64, up: f64| DVec3::new(q.x / rho * out, q.y / rho * out, up);
        if q.z >= self.profile_height() {
            return Some((v(1.0, 0.0), self.radius));
        }
        if let Some((tip, tan)) = self.cone {
            // The side of the shank, or the cone.
            let l = 1.0 / (1.0 + tan * tan).sqrt();
            return Some((v(l, -tan * l), tip * l));
        }
        let (e, h) = (rho - self.core(), q.z - self.corner);
        let l = (e * e + h * h).sqrt();
        let (out, up) = (e / l, h / l);
        Some((v(out, up), self.core() * out + self.corner * (up + 1.0)))
    }
}

#[cfg(test)]
mod tests;
