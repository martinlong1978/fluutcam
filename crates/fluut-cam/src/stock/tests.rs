// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use crate::region::Inside;
use fluut_geom::{Point3, UnitVec3};
use fluut_path::{AxisPos, CycleKind, CycleParams, FeedRef, MotionInfo, Pass, PassKind};

fn block() -> LayeredStock {
    LayeredStock::planar(&Aabb3 {
        min: Point3::new(0.0, 0.0, 0.0),
        max: Point3::new(100.0, 50.0, 20.0),
    })
}

fn m(motion: Motion) -> MotionInfo {
    MotionInfo::new(motion, FeedRef::Cut, 0.01)
}

fn p(x: f64, y: f64, z: f64) -> AxisPos {
    AxisPos::xyz(Point3::new(x, y, z))
}

fn line(a: AxisPos, b: AxisPos, motion: Motion) -> Segment {
    Segment::Line { a, b, m: m(motion) }
}

fn result(segs: Vec<Segment>) -> ToolpathResult {
    ToolpathResult::new(vec![Pass::new(PassKind::Cut, segs)]).unwrap()
}

const FLAT: Sweep = Sweep {
    radius: 3.0,
    lift: 0.0,
};

fn inside(r: &Region2, x: f64, y: f64) -> bool {
    r.contains(Point2::new(x, y)) == Inside::In
}

#[test]
fn initial_planar_and_cylindrical() {
    let s = block();
    assert_eq!(s.top(), 20.0);
    assert!((s.at(10.0).area() - 5000.0).abs() < 1e-9);
    assert!(s.at(0.0).is_empty(), "at the bottom");
    assert!(s.at(21.0).is_empty(), "above the top");
    let c = LayeredStock::cylindrical(25.0, -5.0, 105.0);
    assert_eq!(c.frame, StockFrame::Cylindrical);
    assert!((c.at(10.0).area() - 110.0 * TAU).abs() < 1e-9);
}

#[test]
fn ensure_level_copies_the_slab() {
    let mut s = block();
    s.ensure_level(12.0);
    assert_eq!(s.keys(), vec![12.0, 20.0]);
    assert_eq!(s.at(5.0), s.at(15.0));
    s.ensure_level(25.0);
    s.ensure_level(-1.0);
    assert_eq!(s.keys(), vec![12.0, 20.0]);
}

#[test]
fn a_cut_clears_only_the_slabs_above_its_tip() {
    let mut s = block();
    let hole = Region2::rect(10.0, 10.0, 30.0, 30.0);
    s.remove_swept(12.0, &hole);
    assert!(!inside(&s.at(15.0), 20.0, 20.0));
    assert!(inside(&s.at(11.0), 20.0, 20.0));
    assert!(!inside(&s.above(12.0), 20.0, 20.0));
    assert!(inside(&s.above(11.0), 20.0, 20.0));
    // A deeper cut elsewhere leaves the first one.
    s.remove_swept(5.0, &Region2::rect(60.0, 10.0, 70.0, 20.0));
    assert!(!inside(&s.at(8.0), 65.0, 15.0));
    assert!(inside(&s.at(8.0), 20.0, 20.0));
    assert!(inside(&s.at(4.0), 65.0, 15.0));
}

#[test]
fn between_takes_the_slabs_in_a_window() {
    let mut s = block();
    s.remove_swept(15.0, &Region2::rect(10.0, 10.0, 30.0, 30.0));
    s.remove_swept(5.0, &Region2::rect(60.0, 10.0, 70.0, 20.0));
    // (15, 20]: both holes.
    let w = s.between(15.0, 18.0);
    assert!(!inside(&w, 20.0, 20.0) && !inside(&w, 65.0, 15.0));
    // (10, 15]: only the deep one.
    let w = s.between(10.0, 15.0);
    assert!(inside(&w, 20.0, 20.0) && !inside(&w, 65.0, 15.0));
    // (4, ∞): material everywhere below 5.
    let w = s.between(4.0, f64::INFINITY);
    assert!(inside(&w, 20.0, 20.0) && inside(&w, 65.0, 15.0));
    assert!(s.between(20.0, 30.0).is_empty());
}

#[test]
fn a_level_run_sweeps_its_capsule() {
    let mut s = block();
    let r = result(vec![
        line(p(10.0, 25.0, 30.0), p(10.0, 25.0, 15.0), Motion::Plunge),
        line(p(10.0, 25.0, 15.0), p(50.0, 25.0, 15.0), Motion::Cut),
        line(p(50.0, 25.0, 15.0), p(50.0, 25.0, 30.0), Motion::Retract),
    ]);
    s.apply(&r, FLAT, 0.01);
    let a = s.at(16.0);
    assert!(!inside(&a, 30.0, 27.9));
    assert!(inside(&a, 30.0, 28.1));
    assert!(inside(&s.at(14.0), 30.0, 25.0));
    // Removed area: 40 × 5.98 plus a disc of radius 2.99.
    let removed = 5000.0 - a.area();
    let want = 40.0 * 5.98 + std::f64::consts::PI * 2.99 * 2.99;
    assert!((removed - want).abs() < 0.05, "{removed} {want}");
}

