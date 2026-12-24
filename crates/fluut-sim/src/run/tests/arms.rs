// SPDX-License-Identifier: MIT OR Apache-2.0

//! The holder against an arm that turns past it, or a block beside the tool
//! (#201).

use super::*;

fn at(x: f64, z: f64, a: f64) -> AxisPos {
    AxisPos {
        xyz: Point3::new(x, 0.0, z),
        a: Some(a),
        b: None,
    }
}

/// A cut that only turns the part.
fn turn(x: f64, z: f64, (from, to): (f64, f64)) -> Segment {
    Segment::Rotary {
        a: at(x, z, from),
        b: at(x, z, to),
        radius: z,
        m: MotionInfo::new(Motion::Cut, FeedRef::Cut, 0.01),
    }
}

/// The segments in which the simulation has the holder in material.
fn held(s: &Simulation) -> Vec<usize> {
    let of = s.findings.iter().filter(|f| f.check == Check::Holder);
    let mut all: Vec<usize> = of.map(|f| f.segment).collect();
    all.dedup();
    all
}

/// An arm from X 0 to 15 at A 0, up to 45 mm from the axis, swings under the
/// holder in the middle of one turn. The ends of the turn are clear.
#[test]
fn an_arm_that_swings_through_the_holder_is_found() {
    let stock = Stock::Cylinder {
        x0: 0.0,
        x1: 55.0,
        radius: 45.0,
    };
    // All of the bar down to 5 mm but the arm.
    let (mut segs, mut last) = (Vec::new(), None);
    for i in 0..=11 {
        let x = 5.0 * f64::from(i);
        let ends = if x < 20.0 {
            (15.0, 345.0)
        } else {
            (0.0, 360.0)
        };
        if let Some(p) = last {
            segs.push(rapid(p, at(x, 50.0, ends.0)));
        }
        segs.push(feed(at(x, 50.0, ends.0), at(x, 5.0, ends.0)));
        segs.push(turn(x, 5.0, ends));
        segs.push(rapid(at(x, 5.0, ends.1), at(x, 50.0, ends.1)));
        last = Some(at(x, 50.0, ends.1));
    }
    let rough = ToolpathResult::new(vec![Pass::new(PassKind::Cut, segs)]).unwrap();
    for bottom in [31.0, 41.0] {
        for (from, to) in [(-60.0, 60.0), (60.0, -60.0)] {
            let fine = Pass::new(PassKind::Cut, vec![turn(29.0, 5.0, (from, to))]);
            let fine = ToolpathResult::new(vec![fine]).unwrap();
            let mut last = program("fine", &fine, Tool::flat(2.0));
            last.tool.holder = Some((20.0, bottom, bottom + 40.0));
            let programs = [program("rough", &rough, Tool::flat(5.0)), last];
            let s = Simulation::run(
                stock,
                &programs,
                &Settings {
                    rotary: true,
                    ..settings(1.0)
                },
                None,
                &Quiet,
            )
            .unwrap();
            // Its end is 45 mm from the axis, the holder 36 or 46.
            let want = if bottom < 40.0 { vec![0] } else { vec![] };
            assert_eq!(held(&s), want, "{bottom} {from}");
        }
    }
}

/// The cutter goes down beside the block and never touches it; the holder
/// is wider and comes down on it.
#[test]
fn a_holder_beside_which_the_cutter_misses_the_stock_is_found() {
    let r = path(&[xyz(-10.0, 10.0, 30.0), xyz(-10.0, 10.0, 0.0)]);
    let mut p = program("t", &r, Tool::flat(2.0));
    p.tool.holder = Some((15.0, 10.0, 50.0));
    let s = Simulation::run(block(20.0, 20.0, 20.0), &[p], &settings(0.5), None, &Quiet);
    assert_eq!(held(&s.unwrap()), vec![0]);
}

/// The same for a rapid move, a wide shank, a move beside the end of a
/// round bar, and one that turns it: a holder that is out of reach has no
/// finding.
#[test]
fn a_part_beyond_the_cutter_is_followed_on_every_move() {
    let run = |stock: Stock, seg: Segment, tool: Assembly, rotary: bool| {
        let r = ToolpathResult::new(vec![Pass::new(PassKind::Link, vec![seg])]).unwrap();
        let p = Program {
            tool,
            ..program("t", &r, Tool::flat(2.0))
        };
        let settings = Settings {
            rotary,
            ..settings(0.5)
        };
        let s = Simulation::run(stock, &[p], &settings, None, &Quiet).unwrap();
        let mut found: Vec<Check> = s.findings.iter().map(|f| f.check).collect();
        found.dedup();
        found
    };
    let bare = Assembly::bare(Tool::flat(2.0));
    let held = |r: f64| Assembly {
        holder: Some((r, 10.0, 50.0)),
        ..bare
    };
    let wide = Assembly {
        flute_length: Some(10.0),
        shank: Some(15.0),
        ..bare
    };
    let cube = block(20.0, 20.0, 20.0);
    let bar = Stock::Cylinder {
        x0: 0.0,
        x1: 40.0,
        radius: 20.0,
    };
    let down = rapid(xyz(-10.0, 10.0, 30.0), xyz(-10.0, 10.0, 0.0));
    assert_eq!(run(cube, down.clone(), held(15.0), false), [Check::Holder]);
    assert_eq!(run(cube, down.clone(), wide, false), [Check::Shank]);
    assert_eq!(run(cube, down, held(9.0), false), []);
    let beside = feed(at(-10.0, 25.0, 0.0), at(-10.0, 5.0, 0.0));
    assert_eq!(run(bar, beside, held(15.0), true), [Check::Holder]);
    for (z, want) in [(5.0, vec![Check::Holder]), (10.5, vec![])] {
        for to in [90.0, -90.0] {
            let turns = turn(-10.0, z, (0.0, to));
            assert_eq!(run(bar, turns, held(15.0), true), want, "{z} {to}");
        }
    }
}

/// #204: a wide holder that turns 0.25 mm over a round bar, or with a true
/// contact just as deep.
#[test]
fn a_wide_holder_just_over_a_bar_that_turns_is_clear() {
    let bar = Stock::Cylinder {
        x0: 0.0,
        x1: 40.0,
        radius: 13.0,
    };
    for (bottom, want) in [(5.25, vec![]), (4.75, vec![0])] {
        for to in [3.83, -3.83, 360.0, -40.0] {
            // Beyond the end of the bar, so that nothing is cut.
            let seg = turn(-5.0, 8.0, (10.0, 10.0 + to));
            let r = ToolpathResult::new(vec![Pass::new(PassKind::Cut, vec![seg])]).unwrap();
            let mut p = program("t", &r, Tool::flat(2.0));
            p.tool.holder = Some((28.0, bottom, bottom + 40.0));
            let settings = Settings {
                rotary: true,
                ..settings(0.2)
            };
            let s = Simulation::run(bar, &[p], &settings, None, &Quiet).unwrap();
            assert_eq!(held(&s), want, "{bottom} {to}");
        }
    }
}
