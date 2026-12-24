// SPDX-License-Identifier: MIT OR Apache-2.0

//! Whether the tool fits beside a path that the control offsets (`control`
//! compensation, #181).
//!
//! The control sees one move and the next. It puts the tool at its radius to
//! the side of each move, cuts two moves short where they meet in an inside
//! corner, and rolls the tool round an outside one. It does not look
//! further. So for every move:
//! - an inside arc is wider than the tool;
//! - something of the move is left after its two neighbours took their part,
//!   or the control stops, or turns back and cuts into the part;
//! - where the tool is on what is left, and in the roll round a corner, no
//!   other move of the pass is nearer to it than its radius, as in a neck.
//!
//! These are the places where the offset of the path loses more than the
//! ends of two moves at a corner.

use crate::leads::{ALLOW, drop_spacing};
use crate::path2::{seg_closest, seg_tangent, unit};
use crate::region::{Seg2, seg_distance};
use crate::strategy::places;
use fluut_geom::{Point2, Point3, Vec2};
use fluut_model::Diagnostic;
use fluut_model::resolve::control_lead_min;
use fluut_path::{CompSide, Motion, Pass, Segment};
use std::f64::consts::PI;

/// The most places that the message lists.
const PLACES: usize = 3;
/// Moves in one box of [`Moves`].
const BLOCK: usize = 32;

/// The moves of one pass, seen from above, with boxes round each
/// [`BLOCK`] of them.
struct Moves {
    segs: Vec<Seg2>,
    boxes: Vec<[f64; 4]>,
}

impl Moves {
    fn new(segs: Vec<Seg2>) -> Moves {
        let boxes = segs
            .chunks(BLOCK)
            .map(|c| {
                let none = [f64::INFINITY, f64::INFINITY, -f64::INFINITY, -f64::INFINITY];
                c.iter().fold(none, |b, s| {
                    // An arc is within its length of its ends.
                    let more = if s.is_line() { 0.0 } else { s.length() };
                    [
                        b[0].min(s.a.x().min(s.b.x()) - more),
                        b[1].min(s.a.y().min(s.b.y()) - more),
                        b[2].max(s.a.x().max(s.b.x()) + more),
                        b[3].max(s.a.y().max(s.b.y()) + more),
                    ]
                })
            })
            .collect();
        Moves { segs, boxes }
    }

    /// A move that is nearer to `q` than `by`.
    fn nearer(&self, q: Point2, by: f64) -> Option<&Seg2> {
        let off = |b: &[f64; 4]| {
            let x = (b[0] - q.x()).max(q.x() - b[2]).max(0.0);
            let y = (b[1] - q.y()).max(q.y() - b[3]).max(0.0);
            x * x + y * y >= by * by
        };
        (self.segs.chunks(BLOCK).zip(&self.boxes))
            .filter(|(_, b)| !off(b))
            .flat_map(|(c, _)| c)
            .find(|s| seg_distance(s, q) < by)
    }
}

/// The tool beside the moves of one pass.
struct Beside<'a> {
    m: &'a Moves,
    /// The tool radius, to the left of the way; less than 0 to the right.
    r: f64,
    /// The tool may be nearer to a move than its radius by this.
    allow: f64,
    /// Spacing of the places looked at.
    step: f64,
}

