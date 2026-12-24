// SPDX-License-Identifier: MIT OR Apache-2.0

//! The check face by face on exact bodies: a bar about X with a slot.

use super::super::TurningPart;
use super::*;
use fluut_cam::cutter::synth::{Builder, line};
use fluut_cam::geometry::SetupBody;
use fluut_geom::{Curve3, Frame, Interval, UvBox, Vec3};
use fluut_path::{AxisPos, FeedRef, Motion, MotionInfo, Pass, PassKind, Segment, ToolpathResult};
use fluut_sim::run::{Against, Program, Settings};
use fluut_sim::{Assembly, Check, Feeds, Kinematics, Quiet, Simulation, Stock, Tool};
use std::f64::consts::TAU;

/// The bar's radius, the slot's half width and its floor from the axis.
const BAR: f64 = 10.0;
const HALF: f64 = 2.0;
const FLOOR: f64 = 5.0;
const ENDS: (f64, f64) = (1.2, 38.8);

fn iv(lo: f64, hi: f64) -> Interval {
    Interval { lo, hi }
}

/// The section of the slot, across it and out from the axis: down one wall,
/// along the floor and up the other.
fn section(under: Option<(f64, f64)>) -> Vec<(f64, f64)> {
    let top = (BAR * BAR - HALF * HALF).sqrt();
    let mut half = vec![(HALF, top)];
    match under {
        // Wider from `below` down.
        Some((wide, below)) => half.extend([(HALF, below), (wide, below), (wide, FLOOR)]),
        None => half.push((HALF, FLOOR)),
    }
    let back: Vec<_> = half.iter().rev().map(|&(a, u)| (-a, u)).collect();
    half.extend(back);
    half
}

/// The bar with a slot of `section` at `deg` (from +Z towards +Y). Faces:
/// the outside, those of the section in its order, the ends. With
/// `inside_out`, every face has its sense reversed.
fn slotted(deg: f64, section: &[(f64, f64)], inside_out: bool) -> SetupGeometry {
    let (sn, cs) = libm::sincos(deg.to_radians());
    let (across, up) = (Vec3::new(0.0, cs, -sn), Vec3::new(0.0, sn, cs));
    let x = Vec3::new(1.0, 0.0, 0.0);
    let at = |(a, u): (f64, f64), x: f64| Point3::new(x, 0.0, 0.0) + across * a + up * u;
    let len = ENDS.1 - ENDS.0;
    let mut b = Builder::new("bar");
    // The outside, about X from the slot's direction towards −across.
    let half = libm::asin(HALF / BAR);
    let turn = iv(half, TAU - half);
    b.patch(
        Surface::Cylinder {
            frame: Frame::new(at((0.0, 0.0), ENDS.0), x, up).unwrap(),
            r: BAR,
        },
        UvBox {
            u: turn,
            v: iv(0.0, len),
        },
    );
    for w in section.windows(2) {
        let (p, q) = (at(w[0], ENDS.0), at(w[1], ENDS.0));
        let (da, du) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
        let n = across * du + up * -da;
        // u along X, v along n × x: from the end that lies back.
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
        for w in section.windows(2) {
            let (c, range) = line(at(w[0], e), at(w[1], e)).unwrap();
            lp.push((b.edge(Some(c), range, at(w[0], e)), true));
        }
        if out < 0.0 {
            lp = lp.into_iter().rev().map(|(e, _)| (e, false)).collect();
        }
        let f = Frame::new(at((0.0, 0.0), e), x * out, up).unwrap();
        b.face(Surface::plane(f), true, &[lp]);
    }
    let mut body = b.build();
    if inside_out {
        for f in &mut body.faces {
            f.same_sense = false;
        }
    }
    SetupGeometry {
        bodies: vec![SetupBody {
            id: "b-7".into(),
            geom: BodyGeom::Brep(body),
        }],
    }
}

fn bar(deg: f64, inside_out: bool) -> SetupGeometry {
    slotted(deg, &section(None), inside_out)
}

/// A cut along X at A = `a`, the tip at `(y, z)`.
fn along(a: f64, y: f64, z: f64) -> ToolpathResult {
    let p = |x: f64| AxisPos {
        xyz: Point3::new(x, y, z),
        a: Some(a),
        b: None,
    };
    let m = MotionInfo::new(Motion::Cut, FeedRef::Cut, 0.01);
    let seg = Segment::Line {
        a: p(-5.0),
        b: p(45.0),
        m,
    };
    ToolpathResult::new(vec![Pass::new(PassKind::Cut, vec![seg])]).unwrap()
}

