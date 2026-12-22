// SPDX-License-Identifier: MIT OR Apache-2.0

//! Plane sections of solids (spec 04 §4.4) on the test parts.

mod support;

use fluut_cam::cutter::synth::sculpted;
use fluut_cam::geometry::{BodyGeom, SetupBody, SetupGeometry};
use fluut_cam::region::Inside;
use fluut_cam::section::Sectioner;
use fluut_cam::{Cancelled, Monitor};
use fluut_geom::Point2;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use support::cam::load;
use support::step;

fn area_at(text: &str, z: f64) -> f64 {
    let g = load(text);
    let s = Sectioner::new(&g, 0.01).unwrap();
    s.section(z).unwrap().region.area()
}

#[test]
fn block_with_pocket_and_island() {
    let text = step::pocket_block([0.0; 3]);
    // Below the floor: the whole block; above: the walls and the island.
    assert!((area_at(&text, 5.0) - 4800.0).abs() < 1e-6);
    assert!((area_at(&text, 16.0) - 2500.0).abs() < 1e-6);
    let g = load(&text);
    let s = Sectioner::new(&g, 0.01).unwrap();
    let r = s.section(16.0).unwrap().region;
    assert_eq!(r.contains(Point2::new(40.0, 30.0)), Inside::In);
    assert_eq!(r.contains(Point2::new(20.0, 30.0)), Inside::Out);
    assert_eq!(r.contains(Point2::new(5.0, 30.0)), Inside::In);
    // Above the part: nothing.
    assert!(s.section(25.0).unwrap().region.is_empty());
}

#[test]
fn rounded_boss_and_holes() {
    // 40 × 30 with 5 mm corners.
    let want = 1200.0 - (4.0 - std::f64::consts::PI) * 25.0;
    assert!((area_at(&step::boss([0.0; 3]), 5.0) - want).abs() < 1e-6);
    // 80 × 50 block, two Ø5 through holes, a Ø10 counterbore and a Ø22
    // blind hole at Z 13.
    let r = |d: f64| std::f64::consts::PI * d * d / 4.0;
    let want = 4000.0 - 2.0 * r(5.0) - r(10.0) - r(22.0);
    let got = area_at(&step::holes([0.0; 3]), 13.0);
    assert!((got - want).abs() < 1e-3, "{got} {want}");
}

#[test]
fn curved_top() {
    // The ridge: a 60 × 40 block whose top is a convex cylinder along X.
    // At Z 12 the cylinder of radius 40 is cut where |y − 20| ≤ w.
    let zc = step::ridge_axis_z();
    let w = (40.0f64 * 40.0 - (12.0 - zc) * (12.0 - zc)).sqrt();
    let got = area_at(&step::ridge([0.0; 3]), 12.0);
    assert!((got - 60.0 * 2.0 * w).abs() < 1e-6, "{got} {}", 120.0 * w);
}

#[test]
fn sections_move_with_the_part() {
    let a = area_at(&step::pocket_block([0.0; 3]), 16.0);
    let b = area_at(&step::pocket_block([0.123, -4.5, 0.0]), 16.0);
    assert!((a - b).abs() < 1e-6);
}

#[test]
fn shaft_sections() {
    let text = step::shaft([0.0; 3]);
    let pi = std::f64::consts::PI;
    assert!((area_at(&text, 10.0) - pi * 225.0).abs() < 1e-6);
    assert!((area_at(&text, 40.0) - 400.0).abs() < 1e-6);
    assert!((area_at(&text, 70.0) - pi * 64.0).abs() < 1e-6);
}

/// The cone shaft turned so that its axis is X (model Z → X, model X → −Z),
/// as an indexed Setup turns a rotary part.
fn cone_shaft_on_x() -> fluut_cam::geometry::SetupGeometry {
    let g = load(&step::cone_shaft([0.0; 3]));
    let m = glam::DMat3::from_cols(
        glam::DVec3::new(0.0, 0.0, -1.0),
        glam::DVec3::new(0.0, 1.0, 0.0),
        glam::DVec3::new(1.0, 0.0, 0.0),
    );
    fluut_cam::geometry::SetupGeometry::transformed(
        &g.bodies,
        &fluut_geom::Affine::from_mat3_translation(m, fluut_geom::Vec3::new(0.0, 0.0, 0.0)),
    )
    .unwrap()
}

#[test]
fn turned_cone_just_inside_its_rim_closes() {
    // Planes parallel to the axis just inside the Ø18 rim cut the frustum in
    // a short hyperbola arc over its vertex, where the two half-cones meet
    // (#43). The section is the cap, the two cylinder lines and that arc.
    let g = cone_shaft_on_x();
    let s = Sectioner::new(&g, 0.01).unwrap();
    for z in [8.9, 8.95, 8.98, 8.99, 8.995] {
        let sec = s.section(z).unwrap_or_else(|e| panic!("Z {z}: {e}"));
        // Width 2w over the 10 mm cylinder, and a little more over the cone.
        let w = (81.0f64 - z * z).sqrt();
        let a = sec.region.area();
        assert!(
            a > 20.0 * w && a < 20.0 * w + 2.0 * w * (9.0 - z),
            "Z {z}: {a}"
        );
    }
}

