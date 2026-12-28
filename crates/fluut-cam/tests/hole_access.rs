// SPDX-License-Identifier: MIT OR Apache-2.0

//! What counts as a hole for `drill` and `bore`, and whether the tool gets
//! into it from above (#173, #184).

mod support;

use fluut_cam::Generated;
use fluut_cam::geometry::{SetupGeometry, face_id};
use fluut_model::project::Toolpath;
use fluut_path::Segment;
use support::cam::{Stock, codes, load, named, run, run_err, tp, try_run_with};
use support::step::{Kind, Profile, Writer};

fn stock() -> Stock {
    Stock::new([0.0; 3], [60.0, 40.0, 20.0])
}

/// A block of 60 × 40 × 20 mm to make holes in.
struct Block {
    w: Writer,
    top: Vec<Profile>,
    bottom: Vec<Profile>,
    faces: u32,
}

impl Block {
    fn new() -> Block {
        let mut w = Writer::new([0.0; 3]);
        w.walls(&Profile::rect(0.0, 0.0, 60.0, 40.0), 0.0, 20.0, true);
        Block {
            w,
            top: Vec::new(),
            bottom: Vec::new(),
            faces: 4,
        }
    }

    fn walls(&mut self, p: &Profile, z0: f64, z1: f64, outward: bool) -> Vec<u32> {
        self.w.walls(p, z0, z1, outward);
        let from = self.faces;
        self.faces += p.pts.len() as u32;
        (from..self.faces).collect()
    }

    fn cap(&mut self, outer: &Profile, holes: &[Profile], z: f64, up: bool) {
        self.w.cap(outer, holes, z, up);
        self.faces += 1;
    }

    fn done(mut self) -> SetupGeometry {
        let outer = Profile::rect(0.0, 0.0, 60.0, 40.0);
        let (top, bottom) = (self.top.clone(), self.bottom.clone());
        self.cap(&outer, &bottom, 0.0, false);
        self.cap(&outer, &top, 20.0, true);
        let mut g = load(&self.w.finish("part"));
        g.bodies[0].id = "b-1".into();
        g
    }
}

fn picks(faces: &[u32]) -> String {
    let list: Vec<String> = (faces.iter())
        .map(|&f| format!("{{ face = \"{}\" }}", face_id("b-1", f)))
        .collect();
    format!("[geometry]\ndrive_faces = [{}]\n", list.join(", "))
}

const ANY: &str = "[geometry]\nhole_diameter = { min = 1, max = 30 }\n";

fn drill(geometry: &str) -> Toolpath {
    tp("drill", "d5", geometry)
}

fn bore(geometry: &str) -> Toolpath {
    tp("bore", "f6", &format!("{geometry}[passes]\npitch = 1\n"))
}

/// `[x, y, lowest Z]` of every drilled hole.
fn drilled(r: &Generated) -> Vec<[f64; 3]> {
    (r.result.segments())
        .filter_map(|s| match s {
            Segment::Cycle { at, cycle, .. } => Some([at.xyz.x(), at.xyz.y(), cycle.depth_z]),
            _ => None,
        })
        .collect()
}

/// The centre and the lowest Z of every bored hole.
fn bored(r: &Generated) -> Vec<[f64; 3]> {
    let mut out: Vec<[f64; 3]> = Vec::new();
    for s in r.result.segments() {
        let Segment::Helix { centre, .. } = s else {
            continue;
        };
        let z = s.end().unwrap().xyz.z();
        let near = |o: &&mut [f64; 3]| libm::hypot(o[0] - centre.x(), o[1] - centre.y()) < 1e-6;
        match out.iter_mut().find(near) {
            Some(o) => o[2] = o[2].min(z),
            None => out.push([centre.x(), centre.y(), z]),
        }
    }
    out
}

