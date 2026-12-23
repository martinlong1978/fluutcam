// SPDX-License-Identifier: MIT OR Apache-2.0

//! What turns with A against what stands on the table (#158, D11 §5).
//!
//! A body that turns is a solid of revolution about the axis (a round
//! stock, a chuck, a tailstock), which a turn does not move, or a bar along
//! X with a rectangular section (a block of stock, the box of the part, a
//! clamp or a jaw that turns). A fixture that stands on the table is a box.
//! Both have a range of X, and across X two rectangles are left: one that
//! turns about the origin and one that stands still. They are apart exactly
//! when the direction of a side of one of them parts them.
//!
//! As in [`super::check`], no angle is sampled. Over a range of A the
//! corners of the one rectangle seen from the other are sine waves with
//! known ranges. A range of A in which one of the four directions parts the
//! rectangles is clear, all of it. Any other is halved, the earlier half
//! first, until the waves are at most [`super::check::WIDTH`] wide; what is
//! still not clear then is a meeting. So no meeting is missed, and one that
//! is named is one or is within [`super::check::BOUND`] of being one. A
//! touch is clear.

use super::FixtureShape;
use super::check::{MAX_HALVINGS, TOUCH, WIDTH, wave};
use fluut_geom::Aabb3;

type Range = (f64, f64);

/// How near to the part a fixture on the table may be, or how deep in it,
/// and still count as one that holds it, mm.
pub(crate) const HOLDS: f64 = 0.1;

/// The section of a turning body across X, at A = 0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Section {
    /// The radii at the lower and at the upper end of the X range.
    Round(f64, f64),
    /// The ranges of Y and Z.
    Bar(Range, Range),
}

/// A body that turns with A.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Turning {
    pub x: Range,
    pub section: Section,
}

/// A box that stands on the table: its ranges of X, Y and Z.
pub(crate) type Still = [Range; 3];

/// Where a turning body first meets a box on the table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Meeting {
    /// The angle, degrees.
    pub a: f64,
    /// The place in the machine's coordinates.
    pub at: [f64; 3],
    /// The same place on the body as it lies at A = 0.
    pub on_body: [f64; 3],
}

/// The box of `f` when it stands on the table.
pub(crate) fn still(f: &FixtureShape) -> Option<Still> {
    match f {
        FixtureShape::Box {
            min,
            max,
            turns: false,
            ..
        } => Some(std::array::from_fn(|i| (min[i], max[i]))),
        _ => None,
    }
}

/// `p` turned by `a` radians about X.
fn turned(p: (f64, f64), a: f64) -> (f64, f64) {
    let (s, c) = libm::sincos(a);
    (c * p.0 - s * p.1, s * p.0 + c * p.1)
}

fn corners(y: Range, z: Range) -> [(f64, f64); 4] {
    [(y.0, z.0), (y.1, z.0), (y.1, z.1), (y.0, z.1)]
}

/// The ranges of Y and Z of `corners` over a turn by `a.0` to `a.1`
/// radians, and the widest range of one corner.
fn swept(corners: &[(f64, f64); 4], a: Range) -> (Range, Range, f64) {
    let none = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut y, mut z, mut width) = (none, none, 0.0_f64);
    for &(cy, cz) in corners {
        let (ry, rz) = (wave(cy, -cz, a.0, a.1), wave(cz, cy, a.0, a.1));
        y = (y.0.min(ry.0), y.1.max(ry.1));
        z = (z.0.min(rz.0), z.1.max(rz.1));
        width = width.max(ry.1 - ry.0).max(rz.1 - rz.0);
    }
    (y, z, width)
}

/// How far `a` and `b` reach into each other; negative when they are apart.
fn overlap(a: Range, b: Range) -> f64 {
    (a.1 - b.0).min(b.1 - a.0)
}

