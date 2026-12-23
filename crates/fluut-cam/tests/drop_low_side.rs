// SPDX-License-Identifier: MIT OR Apache-2.0

//! Drops that are too low beside an edge of a round part (#153).
//!
//! The part is a bar of radius 10 about X, from x = 1.2 to 38.8, with a slot
//! along its whole length: 4 wide, its flat floor 5 from the axis, at an
//! angle from +Z towards +Y. Everything here is the same at each X, so the
//! right height of a flat tool is the highest point of the bar's outline
//! within the tool's radius in Y.

use fluut_cam::cutter::solve::SolveStats;
use fluut_cam::cutter::synth::{Builder, line};
use fluut_cam::cutter::{BuildOptions, Cutter, DropOptions, QueryGeometry, drop};
use fluut_geom::{Curve3, Frame, Interval, Point3, Surface, UvBox, Vec3};
use fluut_topo::BrepBody;
use std::f64::consts::TAU;

const BAR: f64 = 10.0;
const HALF: f64 = 2.0;
const FLOOR: f64 = 5.0;
const ENDS: (f64, f64) = (1.2, 38.8);
/// The middle of the bar, far from its ends.
const X: f64 = 20.0;

fn iv(lo: f64, hi: f64) -> Interval {
    Interval { lo, hi }
}

/// The slot's section, across it and out from the axis: down one wall,
/// along the floor and up the other.
fn section() -> [(f64, f64); 4] {
    let top = (BAR * BAR - HALF * HALF).sqrt();
    [(HALF, top), (HALF, FLOOR), (-HALF, FLOOR), (-HALF, top)]
}

/// Across the slot at `deg` and out along it, as `(y, z)`.
fn directions(deg: f64) -> [(f64, f64); 2] {
    let (s, c) = libm::sincos(deg.to_radians());
    [(c, -s), (s, c)]
}

/// The bar with its slot at `deg`.
fn bar(deg: f64) -> BrepBody {
    let [across, up] = directions(deg).map(|(y, z)| Vec3::new(0.0, y, z));
    let x = Vec3::new(1.0, 0.0, 0.0);
    let at = |(a, u): (f64, f64), x: f64| Point3::new(x, 0.0, 0.0) + across * a + up * u;
    let len = ENDS.1 - ENDS.0;
    let mut b = Builder::new("bar");
    // The outside, about X from the slot's direction.
    let half = libm::asin(HALF / BAR);
    let turn = iv(half, TAU - half);
    let frame = Frame::new(at((0.0, 0.0), ENDS.0), x, up).unwrap();
    b.patch(
        Surface::Cylinder { frame, r: BAR },
        UvBox {
            u: turn,
            v: iv(0.0, len),
        },
    );
    for w in section().windows(2) {
        let (p, q) = (at(w[0], ENDS.0), at(w[1], ENDS.0));
        let (da, du) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
        let n = across * du + up * -da;
        // v along n × x: from the end that lies back.
        let o = if (q - p).dot(n.cross(x)) > 0.0 { p } else { q };
        b.patch(
            Surface::plane(Frame::new(o, n, x).unwrap()),
            UvBox {
                u: iv(0.0, len),
                v: iv(0.0, (q - p).length()),
            },
        );
    }
    // The ends: the arc, then the section.
    for (e, out) in [(ENDS.0, -1.0), (ENDS.1, 1.0)] {
        let round = Frame::new(at((0.0, 0.0), e), x, up).unwrap();
        let arc = b.edge(Curve3::circle(round, BAR), turn, at((0.0, 0.0), e));
        let mut lp = vec![(arc, true)];
        for w in section().windows(2) {
            let (c, range) = line(at(w[0], e), at(w[1], e)).unwrap();
            lp.push((b.edge(Some(c), range, at(w[0], e)), true));
        }
        if out < 0.0 {
            lp = lp.into_iter().rev().map(|(e, _)| (e, false)).collect();
        }
        let f = Frame::new(at((0.0, 0.0), e), x * out, up).unwrap();
        b.face(Surface::plane(f), true, &[lp]);
    }
    b.build()
}

