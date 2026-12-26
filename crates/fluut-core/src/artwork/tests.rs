// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use fluut_geom::{BSplineCurve3, Point3};

/// Knuth's generator: the same cases on every machine.
struct Rng(u64);

impl Rng {
    /// From -50 to 50.
    fn coordinate(&mut self) -> f64 {
        self.0 = (self.0)
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) % 10_001) as f64 / 100.0 - 50.0
    }
}

/// The cubic curve with these poles.
fn cubic(p: [[f64; 2]; 4]) -> WireCurve {
    let poles = p.map(|p| Point3::new(p[0], p[1], 0.0)).to_vec();
    let knots = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
    let c = BSplineCurve3::new(3, knots, poles, None).unwrap();
    WireCurve {
        curve: Curve3::BSpline(Arc::new(c)),
        range: Interval { lo: 0.0, hi: 1.0 },
    }
}

/// The least and the greatest value of a cubic, from its derivative.
fn ends_of(p: [f64; 4]) -> [f64; 2] {
    let at = |t: f64| {
        let u = 1.0 - t;
        u * u * u * p[0] + 3.0 * u * u * t * p[1] + 3.0 * u * t * t * p[2] + t * t * t * p[3]
    };
    let (d0, d1, d2) = (p[1] - p[0], p[2] - p[1], p[3] - p[2]);
    let (a, b, c) = (d0 - 2.0 * d1 + d2, d1 - d0, d0);
    let mut v = vec![at(0.0), at(1.0)];
    let disc = b * b - a * c;
    if disc >= 0.0 && a.abs() > 1e-12 {
        for t in [(-b + disc.sqrt()) / a, (-b - disc.sqrt()) / a] {
            if (0.0..=1.0).contains(&t) {
                v.push(at(t));
            }
        }
    }
    [
        v.iter().copied().fold(f64::INFINITY, f64::min),
        v.iter().copied().fold(f64::NEG_INFINITY, f64::max),
    ]
}

#[test]
fn the_box_of_a_spline_is_exact() {
    let mut rng = Rng(4);
    for case in 0..300 {
        let p: [[f64; 2]; 4] = std::array::from_fn(|_| [rng.coordinate(), rng.coordinate()]);
        let [x0, x1] = ends_of(p.map(|p| p[0]));
        let [y0, y1] = ends_of(p.map(|p| p[1]));
        let b = bounds(&[cubic(p)]).unwrap();
        for (a, w) in b.iter().zip([x0, y0, x1, y1]) {
            assert!((a - w).abs() < 1e-6, "case {case}: {b:?}, {p:?}");
        }
    }
    assert_eq!(bounds(&[]), None);
}

#[test]
fn quarter_turns_are_exact() {
    let p = Point3::new(3.0, 7.0, 0.0);
    for (d, x, y) in [
        (0.0, 3.0, 7.0),
        (90.0, -7.0, 3.0),
        (180.0, -3.0, -7.0),
        (-90.0, 7.0, -3.0),
        (450.0, -7.0, 3.0),
    ] {
        assert_eq!(turned(d).apply_point(p), Point3::new(x, y, 0.0), "{d}");
    }
    let q = turned(30.0).apply_point(Point3::new(2.0, 0.0, 0.0));
    assert!((q.y() - 1.0).abs() < 1e-12 && q.x() > 0.0);
}

#[test]
fn every_edge_is_named() {
    let over = over_edge([-1.0, -2.0, 103.0, 84.0], [100.0, 80.0]);
    assert_eq!(
        over,
        [("left", 1.0), ("front", 2.0), ("right", 3.0), ("back", 4.0)]
    );
    assert_eq!(over_edge([0.0, 0.0, 100.0, 80.0], [100.0, 80.0]), []);
}
