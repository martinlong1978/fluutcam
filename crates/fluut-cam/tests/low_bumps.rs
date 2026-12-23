// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the lines `horizontal` and `contour` look for walls on can miss
//! (#161): a bump on a flat much lower than the corner radius of the tool,
//! and a pocket between walls with little room for the middle of the tool.
//! How far the tool is in the part is measured on the polygons the parts are
//! made of.

mod support;

use fluut_cam::Generated;
use fluut_cam::cutter::synth::Lcg;
use fluut_cam::geometry::SetupGeometry;
use fluut_geom::Point3;
use fluut_path::Motion;
use support::blocks::along;
use support::cam::{Stock, codes, cuts, named, run, tool, tp, wire};
use support::prisms::{Cuts, Prism, Prisms, embossed};

/// The machining tolerance, the most a tool may go into the part.
const TOL: f64 = 0.01;

fn plate() -> Prism {
    Prism::block([30.0, 22.5], 60.0, 45.0, 0.0, 4.0)
}

fn stock() -> Stock {
    Stock::new([0.0, 0.0, 0.0], [60.0, 45.0, 20.0])
}

fn toolpath(g: &SetupGeometry, kind: &str, tl: &str, passes: &str) -> Generated {
    toolpath_in(g, kind, tl, "", passes)
}

fn toolpath_in(g: &SetupGeometry, kind: &str, tl: &str, geo: &str, passes: &str) -> Generated {
    let t = tp(
        kind,
        tl,
        &format!(
            "[geometry]\n{geo}[passes]\n{passes}[linking]\nretract = \"stay_down\"\n\
             lead_in = {{ kind = \"none\" }}\nlead_out = {{ kind = \"none\" }}\n"
        ),
    );
    run(g, &t, stock())
}

/// How far the cuts of `r` at `z` pass from `p`, in XY.
fn from_cuts(r: &Generated, z: f64, p: [f64; 2]) -> f64 {
    let mut near = f64::INFINITY;
    along(r, |q, m| {
        if m == Motion::Cut && (q.z() - z).abs() < 1e-6 {
            near = near.min(libm::hypot(q.x() - p[0], q.y() - p[1]));
        }
    });
    near
}

/// `horizontal` over the plate with `bumps` on it: no bump is cut by more
/// than the tolerance, and the flat is cut wherever the tool clears them.
fn assert_round_bumps(name: &str, bumps: &[Prism], tl: &str) {
    let mut v = vec![plate()];
    v.extend_from_slice(bumps);
    let part = Prisms(v);
    let g = part.geometry();
    let t = tool(tl);
    let (r, corner) = (t.radius(), t.corner_radius());
    for pattern in ["offset", "raster"] {
        let passes = format!("stepover = {}\npattern = \"{pattern}\"\n", 0.4 * r);
        let res = toolpath(&g, "horizontal", tl, &passes);
        let (deep, at) = part.worst_gouge(&res, r, corner);
        assert!(deep <= TOL, "{name} {pattern}: {deep:.4} in it at {at:?}");
        // Other than on the settings: a ball on a flat, a wide stepover.
        let told = (codes(&res).into_iter()).filter(|c| !c.starts_with("param."));
        assert_eq!(told.collect::<Vec<_>>(), [""; 0], "{name} {pattern}");
        // Beside each bump, just clear of it, the tool goes past.
        for b in bumps {
            for p in b.round(r + 0.2, 1.0) {
                let on = -plate().distance(p[0], p[1]) > r + 0.05;
                if on && part.gouge(Point3::new(p[0], p[1], 3.99), r + 0.1, corner) <= 0.0 {
                    let d = from_cuts(&res, 4.0, p);
                    assert!(d <= 0.4 * r, "{name} {pattern}: not cut at {p:?}, {d}");
                }
            }
        }
    }
}

#[test]
fn a_ball_goes_round_a_low_bump() {
    for (tl, r) in [("b2", 1.0), ("b6", 3.0), ("b12", 6.0)] {
        for high in [0.5, 0.1, 0.05, 0.02, 0.012] {
            for (x, y) in [(20.3, 21.1), (31.7, 14.6)] {
                let b = Prism::block([x, y], 0.1, 0.1, 20.0, 4.0 + high);
                assert_round_bumps(&format!("{tl} {high} at {x}"), &[b], tl);
            }
        }
        // As wide as the tool.
        let b = Prism::block([30.0, 20.0], 2.0 * r, 1.0, 30.0, 4.03);
        assert_round_bumps(&format!("{tl} wide"), &[b], tl);
    }
}

