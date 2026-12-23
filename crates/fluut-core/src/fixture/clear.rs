// SPDX-License-Identifier: MIT OR Apache-2.0

//! The moves between cuts go over the fixtures (#129, D08 §7).
//!
//! It works on the finished result of any toolpath type, so every type has
//! the same rules:
//!
//! - **What is raised.** Rapids, retracts and stay-down links that go
//!   sideways. Those that follow each other are one way: when the tool would
//!   meet a fixture on it, the whole way is made at one height, the safety
//!   distance above every fixture under it, with a move straight up before it
//!   and one straight down after it. It keeps its X, Y and A, and only goes
//!   up, so it clears the model and the stock as before.
//! - **How near.** A rapid keeps the safety distance beside a fixture too. A
//!   stay-down link, which cuts beside the last pass, may go as near as the
//!   pass does: it is raised only when it would meet the fixture.
//! - **The ends.** A toolpath starts and ends above every fixture of the
//!   Setup, since the program goes from there to the next toolpath and back.
//! - **What is kept.** Cuts, ramps, leads, plunges and drilling cycles. When
//!   one of them meets a fixture, [`super::check`] finds it.
//!
//! So a way between two places that are clear of the fixtures is clear: a
//! part of the tool only extends upwards, and a move straight up or down is
//! clear when its lower end is.
//!
//! A fixture counts here as an upright block: its box, or for one that turns
//! about the axis (a chuck, a tailstock, and in a rotary Setup a clamp that
//! turns with A) its largest radius to both sides and up.

use super::FixtureShape;
use super::check::parts;
use fluut_path::{
    AxisPos, FeedRef, Motion, MotionInfo, Pass, PassKind, PathError, Segment, ToolpathResult,
    linearize,
};

/// Overlap that is still a touch: rounding, mm.
const TOUCH: f64 = 1e-9;

/// The block a fixture counts as: nothing may go below `top` within it.
struct Block {
    x: (f64, f64),
    y: (f64, f64),
    top: f64,
}

impl Block {
    fn of(f: &FixtureShape, turning: bool) -> Block {
        let round = |x: (f64, f64), r: f64| Block {
            x,
            y: (-r, r),
            top: r,
        };
        match f {
            FixtureShape::Revolved { x, r, .. } => round(*x, r.0.max(r.1)),
            FixtureShape::Box {
                min,
                max,
                radius,
                turns: true,
                ..
            } if turning => round((min[0], max[0]), *radius),
            FixtureShape::Box { min, max, .. } => Block {
                x: (min[0], max[0]),
                y: (min[1], max[1]),
                top: max[2],
            },
        }
    }

    /// Whether the line from `a` to `b`, `wide` mm to every side of it as a
    /// square, goes over the block; along a side of it does not count.
    fn under(&self, a: &AxisPos, b: &AxisPos, wide: f64) -> bool {
        let mut t = (0.0_f64, 1.0_f64);
        for (p, q, side) in [
            (a.xyz.x(), b.xyz.x(), self.x),
            (a.xyz.y(), b.xyz.y(), self.y),
        ] {
            let (lo, hi) = (side.0 - wide + TOUCH, side.1 + wide - TOUCH);
            let d = q - p;
            if d == 0.0 {
                if p <= lo || p >= hi {
                    return false;
                }
                continue;
            }
            let (u, v) = ((lo - p) / d, (hi - p) / d);
            t = (t.0.max(u.min(v)), t.1.min(u.max(v)));
        }
        t.0 < t.1
    }
}

/// What the ways of a toolpath have to clear.
pub(crate) struct Clear {
    blocks: Vec<Block>,
    /// The parts of the tool: radius, and bottom above the tip.
    parts: Vec<(f64, f64)>,
    /// The toolpath's safety distance.
    safety: f64,
    /// The highest the stock can be: below it, plus the safety distance, the
    /// tool goes down at the plunge feed to a place it reached without a
    /// lift before.
    stock_top: f64,
}

/// The way a sideways move goes: rapids and retracts alike, and links.
#[derive(Copy, Clone, PartialEq, Eq)]
enum Way {
    Rapid,
    Link,
}

/// The way of `s`; `None` for a move that is kept as it is.
fn way(s: &Segment) -> Option<Way> {
    let (a, b) = (s.start()?, s.end()?);
    if matches!(s, Segment::Cycle { .. }) {
        return None;
    }
    let upright = matches!(s, Segment::Line { .. })
        && a.xyz.x() == b.xyz.x()
        && a.xyz.y() == b.xyz.y()
        && a.a == b.a;
    match s.motion()?.motion {
        _ if upright => None,
        Motion::Rapid | Motion::Retract => Some(Way::Rapid),
        Motion::Link => Some(Way::Link),
        _ => None,
    }
}

fn at_height(p: &AxisPos, z: f64) -> AxisPos {
    AxisPos {
        xyz: fluut_geom::Point3::new(p.xyz.x(), p.xyz.y(), z),
        ..*p
    }
}

fn push(out: &mut Vec<Segment>, a: AxisPos, b: AxisPos, motion: Motion, feed: FeedRef, tol: f32) {
    if a.same_bits(&b) {
        return;
    }
    let m = MotionInfo::new(motion, feed, tol);
    out.push(if a.a != b.a {
        Segment::Rotary {
            a,
            b,
            radius: a.xyz.z().max(b.xyz.z()),
            m,
        }
    } else {
        Segment::Line { a, b, m }
    });
}

