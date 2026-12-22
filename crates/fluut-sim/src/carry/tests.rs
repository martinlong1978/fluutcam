// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use crate::run::Quiet;
use crate::run::tests::{path, program, settings, xyz};

/// A block centred on the X axis, 40 long and 30 × 30 across.
fn raw() -> Stock {
    Stock::Box {
        min: Point3::new(0.0, -15.0, -15.0),
        max: Point3::new(40.0, 15.0, 15.0),
    }
}

/// A slot along X with its floor at Z 5, cut with `tool` at Y 2.
fn slotted(tool: Tool, start: Option<TriDexel>, stock: Stock) -> Simulation {
    let r = path(&[xyz(-10.0, 2.0, 5.0), xyz(50.0, 2.0, 5.0)]);
    let p = [program("t1", &r, tool)];
    Simulation::run_from(stock, start, &p, &settings(0.5), None, &Quiet).unwrap()
}

/// Whether `p` (a Setup's frame) is in the block with that slot, by a flat
/// tool of radius 3: more than `m` inside it, more than `m` outside it, or
/// neither.
fn in_slot(p: DVec3, m: f64) -> Option<bool> {
    let d = (p.y - 2.0).abs() - 3.0;
    let depth = 5.0 - p.z;
    // Signed distances to the slot (positive outside it) and the block.
    let out = d.max(depth);
    if out > m {
        Some(false)
    } else if out < -m {
        Some(true)
    } else {
        None
    }
}

fn in_raw(p: DVec3, m: f64) -> Option<bool> {
    let d = (p.y.abs() - 15.0).max(p.z.abs() - 15.0);
    if d > m {
        Some(false)
    } else if d < -m {
        Some(true)
    } else {
        None
    }
}

/// Checks every ray of `d` at `n` points against `material`, which says
/// `None` within the tolerance of a surface. Returns the points of material
/// and of air.
fn check(d: &TriDexel, n: usize, material: impl Fn(DVec3) -> Option<bool>) -> (usize, usize) {
    let (mut solid, mut air) = (0, 0);
    for g in &d.grids {
        for j in 0..g.nv {
            for i in 0..g.nu {
                let o = g.ray_origin(d, i, j);
                for k in 0..n {
                    let t = d.size[g.axis] * (k as f64 + 0.37) / n as f64;
                    let mut p = o;
                    p[g.axis] += t;
                    let Some(want) = material(p) else {
                        continue;
                    };
                    let has = g
                        .ray(i, j)
                        .iter()
                        .any(|s| f64::from(s.lo) <= t && t <= f64::from(s.hi));
                    assert_eq!(has, want, "axis {} at {p:?}", g.axis);
                    *(if want { &mut solid } else { &mut air }) += 1;
                }
            }
        }
    }
    (solid, air)
}

/// Both sides of a surface, mm: the shrunk tools, the line test and `f32`.
const NEAR: f64 = 4e-4;

#[test]
fn a_slot_is_there_at_any_angle() {
    let s = slotted(Tool::flat(3.0), None, raw());
    for deg in [45.0, 30.0, -100.0, 90.0] {
        let turn = Turn::degrees(deg);
        let e = [Earlier { sim: &s, turn }];
        let d = carried(&e, 0.5, &Quiet).unwrap().unwrap();
        let back = turn.inverse();
        let (solid, air) = check(&d, 97, |p| {
            let q = back.apply(p);
            match (in_raw(q, NEAR)?, in_slot(q, NEAR)) {
                (false, _) => Some(false),
                (true, s) => s.map(|s| !s),
            }
        });
        assert!(solid > 100_000 && air > 10_000, "{deg}: {solid} {air}");
    }
}

#[test]
fn what_is_carried_is_never_less_than_the_material() {
    // Rays through the faces of the cut: the carried stock keeps a skin of
    // at most `NEAR` there, and never lies inside the true face.
    for tool in [
        Tool::flat(3.0),
        Tool::ball(3.0),
        Tool::bull(3.0, 1.0),
        Tool::cone(3.0, 0.5, 0.7),
    ] {
        let s = slotted(tool, None, raw());
        let turn = Turn::degrees(45.0);
        let d = carried(&[Earlier { sim: &s, turn }], 0.5, &Quiet)
            .unwrap()
            .unwrap();
        let back = turn.inverse();
        let mut faces = 0;
        for g in &d.grids[1..] {
            for j in 0..g.nv {
                for i in 0..g.nu {
                    let o = g.ray_origin(&d, i, j);
                    let mut e = DVec3::ZERO;
                    e[g.axis] = 1.0;
                    // Where the true tool cuts this ray.
                    let (bo, be) = (back.apply(o), back.apply(e));
                    let sweep = &s.chords[0].sweep;
                    let Some((t0, t1)) = sweep.ray(bo, be) else {
                        continue;
                    };
                    for sp in g.ray(i, j) {
                        // No end of a span lies inside material by more than
                        // the rounding: an end in the cut's range is at or
                        // past the cut's own end.
                        let (lo, hi) = (f64::from(sp.lo), f64::from(sp.hi));
                        let mid = 0.5 * (t0 + t1);
                        if (hi - t0).abs() < 0.1 && hi < mid {
                            assert!(hi >= t0 - 1e-5, "{tool:?}: {hi} {t0}");
                            faces += 1;
                        }
                        if (lo - t1).abs() < 0.1 && lo > mid {
                            assert!(lo <= t1 + 1e-5, "{tool:?}: {lo} {t1}");
                            faces += 1;
                        }
                    }
                }
            }
        }
        assert!(faces > 1000, "{tool:?}: {faces}");
    }
}