#[test]
fn a_bull_nose_tool_goes_round_a_low_bump() {
    for tl in ["r6", "r6b"] {
        for high in [0.1, 0.03, 0.012] {
            for (x, y) in [(20.3, 21.1), (31.7, 14.6)] {
                let b = Prism::block([x, y], 0.1, 0.1, 20.0, 4.0 + high);
                assert_round_bumps(&format!("{tl} {high} at {x}"), &[b], tl);
            }
        }
    }
}

#[test]
fn a_low_bump_on_the_edge_of_the_area() {
    // The bump is outside the area of the tool centre, or on its edge: the
    // way over it comes in over the edge only.
    for y in [2.4, 2.7, 3.0, 3.2, 3.5] {
        let b = Prism::block([25.3, y], 0.1, 0.1, 0.0, 4.1);
        assert_round_bumps(&format!("at {y}"), &[b], "b6");
    }
    // Beside a wall.
    for x in [23.5, 23.8, 24.3] {
        let wall = Prism::block([30.0, 20.0], 6.0, 20.0, 0.0, 12.0);
        let b = Prism::block([x, 20.0], 0.1, 0.1, 0.0, 4.1);
        assert_round_bumps(&format!("beside a wall at {x}"), &[wall, b], "b6");
    }
}

#[test]
fn a_wall_that_just_reaches_over_the_boundary() {
    // The tool on the boundary is up to 0.04 mm in the wall, over a length of
    // 1 mm: less than the lines are apart.
    let ring = [
        [10.0, 8.0],
        [40.0, 8.0],
        [40.0, 31.0],
        [10.0, 31.0],
        [10.0, 8.0],
    ];
    let geo = "boundary = { curves = [{ body = \"b-w\" }], tool_containment = \"centre\" }\n";
    for i in 0..6 {
        let y = 15.0 + 0.25 * f64::from(i);
        let post = Prism::block([10.04 - 3.05, y], 0.1, 0.1, 0.0, 12.0);
        let part = Prisms(vec![plate(), post]);
        let mut g = part.geometry();
        g.bodies
            .extend(wire(&ring.map(|[x, y]| [x, y, 25.0])).bodies);
        let r = toolpath_in(&g, "horizontal", "f6", geo, "stepover = 2\n");
        let (deep, at) = part.worst_gouge(&r, 3.0, 0.0);
        assert!(deep <= TOL, "{y}: {deep:.4} at {at:?}");
        assert!(from_cuts(&r, 4.0, [10.0, 25.0]) <= 0.5);
    }
}

/// Four walls round a pocket `w` × `d` about (30.3, 22.1), turned by `deg`.
fn pocket(w: f64, d: f64, deg: f64) -> Prisms {
    let (s, c) = libm::sincos(deg.to_radians());
    let at = |x: f64, y: f64| [30.3 + x * c - y * s, 22.1 + x * s + y * c];
    let t = 4.0;
    let long = w + 2.0 * t;
    let (x, y) = (0.5 * (w + t), 0.5 * (d + t));
    Prisms(vec![
        plate(),
        Prism::block(at(0.0, -y), long, t, deg, 12.0),
        Prism::block(at(0.0, y), long, t, deg, 12.0),
        Prism::block(at(-x, 0.0), t, d, deg, 12.0),
        Prism::block(at(x, 0.0), t, d, deg, 12.0),
    ])
}

#[test]
fn a_pocket_little_wider_than_the_tool_is_cut_or_named() {
    let mid = [30.3, 22.1];
    for deg in [0.0, 17.0] {
        for (w, d) in [
            (7.4, 7.4),
            (7.0, 6.7),
            (6.4, 6.4),
            (12.0, 6.3),
            (6.3, 12.0),
            (6.2, 6.2),
            (6.1, 6.1),
            (6.03, 6.03),
        ] {
            let part = pocket(w, d, deg);
            let g = part.geometry();
            for (kind, passes) in [
                ("horizontal", "stepover = 2\n"),
                ("contour", "step_down = 3\n"),
            ] {
                let name = format!("{kind} {w} by {d} at {deg}°");
                let r = toolpath(&g, kind, "f6", passes);
                let deep = part.deepest(&r, 3.0, 0.0).0;
                assert!(deep <= TOL, "{name}: {deep}");
                let near = 0.5 * w.max(d) - 3.0 + 0.01;
                let cut = from_cuts(&r, 4.0, mid) <= near;
                assert!(
                    cut || named(&r, mid, near),
                    "{name}: left with no message, {:?}",
                    r.diagnostics
                );
                // Only the pocket next to nothing wide may be left.
                assert!(cut || w.min(d) < 6.05, "{name}: {:?}", r.diagnostics);
            }
        }
    }
}