#[test]
fn rapids_do_not_cut() {
    let mut s = block();
    let r = result(vec![line(
        p(10.0, 25.0, 15.0),
        p(50.0, 25.0, 15.0),
        Motion::Rapid,
    )]);
    s.apply(&r, FLAT, 0.01);
    assert_eq!(s, block());
}

#[test]
fn arcs_keep_material_outside_their_chords() {
    let mut s = block();
    let a = p(40.0, 25.0, 10.0);
    let r = result(vec![Segment::Arc {
        a,
        b: a,
        centre: Point3::new(30.0, 25.0, 10.0),
        normal: UnitVec3::Z,
        sweep: TAU,
        m: m(Motion::Cut),
    }]);
    s.apply(&r, FLAT, 0.01);
    let at = s.at(12.0);
    // The ring from 7 to 13 is cut, less the tolerance on each side.
    assert!(!inside(&at, 30.0 + 7.02, 25.0));
    assert!(!inside(&at, 30.0 - 12.97, 25.0));
    assert!(inside(&at, 30.0 + 13.01, 25.0));
    assert!(inside(&at, 30.0, 25.0));
}

#[test]
fn a_ramp_counts_at_the_level_above_it() {
    let mut s = block();
    let r = result(vec![
        line(p(10.0, 25.0, 20.0), p(30.0, 25.0, 12.0), Motion::Ramp),
        line(p(30.0, 25.0, 12.0), p(60.0, 25.0, 12.0), Motion::Cut),
        line(p(60.0, 25.0, 12.0), p(80.0, 25.0, 8.0), Motion::Ramp),
    ]);
    s.apply(&r, FLAT, 0.01);
    // The first ramp's top (20) has no level at or above it: not counted.
    assert!(inside(&s.at(19.0), 15.0, 25.0));
    // The second ramp's top (12) counts at level 12.
    assert!(!inside(&s.at(13.0), 70.0, 25.0));
    assert!(inside(&s.at(11.0), 70.0, 25.0));
}

#[test]
fn ball_and_drill_cuts_count_above_the_tip() {
    let ball = Sweep {
        radius: 3.0,
        lift: 3.0,
    };
    let mut s = block();
    let r = result(vec![line(
        p(10.0, 25.0, 10.0),
        p(50.0, 25.0, 10.0),
        Motion::Cut,
    )]);
    s.apply(&r, ball, 0.01);
    assert!(inside(&s.at(12.0), 30.0, 25.0));
    assert!(!inside(&s.at(14.0), 30.0, 25.0));
    // A drill cycle: a disc at the depth plus the point height.
    let mut s = block();
    let c = CycleParams {
        kind: CycleKind::Drill,
        top_z: 20.0,
        depth_z: 5.0,
        retract_z: 22.0,
        peck: None,
        dwell_s: None,
    };
    let r = result(vec![Segment::Cycle {
        at: p(20.0, 20.0, 22.0),
        cycle: c,
        m: m(Motion::Plunge),
    }]);
    s.apply(
        &r,
        Sweep {
            radius: 2.5,
            lift: 1.0,
        },
        0.01,
    );
    assert!(!inside(&s.at(6.5), 20.0, 20.0));
    assert!(inside(&s.at(5.5), 20.0, 20.0));
}

#[test]
fn sweep_of_tools() {
    use fluut_model::tools::ToolLibrary;
    let lib = ToolLibrary::parse(
        r#"
format = "fluut.tools/1"
id = "l"
[[tool]]
id = "f"
shape = "flat"
diameter = 6
[[tool]]
id = "b"
shape = "ball"
diameter = 6
[[tool]]
id = "d"
shape = "drill"
diameter = 5
point_angle_deg = 90
"#,
    )
    .unwrap()
    .0;
    let lift = |id: &str| Sweep::of(lib.tool(id).unwrap()).lift;
    assert_eq!(lift("f"), 0.0);
    assert_eq!(lift("b"), 3.0);
    assert!((lift("d") - 2.5).abs() < 1e-12);
}

