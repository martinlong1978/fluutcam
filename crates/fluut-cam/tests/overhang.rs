// SPDX-License-Identifier: MIT OR Apache-2.0

//! Lips and other overhangs in 3-D roughing (#124): the tool keeps clear of
//! everything the part has above a level, at any height, not only of its
//! sections at the levels.

mod support;

use fluut_cam::chain::Chain;
use fluut_cam::cutter::Cutter;
use fluut_cam::cutter::synth::{Builder, Lcg, cuboid};
use fluut_cam::geometry::{BodyGeom, SetupBody, SetupGeometry, face_id, face_interior_points};
use fluut_cam::overhang::Above;
use fluut_cam::path2::Path2;
use fluut_cam::radial::{Radial, Turned as Grid};
use fluut_cam::region::{Inside, Region2};
use fluut_cam::section::Sectioner;
use fluut_cam::stock::LayeredStock;
use fluut_cam::surface::{FaceSets, SurfaceQuery};
use fluut_cam::{Generated, StrategyInput, calculate};
use fluut_geom::{Affine, Interval, Point2, Point3, Rigid, Surface, Vec3};
use fluut_model::project::SetupKind;
use rayon::prelude::*;
use support::cam::{Stock, codes, cut_levels, tp};
use support::finish::tool;
use support::turned::*;

/// The machining tolerance of the tests, and what a check allows.
const TOL: f64 = 0.01;
/// Material this little above the tip is none, mm: levels are cut 1e-4 mm
/// above their sections.
const CLEAR: f64 = 2e-3;

fn stock() -> Stock {
    Stock::new([-18.0, -18.0, 0.0], [18.0, 18.0, 20.0])
}

fn run(g: &SetupGeometry, kind: &str, tl: &str, stl: f64, groups: &str, s: Stock) -> Generated {
    let load = if kind == "pocket_3d" {
        ""
    } else {
        "optimal_load = 2.4\n"
    };
    let t = tp(
        kind,
        tl,
        &format!(
            "[passes]\nstep_down = 5\nstock_to_leave = {stl}\nmachining_tolerance = {TOL}\n{load}{groups}"
        ),
    );
    let tool = tool(tl);
    let input = StrategyInput {
        toolpath: &t,
        geometry: g,
        tool: &tool,
        material: Some("MDF"),
        setup_kind: SetupKind::ThreeAxis,
        env: s.env(),
        stock: Some(s.aabb()),
        to_work: Affine::identity(),
        machine: None,
        post: None,
        in_process: None,
        flat_of: None,
        inlay: None,
        rotary: None,
        monitor: None,
    };
    calculate(&input).unwrap_or_else(|e| panic!("{:?}", e.diagnostics()))
}

/// How near the moves of `res` come to the axis of a part turned about Z:
/// `(tip Z, distance)` for the points along them. Rapids too: none of these
/// roughs has a reason to pass through the part.
fn distances(res: &Generated) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for s in res.result.segments() {
        for l in fluut_path::linearize(s, 1e-3) {
            let (a, b) = (l.start().unwrap().xyz, l.end().unwrap().xyz);
            let n = (a.distance(b) / 0.1).ceil().max(1.0) as usize;
            for k in 0..=n {
                let p = a.lerp(b, k as f64 / n as f64);
                out.push((p.z(), libm::hypot(p.x(), p.y())));
            }
        }
    }
    out
}

/// How far a cylinder of radius `r` goes into the part anywhere along the
/// moves of `res`, with the part moved up by `lift`.
fn into_part(part: &Turned, res: &Generated, r: f64, lift: f64) -> f64 {
    let mut worst = 0.0f64;
    for (z, d) in distances(res) {
        let need = part.reach_above(z - lift + CLEAR);
        if need > 0.0 {
            worst = worst.max(need + r - d);
        }
    }
    worst
}

#[test]
fn a_lip_between_two_levels_is_not_cut() {
    // Levels at Z 15, 10, 5 and 0; each lip is widest between 15 and 10.
    let parts: [(&str, Turned); 4] = [
        ("mushroom", mushroom()),
        ("sloped lip", sloped_lip()),
        ("round lip", round_lip()),
        ("ball on a stem", ball_on_a_stem()),
    ];
    let mut bad = Vec::new();
    std::thread::scope(|sc| {
        let jobs: Vec<_> = parts
            .iter()
            .map(|(name, part)| sc.spawn(move || lips_cut(name, part)))
            .collect();
        for j in jobs {
            bad.extend(j.join().unwrap());
        }
    });
    assert!(bad.is_empty(), "{bad:#?}");
}

