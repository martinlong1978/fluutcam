// SPDX-License-Identifier: MIT OR Apache-2.0

//! Lips and other overhangs in 3-D roughing (#124): the tool keeps clear of
//! everything the part has above a level, at any height, not only of its
//! sections at the levels.

mod support;

use fluut_cam::geometry::SetupGeometry;
use fluut_cam::{Generated, StrategyInput, calculate};
use fluut_geom::Affine;
use fluut_model::project::SetupKind;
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