/// How far the rectangle `bar`, turned anywhere between `a.0` and `a.1`
/// radians, can reach into `still`, and how wide the waves are.
fn depth(bar: (Range, Range), still: (Range, Range), a: Range) -> (f64, f64) {
    let (y, z, w0) = swept(&corners(bar.0, bar.1), a);
    // The box on the table as the body sees it: turned the other way.
    let (u, v, w1) = swept(&corners(still.0, still.1), (-a.1, -a.0));
    let d = overlap(y, still.0)
        .min(overlap(z, still.1))
        .min(overlap(u, bar.0))
        .min(overlap(v, bar.1));
    (d, w0.max(w1))
}

/// The point of `r` nearest to `p`.
fn nearest(p: (f64, f64), r: (Range, Range)) -> (f64, f64) {
    (p.0.clamp(r.0.0, r.0.1), p.1.clamp(r.1.0, r.1.1))
}

/// A place where `bar`, turned by `a` radians, and `still` meet: the middle
/// of what they share, or the nearest place when they only come close.
fn contact(bar: (Range, Range), still: (Range, Range), a: f64) -> (f64, f64) {
    // Cut the turned bar by the four sides of the box.
    let mut shape: Vec<(f64, f64)> = corners(bar.0, bar.1).map(|p| turned(p, a)).to_vec();
    let sides: [(bool, f64, f64); 4] = [
        (true, still.0.0, 1.0),
        (true, still.0.1, -1.0),
        (false, still.1.0, 1.0),
        (false, still.1.1, -1.0),
    ];
    for (is_y, side, sense) in sides {
        let inside = |p: (f64, f64)| sense * (if is_y { p.0 } else { p.1 } - side);
        let mut next = Vec::with_capacity(shape.len() + 1);
        for (i, &p) in shape.iter().enumerate() {
            let q = shape[(i + 1) % shape.len()];
            let (dp, dq) = (inside(p), inside(q));
            if dp >= 0.0 {
                next.push(p);
            }
            if (dp >= 0.0) != (dq >= 0.0) {
                let t = dp / (dp - dq);
                next.push((p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t));
            }
        }
        shape = next;
    }
    if !shape.is_empty() {
        let n = shape.len() as f64;
        let sum = shape.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0, s.1 + p.1));
        return (sum.0 / n, sum.1 / n);
    }
    let gap = |p: (f64, f64), q: (f64, f64)| libm::hypot(p.0 - q.0, p.1 - q.1);
    let of_bar = corners(bar.0, bar.1).map(|p| {
        let p = turned(p, a);
        let q = nearest(p, still);
        (gap(p, q), q)
    });
    let of_box = corners(still.0, still.1).map(|q| {
        let p = turned(q, -a);
        (gap(p, nearest(p, bar)), q)
    });
    of_bar
        .into_iter()
        .chain(of_box)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or((still.0.0, still.1.0), |c| c.1)
}

impl Turning {
    /// A bar with the box `b` at A = 0.
    pub fn bar(b: &Aabb3) -> Turning {
        Turning {
            x: (b.min.x(), b.max.x()),
            section: Section::Bar((b.min.y(), b.max.y()), (b.min.z(), b.max.z())),
        }
    }

    /// A cylinder about the axis.
    pub fn round(radius: f64, x: Range) -> Turning {
        Turning {
            x,
            section: Section::Round(radius, radius),
        }
    }

    /// `f`, which is given at A = 0, when it turns.
    pub fn of(f: &FixtureShape) -> Option<Turning> {
        match f {
            FixtureShape::Revolved { x, r, .. } => Some(Turning {
                x: *x,
                section: Section::Round(r.0, r.1),
            }),
            FixtureShape::Box {
                min,
                max,
                turns: true,
                ..
            } => Some(Turning {
                x: (min[0], max[0]),
                section: Section::Bar((min[1], max[1]), (min[2], max[2])),
            }),
            FixtureShape::Box { .. } => None,
        }
    }

    /// The body `by` mm further along X.
    pub fn shifted(mut self, by: f64) -> Turning {
        self.x = (self.x.0 + by, self.x.1 + by);
        self
    }

