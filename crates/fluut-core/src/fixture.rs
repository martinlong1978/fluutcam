// SPDX-License-Identifier: MIT OR Apache-2.0

//! The fixtures of a Setup (spec 03 section 3.9.8) reduced to the shapes
//! that the calculation, the turn clearance and the simulation need: solids
//! of revolution about the rotary axis (a chuck, a tailstock) and boxes (a
//! clamp, the jaws of a vise), in the work frame W, whose X is the rotary
//! axis where there is one.

use fluut_cam::stock::sin_cos_deg;
use fluut_geom::{Aabb3, Point3};
use fluut_model::project::Fixture;

pub(crate) mod check;
pub(crate) mod clear;
pub(crate) mod turn;

/// A fixture in W.
#[derive(Debug, Clone, PartialEq)]
pub enum FixtureShape {
    /// A cylinder or cone about the axis between `x.0` and `x.1`, of radius
    /// `r.0` at `x.0` and `r.1` at `x.1`.
    Revolved {
        kind: &'static str,
        x: (f64, f64),
        r: (f64, f64),
    },
    /// A box. `min` and `max` are the box in W (the bounding box of the
    /// box as turned by the index angle); `radius` is the largest distance
    /// of the box from the axis, which a turn does not change. With `turns`
    /// it turns with A; else it stands still, as every box does in a
    /// `three_axis` Setup.
    Box {
        kind: &'static str,
        min: [f64; 3],
        max: [f64; 3],
        radius: f64,
        turns: bool,
    },
}

/// How a Setup holds its stock, for the fixtures placed by it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Held {
    /// The stock's box in W at A = 0, which a fixture that turns goes by.
    pub at_zero: Aabb3,
    /// The stock's box in W as the Setup is cut.
    pub stock: Aabb3,
    /// The index angle of an indexed Setup, degrees; 0 in the others.
    pub index_deg: f64,
    /// Whether X is a rotary axis: a `three_axis` Setup has none.
    pub axis: bool,
    /// Where in W the numbers of a clamp are counted from: the work zero, but
    /// on a Sheet the front left corner of the sheet, on its top. There a new
    /// work zero must not move a clamp (D19 decision 9).
    pub clamps_from: [f64; 3],
}

impl Held {
    /// A `three_axis` Setup with `stock`.
    pub fn flat(stock: Aabb3) -> Held {
        Held {
            at_zero: stock,
            stock,
            index_deg: 0.0,
            axis: false,
            clamps_from: [0.0; 3],
        }
    }

    /// The boxes of a clamp or a vise in W, each with its lowest and highest
    /// corner, before the index turn, and the angle of that turn.
    #[allow(clippy::type_complexity)]
    pub fn boxes(&self, f: &Fixture) -> (Vec<([f64; 3], [f64; 3])>, f64) {
        let (stock, deg) = self.by(f);
        let corner = |p: Point3| [p.x(), p.y(), p.z()];
        let mut out = f.boxes((corner(stock.min), corner(stock.max)));
        // A vise goes by the stock.
        if matches!(f, Fixture::Clamp { .. }) {
            for (min, max) in &mut out {
                for (i, by) in self.clamps_from.iter().enumerate() {
                    min[i] += by;
                    max[i] += by;
                }
            }
        }
        (out, deg)
    }

    /// Whether `f` turns with A.
    pub fn turns(&self, f: &Fixture) -> bool {
        self.axis && f.turns()
    }

    /// What the boxes of `f` go by: the stock at A = 0 and the index angle
    /// for one that turns, else the stock as it is cut and no turn.
    pub fn by(&self, f: &Fixture) -> (Aabb3, f64) {
        if self.turns(f) {
            (self.at_zero, self.index_deg)
        } else {
            (self.stock, 0.0)
        }
    }
}

impl FixtureShape {
    /// The shapes of `f`, one for each of its boxes. A clamp or a vise that
    /// turns is given at A = 0; in an indexed Setup it is bounded after the
    /// index turn. A chuck and a tailstock need a rotary axis: without one
    /// they have no shape.
    pub fn of(f: &Fixture, held: &Held) -> Vec<FixtureShape> {
        let kind = f.kind();
        let revolved = |x: (f64, f64), r: (f64, f64)| {
            let shape = FixtureShape::Revolved { kind, x, r };
            if held.axis { vec![shape] } else { Vec::new() }
        };
        match f {
            Fixture::Chuck { diameter, length } => {
                let r = 0.5 * diameter.v;
                let x = held.at_zero.min.x();
                revolved((x - length.v, x), (r, r))
            }
            Fixture::Tailstock {
                diameter,
                length,
                tip_diameter,
            } => {
                let r = 0.5 * diameter.v;
                let tip = tip_diameter.map_or(r, |t| 0.5 * t.v);
                let x = held.at_zero.max.x();
                revolved((x, x + length.v), (tip, r))
            }
            Fixture::Clamp { .. } | Fixture::Vise { .. } => {
                let turns = held.turns(f);
                let (boxes, deg) = held.boxes(f);
                boxes
                    .into_iter()
                    .map(|(min, max)| {
                        let y = min[1].abs().max(max[1].abs());
                        let z = min[2].abs().max(max[2].abs());
                        let (min, max) = turned(min, max, deg);
                        FixtureShape::Box {
                            kind,
                            min,
                            max,
                            radius: libm::hypot(y, z),
                            turns,
                        }
                    })
                    .collect()
            }
        }
    }

