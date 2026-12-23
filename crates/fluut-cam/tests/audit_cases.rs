// SPDX-License-Identifier: MIT OR Apache-2.0

//! Small cases of faults that the audit of every toolpath type found (#166),
//! by the same measure ([`support::audit`]). Each is ignored until the issue
//! it names is fixed.

mod support;

use fluut_cam::Generated;
use fluut_cam::geometry::{SetupGeometry, face_id};
use fluut_model::project::Toolpath;
use support::audit::{Cloud, Columns, Report, Shape, follow};
use support::cam::{Stock, codes, load, tool, tp, try_run_with, wire};
use support::parts::{lying, round, turned_body};
use support::step::{Profile, Writer};
use support::turned::To;

/// A solid of stacked outlines, and points on its upper edges.
struct Part {
    w: Writer,
    points: Vec<[f64; 3]>,
    faces: u32,
}

impl Part {
    fn new() -> Part {
        Part {
            w: Writer::new([0.0; 3]),
            points: Vec::new(),
            faces: 0,
        }
    }

    /// Walls round `p`; the ids of their faces.
    fn walls(&mut self, p: &Profile, z0: f64, z1: f64, outward: bool) -> Vec<u32> {
        self.w.walls(p, z0, z1, outward);
        for q in round(p, 0.05) {
            self.points.extend([[q[0], q[1], z0], [q[0], q[1], z1]]);
        }
        let from = self.faces;
        self.faces += p.pts.len() as u32;
        (from..self.faces).collect()
    }

    fn cap(&mut self, outer: &Profile, holes: &[Profile], z: f64, up: bool) -> u32 {
        self.w.cap(outer, holes, z, up);
        self.faces += 1;
        self.faces - 1
    }

    fn done(self) -> (SetupGeometry, Cloud) {
        let mut g = load(&self.w.finish("part"));
        g.bodies[0].id = "b-1".into();
        (g, Cloud::new(&self.points))
    }
}

fn picks(faces: &[u32]) -> String {
    let list: Vec<String> = (faces.iter())
        .map(|&f| format!("{{ face = \"{}\" }}", face_id("b-1", f)))
        .collect();
    format!("[geometry]\ndrive_faces = [{}]\n", list.join(", "))
}

fn report(r: &Generated, t: &Toolpath, part: &Cloud, stock: Stock) -> Report {
    let s = Shape::of(&tool(t.tool.split('#').nth(1).unwrap()));
    let mut left = Columns::block(stock.min, stock.max, 0.2);
    follow(r, &s, &s, part, 0.012, Some(&mut left))
}

/// Each toolpath cuts nothing of the part, or says so, or cannot be made.
/// What is said of its leads and ramps does not count.
fn kept_or_told(g: &SetupGeometry, part: &Cloud, stock: Stock, all: &[Toolpath]) {
    let mut bad = Vec::new();
    for t in all {
        let Ok(r) = try_run_with(g, t, stock, None) else {
            continue;
        };
        let told = codes(&r).iter().any(|c| !c.starts_with("cam.linking."));
        if let Some(w) = report(&r, t, part, stock).deepest()
            && !told
        {
            bad.push(format!("{}: {w:?}", t.kind().as_str()));
        }
    }
    assert!(
        bad.is_empty(),
        "in the part, and nothing is said:\n{}",
        bad.join("\n")
    );
}

/// No rapid of the toolpaths goes through the stock.
fn rapids_clear(g: &SetupGeometry, part: &Cloud, stock: Stock, all: &[Toolpath]) {
    let mut bad = Vec::new();
    for t in all {
        let Ok(r) = try_run_with(g, t, stock, None) else {
            continue;
        };
        if let Some(w) = report(&r, t, part, stock).rapid.filter(|w| w.deep > 0.02) {
            bad.push(format!("{}: {w:?}", t.kind().as_str()));
        }
    }
    assert!(bad.is_empty(), "rapids in the stock:\n{}", bad.join("\n"));
}

fn block() -> Stock {
    Stock::new([0.0; 3], [60.0, 40.0, 20.0])
}

