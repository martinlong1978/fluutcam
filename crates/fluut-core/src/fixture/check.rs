// SPDX-License-Identifier: MIT OR Apache-2.0

//! The check of a toolpath against the fixtures of its Setup, over the
//! whole length of every move (#129, D11 §5).
//!
//! A move is not sampled. For a piece of it, the ranges of the tip's X, Y
//! and Z and of a turned clamp's sides are known in closed form: a line is
//! linear, an arc or a helix a sine wave and a linear part, and a clamp
//! that turns with A a sine wave in each corner. A piece whose ranges keep
//! the tool on one side of the fixture is clear, all of it. Any other piece
//! is halved, earlier half first, until its ranges are at most [`WIDTH`]
//! wide; what is still not clear then is a hit. So no hit is missed, and a
//! place named as a hit meets the fixture or is within [`BOUND`] of it. A
//! tool that touches a fixture, or slides along a face of it, is clear.

use super::FixtureShape;
use crate::sim::SimNote;
use fluut_model::Diagnostic;
use fluut_model::project::Fixture;
use fluut_path::{AxisPos, Segment, ToolpathResult, linearize};
use std::f64::consts::{PI, TAU};

/// How near a tool can pass a fixture and still be reported, mm, along each
/// axis.
pub const BOUND: f64 = 1e-3;

/// The widest ranges of a piece that is not halved again, mm. The tool's
/// and the clamp's ranges can both be this far out.
const WIDTH: f64 = 0.5 * BOUND;

/// Overlap that is still a touch: rounding, mm.
const TOUCH: f64 = 1e-9;

/// Halvings after which a piece is as small as an `f64` tells apart.
const MAX_HALVINGS: u32 = 52;

type Range = (f64, f64);

/// The range of `u·cos θ + v·sin θ` for θ between `from` and `to`.
fn wave(u: f64, v: f64, from: f64, to: f64) -> Range {
    if u == 0.0 && v == 0.0 {
        return (0.0, 0.0);
    }
    let (from, to) = (from.min(to), from.max(to));
    let r = libm::hypot(u, v);
    let top = libm::atan2(v, u);
    // Whether θ passes `angle`, give or take whole turns.
    let passes = |angle: f64| angle + ((from - angle) / TAU).ceil() * TAU <= to;
    let at = |t: f64| {
        let (s, c) = libm::sincos(t);
        u * c + v * s
    };
    let (a, b) = (at(from), at(to));
    (
        if passes(top + PI) { -r } else { a.min(b) },
        if passes(top) { r } else { a.max(b) },
    )
}

/// The tip's way along one move, as a function of `t` from 0 to 1:
/// `c + u·cos(sweep·t) + v·sin(sweep·t) + k·t`, with A in degrees from
/// `a.0` to `a.1`.
struct Way {
    c: [f64; 3],
    u: [f64; 3],
    v: [f64; 3],
    k: [f64; 3],
    sweep: f64,
    a: (f64, f64),
    /// How far the true way can be from this one, mm.
    slack: f64,
}

impl Way {
    fn line(p: [f64; 3], q: [f64; 3], a: (f64, f64), slack: f64) -> Way {
        Way {
            c: p,
            u: [0.0; 3],
            v: [0.0; 3],
            k: [q[0] - p[0], q[1] - p[1], q[2] - p[2]],
            sweep: 0.0,
            a,
            slack,
        }
    }

    /// The ways of `seg`, in order: one, except for a spline.
    fn of(seg: &Segment, turning: bool) -> Vec<Way> {
        let angle = |p: &AxisPos| if turning { p.a.unwrap_or(0.0) } else { 0.0 };
        let xyz = |p: &AxisPos| [p.xyz.x(), p.xyz.y(), p.xyz.z()];
        match seg {
            Segment::Line { a, b, .. } | Segment::Rotary { a, b, .. } => {
                vec![Way::line(xyz(a), xyz(b), (angle(a), angle(b)), 0.0)]
            }
            Segment::Arc {
                a,
                b,
                centre,
                normal,
                sweep,
                ..
            }
            | Segment::Helix {
                a,
                b,
                centre,
                normal,
                sweep,
                ..
            } => {
                let n = normal.get();
                let d = a.xyz - *centre;
                let h = d.dot(n);
                let u = d - n * h;
                let v = n.cross(u);
                let k = n * (b.xyz - a.xyz).dot(n);
                let c = *centre + n * h;
                let mut way = Way {
                    c: [c.x(), c.y(), c.z()],
                    u: [u.x(), u.y(), u.z()],
                    v: [v.x(), v.y(), v.z()],
                    k: [k.x(), k.y(), k.z()],
                    sweep: *sweep,
                    a: (angle(a), angle(b)),
                    slack: 0.0,
                };
                // The end as written against the end as swept.
                let (end, to) = (way.at(1.0), xyz(b));
                let off = (0..3)
                    .map(|i| (end[i] - to[i]).abs())
                    .fold(0.0_f64, f64::max);
                way.slack = if off > TOUCH { off } else { 0.0 };
                vec![way]
            }
            Segment::Spline { .. } => {
                let tol = 0.25 * WIDTH;
                linearize(seg, tol)
                    .iter()
                    .filter_map(|l| {
                        let (a, b) = (l.start()?, l.end()?);
                        Some(Way::line(xyz(a), xyz(b), (angle(a), angle(b)), tol))
                    })
                    .collect()
            }
            Segment::Cycle { at, cycle, .. } => {
                let [x, y, z] = xyz(at);
                let top = z.max(cycle.retract_z);
                let bottom = z.min(cycle.depth_z);
                vec![Way::line(
                    [x, y, top],
                    [x, y, bottom],
                    (angle(at), angle(at)),
                    0.0,
                )]
            }
            Segment::Marker { .. } => Vec::new(),
        }
    }