#[test]
fn rotary_sweeps_clear_strips() {
    let mut c = LayeredStock::cylindrical(25.0, 0.0, 100.0);
    let pos = |x: f64, r: f64, a: f64| AxisPos {
        a: Some(a),
        ..p(x, 0.0, r)
    };
    let r = ToolpathResult::new(vec![
        Pass::new(
            PassKind::Cut,
            vec![Segment::Rotary {
                a: pos(50.0, 20.0, 0.0),
                b: pos(50.0, 20.0, 360.0),
                radius: 20.0,
                m: m(Motion::Cut),
            }],
        ),
        Pass::new(
            PassKind::Link,
            vec![line(
                pos(50.0, 20.0, 360.0),
                pos(70.0, 22.0, 350.0),
                Motion::Rapid,
            )],
        ),
        Pass::new(
            PassKind::Cut,
            vec![Segment::Rotary {
                a: pos(70.0, 22.0, 350.0),
                b: pos(70.0, 22.0, 380.0),
                radius: 22.0,
                m: m(Motion::Cut),
            }],
        ),
    ])
    .unwrap();
    c.apply(&r, FLAT, 0.01);
    assert!(!inside(&c.at(21.0), 50.0, 1.0));
    assert!(inside(&c.at(19.0), 50.0, 1.0));
    // The second wraps through 0: cut at 355° and 10°, not at 30°.
    let at = c.at(23.0);
    assert!(!inside(&at, 70.0, 355f64.to_radians()));
    assert!(!inside(&at, 70.0, 10f64.to_radians()));
    assert!(inside(&at, 70.0, 30f64.to_radians()));
}

#[test]
fn wrap_splits_at_the_seam() {
    assert_eq!(wrap(0.0, 1.0), vec![(0.0, 1.0)]);
    assert_eq!(wrap(1.0, 0.0), vec![(0.0, 1.0)]);
    assert_eq!(wrap(-1.0, 7.0), vec![(0.0, TAU)]);
    let w = wrap(-0.5, 0.5);
    assert_eq!(w.len(), 2);
    assert!((w[0].0 - (TAU - 0.5)).abs() < 1e-12 && (w[1].1 - 0.5).abs() < 1e-12);
}

/// A 100 × 50 × 20 block centred on the X axis (y −25…25, z −10…10), with
/// a 20 × 20 pocket down to z 2 at x 10…30 and a Ø16 hole down to z −5
/// at (70, 5).
fn pocketed() -> LayeredStock {
    let mut s = LayeredStock::planar(&Aabb3 {
        min: Point3::new(0.0, -25.0, -10.0),
        max: Point3::new(100.0, 25.0, 10.0),
    });
    s.remove_swept(2.0, &Region2::rect(10.0, -10.0, 30.0, 10.0));
    s.remove_swept(-5.0, &Region2::circle(70.0, 5.0, 8.0));
    s
}

/// Whether `(x, y, z)` is material of a planar stock, and not within
/// 1e-6 of a slab or region boundary.
fn material(s: &LayeredStock, x: f64, y: f64, z: f64) -> Option<bool> {
    let keys = s.keys();
    if (z - s.bottom).abs() < 1e-6 || keys.iter().any(|k| (z - k).abs() < 1e-6) {
        return None;
    }
    let r = s.at(z);
    if r.boundary_distance(Point2::new(x, y)) < 1e-6 {
        return None;
    }
    Some(r.contains(Point2::new(x, y)) == Inside::In)
}

/// Deterministic points in a box: a fixed linear congruential sequence.
fn samples(n: usize, lo: [f64; 3], hi: [f64; 3]) -> Vec<[f64; 3]> {
    let mut x: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = || {
        x = x
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (x >> 11) as f64 / (1u64 << 53) as f64
    };
    (0..n)
        .map(|_| [0, 1, 2].map(|k| lo[k] + (hi[k] - lo[k]) * next()))
        .collect()
}

/// Every sampled material point of `parent`, turned by `deg` about X, is
/// material of `child`.
fn keeps_material(parent: &LayeredStock, child: &LayeredStock, deg: f64) {
    let (s, c) = (libm::sin(deg.to_radians()), libm::cos(deg.to_radians()));
    let top = parent.top();
    let mut seen = 0;
    for [x, y, z] in samples(
        4000,
        [-1.0, -26.0, parent.bottom - 1.0],
        [101.0, 26.0, top + 1.0],
    ) {
        if material(parent, x, y, z) != Some(true) {
            continue;
        }
        seen += 1;
        let (y2, z2) = (y * c - z * s, y * s + z * c);
        assert!(
            child.at(z2).contains(Point2::new(x, y2)) != Inside::Out,
            "({x}, {y}, {z}) → ({x}, {y2}, {z2}) is not in the child at {deg}°"
        );
    }
    assert!(seen > 1000, "{seen}");
}

#[test]
fn top_near_finds_the_highest_material_within_reach() {
    let s = pocketed();
    // In the pocket, more than the radius from its walls: its floor.
    assert_eq!(s.top_near(Point2::new(20.0, 0.0), 3.0), Some(2.0));
    // Within the radius of a wall: the top.
    assert_eq!(s.top_near(Point2::new(12.0, 0.0), 3.0), Some(10.0));
    // Over the hole, then beside the stock, then far away.
    assert_eq!(s.top_near(Point2::new(70.0, 5.0), 3.0), Some(-5.0));
    assert_eq!(s.top_near(Point2::new(-2.0, 0.0), 3.0), Some(10.0));
    assert_eq!(s.top_near(Point2::new(-5.0, 0.0), 3.0), None);
    assert_eq!(
        LayeredStock::cylindrical(10.0, 0.0, 50.0).top_near(Point2::new(5.0, 1.0), 3.0),
        None,
        "planar stock only"
    );
}