/// A block with two pockets, 5 mm and 12 mm deep. The faces of the walls and
/// of the floor of each.
fn two_pockets() -> (SetupGeometry, Cloud, [(Vec<u32>, u32); 2]) {
    let mut p = Part::new();
    let outer = Profile::rect(0.0, 0.0, 60.0, 40.0);
    let a = Profile::rounded_rect(5.0, 5.0, 25.0, 35.0, 4.0);
    let b = Profile::rounded_rect(35.0, 5.0, 55.0, 35.0, 4.0);
    p.walls(&outer, 0.0, 20.0, true);
    p.cap(&outer, &[], 0.0, false);
    p.cap(&outer, &[a.clone(), b.clone()], 20.0, true);
    let wa = p.walls(&a, 15.0, 20.0, false);
    let fa = p.cap(&a, &[], 15.0, true);
    let wb = p.walls(&b, 8.0, 20.0, false);
    let fb = p.cap(&b, &[], 8.0, true);
    for i in 0..20 {
        for j in 0..30 {
            let (x, y) = (5.5 + f64::from(i), 5.5 + f64::from(j));
            p.points.extend([[x, y, 15.0], [x + 30.0, y, 8.0]]);
        }
    }
    let (g, c) = p.done();
    (g, c, [(wa, fa), (wb, fb)])
}

#[test]
#[ignore = "#169"]
fn pocket_2d_of_two_floors_keeps_to_each() {
    let (g, c, [(_, a), (_, b)]) = two_pockets();
    let all = ["pocket_2d", "optimised_load_2d"].map(|kind| {
        let load = if kind == "pocket_2d" {
            ""
        } else {
            "optimal_load = 1.5\n"
        };
        tp(
            kind,
            "f6",
            &format!("{}[passes]\nstep_down = 5\n{load}", picks(&[a, b])),
        )
    });
    kept_or_told(&g, &c, block(), &all);
}

#[test]
#[ignore = "#169"]
fn contour_2d_of_two_pockets_keeps_to_each_floor() {
    let (g, c, [(a, _), (b, _)]) = two_pockets();
    let all: Vec<u32> = a.into_iter().chain(b).collect();
    let t = tp(
        "contour_2d",
        "f6",
        &format!(
            "{}[passes]\nside = \"inside\"\nstep_down = 5\n",
            picks(&all)
        ),
    );
    kept_or_told(&g, &c, block(), &[t]);
}

#[test]
fn facing_down_to_a_picked_shelf_keeps_what_is_higher() {
    let (g, c, [(_, a), _]) = two_pockets();
    let t = tp(
        "face",
        "f6",
        &format!("{}[passes]\nstep_down = 5\n", picks(&[a])),
    );
    let stock = Stock::new([0.0; 3], [60.0, 40.0, 22.0]).model(0.0, 20.0);
    kept_or_told(&g, &c, stock, &[t]);
}

/// A plate with a low and a high boss, 4 mm apart.
#[test]
#[ignore = "#171"]
fn contour_2d_round_a_boss_keeps_off_the_next_one() {
    let mut p = Part::new();
    let outer = Profile::rect(0.0, 0.0, 60.0, 40.0);
    let a = Profile::rect(10.0, 10.0, 28.0, 30.0);
    let b = Profile::rect(32.0, 10.0, 50.0, 30.0);
    p.walls(&outer, 0.0, 5.0, true);
    p.cap(&outer, &[], 0.0, false);
    p.cap(&outer, &[a.clone(), b.clone()], 5.0, true);
    let wa = p.walls(&a, 5.0, 12.0, true);
    p.cap(&a, &[], 12.0, true);
    p.walls(&b, 5.0, 20.0, true);
    p.cap(&b, &[], 20.0, true);
    let (g, c) = p.done();
    let t = tp(
        "contour_2d",
        "f6",
        &format!("{}[passes]\nstep_down = 5\n", picks(&wa)),
    );
    kept_or_told(&g, &c, block(), &[t]);
}