    /// The kind of fixture, as in the project file.
    pub fn kind(&self) -> &'static str {
        match self {
            FixtureShape::Revolved { kind, .. } | FixtureShape::Box { kind, .. } => kind,
        }
    }

    /// The X range the fixture covers.
    pub fn x_range(&self) -> (f64, f64) {
        match self {
            FixtureShape::Revolved { x, .. } => *x,
            FixtureShape::Box { min, max, .. } => (min[0], max[0]),
        }
    }

    /// Whether a turn of A moves the fixture, or passes along its surface.
    pub fn turns(&self) -> bool {
        match self {
            FixtureShape::Revolved { .. } => true,
            FixtureShape::Box { turns, .. } => *turns,
        }
    }

    /// The highest Z the fixture reaches; for one that turns, at any A.
    pub fn top(&self) -> f64 {
        match self {
            FixtureShape::Revolved { r, .. } => r.0.max(r.1),
            FixtureShape::Box {
                radius,
                turns: true,
                ..
            } => *radius,
            FixtureShape::Box { max, .. } => max[2],
        }
    }

    /// The fixture `by` mm further along X.
    pub(crate) fn shifted(mut self, by: f64) -> FixtureShape {
        match &mut self {
            FixtureShape::Revolved { x, .. } => *x = (x.0 + by, x.1 + by),
            FixtureShape::Box { min, max, .. } => {
                min[0] += by;
                max[0] += by;
            }
        }
        self
    }

    /// Whether `other` is the same fixture at the same place.
    pub(crate) fn same(&self, other: &FixtureShape) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() <= 1e-6;
        match (self, other) {
            (
                FixtureShape::Revolved { kind, x, r },
                FixtureShape::Revolved {
                    kind: k,
                    x: u,
                    r: v,
                },
            ) => {
                let ends = [(x.0, u.0), (x.1, u.1), (r.0, v.0), (r.1, v.1)];
                kind == k && ends.iter().all(|e| near(e.0, e.1))
            }
            (
                FixtureShape::Box {
                    kind,
                    min,
                    max,
                    turns,
                    ..
                },
                FixtureShape::Box {
                    kind: k,
                    min: u,
                    max: v,
                    turns: t,
                    ..
                },
            ) => {
                let corners = min.iter().zip(u).chain(max.iter().zip(v));
                kind == k && turns == t && corners.into_iter().all(|(a, b)| near(*a, *b))
            }
            _ => false,
        }
    }

    /// The largest distance from the axis of the part of the fixture whose
    /// X lies in `lo..=hi`; `None` when it does not reach into that range
    /// (a fixture that only touches it does not count), and for one that
    /// does not turn.
    pub fn radius_within(&self, lo: f64, hi: f64) -> Option<f64> {
        if !self.turns() {
            return None;
        }
        let (a, b) = self.x_range();
        let (from, to) = (a.max(lo), b.min(hi));
        if from >= to {
            return None;
        }
        Some(match self {
            FixtureShape::Revolved { x, r, .. } => {
                let at = |p: f64| r.0 + (r.1 - r.0) * (p - x.0) / (x.1 - x.0);
                at(from).max(at(to))
            }
            FixtureShape::Box { radius, .. } => *radius,
        })
    }
}

/// The box `min` to `max` turned by `deg` degrees about X: its bounding box.
fn turned(min: [f64; 3], max: [f64; 3], deg: f64) -> ([f64; 3], [f64; 3]) {
    let (sn, cs) = sin_cos_deg(deg);
    let mut tmin = [min[0], f64::INFINITY, f64::INFINITY];
    let mut tmax = [max[0], f64::NEG_INFINITY, f64::NEG_INFINITY];
    for py in [min[1], max[1]] {
        for pz in [min[2], max[2]] {
            let (ty, tz) = (cs * py - sn * pz, sn * py + cs * pz);
            tmin[1] = tmin[1].min(ty);
            tmax[1] = tmax[1].max(ty);
            tmin[2] = tmin[2].min(tz);
            tmax[2] = tmax[2].max(tz);
        }
    }
    (tmin, tmax)
}

/// The Z of the top of the highest of `fixtures` that stands still.
pub fn still_top(fixtures: &[FixtureShape]) -> Option<f64> {
    fixtures
        .iter()
        .filter_map(|f| match f {
            FixtureShape::Box {
                max, turns: false, ..
            } => Some(max[2]),
            _ => None,
        })
        .reduce(f64::max)
}

/// The largest distance from the axis of any of `fixtures` within the X
/// range `lo..=hi`.
pub fn radius_within(fixtures: &[FixtureShape], lo: f64, hi: f64) -> Option<f64> {
    fixtures
        .iter()
        .filter_map(|f| f.radius_within(lo, hi))
        .reduce(f64::max)
}
