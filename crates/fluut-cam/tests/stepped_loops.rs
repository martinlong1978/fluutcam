// SPDX-License-Identifier: MIT OR Apache-2.0

//! A picked loop whose edges are not at one height does not say how deep to
//! cut: with the bottom from the selection, nothing is cut until the depth is
//! given (#240).

mod support;

use fluut_cam::calculate;
use fluut_cam::geometry::SetupGeometry;
use fluut_model::Diagnostic;
use fluut_model::project::Toolpath;
use support::cam::{Stock, cuts, end, input_of, run, tool, tp, wire};

const CODE: &str = "cam.geometry.chain_heights";

/// The floor of the parts here is at Z 15, which is the top of the model, and
/// the stock is 20 mm thick.
fn stock() -> Stock {
    Stock::new([0.0; 3], [60.0, 40.0, 20.0]).model(0.0, 15.0)
}

const CURVES: &str = "[geometry]\ndrive_curves = [{ body = \"b-w\" }]\n";

/// The 2-D types that cut to a bottom height.
const KINDS: [(&str, &str); 4] = [
    ("pocket_2d", "step_down = 5\n"),
    ("optimised_load_2d", "step_down = 5\noptimal_load = 1.5\n"),
    ("contour_2d", "step_down = 5\n"),
    ("trace", "step_down = 5\n"),
];

fn toolpath(kind: &str, passes: &str) -> Toolpath {
    tp(kind, "f6", &format!("{CURVES}[passes]\n{passes}"))
}

fn result(g: &SetupGeometry, t: &Toolpath) -> Result<f64, Vec<Diagnostic>> {
    let tool = tool(t.tool.split('#').nth(1).unwrap());
    let r = calculate(&input_of(g, t, &tool, stock(), None)).map_err(|e| e.diagnostics())?;
    Ok(cuts(&r)
        .iter()
        .map(|s| end(s).z())
        .fold(f64::INFINITY, f64::min))
}

fn refused(g: &SetupGeometry, t: &Toolpath) -> Diagnostic {
    let d = match result(g, t) {
        Ok(z) => panic!("cut down to Z {z}"),
        Err(d) => d,
    };
    let found = d.iter().find(|d| d.code == CODE);
    found.unwrap_or_else(|| panic!("{d:?}")).clone()
}

/// A floor at Z 15 with a round channel 6.35 mm deep that runs out through
/// the wall at X 45: the loop goes down round the end of the channel.
fn channel() -> SetupGeometry {
    wire(&[
        [5.0, 5.0, 15.0],
        [45.0, 5.0, 15.0],
        [45.0, 16.0, 15.0],
        [45.0, 17.5, 10.5],
        [45.0, 20.0, 8.65],
        [45.0, 22.5, 10.5],
        [45.0, 24.0, 15.0],
        [45.0, 35.0, 15.0],
        [5.0, 35.0, 15.0],
        [5.0, 5.0, 15.0],
    ])
}

#[test]
fn a_loop_round_the_end_of_a_channel_is_not_cut() {
    for (kind, passes) in KINDS {
        let d = refused(&channel(), &toolpath(kind, passes));
        assert!(d.is_error(), "{kind}");
        assert_eq!(d.field.as_deref(), Some("heights.bottom"), "{kind}");
        // Both heights, and both as offsets from Model top to copy.
        for part in [
            "between Z 8.650 and Z 15.000",
            "Model top",
            "0.000 mm",
            "-6.350 mm",
        ] {
            assert!(d.message.contains(part), "{kind}: {part}: {}", d.message);
        }
        // Where: the lowest of it.
        assert!(d.message.contains("(45.000, "), "{kind}: {}", d.message);
        assert!(!d.marks.places.is_empty(), "{kind}");
    }
}

/// The offsets of the message are the ones that work.
#[test]
fn a_typed_bottom_cuts_the_loop_of_the_channel_to_it() {
    for (kind, passes) in KINDS {
        for (offset, z) in [("0.000", 15.0), ("-6.350", 8.65)] {
            let t = tp(
                kind,
                "f6",
                &format!(
                    "{CURVES}[heights]\nbottom = {{ ref = \"model_top\", offset = {offset} }}\n\
                     [passes]\n{passes}"
                ),
            );
            let low = result(&channel(), &t).unwrap_or_else(|d| panic!("{kind}: {d:?}"));
            assert!((low - z).abs() < 1e-6, "{kind}: {low}, not {z}");
        }
    }
}

/// An offset on the selection does not say how deep either.
#[test]
fn an_offset_from_the_selection_is_refused_too() {
    let t = tp(
        "pocket_2d",
        "f6",
        &format!("{CURVES}[heights]\nbottom = {{ ref = \"selection\", offset = 2 }}\n"),
    );
    refused(&channel(), &t);
}

/// Trace that follows the curve in height is meant for such a loop.
#[test]
fn trace_along_the_curve_keeps_following_it() {
    let t = toolpath("trace", "depth_mode = \"curve\"\ncurve_depth = 1\n");
    let low = result(&channel(), &t).unwrap();
    assert!((low - 7.65).abs() < 1e-6, "{low}");
}

/// V-carving takes the surface that it cuts into from the selection.
#[test]
fn a_carving_of_a_stepped_loop_is_refused() {
    let t = tp(
        "engrave",
        "v90",
        &format!(
            "{CURVES}[heights]\ntop = {{ ref = \"selection\", offset = 0 }}\n[passes]\n\
             max_depth = 2\n"
        ),
    );
    let d = refused(&channel(), &t);
    assert_eq!(d.field.as_deref(), Some("heights.top"), "{}", d.message);
    let t = tp(
        "engrave",
        "v90",
        &format!(
            "{CURVES}[heights]\ntop = {{ ref = \"model_top\", offset = 0 }}\n[passes]\n\
             max_depth = 2\n"
        ),
    );
    let low = result(&channel(), &t).unwrap();
    assert!(low >= 13.0 - 1e-6, "{low}");
}