/// The roughs of part `g`, by every tool shape, that cut into it.
fn lips_cut(name: &str, part: &Turned) -> Vec<String> {
    let mut bad = Vec::new();
    for tl in ["f6", "b6", "r6"] {
        for kind in ["pocket_3d", "optimised_load_3d"] {
            for stl in [0.0, 0.5] {
                // Both types take their regions from the same levels; the
                // passes of the second are slow to find.
                if kind == "optimised_load_3d" && (tl, stl) != ("f6", 0.5) {
                    continue;
                }
                let r = run(&part.geometry, kind, tl, stl, "", stock());
                let what = format!("{name}, {kind}, {tl}, {stl} mm left");
                // The mushroom's top is a flat, so it adds a level.
                let mut levels = cut_levels(&r);
                levels.retain(|&z| z != 14.0 + stl);
                assert_eq!(levels, [15.0, 10.0, 5.0, 0.0], "{what}: {:?}", codes(&r));
                let deep = into_part(part, &r, 3.0 + stl, stl);
                if deep > TOL {
                    bad.push(format!("{what}: {deep:.3} mm into the part"));
                }
            }
        }
    }
    bad
}

fn brep(id: &str, body: fluut_topo::BrepBody) -> SetupBody {
    SetupBody {
        id: id.into(),
        geom: BodyGeom::Brep(body),
    }
}

/// The part turned by `deg` about `axis` through `(0, 0, 10)`.
fn tilted(g: &SetupGeometry, axis: Vec3, deg: f64) -> SetupGeometry {
    let rot = glam::DQuat::from_axis_angle(
        glam::DVec3::new(axis.x(), axis.y(), axis.z()).normalize(),
        deg.to_radians(),
    );
    let c = Vec3::new(0.0, 0.0, 10.0);
    let r = Rigid::from_rotation_translation(rot, Vec3::ZERO);
    let a = Rigid::from_rotation_translation(rot, c - r.apply_vec(c));
    SetupGeometry::transformed(&g.bodies, &Affine::from_rigid(&a)).unwrap()
}

/// A T-shaped bar along Y: a web 6 mm wide and a head 24 mm wide from Z 11
/// to Z 14.
fn t_bar() -> SetupGeometry {
    let block = |id: &str, lo: Point3, hi: Point3| {
        let mut b = Builder::new(id);
        cuboid(&mut b, lo, hi);
        brep(id, b.build())
    };
    SetupGeometry {
        bodies: vec![
            block(
                "b-web",
                Point3::new(-3.0, -10.0, 0.0),
                Point3::new(3.0, 10.0, 11.0),
            ),
            block(
                "b-head",
                Point3::new(-12.0, -10.0, 11.0),
                Point3::new(12.0, 10.0, 14.0),
            ),
        ],
    }
}

/// How far the part stands above the surface of tool `tl` along the moves of
/// `res`, for any part. The tool is [`TOL`] smaller in radius, which allows a
/// path that is off sideways by the machining tolerance.
fn above_tool(g: &SetupGeometry, res: &Generated, tl: &str) -> f64 {
    let t = tool(tl);
    let c = Cutter::new(t.diameter - 2.0 * TOL, t.corner_radius().min(3.0 - TOL)).unwrap();
    let q = SurfaceQuery::new(g, &FaceSets::default(), c, 0.0).unwrap();
    let mut worst = 0.0f64;
    let mut check = |p: Point3| {
        if let Some(h) = q.drop(p.x(), p.y()) {
            worst = worst.max(h.tip - p.z());
        }
    };
    let mut last = Point3::new(f64::NAN, 0.0, 0.0);
    for s in res.result.segments() {
        for l in fluut_path::linearize(s, 2e-3) {
            let (a, b) = (l.start().unwrap().xyz, l.end().unwrap().xyz);
            // One point every 1.5 mm of long moves, and of runs of short
            // ones.
            if a.distance(b) < 1.5 && last.distance(b) < 1.5 {
                continue;
            }
            let n = (a.distance(b) / 1.5).ceil() as usize;
            for k in 0..=n {
                check(a.lerp(b, k as f64 / n as f64));
            }
            last = b;
        }
    }
    worst
}

