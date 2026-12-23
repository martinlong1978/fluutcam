// SPDX-License-Identifier: MIT OR Apache-2.0

//! Deep, narrow slots in a rotary part (#128): what lies beside their walls
//! is out of sight of the lines from the axis, and of the quarter views
//! unless the slot faces one.

use super::*;
use crate::verify::around::faces::Unchecked;

/// The angles of the slots: between the quarter views, and some that face
/// one or nearly so.
const ANGLES: [f64; 7] = [30.0, 45.0, 60.0, 0.0, 90.0, 217.0, 315.0];

/// One cut along X at A = `a`, the tip at `(y, z)`.
fn along(a: f64, y: f64, z: f64) -> ToolpathResult {
    let p = |x: f64, z: f64| AxisPos {
        xyz: Point3::new(x, y, z),
        a: Some(a),
        b: None,
    };
    let segs = vec![
        rapid(p(-5.0, 14.0), p(-5.0, z)),
        Segment::Line {
            a: p(-5.0, z),
            b: p(45.0, z),
            m: cut(),
        },
        rapid(p(45.0, z), p(45.0, 14.0)),
    ];
    ToolpathResult::new(vec![Pass::new(PassKind::Cut, segs)]).unwrap()
}

/// Simulates cuts, each with the radius of its flat tool, against `part`.
fn run(part: &dyn TurnedPart, res: f64, cuts: &[(ToolpathResult, f64)]) -> Simulation {
    let ids = ["t1", "t2", "t3"];
    let progs: Vec<_> = cuts
        .iter()
        .zip(ids)
        .map(|((r, tool), id)| program(id, r, Tool::flat(*tool)))
        .collect();
    let against = Some(Against::Around(part));
    Simulation::run_against(STOCK, None, &progs, &rotary(res), against, &Quiet).unwrap()
}

fn gouges(s: &Simulation) -> Vec<&crate::run::Finding> {
    let it = s.findings.iter();
    it.filter(|f| f.check == Check::Gouge).collect()
}

#[test]
fn the_faces_of_a_solid_are_where_its_top_is() {
    // The test part itself: its faces against the old description of it.
    for deg in [0.0, 30.0, 135.0] {
        let p = slotted_part(deg);
        for turn in [0.0, 0.3, 2.0] {
            let (a, b) = (p.turned(turn), p.1.turned(turn));
            for k in 0..200 {
                let y = -9.95 + k as f64 * 0.1;
                let (a, b) = (a.top(20.0, y), b.top(20.0, y));
                let same = match (a, b) {
                    (Some(a), Some(b)) => (a - b).abs() < 1e-9,
                    // Down the slot, out of the bar.
                    _ => a == b,
                };
                assert!(same, "{deg} {turn} {y}: {a:?} {b:?}");
            }
        }
        // Normals point out of the part.
        for f in 0..p.1.count() {
            let [u0, u1, v0, v1] = p.1.uv(f).unwrap();
            let q = p.1.at(f, 0.5 * u0 + 0.5 * u1, 0.3 * v0 + 0.7 * v1);
            let n = q.normal.unwrap() * 0.01;
            let r = |p: glam::DVec3| {
                let (across, along) = in_slot(deg, p);
                (1.2..=38.8).contains(&p.x)
                    && p.y * p.y + p.z * p.z <= 100.0
                    && (across.abs() > SLOT.0 || along < SLOT.1)
            };
            assert!(r(q.p - n) && !r(q.p + n), "{deg} face {f}");
        }
    }
}

#[test]
fn a_groove_beside_a_wall_of_a_slot_at_any_angle_is_found() {
    for deg in ANGLES {
        for across in [1.5, -1.5] {
            let s = run(
                &slotted_part(deg),
                0.4,
                &[
                    (along(deg, 0.0, SLOT.1), SLOT.0),
                    (along(deg, across, 4.7), 0.4),
                ],
            );
            let g = gouges(&s);
            assert_eq!(g.len(), 1, "{deg} {across}: {:?}", s.findings);
            assert_eq!(g[0].toolpath, 1);
            assert!((g[0].depth - 0.3).abs() < 0.02, "{deg} {across}: {g:?}");
            let (a, l) = in_slot(deg, g[0].position);
            assert!(
                (a - across).abs() < 0.41 && (4.65..5.0).contains(&l),
                "{deg} {across}: {g:?}"
            );
        }
    }
}

#[test]
fn a_gouge_low_in_a_wall_of_a_slot_is_found() {
    // A thin tool that leans in the slot and cuts 0.3 mm into the wall just
    // over the floor, under material that is still whole.
    for deg in ANGLES {
        for side in [1.0, -1.0] {
            let a = deg - side * 12.0;
            let (sn, cs) = libm::sincos(deg.to_radians());
            let (across, up) = (side * 1.9, 5.2);
            let tip = glam::DVec3::new(0.0, across * cs + up * sn, -across * sn + up * cs);
            let (y, z) = in_slot(a, tip);
            let s = run(
                &slotted_part(deg),
                0.3,
                &[(along(deg, 0.0, SLOT.1), SLOT.0), (along(a, y, z), 0.4)],
            );
            let g = gouges(&s);
            assert_eq!(g.len(), 1, "{deg} {side}: {:?}", s.findings);
            assert_eq!(g[0].toolpath, 1);
            assert!((0.2..0.4).contains(&g[0].depth), "{deg} {side}: {g:?}");
            let (a, l) = in_slot(deg, g[0].position);
            assert!(
                (2.0..2.4).contains(&(a * side)) && (5.0..6.8).contains(&l),
                "{deg} {side}: {g:?}"
            );
        }
    }
}

