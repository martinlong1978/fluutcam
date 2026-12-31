// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use crate::run::tests::{block, feed, path, program, rapid, settings, xyz};
use crate::run::{Assembly, Program, Quiet, Settings};
use crate::tool::Tool;
use fluut_path::{Pass, PassKind, ToolpathResult};

/// A box part from the stock bottom up to `top`, over `[x0, x1] × [y0, y1]`.
struct BoxPart {
    x: (f64, f64),
    y: (f64, f64),
    top: f64,
}

impl Part for BoxPart {
    fn top(&self, x: f64, y: f64) -> Option<f64> {
        (x >= self.x.0 && x <= self.x.1 && y >= self.y.0 && y <= self.y.1).then_some(self.top)
    }
}

fn whole(top: f64) -> BoxPart {
    BoxPart {
        x: (0.0, 20.0),
        y: (0.0, 10.0),
        top,
    }
}

fn run_with(progs: &[Program], s: &Settings, part: Option<&dyn Part>) -> Simulation {
    Simulation::run(block(20.0, 10.0, 10.0), progs, s, part, &Quiet).unwrap()
}

/// A rapid down beside the stock, then a cut along X at height `z`.
fn slot(z: f64) -> ToolpathResult {
    ToolpathResult::new(vec![Pass::new(
        PassKind::Cut,
        vec![
            rapid(xyz(-5.0, 5.0, 12.0), xyz(-5.0, 5.0, z)),
            feed(xyz(-5.0, 5.0, z), xyz(25.0, 5.0, z)),
        ],
    )])
    .unwrap()
}

fn of(s: &Simulation, c: Check) -> Vec<Finding> {
    s.findings
        .iter()
        .filter(|f| f.check == c)
        .copied()
        .collect()
}

#[test]
fn gouge_found_where_the_slot_goes_into_the_part() {
    let r = slot(6.0);
    let part = whole(7.0);
    let s = run_with(
        &[program("t1", &r, Tool::flat(2.0))],
        &settings(0.1),
        Some(&part),
    );
    let g = of(&s, Check::Gouge);
    assert_eq!(g.len(), 1, "{:?}", s.findings);
    assert_eq!((g[0].toolpath, g[0].segment), (0, 1));
    assert!((g[0].depth - 1.0).abs() < 1e-5);
    assert!((g[0].position.z - 6.0).abs() < 1e-5);
    assert!((g[0].position.y - 5.0).abs() < 2.0);
    assert!(Check::Gouge.is_error());
}

#[test]
fn no_gouge_on_the_part_and_rest_measured() {
    let r = slot(7.0);
    let part = whole(7.0);
    let s = run_with(
        &[program("t1", &r, Tool::flat(2.0))],
        &settings(0.1),
        Some(&part),
    );
    assert!(of(&s, Check::Gouge).is_empty(), "{:?}", s.findings);
    let rest = s.rest.unwrap();
    // 3 mm over the part except the 4 mm wide slot: 20 × 6 × 3.
    assert!((rest.on_part - 360.0).abs() < 1e-3, "{rest:?}");
    assert!((rest.max - 3.0).abs() < 1e-5);
    assert_eq!(rest.off_part, 0.0);
}

#[test]
fn ring_keeps_a_cut_beside_a_wall_from_counting() {
    // Part x ≤ 10, top 7. A flat Ø4 runs down Y at x = 11.95, so it cuts
    // 0.05 into the wall, inside the 0.1 tolerance, down to z = 2.
    let part = BoxPart {
        x: (0.0, 10.0),
        y: (0.0, 10.0),
        top: 7.0,
    };
    let r = path(&[xyz(11.95, -5.0, 2.0), xyz(11.95, 15.0, 2.0)]);
    let s = Settings {
        tol: 0.1,
        ..settings(0.1)
    };
    let sim = run_with(&[program("t1", &r, Tool::flat(2.0))], &s, Some(&part));
    assert!(of(&sim, Check::Gouge).is_empty(), "{:?}", sim.findings);
    // 0.3 into the wall is a gouge.
    let r = path(&[xyz(11.7, -5.0, 2.0), xyz(11.7, 15.0, 2.0)]);
    let sim = run_with(&[program("t1", &r, Tool::flat(2.0))], &s, Some(&part));
    let g = of(&sim, Check::Gouge);
    assert_eq!(g.len(), 1);
    assert!((g[0].depth - 5.0).abs() < 1e-5);
    assert!(sim.rest.unwrap().off_part > 0.0);
}

#[test]
fn rapid_through_stock() {
    let tool = Tool::flat(2.0);
    // The plunge is a rapid down to z = 8, below the stock top.
    let bad = ToolpathResult::new(vec![Pass::new(
        PassKind::Cut,
        vec![
            rapid(xyz(5.0, 5.0, 12.0), xyz(5.0, 5.0, 8.0)),
            feed(xyz(5.0, 5.0, 8.0), xyz(15.0, 5.0, 8.0)),
        ],
    )])
    .unwrap();
    let s = run_with(&[program("t1", &bad, tool)], &settings(0.1), None);
    let f = of(&s, Check::RapidInStock);
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(f[0].segment, 0);
    // A point of the stock inside the plunge.
    let q = f[0].position;
    assert!(q.z >= 8.0 && q.z <= 10.0 + 1e-5, "{q}");
    assert!((q.truncate() - glam::DVec2::new(5.0, 5.0)).length() <= 2.0 + 1e-5);
    // Rapids that stay clear of the stock, or run in the cut slot, are fine.
    let good = slot(7.0);
    let s = run_with(&[program("t1", &good, tool)], &settings(0.1), None);
    assert!(of(&s, Check::RapidInStock).is_empty());
}