/// The right height of a flat tool of radius `r` at `y`: the highest point
/// of the outline in the strip from `y − r` to `y + r`. It is at the top of
/// an arc, at a side of the strip or at a corner of the slot.
fn right(deg: f64, r: f64, y: f64) -> Option<f64> {
    let [across, up] = directions(deg);
    let corners = section().map(|(a, u)| (across.0 * a + up.0 * u, across.1 * a + up.1 * u));
    let mut best: Option<f64> = None;
    let mut meet = |z: f64| best = Some(best.map_or(z, |b| b.max(z)));
    for &(cy, cz) in &corners {
        if (cy - y).abs() <= r {
            meet(cz);
        }
    }
    // The slot's walls and floor at the sides of the strip.
    for w in corners.windows(2) {
        for side in [y - r, y + r] {
            let t = (side - w[0].0) / (w[1].0 - w[0].0);
            if (0.0..=1.0).contains(&t) {
                meet(w[0].1 + t * (w[1].1 - w[0].1));
            }
        }
    }
    // The outside, where the slot has not cut it away.
    let whole = |y: f64, z: f64| {
        let (a, u) = (y * across.0 + z * across.1, y * up.0 + z * up.1);
        u < 0.0 || a.abs() >= HALF
    };
    for side in [y - r, y + r, 0.0] {
        if (side - y).abs() <= r && side.abs() <= BAR {
            let z = (BAR * BAR - side * side).sqrt();
            for z in [z, -z] {
                if whole(side, z) {
                    meet(z);
                }
            }
        }
    }
    best
}

fn found(q: &QueryGeometry, r: f64, y: f64) -> Option<f64> {
    let c = Cutter::flat(2.0 * r).unwrap();
    let mut st = SolveStats::default();
    drop(q, &c, X, y, &DropOptions::default(), &mut st).map(|c| c.tau)
}

/// Every place of a grid of slot angles and Y where a flat tool of `r` ends
/// more than `tol` below the right height: `(deg, y, found, right)`.
fn low(r: f64, tol: f64) -> Vec<(f64, f64, Option<f64>, f64)> {
    let mut out = Vec::new();
    for d in 0..36 {
        let deg = f64::from(d) * 10.0 + 0.3;
        let body = bar(deg);
        let q = QueryGeometry::new(&body, &BuildOptions::default());
        assert!(q.issues.is_empty(), "{:?}", q.issues);
        for k in 0..=80 {
            let y = -10.0 + f64::from(k) * 0.25;
            let Some(want) = right(deg, r, y) else {
                continue;
            };
            let got = found(&q, r, y);
            if got.is_none_or(|g| g < want - tol) {
                out.push((deg, y, got, want));
            }
        }
    }
    out
}

