// SPDX-License-Identifier: MIT OR Apache-2.0

//! Flat and bull cutters on a part that turns (#205). A flat bottom that goes
//! round the axis at a radius leaves exactly that radius.

use super::*;
use crate::verify::around::quarters;

/// Where the arm ends and the neck begins.
const SHOULDER: f64 = 10.0;
/// The radius of the neck.
const NECK: f64 = 5.0;

/// A thin neck beside an arm that is 14 wide and reaches `far` from the axis.
fn armed(far: f64) -> Solid {
    let x = (1.2, SHOULDER);
    let p = |y: f64, z: f64| DVec2::new(y, z);
    let round = [p(-7.0, far), p(7.0, far), p(7.0, -7.0), p(-7.0, -7.0)];
    let mut of: Vec<Piece> = (0..4)
        .map(|i| Piece::Wall {
            a: round[(i + 1) % 4],
            b: round[i],
            x,
        })
        .collect();
    let arm = of.clone();
    let neck = Piece::Arc {
        r: NECK,
        t: (0.0, TAU),
        x: (SHOULDER, 28.8),
    };
    let end = |x: f64, out: f64, of: &[Piece], r: f64| Piece::End {
        x,
        out,
        of: of.to_vec(),
        r,
    };
    of.push(neck.clone());
    of.push(end(1.2, -1.0, &arm, 0.0));
    of.push(end(SHOULDER, 1.0, &arm, NECK));
    of.push(end(28.8, 1.0, &[neck], 0.0));
    Solid::new(of)
}

/// A bar of radius `radius` for it.
fn bar(radius: f64) -> Stock {
    Stock::Cylinder {
        x0: 0.0,
        x1: 30.0,
        radius,
    }
}

/// Down at `x` to `z`, round from one angle to the other, and out.
fn round(x: f64, z: f64, (from, to): (f64, f64)) -> ToolpathResult {
    let segs = vec![
        rapid(at(x, 60.0, from), at(x, 46.0, from)),
        Segment::Line {
            a: at(x, 46.0, from),
            b: at(x, z, from),
            m: cut(),
        },
        Segment::Rotary {
            a: at(x, z, from),
            b: at(x, z, to),
            radius: z,
            m: cut(),
        },
        rapid(at(x, z, to), at(x, 60.0, to)),
    ];
    ToolpathResult::new(vec![Pass::new(PassKind::Cut, segs)]).unwrap()
}

fn cuts(
    stock: Stock,
    cuts: &[(ToolpathResult, Tool)],
    tol: f64,
    part: Option<&Solid>,
) -> Simulation {
    let ids = ["t1", "t2", "t3", "t4"];
    let progs: Vec<_> = cuts
        .iter()
        .zip(ids)
        .map(|((r, tool), id)| program(id, r, *tool))
        .collect();
    let settings = Settings { tol, ..rotary(0.5) };
    let against = part.map(|p| Against::Around(p));
    Simulation::run_against(stock, None, &progs, &settings, against, &Quiet).unwrap()
}

fn gouges(s: &Simulation) -> Vec<&crate::run::Finding> {
    let it = s.findings.iter();
    it.filter(|f| f.check == Check::Gouge).collect()
}

const WIDE: f64 = 8.0;

/// The wide tools: flat, and with a round corner.
fn wide() -> [Tool; 2] {
    [Tool::flat(WIDE), Tool::bull(WIDE, 2.0)]
}

#[test]
fn a_wide_flat_cutter_round_a_neck_beside_an_arm_is_no_gouge() {
    let part = armed(28.0);
    for tool in wide() {
        for tol in [0.1, 0.02] {
            let turn = round(SHOULDER + WIDE, NECK, (0.0, 360.0));
            let s = cuts(bar(30.0), &[(turn, tool)], tol, Some(&part));
            assert_eq!(gouges(&s), Vec::<&crate::run::Finding>::new(), "{tool:?}");
        }
    }
}

/// The example of #205: an arm that reaches 45 from the axis, roughed with a
/// 6 mm tool and finished with a 20 mm one.
#[test]
fn a_long_arm_roughed_and_finished_flat_is_no_gouge() {
    let all = (0.0, 360.0);
    let mut of: Vec<_> = [3.0, 7.0, 11.0]
        .iter()
        .map(|x| (round(SHOULDER + x, NECK + 0.3, all), Tool::flat(3.0)))
        .collect();
    of.push((round(SHOULDER + 10.0, NECK, all), Tool::flat(10.0)));
    let s = cuts(bar(45.0), &of, 0.05, Some(&armed(45.0)));
    assert_eq!(gouges(&s), Vec::<&crate::run::Finding>::new());
}

