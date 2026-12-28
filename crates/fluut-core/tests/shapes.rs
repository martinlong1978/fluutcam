// SPDX-License-Identifier: MIT OR Apache-2.0

//! The curves of shapes on a Sheet and what is cut of them (D19 §3.3, #139):
//! exact sizes, true arcs up to the G-code, and ids that stay.

use fluut_cam::geometry::{BodyGeom, edge_id};
use fluut_core::artwork::curves;
use fluut_core::{PostOptions, Session};
use fluut_geom::Curve3;
use fluut_model::setup::resolve_setup;
use std::path::{Path, PathBuf};

const TOOLS: &str = r#"
format = "fluut.tools/1"
id     = "shop"
name   = "Shop"

[[tool]]
id = "flat"
name = "3 mm flat"
number = 1
shape = "flat"
diameter = 3.0
flute_length = 20
  [[tool.preset]]
  material = "MDF"
  rpm = 18000
  feed = 2000
  plunge = 600
  stepover = 1.2
  step_down = 2.0
"#;

fn folder(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("shapes-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("tools")).unwrap();
    std::fs::write(d.join("tools/shop.toml"), TOOLS).unwrap();
    d
}

/// A Sheet of 200 × 100 × 6 mm with the artwork `a1` of these settings at its
/// front left corner, and a trace of `picks`.
fn session(name: &str, settings: &str, picks: &str) -> Session {
    let t = format!(
        "format = \"fluut.project/1.5\"\nname = \"P\"\nunits = \"mm\"\n\
         machine = \"fluut/generic-3axis-router@1\"\n\n\
         [[artwork]]\nid = \"a1\"\n{settings}\n\n\
         [[setup]]\nid = \"s1\"\nkind = \"sheet\"\nmaterial = \"MDF\"\n\
         sheet = {{ width = 200, length = 100, thickness = 6 }}\n\
         zero = {{ method = \"sheet\", at = \"front_left\", z = \"top\" }}\n\n\
         [[setup.artwork]]\nartwork = \"a1\"\nanchor = \"front_left\"\nat = [10, 20]\n\n\
         [[setup.toolpath]]\nid = \"t1\"\nname = \"t1\"\ntype = \"trace\"\ntool = \"shop#flat\"\n\
         [setup.toolpath.geometry]\ndrive_curves = [{picks}]\n\
         [setup.toolpath.heights]\nbottom = {{ ref = \"stock_top\", offset = -1 }}\n"
    );
    let f = folder(name).join("p.fluut");
    std::fs::write(&f, t).unwrap();
    Session::open(&f, &[]).unwrap()
}

/// One curve on the sheet: its id, its kind, and its ends.
#[derive(Debug)]
struct On {
    id: String,
    arc: Option<f64>,
    from: [f64; 2],
    to: [f64; 2],
}

fn on_sheet(s: &Session) -> (Vec<On>, [f64; 4]) {
    let r = resolve_setup(&s.project, "s1").unwrap();
    let all = s.artwork_on(&r);
    let mut out = Vec::new();
    for b in &all[0].bodies {
        let BodyGeom::Wire(w) = &b.geom else {
            panic!("not curves")
        };
        for (i, c) in w.curves.iter().enumerate() {
            let at = |t: f64| {
                let p = c.curve.eval(t);
                assert_eq!(p.z(), 0.0);
                [p.x(), p.y()]
            };
            out.push(On {
                id: edge_id(&b.id, w.number(i)),
                arc: match c.curve {
                    Curve3::Circle { radius, .. } => Some(radius),
                    Curve3::Line { .. } => None,
                    ref o => panic!("{o:?}"),
                },
                from: at(c.range.lo),
                to: at(c.range.hi),
            });
        }
    }
    (out, all[0].bounds.unwrap())
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9
}

/// Each curve starts where the one before ends, and the last where the first
/// starts.
fn closed(c: &[On]) {
    for i in 0..c.len() {
        let next = &c[(i + 1) % c.len()];
        assert!(
            near(c[i].to, next.from),
            "{} → {}: {c:#?}",
            c[i].id,
            next.id
        );
    }
}

#[test]
fn each_shape_has_its_exact_size_and_is_closed() {
    let cases: [(&str, [f64; 2], &[u32], usize); 9] = [
        (
            "kind = \"rectangle\"\nsize = [60, 40]",
            [60.0, 40.0],
            &[0, 2, 4, 6],
            0,
        ),
        (
            "kind = \"rectangle\"\nsize = [60, 40]\ncorner = { style = \"round\", radius = 5 }",
            [60.0, 40.0],
            &[0, 1, 2, 3, 4, 5, 6, 7],
            4,
        ),
        (
            "kind = \"rectangle\"\nsize = [60, 40]\ncorner = { style = \"chamfer\", radius = 5 }",
            [60.0, 40.0],
            &[0, 1, 2, 3, 4, 5, 6, 7],
            0,
        ),
        (
            "kind = \"rectangle\"\nsize = [60, 40]\ncorner = { style = \"cut_in\", radius = 5 }",
            [60.0, 40.0],
            &[0, 1, 2, 3, 4, 5, 6, 7],
            4,
        ),
        // The ends are all there is of the short sides.
        (
            "kind = \"rectangle\"\nsize = [60, 40]\ncorner = { style = \"round\", radius = 20 }",
            [60.0, 40.0],
            &[0, 1, 3, 4, 5, 7],
            4,
        ),
        ("kind = \"circle\"\ndiameter = 30", [30.0, 30.0], &[0], 1),
        (
            "kind = \"slot\"\nlength = 50\nwidth = 10",
            [50.0, 10.0],
            &[0, 1, 2, 3],
            2,
        ),
        (
            "kind = \"slot\"\nlength = 10\nwidth = 10",
            [10.0, 10.0],
            &[1, 3],
            2,
        ),
        // Across the corners, with a side in front.
        (
            "kind = \"polygon\"\nsides = 6\ndiameter = 40",
            [40.0, 34.641016151377546],
            &[0, 1, 2, 3, 4, 5],
            0,
        ),
    ];
    for (i, (settings, [w, h], numbers, arcs)) in cases.into_iter().enumerate() {
        let s = session(&format!("size-{i}"), settings, "{ artwork = \"a1\" }");
        let (c, b) = on_sheet(&s);
        let want = [10.0, 20.0, 10.0 + w, 20.0 + h];
        assert!(
            b.iter().zip(want).all(|(x, y)| (x - y).abs() < 1e-9),
            "{settings}: {b:?}"
        );
        let ids: Vec<String> = numbers
            .iter()
            .map(|n| format!("a1/e-outline.{n}"))
            .collect();
        assert_eq!(
            c.iter().map(|x| x.id.clone()).collect::<Vec<_>>(),
            ids,
            "{settings}"
        );
        assert_eq!(
            c.iter().filter(|x| x.arc.is_some()).count(),
            arcs,
            "{settings}"
        );
        closed(&c);
        s.close();
    }
}

#[test]
fn the_sides_of_a_rectangle_are_where_their_numbers_say() {
    let s = session(
        "sides",
        "kind = \"rectangle\"\nsize = [60, 40]\ncorner = { style = \"round\", radius = 5 }",
        "{ artwork = \"a1\" }",
    );
    let (c, _) = on_sheet(&s);
    let side = |n: usize| (c[n].from, c[n].to);
    for (n, from, to) in [
        // Front, right, back, left.
        (0, [15.0, 20.0], [65.0, 20.0]),
        (2, [70.0, 25.0], [70.0, 55.0]),
        (4, [65.0, 60.0], [15.0, 60.0]),
        (6, [10.0, 55.0], [10.0, 25.0]),
        // The front right corner.
        (1, [65.0, 20.0], [70.0, 25.0]),
    ] {
        assert!(
            near(side(n).0, from) && near(side(n).1, to),
            "{n}: {:?}",
            side(n)
        );
    }
    assert_eq!(c[1].arc, Some(5.0));
    s.close();
}

#[test]
fn the_corners_cut_in_go_into_the_rectangle() {
    let s = session(
        "cut-in",
        "kind = \"rectangle\"\nsize = [60, 40]\ncorner = { style = \"cut_in\", radius = 5 }",
        "{ artwork = \"a1\" }",
    );
    let r = resolve_setup(&s.project, "s1").unwrap();
    let all = s.artwork_on(&r);
    let BodyGeom::Wire(w) = &all[0].bodies[0].geom else {
        panic!()
    };
    // Half way round the front right corner is inside, not at the corner.
    let c = &w.curves[1];
    let mid = c.curve.eval((c.range.lo + c.range.hi) / 2.0);
    let k = 5.0 * std::f64::consts::FRAC_1_SQRT_2;
    assert!(near([mid.x(), mid.y()], [70.0 - k, 20.0 + k]), "{mid:?}");
    s.close();
}

#[test]
fn an_ellipse_is_an_exact_ellipse_and_a_star_has_its_points() {
    let s = session(
        "ellipse",
        "kind = \"ellipse\"\nsize = [30, 50]",
        "{ artwork = \"a1\" }",
    );
    let r = resolve_setup(&s.project, "s1").unwrap();
    let all = s.artwork_on(&r);
    let BodyGeom::Wire(w) = &all[0].bodies[0].geom else {
        panic!()
    };
    assert!(matches!(w.curves[0].curve, Curve3::Ellipse { .. }));
    let b = all[0].bounds.unwrap();
    assert!((b[2] - b[0] - 30.0).abs() < 1e-9 && (b[3] - b[1] - 50.0).abs() < 1e-9);
    s.close();

    let s = session(
        "star",
        "kind = \"star\"\npoints = 4\ndiameter = 40\ninner = 10",
        "{ artwork = \"a1\" }",
    );
    let (c, b) = on_sheet(&s);
    assert_eq!(c.len(), 8);
    closed(&c);
    assert!((b[2] - b[0] - 40.0).abs() < 1e-9 && (b[3] - b[1] - 40.0).abs() < 1e-9);
    s.close();
}

#[test]
fn plain_curves_are_lines_and_arcs() {
    let s = session(
        "curves",
        "kind = \"curves\"\n\n[[artwork.curve]]\nid = \"c1\"\nlayer = \"L\"\n\
         path = \"M 0 0 L 40 0 A 45 5 90 L 45 30\"\n\n[[artwork.curve]]\nid = \"c2\"\n\
         path = \"M 0 10 A 0 20 -180 Z\"",
        "{ artwork = \"a1\", curve = \"e-c2.0\" }",
    );
    let (c, _) = on_sheet(&s);
    let ids: Vec<&str> = c.iter().map(|x| x.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "a1/e-c1.0",
            "a1/e-c1.1",
            "a1/e-c1.2",
            "a1/e-c2.0",
            "a1/e-c2.1"
        ]
    );
    // The quarter circle from the path of the design, and it joins.
    assert!((c[1].arc.unwrap() - 5.0).abs() < 1e-9);
    assert!(
        near(c[0].to, c[1].from) && near(c[1].to, c[2].from),
        "{c:#?}"
    );
    // A clockwise half circle of radius 5, closed by its chord.
    assert!((c[3].arc.unwrap() - 5.0).abs() < 1e-9);
    assert!(
        near(c[3].from, c[4].to) && near(c[3].to, c[4].from),
        "{c:#?}"
    );
    let looks = curves(&s.project, &s.store, "a1").unwrap();
    assert_eq!(looks[0].look.layer.as_deref(), Some("L"));
    s.close();
}

