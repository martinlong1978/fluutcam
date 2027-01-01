// SPDX-License-Identifier: MIT OR Apache-2.0

//! Leads keep out of the part (#132): every type that takes leads, beside
//! walls, in corners, in narrow pockets, under a lip, beside faces with
//! other stock to leave and in rest machining. How far the tool is inside is
//! measured on the blocks and turned profiles the parts are made of, not
//! with the code that places the leads.

mod support;

use fluut_cam::Generated;
use fluut_cam::cutter::synth::Lcg;
use fluut_cam::geometry::face_id;
use fluut_cam::stock::LayeredStock;
use fluut_path::Motion;
use support::blocks::{Blocks, along};
use support::cam::{Stock, after, codes, end, moves, run, run_err, run_rest, start, tp, wire};
use support::finish;
use support::turned::{Turned, mushroom, round_lip, sloped_lip};

/// The machining tolerance, the most a lead may go into the part.
const TOL: f64 = 0.01;

/// Kinds and sizes of leads, in and out.
const LEADS: [(&str, &str); 6] = [
    ("arc 3", "{ kind = \"arc\", radius = 3 }"),
    ("arc 1 + 2", "{ kind = \"arc\", radius = 1, length = 2 }"),
    ("arc 8 + 5", "{ kind = \"arc\", radius = 8, length = 5 }"),
    ("linear 1", "{ kind = \"linear\", length = 1 }"),
    ("linear 3", "{ kind = \"linear\", length = 3 }"),
    ("linear 12", "{ kind = \"linear\", length = 12 }"),
];

/// A block 70 × 50 × 20 with a pocket to Z 5 that has a wide part, a slot
/// 8 mm wide off it and an island; the walls overlap at the corners.
fn room() -> Blocks {
    Blocks(vec![
        ([0.0, 0.0, 0.0], [70.0, 50.0, 5.0]),
        ([0.0, 0.0, 0.0], [70.0, 6.0, 20.0]),
        ([0.0, 44.0, 0.0], [70.0, 50.0, 20.0]),
        ([0.0, 0.0, 0.0], [6.0, 50.0, 20.0]),
        ([64.0, 0.0, 0.0], [70.0, 50.0, 20.0]),
        // Above and below the slot, Y 21 to 29.
        ([44.0, 0.0, 0.0], [70.0, 21.0, 20.0]),
        ([44.0, 29.0, 0.0], [70.0, 50.0, 20.0]),
        // The island.
        ([18.0, 20.0, 0.0], [26.0, 32.0, 20.0]),
    ])
}

fn room_stock() -> Stock {
    Stock::new([0.0, 0.0, 0.0], [70.0, 50.0, 20.0])
}

/// The linking table with one lead in and out.
fn linking(lead: &str, more: &str) -> String {
    format!("[linking]\nlead_in = {lead}\nlead_out = {lead}\n{more}")
}

fn leads(r: &Generated) -> usize {
    moves(r, Motion::LeadIn).len() + moves(r, Motion::LeadOut).len()
}

#[test]
fn bore_of_a_hole_with_a_pin() {
    // A Ø20 hole with a Ø4 pin in the middle, where the half circles of the
    // leads start and end.
    use support::step::{Profile, Writer};
    let mut w = Writer::new([0.0; 3]);
    let block = Profile::rect(-20.0, -20.0, 20.0, 20.0);
    let hole = Profile::circle(0.0, 0.0, 10.0);
    let pin = Profile::circle(0.0, 0.0, 2.0);
    w.walls(&block, 0.0, 12.0, true);
    w.walls(&hole, 2.0, 12.0, false);
    w.walls(&pin, 2.0, 12.0, true);
    w.cap(&block, &[], 0.0, false);
    w.cap(&block, std::slice::from_ref(&hole), 12.0, true);
    w.cap(&hole, std::slice::from_ref(&pin), 2.0, true);
    w.cap(&pin, &[], 12.0, true);
    let g = support::cam::load(&w.finish("pin"));
    let f = support::finish::faces_where(
        &g,
        |s| matches!(s, fluut_geom::Surface::Cylinder { r, .. } if *r == 10.0),
    );
    let faces: Vec<String> = f.iter().map(|f| format!("{{ face = \"{f}\" }}")).collect();
    let t = tp(
        "bore",
        "f6",
        &format!("[geometry]\ndrive_faces = [{}]\n", faces.join(", ")),
    );
    let r = run(&g, &t, Stock::new([-20.0, -20.0, 0.0], [20.0, 20.0, 12.0]));
    let mut deep = f64::NEG_INFINITY;
    along(&r, |p, _| {
        if p.z() < 12.0 - support::blocks::CLEAR {
            deep = deep.max(5.0 - libm::hypot(p.x(), p.y()));
        }
    });
    report(vec![("pin".into(), deep, None)]);
    assert!(codes(&r).contains(&"cam.linking.lead.dropped".into()));
}