#[test]
fn bars_with_a_head_are_not_cut() {
    let t = t_bar();
    let y = Vec3::new(0.0, 1.0, 0.0);
    for (name, g) in [
        ("upright", t_bar()),
        ("leaning 20", tilted(&t, y, 20.0)),
        ("leaning 70", tilted(&t, y, 70.0)),
        ("askew", tilted(&t, Vec3::new(1.0, 2.0, 0.5), 35.0)),
    ] {
        for tl in ["f6", "b6"] {
            let bb = g.bounds(0.01);
            let s = Stock::new(
                [-20.0, -20.0, bb.min.z().min(0.0)],
                [20.0, 20.0, bb.max.z() + 1.0],
            );
            let r = run(&g, "pocket_3d", tl, 0.0, "", s);
            let deep = above_tool(&g, &r, tl);
            assert!(deep < CLEAR, "{name}, {tl}: {deep} mm of the part cut");
        }
    }
}

#[test]
fn a_lip_above_the_top_level_is_not_cut() {
    let part = sloped_lip();
    let groups = "[heights]\ntop = { ref = \"work_zero\", offset = 11 }\n";
    let r = run(&part.geometry, "pocket_3d", "f6", 0.0, groups, stock());
    // The lip is widest at Z 12.5, above every level.
    let levels = cut_levels(&r);
    assert!(levels.len() == 3 && levels[0] < 10.0, "{levels:?}");
    assert!(into_part(&part, &r, 3.0, 0.0) <= TOL);
}

#[test]
fn a_lip_keeps_its_stock_when_other_faces_are_check_faces() {
    // The stem is cut to 0.5 mm, the disc above it is a check face.
    let part = mushroom();
    let BodyGeom::Brep(b) = &part.geometry.bodies[0].geom else {
        panic!("a solid");
    };
    let list = |stem: bool| -> String {
        let ids: Vec<String> = (0..b.faces.len() as u32)
            .filter(|&f| {
                let s = &b.surfaces[b.faces[f as usize].surface as usize];
                matches!(s, Surface::Cylinder { r, .. } if *r == 8.0) == stem
            })
            .map(|f| format!("{{ face = \"{}\" }}", face_id("b-t", f)))
            .collect();
        ids.join(", ")
    };
    let groups = format!(
        "[geometry]\ndrive_faces = [{}]\ncheck_faces = [{}]\n",
        list(true),
        list(false)
    );
    let r = run(&part.geometry, "pocket_3d", "f6", 0.5, &groups, stock());
    assert!(into_part(&part, &r, 3.5, 0.5) <= TOL);
}

#[test]
fn rest_and_fine_levels_keep_clear_of_a_lip() {
    let part = sloped_lip();
    // Rest roughing from stock that was not cut yet.
    let full = LayeredStock::planar(&stock().aabb());
    let t = tp(
        "pocket_3d",
        "f6",
        &format!(
            "[geometry]\nrest_from = \"previous\"\n\
             [passes]\nstep_down = 5\nmachining_tolerance = {TOL}\n"
        ),
    );
    let r = support::cam::run_rest(&part.geometry, &t, stock(), &full);
    assert!(cut_levels(&r).contains(&10.0));
    let deep = into_part(&part, &r, 3.0, 0.0);
    assert!(deep <= TOL, "rest: {deep}");
    let fine = run(
        &part.geometry,
        "optimised_load_3d",
        "f6",
        0.0,
        "fine_step_down = 2\n",
        stock(),
    );
    assert!(cut_levels(&fine).len() > 4, "{:?}", cut_levels(&fine));
    let deep = into_part(&part, &fine, 3.0, 0.0);
    assert!(deep <= TOL, "fine levels: {deep}");
}

/// The sides of the triangle mesh of a turned part.
const SIDES: usize = 48;