fn program(s: &mut Session) -> String {
    let store = fluut_post::builtin::builtin_store();
    let opts = PostOptions {
        date: "2026-12-28".into(),
        time: "12:00:00".into(),
        notes: String::new(),
    };
    s.post("fluut/linuxcnc", &store, &opts)
        .unwrap_or_else(|d| panic!("{d:#?}"))
        .0
        .files
        .concat()
}

/// The words of the moves that cut at the bottom: (code, line).
fn cutting(program: &str) -> Vec<(&str, &str)> {
    let mut at_depth = false;
    let mut out = Vec::new();
    let mut mode = "";
    for line in program.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        if let Some(g) = words.iter().find(|w| ["G0", "G1", "G2", "G3"].contains(w)) {
            mode = g;
        }
        if let Some(z) = words.iter().find_map(|w| w.strip_prefix('Z')) {
            at_depth = z.parse::<f64>().unwrap() < -0.99;
        }
        if at_depth && words.iter().any(|w| w.starts_with(['X', 'Y'])) {
            out.push((mode, line));
        }
    }
    out
}

/// A circle, a rounded corner and the end of a slot are arcs in the program:
/// no run of short lines.
#[test]
fn circles_corners_and_slot_ends_are_posted_as_arcs() {
    for (name, settings, arcs, lines) in [
        ("circle", "kind = \"circle\"\ndiameter = 30", 1, 0),
        (
            "round",
            "kind = \"rectangle\"\nsize = [60, 40]\ncorner = { style = \"round\", radius = 5 }",
            4,
            4,
        ),
        ("slot", "kind = \"slot\"\nlength = 50\nwidth = 10", 2, 2),
    ] {
        let mut s = session(&format!("post-{name}"), settings, "{ artwork = \"a1\" }");
        let g = program(&mut s);
        let cuts = cutting(&g);
        let n = |codes: &[&str]| cuts.iter().filter(|(c, _)| codes.contains(c)).count();
        // A circle may be posted in two or four arcs.
        assert!(
            n(&["G2", "G3"]) >= arcs && n(&["G2", "G3"]) <= 4 * arcs,
            "{name}:\n{g}"
        );
        assert!(n(&["G1"]) <= lines + 1, "{name}:\n{g}");
        s.close();
    }
}