fn with(f: impl Fn(&mut Assembly)) -> Assembly {
    let mut a = Assembly::bare(Tool::flat(2.0));
    f(&mut a);
    a
}

#[test]
fn holder_and_shank_contact() {
    let holder = with(|a| a.holder = Some((5.0, 4.0, 20.0)));
    // 3 deep: the holder bottom stays at 11, above the stock.
    let r = slot(7.0);
    let p = Program {
        tool: holder,
        ..program("t1", &r, Tool::flat(2.0))
    };
    let s = run_with(&[p], &settings(0.1), None);
    assert!(of(&s, Check::Holder).is_empty());
    // 5 deep: the holder reaches z = 9.
    let r = slot(5.0);
    let p = Program {
        tool: holder,
        ..program("t1", &r, Tool::flat(2.0))
    };
    let s = run_with(&[p], &settings(0.1), None);
    let f = of(&s, Check::Holder);
    assert_eq!((f.len(), f[0].segment), (1, 1));
    assert!(f[0].position.z >= 9.0 - 1e-5);

    let shank = with(|a| {
        a.flute_length = Some(4.0);
        a.shank = Some(3.0);
    });
    let r = slot(7.0);
    let p = Program {
        tool: shank,
        ..program("t1", &r, Tool::flat(2.0))
    };
    assert!(run_with(&[p], &settings(0.1), None).findings.is_empty());
    let r = slot(5.0);
    let p = Program {
        tool: shank,
        ..program("t1", &r, Tool::flat(2.0))
    };
    let s = run_with(&[p], &settings(0.1), None);
    assert_eq!(of(&s, Check::Shank).len(), 1);
}

/// As the collision check of calculation: a part of the tool up to
/// `fluut_path::TOUCH` into the stock only touches it (#96).
#[test]
fn a_touch_within_the_tolerance_is_no_finding() {
    let holder = with(|a| a.holder = Some((5.0, 4.0, 20.0)));
    let shank = with(|a| {
        a.flute_length = Some(4.0);
        a.shank = Some(3.0);
    });
    for (tool, check) in [(holder, Check::Holder), (shank, Check::Shank)] {
        // The part's bottom is `depth` below the stock top at z = 10.
        let findings = |depth: f64| {
            let r = slot(6.0 - depth);
            let p = Program {
                tool,
                ..program("t1", &r, Tool::flat(2.0))
            };
            of(&run_with(&[p], &settings(0.1), None), check).len()
        };
        assert_eq!(findings(0.0), 0, "{check:?}");
        assert_eq!(findings(0.8 * fluut_path::TOUCH), 0, "{check:?}");
        assert_eq!(findings(2.0 * fluut_path::TOUCH), 1, "{check:?}");
    }
}

#[test]
fn flute_length_is_a_warning() {
    let r = slot(7.0);
    let short = with(|a| a.flute_length = Some(2.0));
    let p = Program {
        tool: short,
        ..program("t1", &r, Tool::flat(2.0))
    };
    let s = run_with(&[p], &settings(0.1), None);
    let f = of(&s, Check::FluteLength);
    assert_eq!(f.len(), 1);
    assert!(!Check::FluteLength.is_error());
    let long = with(|a| a.flute_length = Some(4.0));
    let p = Program {
        tool: long,
        ..program("t1", &r, Tool::flat(2.0))
    };
    assert!(run_with(&[p], &settings(0.1), None).findings.is_empty());
}

/// The part above the flutes is as wide as the cutter: it touches the walls of
/// the slot that the level above has cut, which is no finding, also when it is
/// a few hundredths of a millimetre off. Deeper in, it is (#248).
#[test]
fn a_shank_as_wide_as_the_cutter_may_touch_the_walls() {
    for (aside, found) in [(0.0, false), (0.015, false), (0.05, true), (0.4, true)] {
        // Two levels of 4 mm with flutes of 5 mm,.
        let at = |y: f64, z: f64| [xyz(-5.0, y, z), xyz(25.0, y, z)];
        let ([a, b], [c, d]) = (at(5.0, 6.0), at(5.0 + aside, 2.0));
        let r = path(&[a, b, c, d]);
        let p = Program {
            tool: with(|a| a.flute_length = Some(5.0)),
            ..program("t1", &r, Tool::flat(2.0))
        };
        let s = run_with(&[p], &settings(0.03), None);
        assert_eq!(!of(&s, Check::FluteLength).is_empty(), found, "{aside}");
    }
}

#[test]
fn index_turn_clear_above_the_corners_and_not_at_the_top_plus_offset() {
    // A block on the X axis: its corners are √(15² + 5²) ≈ 15.8 from it.
    let stock = crate::stock::Stock::Box {
        min: fluut_geom::Point3::new(0.0, -15.0, -5.0),
        max: fluut_geom::Point3::new(40.0, 15.0, 5.0),
    };
    let d = TriDexel::new(&stock, 0.5);
    let tool = Assembly::bare(Tool::flat(3.0));
    assert_eq!(index_turn(&d, &tool, DVec3::new(20.0, 0.0, 20.0)), None);
    // At the plane clearance (top + 10) the corners swing into the tool.
    let depth = index_turn(&d, &tool, DVec3::new(20.0, 0.0, 15.0)).unwrap();
    assert!(depth > 0.8 && depth < 1.2, "{depth}");
    // Beside the stock in X nothing turns into it.
    assert_eq!(index_turn(&d, &tool, DVec3::new(60.0, 0.0, 8.0)), None);
    // Off to the side the cutter clears, but a wide holder does not.
    let tip = DVec3::new(20.0, 20.0, 8.0);
    assert_eq!(index_turn(&d, &tool, tip), None);
    let held = Assembly {
        holder: Some((10.0, 30.0, 60.0)),
        ..tool
    };
    assert!(index_turn(&d, &held, tip).is_some());
}