fn run(g: &SetupGeometry, cuts: &[(ToolpathResult, f64)]) -> (Simulation, Option<Diagnostic>) {
    let part = TurningPart::new(g).unwrap();
    let programs: Vec<Program> = cuts
        .iter()
        .enumerate()
        .map(|(i, (result, r))| Program {
            id: format!("t{i}"),
            way: None,
            result,
            tool: Assembly::bare(Tool::flat(*r)),
            feeds: Feeds::all(1000.0),
        })
        .collect();
    let stock = Stock::Cylinder {
        x0: 0.0,
        x1: 40.0,
        radius: BAR,
    };
    let settings = Settings {
        res: 0.4,
        rotary: true,
        kinematics: Kinematics::default(),
        tol: 0.1,
    };
    let against = Some(Against::Around(&part));
    let s = Simulation::run_against(stock, None, &programs, &settings, against, &Quiet).unwrap();
    let d = part.unchecked(&s);
    (s, d)
}

#[test]
fn an_exact_body_is_checked_beside_the_walls_of_its_slot() {
    for deg in [30.0, 45.0, 60.0] {
        for inside_out in [false, true] {
            let g = bar(deg, inside_out);
            let (s, d) = run(&g, &[(along(deg, 0.0, FLOOR), HALF)]);
            assert!(s.findings.is_empty(), "{deg}: {:?}", s.findings);
            assert!(s.rest.unwrap().max < 0.15, "{deg}: {:?}", s.rest);
            assert_eq!(d, None, "{deg}");
            assert_eq!(s.faces.unwrap().checked, 6);
            // A groove beside a wall.
            let groove = (along(deg, 1.5, FLOOR - 0.3), 0.4);
            let (s, _) = run(&g, &[(along(deg, 0.0, FLOOR), HALF), groove]);
            let f = &s.findings;
            assert_eq!(f.len(), 1, "{deg}: {f:?}");
            assert_eq!((f[0].check, f[0].toolpath), (Check::Gouge, 1));
            assert!((f[0].depth - 0.3).abs() < 0.02, "{deg}: {f:?}");
        }
    }
}

#[test]
fn faces_no_tool_can_reach_are_named_by_their_ids() {
    // The slot is wider under 7 mm from the axis: its ceilings and the
    // walls under them are out of sight, at every angle.
    for deg in [0.0, 45.0] {
        let g = slotted(deg, &section(Some((5.0, 7.0))), false);
        let (s, d) = run(&g, &[(along(deg, 0.0, FLOOR), HALF)]);
        assert!(s.findings.is_empty(), "{deg}: {:?}", s.findings);
        assert_eq!(
            d.unwrap().message,
            "4 of the part's 10 faces are not checked for gouges and rest; no tool can reach \
             them at any angle of A: f-7.2, f-7.3, f-7.5, f-7.6"
        );
    }
}

#[test]
fn faces_not_checked_are_named_with_the_reason() {
    // Faces whose outsides do not agree, and a stock that is too short.
    let mut g = bar(30.0, false);
    let (_, d) = run(&g, &[]);
    assert_eq!(d, None);
    let BodyGeom::Brep(b) = &mut g.bodies[0].geom else {
        unreachable!()
    };
    // The top at A = 0 is the outside and the slot.
    b.faces[0].same_sense = false;
    let (_, d) = run(&g, &[]);
    let d = d.unwrap();
    assert_eq!(d.code, "sim.face.unchecked");
    assert_eq!(
        d.message,
        "6 of the part's 6 faces are not checked for gouges and rest; their shape cannot be \
         read: f-7.0, f-7.1, f-7.2, f-7.3, f-7.4, f-7.5"
    );
}

#[test]
fn the_message_groups_the_faces_by_reason() {
    let g = bar(0.0, false);
    let f = ModelFaces::new(&g);
    let check = FaceCheck {
        checked: 3,
        unchecked: vec![
            (1, Unchecked::Hidden),
            (2, Unchecked::Outside),
            (3, Unchecked::Hidden),
        ],
    };
    assert_eq!(
        f.unchecked(&check).unwrap().message,
        "3 of the part's 6 faces are not checked for gouges and rest; no tool can reach them at \
         any angle of A: f-7.1, f-7.3; they are outside the stock: f-7.2"
    );
    assert_eq!(f.unchecked(&FaceCheck::default()), None);
}
