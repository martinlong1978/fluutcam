// SPDX-License-Identifier: MIT OR Apache-2.0

//! Drop queries on the `dome` part (#75).

mod support;

use fluut_cam::cutter::solve::SolveStats;
use fluut_cam::cutter::{BuildOptions, Cutter, DropOptions, QueryGeometry, drop};
use support::finish::{brep, load_step};
use support::step::{self, DOME_CENTRE, DOME_RADIUS, DOME_SHOULDER};

/// The `dome` example project zeroes on the front left corner of a stock
/// 5 mm wider than the part all round, so the part lies 5 mm along X and Y.
const SHIFT: [f64; 3] = [5.0, 5.0, 0.0];

/// The simulation finds the part's top with a 0.001 mm flat tool. Along
/// x = 45, over the dome's centre, its drops used to fall through the dome
/// to the bottom face: the contact on the tool's rim was judged outside
/// the tool by rounding. Every drop over the dome, along and beside that
/// line, now finds the dome at its height.
#[test]
fn the_needle_finds_the_dome_along_its_centre_line() {
    let g = load_step(&step::dome(SHIFT));
    let q = QueryGeometry::new(brep(&g), &BuildOptions::default());
    assert!(q.issues.is_empty(), "{:?}", q.issues);
    let c = Cutter::flat(1e-3).unwrap();
    let rf = c.radius();
    let (cx, cy) = (DOME_CENTRE[0] + SHIFT[0], DOME_CENTRE[1] + SHIFT[1]);
    let r = DOME_RADIUS;
    let mut misses = Vec::new();
    let mut n = 0;
    for x in [cx - 0.37, cx - 1e-3, cx, cx + 1e-3, cx + 0.37] {
        for i in 0..=400 {
            let y = cy - r + 2.0 * r * i as f64 / 400.0;
            let d = ((x - cx) * (x - cx) + (y - cy) * (y - cy)).sqrt();
            let e = (d - rf).max(0.0);
            if e >= r - 0.01 {
                continue;
            }
            n += 1;
            let want = DOME_SHOULDER + (r * r - e * e).sqrt();
            let mut st = SolveStats::default();
            let got = drop(&q, &c, x, y, &DropOptions::default(), &mut st).map(|c| c.tau);
            if got.is_none_or(|t| (t - want).abs() > 1e-9) {
                misses.push((x, y, got, want));
            }
        }
    }
    assert!(n > 1900);
    assert!(
        misses.is_empty(),
        "{} of {n} drops missed, first {:?}",
        misses.len(),
        &misses[..misses.len().min(5)]
    );
}

/// Ball, flat and bull-nose tools along the same line meet the dome at
/// the heights its sphere gives them.
#[test]
fn tools_find_the_dome_along_its_centre_line() {
    let g = load_step(&step::dome(SHIFT));
    let q = QueryGeometry::new(brep(&g), &BuildOptions::default());
    let (cx, cy) = (DOME_CENTRE[0] + SHIFT[0], DOME_CENTRE[1] + SHIFT[1]);
    let r = DOME_RADIUS;
    for (c, corner) in [
        (Cutter::ball(6.0).unwrap(), 3.0),
        (Cutter::flat(6.0).unwrap(), 0.0),
        (Cutter::new(6.0, 1.0).unwrap(), 1.0),
    ] {
        let flat = c.flat_radius();
        for i in 0..=200 {
            let y = cy - 10.0 + 20.0 * i as f64 / 200.0;
            // The sphere grown by the corner radius touches the corner's
            // centre circle (radius `flat` about the axis) at τ + corner.
            let e = ((y - cy).abs() - flat).max(0.0);
            let grown = r + corner;
            let want = DOME_SHOULDER + (grown * grown - e * e).sqrt() - corner;
            let mut st = SolveStats::default();
            let got = drop(&q, &c, cx, y, &DropOptions::default(), &mut st)
                .map(|c| c.tau)
                .unwrap_or(f64::NEG_INFINITY);
            assert!(
                (got - want).abs() < 1e-7,
                "{c:?} at ({cx}, {y}): {got} vs {want}"
            );
        }
    }
}