/// A case for [`report`]: its name and how deep the tool goes.
type Case = (String, f64, Option<Motion>);

/// Fails with the list of the cases deeper than [`TOL`].
fn report(cases: Vec<Case>) {
    let bad: Vec<String> = cases
        .iter()
        .filter(|c| c.1 > TOL)
        .map(|(n, d, m)| format!("{n}: {d:.3} mm into the part ({m:?})"))
        .collect();
    assert!(
        bad.is_empty(),
        "{} of {} cases:\n{}",
        bad.len(),
        cases.len(),
        bad.join("\n")
    );
}

/// The passes tables of the two 3-D roughing types.
fn rough_passes(kind: &str) -> Vec<&'static str> {
    match kind {
        "pocket_3d" => vec![
            "pattern = \"offset\"\n",
            "pattern = \"offset\"\noffset_order = \"outside_in\"\ndirection = \"conventional\"\n",
            "pattern = \"raster\"\npass_angle_deg = 30\n",
        ],
        _ => vec![
            "optimal_load = 1.8\n",
            "optimal_load = 1.8\ndirection = \"conventional\"\n",
        ],
    }
}

fn roughing(kind: &str, stl: f64) {
    let part = room();
    let g = part.geometry();
    let mut cases = Vec::new();
    for (name, lead) in LEADS {
        for passes in rough_passes(kind) {
            for ramp in ["helix", "plunge"] {
                let t = tp(
                    kind,
                    "f6",
                    &format!(
                        "[passes]\nstep_down = 8\nstock_to_leave = {stl}\n{passes}{}",
                        linking(lead, &format!("ramp = {{ kind = \"{ramp}\" }}\n"))
                    ),
                );
                let r = run(&g, &t, room_stock());
                let (deep, m) = part.deepest(&r, 3.0 + stl);
                cases.push((format!("{kind} {name} {ramp} {passes:?}"), deep, m));
                assert!(leads(&r) > 0, "{kind} {name}: every lead is left out");
            }
        }
    }
    report(cases);
}

#[test]
fn pocket_3d_beside_walls() {
    roughing("pocket_3d", 0.0);
}

#[test]
fn pocket_3d_beside_walls_with_stock_to_leave() {
    roughing("pocket_3d", 0.5);
}

#[test]
fn optimised_load_3d_beside_walls() {
    roughing("optimised_load_3d", 0.0);
}

/// How far a tool of radius `r` goes into a turned part along `res`.
fn into_turned(part: &Turned, res: &Generated, r: f64) -> (f64, Option<Motion>) {
    let mut worst = (f64::NEG_INFINITY, None);
    along(res, |p, m| {
        let need = part.reach_above(p.z() + support::blocks::CLEAR);
        let deep = need + r - libm::hypot(p.x(), p.y());
        if need > 0.0 && deep > worst.0 {
            worst = (deep, Some(m));
        }
    });
    worst
}

#[test]
fn roughing_under_a_lip() {
    let stock = Stock::new([-18.0, -18.0, 0.0], [18.0, 18.0, 20.0]);
    let mut cases = Vec::new();
    for (name, part) in [
        ("mushroom", mushroom()),
        ("sloped lip", sloped_lip()),
        ("round lip", round_lip()),
    ] {
        for (kind, passes) in [
            ("pocket_3d", ""),
            (
                "optimised_load_3d",
                "optimal_load = 2.4\nstock_to_leave = 0.5\n",
            ),
        ] {
            for (lead_name, lead) in LEADS {
                if kind == "optimised_load_3d" && !lead_name.ends_with('3') {
                    continue;
                }
                let t = tp(
                    kind,
                    "f6",
                    &format!("[passes]\nstep_down = 5\n{passes}{}", linking(lead, "")),
                );
                let r = run(&part.geometry, &t, stock);
                let r_need = if kind == "pocket_3d" { 3.0 } else { 3.5 };
                let (deep, m) = into_turned(&part, &r, r_need);
                cases.push((format!("{name} {kind} {lead_name}"), deep, m));
            }
        }
    }
    report(cases);
}

#[test]
fn roughing_beside_a_check_face() {
    // The island is a check face: nothing is left on it, 1 mm elsewhere.
    let part = room();
    let g = part.geometry();
    let walls: Vec<String> = (0..7).map(|i| format!("{{ body = \"b-{i}\" }}")).collect();
    let mut cases = Vec::new();
    for (name, lead) in LEADS {
        let t = tp(
            "pocket_3d",
            "f6",
            &format!(
                "[geometry]\ndrive_faces = [{}]\ncheck_faces = [{{ body = \"b-7\" }}]\n\
                 [heights]\ntop = {{ ref = \"stock_top\" }}\n\
                 [passes]\nstep_down = 8\nstock_to_leave = 1\n{}",
                walls.join(", "),
                linking(lead, "")
            ),
        );
        let r = run(&g, &t, room_stock());
        let (deep, m) = Blocks(part.0[..7].to_vec()).deepest(&r, 4.0);
        cases.push((format!("walls, {name}"), deep, m));
        let (deep, m) = Blocks(part.0[7..].to_vec()).deepest(&r, 3.0);
        cases.push((format!("check face, {name}"), deep, m));
    }
    report(cases);
}

