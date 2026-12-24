// SPDX-License-Identifier: MIT OR Apache-2.0

//! Picks of different depth in one 2-D toolpath: each is cut to its own
//! (#169).

mod support;

use fluut_cam::Generated;
use fluut_cam::geometry::{BodyGeom, SetupGeometry, face_id};
use fluut_geom::Point3;
use fluut_model::project::Toolpath;
use fluut_path::Motion;
use support::audit::{Cloud, Columns, Report, Shape, follow};
use support::cam::{Stock, codes, load, run, run_err, tool, tp, wire};
use support::parts::round;
use support::step::{Profile, Writer};

fn stock() -> Stock {
    Stock::new([0.0; 3], [60.0, 40.0, 20.0])
}

fn floors(ids: &[u32]) -> String {
    let list: Vec<String> = (ids.iter())
        .map(|&f| format!("{{ face = \"{}\" }}", face_id("b-1", f)))
        .collect();
    format!("[geometry]\ndrive_faces = [{}]\n", list.join(", "))
}

fn measure(r: &Generated, t: &Toolpath, part: &Cloud) -> Report {
    let s = Shape::of(&tool(t.tool.split('#').nth(1).unwrap()));
    let b = stock();
    let mut left = Columns::block(b.min, b.max, 0.2);
    let report = follow(r, &s, &s, part, 0.012, Some(&mut left));
    assert!(report.part.is_empty(), "{:?}", report.part);
    let deep = |w: Option<support::audit::Worst>| w.map_or(0.0, |w| w.deep);
    assert!(deep(report.rapid) <= 0.0, "{:?}", report.rapid);
    report
}

/// The lowest cut among those whose end is in the box `x0..x1`.
fn lowest(r: &Generated, x0: f64, x1: f64) -> f64 {
    (r.result.segments())
        .filter(|s| s.motion().is_some_and(|m| m.motion == Motion::Cut))
        .map(|s| s.end().unwrap().xyz)
        .filter(|p| p.x() > x0 && p.x() < x1)
        .map(Point3::z)
        .fold(f64::INFINITY, f64::min)
}

/// A block with a pocket in two steps: X 5 to 30 at Z 15, X 30 to 55 at Z 8.
/// The ids of the two floors.
fn stepped() -> (SetupGeometry, Cloud, [u32; 2]) {
    let mut w = Writer::new([0.0; 3]);
    let outer = Profile::rect(0.0, 0.0, 60.0, 40.0);
    let whole = Profile::rect(5.0, 5.0, 55.0, 35.0);
    let (a, b) = (
        Profile::rect(5.0, 5.0, 30.0, 35.0),
        Profile::rect(30.0, 5.0, 55.0, 35.0),
    );
    w.walls(&outer, 0.0, 20.0, true);
    w.cap(&outer, &[], 0.0, false);
    w.cap(&outer, std::slice::from_ref(&whole), 20.0, true);
    w.walls(&whole, 15.0, 20.0, false);
    w.cap(&a, &[], 15.0, true);
    w.walls(&b, 8.0, 15.0, false);
    w.cap(&b, &[], 8.0, true);
    let mut points = Vec::new();
    for (p, z) in [(&whole, 20.0), (&a, 15.0), (&b, 15.0), (&b, 8.0)] {
        points.extend(round(p, 0.05).into_iter().map(|q| [q[0], q[1], z]));
    }
    for i in 0..25 {
        for j in 0..30 {
            let (x, y) = (5.5 + f64::from(i), 5.5 + f64::from(j));
            points.extend([[x, y, 15.0], [x + 25.0, y, 8.0]]);
        }
    }
    let g = {
        let mut g = load(&w.finish("part"));
        g.bodies[0].id = "b-1".into();
        g
    };
    // Outer walls, two caps, four walls, a floor, four walls, a floor.
    (g, Cloud::new(&points), [10, 15])
}

const KINDS: [(&str, &str); 2] = [
    ("pocket_2d", "step_down = 5\n"),
    ("optimised_load_2d", "step_down = 5\noptimal_load = 1.5\n"),
];

#[test]
fn floors_that_meet_are_cleared_over_their_step() {
    let (g, part, ids) = stepped();
    for (kind, passes) in KINDS {
        for order in ["by_level", "by_area"] {
            let own = format!("[passes]\n{passes}[linking]\norder = \"{order}\"\n");
            let t = tp(kind, "f6", &format!("{}{own}", floors(&ids)));
            let r = run(&g, &t, stock());
            measure(&r, &t, &part);
            // To its own floor on each side; the higher one also right up to
            // the edge of the step, as if there were no wall.
            assert_eq!(lowest(&r, 4.0, 29.9), 15.0, "{kind} {order}");
            assert_eq!(lowest(&r, 33.0, 56.0), 8.0, "{kind} {order}");
            let mut left = Columns::block(stock().min, stock().max, 0.2);
            follow(&r, &shape(), &shape(), &part, 1.0, Some(&mut left));
            for (k, z) in left.top.iter().enumerate() {
                let [x, y] = left.at(k);
                if x > 8.0 && x < 29.9 && y > 8.0 && y < 32.0 {
                    assert!((z - 15.0).abs() < 1e-6, "{kind} {order}: {z} at {x}, {y}");
                }
            }
        }
    }
}

