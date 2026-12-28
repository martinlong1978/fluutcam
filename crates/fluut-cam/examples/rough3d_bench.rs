// SPDX-License-Identifier: MIT OR Apache-2.0

//! Whole 3-D roughs on the test parts, with and without overhangs, and the
//! part of the time that looking for overhangs takes (#124):
//! `cargo run -p fluut-cam --release --example rough3d_bench`.
//!
//! Per case: the best wall time of three, the time of looking for the
//! overhangs of every level, the levels, the length
//! of the cuts and a hash of the result. The hash tells whether two versions
//! of the code give the same toolpath. `RB_PARTS=dome,plate` picks parts, and
//! `RB_ALL=1` runs `optimised_load_3d` too, which spends seconds per part on
//! its own passes.

#[path = "../tests/support/mod.rs"]
mod support;

use fluut_cam::cutter::synth::sculpted;
use fluut_cam::geometry::{BodyGeom, SetupBody, SetupGeometry};
use fluut_cam::overhang::Above;
use fluut_cam::region::Region2;
use fluut_cam::{Generated, StrategyInput, calculate};
use fluut_geom::{Affine, Point3, Rigid, Vec3};
use fluut_model::project::SetupKind;
use fluut_topo::synth;
use std::hash::{Hash, Hasher};
use std::time::Instant;
use support::cam::{Stock, cut_levels, cuts, load, tool, tp};
use support::step;
use support::turned;

/// The part turned by `deg` about the line along X through its middle, as an
/// indexed Setup has it.
fn turned_by(g: &SetupGeometry, deg: f64) -> SetupGeometry {
    let bb = g.bounds(0.1);
    let c = bb.min.lerp(bb.max, 0.5);
    let rot = glam::DQuat::from_rotation_x(deg.to_radians());
    let turn = Rigid::from_rotation_translation(rot, Vec3::ZERO);
    let a = Rigid::from_rotation_translation(rot, c - turn.apply_point(c));
    let a = Affine::from_rigid(&a);
    SetupGeometry::transformed(&g.bodies, &a).unwrap()
}

fn mesh(t: &[synth::Tri]) -> SetupGeometry {
    let bodies = fluut_topo::mesh::to_breps(&synth::mesh(t))
        .into_iter()
        .map(|mut b| {
            fluut_topo::pcurve::compute(&mut b);
            SetupBody {
                id: "b-1".into(),
                geom: BodyGeom::Brep(b),
            }
        })
        .collect();
    SetupGeometry { bodies }
}

/// A block of 60 × 60 mm with a wavy top of `2 n²` triangles and no
/// overhang.
fn relief(n: usize) -> Vec<synth::Tri> {
    let h = 60.0 / n as f64;
    let p = |i: usize, j: usize, top: bool| {
        let (x, y) = (i as f64 * h, j as f64 * h);
        let z = 14.0 + 4.0 * libm::sin(0.2 * x) * libm::cos(0.17 * y);
        Point3::new(x, y, if top { z } else { 0.0 })
    };
    let mut t = Vec::new();
    for i in 0..n {
        for j in 0..n {
            for top in [true, false] {
                let q = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
                let [a, b, c, d] = q.map(|(i, j)| p(i, j, top));
                t.extend(if top {
                    [[a, b, c], [a, c, d]]
                } else {
                    [[a, c, b], [a, d, c]]
                });
            }
        }
        for (a, b) in [
            ((i, 0), (i + 1, 0)),
            ((n, i), (n, i + 1)),
            ((i + 1, n), (i, n)),
            ((0, i + 1), (0, i)),
        ] {
            let (lo_a, lo_b) = (p(a.0, a.1, false), p(b.0, b.1, false));
            let (hi_a, hi_b) = (p(a.0, a.1, true), p(b.0, b.1, true));
            t.push([lo_a, lo_b, hi_b]);
            t.push([lo_a, hi_b, hi_a]);
        }
    }
    t
}

fn hash(r: &Generated) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    for s in r.result.segments() {
        for p in [s.start(), s.end()].into_iter().flatten() {
            for v in [p.xyz.x(), p.xyz.y(), p.xyz.z()] {
                v.to_bits().hash(&mut h);
            }
        }
    }
    h.finish()
}