    fn at(&self, t: f64) -> [f64; 3] {
        let (s, c) = libm::sincos(self.sweep * t);
        std::array::from_fn(|i| self.c[i] + self.u[i] * c + self.v[i] * s + self.k[i] * t)
    }

    /// The range of coordinate `i` from `t.0` to `t.1`.
    fn range(&self, i: usize, t: Range) -> Range {
        let w = wave(self.u[i], self.v[i], self.sweep * t.0, self.sweep * t.1);
        let (a, b) = (self.k[i] * t.0, self.k[i] * t.1);
        (
            self.c[i] + w.0 + a.min(b) - self.slack,
            self.c[i] + w.1 + a.max(b) + self.slack,
        )
    }

    /// The range of A from `t.0` to `t.1`, radians.
    fn angles(&self, t: Range) -> Range {
        let at = |t: f64| (self.a.0 + (self.a.1 - self.a.0) * t).to_radians();
        (at(t.0), at(t.1))
    }
}

/// A fixture as the tool meets it during a move.
enum Obstacle {
    /// It stands still, or turning changes nothing.
    Still(FixtureShape),
    /// A clamp that turns with A: its X range and its corners `(y, z)` at
    /// A = 0. At each A it counts as its bounding box.
    Turning { x: Range, corners: [(f64, f64); 4] },
}

impl Obstacle {
    fn kind(&self) -> &'static str {
        match self {
            Obstacle::Still(f) => f.kind(),
            Obstacle::Turning { .. } => "clamp",
        }
    }

    /// The box that holds the clamp at every A in `a`, and how much wider
    /// than at one of them its sides are.
    fn bounds(x: Range, corners: &[(f64, f64); 4], a: Range) -> ([Range; 3], f64) {
        let mut y = (f64::INFINITY, f64::NEG_INFINITY);
        let mut z = y;
        let mut spread = 0.0_f64;
        for &(cy, cz) in corners {
            // y·cos A − z·sin A and y·sin A + z·cos A
            let (ry, rz) = (wave(cy, -cz, a.0, a.1), wave(cz, cy, a.0, a.1));
            y = (y.0.min(ry.0), y.1.max(ry.1));
            z = (z.0.min(rz.0), z.1.max(rz.1));
            spread = spread.max(ry.1 - ry.0).max(rz.1 - rz.0);
        }
        ([x, y, z], spread)
    }

    /// Whether a vertical cylinder of radius `r` whose bottom is within
    /// `tip` is clear of the fixture at every A in `a`; else how wide the
    /// fixture's ranges are.
    fn clear(&self, tip: [Range; 3], r: f64, a: Range) -> Result<(), f64> {
        let (sides, spread) = match self {
            Obstacle::Still(FixtureShape::Revolved { x, r: fr, .. }) => {
                let (from, to) = ((tip[0].0 - r).max(x.0), (tip[0].1 + r).min(x.1));
                let radius = |p: f64| fr.0 + (fr.1 - fr.0) * (p - x.0) / (x.1 - x.0);
                // The nearest the tool comes to the axis.
                let dy = (tip[1].0 - r).max(-tip[1].1 - r).max(0.0);
                let dz = tip[2].0.max(0.0);
                let clear = from >= to - TOUCH
                    || libm::hypot(dy, dz) >= radius(from).max(radius(to)) - TOUCH;
                return if clear { Ok(()) } else { Err(0.0) };
            }
            Obstacle::Still(FixtureShape::Box { min, max, .. }) => {
                ([(min[0], max[0]), (min[1], max[1]), (min[2], max[2])], 0.0)
            }
            Obstacle::Turning { x, corners } => Obstacle::bounds(*x, corners, a),
        };
        let beside =
            |i: usize| tip[i].1 + r <= sides[i].0 + TOUCH || tip[i].0 - r >= sides[i].1 - TOUCH;
        if beside(0) || beside(1) || tip[2].0 >= sides[2].1 - TOUCH {
            Ok(())
        } else {
            Err(spread)
        }
    }
}