#[test]
fn a_chain_of_setups_keeps_every_cut_in_place() {
    // Four Setups, each 25° on from the last and each cutting the same slot
    // in its own frame. The error is the same after the last as after the
    // first.
    let mut sims: Vec<Simulation> = Vec::new();
    let step = 25.0;
    for k in 0..4 {
        let earlier: Vec<Earlier> = sims
            .iter()
            .enumerate()
            .map(|(i, sim)| Earlier {
                sim,
                turn: Turn::degrees(step * (k - i) as f64),
            })
            .collect();
        let start = carried(&earlier, 0.5, &Quiet).unwrap();
        let around = Stock::Cylinder {
            x0: 0.0,
            x1: 40.0,
            radius: 22.0,
        };
        let stock = if k == 0 { raw() } else { around };
        let s = slotted(Tool::flat(3.0), start, stock);
        sims.push(s);
    }
    let d = sims[3].stock_final();
    let (solid, air) = check(d, 61, |p| {
        let mut sure = true;
        let raw = Turn::degrees(-step * 3.0).apply(p);
        match in_raw(raw, NEAR) {
            Some(false) => return Some(false),
            None => sure = false,
            _ => {}
        }
        for i in 0..4 {
            match in_slot(Turn::degrees(-step * (3 - i) as f64).apply(p), NEAR) {
                Some(true) => return Some(false),
                None => sure = false,
                _ => {}
            }
        }
        sure.then_some(true)
    });
    assert!(solid > 100_000 && air > 30_000, "{solid} {air}");
}

/// A part whose top is flat at a height.
#[derive(Debug)]
struct Flat(f64);

impl crate::verify::Part for Flat {
    fn top(&self, _: f64, _: f64) -> Option<f64> {
        Some(self.0)
    }
}

#[test]
fn the_checks_of_a_setup_at_45_degrees_read_the_carried_stock() {
    use crate::run::Check;
    use fluut_path::{Pass, PassKind, ToolpathResult};
    let s = slotted(Tool::flat(3.0), None, raw());
    let turn = Turn::degrees(45.0);
    let start = carried(&[Earlier { sim: &s, turn }], 0.25, &Quiet)
        .unwrap()
        .unwrap();
    let stock = Stock::Cylinder {
        x0: 0.0,
        x1: 40.0,
        radius: 22.0,
    };
    // Rapids along X with a thin tool: `(y, z)` in the first Setup's frame.
    let run = |start: Option<TriDexel>, y: f64, z: f64| {
        let q = turn.apply(DVec3::new(0.0, y, z));
        let r = ToolpathResult::new(vec![Pass::new(
            PassKind::Link,
            vec![crate::run::tests::rapid(
                xyz(-5.0, q.y, q.z),
                xyz(45.0, q.y, q.z),
            )],
        )])
        .unwrap();
        let p = [program("t1", &r, Tool::ball(0.5))];
        // The part lies 1 mm above the rapid.
        let part = Flat(q.z + 1.0);
        Simulation::run_from(stock, start, &p, &settings(0.25), Some(&part), &Quiet).unwrap()
    };
    let has = |s: &Simulation, c: Check| s.findings.iter().any(|f| f.check == c);
    // Through the mouth of the slot: free, though the full stock is there.
    let free = run(Some(start.clone()), 1.0, 13.0);
    assert!(!has(&free, Check::RapidInStock), "{:?}", free.findings);
    assert!(!has(&free, Check::Gouge), "{:?}", free.findings);
    assert!(has(&run(None, 1.0, 13.0), Check::RapidInStock));
    // Into its wall: material, and a gouge of the part there.
    let hit = run(Some(start), 6.0, 13.0);
    assert!(has(&hit, Check::RapidInStock));
    assert!(has(&hit, Check::Gouge));
}

#[test]
fn it_stops_when_cancelled() {
    struct Stop;
    impl Monitor for Stop {
        fn cancelled(&self) -> bool {
            true
        }
    }
    let s = slotted(Tool::flat(3.0), None, raw());
    let e = [Earlier {
        sim: &s,
        turn: Turn::degrees(45.0),
    }];
    assert_eq!(carried(&e, 0.5, &Stop).unwrap_err(), Cancelled);
    assert!(carried(&[], 0.5, &Quiet).unwrap().is_none());
}