fn main() {
    let brep = |b| SetupGeometry {
        bodies: vec![SetupBody {
            id: "b-s".into(),
            geom: BodyGeom::Brep(b),
        }],
    };
    let o = [0.0; 3];
    let parts: Vec<(&str, SetupGeometry)> = vec![
        ("pocket_block", load(&step::pocket_block(o))),
        ("ridge", load(&step::ridge(o))),
        ("plate", load(&step::plate(o))),
        ("holes", load(&step::holes(o))),
        ("dome", load(&step::dome(o))),
        ("two_sided", load(&step::two_sided(o))),
        ("mushroom", turned::mushroom().geometry),
        ("sloped_lip", turned::sloped_lip().geometry),
        ("round_lip", turned::round_lip().geometry),
        ("ball", turned::ball_on_a_stem().geometry),
        ("two_sided 30", turned_by(&load(&step::two_sided(o)), 30.0)),
        ("two_sided 45", turned_by(&load(&step::two_sided(o)), 45.0)),
        ("dome 45", turned_by(&load(&step::dome(o)), 45.0)),
        ("holes 90", turned_by(&load(&step::holes(o)), 90.0)),
        ("mesh block", mesh(&synth::pocket_block())),
        ("mesh relief", mesh(&relief(120))),
        ("mesh ball", mesh(&synth::sphere(15.0, 120))),
    ];
    let pick = std::env::var("RB_PARTS").ok();
    println!("part            type                 ms   overhangs ms  levels  cut mm  hash");
    for (name, g) in &parts {
        if pick
            .as_ref()
            .is_some_and(|p| !p.split(',').any(|x| x == *name))
        {
            continue;
        }
        let bb = g.bounds(0.01);
        let stock = Stock::new(
            [bb.min.x() - 5.0, bb.min.y() - 5.0, bb.min.z()],
            [bb.max.x() + 5.0, bb.max.y() + 5.0, bb.max.z() + 1.0],
        )
        .model(bb.min.z(), bb.max.z());
        let kinds = ["pocket_3d", "optimised_load_3d"];
        for kind in &kinds[..if std::env::var("RB_ALL").is_ok() {
            2
        } else {
            1
        }] {
            let load = if *kind == "pocket_3d" {
                ""
            } else {
                "optimal_load = 1.5\n"
            };
            let passes = format!("[passes]\nstep_down = 3\nstock_to_leave = 0.3\n{load}");
            let t = tp(kind, "f6", &passes);
            let tool = tool("f6");
            let input = StrategyInput {
                toolpath: &t,
                geometry: g,
                tool: &tool,
                material: Some("MDF"),
                setup_kind: SetupKind::ThreeAxis,
                env: stock.env(),
                stock: Some(stock.aabb()),
                to_work: Affine::identity(),
                machine: None,
                post: None,
                in_process: None,
                flat_of: None,
                inlay: None,
                rotary: None,
                monitor: None,
            };
            let mut best = f64::INFINITY;
            let mut out = None;
            for _ in 0..3 {
                let t0 = Instant::now();
                out = Some(calculate(&input));
                best = best.min(t0.elapsed().as_secs_f64());
            }
            let r = match out.unwrap() {
                Ok(r) => r,
                Err(e) => {
                    println!("{name:<15} {kind:<18} {:?}", e.diagnostics());
                    continue;
                }
            };
            let levels = cut_levels(&r);
            let t0 = Instant::now();
            let floor = levels.last().copied().unwrap_or(0.0) - 0.3;
            let mut above = Above::new(g, floor, 5e-4).unwrap();
            for z in &levels {
                above.down_to(z - 0.3, &Region2::empty()).unwrap();
            }
            println!(
                "{name:<15} {kind:<18} {:>8.1} {:>8.2} {:>8} {:>9.0}  {:016x}",
                1e3 * best,
                1e3 * t0.elapsed().as_secs_f64(),
                levels.len(),
                cuts(&r).iter().map(|s| s.length()).sum::<f64>(),
                hash(&r)
            );
        }
    }
    // Open sheets of free-form faces have no sections to rough by: the time
    // to look at each face for overhangs only.
    for n in [8, 24] {
        let g = brep(sculpted(n, 80.0, 24));
        let t0 = Instant::now();
        Above::new(&g, f64::NEG_INFINITY, 5e-4).unwrap();
        println!(
            "{} free-form faces: {:.1} ms",
            n * n,
            1e3 * t0.elapsed().as_secs_f64()
        );
    }
}