/// The message of `t`, which must fail with `code` alone.
fn message(g: &SetupGeometry, t: &Toolpath, code: &str) -> String {
    use fluut_cam::{StrategyInput, calculate};
    assert_eq!(run_err(g, t, stock()), [code]);
    let tool = support::cam::tool(t.tool.split('#').nth(1).unwrap());
    let input = StrategyInput {
        toolpath: t,
        geometry: g,
        tool: &tool,
        material: Some("MDF"),
        setup_kind: fluut_model::project::SetupKind::ThreeAxis,
        env: stock().env(),
        stock: Some(stock().aabb()),
        to_work: fluut_geom::Affine::identity(),
        machine: None,
        post: None,
        in_process: None,
        flat_of: None,
        inlay: None,
        rotary: None,
        monitor: None,
    };
    let e = calculate(&input).unwrap_err();
    e.diagnostics()[0].message.clone()
}

#[test]
fn a_hole_in_the_floor_of_a_pocket_is_open() {
    // A hole of 10 mm, and one of 5 mm, in the floor of one round pocket.
    let mut b = Block::new();
    let pocket = Profile::rect(5.0, 5.0, 55.0, 35.0);
    let (five, ten) = (
        Profile::circle(15.0, 20.0, 2.5),
        Profile::circle(40.0, 20.0, 5.0),
    );
    b.top = vec![pocket.clone()];
    b.bottom = vec![five.clone(), ten.clone()];
    b.walls(&pocket, 12.0, 20.0, false);
    b.cap(&pocket, &[five.clone(), ten.clone()], 12.0, true);
    let a = b.walls(&five, 0.0, 12.0, false);
    let c = b.walls(&ten, 0.0, 12.0, false);
    let g = b.done();
    for geometry in [
        picks(&a),
        "[geometry]\nhole_diameter = { max = 5.1 }\n".into(),
    ] {
        let r = run(&g, &drill(&geometry), stock());
        assert!(codes(&r).is_empty(), "{:?}", codes(&r));
        assert_eq!(drilled(&r), [[15.0, 20.0, 0.0]]);
    }
    for geometry in [
        picks(&c),
        "[geometry]\nhole_diameter = { min = 9.9 }\n".into(),
    ] {
        let r = run(&g, &bore(&geometry), stock());
        assert!(codes(&r).is_empty(), "{:?}", codes(&r));
        assert_eq!(bored(&r), [[40.0, 20.0, 0.0]]);
    }
}

/// Two blind holes on one axis, 5 mm deep from each side.
fn from_both_sides(r: f64) -> (SetupGeometry, [Vec<u32>; 2]) {
    let mut b = Block::new();
    let hole = Profile::circle(20.0, 20.0, r);
    b.top = vec![hole.clone()];
    b.bottom = vec![hole.clone()];
    let up = b.walls(&hole, 15.0, 20.0, false);
    b.cap(&hole, &[], 15.0, true);
    let low = b.walls(&hole, 0.0, 5.0, false);
    b.cap(&hole, &[], 5.0, false);
    (b.done(), [up, low])
}

#[test]
fn of_two_holes_on_one_axis_the_range_takes_the_open_one() {
    let (g, [up, low]) = from_both_sides(2.5);
    let r = run(&g, &drill(ANY), stock());
    assert_eq!(codes(&r), ["cam.drill.left_out"]);
    assert!(named(&r, [20.0, 20.0], 1e-6), "{:?}", r.diagnostics);
    assert_eq!(drilled(&r), [[20.0, 20.0, 15.0]]);
    let both: Vec<u32> = up.iter().chain(&low).copied().collect();
    for faces in [&low, &both] {
        let m = message(&g, &drill(&picks(faces)), "cam.drill.blocked");
        assert!(m.contains("(20.000, 20.000, "), "{m}");
    }
    assert_eq!(drilled(&run(&g, &drill(&picks(&up)), stock())).len(), 1);

    let (g, [up, low]) = from_both_sides(5.0);
    let r = run(&g, &bore(ANY), stock());
    assert_eq!(codes(&r), ["cam.bore.left_out"]);
    assert!(named(&r, [20.0, 20.0], 3.0), "{:?}", r.diagnostics);
    assert_eq!(bored(&r), [[20.0, 20.0, 15.0]]);
    message(&g, &bore(&picks(&low)), "cam.bore.blocked");
    assert_eq!(bored(&run(&g, &bore(&picks(&up)), stock())).len(), 1);
}

