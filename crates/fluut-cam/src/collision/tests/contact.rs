// SPDX-License-Identifier: MIT OR Apache-2.0

//! Contact with the stock and entry into it (#248), on paths made by hand:
//! where the wall is, and how far the shank goes into it, is known.

use super::*;
use crate::stock::{LayeredStock, Sweep};
use fluut_geom::{UnitVec3, Vec3};
use fluut_model::tools::ToolLibrary;

fn tool(text: &str) -> Tool {
    let src = format!("format = \"fluut.tools/1\"\nid = \"lib\"\n[[tool]]\nid = \"t\"\n{text}");
    ToolLibrary::parse(&src).unwrap().0.tools.remove(0)
}

/// A flat cutter of 6 mm with flutes of 10 mm.
fn flat() -> Tool {
    tool("shape = \"flat\"\ndiameter = 6\nflute_length = 10\n")
}

/// A block with its top at Z 0.
fn block(w: f64, d: f64) -> Aabb3 {
    Aabb3 {
        min: Point3::new(0.0, 0.0, -50.0),
        max: Point3::new(w, d, 0.0),
    }
}

/// Runs the check on `passes` alone, with no model.
fn check(tool: &Tool, stock: StockStart, rotary: bool, passes: Vec<Pass>) -> Generated {
    let geometry = SetupGeometry { bodies: Vec::new() };
    let c = Check {
        geometry: &geometry,
        parts: parts(tool),
        rotary,
        stock: Some(stock),
        profile: Profile::of(tool),
        tool,
        safety: 1.0,
        control: None,
    };
    let g = Generated {
        result: ToolpathResult::new(passes).unwrap(),
        diagnostics: Vec::new(),
    };
    c.apply(g, None).unwrap()
}

/// Each piece of `ways` as a cut of its own, reached from above.
fn path(ways: &[Vec<Segment>]) -> Vec<Pass> {
    let mut out = Vec::new();
    let mut last: Option<AxisPos> = None;
    let up = |p: AxisPos| AxisPos {
        xyz: Point3::new(p.xyz.x(), p.xyz.y(), 60.0),
        ..p
    };
    let line = |a, b, motion, feed| Segment::Line {
        a,
        b,
        m: MotionInfo::new(motion, feed, 0.01),
    };
    for w in ways {
        let (from, to) = (*w[0].start().unwrap(), *w[w.len() - 1].end().unwrap());
        let mut link = Vec::new();
        if let Some(l) = last {
            link.push(line(l, up(l), Motion::Retract, FeedRef::Rapid));
            if !up(l).same_bits(&up(from)) {
                link.push(line(up(l), up(from), Motion::Rapid, FeedRef::Rapid));
            }
        }
        link.push(line(up(from), from, Motion::Plunge, FeedRef::Plunge));
        out.push(Pass::new(PassKind::Link, link));
        out.push(Pass::new(PassKind::Cut, w.clone()));
        last = Some(to);
    }
    out
}

fn messages(r: &Generated) -> Vec<&str> {
    (r.diagnostics.iter())
        .filter(|d| d.code != "cam.collision.mostly_left_out")
        .map(|d| d.message.as_str())
        .collect()
}

/// The path is as it was, and nothing is said.
#[track_caller]
fn untouched(tool: &Tool, stock: StockStart, passes: Vec<Pass>) {
    let want = ToolpathResult::new(passes.clone()).unwrap();
    let rotary = passes[0].segments[0].start().unwrap().a.is_some();
    let r = check(tool, stock, rotary, passes);
    assert_eq!(messages(&r), Vec::<&str>::new());
    assert!(r.result == want);
}

/// Something is left out, for the reason that `says` begins with.
#[track_caller]
fn left_out(tool: &Tool, stock: StockStart, passes: Vec<Pass>, says: [&str; 2]) {
    let rotary = passes[0].segments[0].start().unwrap().a.is_some();
    let r = check(tool, stock, rotary, passes);
    let m = messages(&r);
    assert_eq!(m.len(), 1, "{m:?}");
    assert!(
        m[0].starts_with(says[0]) && m[0].ends_with(says[1]),
        "{m:?}"
    );
}

const FLUTE: &str = "the tool above its flute length would go into the stock in ";

fn levels(n: usize, step: f64) -> impl Iterator<Item = (f64, f64)> {
    (1..=n).map(move |k| (k as f64 - 1.0, -step * k as f64))
}

/// The same slot at every level, on a small and on a large block: the shank
/// touches both walls of it all the way.
#[test]
fn the_same_way_at_every_level_only_touches() {
    for (w, d) in [(60.0, 40.0), (900.0, 600.0)] {
        let ways: Vec<_> = levels(6, 7.0)
            .map(|(_, z)| vec![cut(pos(10.07, 11.3, z), pos(47.9, 28.61, z))])
            .collect();
        untouched(&flat(), StockStart::Block(block(w, d)), path(&ways));
    }
}

