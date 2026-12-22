// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use fluut_geom::Point3;
use fluut_path::{AxisPos, FeedRef, Motion, MotionInfo, Pass, PassKind, Segment};

/// One cut and one rapid of 100 mm.
fn result() -> Arc<ToolpathResult> {
    let at = |x| AxisPos {
        xyz: Point3::new(x, 0.0, 0.0),
        a: None,
        b: None,
    };
    let line = |from, to, motion, feed| Segment::Line {
        a: at(from),
        b: at(to),
        m: MotionInfo {
            motion,
            feed,
            tol: 0.01,
            face: None,
        },
    };
    let segments = vec![
        line(0.0, 100.0, Motion::Cut, FeedRef::Cut),
        line(100.0, 0.0, Motion::Rapid, FeedRef::Rapid),
    ];
    Arc::new(ToolpathResult::new(vec![Pass::new(PassKind::Cut, segments)]).unwrap())
}

/// Every input of a time is compared: the result itself, the feeds, and the
/// machine's limits, rapids and acceleration (#123).
#[test]
fn a_time_is_worked_out_again_when_any_input_differs() {
    let (r, f, k) = (result(), Feeds::all(600.0), Kinematics::default());
    let mut memo = TimeMemo::default();
    let cases = [
        (r.clone(), f, k),
        (r.clone(), Feeds::all(300.0), k),
        (
            r.clone(),
            f,
            Kinematics {
                max_feed: [100.0; 3],
                ..k
            },
        ),
        (
            r.clone(),
            f,
            Kinematics {
                rapid: [1000.0; 3],
                ..k
            },
        ),
        (
            r.clone(),
            f,
            Kinematics {
                accel: Some(50.0),
                ..k
            },
        ),
        (r.clone(), f, Kinematics { factor: 2.0, ..k }),
        // Equal segments in another result.
        (result(), f, k),
    ];
    for (i, (r, f, k)) in cases.iter().enumerate() {
        let fresh = estimate(r.segments(), f, k);
        for _ in 0..2 {
            let kept = memo.seconds("t1", r, *f, *k);
            assert_eq!(kept.to_bits(), fresh.to_bits(), "case {i}");
        }
        assert_eq!(memo.worked, i + 1, "case {i}");
    }
}