#[test]
fn a_bore_goes_round_a_pin_that_it_does_not_reach() {
    // A ring of 24 mm with a pin of 6 mm: the tool of 6 mm goes round 9 mm
    // from the centre and stays 3 mm from the pin.
    let mut b = Block::new();
    let (ring, pin) = (
        Profile::circle(30.0, 20.0, 12.0),
        Profile::circle(30.0, 20.0, 3.0),
    );
    b.top = vec![ring.clone()];
    let walls = b.walls(&ring, 8.0, 20.0, false);
    b.cap(&ring, std::slice::from_ref(&pin), 8.0, true);
    b.walls(&pin, 8.0, 20.0, true);
    b.cap(&pin, &[], 20.0, true);
    let g = b.done();
    let r = run(&g, &bore(&picks(&walls)), stock());
    assert_eq!(bored(&r), [[30.0, 20.0, 8.0]]);
    assert!(!codes(&r).contains(&"cam.bore.blocked".into()));
}

fn first_arc(p: &Profile) -> usize {
    (p.kinds.iter())
        .position(|k| matches!(k, Kind::Arc { .. }))
        .unwrap()
}

/// A pocket with corners of 4 mm and a slot of 10 mm with round ends. The
/// faces of the corners and of the ends.
fn corners() -> (SetupGeometry, [u32; 2]) {
    let mut b = Block::new();
    let pocket = Profile::rounded_rect(5.0, 5.0, 30.0, 35.0, 4.0);
    // Wider than long by a hair, for a straight part between the ends.
    let slot = Profile::rounded_rect(40.0, 5.0, 50.0, 35.0, 5.0 - 1e-3);
    b.top = vec![pocket.clone(), slot.clone()];
    let a = b.walls(&pocket, 8.0, 20.0, false);
    let a = a[first_arc(&pocket)];
    b.cap(&pocket, &[], 8.0, true);
    let c = b.walls(&slot, 8.0, 20.0, false);
    let c = c[first_arc(&slot)];
    b.cap(&slot, &[], 8.0, true);
    (b.done(), [a, c])
}

#[test]
fn round_corners_are_not_holes() {
    let (g, faces) = corners();
    for (kind, t) in [("drill", drill as fn(&str) -> Toolpath), ("bore", bore)] {
        // The range finds nothing, and says no more than that.
        assert_eq!(
            run_err(&g, &t(ANY), stock()),
            ["cam.geometry.drive.empty"],
            "{kind}"
        );
        for f in faces {
            let m = try_run_with(&g, &t(&picks(&[f])), stock(), None).unwrap_err();
            assert!(m.contains(&format!("cam.{kind}.corner")), "{kind}: {m:?}");
        }
    }
}

#[test]
fn one_half_of_a_hole_stands_for_it() {
    let (g, [up, _]) = from_both_sides(2.5);
    assert_eq!(up.len(), 2, "a round wall in two faces");
    for f in up {
        assert_eq!(drilled(&run(&g, &drill(&picks(&[f])), stock())).len(), 1);
    }
}

/// A boss of the same faces as a rounded outer corner of a block.
#[test]
fn a_rounded_outer_corner_is_not_a_boss() {
    let mut b = Block::new();
    let boss = Profile::rounded_rect(15.0, 10.0, 45.0, 30.0, 6.0);
    let round = Profile::circle(6.0, 6.0, 4.0);
    let around = Profile::rect(1.0, 1.0, 59.0, 39.0);
    b.top = vec![around.clone()];
    b.walls(&around, 10.0, 20.0, false);
    b.cap(&around, &[boss.clone(), round.clone()], 10.0, true);
    let w = b.walls(&boss, 10.0, 20.0, true);
    b.cap(&boss, &[], 20.0, true);
    let c = b.walls(&round, 10.0, 20.0, true);
    b.cap(&round, &[], 20.0, true);
    let g = b.done();
    let corner = w[first_arc(&boss)];
    let e = run_err(&g, &bore(&picks(&[corner])), stock());
    assert!(e.contains(&"cam.bore.corner".into()), "{e:?}");
    assert_eq!(bored(&run(&g, &bore(&picks(&c)), stock())).len(), 1);
}