/// The error `sim.fixture` for the first place where the tool of `a`,
/// moving as `result` says, meets one of `fixtures`, which turn with A.
/// The tool is its cutter (and a wider shank) from the tip up, and the
/// holder from the overall length up, each a vertical cylinder that counts
/// as a square against a clamp. Every move is checked over its whole
/// length, a drilling cycle down to its depth.
///
/// A rotary Setup (`turning`: its fixtures and the stock's X in W) turns
/// them with A: at each A a clamp is the bounding box of the clamp turned
/// by it (#45). The message gives the tip as the machine has it, and the
/// note's place is where that is on the part at A = 0.
pub(crate) fn finding(
    fixtures: &[FixtureShape],
    result: &ToolpathResult,
    a: &fluut_sim::Assembly,
    turning: Option<(&[Fixture], (f64, f64))>,
) -> Option<SimNote> {
    let obstacles: Vec<Obstacle> = match turning {
        None => fixtures.iter().cloned().map(Obstacle::Still).collect(),
        Some((fx, stock_x)) => fx
            .iter()
            .map(|f| match f {
                Fixture::Clamp { min, max } => Obstacle::Turning {
                    x: (min[0].v, max[0].v),
                    corners: [
                        (min[1].v, min[2].v),
                        (max[1].v, min[2].v),
                        (min[1].v, max[2].v),
                        (max[1].v, max[2].v),
                    ],
                },
                _ => Obstacle::Still(FixtureShape::of(f, stock_x, 0.0)),
            })
            .collect(),
    };
    if obstacles.is_empty() {
        return None;
    }
    // Each part of the tool: its radius and its bottom above the tip.
    let cutter = a.tool.radius.max(a.shank.unwrap_or(0.0));
    let parts: Vec<(f64, f64)> = std::iter::once((cutter, 0.0))
        .chain(a.holder.map(|(r, from, _)| (r, from)))
        .collect();
    let pairs: Vec<(&Obstacle, (f64, f64))> = obstacles
        .iter()
        .flat_map(|o| parts.iter().map(move |&p| (o, p)))
        .collect();
    for (n, seg) in result.segments().enumerate() {
        for way in Way::of(seg, turning.is_some()) {
            if let Some((t, o)) = first_hit(&way, &pairs) {
                let p = way.at(t);
                // On the part at A = 0: back by the A of the hit.
                let (s, c) = libm::sincos(way.angles((t, t)).0);
                return Some(SimNote {
                    diagnostic: Diagnostic::error(
                        "sim.fixture",
                        format!(
                            "the tool meets the {} at ({:.3}, {:.3}, {:.3}), segment {n}",
                            o.kind(),
                            p[0],
                            p[1],
                            p[2]
                        ),
                    ),
                    place: Some([p[0], p[1] * c + p[2] * s, p[2] * c - p[1] * s]),
                });
            }
        }
    }
    None
}

/// The first place `t` of `way` where one of `pairs` (a fixture and a part
/// of the tool) meets, and the fixture.
fn first_hit<'a>(way: &Way, pairs: &[(&'a Obstacle, (f64, f64))]) -> Option<(f64, &'a Obstacle)> {
    // The pieces still to look at, the earliest last.
    let mut pieces = vec![((0.0, 1.0), 0u32)];
    while let Some((t, halvings)) = pieces.pop() {
        let tip = [way.range(0, t), way.range(1, t), way.range(2, t)];
        let a = way.angles(t);
        let mut met = None;
        let mut width = tip
            .iter()
            .map(|r| r.1 - r.0 - 2.0 * way.slack)
            .fold(0.0_f64, f64::max);
        for &(o, (r, up)) in pairs {
            let part = [tip[0], tip[1], (tip[2].0 + up, tip[2].1 + up)];
            if let Err(spread) = o.clear(part, r, a) {
                met.get_or_insert(o);
                width = width.max(spread);
            }
        }
        let Some(o) = met else {
            continue;
        };
        let mid = 0.5 * (t.0 + t.1);
        if width <= WIDTH || halvings >= MAX_HALVINGS {
            return Some((mid, o));
        }
        pieces.push(((mid, t.1), halvings + 1));
        pieces.push(((t.0, mid), halvings + 1));
    }
    None
}

#[cfg(test)]
mod tests;