/// A block with a T-slot: the floor goes under the lips.
fn t_slot() -> (SetupGeometry, Cloud, Vec<u32>, u32) {
    let mut p = Part::new();
    let outer = Profile::rect(0.0, 0.0, 60.0, 40.0);
    let neck = Profile::rect(24.0, 10.0, 36.0, 30.0);
    let wide = Profile::rect(15.0, 5.0, 45.0, 35.0);
    p.walls(&outer, 0.0, 20.0, true);
    p.cap(&outer, &[], 0.0, false);
    p.cap(&outer, std::slice::from_ref(&neck), 20.0, true);
    p.walls(&neck, 12.0, 20.0, false);
    p.cap(&wide, std::slice::from_ref(&neck), 12.0, false);
    let walls = p.walls(&wide, 5.0, 12.0, false);
    let floor = p.cap(&wide, &[], 5.0, true);
    let (g, c) = p.done();
    (g, c, walls, floor)
}

#[test]
#[ignore = "#171"]
fn pocket_2d_keeps_off_what_hangs_over_its_floor() {
    let (g, c, walls, floor) = t_slot();
    let all = [
        ("pocket_2d", vec![floor], ""),
        ("optimised_load_2d", vec![floor], "optimal_load = 1.5\n"),
        ("contour_2d", walls, "side = \"inside\"\n"),
    ]
    .map(|(kind, picked, own)| {
        tp(
            kind,
            "f6",
            &format!("{}[passes]\nstep_down = 5\n{own}", picks(&picked)),
        )
    });
    kept_or_told(&g, &c, block(), &all);
}

/// A block with round holes: one from below that is closed at the top, one
/// with a narrow neck, and one with a pin in it.
fn holes() -> (SetupGeometry, Cloud, [Vec<u32>; 3]) {
    let mut p = Part::new();
    let outer = Profile::rect(0.0, 0.0, 60.0, 40.0);
    let below = Profile::circle(12.0, 20.0, 2.5);
    let (neck, wide) = (
        Profile::circle(30.0, 20.0, 1.5),
        Profile::circle(30.0, 20.0, 5.0),
    );
    let (ring, pin) = (
        Profile::circle(48.0, 20.0, 6.0),
        Profile::circle(48.0, 20.0, 1.0),
    );
    p.walls(&outer, 0.0, 20.0, true);
    p.cap(&outer, &[below.clone(), wide.clone()], 0.0, false);
    p.cap(&outer, &[neck.clone(), ring.clone()], 20.0, true);
    let a = p.walls(&below, 0.0, 10.0, false);
    p.cap(&below, &[], 10.0, false);
    p.walls(&neck, 10.0, 20.0, false);
    p.cap(&wide, std::slice::from_ref(&neck), 10.0, false);
    let b = p.walls(&wide, 0.0, 10.0, false);
    let c = p.walls(&ring, 8.0, 20.0, false);
    p.cap(&ring, std::slice::from_ref(&pin), 8.0, true);
    p.walls(&pin, 8.0, 20.0, true);
    p.cap(&pin, &[], 20.0, true);
    for x in -10..=10 {
        for y in -10..=10 {
            let (x, y) = (12.0 + 0.2 * f64::from(x), 20.0 + 0.2 * f64::from(y));
            p.points.push([x, y, 20.0]);
        }
    }
    let (g, cloud) = p.done();
    (g, cloud, [a, b, c])
}

#[test]
#[ignore = "#173"]
fn drill_keeps_off_a_hole_that_is_closed_above() {
    let (g, c, [a, ..]) = holes();
    let t = tp("drill", "d5", &picks(&a));
    kept_or_told(&g, &c, block(), &[t]);
}

#[test]
#[ignore = "#173"]
fn drill_by_diameter_leaves_out_a_hole_that_is_closed_above() {
    let (g, c, _) = holes();
    let t = tp(
        "drill",
        "d5",
        "[geometry]\nhole_diameter = { min = 4.9, max = 5.1 }\n",
    );
    kept_or_told(&g, &c, block(), &[t]);
}