#[test]
fn rest_beside_a_wall_of_a_slot_is_measured() {
    // A step 0.6 mm high and 0.8 mm wide left along one wall.
    for deg in ANGLES {
        for side in [1.0, -1.0] {
            let s = run(
                &slotted_part(deg),
                0.2,
                &[
                    (along(deg, 0.0, 5.6), SLOT.0),
                    (along(deg, -side * 0.4, SLOT.1), 1.6),
                ],
            );
            assert!(gouges(&s).is_empty(), "{deg} {side}: {:?}", s.findings);
            let rest = s.rest.unwrap();
            assert!((rest.max - 0.6).abs() < 0.12, "{deg} {side}: {rest:?}");
            let (a, l) = in_slot(deg, rest.at);
            assert!(
                (1.15..2.05).contains(&(a * side)) && (4.95..5.65).contains(&l),
                "{deg} {side}: {rest:?}"
            );
            let want = 0.6 * 0.8 * 37.6;
            assert!(
                (rest.on_part - want).abs() < 0.15 * want,
                "{deg} {side}: {rest:?}, want {want}"
            );
        }
    }
}

#[test]
fn a_clean_slot_stays_clean_at_any_resolution() {
    for deg in [30.0, 45.0, 60.0, 90.0] {
        for res in [0.2, 0.33, 0.5] {
            let s = run(
                &slotted_part(deg),
                res,
                &[(along(deg, 0.0, SLOT.1), SLOT.0)],
            );
            assert!(s.findings.is_empty(), "{deg} {res}: {:?}", s.findings);
            let rest = s.rest.unwrap();
            assert!(rest.max < 0.15, "{deg} {res}: {rest:?}");
            let f = s.faces.as_ref().unwrap();
            assert_eq!((f.checked, &f.unchecked[..]), (6, &[][..]), "{deg} {res}");
        }
    }
}

#[test]
fn a_slot_not_cut_at_all_is_rest_and_its_faces_are_checked() {
    for deg in [0.0, 30.0] {
        let s = run(&slotted_part(deg), 0.3, &[]);
        assert!(s.findings.is_empty());
        // The slot's section: between the floor and the bar's outside.
        let (w, r) = (SLOT.0, 10.0_f64);
        let half = w * (r * r - w * w).sqrt() + r * r * libm::asin(w / r);
        let want = (half - 2.0 * w * SLOT.1) * 37.6;
        let rest = s.rest.unwrap();
        assert!(
            (rest.on_part - want).abs() < 0.05 * want,
            "{deg}: {rest:?}, want {want}"
        );
        assert_eq!(s.faces.unwrap().unchecked, []);
    }
}

#[test]
fn faces_no_tool_can_reach_are_named() {
    // The slot is wider below 7 mm from the axis: its ceilings and the
    // walls under them are out of any tool's sight. Only the narrow part is
    // cut.
    for deg in [0.0_f64, 30.0, 45.0] {
        let part = Solid::slotted(10.0, deg.to_radians(), (1.0, 5.0), Some((3.0, 7.0)));
        let s = run(&part, 0.3, &[(along(deg, 0.0, 5.0), 1.0)]);
        assert!(s.findings.is_empty(), "{deg}: {:?}", s.findings);
        let f = s.faces.unwrap();
        // The outside, a wall, the ceiling, the wall under it, the floor,
        // and back.
        let hidden = [2, 3, 5, 6].map(|f| (f, Unchecked::Hidden));
        assert_eq!(f.unchecked, hidden, "{deg}");
        assert_eq!(f.checked, 6, "{deg}");
    }
}

#[test]
fn faces_beyond_the_stock_are_named() {
    // A bar of radius 14: the stock's 10 reaches the slot's floor only.
    let part = Solid::slotted(14.0, 0.5, (2.0, 5.0), None);
    let s = run(&part, 0.4, &[]);
    let f = s.faces.unwrap();
    assert_eq!(f.unchecked, [(0, Unchecked::Outside)]);
}

#[test]
fn a_face_between_the_rays_is_checked_for_gouges() {
    // A slot 0.3 mm wide, its floor narrower than the rays are apart at
    // 0.5 mm, cut 1 mm too deep; and cut true.
    let deg = 0.0;
    let part = Solid::slotted(10.0, 0.0, (0.15, 8.0), None);
    let s = run(&part, 0.5, &[(along(deg, 0.0, 7.0), 0.15)]);
    assert!(!gouges(&s).is_empty(), "{:?}", s.faces);
    let s = run(&part, 0.5, &[(along(deg, 0.0, 8.0), 0.15)]);
    assert!(s.findings.is_empty(), "{:?}", s.findings);
}