#[test]
fn a_pocket_of_one_body_is_cut_or_named() {
    // A dent in the plate, a little wider than the tool.
    for w in [7.0, 6.3, 6.1, 6.01, 6.001] {
        let (x, y, h) = (30.3, 22.1, 0.5 * w);
        let ring = [
            [x - h, y - h],
            [x + h, y - h],
            [x + h, y + h],
            [x - h, y + h],
        ];
        let g = embossed(&ring, -1.0, 0.0);
        let r = toolpath(&g, "horizontal", "f6", "stepover = 2\n");
        let cut = from_cuts(&r, 3.0, [x, y]) <= h - 3.0 + 1e-3;
        assert!(
            cut || named(&r, [x, y], h - 3.0 + 0.01),
            "{w}: left with no message, {:?}",
            r.diagnostics
        );
    }
}

#[test]
fn flats_a_little_apart_are_cut_at_the_higher() {
    // Two plates that meet, one higher by less than the model tolerance of
    // the file: they are one flat.
    let a = Prism::new(&[[0.0, 0.0], [30.0, 0.0], [30.0, 45.0], [0.0, 45.0]], 4.0);
    let b = Prism::new(
        &[[30.0, 0.0], [60.0, 0.0], [60.0, 45.0], [30.0, 45.0]],
        4.05,
    );
    let part = Prisms(vec![a, b]);
    let mut g = part.geometry();
    for x in &mut g.bodies {
        if let fluut_cam::geometry::BodyGeom::Brep(b) = &mut x.geom {
            b.tol_model = 0.1;
        }
    }
    let r = toolpath(&g, "horizontal", "f6", "stepover = 2\n");
    assert!(!cuts(&r).is_empty());
    let deep = part.worst_gouge(&r, 3.0, 0.0).0;
    assert!(deep <= TOL, "{deep}");
    for x in [10.0, 50.0] {
        assert!(from_cuts(&r, 4.05, [x, 20.0]) <= 3.0, "not cut at {x}");
    }
}

#[test]
fn a_flat_that_slopes_within_the_tolerance() {
    // The slope of a plane that still counts as level, over a long part, with
    // a bump at its low end and one at its high end.
    let low = Prism::block([30.0, 20.0], 1.0, 1.0, 0.0, 4.05);
    let high = Prism::block([570.0, 20.0], 1.0, 1.0, 0.0, 4.05);
    let slope = 4e-5;
    let mut g = Prisms(vec![low.clone(), high.clone()]).geometry();
    g.bodies
        .push(support::prisms::sloped(600.0, 45.0, 4.0, slope));
    let t = tp(
        "horizontal",
        "b6",
        "[passes]\nstepover = 2\n[linking]\nretract = \"stay_down\"\n",
    );
    let r = run(&g, &t, Stock::new([0.0; 3], [600.0, 45.0, 20.0]));
    let bumps = Prisms(vec![low, high]);
    let mut n = 0;
    along(&r, |p, m| {
        n += usize::from(m == Motion::Cut);
        let into = 4.0 + slope * (p.x() + 3.0).min(600.0) - p.z();
        assert!(into <= TOL, "{into} in the flat at {p:?}");
        assert!(bumps.gouge(p, 3.0, 3.0) <= TOL, "in a bump at {p:?}");
    });
    assert!(n > 1000);
}

/// Low bumps of any shape and height on the plate, most of them far lower
/// than a line along X every half radius can see, and up to two walls.
fn random_part(rng: &mut Lcg) -> Prisms {
    let mut v = vec![plate()];
    let mut u = |a: f64, b: f64| a + (b - a) * rng.uniform();
    for _ in 0..u(2.0, 7.0) as usize {
        // 0.005 mm to 1 mm high, small ones as often as large ones.
        let top = 4.0 + 0.005 * libm::pow(200.0, u(0.0, 1.0));
        let wide = 0.02 * libm::pow(500.0, u(0.0, 1.0));
        let deep = 0.02 * libm::pow(500.0, u(0.0, 1.0));
        let at = [u(0.5, 59.5), u(0.5, 44.5)];
        v.push(Prism::block(at, wide, deep, u(0.0, 90.0), top));
    }
    for _ in 0..u(0.0, 3.0) as usize {
        let (at, top) = ([u(5.0, 55.0), u(5.0, 40.0)], u(6.0, 15.0));
        let (w, d) = (u(2.0, 20.0), u(2.0, 20.0));
        v.push(Prism::block(at, w, d, u(0.0, 90.0), top));
    }
    Prisms(v)
}