#[test]
fn a_lip_of_a_mesh_is_not_cut() {
    let ring = |r: f64, z: f64, k: usize| {
        let (s, c) = libm::sincos(std::f64::consts::TAU * (k % SIDES) as f64 / SIDES as f64);
        Point3::new(r * c, r * s, z)
    };
    let profile = [
        [8.0, 0.0],
        [8.0, 10.5],
        [14.0, 12.5],
        [8.0, 14.5],
        [8.0, 20.0],
    ];
    let mut t: Vec<[Point3; 3]> = Vec::new();
    for k in 0..SIDES {
        t.push([
            Point3::new(0.0, 0.0, 0.0),
            ring(8.0, 0.0, k + 1),
            ring(8.0, 0.0, k),
        ]);
        for w in profile.windows(2) {
            let p = |i: usize, k: usize| ring(w[i][0], w[i][1], k);
            t.push([p(0, k), p(0, k + 1), p(1, k + 1)]);
            t.push([p(0, k), p(1, k + 1), p(1, k)]);
        }
        t.push([
            Point3::new(0.0, 0.0, 20.0),
            ring(8.0, 20.0, k),
            ring(8.0, 20.0, k + 1),
        ]);
    }
    let bodies: Vec<SetupBody> = fluut_topo::mesh::to_breps(&fluut_topo::synth::mesh(&t))
        .into_iter()
        .map(|mut b| {
            fluut_topo::pcurve::compute(&mut b);
            brep("b-1", b)
        })
        .collect();
    assert_eq!(bodies.len(), 1);
    let g = SetupGeometry { bodies };
    let r = run(&g, "pocket_3d", "f6", 0.0, "", stock());
    assert_eq!(cut_levels(&r), [15.0, 10.0, 5.0, 0.0]);
    let deep = above_tool(&g, &r, "f6");
    assert!(deep < CLEAR, "{deep} mm of the part cut");
}

#[test]
fn material_under_a_lip_is_left() {
    // Nothing is cut nearer to the stem than the lip lets the tool.
    let part = mushroom();
    for kind in ["pocket_3d", "optimised_load_3d"] {
        let r = run(&part.geometry, kind, "f6", 0.0, "", stock());
        let near = distances(&r)
            .iter()
            .filter(|p| p.0 < 11.0)
            .map(|p| p.1)
            .fold(f64::INFINITY, f64::min);
        assert!((near - 17.0).abs() < TOL, "{kind}: {near}");
        assert!(
            codes(&r).contains(&format!("cam.{kind}.region.unreachable")),
            "{kind}: {:?}",
            codes(&r)
        );
    }
}

/// The other types that go by levels ask the tool's drop on the whole part,
/// which sees a lip at any height.
#[test]
fn finishing_by_levels_keeps_clear_of_a_lip() {
    use support::finish;
    let round = round_lip().geometry;
    let sloped = sloped_lip().geometry;
    let flat = mushroom().geometry;
    for (kind, tl, passes) in [
        ("contour", "f6", "step_down = 5\n"),
        ("contour", "b6", "step_down = 5\n"),
        ("contour", "r6", "step_down = 5\n"),
        ("horizontal", "f6", "stepover = 3\n"),
        ("horizontal", "r6", "stepover = 2\n"),
        (
            "steep_and_shallow",
            "b6",
            "steep = { step_down = 5 }\nshallow = { stepover = 2 }\n",
        ),
    ] {
        for (name, g) in [("round", &round), ("sloped", &sloped), ("flat", &flat)] {
            if kind == "horizontal" && name != "flat" {
                continue;
            }
            let t = finish::tp(kind, tl, passes);
            let r = finish::run(g, &t);
            assert!(!finish::runs(&r).is_empty(), "{kind} {tl} {name}");
            let deep = above_tool(g, &r, tl);
            assert!(deep <= 0.012, "{kind} {tl} {name}: {deep}");
        }
    }
}

