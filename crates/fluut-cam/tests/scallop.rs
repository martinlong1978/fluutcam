// SPDX-License-Identifier: MIT OR Apache-2.0

//! `scallop` (D09 §4.7, D15b §5.4) on the dome's hemisphere and the ridge:
//! the 3-D stepover, loop order and travel direction,
//! `continuous`, slope limits, codes, gouges and translation invariance.

mod support;

use fluut_geom::{Point3, Surface};
use fluut_path::Motion;
use support::finish::*;
use support::step;

fn on_sphere(tool: &str, passes: &str) -> fluut_model::project::Toolpath {
    let g = dome();
    let sphere = faces_where(&g, |s| matches!(s, Surface::Sphere { .. }));
    tp(
        "scallop",
        tool,
        &format!(
            "[geometry]\ndrive_faces = [{{ face = \"{}\" }}]\n[passes]\n{passes}\n",
            sphere[0]
        ),
    )
}

fn ridge() -> fluut_cam::geometry::SetupGeometry {
    load_step(&step::ridge([0.0; 3]))
}

/// On the cylinder that is the top of the ridge.
fn on_ridge(tool: &str, passes: &str) -> fluut_model::project::Toolpath {
    let g = ridge();
    let cyl = faces_where(&g, |s| matches!(s, Surface::Cylinder { .. }));
    tp(
        "scallop",
        tool,
        &format!(
            "[geometry]\ndrive_faces = [{{ face = \"{}\" }}]\n[passes]\n{passes}\n",
            cyl[0]
        ),
    )
}

/// The distance in space from `p` to the line `l`.
fn away(p: Point3, l: &[Point3]) -> f64 {
    l.windows(2)
        .map(|s| fluut_cam::follow::dist_to_seg(p, s[0], s[1]))
        .fold(f64::INFINITY, f64::min)
}

/// The size of `l` seen from above.
fn width(l: &[Point3]) -> f64 {
    let x = |f: fn(f64, f64) -> f64, d: f64| l.iter().map(|p| p.x()).fold(d, f);
    x(f64::max, f64::NEG_INFINITY) - x(f64::min, f64::INFINITY)
}

#[test]
fn stepover_is_measured_along_the_surface() {
    // The passes on the dome are rings, each a stepover from the one before
    // it in space, so closer together in XY where it is steep.
    let g = dome();
    let s = 1.5;
    let r = run(&g, &on_sphere("b6", &format!("stepover = {s}")));
    let rs = runs(&r);
    assert!(rs.len() > 8);
    // The distance is linear between corners of a mesh.
    let tol = 0.03 * s;
    let mut narrow = f64::INFINITY;
    // The last one or two are what the middle needs.
    for w in rs[..rs.len() - 2].windows(2) {
        assert!(w[1].first() == w[1].last(), "not closed");
        narrow = narrow.min(0.5 * (width(&w[0]) - width(&w[1])));
        for p in &w[1] {
            let d = away(*p, &w[0]);
            assert!((d - s).abs() <= tol, "{p:?}: {d}");
        }
    }
    assert!(narrow < 0.8 * s, "{narrow}");
    assert_no_gouge(&g, &r, &tool("b6"), 0.0, 0.01 + 1e-9);
}

/// Signed area of a closed XY polyline (positive counter-clockwise).
fn area(r: &[Point3]) -> f64 {
    r.windows(2)
        .map(|w| w[0].x() * w[1].y() - w[1].x() * w[0].y())
        .sum::<f64>()
        * 0.5
}