/// The levels begin at other places, go the other way round, and the arc is
/// cut into other pieces.
#[test]
fn the_same_wall_in_other_pieces_only_touches() {
    let c = Point3::new(30.2, 20.1, 0.0);
    let at = |a: f64, z: f64| {
        let (s, k) = libm::sincos(a);
        pos(c.x() + 11.3 * k, c.y() + 11.3 * s, z)
    };
    let arc = |from: f64, sweep: f64, z: f64| Segment::Arc {
        a: at(from, z),
        b: at(from + sweep, z),
        centre: Point3::new(c.x(), c.y(), z),
        normal: UnitVec3::new(Vec3::new(0.0, 0.0, 1.0)).unwrap(),
        sweep,
        m: MotionInfo::new(Motion::Cut, FeedRef::Cut, 0.05),
    };
    let ways: Vec<_> = levels(6, 7.0)
        .map(|(k, z)| {
            let (from, dir) = (0.7 * k, if k % 2.0 == 0.0 { 1.0 } else { -1.0 });
            let one = arc(from, dir * (1.1 + 0.3 * k), z);
            let rest = TAU - (1.1 + 0.3 * k);
            let start = *one.end().unwrap();
            let Segment::Arc { b, .. } = arc(from + dir * (1.1 + 0.3 * k), dir * rest, z) else {
                unreachable!()
            };
            let two = Segment::Arc {
                a: start,
                b,
                centre: Point3::new(c.x(), c.y(), z),
                normal: UnitVec3::new(Vec3::new(0.0, 0.0, 1.0)).unwrap(),
                sweep: dir * rest,
                m: MotionInfo::new(Motion::Cut, FeedRef::Cut, 0.05),
            };
            vec![one, two]
        })
        .collect();
    untouched(&flat(), StockStart::Block(block(60.0, 40.0)), path(&ways));
}

/// Each level is a little further from the wall than the one above, by less
/// than a cell of the map, as it is in a pocket with sloping walls.
#[test]
fn a_wall_that_leans_away_is_not_entered() {
    for off in [0.005, 0.03, 0.11] {
        // A pocket in one ring, smaller with every level.
        let ways: Vec<_> = levels(6, 7.0)
            .map(|(k, z)| {
                let (x0, x1) = (10.0 + off * k, 50.0 - off * k);
                let (y0, y1) = (12.0 + off * k, 17.5 - off * k);
                let c = [(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)];
                let side = |w: &[(f64, f64)]| cut(pos(w[0].0, w[0].1, z), pos(w[1].0, w[1].1, z));
                c.windows(2).map(side).collect()
            })
            .collect();
        untouched(&flat(), StockStart::Block(block(60.0, 40.0)), path(&ways));
    }
}

/// A wall that leans in: every level goes 8 µm further into it than the one
/// above. Each is well within what counts as contact, and together they are
/// not: what the shank only touched is still there.
#[test]
fn a_wall_that_leans_in_a_little_at_each_level_is_entered() {
    let short = tool("shape = \"flat\"\ndiameter = 6\nflute_length = 4\n");
    let way = |n: usize| -> Vec<_> {
        levels(n, 2.0)
            .map(|(k, z)| {
                let y = 12.0 + 8e-3 * k;
                vec![cut(pos(10.0, y, z), pos(50.0, y, z))]
            })
            .collect()
    };
    let stock = StockStart::Block(block(60.0, 40.0));
    // The third is 16 µm from the first.
    untouched(&short, stock, path(&way(3)));
    left_out(&short, stock, path(&way(12)), [FLUTE, " would clear it"]);
}

/// 0.05 mm into a wall is entry, however long the wall is touched before.
#[test]
fn a_step_into_the_wall_is_entered() {
    for off in [0.025, 0.05, 0.3] {
        let ways: Vec<_> = levels(4, 7.0)
            .map(|(k, z)| {
                let y = if k == 3.0 { 12.0 + off } else { 12.0 };
                vec![cut(pos(10.0, y, z), pos(50.0, y, z))]
            })
            .collect();
        // At Z −28 the whole of the wall down to Z −21 is in the way.
        left_out(
            &flat(),
            StockStart::Block(block(60.0, 40.0)),
            path(&ways),
            [FLUTE, "a flute length of at least 28.0 mm would clear it"],
        );
    }
}