#[test]
fn rotary_roughing_keeps_clear_of_a_radial_lip() {
    // The mushroom turned about X through Z 5: its disc hangs over at radii
    // 6 to 9, and the layers are at 15, 10, 5.
    let a = Affine::translation(Vec3::new(0.0, 0.0, -5.0));
    let g = SetupGeometry::transformed(&mushroom().geometry.bodies, &a).unwrap();
    let t = tp(
        "rotary_rough",
        "f6",
        "[passes]\nradial_step_down = 5\nstepover_x = 3\n",
    );
    let tool = tool("f6");
    let input = StrategyInput {
        toolpath: &t,
        geometry: &g,
        tool: &tool,
        material: Some("MDF"),
        setup_kind: SetupKind::Rotary,
        env: fluut_model::resolve::HeightEnv {
            setup_clearance: 30.0,
            stock_top: 20.0,
            stock_bottom: 0.0,
            model_top: 16.0,
            model_bottom: 5.0,
            selection: None,
        },
        stock: None,
        to_work: Affine::identity(),
        machine: None,
        post: None,
        in_process: None,
        flat_of: None,
        inlay: None,
        rotary: Some(fluut_cam::RotaryInfo {
            stock_radius: 20.0,
            stock_x: (-18.0, 18.0),
            model_x: (-14.0, 14.0),
            machine_axis: Some(fluut_cam::RotaryAxisInfo {
                continuous: true,
                unwind: false,
                reversed: false,
                limits_deg: None,
            }),
        }),
        monitor: None,
    };
    let r = calculate(&input).unwrap_or_else(|e| panic!("{:?}", e.diagnostics()));
    let grid = Grid::grid(&g, 360).unwrap();
    let c = Cutter::new(6.0, 0.0).unwrap();
    let q = Radial::new(&grid, &FaceSets::default(), c, 0.0).unwrap();
    let mut checked = 0;
    for s in support::cam::cuts(&r) {
        let (a, b) = (s.start().unwrap(), s.end().unwrap());
        let (a0, a1) = (a.a.unwrap(), b.a.unwrap());
        for k in 0..=360 {
            let f = f64::from(k) / 360.0;
            let deg = a0 + (a1 - a0) * f;
            // Whole degrees only: the grid's own angles.
            if (deg - deg.round()).abs() > 1e-6 {
                continue;
            }
            let p = a.xyz.lerp(b.xyz, f);
            if let Some(d) = q.drop((deg.round() as i64).rem_euclid(360) as usize, p.x()) {
                assert!(p.z() >= d - 0.012, "x {} A {deg}: {} < {d}", p.x(), p.z());
                checked += 1;
            }
        }
    }
    assert!(checked > 1000, "{checked}");
}

/// A turned part with a random profile, of lines at any slope.
fn random_turned(rng: &mut Lcg) -> Turned {
    let mut z = 0.0;
    let mut steps = vec![To::Line(3.0 + 8.0 * rng.uniform(), 0.0)];
    for _ in 0..5 {
        let r = 3.0 + 11.0 * rng.uniform();
        // Some upright and some flat steps too.
        let k = rng.uniform();
        let last = match steps[steps.len() - 1] {
            To::Line(r, _) => r,
            To::Arc { to, .. } => to[0],
        };
        if k > 0.15 {
            z += 1.0 + 4.0 * rng.uniform();
        }
        let r = if (0.15..0.3).contains(&k) { last } else { r };
        steps.push(To::Line(r, z));
    }
    steps.push(To::Line(0.0, z));
    turned([0.0; 2], 0.0, &steps)
}

/// [`Above`] on random parts, tilted at random, against a dense set of
/// sections and against drops of a needle: it leaves out nothing of the part
/// above a level but what its bound allows, and it adds nothing.
/// `OVERHANG_CASES` sets the number of parts.
#[test]
fn what_is_above_a_level_matches_dense_sections_and_drops() {
    /// Each source of error of an outline, mm.
    const E: f64 = 0.002;
    let mut rng = Lcg(124);
    let (mut slices, mut inside, mut outside) = (0, 0, 0);
    let cases = std::env::var("OVERHANG_CASES").map_or(8, |n| n.parse().unwrap());
    for case in 0..cases {
        let base = match case {
            0 => round_lip(),
            1 => ball_on_a_stem(),
            _ => random_turned(&mut rng),
        };
        let axis = Vec3::new(
            rng.uniform() - 0.5,
            rng.uniform() - 0.5,
            rng.uniform() - 0.5,
        );
        // Every fourth part stands upright.
        let deg = if case % 4 == 3 {
            0.0
        } else {
            180.0 * rng.uniform()
        };
        let g = tilted(&base.geometry, axis, deg);
        let bb = g.bounds(0.01);
        let (lo, hi) = (bb.min.z(), bb.max.z());
        let sec = Sectioner::new(&g, E).unwrap();
        let needle = Cutter::new(2e-3, 0.0).unwrap();
        let q = SurfaceQuery::new(&g, &FaceSets::default(), needle, 0.0).unwrap();
        let mut above = Above::new(&g, lo, E).unwrap();
        let mut sections = Region2::empty();
        let dense: Vec<(f64, Region2)> = (1..60)
            .map(|k| hi - (hi - lo) * (f64::from(k) + 0.37) / 60.0)
            .filter_map(|z| Some((z, sec.section(z).ok()?.region)))
            .collect();
        for k in 1..4 {
            let z = hi - (hi - lo) * (f64::from(k) - 0.3 * rng.uniform()) / 4.0;
            // As in roughing, a level whose section does not close is left
            // out.
            let Ok(s) = sec.section(z) else {
                continue;
            };
            sections = sections.union(&s.region);
            let (all, error) = above.down_to(z, &sections).unwrap();
            assert!(error < 12.0 * E, "case {case}: {error}");
            // The skip threshold, and the sections' own tolerance.
            let slack = error + 3.0 * E;
            let outside_by = |p: Point2| match all.contains(p) {
                Inside::Out => all.boundary_distance(p),
                _ => 0.0,
            };
            for (h, d) in dense.iter().filter(|(h, _)| *h > z) {
                slices += 1;
                for s in d.segs() {
                    for p in [s.a, s.point_at(0.5)] {
                        let by = outside_by(p);
                        assert!(by <= slack, "case {case}, {h} above {z}: {by} > {slack}");
                    }
                }
            }
            for _ in 0..400 {
                let p = Point2::new(
                    bb.min.x() - 1.0 + rng.uniform() * (bb.max.x() - bb.min.x() + 2.0),
                    bb.min.y() - 1.0 + rng.uniform() * (bb.max.y() - bb.min.y() + 2.0),
                );
                if all.boundary_distance(p) <= slack + 1e-3 {
                    continue;
                }
                let over = q.drop(p.x(), p.y()).is_some_and(|h| h.tip > z);
                let is = all.contains(p) != Inside::Out;
                *if is { &mut inside } else { &mut outside } += 1;
                assert_eq!(is, over, "case {case} at {p:?} above {z}");
            }
        }
    }
    assert!(
        slices > 500 && inside > 2000 && outside > 2000,
        "{slices} {inside} {outside}"
    );
}