#[test]
fn top_along_never_misses_material_under_the_link() {
    let s = pocketed();
    let (a, b) = (Point2::new(15.0, 0.0), Point2::new(25.0, 0.0));
    // Inside the pocket, clear of its walls: the floor.
    assert_eq!(s.top_along(a, b, 3.0), Some(2.0));
    // Out of the pocket across its wall: the top.
    assert_eq!(s.top_along(a, Point2::new(40.0, 0.0), 3.0), Some(10.0));
    // Ending within reach of the wall.
    assert_eq!(s.top_along(a, Point2::new(28.0, 0.0), 3.0), Some(10.0));
    // A point link is `top_near`.
    assert_eq!(s.top_along(a, a, 3.0), s.top_near(a, 3.0));
    // Past the stock edge, no material within reach.
    assert_eq!(
        s.top_along(Point2::new(-20.0, 0.0), Point2::new(-10.0, 0.0), 3.0),
        None
    );
    // A thin island (0.2 mm) left in a roughed pocket, crossed far from
    // either end and between samples.
    let mut t = LayeredStock::planar(&Aabb3 {
        min: Point3::new(0.0, -25.0, -10.0),
        max: Point3::new(100.0, 25.0, 10.0),
    });
    let cleared =
        Region2::rect(10.0, -10.0, 90.0, 10.0).subtract(&Region2::rect(51.3, -10.0, 51.5, 10.0));
    t.remove_swept(2.0, &cleared);
    for r in [0.5, 3.0] {
        assert_eq!(
            t.top_along(Point2::new(20.0, 0.0), Point2::new(80.0, 0.0), r),
            Some(10.0),
            "r = {r}"
        );
    }
    assert_eq!(
        t.top_along(Point2::new(20.0, 0.0), Point2::new(40.0, 0.0), 3.0),
        Some(2.0)
    );
    assert_eq!(
        LayeredStock::cylindrical(10.0, 0.0, 50.0).top_along(a, b, 3.0),
        None,
        "planar stock only"
    );
}

#[test]
fn reframed_by_nothing_is_the_same_stock() {
    let s = pocketed();
    assert_eq!(s.reframed(0.0), s);
    assert_eq!(s.reframed(360.0), s);
}

#[test]
fn reframed_by_half_a_turn_is_exact() {
    let s = pocketed();
    let f = s.reframed(180.0);
    assert_eq!(f.frame, StockFrame::Planar);
    assert_eq!((f.bottom, f.top()), (-10.0, 10.0));
    // Slab (2, 10] of the parent is [−10, −2) of the child, mirrored in Y.
    assert_eq!(f.keys(), vec![-2.0, 5.0, 10.0]);
    for (z, z2) in [(6.0, -6.0), (0.0, 0.0), (-8.0, 8.0)] {
        let (a, b) = (s.at(z), f.at(z2));
        assert!((a.area() - b.area()).abs() < 1e-9, "{z}");
        assert_eq!(a.bbox().0.y(), -b.bbox().1.y());
    }
    assert!(!inside(&f.at(-6.0), 20.0, 0.0), "the pocket, now below");
    assert!(!inside(&f.at(0.0), 70.0, -5.0), "the hole, mirrored");
    assert!(inside(&f.at(0.0), 70.0, 5.0));
    keeps_material(&s, &f, 180.0);
}

#[test]
fn reframed_at_other_angles_keeps_all_material() {
    let s = pocketed();
    for deg in [90.0, -90.0, 30.0, 135.0] {
        let f = s.reframed(deg);
        keeps_material(&s, &f, deg);
        // The top is the turned box's highest corner.
        let (sn, c) = (
            libm::sin(f64::to_radians(deg)),
            libm::cos(f64::to_radians(deg)),
        );
        let top = [-25.0, 25.0]
            .iter()
            .flat_map(|y| [-10.0, 10.0].map(|z| y * sn + z * c))
            .fold(f64::NEG_INFINITY, f64::max);
        assert!((f.top() - top).abs() < 1e-9, "{deg}: {}", f.top());
    }
    // At 90° the pocket (x 10…30, z 2…10 of the parent) is open at the
    // child's y −10…−2 for z within ±10 of the axis, away from the slab
    // edges.
    let f = s.reframed(90.0);
    assert!(!inside(&f.at(0.5), 20.0, -6.0));
    assert!(inside(&f.at(0.5), 50.0, -6.0));
}

#[test]
fn revolved_holds_the_solid_of_revolution() {
    let s = LayeredStock::revolved(&[(0.0, 50.0, 10.0), (50.0, 80.0, 6.0)]);
    assert_eq!(s.frame, StockFrame::Planar);
    assert_eq!((s.bottom, s.top()), (-10.0, 10.0));
    for [x, y, z] in samples(3000, [-1.0, -11.0, -11.0], [81.0, 11.0, 11.0]) {
        let rho = if x < 50.0 { 10.0 } else { 6.0 };
        if !(0.0..80.0).contains(&x) || y * y + z * z >= rho * rho {
            continue;
        }
        assert!(
            s.at(z).contains(Point2::new(x, y)) != Inside::Out,
            "{x} {y} {z}"
        );
    }
    // Not much more than the cylinder: the slab around the axis.
    assert!(!inside(&s.at(0.5), 60.0, 7.0));
}

