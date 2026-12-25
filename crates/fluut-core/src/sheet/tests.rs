// SPDX-License-Identifier: MIT OR Apache-2.0

//! The lowest point of each kind of move, by construction.

use super::lowest;
use fluut_geom::{Point3, UnitVec3, Vec3};
use fluut_path::{
    AxisPos, CycleKind, CycleParams, FeedRef, Motion, MotionInfo, Pass, PassKind, Segment,
    ToolpathResult,
};

const TAU: f64 = std::f64::consts::TAU;

fn cut() -> MotionInfo {
    MotionInfo::new(Motion::Cut, FeedRef::Cut, 0.01)
}

fn at(x: f64, y: f64, z: f64) -> AxisPos {
    AxisPos::xyz(Point3::new(x, y, z))
}

fn path(s: Segment) -> ToolpathResult {
    ToolpathResult::new(vec![Pass::new(PassKind::Cut, vec![s])]).unwrap()
}

/// An arc of 5 mm about (0, 0, 10) in the XZ plane, from the angle `from`
/// and over `sweep`; the angle 0 is +X and a quarter turn is +Z.
fn standing(from: f64, sweep: f64) -> ToolpathResult {
    let p = |t: f64| at(5.0 * libm::cos(t), 0.0, 10.0 + 5.0 * libm::sin(t));
    path(Segment::Arc {
        a: p(from),
        b: p(from + sweep),
        centre: Point3::new(0.0, 0.0, 10.0),
        // From +X to +Z is a turn about -Y.
        normal: UnitVec3::new(Vec3::new(0.0, -1.0, 0.0)).unwrap(),
        sweep,
        m: cut(),
    })
}

#[test]
fn an_arc_that_stands_goes_lower_than_its_ends() {
    // Through the lowest point, both ways round.
    for (from, sweep) in [
        (0.5 * TAU, 0.5 * TAU),
        (0.0, -0.5 * TAU),
        (0.6 * TAU, 0.3 * TAU),
    ] {
        let z = lowest(&standing(from, sweep)).unwrap();
        assert!((z - 5.0).abs() < 1e-9, "{from} {sweep}: {z}");
    }
    // Beside it: the lower end counts.
    for (from, sweep) in [(0.0, 0.5 * TAU), (0.5 * TAU, -0.5 * TAU)] {
        let z = lowest(&standing(from, sweep)).unwrap();
        assert!((z - 10.0).abs() < 1e-9, "{from} {sweep}: {z}");
    }
    // Never above any point of the way.
    for i in 0..40 {
        for j in 1..20 {
            let (from, sweep) = (f64::from(i) * TAU / 40.0, f64::from(j - 10) * 0.6 + 0.05);
            let z = lowest(&standing(from, sweep)).unwrap();
            let way = (0..=400).map(|k| from + sweep * f64::from(k) / 400.0);
            let true_low = way.fold(f64::INFINITY, |l, t| l.min(10.0 + 5.0 * libm::sin(t)));
            assert!(z <= true_low + 1e-9, "{from} {sweep}: {z} {true_low}");
            assert!(z >= true_low - 1e-3, "{from} {sweep}: {z} {true_low}");
        }
    }
}

#[test]
fn a_helix_down_ends_at_its_end() {
    let r = path(Segment::Helix {
        a: at(5.0, 0.0, 1.0),
        b: at(5.0, 0.0, -3.0),
        centre: Point3::new(0.0, 0.0, 1.0),
        normal: UnitVec3::new(Vec3::new(0.0, 0.0, 1.0)).unwrap(),
        sweep: 2.0 * TAU,
        m: cut(),
    });
    assert_eq!(lowest(&r), Some(-3.0));
}

#[test]
fn a_cycle_goes_to_its_depth() {
    let r = path(Segment::Cycle {
        at: at(1.0, 2.0, 5.0),
        cycle: CycleParams {
            kind: CycleKind::Drill,
            top_z: 0.0,
            depth_z: -7.5,
            retract_z: 2.0,
            peck: None,
            dwell_s: None,
        },
        m: cut(),
    });
    assert_eq!(lowest(&r), Some(-7.5));
}

#[test]
fn no_move_has_no_lowest_point() {
    assert_eq!(lowest(&ToolpathResult::new(Vec::new()).unwrap()), None);
}