/// A step deeper than the flutes: the first level is in full stock. Longer
/// flutes have to reach over one step, not over the whole depth.
#[test]
fn a_step_deeper_than_the_flutes_is_entered() {
    let ways: Vec<_> = levels(3, 14.0)
        .map(|(_, z)| vec![cut(pos(10.0, 12.0, z), pos(50.0, 12.0, z))])
        .collect();
    let stock = StockStart::Block(block(60.0, 40.0));
    let says = [FLUTE, "a flute length of at least 14.0 mm would clear it"];
    left_out(&flat(), stock, path(&ways), says);
    let long = tool("shape = \"flat\"\ndiameter = 6\nflute_length = 14\n");
    untouched(&long, stock, path(&ways));
}

/// A round corner cuts less beside the axis than below it.
#[test]
fn what_a_ball_leaves_beside_it_is_entered() {
    let ball = |f: f64| {
        tool(&format!(
            "shape = \"ball\"\ndiameter = 6\nflute_length = {f}\n"
        ))
    };
    let stock = StockStart::Block(block(60.0, 40.0));
    let ways = |step: f64| -> Vec<_> {
        levels(8, step)
            .map(|(_, z)| vec![cut(pos(10.0, 12.0, z), pos(50.0, 12.0, z))])
            .collect()
    };
    // The level above has its full width 3 mm above its tip.
    untouched(&ball(5.0), stock, path(&ways(1.9)));
    left_out(
        &ball(5.0),
        stock,
        path(&ways(3.0)),
        [FLUTE, " would clear it"],
    );
}

/// The stock after `ways` with the tool `t`, as a later toolpath gets it.
fn after(t: &Tool, ways: &[Vec<Segment>]) -> LayeredStock {
    let mut s = LayeredStock::planar(&block(60.0, 40.0));
    let r = ToolpathResult::new(path(ways)).unwrap();
    s.apply(&r, Sweep::of(t), 0.01);
    s.carve(&r, &Profile::of(t));
    s
}

/// The second half of a deep slot is a toolpath of its own.
#[test]
fn a_wall_of_an_earlier_toolpath_is_touched_too() {
    let way = |n: usize, y: f64| -> Vec<_> {
        levels(n, 7.0)
            .map(|(_, z)| vec![cut(pos(10.0, y, z), pos(50.0, y, z))])
            .collect()
    };
    let before = after(&flat(), &way(3, 12.0));
    let stock = StockStart::Layered(&before);
    untouched(&flat(), stock, path(&way(6, 12.0)[3..]));
    // What it left is in the way.
    for y in [12.05, 12.6] {
        left_out(
            &flat(),
            stock,
            path(&way(6, y)[3..]),
            [FLUTE, " would clear it"],
        );
    }
}

/// Only the part as wide as the cutter may touch: a shank of 6.4 mm goes
/// 0.2 mm into the walls.
#[test]
fn a_shank_wider_than_the_cutter_is_entered() {
    let wide = tool("shape = \"flat\"\ndiameter = 6\nflute_length = 10\nshank_diameter = 6.4\n");
    let ways: Vec<_> = levels(3, 7.0)
        .map(|(_, z)| vec![cut(pos(10.0, 12.0, z), pos(50.0, 12.0, z))])
        .collect();
    let says = ["the shank would touch the stock in ", " would clear it"];
    left_out(
        &wide,
        StockStart::Block(block(60.0, 40.0)),
        path(&ways),
        says,
    );
}

/// Rotary: a groove round the part and one along it, deeper than the flutes.
#[test]
fn the_same_way_in_a_rotary_setup_only_touches() {
    let short = tool("shape = \"flat\"\ndiameter = 6\nflute_length = 4\n");
    let at = |x: f64, z: f64, a: f64| AxisPos {
        xyz: Point3::new(x, 0.0, z),
        a: Some(a),
        b: None,
    };
    let stock = StockStart::Cylinder {
        radius: 25.0,
        x0: 0.0,
        x1: 80.0,
    };
    for round in [false, true] {
        let ways = |off: f64| -> Vec<_> {
            (1..=5)
                .map(|k| {
                    let z = 25.0 - 2.5 * f64::from(k);
                    let more = if k == 5 { off } else { 0.0 };
                    if round {
                        vec![Segment::Rotary {
                            a: at(30.0 + more, z, 0.0),
                            b: at(30.0 + more, z, 170.0),
                            radius: z,
                            m: MotionInfo::new(Motion::Cut, FeedRef::Cut, 0.01),
                        }]
                    } else {
                        vec![cut(at(20.0, z, 33.0), at(60.0 + more, z, 33.0))]
                    }
                })
                .collect()
        };
        untouched(&short, stock, path(&ways(0.0)));
        left_out(&short, stock, path(&ways(0.4)), [FLUTE, " would clear it"]);
    }
}