/// A circle of two halves at different heights is not a hole of that depth.
#[test]
fn a_circle_of_two_heights_is_not_a_hole() {
    use fluut_cam::geometry::BodyGeom;
    use fluut_geom::{Curve3, Frame, Interval, Point3, Vec3};
    let mut g = wire(&[[0.0; 3], [1.0, 0.0, 0.0]]);
    let half = |z: f64, from: f64, radius: f64| {
        let f = Frame::new(
            Point3::new(20.0, 20.0, z),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(1.0, 0.0, 0.0),
        )
        .unwrap();
        fluut_topo::WireCurve {
            curve: Curve3::circle(f, radius).unwrap(),
            range: Interval {
                lo: from,
                hi: from + std::f64::consts::PI,
            },
        }
    };
    for (kind, id, radius) in [("drill", "d5", 2.5), ("bore", "f6", 8.0)] {
        let BodyGeom::Wire(w) = &mut g.bodies[0].geom else {
            unreachable!()
        };
        w.curves = vec![
            half(15.0, 0.0, radius),
            half(8.0, std::f64::consts::PI, radius),
        ];
        let d = refused(&g, &tp(kind, id, CURVES));
        assert_eq!(d.field.as_deref(), Some("heights.bottom"), "{kind}");
        assert!(d.message.contains("-7.000 mm"), "{kind}: {}", d.message);
    }
}

/// Edges that real CAD files have a few micrometres off are one height.
#[test]
fn a_loop_a_few_micrometres_off_is_level() {
    let g = wire(&[
        [5.0, 5.0, 15.0],
        [45.0, 5.0, 14.996],
        [45.0, 35.0, 15.0],
        [5.0, 35.0, 15.0],
        [5.0, 5.0, 15.0],
    ]);
    for (kind, passes) in KINDS {
        let low = result(&g, &toolpath(kind, passes)).unwrap_or_else(|d| panic!("{kind}: {d:?}"));
        assert!((low - 14.996).abs() < 1e-6, "{kind}: {low}");
    }
}

/// A coarse machining tolerance does not let a step through.
#[test]
fn a_coarse_tolerance_does_not_hide_a_step() {
    let g = wire(&[
        [5.0, 5.0, 15.0],
        [45.0, 5.0, 14.5],
        [45.0, 35.0, 15.0],
        [5.0, 35.0, 15.0],
        [5.0, 5.0, 15.0],
    ]);
    let t = toolpath("pocket_2d", "machining_tolerance = 1\n");
    refused(&g, &t);
}

/// A number below `n` (splitmix64).
fn roll(state: &mut u64, n: u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (z ^ (z >> 31)) % n
}

/// Rectangles whose sides are in pieces at random heights, stepped or
/// sloping: without a typed bottom nothing is ever cut below the highest
/// edge.
#[test]
fn no_stepped_loop_is_cut_below_its_highest_edge() {
    let (mut refusals, mut cut) = (0, 0);
    for case in 0..60 {
        let mut seed = 240 + case;
        let level = roll(&mut seed, 3) == 0;
        let slopes = roll(&mut seed, 2) == 0;
        let corners = [[5.0, 5.0], [45.0, 5.0], [45.0, 35.0], [5.0, 35.0]];
        let mut plan = Vec::new();
        for (i, a) in corners.iter().enumerate() {
            let b = corners[(i + 1) % 4];
            let n = 1 + roll(&mut seed, 3);
            for k in 0..n {
                let f = k as f64 / n as f64;
                plan.push([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]);
            }
        }
        let z = |seed: &mut u64| {
            if level {
                15.0 - 0.001 * roll(seed, 5) as f64
            } else {
                15.0 - 0.5 * roll(seed, 16) as f64
            }
        };
        let mut pts: Vec<[f64; 3]> = Vec::new();
        for p in &plan {
            let h = z(&mut seed);
            // A step: down or up at this corner.
            if let (false, Some(last)) = (slopes, pts.last().copied()) {
                pts.push([p[0], p[1], last[2]]);
                if (last[2] - h).abs() < 1e-9 {
                    pts.pop();
                }
            }
            pts.push([p[0], p[1], h]);
        }
        let first = pts[0];
        if !slopes {
            let last = pts[pts.len() - 1][2];
            if (last - first[2]).abs() > 1e-9 {
                pts.push([first[0], first[1], last]);
            }
        }
        pts.push(first);
        let hi = pts.iter().map(|p| p[2]).fold(f64::NEG_INFINITY, f64::max);
        let lo = pts.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
        let g = wire(&pts);
        let (kind, passes) = KINDS[case as usize % KINDS.len()];
        match result(&g, &toolpath(kind, passes)) {
            Ok(z) => {
                assert!(z >= hi - 0.01, "case {case} {kind}: {z}, edges {lo}..{hi}");
                assert!(hi - lo <= 0.01, "case {case} {kind}: edges {lo}..{hi}");
                cut += 1;
            }
            Err(d) => {
                assert!(d.iter().any(|d| d.code == CODE), "case {case}: {d:?}");
                assert!(hi - lo > 0.01, "case {case} {kind}: {d:?}");
                refusals += 1;
                // With the depth typed it is calculated.
                let t = tp(
                    kind,
                    "f6",
                    &format!(
                        "{CURVES}[heights]\nbottom = {{ ref = \"model_top\", offset = -2 }}\n\
                         [passes]\n{passes}"
                    ),
                );
                run(&g, &t, stock());
            }
        }
    }
    assert!(refusals >= 25 && cut >= 10, "{refusals} refused, {cut} cut");
}