#[test]
fn rest_roughing_with_leads() {
    // A 20 mm tool leaves the corners and the slot to the 6 mm tool.
    let part = room();
    let g = part.geometry();
    let full = LayeredStock::planar(&room_stock().aabb());
    let first = run(
        &g,
        &tp("pocket_3d", "f20", "[passes]\nstep_down = 8\n"),
        room_stock(),
    );
    let left = after(&full, &first, "f20");
    let mut cases = Vec::new();
    for (kind, passes) in [
        ("pocket_3d", ""),
        ("optimised_load_3d", "optimal_load = 1.8\n"),
    ] {
        for (name, lead) in LEADS {
            let t = tp(
                kind,
                "f6",
                &format!(
                    "[geometry]\nrest_from = \"previous\"\n[passes]\nstep_down = 8\n{passes}{}",
                    linking(lead, "")
                ),
            );
            let r = run_rest(&g, &t, room_stock(), &left);
            let (deep, m) = part.deepest(&r, 3.0);
            cases.push((format!("{kind} {name}"), deep, m));
        }
    }
    report(cases);
}

/// The faces of block `i`, as a selection.
fn sides(i: usize) -> String {
    // 2 to 5 are the upright faces (see `synth::cuboid`).
    let f: Vec<String> = (2..6)
        .map(|k| format!("{{ face = \"{}\" }}", face_id(&format!("b-{i}"), k)))
        .collect();
    f.join(", ")
}

#[test]
fn pockets_from_a_floor() {
    let part = Blocks(vec![
        ([0.0, 0.0, 0.0], [60.0, 6.0, 20.0]),
        ([0.0, 34.0, 0.0], [60.0, 40.0, 20.0]),
        ([0.0, 0.0, 0.0], [6.0, 40.0, 20.0]),
        ([54.0, 0.0, 0.0], [60.0, 40.0, 20.0]),
        // The floor fills the pocket exactly.
        ([6.0, 6.0, 0.0], [54.0, 34.0, 5.0]),
    ]);
    let g = part.geometry();
    let floor = face_id("b-4", 1);
    let stock = Stock::new([0.0, 0.0, 0.0], [60.0, 40.0, 20.0]);
    let mut cases = Vec::new();
    for (kind, passes) in [
        ("pocket_2d", "step_down = 8\n"),
        ("pocket_2d", "step_down = 8\npattern = \"raster\"\n"),
        ("optimised_load_2d", "step_down = 8\noptimal_load = 1.8\n"),
        ("horizontal", "stepover = 3\n"),
        ("horizontal", "stepover = 3\npattern = \"raster\"\n"),
    ] {
        for (name, lead) in LEADS {
            let t = tp(
                kind,
                "f6",
                &format!(
                    "[geometry]\ndrive_faces = [{{ face = \"{floor}\" }}]\n[passes]\n{passes}{}",
                    linking(lead, "")
                ),
            );
            let r = run(&g, &t, stock);
            let (deep, m) = part.deepest(&r, 3.0);
            cases.push((format!("{kind} {name} {passes:?}"), deep, m));
        }
    }
    report(cases);
}

/// Two bosses 9 mm apart on a base.
fn two_bosses() -> Blocks {
    Blocks(vec![
        ([-20.0, -20.0, 0.0], [70.0, 50.0, 4.0]),
        ([0.0, 0.0, 4.0], [20.0, 30.0, 16.0]),
        ([29.0, -10.0, 4.0], [50.0, 40.0, 16.0]),
    ])
}

fn bosses_stock() -> Stock {
    Stock::new([-20.0, -20.0, 0.0], [70.0, 50.0, 16.0])
}

/// Starts of the round of a boss: beside the other one, and at a corner.
const STARTS: [&str; 3] = ["[20, 15, 0]", "[20, 30, 0]", "[0, 0, 0]"];

#[test]
fn contour_2d_beside_another_boss() {
    let part = two_bosses();
    let g = part.geometry();
    let mut cases = Vec::new();
    for (name, lead) in LEADS {
        for from in STARTS {
            for (sel, what) in [
                (sides(1), "one boss"),
                (format!("{}, {}", sides(1), sides(2)), "both"),
            ] {
                for passes in ["", "direction = \"conventional\"\n"] {
                    let t = tp(
                        "contour_2d",
                        "f6",
                        &format!(
                            "[geometry]\ndrive_faces = [{sel}]\n\
                             [passes]\nstep_down = 20\nstart_points = [{from}]\n{passes}{}",
                            linking(lead, "")
                        ),
                    );
                    let r = run(&g, &t, bosses_stock());
                    let (deep, m) = part.deepest(&r, 3.0);
                    cases.push((format!("{what} from {from} {name} {passes}"), deep, m));
                }
            }
        }
    }
    report(cases);
}