#[test]
fn direction_and_cut_direction() {
    let g = ridge();
    for (dir, cut, sign) in [
        ("outside_in", "climb", -1.0),
        ("outside_in", "conventional", 1.0),
        ("inside_out", "climb", 1.0),
        ("inside_out", "conventional", -1.0),
    ] {
        let r = run(
            &g,
            &on_ridge(
                "b6",
                &format!("stepover = 3\ndirection = \"{dir}\"\ncut_direction = \"{cut}\""),
            ),
        );
        let rs = runs(&r);
        let (first, last) = (width(&rs[0]), width(&rs[rs.len() - 1]));
        let out = dir == "outside_in";
        assert!((first > last + 20.0) == out, "{dir}: {first} {last}");
        for l in rs.iter().filter(|l| l.first() == l.last() && l.len() > 4) {
            assert!(area(l) * sign > 0.0, "{dir} {cut}");
        }
    }
}

#[test]
fn continuous_has_no_retracts() {
    let g = ridge();
    let r = run(&g, &on_ridge("b6", "stepover = 3\ncontinuous = true"));
    assert_eq!(with_motion(&r, Motion::Plunge).len(), 1);
    assert_eq!(with_motion(&r, Motion::Retract).len(), 1);
    assert!(!with_motion(&r, Motion::Link).is_empty());
    assert_no_gouge(&g, &r, &tool("b6"), 0.0, 0.01 + 1e-9);
    let r = run(
        &g,
        &on_ridge("b6", "stepover = 3\n[linking]\nretract = \"full\""),
    );
    assert!(with_motion(&r, Motion::Plunge).len() > 1);
}

#[test]
fn slope_limits() {
    let g = dome();
    let r = run(&g, &on_sphere("b6", "stepover = 2\nmax_slope_deg = 45"));
    let q = reference(&g, &tool("b6"), 0.0);
    let pts = cut_points(&r);
    assert!(!pts.is_empty());
    for p in pts {
        let h = q.drop(p.x(), p.y()).unwrap();
        assert!(h.slope <= 45f64.to_radians() + 1e-6, "{p:?}");
    }
}

#[test]
fn validation_codes() {
    let g = dome();
    codes_pass_fail(
        "param.scallop.stepover_and_scallop",
        &g,
        &on_sphere("b6", "scallop_height = 0.05"),
        &on_sphere("b6", "scallop_height = 0.05\nstepover = 1"),
    );
    codes_pass_fail(
        "param.scallop.scallop.radius",
        &g,
        &on_sphere("r6", "scallop_height = 0.05"),
        &on_sphere("f6", "scallop_height = 0.05"),
    );
    codes_pass_fail(
        "param.scallop.scallop.range",
        &g,
        &on_sphere("r6", "scallop_height = 0.5"),
        &on_sphere("r6", "scallop_height = 1"),
    );
    codes_pass_fail(
        "param.scallop.slope.order",
        &g,
        &on_sphere("b6", "stepover = 3\nmin_slope_deg = 10\nmax_slope_deg = 80"),
        &on_sphere("b6", "stepover = 3\nmin_slope_deg = 80\nmax_slope_deg = 10"),
    );
    codes_pass_fail(
        "param.scallop.slope.range",
        &g,
        &on_sphere("b6", "stepover = 3\nmax_slope_deg = 90"),
        &on_sphere("b6", "stepover = 3\nmax_slope_deg = 95"),
    );
    codes_pass_fail(
        "param.passes.stepover.max",
        &g,
        &on_sphere("b6", "stepover = 6"),
        &on_sphere("b6", "stepover = 6.5"),
    );
    codes_pass_fail(
        "cam.scallop.tool_shape",
        &g,
        &on_sphere("b6", "stepover = 3"),
        &on_sphere("v6", "stepover = 3"),
    );
}

#[test]
fn no_gouges_with_any_tool() {
    let g = dome();
    for id in ["b6", "f6", "r6"] {
        let r = run(
            &g,
            &on_sphere(id, "stepover = 2\n[linking]\nretract = \"stay_down\""),
        );
        assert_no_gouge(&g, &r, &tool(id), 0.0, 0.01 + 1e-9);
    }
}

#[test]
fn translation_invariance() {
    let t = tp(
        "scallop",
        "b6",
        "[passes]\nstepover = 4\ncontinuous = true\n",
    );
    assert_translation_invariant(step::dome, &t);
}
