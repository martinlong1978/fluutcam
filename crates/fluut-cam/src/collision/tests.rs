// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use fluut_model::tools::ToolLibrary;

fn pos(x: f64, y: f64, z: f64) -> AxisPos {
    AxisPos::xyz(Point3::new(x, y, z))
}

fn cut(a: AxisPos, b: AxisPos) -> Segment {
    Segment::Line {
        a,
        b,
        m: MotionInfo::new(Motion::Cut, FeedRef::Cut, 0.01),
    }
}

#[test]
fn parts_follow_the_tool() {
    let src = "format = \"fluut.tools/1\"\nid = \"lib\"\n\
               [[tool]]\nid = \"a\"\nshape = \"ball\"\ndiameter = 6\nflute_length = 2\n\
               overall_length = 30\nholder = { diameter = 20, length = 40 }\n\
               [[tool]]\nid = \"b\"\nshape = \"flat\"\ndiameter = 6\nflute_length = 20\n\
               shank_diameter = 8\n\
               [[tool]]\nid = \"c\"\nshape = \"flat\"\ndiameter = 6\n";
    let tools = ToolLibrary::parse(src).unwrap().0.tools;
    // A flute length below the ball's radius starts at the ball's top.
    assert_eq!(
        parts(&tools[0]),
        vec![
            Part {
                kind: PartKind::Flute,
                radius: 3.0 - FLUTE_GAP,
                bottom: 3.0,
            },
            Part {
                kind: PartKind::Holder,
                radius: 10.0,
                bottom: 30.0,
            },
        ]
    );
    assert_eq!(
        parts(&tools[1]),
        vec![Part {
            kind: PartKind::Shank,
            radius: 4.0,
            bottom: 20.0,
        }]
    );
    assert!(parts(&tools[2]).is_empty());
}

#[test]
fn lerp_ends_are_exact_and_axes_move_together() {
    let a = AxisPos {
        xyz: Point3::new(0.1, 0.2, 0.3),
        a: Some(10.0),
        b: None,
    };
    let b = AxisPos {
        xyz: Point3::new(1.7, -2.9, 3.3),
        a: Some(100.0),
        b: None,
    };
    assert!(lerp(&a, &b, 0.0).same_bits(&a));
    assert!(lerp(&a, &b, 1.0).same_bits(&b));
    let m = lerp(&a, &b, 0.5);
    assert!((m.a.unwrap() - 55.0).abs() < 1e-12);
    assert!((m.xyz.x() - 0.9).abs() < 1e-12);
    // A part of a line keeps its motion; nothing of no length.
    let s = cut(a, b);
    let p = sub(&s, 0.25, 0.5).unwrap();
    assert!(p.start().unwrap().same_bits(&lerp(&a, &b, 0.25)));
    assert_eq!(p.motion(), s.motion());
    assert!(sub(&s, 0.5, 0.5).is_none());
    assert_eq!(sub(&s, 0.0, 1.0), Some(s));
}

#[test]
fn a_gap_is_linked_round_at_the_top() {
    let mut b = Builder::new(50.0, 8.0, None);
    b.push(
        cut(pos(0.0, 0.0, 5.0), pos(10.0, 0.0, 5.0)),
        PassKind::Cut,
        None,
    );
    b.detached = true;
    b.push(
        cut(pos(20.0, 0.0, 4.0), pos(30.0, 0.0, 4.0)),
        PassKind::Cut,
        None,
    );
    b.flush();
    b.detached = true;
    b.finish();
    let r = ToolpathResult::new(b.passes).unwrap();
    let kinds: Vec<PassKind> = r.passes().iter().map(|p| p.kind).collect();
    assert_eq!(
        kinds,
        [
            PassKind::Link,
            PassKind::Cut,
            PassKind::Link,
            PassKind::Cut,
            PassKind::Retract
        ]
    );
    let moves: Vec<(Motion, [f64; 3])> = r
        .segments()
        .map(|s| {
            let e = s.end().unwrap().xyz;
            (s.motion().unwrap().motion, [e.x(), e.y(), e.z()])
        })
        .collect();
    assert_eq!(
        moves,
        [
            (Motion::Rapid, [0.0, 0.0, 8.0]),
            (Motion::Plunge, [0.0, 0.0, 5.0]),
            (Motion::Cut, [10.0, 0.0, 5.0]),
            (Motion::Retract, [10.0, 0.0, 50.0]),
            (Motion::Rapid, [20.0, 0.0, 50.0]),
            (Motion::Rapid, [20.0, 0.0, 8.0]),
            (Motion::Plunge, [20.0, 0.0, 4.0]),
            (Motion::Cut, [30.0, 0.0, 4.0]),
            (Motion::Retract, [30.0, 0.0, 50.0]),
        ]
    );
    assert_eq!(r.segments().next().unwrap().start().unwrap().xyz.z(), 50.0);
}

#[test]
fn a_rotary_gap_turns_a_at_the_top() {
    let at = |x: f64, z: f64, a: f64| AxisPos {
        xyz: Point3::new(x, 0.0, z),
        a: Some(a),
        b: None,
    };
    let mut b = Builder::new(25.0, 25.0, None);
    b.push(
        cut(at(0.0, 8.0, 0.0), at(5.0, 8.0, 0.0)),
        PassKind::Cut,
        None,
    );
    b.detached = true;
    b.push(
        cut(at(5.0, 8.0, 90.0), at(9.0, 8.0, 90.0)),
        PassKind::Cut,
        None,
    );
    b.flush();
    let r = ToolpathResult::new(b.passes).unwrap();
    let across = r
        .segments()
        .find(|s| s.motion().unwrap().motion == Motion::Rapid)
        .unwrap();
    assert!(matches!(across, Segment::Rotary { radius, .. } if *radius == 25.0));
    assert_eq!(across.start().unwrap().a, Some(0.0));
    assert_eq!(across.end().unwrap().a, Some(90.0));
}

#[test]
fn progress_of_the_type_and_the_check_share_the_bar() {
    struct Rec(Mutex<Vec<(u64, u64)>>);
    impl Monitor for Rec {
        fn progress(&self, d: u64, t: u64) {
            self.0.lock().unwrap().push((d, t));
        }
    }
    let rec = Rec(Mutex::new(Vec::new()));
    Head(&rec).progress(5, 5);
    Tail(&rec).progress(0, 4);
    Tail(&rec).progress(4, 4);
    assert_eq!(*rec.0.lock().unwrap(), [(45, 50), (36, 40), (40, 40)]);
}

use std::sync::Mutex;