#[test]
fn contour_2d_inside_a_small_pocket_with_default_leads() {
    // 10 × 14 mm, a 6 mm tool, and no linking table at all: the default is an
    // arc of 3 mm in and out.
    let part = Blocks(vec![
        ([-10.0, -10.0, 0.0], [0.0, 24.0, 10.0]),
        ([10.0, -10.0, 0.0], [20.0, 24.0, 10.0]),
        ([-10.0, -10.0, 0.0], [20.0, 0.0, 10.0]),
        ([-10.0, 14.0, 0.0], [20.0, 24.0, 10.0]),
        ([0.0, 0.0, 0.0], [10.0, 14.0, 2.0]),
    ]);
    let g = part.geometry();
    let stock = Stock::new([-10.0, -10.0, 0.0], [20.0, 24.0, 10.0]);
    let curves = format!("{{ face = \"{}\" }}", face_id("b-4", 1));
    let mut cases = Vec::new();
    for more in [
        "",
        "start_points = [[5, 0, 0]]\n",
        "start_points = [[0, 7, 0]]\n",
    ] {
        let t = tp(
            "contour_2d",
            "f6",
            &format!(
                "[geometry]\ndrive_curves = [{curves}]\n[passes]\nside = \"inside\"\n\
                 step_down = 20\n{more}"
            ),
        );
        let r = run(&g, &t, stock);
        let (deep, m) = part.deepest(&r, 3.0);
        cases.push((format!("default leads {more:?}"), deep, m));
    }
    report(cases);
}

#[test]
fn contour_2d_of_bare_curves_keeps_off_the_curves() {
    // No solid: a rectangle of lines, cut inside, with the default leads.
    let g = support::cam::wire(&[
        [0.0, 0.0, 10.0],
        [10.0, 0.0, 10.0],
        [10.0, 14.0, 10.0],
        [0.0, 14.0, 10.0],
        [0.0, 0.0, 10.0],
    ]);
    let walls = Blocks(vec![
        ([-90.0, -90.0, 0.0], [0.0, 90.0, 10.0]),
        ([10.0, -90.0, 0.0], [90.0, 90.0, 10.0]),
        ([-90.0, -90.0, 0.0], [90.0, 0.0, 10.0]),
        ([-90.0, 14.0, 0.0], [90.0, 90.0, 10.0]),
    ]);
    let stock = Stock::new([-10.0, -10.0, 0.0], [20.0, 24.0, 10.0]);
    let mut cases = Vec::new();
    // What the control needs to move the tool aside.
    let control = linking("{ kind = \"arc\", radius = 3.5, length = 3.5 }", "");
    let of = |comp: &str, start: &str| {
        tp(
            "contour_2d",
            "f6",
            &format!(
                "[geometry]\ndrive_curves = [{{ body = \"b-w\" }}]\n\
                 [heights]\nbottom = {{ ref = \"stock_top\", offset = -5 }}\n\
                 [passes]\nside = \"inside\"\ncompensation = \"{comp}\"\n\
                 start_points = [{start}]\n{}",
                if comp == "control" { &control } else { "" }
            ),
        )
    };
    for comp in ["computer", "wear"] {
        for start in ["[0, 0, 0]", "[5, 0, 0]", "[0, 7, 0]"] {
            let r = run(&g, &of(comp, start), stock);
            let (deep, m) = walls.deepest(&r, 3.0);
            cases.push((format!("{comp} from {start}"), deep, m));
        }
    }
    // With `control` the path is on the curve, and the tool stands on the
    // path where a lead begins and ends.
    let r = run(&g, &of("control", "[0, 7, 0]"), stock);
    let (deep, m) = walls.deepest(&r, 0.0);
    cases.push(("control, the path".into(), deep, m));
    for s in moves(&r, Motion::Plunge) {
        cases.push(("control, in".into(), walls.depth(end(s), 3.0), None));
    }
    for s in moves(&r, Motion::Retract) {
        cases.push(("control, out".into(), walls.depth(start(s), 3.0), None));
    }
    report(cases);
    // In the corner the control would put the tool in the next wall, with
    // any lead: that is refused, as a pass without a lead cannot be made.
    let e = run_err(&g, &of("control", "[0, 0, 0]"), stock);
    assert!(e.contains(&"cam.linking.lead.compensation".into()), "{e:?}");
}