fn shape() -> Shape {
    Shape::of(&tool("f6"))
}

#[test]
fn a_typed_bottom_is_for_every_floor() {
    let (g, _, ids) = stepped();
    for (kind, passes) in KINDS {
        let own = format!(
            "[heights]\nbottom = {{ ref = \"stock_top\", offset = -4 }}\n[passes]\n{passes}"
        );
        let t = tp(kind, "f6", &format!("{}{own}", floors(&ids)));
        let r = run(&g, &t, stock());
        assert_eq!(lowest(&r, 0.0, 60.0), 16.0, "{kind}");
    }
}

#[test]
fn a_floor_above_the_top_height_is_an_error() {
    let (g, _, ids) = stepped();
    for (kind, passes) in KINDS {
        let own =
            format!("[heights]\ntop = {{ ref = \"stock_top\", offset = -6 }}\n[passes]\n{passes}");
        let t = tp(kind, "f6", &format!("{}{own}", floors(&ids)));
        assert_eq!(run_err(&g, &t, stock()), ["param.heights.order"], "{kind}");
    }
}

/// Two squares of wire, 20 mm wide, with their lower left corners at (5, 10)
/// and (35, 10), at the given heights.
fn squares(za: f64, zb: f64) -> SetupGeometry {
    let ring = |x: f64, z: f64| {
        [
            [x, 10.0],
            [x + 20.0, 10.0],
            [x + 20.0, 30.0],
            [x, 30.0],
            [x, 10.0],
        ]
        .map(|q| [q[0], q[1], z])
    };
    let mut g = wire(&ring(5.0, za));
    let more = wire(&ring(35.0, zb));
    let (BodyGeom::Wire(a), BodyGeom::Wire(b)) = (&mut g.bodies[0].geom, &more.bodies[0].geom)
    else {
        unreachable!()
    };
    a.curves.extend(b.curves.iter().cloned());
    g
}

const CURVES: &str = "[geometry]\ndrive_curves = [{ body = \"b-w\" }]\n";

#[test]
fn curves_of_different_height_are_each_cut_to_their_own() {
    let g = squares(15.0, 8.0);
    let same = [
        ("pocket_2d", "step_down = 5\n"),
        ("optimised_load_2d", "step_down = 5\noptimal_load = 1.5\n"),
        ("contour_2d", "step_down = 5\n"),
        ("trace", "step_down = 5\n"),
    ];
    for (kind, passes) in same {
        for order in ["by_level", "by_area"] {
            let own = format!("[passes]\n{passes}[linking]\norder = \"{order}\"\n");
            let r = run(&g, &tp(kind, "f6", &format!("{CURVES}{own}")), stock());
            assert_eq!(lowest(&r, 0.0, 29.0), 15.0, "{kind} {order}");
            assert_eq!(lowest(&r, 31.0, 60.0), 8.0, "{kind} {order}");
        }
    }
}

#[test]
fn tabs_stand_on_the_bottom_of_their_own_chain() {
    let g = squares(15.0, 8.0);
    let own = "[passes]\nstep_down = 5\n[passes.tabs]\nmode = \"count\"\ncount = 2\n\
               width = 4\nheight = 2\n[linking]\nlead_in = { kind = \"none\" }\n\
               lead_out = { kind = \"none\" }\n";
    let r = run(
        &g,
        &tp("contour_2d", "f6", &format!("{CURVES}{own}")),
        stock(),
    );
    // The tops of the tabs, where the last level goes up.
    let tops = |x0: f64, x1: f64, z: f64| {
        r.result.segments().any(|s| {
            s.motion().is_some_and(|m| m.motion == Motion::Cut)
                && [s.start(), s.end()].into_iter().all(|e| {
                    let p = e.unwrap().xyz;
                    p.x() > x0 && p.x() < x1 && (p.z() - z).abs() < 1e-9
                })
        })
    };
    assert!(tops(0.0, 29.0, 17.0) && tops(31.0, 60.0, 10.0));
}

#[test]
fn chamfers_and_engraving_hang_on_the_height_of_their_own_curve() {
    let g = squares(20.0, 12.0);
    // A chamfer of 1 mm with the tip 0.5 mm below it.
    let own = "[passes]\nchamfer_width = 1\ntip_offset = 0.5\n";
    let r = run(
        &g,
        &tp("chamfer_2d", "v90", &format!("{CURVES}{own}")),
        stock(),
    );
    let (a, b) = (lowest(&r, 0.0, 29.0), lowest(&r, 31.0, 60.0));
    assert!(
        (a - 18.5).abs() < 1e-9 && (b - 10.5).abs() < 1e-9,
        "{a} {b}"
    );
    let own = "[heights]\ntop = { ref = \"selection\" }\n[passes]\nmax_depth = 2\n";
    let r = run(
        &g,
        &tp("engrave", "v90", &format!("{CURVES}{own}")),
        stock(),
    );
    assert_eq!(lowest(&r, 0.0, 29.0), 18.0, "{:?}", codes(&r));
    assert_eq!(lowest(&r, 31.0, 60.0), 10.0);
}