/// A true gouge no deeper than the ones that were not there, all round and
/// over a few degrees.
#[test]
fn a_shallow_gouge_of_a_wide_flat_cutter_is_found() {
    let part = armed(28.0);
    let x = SHOULDER + WIDE;
    for tool in wide() {
        for turn in [(0.0, 360.0), (47.0, 59.0), (200.0, 140.0), (30.0, 33.0)] {
            let s = cuts(
                bar(30.0),
                &[
                    (round(x, NECK, (0.0, 360.0)), tool),
                    (round(x, NECK - 0.1, turn), tool),
                ],
                0.05,
                Some(&part),
            );
            let g = gouges(&s);
            let deep = g.iter().fold(0.0, |m: f64, g| m.max(g.depth));
            assert!((deep - 0.1).abs() < 0.01, "{tool:?} {turn:?}: {g:?}");
            assert!(
                g.iter().all(|f| f.toolpath == 1),
                "{tool:?} {turn:?}: {g:?}"
            );
        }
    }
}

/// The tool is wider than the neck, so on a line from the axis it also
/// reaches from the far side. The move named is the one that cut the place,
/// not one over there (#211).
#[test]
fn a_gouge_of_a_neck_names_the_toolpath_that_made_it() {
    let part = armed(28.0);
    let x = SHOULDER + WIDE;
    let turns = [
        (47.0, 59.0),
        (137.0, 149.0),
        (227.0, 239.0),
        (317.0, 329.0),
        (200.0, 140.0),
    ];
    for tool in wide() {
        let clean = (round(x, NECK, (0.0, 360.0)), tool);
        for turn in turns {
            let deep = (round(x, NECK - 0.1, turn), tool);
            for by in [0, 1] {
                let mut of = vec![clean.clone()];
                of.insert(by, deep.clone());
                let s = cuts(bar(30.0), &of, 0.05, Some(&part));
                // The check along the radius with the others, and the
                // quarter views by themselves.
                let quarter = quarters::gouges(&s, &part, 0.05, &|| false).unwrap();
                for g in [gouges(&s), quarter.iter().collect()] {
                    assert!(!g.is_empty(), "{tool:?} {turn:?} {by}");
                    let wrong: Vec<_> = g.iter().filter(|f| f.toolpath != by).collect();
                    assert!(wrong.is_empty(), "{tool:?} {turn:?} {by}: {wrong:?}");
                }
            }
        }
    }
}

/// The stock after a full turn: a cylinder of the radius of the tip, and the
/// round corner beside it, on the rays of every family.
#[test]
fn a_turn_of_a_flat_cutter_leaves_its_radius() {
    const NEAR: f64 = 0.01;
    for tool in wide() {
        let x = 15.0;
        let s = cuts(
            bar(30.0),
            &[(round(x, NECK, (0.0, 360.0)), tool)],
            0.1,
            None,
        );
        let d = s.stock_final();
        let mut n = [0; 2];
        for g in &d.grids {
            for (i, j) in (0..g.nv).flat_map(|j| (0..g.nu).map(move |i| (i, j))) {
                let o = g.ray_origin(d, i, j);
                for k in 0..=1000 {
                    let t = d.size[g.axis] * f64::from(k) / 1000.0;
                    let mut p = o;
                    p[g.axis] += t;
                    let Some(up) = tool.bottom((p.x - x).abs() + NEAR) else {
                        continue;
                    };
                    let r = (p.y * p.y + p.z * p.z).sqrt();
                    let low = tool.bottom(((p.x - x).abs() - NEAR).max(0.0)).unwrap();
                    let has = g
                        .ray(i, j)
                        .iter()
                        .any(|s| f64::from(s.lo) <= t && t <= f64::from(s.hi));
                    if r < NECK + low - NEAR {
                        assert!(has, "{tool:?}: {p:?} is gone, axis {}", g.axis);
                        n[0] += 1;
                    } else if r > NECK + up + NEAR {
                        assert!(!has, "{tool:?}: {p:?} is left, axis {}", g.axis);
                        n[1] += 1;
                    }
                }
            }
        }
        assert!(n[0] > 10_000 && n[1] > 10_000, "{n:?}");
    }
}

/// The holder of a thin tool turns round the neck that a wide one has cut, a
/// little into it or just over it.
#[test]
fn a_shallow_contact_of_the_holder_with_a_neck_is_found() {
    let x = SHOULDER + WIDE;
    for tool in wide() {
        for (bottom, want) in [(NECK - 0.02, true), (NECK + 0.02, false)] {
            for turn in [(0.0, 360.0), (100.0, 104.0)] {
                let neck = round(x, NECK, (0.0, 360.0));
                // Its end is beside the axis, and cuts next to nothing.
                let thin = round(x, 2.0, turn);
                let mut held = program("t2", &thin, Tool::flat(0.5));
                held.tool.holder = Some((5.0, bottom - 2.0, 60.0));
                let progs = [program("t1", &neck, tool), held];
                let s = Simulation::run(bar(30.0), &progs, &rotary(0.5), None, &Quiet).unwrap();
                let of = s.findings.iter();
                let mut met = of.filter(|f| f.check == Check::Holder && f.segment == 2);
                assert_eq!(met.next().is_some(), want, "{tool:?} {bottom} {turn:?}");
            }
        }
    }
}