#[test]
fn turned_cone_closes_at_coarse_tolerances() {
    // The frustum's sections are marched curves that stand off the cone by
    // up to half the machining tolerance between their nodes. Such a piece
    // still lies on the face (#43).
    let g = cone_shaft_on_x();
    for tol in [0.05, 0.1, 0.2] {
        let s = Sectioner::new(&g, tol).unwrap();
        for z in [7.0, 7.5, 8.0, 8.5, 8.9] {
            let sec = s
                .section(z)
                .unwrap_or_else(|e| panic!("tolerance {tol}, Z {z}: {e}"));
            let w = (81.0f64 - z * z).sqrt();
            let a = sec.region.area();
            assert!(
                a > 20.0 * w - tol && a < 20.0 * w + 2.0 * w * (9.0 - z),
                "tolerance {tol}, Z {z}: {a}"
            );
        }
    }
}

#[test]
fn edges_off_their_faces_by_more_than_the_model_tolerance() {
    // The model tolerance is 1e-6; the skewed edge leaves the X 10 face by
    // up to 4e-4 (2e-4 at Z 5), within the 1e-3 the pieces are joined by.
    // Its crossing still ends the X 10 face's section line (#43).
    let g = load(&step::skewed_block(4e-4));
    let s = Sectioner::new(&g, 0.01).unwrap();
    for z in [1.0, 5.0, 9.0] {
        let a = s
            .section(z)
            .unwrap_or_else(|e| panic!("Z {z}: {e}"))
            .region
            .area();
        assert!((a - 100.0).abs() < 1e-2, "Z {z}: {a}");
    }
}

#[test]
fn short_chords_of_curved_trims_at_coarse_tolerances() {
    // The cone shaft on X, turned about X so that no point of the trim
    // polygons lies at the bottom of its round ends. Just above the bottom
    // the Z 0 end is cut in a chord about 1 mm long, whose middle
    // lies inside the end's circle by less than a coarse machining
    // tolerance (#43). It still bounds the section.
    let g = load(&step::cone_shaft([0.0; 3]));
    let m = glam::DMat3::from_cols(
        glam::DVec3::new(0.0, 0.6, -0.8),
        glam::DVec3::new(0.0, 0.8, 0.6),
        glam::DVec3::new(1.0, 0.0, 0.0),
    );
    let g = fluut_cam::geometry::SetupGeometry::transformed(
        &g.bodies,
        &fluut_geom::Affine::from_mat3_translation(m, fluut_geom::Vec3::new(0.0, 0.0, 0.0)),
    )
    .unwrap();
    for tol in [0.01, 0.1, 0.2] {
        let s = Sectioner::new(&g, tol).unwrap();
        for d in [0.01, 0.02, 0.04] {
            let z = -9.0 + d;
            let sec = s
                .section(z)
                .unwrap_or_else(|e| panic!("tolerance {tol}, Z {z}: {e}"));
            let w = (81.0f64 - z * z).sqrt();
            let a = sec.region.area();
            assert!(
                (a - 20.0 * w).abs() < 0.1 * w,
                "tolerance {tol}, Z {z}: {a}"
            );
        }
    }
}

/// Cancels after `after` checks, and counts them.
struct Count {
    after: u64,
    checks: AtomicU64,
}

impl Count {
    fn new(after: u64) -> Count {
        Count {
            after,
            checks: 0.into(),
        }
    }
}

impl Monitor for Count {
    fn cancelled(&self) -> bool {
        self.checks.fetch_add(1, Relaxed) >= self.after
    }
}

/// Preparing the faces and one section of many faces look for a cancel at
/// every face, and stop at the first check that finds one (#42).
#[test]
fn a_cancel_stops_inside_one_section() {
    let g = SetupGeometry {
        bodies: vec![SetupBody {
            id: "b-s".into(),
            geom: BodyGeom::Brep(sculpted(5, 6.0, 4)),
        }],
    };
    let faces = 25;
    let cancelled = |r: std::thread::Result<()>| r.unwrap_err().is::<Cancelled>();
    // While the faces are prepared.
    let m = Count::new(faces / 2);
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = Sectioner::watched(&g, 0.01, Some(&m));
    }));
    assert!(cancelled(r));
    assert_eq!(m.checks.load(Relaxed), faces / 2 + 1);
    // Inside one section.
    let m = Count::new(u64::MAX);
    let s = Sectioner::watched(&g, 0.01, Some(&m)).unwrap();
    let before = m.checks.load(Relaxed);
    let _ = s.section(3.0);
    let checks = m.checks.load(Relaxed) - before;
    assert!(checks >= faces, "{checks} checks");
    let m = Count::new(before + checks / 2);
    let s = Sectioner::watched(&g, 0.01, Some(&m)).unwrap();
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = s.section(3.0);
    }));
    assert!(cancelled(r));
    assert_eq!(m.checks.load(Relaxed), before + checks / 2 + 1);
}

/// A monitor changes nothing in a section.
#[test]
fn a_watched_section_is_the_same() {
    let g = load(&step::pocket_block([0.0; 3]));
    let m = Count::new(u64::MAX);
    let plain = Sectioner::new(&g, 0.01).unwrap();
    let watched = Sectioner::watched(&g, 0.01, Some(&m)).unwrap();
    for z in [5.0, 16.0] {
        let (a, b) = (plain.section(z).unwrap(), watched.section(z).unwrap());
        assert_eq!(format!("{a:?}"), format!("{b:?}"));
    }
}