    /// Whether `other` lies within this body at every angle.
    pub fn holds(&self, other: &Turning) -> bool {
        if other.x.0 < self.x.0 || other.x.1 > self.x.1 {
            return false;
        }
        match (self.section, other.section) {
            (Section::Bar(y, z), Section::Bar(v, w)) => {
                y.0 <= v.0 && y.1 >= v.1 && z.0 <= w.0 && z.1 >= w.1
            }
            (Section::Round(a, b), Section::Bar(y, z)) => corners(y, z)
                .iter()
                .all(|c| libm::hypot(c.0, c.1) <= a.min(b)),
            (Section::Round(a, b), Section::Round(c, d)) => c.max(d) <= a.min(b),
            (Section::Bar(..), Section::Round(..)) => false,
        }
    }

    /// The X range both the body and `t` cover; a touch does not count.
    fn shared_x(&self, t: &Still) -> Option<Range> {
        let x = (self.x.0.max(t[0].0), self.x.1.min(t[0].1));
        (x.1 - x.0 > TOUCH).then_some(x)
    }

    /// The largest radius of a round body within `x`.
    fn radius(&self, r: Range, x: Range) -> f64 {
        let at = |p: f64| r.0 + (r.1 - r.0) * (p - self.x.0) / (self.x.1 - self.x.0);
        if r.0 == r.1 {
            r.0
        } else {
            at(x.0).max(at(x.1))
        }
    }

    /// How far the body as it stands at `a` degrees reaches into `t`:
    /// negative when it is clear, 0 for a touch; `None` when they share no
    /// X.
    pub fn reach(&self, t: &Still, a: f64) -> Option<f64> {
        let x = self.shared_x(t)?;
        Some(match self.section {
            Section::Round(r0, r1) => {
                let p = nearest((0.0, 0.0), (t[1], t[2]));
                self.radius((r0, r1), x) - libm::hypot(p.0, p.1)
            }
            Section::Bar(y, z) => {
                let a = (a % 360.0).to_radians();
                depth((y, z), (t[1], t[2]), (a, a)).0
            }
        })
    }

    /// Where the body first meets `t` as it turns from `turn.0` to `turn.1`
    /// degrees, its ends included; `None` when all of the turn is clear.
    pub fn meets(&self, t: &Still, turn: Range) -> Option<Meeting> {
        let x = self.shared_x(t)?;
        let mid_x = 0.5 * (x.0 + x.1);
        let meeting = |a: f64, (y, z): (f64, f64)| {
            let p = turned((y, z), -(a % 360.0).to_radians());
            Meeting {
                a,
                at: [mid_x, y, z],
                on_body: [mid_x, p.0, p.1],
            }
        };
        let still = (t[1], t[2]);
        let bar = match self.section {
            Section::Round(r0, r1) => {
                let p = nearest((0.0, 0.0), still);
                let clear = libm::hypot(p.0, p.1) >= self.radius((r0, r1), x) - TOUCH;
                return (!clear).then(|| meeting(turn.0, p));
            }
            Section::Bar(y, z) => (y, z),
        };
        // From the first angle within one turn of 0, by at most one turn.
        let from = turn.0 % 360.0;
        let by = (turn.1 - turn.0).clamp(-360.0, 360.0);
        let at = |t: f64| (from + by * t).to_radians();
        let mut pieces = vec![((0.0_f64, 1.0_f64), 0u32)];
        while let Some((p, halvings)) = pieces.pop() {
            let (a, b) = (at(p.0), at(p.1));
            let (d, width) = depth(bar, still, (a.min(b), a.max(b)));
            if d <= TOUCH {
                continue;
            }
            let mid = 0.5 * (p.0 + p.1);
            if width <= WIDTH || halvings >= MAX_HALVINGS {
                return Some(meeting(turn.0 + by * mid, contact(bar, still, at(mid))));
            }
            pieces.push(((mid, p.1), halvings + 1));
            pieces.push(((p.0, mid), halvings + 1));
        }
        None
    }
}

#[cfg(test)]
mod tests;