/// A bar with a round lower edge and an upright wall above it, once or
/// twice: the tangent line of the round edge lies on the outline of the wall.
fn round_edges(rng: &mut Lcg) -> Turned {
    let (mut r, mut z) = (4.0 + 30.0 * rng.uniform(), 0.0);
    let mut steps = Vec::new();
    for _ in 0..1 + (2.0 * rng.uniform()) as usize {
        let f = (0.2 + 0.5 * rng.uniform()) * r.min(6.0);
        steps.push(To::Line(r - f, z));
        steps.push(To::Arc {
            centre: [r - f, z + f],
            to: [r, z + f],
            ccw: true,
        });
        z += f + 0.5 + 4.0 * rng.uniform();
        steps.push(To::Line(r, z));
        // The next one as wide, or nearly.
        if rng.uniform() < 0.5 {
            r += tiny(rng);
        }
    }
    steps.push(To::Line(0.0, z));
    turned([0.0; 2], 0.0, &steps)
}

/// 1e-7 to 1e-3, every power of ten as often.
fn tiny(rng: &mut Lcg) -> f64 {
    libm::pow(10.0, -7.0 + 4.0 * rng.uniform())
}

/// A part of one to three bars with round lower edges ([`round_edges`]),
/// each shifted and tilted by next to nothing.
fn nearly_on_each_other(rng: &mut Lcg) -> SetupGeometry {
    let base = round_edges(rng);
    let bodies = (0..1 + (3.0 * rng.uniform()) as usize)
        .flat_map(|k| {
            let axis = Vec3::new(rng.uniform() - 0.5, rng.uniform() - 0.5, 0.0);
            // Tilted about its foot, by up to 1e-3 mm at its rim.
            let g = tilted(&base.geometry, axis, tiny(rng).to_degrees() / 10.0);
            let by = if k == 0 {
                Vec3::ZERO
            } else {
                Vec3::new(tiny(rng), -tiny(rng), 3.0 * rng.uniform())
            };
            moved(&g, by).bodies.into_iter().map(move |b| SetupBody {
                id: format!("b-{k}"),
                ..b
            })
        })
        .collect();
    SetupGeometry { bodies }
}

fn moved(g: &SetupGeometry, by: Vec3) -> SetupGeometry {
    let a = Rigid::from_rotation_translation(glam::DQuat::IDENTITY, by);
    SetupGeometry::transformed(&g.bodies, &Affine::from_rigid(&a)).unwrap()
}