#[test]
fn a_cylindrical_stock_reframes_as_its_revolved_outline() {
    let mut c = LayeredStock::cylindrical(25.0, 0.0, 100.0);
    // A groove down to radius 15 over x 40…60, all the way round.
    c.remove_swept(15.0, &Region2::rect(40.0, 0.0, 60.0, TAU));
    let f = c.reframed(90.0);
    assert_eq!(f.frame, StockFrame::Planar);
    assert!((f.top() - 25.0).abs() < 1e-12);
    assert!(inside(&f.at(20.0), 20.0, 0.0));
    assert!(!inside(&f.at(20.0), 50.0, 0.0), "the groove");
    assert!(inside(&f.at(10.0), 50.0, 0.0));
}

#[test]
fn the_top_map_counts_in_every_query() {
    use crate::stock::map::Profile;
    let mut s = block();
    // A flat 6 mm pass at Z 8 along Y = 25, from X 10 to 90.
    let r = result(vec![line(
        p(10.0, 25.0, 8.0),
        p(90.0, 25.0, 8.0),
        Motion::Cut,
    )]);
    s.carve(&r, &Profile::flat(3.0));
    // The layers are untouched; the queries take the lower of the two.
    assert_eq!(s.keys(), vec![20.0]);
    assert_eq!(s.layers_top_near(Point2::new(50.0, 25.0), 0.5), Some(20.0));
    assert_eq!(s.top_near(Point2::new(50.0, 25.0), 0.5), Some(8.0));
    assert_eq!(s.top_near(Point2::new(50.0, 40.0), 0.5), Some(20.0));
    assert_eq!(
        s.top_along(Point2::new(20.0, 25.0), Point2::new(80.0, 25.0), 1.0),
        Some(8.0)
    );
    // Above Z 10 the stadium is gone; below Z 8 nothing is.
    let a = s.above(10.0);
    assert!(!inside(&a, 50.0, 25.0));
    assert!(inside(&a, 50.0, 40.0));
    assert!(inside(&s.above(7.0), 50.0, 25.0));
    assert!(!inside(&s.between(10.0, f64::INFINITY), 50.0, 25.0));
    assert!(!inside(&s.at(15.0), 50.0, 25.0));
    // Carried at the same angle the map stays; at a quarter turn the child
    // gets a map of its own, which never lies below the turned block
    // (z' = y, up to 50).
    assert_eq!(s.reframed(0.0), s);
    let q = s.reframed(90.0);
    let top = q.top_near(Point2::new(50.0, -10.0), 0.5).unwrap();
    assert!((50.0 - 1e-6..50.5).contains(&top), "{top}");
    assert!(q.map().is_some());
}

/// `pocketed` with a step cut along each long side: above Z 2 the stock
/// ends at Y ±15.37, off the 1 mm grid a re-sliced stock would use.
fn stepped() -> LayeredStock {
    let mut s = pocketed();
    s.remove_swept(2.0, &Region2::rect(-5.0, 15.37, 105.0, 30.0));
    s.remove_swept(2.0, &Region2::rect(-5.0, -30.0, 105.0, -15.37));
    s
}

#[test]
fn a_quarter_turn_ends_the_slabs_at_the_walls_the_parent_cut() {
    // Turned a quarter, the parent's walls at Y ±15.37 are floors of the
    // child. Its slabs end there, so nothing above a level there is the
    // material under it (#55).
    let s = stepped();
    for deg in [90.0, -90.0, 270.0] {
        let f = s.reframed(deg);
        keeps_material(&s, &f, deg);
        // The step: parent Z 2…10 is the child's Y −10…−2 at 90°, +2…+10
        // at −90°.
        let y = if deg == 90.0 { -6.0 } else { 6.0 };
        let a = f.above(15.37);
        assert!(!inside(&a, 50.0, y), "{deg}°: the step is above its floor");
        assert!(inside(&a, 50.0, -y), "{deg}°: the full height below Z 2");
        assert!(inside(&f.at(15.3), 50.0, y), "{deg}°: under the floor");
        assert_eq!(f.top_near(Point2::new(50.0, y), 0.5), Some(15.37));
        assert!(f.keys().contains(&15.37), "{deg}°: {:?}", f.keys());
        assert!(
            f.keys()
                .windows(2)
                .all(|w| w[1] - w[0] <= RESLICE_STEP + 1e-9)
        );
    }
}