/// `horizontal` on random parts with low bumps. The four tests below run a
/// quarter each, side by side; `BUMP_CASES` sets how many each takes.
fn random_bumps(part_of: usize) {
    let env = |k: &str, d: usize| std::env::var(k).map_or(d, |n| n.parse().unwrap());
    let (cases, only) = (env("BUMP_CASES", 14), env("BUMP_ONLY", usize::MAX));
    let mut bad = Vec::new();
    let mut worst: f64 = 0.0;
    for n in 0..cases {
        let case = 4 * n + part_of;
        if only != usize::MAX && case != only {
            continue;
        }
        let mut rng = Lcg(161 + 1000 * case as u64);
        rng.uniform();
        let tl = ["b2", "b6", "b12", "r6b", "f6", "r6", "f3"][n % 7];
        let t = tool(tl);
        let (r, corner) = (t.radius(), t.corner_radius());
        let part = random_part(&mut rng);
        let mut g = part.geometry();
        // A boundary for the middle of the tool in a quarter of the parts, and
        // stock to leave on the walls in another.
        let edge = (rng.uniform() < 0.25).then(|| {
            let (x, y) = (2.0 + 25.0 * rng.uniform(), 2.0 + 18.0 * rng.uniform());
            let (w, d) = (12.0 + 18.0 * rng.uniform(), 10.0 + 12.0 * rng.uniform());
            [x, y, x + w, y + d]
        });
        let mut geo = String::new();
        if let Some([x0, y0, x1, y1]) = edge {
            let ring = [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]];
            g.bodies
                .extend(wire(&ring.map(|[x, y]| [x, y, 25.0])).bodies);
            geo += "boundary = { curves = [{ body = \"b-w\" }], tool_containment = \"centre\" }\n";
        }
        let leave = if edge.is_none() && rng.uniform() < 0.3 {
            "stock_to_leave = 0.2\nstock_to_leave_axial = 0\n"
        } else {
            ""
        };
        let pattern = ["offset", "raster"][(2.0 * rng.uniform()) as usize];
        let passes = format!(
            "stepover = {}\npattern = \"{pattern}\"\npass_angle_deg = {:.1}\n{leave}",
            0.4 * r,
            90.0 * rng.uniform()
        );
        let name = format!("case {case} {tl} {pattern} {edge:?} {leave:?}");
        let res = toolpath_in(&g, "horizontal", tl, &geo, &passes);
        let (deep, at) = part.worst_gouge(&res, r, corner);
        worst = worst.max(deep);
        if deep > TOL + 1e-9 {
            bad.push(format!("{name}: {deep:.4} in the part at {at:?}"));
        }
        let told: Vec<_> = (codes(&res).into_iter())
            .filter(|c| !c.starts_with("param."))
            .collect();
        if !told.is_empty() {
            bad.push(format!("{name}: {:?}", res.diagnostics));
        }
        // What the tool clears is cut.
        let lines = Cuts::at(&res, 4.0);
        let mut left = None;
        for i in 0..120 {
            for j in 0..90 {
                let p = [0.25 + 0.5 * f64::from(i), 0.25 + 0.5 * f64::from(j)];
                let in_edge = edge.is_none_or(|[x0, y0, x1, y1]| {
                    p[0] > x0 + 0.05 && p[0] < x1 - 0.05 && p[1] > y0 + 0.05 && p[1] < y1 - 0.05
                });
                if in_edge
                    && leave.is_empty()
                    && -plate().distance(p[0], p[1]) > r + 0.05
                    && part.gouge(Point3::new(p[0], p[1], 4.0), r + 0.05, corner) <= 0.0
                    && lines.distance(p) > r
                {
                    left = Some(p);
                }
            }
        }
        if let Some(p) = left {
            bad.push(format!("{name}: not cut at {p:?}"));
        }
    }
    println!("{cases} parts, deepest {worst:.5} mm");
    assert!(
        bad.is_empty(),
        "{} of {cases}:\n{}",
        bad.len(),
        bad.join("\n")
    );
}

#[test]
fn random_low_bumps_a() {
    random_bumps(0);
}

#[test]
fn random_low_bumps_b() {
    random_bumps(1);
}

#[test]
fn random_low_bumps_c() {
    random_bumps(2);
}

#[test]
fn random_low_bumps_d() {
    random_bumps(3);
}