#[test]
#[ignore = "#173"]
fn bore_keeps_off_the_neck_and_the_pin() {
    let (g, c, [_, b, d]) = holes();
    let all = [b, d].map(|w| tp("bore", "f6", &format!("{}[passes]\npitch = 1\n", picks(&w))));
    kept_or_told(&g, &c, block(), &all);
}

/// A pocket with corners of radius 2.5 and a square island 3 mm from its
/// sides: a drill of 5 mm in a corner meets the island.
#[test]
#[ignore = "#184"]
fn the_round_corners_of_a_pocket_are_not_holes_to_drill() {
    let mut p = Part::new();
    let outer = Profile::rect(0.0, 0.0, 60.0, 40.0);
    let pocket = Profile::rounded_rect(5.0, 5.0, 35.0, 35.0, 2.5);
    let island = Profile::rect(8.0, 8.0, 32.0, 32.0);
    p.walls(&outer, 0.0, 20.0, true);
    p.cap(&outer, &[], 0.0, false);
    p.cap(&outer, std::slice::from_ref(&pocket), 20.0, true);
    p.walls(&pocket, 8.0, 20.0, false);
    p.cap(&pocket, std::slice::from_ref(&island), 8.0, true);
    p.walls(&island, 8.0, 20.0, true);
    p.cap(&island, &[], 20.0, true);
    let (g, c) = p.done();
    let t = tp(
        "drill",
        "d5",
        "[geometry]\nhole_diameter = { min = 4.9, max = 5.1 }\n",
    );
    kept_or_told(&g, &c, block(), &[t]);
}

/// The chamfer of a low edge beside a high wall.
#[test]
#[ignore = "#171"]
fn chamfer_2d_keeps_its_flank_off_a_high_wall() {
    let mut p = Part::new();
    let outer = Profile::rect(0.0, 0.0, 60.0, 40.0);
    let a = Profile::rect(10.0, 10.0, 28.0, 30.0);
    let b = Profile::rect(31.0, 10.0, 50.0, 30.0);
    p.walls(&outer, 0.0, 5.0, true);
    p.cap(&outer, &[], 0.0, false);
    p.cap(&outer, &[a.clone(), b.clone()], 5.0, true);
    p.w.walls(&a, 5.0, 12.0, true);
    p.faces += 4;
    let wa: Vec<u32> = (p.faces - 4..p.faces).collect();
    p.cap(&a, &[], 12.0, true);
    p.walls(&b, 5.0, 20.0, true);
    p.cap(&b, &[], 20.0, true);
    let (g, c) = p.done();
    let t = tp(
        "chamfer_2d",
        "v90",
        &format!("{}[passes]\nchamfer_width = 1\n", picks(&wa)),
    );
    kept_or_told(&g, &c, block(), &[t]);
}

/// Steep ramps along the profile, whose levels are close to each other.
#[test]
#[ignore = "#175"]
fn a_steep_profile_ramp_down_a_small_step_does_not_stop_the_program() {
    let (g, c, [(a, _), _]) = two_pockets();
    let t = tp(
        "contour_2d",
        "f6",
        &format!(
            "{}[passes]\nside = \"inside\"\nstep_down = 0.5\n[linking]\n\
             ramp = {{ kind = \"profile\", angle_deg = 80 }}\n",
            picks(&a)
        ),
    );
    kept_or_told(&g, &c, block(), &[t]);
}

/// Heights typed below the stock: the rapids between two holes, two pockets.
#[test]
#[ignore = "#177"]
fn a_retract_height_below_the_stock_top_is_not_taken() {
    let (g, c, [(_, a), (_, b)]) = two_pockets();
    let h = "[heights]\ntop = { ref = \"stock_top\", offset = -8 }\n\
             feed = { ref = \"stock_top\", offset = -7 }\n\
             retract = { ref = \"stock_top\", offset = -6 }\n";
    let all = ["full", "minimum", "stay_down"].map(|policy| {
        let own = format!("[passes]\nstep_down = 5\n[linking]\nretract = \"{policy}\"\n");
        tp("pocket_2d", "f6", &format!("{}{h}{own}", picks(&[a, b])))
    });
    rapids_clear(&g, &c, block(), &all);
}