/// The places of [`low`] when the fault was found: the tool's radius, the
/// slot's angle, Y, the height found and the right height. The tool lands on
/// the lower side of the bar, up to 8.72 mm too low. All are beside the edge
/// of a slot that is near the side of the bar.
#[rustfmt::skip]
const PLACES: [(f64, f64, f64, f64, f64); 41] = [
    (0.001, 50.3, 9.0, -4.356834, 4.360963),
    (0.001, 50.3, 9.25, -3.797236, 3.802105),
    (0.001, 50.3, 9.5, -3.119455, 3.125540),
    (0.001, 50.3, 9.75, -2.217656, 2.226432),
    (0.001, 60.3, 9.75, -2.217656, 2.226432),
    (0.001, 300.3, -9.75, -2.217656, 2.226432),
    (0.001, 300.3, -9.5, -3.119455, 3.125540),
    (0.001, 310.3, -9.75, -2.217656, 2.226432),
    (0.001, 310.3, -9.5, -3.119455, 3.125540),
    (0.001, 310.3, -9.25, -3.797236, 3.802105),
    (0.001, 310.3, -9.0, -4.356834, 4.360963),
    (0.01, 50.3, 9.0, -4.338191, 4.379486),
    (0.01, 50.3, 9.25, -3.775235, 3.823925),
    (0.01, 50.3, 9.5, -3.091909, 3.152761),
    (0.01, 50.3, 9.75, -2.177705, 2.265480),
    (0.01, 60.3, 9.75, -2.177705, 2.265480),
    (0.01, 300.3, -9.75, -2.177705, 2.265480),
    (0.01, 300.3, -9.5, -3.091909, 3.152761),
    (0.01, 310.3, -9.75, -2.177705, 2.265480),
    (0.01, 310.3, -9.5, -3.091909, 3.152761),
    (0.01, 310.3, -9.25, -3.775235, 3.823925),
    (0.01, 310.3, -9.0, -4.338191, 4.379486),
    (0.1, 50.3, 9.0, -4.146082, 4.559605),
    (0.1, 50.3, 9.25, -3.546477, 4.034538),
    (0.1, 50.3, 9.5, -2.800000, 3.411744),
    (0.1, 50.3, 9.75, -1.725543, 2.622499),
    (0.1, 60.3, 9.75, -1.725543, 2.622499),
    (0.1, 300.3, -9.75, -1.725543, 2.622499),
    (0.1, 310.3, -9.75, -1.725543, 2.622499),
    (0.1, 310.3, -9.5, -2.800000, 3.411744),
    (0.1, 310.3, -9.25, -3.546477, 4.034538),
    (0.1, 310.3, -9.0, -4.146082, 4.559605),
    (0.25, 50.3, 9.25, -3.122499, 4.358899),
    (0.25, 50.3, 9.5, -2.222049, 3.799671),
    (0.25, 50.3, 9.75, -0.000114, 3.122499),
    (0.25, 300.3, -9.75, -0.000114, 3.122499),
    (0.25, 310.3, -9.75, -0.000114, 3.122499),
    (0.25, 310.3, -9.5, -2.222049, 3.799671),
    (0.25, 310.3, -9.25, -3.122499, 4.358899),
    (0.5, 50.3, 9.5, -0.000127, 4.358899),
    (0.5, 310.3, -9.5, -0.000127, 4.358899),
];

#[test]
#[ignore = "issue 153"]
fn a_small_flat_tool_does_not_fall_to_the_lower_side_of_a_bar() {
    let mut wrong = Vec::new();
    for (r, deg, y, before, want) in PLACES {
        assert!((right(deg, r, y).unwrap() - want).abs() < 1e-6);
        let body = bar(deg);
        let q = QueryGeometry::new(&body, &BuildOptions::default());
        let got = found(&q, r, y);
        if got.is_none_or(|g| (g - want).abs() > 1e-6) {
            wrong.push(format!(
                "radius {r}, slot at {deg}, y {y}: {got:?}, right {want}, was {before}"
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {} places:\n{}",
        wrong.len(),
        PLACES.len(),
        wrong.join("\n")
    );
}

/// The whole grid the places come from: 36 slot angles and 81 places in Y.
#[test]
#[ignore = "issue 153"]
fn no_small_flat_tool_is_too_low_on_a_bar_with_a_slot() {
    for r in [0.0005, 0.001, 0.01, 0.05, 0.1, 0.25, 0.5] {
        let l = low(r, 1e-6);
        assert!(l.is_empty(), "radius {r}: {} too low: {l:?}", l.len());
    }
}

/// Wider tools are right everywhere on the grid.
#[test]
fn wide_flat_tools_are_not_too_low_on_a_bar_with_a_slot() {
    for r in [1.0, 3.0] {
        let l = low(r, 1e-6);
        assert!(l.is_empty(), "radius {r}: {} too low: {l:?}", l.len());
    }
}