/// The tabs of a contour, 6 mm wide, are not cut by the leads beside them.
#[test]
fn contour_2d_leads_keep_off_the_tabs() {
    let part = Blocks(vec![([0.0, 0.0, 0.0], [60.0, 40.0, 10.0])]);
    let stock = Stock::new([-10.0, -10.0, 0.0], [70.0, 50.0, 10.0]);
    let mut cases = Vec::new();
    for (name, lead) in LEADS {
        // The path starts 12 mm from the tab about (30, 0), on either side.
        for start in ["[18, 0, 0]", "[42, 0, 0]"] {
            let t = tp(
                "contour_2d",
                "f6",
                &format!(
                    "[geometry]\ndrive_faces = [{}]\n\
                     [passes]\nstep_down = 20\nstart_points = [{start}]\n\
                     tabs = {{ mode = \"points\", points = [[30, 0, 0]], width = 6, height = 3, ramp_angle_deg = 45 }}\n{}",
                    sides(0),
                    linking(lead, "")
                ),
            );
            let r = run(&part.geometry(), &t, stock);
            // The tab fills the slot beside the wall; the pass goes down to
            // where the tool touches its ends.
            let tab = Blocks(vec![([27.0, -6.0, 0.0], [33.0, 0.0, 3.0])]);
            let mut deep = f64::NEG_INFINITY;
            along(&r, |p, m| {
                if matches!(m, Motion::LeadIn | Motion::LeadOut) {
                    deep = deep.max(tab.depth(p, 3.0));
                }
            });
            cases.push((format!("{name} from {start}"), deep, None));
        }
    }
    report(cases);
}

#[test]
fn bore_of_a_boss_beside_a_wall() {
    // A Ø20 boss (an upright cylinder) 8 mm from a wall on the +X side,
    // where the helix starts.
    let boss = support::turned::turned(
        [0.0; 2],
        0.0,
        &[
            support::turned::To::Line(10.0, 0.0),
            support::turned::To::Line(10.0, 16.0),
            support::turned::To::Line(0.0, 16.0),
        ],
    );
    let wall = Blocks(vec![([18.0, -30.0, 0.0], [30.0, 30.0, 16.0])]);
    let mut g = boss.geometry;
    let round: Vec<String> =
        support::finish::faces_where(&g, |s| matches!(s, fluut_geom::Surface::Cylinder { .. }))
            .iter()
            .map(|f| format!("{{ face = \"{f}\" }}"))
            .collect();
    g.bodies.extend(wall.geometry().bodies);
    let stock = Stock::new([-30.0, -30.0, 0.0], [30.0, 30.0, 16.0]);
    let mut cases = Vec::new();
    for (name, lead) in LEADS {
        let t = tp(
            "bore",
            "f6",
            &format!(
                "[geometry]\ndrive_faces = [{}]\n\
                 [heights]\nbottom = {{ ref = \"stock_bottom\", offset = 1 }}\n\
                 [passes]\nfeature = \"boss\"\n{}",
                round.join(", "),
                linking(lead, "")
            ),
        );
        let r = run(&g, &t, stock);
        let (deep, m) = wall.deepest(&r, 3.0);
        cases.push((format!("boss {name}"), deep, m));
    }
    report(cases);
}

#[test]
fn trace_and_face_beside_a_wall() {
    // A plate at Z 5 with walls at both ends and one side of it.
    let part = Blocks(vec![
        ([0.0, 0.0, 0.0], [60.0, 40.0, 5.0]),
        ([0.0, 0.0, 0.0], [6.0, 40.0, 15.0]),
        ([54.0, 0.0, 0.0], [60.0, 40.0, 15.0]),
        ([0.0, 34.0, 0.0], [60.0, 40.0, 15.0]),
    ]);
    let g = part.geometry();
    let mut wired = g.clone();
    wired
        .bodies
        .extend(support::cam::wire(&[[10.0, 30.0, 5.0], [50.0, 30.0, 5.0]]).bodies);
    wired.bodies.extend({
        let mut b = support::cam::wire(&[
            [9.5, 2.0, 5.0],
            [50.5, 2.0, 5.0],
            [50.5, 30.5, 5.0],
            [9.5, 30.5, 5.0],
            [9.5, 2.0, 5.0],
        ])
        .bodies;
        b[0].id = "b-area".into();
        b
    });
    let stock = Stock::new([0.0, 0.0, 0.0], [60.0, 40.0, 15.0]);
    let mut cases = Vec::new();
    for (name, lead) in LEADS {
        let t = tp(
            "trace",
            "f6",
            &format!(
                "[geometry]\ndrive_curves = [{{ body = \"b-w\" }}]\n\
                 [heights]\nbottom = {{ ref = \"selection\" }}\n[passes]\nstep_down = 20\n{}",
                linking(lead, "")
            ),
        );
        let (deep, m) = part.deepest(&run(&wired, &t, stock), 3.0);
        cases.push((format!("trace {name}"), deep, m));
        for dir in ["zigzag", "climb"] {
            let t = tp(
                "face",
                "f6",
                &format!(
                    "[geometry]\nboundary = {{ curves = [{{ body = \"b-area\" }}], containment = \"centre\" }}\n\
                     [heights]\nbottom = {{ ref = \"stock_bottom\", offset = 5 }}\n\
                     [passes]\nstep_down = 20\ndirection = \"{dir}\"\n{}",
                    linking(lead, "")
                ),
            );
            let (deep, m) = part.deepest(&run(&wired, &t, stock), 3.0);
            cases.push((format!("face {dir} {name}"), deep, m));
        }
    }
    report(cases);
}