impl Clear {
    pub fn new(
        fixtures: &[FixtureShape],
        turning: bool,
        tool: &fluut_sim::Assembly,
        safety: f64,
        stock_top: f64,
    ) -> Option<Clear> {
        (!fixtures.is_empty()).then(|| Clear {
            blocks: fixtures.iter().map(|f| Block::of(f, turning)).collect(),
            parts: parts(tool),
            safety: safety.max(0.0),
            stock_top,
        })
    }

    /// The Z a toolpath starts and ends at, at least.
    pub fn over_all(&self) -> f64 {
        self.blocks
            .iter()
            .map(|b| b.top + self.safety)
            .fold(f64::NEG_INFINITY, f64::max)
    }

    /// The height the tip needs over the line from `a` to `b` to pass every
    /// fixture under it, `beside` mm away and `above` mm over it.
    fn need(&self, a: &AxisPos, b: &AxisPos, beside: f64, above: f64) -> f64 {
        let mut need = f64::NEG_INFINITY;
        for block in &self.blocks {
            for &(r, up) in &self.parts {
                let z = block.top + above - up;
                if z > need && block.under(a, b, r + beside) {
                    need = z;
                }
            }
        }
        need
    }

    /// `result` with its ways over the fixtures; `None` when they are clear
    /// as they are.
    pub fn apply(&self, result: &ToolpathResult) -> Result<Option<ToolpathResult>, PathError> {
        let mut changed = false;
        let mut passes: Vec<Pass> = Vec::with_capacity(result.passes().len() + 1);
        for p in result.passes() {
            let mut segments = Vec::with_capacity(p.segments.len());
            for run in p.segments.chunk_by(|a, b| way(a) == way(b)) {
                match way(&run[0]).and_then(|w| self.raised(run, w)) {
                    Some(over) => {
                        changed = true;
                        segments.extend(over);
                    }
                    None => segments.extend_from_slice(run),
                }
            }
            passes.push(Pass {
                segments,
                ..p.clone()
            });
        }
        let high = self.over_all();
        if let Some((i, start)) = passes.iter().enumerate().find_map(|(i, p)| {
            let s = p.segments.iter().find_map(|s| Some((s, *s.start()?)))?;
            Some((i, (s.1, s.0.motion().map_or(0.01, |m| m.tol))))
        }) && start.0.xyz.z() < high
        {
            let mut lead = Vec::new();
            let (to, tol) = start;
            push(
                &mut lead,
                at_height(&to, high),
                to,
                Motion::Rapid,
                FeedRef::Rapid,
                tol,
            );
            passes.insert(i, Pass::new(PassKind::Link, lead));
            changed = true;
        }
        let end = passes
            .iter()
            .rev()
            .flat_map(|p| p.segments.iter().rev())
            .find_map(|s| Some((*s.end()?, s.motion().map_or(0.01, |m| m.tol))));
        if let Some((from, tol)) = end
            && from.xyz.z() < high
        {
            let mut up = Vec::new();
            push(
                &mut up,
                from,
                at_height(&from, high),
                Motion::Retract,
                FeedRef::Rapid,
                tol,
            );
            passes.push(Pass::new(PassKind::Retract, up));
            changed = true;
        }
        changed.then(|| ToolpathResult::new(passes)).transpose()
    }

    /// The moves `run`, one way, over the fixtures; `None` when it is clear.
    fn raised(&self, run: &[Segment], w: Way) -> Option<Vec<Segment>> {
        let tol = run[0].motion()?.tol;
        // A curve is taken as lines within the tolerance.
        let bent = run
            .iter()
            .any(|s| !matches!(s, Segment::Line { .. } | Segment::Rotary { .. }));
        let slack = if bent { f64::from(tol) } else { 0.0 };
        let (beside, above) = match w {
            Way::Rapid => (self.safety, self.safety),
            Way::Link => (0.0, 0.0),
        };
        let beside = beside + slack;
        let mut points: Vec<AxisPos> = vec![*run[0].start()?];
        for s in run {
            match s {
                Segment::Line { b, .. } | Segment::Rotary { b, .. } => points.push(*b),
                _ => points.extend(
                    linearize(s, f64::from(tol))
                        .iter()
                        .filter_map(|l| l.end().copied()),
                ),
            }
        }
        let low = |p: &[AxisPos]| p[0].xyz.z().min(p[1].xyz.z());
        if points
            .windows(2)
            .all(|p| low(p) >= self.need(&p[0], &p[1], beside, above) - TOUCH)
        {
            return None;
        }
        let height = points
            .windows(2)
            .map(|p| self.need(&p[0], &p[1], self.safety + slack, self.safety))
            .chain(points.iter().map(|p| p.xyz.z()))
            .fold(f64::NEG_INFINITY, f64::max);
        let (first, last) = (points[0], points[points.len() - 1]);
        let mut out = Vec::with_capacity(points.len() + 2);
        let mut cur = at_height(&first, height);
        push(&mut out, first, cur, Motion::Retract, FeedRef::Rapid, tol);
        for p in &points[1..] {
            let next = at_height(p, height);
            push(&mut out, cur, next, Motion::Rapid, FeedRef::Rapid, tol);
            cur = next;
        }
        // A link ends where the tool cuts: it goes down there with care.
        let down = match w {
            Way::Rapid => last.xyz.z(),
            Way::Link => last.xyz.z().max((self.stock_top + self.safety).min(height)),
        };
        let above = if down == last.xyz.z() {
            last
        } else {
            at_height(&last, down)
        };
        push(&mut out, cur, above, Motion::Rapid, FeedRef::Rapid, tol);
        push(&mut out, above, last, Motion::Plunge, FeedRef::Plunge, tol);
        Some(out)
    }
}

#[cfg(test)]
mod tests;