impl Beside<'_> {
    fn normal(&self, s: &Seg2, t: f64) -> Vec2 {
        let d = seg_tangent(s, t);
        Vec2::new(-d.y(), d.x()) * self.r.signum()
    }

    fn tool(&self, s: &Seg2, t: f64) -> Point2 {
        s.point_at(t) + self.normal(s, t) * self.r.abs()
    }

    /// Into how many parts a move is divided to look at it.
    fn places(&self, s: &Seg2) -> usize {
        (s.length() / self.step).ceil().clamp(8.0, 1e6) as usize
    }

    /// The least distance that counts as beside the path.
    fn least(&self) -> f64 {
        self.r.abs() - self.allow
    }

    /// The part of move `k` that its neighbours leave, or the place on the
    /// path where nothing is left or an arc is too small.
    fn left(&self, k: usize) -> Result<[f64; 2], Point2> {
        let segs = &self.m.segs;
        let s = &segs[k];
        if let Some(g) = s.arc()
            && (g.sweep > 0.0) == (self.r > 0.0)
            && g.radius < control_lead_min(self.r.abs()) - 1e-6
        {
            return Err(s.point_at(0.5));
        }
        let cuts = |o: Option<&Seg2>, t: f64| {
            o.is_some_and(|o| seg_distance(o, self.tool(s, t)) < self.least())
        };
        let before = k.checked_sub(1).map(|j| &segs[j]);
        let after = segs.get(k + 1);
        let n = self.places(s);
        let at = |j: usize| j as f64 / n as f64;
        // The start that the move before takes, and the end that the next one
        // takes.
        let mut lo = 0.0;
        if let Some(j) = (0..=n).rev().find(|&j| cuts(before, at(j))) {
            if j == n || (0..j).any(|i| !cuts(before, at(i))) {
                return Err(s.point_at(if j == n { 0.5 } else { at(j) }));
            }
            lo = border(at(j), at(j + 1), |t| cuts(before, t));
        }
        let mut hi = 1.0;
        if let Some(j) = (0..=n).find(|&j| cuts(after, at(j))) {
            if j == 0 || (j..=n).any(|i| !cuts(after, at(i))) {
                return Err(s.point_at(if j == 0 { 0.5 } else { at(j) }));
            }
            hi = border(at(j), at(j - 1), |t| cuts(after, t));
        }
        if lo >= hi {
            return Err(s.point_at(0.5 * (lo + hi)));
        }
        Ok([lo, hi])
    }

    /// Where the tool, on what is left of move `k` or in the roll round the
    /// corner after it, is too near to another move: a place on the path.
    fn too_near(&self, k: usize, [lo, hi]: [f64; 2]) -> Option<Point2> {
        let s = &self.m.segs[k];
        let n = self.places(s);
        let mid = (0..=n)
            .map(|j| j as f64 / n as f64)
            .filter(|t| *t > lo && *t < hi);
        let hit = |q: Point2| self.m.nearer(q, self.least() - 1e-6);
        for t in std::iter::once(lo).chain(mid).chain([hi]) {
            if let Some(o) = hit(self.tool(s, t)) {
                return Some(o.point_at(seg_closest(o, self.tool(s, t))));
            }
        }
        // The roll round an outside corner.
        let next = self.m.segs.get(k + 1)?;
        let (u, v) = (self.normal(s, 1.0), self.normal(next, 0.0));
        let turn = libm::atan2(u.perp_dot(v), u.dot(v));
        // Straight back is an outside corner on either side.
        let back = turn.abs() > PI - 1e-9;
        if turn * self.r < 0.0 || back {
            let turn = if back { -PI * self.r.signum() } else { turn };
            let n = (turn.abs() * self.r.abs() / self.step).ceil().max(1.0) as usize;
            for j in 1..n {
                let (sin, cos) = libm::sincos(turn * j as f64 / n as f64);
                let w = Vec2::new(u.x() * cos - u.y() * sin, u.x() * sin + u.y() * cos);
                if hit(s.b + unit(w) * self.r.abs()).is_some() {
                    return Some(s.b);
                }
            }
        }
        None
    }
}

/// Where `is` changes between `yes`, for which it holds, and `no`.
fn border(mut yes: f64, mut no: f64, is: impl Fn(f64) -> bool) -> f64 {
    for _ in 0..40 {
        let mid = 0.5 * (yes + no);
        if is(mid) {
            yes = mid;
        } else {
            no = mid;
        }
    }
    no
}