#[test]
fn the_coarsest_tolerance_goes_with_the_stock() {
    let mut s = stepped();
    assert_eq!(s.rest_tolerance(0.01), 0.01);
    s.shaped_to(0.05);
    s.shaped_to(0.02);
    let mut c = LayeredStock::cylindrical(25.0, 0.0, 100.0);
    c.shaped_to(0.05);
    for deg in [0.0, 45.0, 90.0, 180.0] {
        for parent in [&s, &c] {
            let f = parent.reframed(deg);
            assert_eq!(f.rest_tolerance(0.01), 0.05, "{deg}");
            assert_eq!(f.rest_tolerance(0.1), 0.1, "{deg}");
        }
    }
}

/// A solid by its cuts, to check a carried stock against: a block, and per
/// Setup its angle and what it cut.
struct Truth {
    block: Aabb3,
    setups: Vec<(f64, Vec<Cut>)>,
}

/// A cut in the frame of its Setup.
enum Cut {
    /// Everything above `z` in a region.
    Above(f64, Region2),
    /// The sweep of a tool along a line.
    Along(Profile, Point3, Point3),
}

impl Cut {
    /// Whether the cut takes out `p`, or a point within `m` of it.
    fn takes(&self, p: Point3, m: f64) -> bool {
        match self {
            Cut::Above(z, r) => {
                let q = Point2::new(p.x(), p.y());
                p.z() > z - m && (r.contains(q) == Inside::In || r.boundary_distance(q) <= m)
            }
            Cut::Along(t, a, b) => (0..=400).any(|i| {
                let c = a.0.lerp(b.0, f64::from(i) / 400.0);
                let d = libm::hypot(p.x() - c.x, p.y() - c.y);
                d <= t.radius + m && p.z() >= c.z + t.h(d.min(t.radius)) - m
            }),
        }
    }
}

/// `p` turned by `deg` about X.
fn turn(p: Point3, deg: f64) -> Point3 {
    let (s, c) = sin_cos_deg(deg);
    Point3::new(p.x(), p.y() * c - p.z() * s, p.y() * s + p.z() * c)
}

impl Truth {
    /// Whether `p`, in the frame at `deg`, is material: `Some(true)` when it
    /// is by more than `m`, `Some(false)` when it is not by more than `m`.
    fn solid(&self, p: Point3, deg: f64, m: f64) -> Option<bool> {
        let q = turn(p, self.setups[0].0 - deg);
        let b = &self.block;
        let out = (0..3)
            .map(|k| (b.min.0[k] - q.0[k]).max(q.0[k] - b.max.0[k]))
            .fold(f64::NEG_INFINITY, f64::max);
        if out > m {
            return Some(false);
        }
        let mut near = out > -m;
        for (at, cuts) in &self.setups {
            let q = turn(p, at - deg);
            for c in cuts {
                if c.takes(q, -m) {
                    return Some(false);
                }
                near |= c.takes(q, m);
            }
        }
        (!near).then_some(true)
    }

    /// The stock the Setups leave, carried to the frame at `deg`.
    fn carried(&self, deg: f64) -> LayeredStock {
        let mut s = LayeredStock::planar(&self.block);
        let mut now = self.setups[0].0;
        for (at, cuts) in &self.setups {
            s = s.reframed(at - now);
            now = *at;
            for c in cuts {
                match c {
                    Cut::Above(z, r) => s.remove_swept(*z, r),
                    Cut::Along(t, a, b) => {
                        let at = |p: &Point3| self::p(p.x(), p.y(), p.z());
                        s.carve(&result(vec![line(at(a), at(b), Motion::Cut)]), t);
                    }
                }
            }
        }
        s.reframed(deg - now)
    }

    /// Checks `f`, the stock in the frame at `deg`, at `n` points. No
    /// material is missing in any query. With `exact`, what `f` has beyond
    /// the material is within a cell along X of a point of the material.
    /// Returns the points in material and those `f` rightly leaves out below
    /// its top.
    fn check(&self, f: &LayeredStock, deg: f64, n: usize, exact: bool) -> (usize, usize) {
        let r = [self.block.min, self.block.max]
            .iter()
            .map(|p| libm::hypot(p.y(), p.z()))
            .fold(0.0, f64::max);
        let (x0, x1) = (self.block.min.x() - 1.0, self.block.max.x() + 1.0);
        let g = f.map().unwrap().cell();
        // Points at a few heights, so the answers are kept.
        let heights = 40;
        let (mut solid, mut hollow) = (0, 0);
        for i in 0..heights {
            let z = -r + 2.0 * r * (i as f64 + 0.413) / heights as f64;
            let (at, above) = (f.at(z), f.above(z - 0.01));
            let near = f.between(z - 0.2, z + 0.3);
            for [x, y, _] in samples(n / heights, [x0, -r, 0.0], [x1, r, 1.0]) {
                let q = Point2::new(x, y);
                let p = Point3::new(x, y, z);
                match self.solid(p, deg, 1e-4) {
                    Some(true) => {
                        solid += 1;
                        for (what, r) in [("at", &at), ("above", &above), ("between", &near)] {
                            assert!(r.contains(q) != Inside::Out, "{what} {deg}°: {p:?} is lost");
                        }
                        let top = f.top_near(q, 1e-9);
                        assert!(top.is_some_and(|t| t >= z - 1e-4), "{deg}°: {p:?} {top:?}");
                    }
                    Some(false) if exact => {
                        let far = (-10..=10).all(|k| {
                            let x = x + 1.02 * g * f64::from(k) / 10.0;
                            self.solid(Point3::new(x, y, z), deg, 0.01) == Some(false)
                        });
                        if far {
                            assert!(at.contains(q) != Inside::In, "{deg}°: {p:?} is not empty");
                            hollow += usize::from(f.top_near(q, 0.0).is_some_and(|t| t > z));
                        }
                    }
                    _ => {}
                }
            }
        }
        (solid, hollow)
    }
}