#[test]
fn chamfer_2d_beside_a_wall() {
    // The round of a boss whose top edge is chamfered, 8 mm from a higher
    // block. The V tool is a cylinder of its tip here, which errs on the
    // side of passing. The widest part of it goes 0.6 mm into the block, so the
    // side is set: with `auto` that is an error.
    let part = Blocks(vec![
        ([0.0, 0.0, 0.0], [20.0, 30.0, 16.0]),
        ([26.0, -10.0, 0.0], [50.0, 40.0, 30.0]),
    ]);
    let g = part.geometry();
    let stock = Stock::new([-20.0, -20.0, 0.0], [70.0, 50.0, 30.0]);
    let mut cases = Vec::new();
    for (name, lead) in LEADS {
        for dir in ["climb", "conventional"] {
            let t = tp(
                "chamfer_2d",
                "v90",
                &format!(
                    "[geometry]\ndrive_faces = [{}]\n[passes]\nside = \"outside\"\nchamfer_width = 1\ndirection = \"{dir}\"\n{}",
                    sides(0),
                    linking(lead, "")
                ),
            );
            let r = run(&g, &t, stock);
            let (deep, m) = Blocks(part.0[1..].to_vec()).deepest(&r, 0.1);
            cases.push((format!("{dir} {name}"), deep, m));
        }
    }
    report(cases);
}

/// Codes of the linking that say a lead was not made as set.
fn told(r: &Generated) -> bool {
    codes(r).iter().any(|c| c.starts_with("cam.linking.lead."))
}

#[test]
fn a_lead_that_fits_is_made_as_set_and_nothing_is_said() {
    // One boss alone: the default arcs have room.
    let part = Blocks(vec![([0.0, 0.0, 0.0], [20.0, 30.0, 16.0])]);
    let t = tp(
        "contour_2d",
        "f6",
        &format!(
            "[geometry]\ndrive_faces = [{}]\n[passes]\nstep_down = 20\n",
            sides(0)
        ),
    );
    let r = run(&part.geometry(), &t, bosses_stock());
    assert!(!told(&r), "{:?}", codes(&r));
    for m in [Motion::LeadIn, Motion::LeadOut] {
        let l = moves(&r, m);
        assert_eq!(l.len(), 1);
        assert!((l[0].length() - 1.5 * std::f64::consts::PI).abs() < 1e-9);
    }
}

/// The finishing types, whose leads are upright and checked by drops of the
/// tool, among the walls of the room.
#[test]
fn finishing_leads_beside_walls() {
    let part = room();
    let g = part.geometry();
    let mut cases = Vec::new();
    let mut made = 0;
    for (kind, passes) in [
        ("contour", "step_down = 6\n"),
        ("parallel", "stepover = 3\npass_angle_deg = 20\n"),
        ("scallop", "stepover = 3\n"),
        ("spiral", "stepover = 3\n"),
        (
            "steep_and_shallow",
            "steep = { step_down = 6 }\nshallow = { stepover = 3 }\n",
        ),
    ] {
        for (name, lead) in [LEADS[0], LEADS[2], LEADS[4], LEADS[5]] {
            let t = finish::tp(
                kind,
                "f6",
                &format!("[passes]\n{passes}{}", linking(lead, "")),
            );
            let r = finish::run(&g, &t);
            made += leads(&r);
            let mut worst = (f64::NEG_INFINITY, None);
            along(&r, |p, m| {
                let deep = part.depth(p, 3.0);
                // The cuts have their own tests.
                if m != Motion::Cut && deep > worst.0 {
                    worst = (deep, Some(m));
                }
            });
            cases.push((format!("{kind} {name}"), worst.0, worst.1));
        }
    }
    assert!(made > 20, "{made}");
    report(cases);
}

#[test]
fn long_finishing_leads_see_a_thin_fin() {
    // The tool passes a fin 0.2 mm wide, 0.2 mm too near to it, somewhere
    // along a lead of 100 mm.
    let plate = ([0.0, 0.0, 0.0], [20.0, 40.0, 5.0]);
    let passes = "[passes]\nstepover = 3\ndirection = \"climb\"\n";
    let lead = "{ kind = \"linear\", length = 100 }";
    let of = |g: &fluut_cam::geometry::SetupGeometry| {
        let top = face_id("b-0", 1);
        let t = finish::tp(
            "parallel",
            "f6",
            &format!(
                "[geometry]\ndrive_faces = [{{ face = \"{top}\" }}]\n{passes}{}",
                linking(lead, "")
            ),
        );
        finish::run(g, &t)
    };
    let alone = of(&Blocks(vec![plate]).geometry());
    let out = moves(&alone, Motion::LeadOut);
    let l = out[out.len() / 2];
    let (y, side) = (end(l).y(), (end(l).x() - 10.0).signum());
    let mut cases = Vec::new();
    for k in 0..20 {
        let x = 10.0 + side * (50.0 + 0.31 * f64::from(k));
        let part = Blocks(vec![
            plate,
            ([x - 0.1, y + 2.8, 0.0], [x + 0.1, y + 2.9, 15.0]),
        ]);
        let r = of(&part.geometry());
        let (deep, m) = part.deepest(&r, 3.0);
        cases.push((format!("fin at x {x:.2}"), deep, m));
    }
    report(cases);
}