/// A move seen from above, or none if it goes straight up or down.
fn flat(s: &Segment, out: &mut Vec<Seg2>) {
    let (Some(a), Some(b)) = (s.start(), s.end()) else {
        return;
    };
    let (a, b) = (
        Point2::new(a.xyz.x(), a.xyz.y()),
        Point2::new(b.xyz.x(), b.xyz.y()),
    );
    let (centre, sweep) = match s {
        Segment::Arc {
            centre,
            normal,
            sweep,
            ..
        }
        | Segment::Helix {
            centre,
            normal,
            sweep,
            ..
        } => (
            Point2::new(centre.x(), centre.y()),
            sweep * normal.get().z().signum(),
        ),
        _ => {
            if a.distance(b) > 1e-9 {
                out.push(Seg2 { a, b, bulge: 0.0 });
            }
            return;
        }
    };
    // Up to a half circle for each piece.
    let n = (sweep.abs() / PI - 1e-9).ceil().max(1.0) as usize;
    let mut from = a;
    for k in 1..=n {
        let to = if k == n {
            b
        } else {
            let (sin, cos) = libm::sincos(sweep * k as f64 / n as f64);
            let v = a - centre;
            centre + Vec2::new(v.x() * cos - v.y() * sin, v.x() * sin + v.y() * cos)
        };
        out.push(Seg2 {
            a: from,
            b: to,
            bulge: libm::tan(sweep / n as f64 / 4.0),
        });
        from = to;
    }
}

/// The error for `passes`, whose cuts the control moves aside by the tool
/// radius `r`, where the tool does not fit. These are the moves as they are
/// posted: a tab or the longest move can make short ones.
pub fn check(passes: &[Pass], r: f64, tol: f64, step: &dyn Fn()) -> Option<Diagnostic> {
    let mut found: Vec<Point3> = Vec::new();
    let mut seen: Vec<(CompSide, Vec<Seg2>)> = Vec::new();
    let mut run: Vec<Seg2> = Vec::new();
    let mut z = 0.0;
    let mut side = None;
    let mut look = |side: Option<CompSide>, run: &mut Vec<Seg2>, z: f64| {
        let segs = std::mem::take(run);
        let Some(side) = side else { return };
        // The levels of a contour are the same way.
        if segs.is_empty() || seen.iter().any(|s| s.0 == side && s.1 == segs) {
            return;
        }
        seen.push((side, segs.clone()));
        let m = Moves::new(segs);
        let b = Beside {
            m: &m,
            r: if side == CompSide::Left { r } else { -r },
            allow: ALLOW * tol,
            step: drop_spacing(r, tol),
        };
        let mut add = |p: Point2| {
            let p = Point3::new(p.x(), p.y(), z);
            if found.len() < PLACES && found.iter().all(|q| (*q - p).length() > 4.0 * r) {
                found.push(p);
            }
        };
        // Moves with nothing left first: they are where the fault is, and
        // the moves beside them come too near to something as well.
        let left: Vec<_> = (0..m.segs.len())
            .map(|k| {
                if k % 256 == 0 {
                    step();
                }
                b.left(k).map_err(&mut add).ok()
            })
            .collect();
        for (k, left) in left.into_iter().enumerate() {
            if k % 256 == 0 {
                step();
            }
            if let Some(p) = left.and_then(|l| b.too_near(k, l)) {
                add(p);
            }
        }
    };
    for p in passes {
        for s in &p.segments {
            let cut = s.motion().is_some_and(|m| m.motion == Motion::Cut);
            let now = if cut { p.comp } else { None };
            if now != side {
                look(side, &mut run, z);
                side = now;
            }
            if now.is_some() {
                flat(s, &mut run);
                z = s.end().map_or(z, |e| e.xyz.z());
            }
        }
    }
    look(side, &mut run, z);
    (!found.is_empty()).then(|| {
        Diagnostic::error(
            "cam.contour_2d.compensation.fit",
            format!(
                "with `control` compensation the tool of radius {r} mm does not fit beside the \
                 path at {}: the control would stop there or cut into the part. Use a smaller \
                 tool or the compensation `computer`",
                places(&found)
            ),
        )
        .at("passes.compensation")
    })
}