/// The block of `pocketed`, cut there as `pocketed` is.
fn known_pocket() -> Truth {
    Truth {
        block: Aabb3 {
            min: Point3::new(0.0, -25.0, -10.0),
            max: Point3::new(100.0, 25.0, 10.0),
        },
        setups: vec![(
            0.0,
            vec![
                Cut::Above(2.0, Region2::rect(10.0, -10.0, 30.0, 10.0)),
                Cut::Above(-5.0, Region2::circle(70.0, 5.0, 8.0)),
            ],
        )],
    }
}

#[test]
fn a_pocket_keeps_its_floor_and_walls_at_any_angle() {
    // #106: also where the pocket's wall hangs over it.
    let t = known_pocket();
    for deg in [45.0, 30.0, 200.0] {
        let f = t.carried(deg);
        let (solid, hollow) = t.check(&f, deg, 20_000, true);
        assert!(solid > 4000 && hollow > 30, "{deg}: {solid} {hollow}");
    }
    // At 45° the pocket (x 10…30, y ±10, z 2…10) is a sloping slot. At the
    // height 4 of the child its floor z = 2 is y' = 4 − 2√2, and its wall
    // y = 10 is y' = 10√2 − 4 = 10.14; the corner y = −10 of its mouth lies
    // lower. In the slice 4…4.5 the floor's end and the wall's are 0.5 off.
    let f = t.carried(45.0);
    let r2 = std::f64::consts::SQRT_2;
    let row = f
        .at(4.0)
        .clip_line(Point2::new(20.0, 0.0), fluut_geom::Vec2::new(0.0, 1.0));
    let ends: Vec<f64> = row.iter().flat_map(|&(a, b)| [a, b]).collect();
    // Block bottom z = −10: y' = 4 + 10√2; block top z = 10: 4 − 10√2.
    let want = [4.0 - 2.0 * r2, 4.0 + 10.0 * r2];
    assert_eq!(ends.len(), 2, "{ends:?}");
    for (e, w) in ends.iter().zip(want) {
        assert!((e - w).abs() < 1e-3, "{ends:?} {want:?}");
    }
    // The walls across X are where they were cut.
    let along = f
        .at(4.0)
        .clip_line(Point2::new(0.0, 0.0), fluut_geom::Vec2::new(1.0, 0.0));
    let ends: Vec<f64> = along.iter().flat_map(|&(a, b)| [a, b]).collect();
    for (e, w) in ends.iter().zip([0.0, 10.0, 30.0]) {
        assert!((e - w).abs() < 1e-3, "{ends:?}");
    }
}

#[test]
fn a_level_meets_only_the_material_down_to_it() {
    // A window of a level holds what is in it, not what a slab of fixed
    // height round it holds.
    let t = known_pocket();
    let f = t.carried(45.0);
    let row = |r: Region2| -> f64 {
        r.clip_line(Point2::new(20.0, 0.0), fluut_geom::Vec2::new(0.0, 1.0))
            .iter()
            .map(|(a, b)| b - a)
            .sum()
    };
    // The floor z = 2 rises 1 to 1: a window h high reaches h past it, and
    // the bottom of the block h past the other end.
    let level = row(f.at(4.0));
    for h in [0.1, 0.4, 1.5] {
        let w = row(f.between(4.0, 4.0 + h));
        assert!((w - level - h).abs() < 2e-3, "{h}: {w} {level}");
    }
}

#[test]
fn a_chain_of_setups_does_not_add_errors() {
    // Each Setup cuts a slot at its own angle; the last is 25° further on
    // and cuts nothing. The bound is that of one turn.
    for n in [2, 5] {
        let mut t = known_pocket();
        for k in 1..n {
            let x = 5.0 + 18.0 * f64::from(k);
            t.setups.push((
                25.0 * f64::from(k),
                vec![Cut::Above(3.0, Region2::rect(x, -6.0, x + 12.0, 40.0))],
            ));
        }
        let deg = 25.0 * f64::from(n);
        let f = t.carried(deg);
        // Intersected slices count material up to a slice away.
        let (solid, _) = t.check(&f, deg, 12_000, false);
        assert!(solid > 1500, "{n}: {solid}");
        let excess: f64 = [-6.0, 0.0, 6.0]
            .iter()
            .map(|&z| {
                let (mut more, mut all) = (0, 0);
                let r = f.at(z);
                for [x, y, _] in samples(6000, [0.0, -27.0, 0.0], [100.0, 27.0, 1.0]) {
                    all += 1;
                    let air = t.solid(Point3::new(x, y, z), deg, 1e-3) == Some(false);
                    more += usize::from(air && r.contains(Point2::new(x, y)) == Inside::In);
                }
                more as f64 / all as f64
            })
            .fold(0.0, f64::max);
        assert!(excess < 0.004, "{n} Setups: {excess}");
    }
}

