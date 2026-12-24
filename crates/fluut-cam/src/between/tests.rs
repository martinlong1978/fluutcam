// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;

fn at(a: f64, r: f64) -> Place {
    Place {
        x: 0.0,
        a,
        r,
        grad: Vec2::new(0.0, 0.0),
    }
}

fn knots(rs: &[f64]) -> Vec<Knot> {
    (rs.iter().enumerate())
        .map(|(i, &r)| Knot {
            at: at(i as f64, r),
            keep: false,
        })
        .collect()
}

fn ar(p: &[Place]) -> Vec<(f64, f64)> {
    p.iter().map(|p| (p.a, p.r)).collect()
}

fn way(a: f64, r: f64, over: Option<f64>) -> Way {
    Way { to: at(a, r), over }
}

#[test]
fn the_path_goes_over_what_is_not_free() {
    let ways = [
        way(1.0, 5.0, None),
        way(2.0, 5.0, Some(7.0)),
        way(3.0, 6.0, Some(8.0)),
        way(4.0, 4.0, None),
    ];
    let p: Vec<_> = (lay(at(0.0, 5.0), &ways, |_| false).iter())
        .map(|k| (k.at.a, k.at.r))
        .collect();
    let want = [
        (0.0, 5.0),
        (1.0, 5.0),
        (1.0, 7.0),
        (2.0, 8.0),
        (3.0, 8.0),
        (3.0, 6.0),
        (4.0, 4.0),
    ];
    assert_eq!(p, want);
    // At the ends too, and never under a place itself.
    let p: Vec<_> = (lay(at(0.0, 5.0), &[way(1.0, 9.0, Some(7.0))], |_| false).iter())
        .map(|k| (k.at.a, k.at.r))
        .collect();
    assert_eq!(p, [(0.0, 5.0), (0.0, 7.0), (1.0, 9.0), (1.0, 9.0)]);
}

#[test]
fn points_left_out_are_near_the_path() {
    let mut k = knots(&[0.0, 0.01, -0.01, 0.0, 1.0, 2.0, 3.0]);
    assert_eq!(ar(&thin(&k, 0.02)), [(0.0, 0.0), (3.0, 0.0), (6.0, 3.0)]);
    k[2].keep = true;
    let p = ar(&thin(&k, 0.02));
    assert!(p.contains(&(2.0, -0.01)), "{p:?}");
    // Straight up and down stays.
    let mut k = knots(&[0.0, 0.0, 5.0, 5.0, 5.0]);
    k[2].at.a = 1.0;
    assert_eq!(
        ar(&thin(&k, 0.1)),
        [(0.0, 0.0), (1.0, 0.0), (1.0, 5.0), (4.0, 5.0)]
    );
    assert!(thin(&[], 0.1).is_empty());
}

/// Any curve: every point left out is within the limit of the new path.
#[test]
fn a_thinned_curve_is_within_the_limit() {
    for (f, off) in [(0.05, 0.01), (0.3, 0.05), (1.1, 0.2)] {
        let rs: Vec<f64> = (0..200)
            .map(|i| libm::sin(f64::from(i) * f) + 0.01 * f64::from(i % 3))
            .collect();
        let k = knots(&rs);
        let p = thin(&k, off);
        assert!(p.len() < k.len());
        for w in p.windows(2) {
            for i in w[0].a as usize..=w[1].a as usize {
                let t = (i as f64 - w[0].a) / (w[1].a - w[0].a);
                let r = w[0].r + t * (w[1].r - w[0].r);
                assert!((r - rs[i]).abs() <= off + 1e-12, "{f} {i}");
            }
        }
    }
}

/// The core is the tool without its outer `safe`.
#[test]
fn the_core_is_what_is_deeper() {
    for (d, corner, core) in [
        (10.0, 0.0, (0.0, 4.9, 0.1)),
        (10.0, 5.0, (4.9, 0.0, 5.0)),
        (10.0, 1.0, (0.9, 4.0, 1.0)),
        (10.0, 0.05, (0.0, 4.9, 0.1)),
    ] {
        let b = Between::new(Cutter::new(d, corner).unwrap(), 0.0, 0.0, 0.1, 0.1, 6);
        let got = (b.corner, b.flat, b.up);
        let near = |a: f64, b: f64| (a - b).abs() < 1e-12;
        assert!(
            near(got.0, core.0) && near(got.1, core.1) && near(got.2, core.2),
            "{d} {corner}: {got:?}"
        );
    }
}