/// Where a round edge runs out on the outline of a wall, the outline of what
/// is above a level never crosses itself, so that it can be grown by a tool
/// radius (#237), and it leaves out nothing of the part.
/// `NEARLY_CASES` sets the number of parts.
#[test]
fn round_edges_on_the_outline_of_a_wall_do_not_fold_it() {
    let cases = std::env::var("NEARLY_CASES").map_or(100, |n| n.parse().unwrap());
    let found: Vec<Looked> = (0..cases).into_par_iter().map(nearly).collect();
    let bad: Vec<&String> = found.iter().flat_map(|f| &f.bad).collect();
    assert!(bad.is_empty(), "{bad:#?}");
    let levels: usize = found.iter().map(|f| f.levels).sum();
    let points: usize = found.iter().map(|f| f.points).sum();
    // A plane within some 1e-5 mm of an edge that is all but level can be
    // taken for one on the other side of it: that level is left out.
    let open: Vec<&String> = found.iter().flat_map(|f| &f.open).collect();
    assert!(1000 * open.len() <= levels, "{levels} levels, {open:#?}");
    assert!(
        levels > 4 * cases as usize && points > 100 * cases as usize,
        "{levels} {points}"
    );
}

/// What was looked at on a part.
struct Looked {
    levels: usize,
    points: usize,
    /// The levels whose section does not close.
    open: Vec<String>,
    /// What is wrong.
    bad: Vec<String>,
}

/// Looks at five levels of part number `case`.
fn nearly(case: u32) -> Looked {
    // Each source of error of an outline, as at a tolerance of 0.01 mm for
    // every fourth part and at 0.04 mm, which is quicker, for the others.
    let e = if case.is_multiple_of(4) { 5e-4 } else { 2e-3 };
    let mut rng = Lcg(237 + 1000 * u64::from(case));
    let g = nearly_on_each_other(&mut rng);
    let bb = g.bounds(0.01);
    let (lo, hi) = (bb.min.z(), bb.max.z());
    let sec = Sectioner::new(&g, 0.01).unwrap();
    let mut above = Above::new(&g, lo, e).unwrap();
    let mut sections = Region2::empty();
    let (mut levels, mut points, mut open, mut bad) = (0, 0, Vec::new(), Vec::new());
    for k in 1..6 {
        let z = hi - (hi - lo) * (f64::from(k) - 0.6 * rng.uniform()) / 5.0;
        let s = match sec.section(z) {
            Ok(s) => s,
            Err(e) => {
                open.push(format!("case {case}, level {k}: {e}"));
                continue;
            }
        };
        sections = if sections.is_empty() {
            s.region
        } else {
            sections.union(&s.region)
        };
        levels += 1;
        let (all, error) = match above.down_to(z, &sections) {
            Ok(a) => a,
            Err(e) => {
                bad.push(format!("case {case}, level {k}: {e}"));
                continue;
            }
        };
        for l in &all.loops {
            // A step of less than 1e-6 mm at a corner is no fold.
            let mut l = l.clone();
            let n = l.verts.len();
            let next: Vec<Point2> = (0..n).map(|i| l.verts[(i + 1) % n].p).collect();
            let mut to = next.iter();
            l.verts
                .retain(|v| to.next().is_some_and(|q| v.p.distance(*q) > 1e-6));
            let path = Path2::from_loop(&l);
            let z = Interval { lo: z, hi: z };
            if (Chain { path, z }).self_intersects() {
                bad.push(format!("case {case}, level {k}: folded"));
            }
        }
        let grown = all.try_offset(3.0 + error);
        if let Err(e) = &grown {
            bad.push(format!("case {case}, level {k}: {e}"));
        }
        // Points on the faces of the part itself.
        for body in &g.bodies {
            let BodyGeom::Brep(b) = &body.geom else {
                unreachable!()
            };
            for f in 0..b.faces.len() as u32 {
                for p in face_interior_points(b, f, 0.5) {
                    if p.z() <= z {
                        continue;
                    }
                    points += 1;
                    let p = Point2::new(p.x(), p.y());
                    let by = all.boundary_distance(p);
                    if all.contains(p) == Inside::Out && by > error + 2.0 * e {
                        bad.push(format!("case {case}, level {k}: {by} mm left out at {p:?}"));
                    }
                    // Nor does the tool centre come nearer than its radius.
                    if let Ok(g) = &grown
                        && (g.contains(p) != Inside::In || g.boundary_distance(p) < 3.0 - 2.0 * e)
                    {
                        bad.push(format!("case {case}, level {k}: too near {p:?}"));
                    }
                }
            }
        }
    }
    Looked {
        levels,
        points,
        open,
        bad,
    }
}
