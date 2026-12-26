// SPDX-License-Identifier: MIT OR Apache-2.0

//! The lowest point of each kind of move, by construction.

use super::edge::swept;
use super::lowest;
use fluut_cam::stock::Profile;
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

/// The box as it is rounded in these tests, in micrometres.
fn swept_um(s: Segment, tool: &Profile) -> Option<[i64; 4]> {
    let b = swept(&path(s), tool, 0.0)?;
    Some(b.map(|v| (v * 1000.0).round() as i64))
}

#[test]
fn the_side_of_the_tool_counts_as_far_as_it_is_in_the_sheet() {
    let line = |z0: f64, z1: f64| Segment::Line {
        a: at(10.0, 20.0, z0),
        b: at(50.0, 20.0, z1),
        m: cut(),
    };
    let flat = Profile::flat(3.0);
    let box_of = |s, t: &Profile| swept_um(s, t);
    assert_eq!(
        box_of(line(-1.0, -1.0), &flat),
        Some([7000, 17000, 53000, 23000])
    );
    // On the top of the sheet and above it nothing is cut.
    assert_eq!(box_of(line(0.0, 0.0), &flat), None);
    assert_eq!(box_of(line(5.0, 5.0), &flat), None);
    // A ball of 3 mm that is 1 mm deep is sqrt(5) wide to each side.
    assert_eq!(
        box_of(line(-1.0, -1.0), &Profile::ball(3.0)),
        Some([7764, 17764, 52236, 22236])
    );
    // Only the end that is in the sheet counts.
    let b = box_of(line(4.0, -4.0), &flat).unwrap();
    assert!((27_000..=30_000).contains(&b[0]), "{b:?}");
    assert_eq!(b[1..], [17000, 53000, 23000]);
}

#[test]
fn an_arc_is_as_wide_as_its_way() {
    // The upper half: it goes out to Y 5 between its ends.
    let half = |sweep: f64| Segment::Arc {
        a: at(5.0, 0.0, -1.0),
        b: at(-5.0, 0.0, -1.0),
        centre: Point3::new(0.0, 0.0, -1.0),
        normal: UnitVec3::new(Vec3::new(0.0, 0.0, 1.0)).unwrap(),
        sweep,
        m: cut(),
    };
    let none = Profile::flat(0.0);
    assert_eq!(
        swept_um(half(0.5 * TAU), &none).map(|b| (b[1], (b[3] - 5000).abs() <= 1)),
        Some((0, true))
    );
    assert_eq!(
        swept_um(half(-0.5 * TAU), &none).map(|b| ((b[1] + 5000).abs() <= 1, b[3])),
        Some((true, 0))
    );
}