#[test]
#[ignore = "#177"]
fn drill_goes_from_hole_to_hole_over_the_stock() {
    let mut p = Part::new();
    let outer = Profile::rect(0.0, 0.0, 60.0, 40.0);
    let (a, b) = (
        Profile::circle(12.0, 20.0, 2.5),
        Profile::circle(48.0, 20.0, 2.5),
    );
    p.walls(&outer, 0.0, 20.0, true);
    p.cap(&outer, &[a.clone(), b.clone()], 0.0, false);
    p.cap(&outer, &[a.clone(), b.clone()], 20.0, true);
    let mut w = p.walls(&a, 0.0, 20.0, false);
    w.extend(p.walls(&b, 0.0, 20.0, false));
    let (g, c) = p.done();
    let t = tp(
        "drill",
        "d5",
        &format!(
            "{}[heights]\ntop = {{ ref = \"stock_top\", offset = -8 }}\n\
             feed = {{ ref = \"stock_top\", offset = -7 }}\n\
             retract = {{ ref = \"stock_top\", offset = -6 }}\n",
            picks(&w)
        ),
    );
    rapids_clear(&g, &c, block(), &[t]);
}

/// Along the inside of a narrow outline, with leads that are longer than the
/// room to the other side. The outline is a drawing, not in the model.
#[test]
#[ignore = "#187"]
fn the_leads_of_trace_keep_off_the_curve_beside_it() {
    let (x0, y0, x1, y1) = (10.0, 5.0, 20.0, 35.0);
    let line = [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]];
    let g = wire(&line.map(|p| [p[0], p[1], 20.0]));
    let p = Profile::rect(x0, y0, x1, y1);
    let mut points = Vec::new();
    for q in round(&p, 0.05) {
        points.extend([[q[0], q[1], 14.0], [q[0], q[1], 20.0]]);
    }
    let all = ["linear", "arc"].map(|kind| {
        tp(
            "trace",
            "f6",
            &format!(
                "[geometry]\ndrive_curves = [{{ body = \"b-w\" }}]\n\
                 [heights]\nbottom = {{ ref = \"stock_top\", offset = -6 }}\n\
                 [passes]\nside_offset = -3\nstep_down = 6\n[linking]\n\
                 lead_in = {{ kind = \"{kind}\", radius = 6, length = 6 }}\n"
            ),
        )
    });
    kept_or_told(&g, &Cloud::new(&points), block(), &all);
}

/// Passes along the top of a round bar that lies along X.
#[test]
#[ignore = "#188"]
fn finishing_goes_over_the_top_of_a_lying_round_bar() {
    let mut bad = Vec::new();
    for i in 0..60 {
        let r = 3.0 + 0.25 * f64::from(i);
        let steps = [To::Line(r, 0.0), To::Line(r, 30.0), To::Line(0.0, 30.0)];
        let k = lying(&turned_body([0.0; 2], 0.0, &steps, 1.0));
        for turn in 0..12 {
            let k = k.moved([1.0, 0.0, 0.0], 30.0 * f64::from(turn));
            let s = Stock::new([0.0; 3], [30.0, 2.0 * r, 2.0 * r]);
            let t = tp(
                "parallel",
                "b6",
                &format!("[passes]\nstepover = {}\npass_angle_deg = 0\n", r / 6.0),
            );
            let res = try_run_with(&k.geometry, &t, s, None).unwrap();
            // Over the axis the tip is at the top of the bar.
            for m in res.result.segments() {
                let Some(p) = m.end().map(|e| e.xyz) else {
                    continue;
                };
                if (p.y() - r).abs() < 0.01
                    && (3.0..27.0).contains(&p.x())
                    && p.z() < 2.0 * r - 0.02
                {
                    bad.push(format!(
                        "radius {r} turned {}: {:?}, {:?}",
                        30 * turn,
                        p,
                        codes(&res)
                    ));
                    break;
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}:\n{}", bad.len(), bad.join("\n"));
}