/// Random blocks on a plate, of heights from 6 to 20 above Z 0, up to 60 mm
/// apart, with gaps of any width.
fn random_part(rng: &mut Lcg) -> Blocks {
    let mut u = |a: f64, b: f64| a + (b - a) * rng.uniform();
    let mut v = vec![([0.0, 0.0, 0.0], [60.0, 45.0, 4.0])];
    for _ in 0..4 {
        let (w, d) = (u(3.0, 25.0), u(3.0, 25.0));
        let (x, y) = (u(0.0, 60.0 - w), u(0.0, 45.0 - d));
        v.push(([x, y, 0.0], [x + w, y + d, u(6.0, 20.0)]));
    }
    Blocks(v)
}

/// A random lead table.
fn random_lead(rng: &mut Lcg) -> String {
    let (r, l) = (0.3 + 9.0 * rng.uniform(), 12.0 * rng.uniform());
    if rng.uniform() < 0.6 {
        let l = if rng.uniform() < 0.5 { 0.0 } else { l };
        format!("{{ kind = \"arc\", radius = {r}, length = {l} }}")
    } else {
        format!("{{ kind = \"linear\", length = {l} }}")
    }
}

/// Every type with leads on random parts, tools and leads: no move is in
/// the part grown by the stock to leave by more than the tolerance; where a
/// 2-D type is told to cut the part, no lead goes further in than its cuts.
/// `LEADS_CASES` sets the number of parts.
#[test]
fn random_parts_and_leads() {
    let cases = std::env::var("LEADS_CASES").map_or(6, |n| n.parse().unwrap());
    let mut rng = Lcg(132);
    let mut bad = Vec::new();
    let (mut made, mut told_of, mut in_part, mut refused) = (0, 0, 0, 0);
    for case in 0..cases {
        let part = random_part(&mut rng);
        let mut g = part.geometry();
        let mut at = |s: f64| s * rng.uniform();
        let (a, b) = ([at(60.0), at(45.0), 5.0], [at(60.0), at(45.0), 5.0]);
        g.bodies.extend(wire(&[a, b]).bodies);
        // A rectangle for the pocket types, and the walls it stands for.
        let (w, d) = (8.0 + at(20.0), 8.0 + at(20.0));
        let mut rect = wire(&[
            [5.0, 5.0, 20.0],
            [5.0 + w, 5.0, 20.0],
            [5.0 + w, 5.0 + d, 20.0],
            [5.0, 5.0 + d, 20.0],
            [5.0, 5.0, 20.0],
        ])
        .bodies;
        rect[0].id = "b-r".into();
        g.bodies.extend(rect);
        let walls = Blocks(vec![
            ([-99.0, -99.0, 0.0], [5.0, 99.0, 20.0]),
            ([5.0 + w, -99.0, 0.0], [99.0, 99.0, 20.0]),
            ([-99.0, -99.0, 0.0], [99.0, 5.0, 20.0]),
            ([-99.0, 5.0 + d, 0.0], [99.0, 99.0, 20.0]),
        ]);
        let pocket = "drive_curves = [{ body = \"b-r\" }]\n\
                      [heights]\nbottom = { ref = \"stock_top\", offset = -6 }\n";
        let any = ["f6", "f3", "b6", "r6"][case % 4];
        let flat = ["f6", "f3"][case % 2];
        let stock = Stock::new([0.0, 0.0, 0.0], [60.0, 45.0, 20.0]);
        let sel = sides(1 + case % 4);
        let z = 4.0 + 10.0 * rng.uniform();
        for (kind, tl, geo, passes) in [
            ("pocket_3d", any, String::new(), "step_down = 5\n"),
            (
                "pocket_3d",
                any,
                String::new(),
                "step_down = 5\npattern = \"raster\"\npass_angle_deg = 25\n",
            ),
            (
                "optimised_load_3d",
                "f6",
                String::new(),
                "step_down = 8\noptimal_load = 2.4\n",
            ),
            (
                "contour_2d",
                flat,
                format!(
                    "drive_faces = [{sel}]\n[heights]\nbottom = {{ ref = \"stock_bottom\", offset = {z} }}\n"
                ),
                "step_down = 5\n",
            ),
            (
                "trace",
                flat,
                format!(
                    "drive_curves = [{{ body = \"b-w\" }}]\n[heights]\nbottom = {{ ref = \"stock_bottom\", offset = {z} }}\n"
                ),
                "step_down = 20\n",
            ),
            (
                "face",
                "f6",
                format!(
                    "[heights]\nbottom = {{ ref = \"stock_bottom\", offset = {} }}\n",
                    z + 6.0
                ),
                "step_down = 20\n",
            ),
            ("pocket_2d", any, pocket.into(), "step_down = 5\n"),
            (
                "pocket_2d",
                any,
                pocket.into(),
                "step_down = 5\npattern = \"raster\"\npass_angle_deg = 40\n",
            ),
            (
                "optimised_load_2d",
                "f6",
                pocket.into(),
                "step_down = 8\noptimal_load = 2.4\n",
            ),
            (
                "contour_2d",
                any,
                pocket.into(),
                "step_down = 5\nside = \"inside\"\n",
            ),
            ("horizontal", "f6", String::new(), "stepover = 3\n"),
            ("contour", "f6", String::new(), "step_down = 6\n"),
            ("parallel", "f6", String::new(), "stepover = 6\n"),
        ] {
            // The search for its passes is slow.
            if kind == "optimised_load_3d" && case % 6 != 0 {
                continue;
            }
            let part = if geo == pocket { &walls } else { &part };
            let radius = support::cam::tool(tl).radius();
            // The types that go by levels keep the flank off by the stock.
            let stl = match kind {
                "pocket_3d" | "optimised_load_3d" | "contour_2d" | "pocket_2d"
                | "optimised_load_2d" => [0.0, 0.4][usize::from(rng.uniform() < 0.5)],
                _ => 0.0,
            };
            let left = if stl > 0.0 {
                format!("stock_to_leave = {stl}\n")
            } else {
                String::new()
            };
            let (i, o) = (random_lead(&mut rng), random_lead(&mut rng));
            let retract = ["full", "minimum", "stay_down"][(3.0 * rng.uniform()) as usize];
            let of = |i: &str, o: &str| {
                let t = tp(
                    kind,
                    tl,
                    &format!(
                        "[geometry]\n{geo}[passes]\n{passes}{left}[linking]\n\
                         retract = \"{retract}\"\nlead_in = {i}\nlead_out = {o}\n"
                    ),
                );
                support::cam::try_run_with(&g, &t, stock, None)
            };
            let none = "{ kind = \"none\" }";
            let r = match of(&i, &o) {
                Ok(r) => r,
                // A toolpath that cannot be made is not one because of its
                // leads.
                Err(e) => {
                    let plain = of(none, none).map(|_| ());
                    assert_eq!(plain, Err(e), "case {case} {kind}");
                    refused += 1;
                    continue;
                }
            };
            made += leads(&r);
            told_of += usize::from(told(&r));
            // How far in sideways, or once the cuts of a 2-D type are in the
            // part, how far down.
            let own = matches!(kind, "contour_2d" | "trace" | "face");
            let mut cut = (f64::NEG_INFINITY, None);
            along(&r, |p, m| {
                let deep = part.depth(p, radius + stl);
                if m == Motion::Cut && deep > cut.0 {
                    cut = (deep, Some(p));
                }
            });
            let down = own && cut.0 > TOL;
            in_part += usize::from(down);
            let into = |p| {
                if down {
                    part.above(p, radius + stl - TOL)
                } else {
                    part.depth(p, radius + stl)
                }
            };
            let (mut may, mut other) = (TOL, (f64::NEG_INFINITY, None));
            along(&r, |p, m| {
                if m == Motion::Cut {
                    if down {
                        may = may.max(into(p) + TOL);
                    }
                } else if into(p) > other.0 {
                    other = (into(p), Some(m));
                }
            });
            // Nor may a cut of a type that finds its own way, or any move of
            // the types that go by outlines without leads (#155).
            if !own && cut.0 > TOL + 1e-9 {
                bad.push(format!(
                    "case {case}, {kind} {tl} {passes:?}, {retract}, {stl} mm left: a cut {:.3} in \
                     the part at {:?}",
                    cut.0, cut.1
                ));
            }
            if matches!(kind, "horizontal" | "contour") {
                let (deep, m) = part.deepest(&of(none, none).unwrap(), radius);
                if deep > TOL + 1e-9 {
                    bad.push(format!(
                        "case {case}, {kind} {tl} {passes:?} with no leads, {retract}: {deep:.3} \
                         ({m:?})"
                    ));
                }
            }
            if other.0 > may + 1e-9 {
                bad.push(format!(
                    "case {case}, {kind} {tl} {passes:?} in {i} out {o}, {retract}, {stl} mm left: \
                     {:.3} ({:?}), allowed {may:.3}",
                    other.0, other.1
                ));
            }
        }
    }
    assert!(bad.is_empty(), "{} bad:\n{}", bad.len(), bad.join("\n"));
    eprintln!(
        "{made} leads, {told_of} toolpaths with leads that did not fit, {in_part} that cut the \
         part and {refused} that cannot be made"
    );
    assert!(made > 50 * cases / 6 && told_of > 0, "{made} {told_of}");
}