#[test]
fn setups_that_cut_nothing_leave_the_stock_exact() {
    // 45° on and 45° on again is the quarter turn; and back is the stock
    // itself.
    let s = stepped();
    let there = s.reframed(45.0);
    let q = there.reframed(45.0);
    assert_eq!(q.keys(), s.reframed(90.0).keys());
    assert_eq!(q.above(15.37), s.reframed(90.0).above(15.37));
    let back = there.reframed(-45.0);
    assert_eq!(back.keys(), s.keys());
    for z in [0.0, 5.0] {
        assert_eq!(back.at(z), s.at(z));
    }
}

#[test]
fn no_material_is_lost_at_random_angles() {
    // Random pockets, bores and finishing cuts in one to three Setups at
    // random angles, against dense samples of the true solid.
    let mut rows = samples(4000, [0.0; 3], [1.0; 3]).into_iter().flatten();
    let mut next = move |a: f64, b: f64| a + (b - a) * rows.next().unwrap();
    for case in 0..9 {
        let block = Aabb3 {
            min: Point3::new(0.0, -next(8.0, 20.0), -next(8.0, 20.0)),
            max: Point3::new(40.0, next(8.0, 20.0), next(8.0, 20.0)),
        };
        let mut setups = Vec::new();
        let mut deg = 0.0;
        for _ in 0..=(case % 3) {
            let mut cuts = Vec::new();
            for _ in 0..3 {
                let (x, y, z) = (next(0.0, 35.0), next(-15.0, 10.0), next(-3.0, 9.0));
                let (w, h) = (next(1.0, 15.0), next(1.0, 12.0));
                cuts.push(match next(0.0, 3.0) as usize {
                    0 => Cut::Above(z, Region2::rect(x, y, x + w, y + h)),
                    1 => Cut::Above(z, Region2::circle(x, y, 0.5 * w + 0.5)),
                    _ => Cut::Along(
                        Profile::ball(next(1.0, 4.0)),
                        Point3::new(x, y, z),
                        Point3::new(x + w, y + h, z + next(-3.0, 3.0)),
                    ),
                });
            }
            setups.push((deg, cuts));
            deg += next(5.0, 85.0);
        }
        let t = Truth { block, setups };
        let f = t.carried(deg);
        let (solid, _) = t.check(&f, deg, 4000, false);
        assert!(solid > 100, "case {case}: {solid}");
    }
}

#[test]
fn a_flat_milled_by_a_rotary_setup_is_flat_from_every_side() {
    // The radius map of a rotary Setup has a flat at A = 90°. Turned by any
    // angle the flat is there, also underneath.
    let mut c = LayeredStock::cylindrical(20.0, 0.0, 50.0);
    // A strip of the round down to radius 15, a quarter of a turn wide.
    c.remove_swept(15.0, &Region2::rect(10.0, 1.0, 30.0, 1.0 + 0.5 * TAU / 2.0));
    for deg in [0.0, 45.0, 180.0] {
        let f = c.reframed(deg);
        let (mut solid, mut hollow) = (0, 0);
        for i in 0..20 {
            let z = -20.0 + 40.0 * (f64::from(i) + 0.37) / 20.0;
            let r = f.at(z);
            for [x, y, _] in samples(300, [-1.0, -21.0, 0.0], [51.0, 21.0, 1.0]) {
                let q = turn(Point3::new(x, y, z), -deg);
                let rho = libm::hypot(q.y(), q.z());
                let th = libm::atan2(q.y(), q.z()).rem_euclid(TAU);
                let cut = |m: f64| {
                    x > 10.0 - m && x < 30.0 + m && th > 1.0 - m && th < 1.0 + 0.5 * TAU / 2.0 + m
                };
                let inside = x > 0.0 && x < 50.0 && rho < 20.0;
                let has = r.contains(Point2::new(x, y)) != Inside::Out;
                if inside && (rho < 15.0 || !cut(0.0)) {
                    solid += 1;
                    assert!(has, "{deg}°: {x} {y} {z} is lost");
                } else if rho > 15.01 && cut(-0.05) {
                    hollow += 1;
                    assert!(!has, "{deg}°: {x} {y} {z} is not empty");
                }
            }
        }
        assert!(solid > 1000 && hollow > 50, "{deg}: {solid} {hollow}");
    }
}
