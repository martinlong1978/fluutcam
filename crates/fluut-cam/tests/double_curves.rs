// SPDX-License-Identifier: MIT OR Apache-2.0

//! A curve that is in a drawing twice in the same place (#207) counts once:
//! it must not turn an island into a part of the pocket.

mod support;

use fluut_cam::geometry::{BodyGeom, SetupGeometry};
use fluut_cam::toolpath::Generated;
use fluut_geom::{Interval, Point3};
use fluut_topo::WireCurve;
use support::cam::*;
use support::finish;

const CURVES: &str = "drive_curves = [{ body = \"b-w\" }]\n";
const DOUBLE: &str = "cam.geometry.chains_double";
const NEAR: &str = "cam.geometry.chains_near";
const CROSS: &str = "cam.geometry.chains_cross";
const DEEP: &str = "[heights]\nbottom = { ref = \"stock_top\", offset = -2 }\n";

/// The types that clear or carve a shape, with a tool and their own settings.
const TYPES: [(&str, &str, &str); 3] = [
    ("pocket_2d", "f6", DEEP),
    ("optimised_load_2d", "f6", DEEP),
    ("engrave", "v90", ""),
];

const OUTLINE: [f64; 4] = [5.0, 5.0, 55.0, 35.0];
const ISLAND: [f64; 4] = [25.0, 15.0, 35.0, 25.0];

fn stock() -> Stock {
    Stock::new([0.0; 3], [60.0, 40.0, 20.0])
}

fn curves(g: SetupGeometry) -> Vec<WireCurve> {
    match g.bodies.into_iter().next().unwrap().geom {
        BodyGeom::Wire(w) => w.curves,
        BodyGeom::Brep(_) => panic!("no drawing"),
    }
}

/// The rectangle from corner `from` on, `back` for the other way round.
fn rect([x0, y0, x1, y1]: [f64; 4], from: usize, back: bool) -> Vec<WireCurve> {
    let c = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    let pts: Vec<[f64; 3]> = (0..=4)
        .map(|k| {
            let k = if back { from + 4 - k } else { from + k };
            [c[k % 4][0], c[k % 4][1], 20.0]
        })
        .collect();
    curves(wire(&pts))
}

fn one(r: [f64; 4]) -> Vec<WireCurve> {
    rect(r, 0, false)
}

/// The circle as arcs from angle `start` on, that end at `ends`.
fn arcs([x, y, r]: [f64; 3], start: f64, ends: &[f64]) -> Vec<WireCurve> {
    let c = curves(wire_circle(x, y, 20.0, r)).remove(0);
    let mut lo = start;
    let ends = ends.iter().copied().chain([start + std::f64::consts::TAU]);
    ends.map(|hi| {
        let range = Interval { lo, hi };
        lo = hi;
        WireCurve {
            curve: c.curve.clone(),
            range,
        }
    })
    .collect()
}

/// A drawing `id` with these curves.
fn drawing(id: &str, parts: Vec<Vec<WireCurve>>) -> SetupGeometry {
    let mut g = wire(&[[0.0; 3], [1.0, 0.0, 0.0]]);
    g.bodies[0].id = id.into();
    let BodyGeom::Wire(w) = &mut g.bodies[0].geom else {
        unreachable!()
    };
    w.curves = parts.concat();
    g
}

/// All that the toolpath does.
fn path(r: &Generated) -> String {
    format!("{:?}", r.result.segments().collect::<Vec<_>>())
}

fn message(r: &Generated, code: &str) -> Option<String> {
    let mut all = r.diagnostics.iter().filter(|d| d.code == code);
    let d = all.next()?;
    assert!(all.next().is_none(), "{code} is there twice");
    Some(d.message.clone())
}

/// Curves of two copies, one of each in turn.
fn in_turn(a: Vec<WireCurve>, b: Vec<WireCurve>) -> Vec<WireCurve> {
    a.into_iter().zip(b).flat_map(|(a, b)| [a, b]).collect()
}

/// What is drawn, the same with nothing twice, how many copies are left out,
/// and where the first of these starts.
type Case = (
    &'static str,
    Vec<Vec<WireCurve>>,
    Vec<Vec<WireCurve>>,
    usize,
    [f64; 2],
);

fn cases() -> Vec<Case> {
    let (out, isl) = (one(OUTLINE), one(ISLAND));
    let clean = || vec![out.clone(), isl.clone()];
    let mut v: Vec<Case> = vec![
        (
            "outline twice",
            vec![out.clone(), out.clone(), isl.clone()],
            clean(),
            1,
            [5.0, 5.0],
        ),
        (
            "island twice",
            vec![out.clone(), isl.clone(), isl.clone()],
            clean(),
            1,
            [25.0, 15.0],
        ),
        (
            "island three times",
            vec![out.clone(), isl.clone(), isl.clone(), isl.clone()],
            clean(),
            2,
            [25.0, 15.0],
        ),
        (
            "both twice",
            vec![out.clone(), isl.clone(), out.clone(), isl.clone()],
            clean(),
            2,
            [5.0, 5.0],
        ),
        (
            "the other way round from another corner",
            vec![out.clone(), isl.clone(), rect(OUTLINE, 2, true)],
            clean(),
            1,
            [55.0, 35.0],
        ),
        (
            "line by line",
            vec![in_turn(out.clone(), out.clone()), isl.clone()],
            clean(),
            1,
            [5.0, 5.0],
        ),
        (
            "line by line, the other way round",
            vec![
                out.clone(),
                in_turn(isl.clone(), {
                    let mut b = rect(ISLAND, 0, true);
                    b.reverse();
                    b
                }),
            ],
            clean(),
            1,
            [25.0, 25.0],
        ),
    ];
    // The same circle whole and as three arcs.
    let c = [30.0, 20.0, 14.0];
    let whole = || arcs(c, 0.0, &[]);
    let small = one([26.0, 16.0, 34.0, 24.0]);
    let at = |a: f64| [30.0 + 14.0 * libm::cos(a), 20.0 + 14.0 * libm::sin(a)];
    v.push((
        "a circle and arcs",
        vec![whole(), arcs(c, 1.0, &[2.0, 5.5]), small.clone()],
        vec![whole(), small],
        1,
        at(1.0),
    ));
    v
}

#[test]
fn a_loop_that_is_there_twice_counts_once() {
    for (what, drawn, clean, copies, at) in cases() {
        let drawn = drawing("b-w", drawn);
        let clean = drawing("b-w", clean);
        for (kind, tool, own) in TYPES {
            // Optimised load takes long, and gets its pockets as 2D pocket.
            if kind == "optimised_load_2d" && !["outline twice", "island twice"].contains(&what) {
                continue;
            }
            let t = tp(kind, tool, &format!("[geometry]\n{CURVES}{own}"));
            let want = run(&clean, &t, stock());
            assert!(!cuts(&want).is_empty());
            assert_eq!(message(&want, DOUBLE), None, "{kind}");
            assert_eq!(message(&want, NEAR), None, "{kind}");
            let got = run(&drawn, &t, stock());
            assert!(path(&got) == path(&want), "{kind}, {what}: another path");
            let m = message(&got, DOUBLE).unwrap_or_else(|| panic!("{kind}, {what}: silent"));
            let n = if copies == 1 {
                "1 copy ".into()
            } else {
                format!("{copies} copies ")
            };
            assert!(m.contains(&n), "{kind}, {what}: {m}");
            let place = format!("({:.3}, {:.3}", at[0], at[1]);
            assert!(m.contains(&place), "{kind}, {what}: {place} in {m}");
        }
    }
}

/// The island stands whatever is twice: no centre of the tool in it.
#[test]
fn an_island_in_an_outline_that_is_there_twice_stands() {
    let g = drawing("b-w", vec![one(OUTLINE), one(OUTLINE), one(ISLAND)]);
    let mut cut = Vec::new();
    for (kind, tool, own) in TYPES {
        let t = tp(kind, tool, &format!("[geometry]\n{CURVES}{own}"));
        let r = run(&g, &t, stock());
        let inside = |v: f64, lo: f64, hi: f64| v > lo + 0.1 && v < hi - 0.1;
        let on =
            |p: Point3| inside(p.x(), ISLAND[0], ISLAND[2]) && inside(p.y(), ISLAND[1], ISLAND[3]);
        // The chords of arcs do too: none goes round the island and misses it.
        let hit = cuts(&r).into_iter().find_map(|s| {
            let (a, b) = (start(s), end(s));
            (0..=50)
                .map(|k| a + (b - a) * (f64::from(k) / 50.0))
                .find(|p| on(*p))
        });
        if let Some(p) = hit {
            cut.push(format!("{kind} at {p:?}"));
        }
    }
    assert!(cut.is_empty(), "the island is cut: {cut:?}");
}

#[test]
fn a_loop_that_is_nearly_the_same_is_never_counted_silently() {
    let by = |d: f64| [5.0 + d, 5.0 + d, 55.0 - d, 35.0 - d];
    let shifted = [5.05, 5.05, 55.05, 35.05];
    for (kind, tool, own) in TYPES {
        let t = tp(kind, tool, &format!("[geometry]\n{CURVES}{own}"));
        let g = |r| drawing("b-w", vec![one(OUTLINE), one(r), one(ISLAND)]);
        assert_eq!(run_err(&g(shifted), &t, stock()), [CROSS], "{kind}");
        for d in [0.02, 0.07] {
            match try_run_with(&g(by(d)), &t, stock(), None) {
                Ok(r) => {
                    let m = message(&r, NEAR).unwrap_or_else(|| panic!("{kind} at {d}: silent"));
                    assert!(m.contains("(5.0"), "{m}");
                    assert_eq!(message(&r, DOUBLE), None);
                }
                Err(e) => panic!("{kind} at {d}: {e:?}"),
            }
        }
        // A loop in a loop is an island as before.
        let r = run(&g(by(4.0)), &t, stock());
        assert_eq!(message(&r, NEAR), None, "{kind}");
        assert_eq!(message(&r, DOUBLE), None, "{kind}");
    }
}

/// Curves that run forth and back enclose nothing. Three sides are there
/// twice in such an order that no outline comes of them.
#[test]
fn an_outline_that_goes_back_along_itself_is_an_error() {
    let half = |a: [f64; 2], b: [f64; 2]| curves(wire(&[[a[0], a[1], 20.0], [b[0], b[1], 20.0]]));
    let flat = vec![
        half([5.0, 5.0], [55.0, 5.0]),
        half([55.0, 5.0], [30.0, 5.0]),
        half([30.0, 5.0], [5.0, 5.0]),
    ];
    let mut all = flat.clone();
    all.push(one(ISLAND));
    let g = drawing("b-w", all);
    for (kind, tool, own) in TYPES {
        let t = tp(kind, tool, &format!("[geometry]\n{CURVES}{own}"));
        let e = run_err(&g, &t, stock());
        assert!(
            e.contains(&"cam.geometry.chain_self_intersects".to_string()),
            "{kind}: {e:?}"
        );
    }
    let mut g = drawing("b-w", vec![one(OUTLINE)]);
    g.bodies.extend(drawing("b-limit", flat).bodies);
    let t = tp(
        "pocket_2d",
        "f3",
        &format!(
            "[geometry]\n{CURVES}boundary = {{ curves = [{{ body = \"b-limit\" }}] }}\n{DEEP}"
        ),
    );
    assert_eq!(
        run_err(&g, &t, stock()),
        ["cam.geometry.chain_self_intersects"]
    );
}

/// Every type that takes a boundary.
#[test]
fn a_boundary_that_is_there_twice_counts_once() {
    let limit = "boundary = { curves = [{ body = \"b-limit\" }], tool_containment = \"centre\" }\n";
    let kinds = [
        ("pocket_3d", "f6"),
        ("optimised_load_3d", "f6"),
        ("parallel", "b6"),
        ("scallop", "b6"),
        ("spiral", "b6"),
        ("contour", "b6"),
        ("horizontal", "f6"),
        ("steep_and_shallow", "b6"),
        ("face", "f6"),
        ("pocket_2d", "f6"),
        ("optimised_load_2d", "f6"),
    ];
    let b = finish::dome().bounds(1e-3);
    let block = Stock::new([0.0; 3], [80.0, 60.0, 29.0]).model(0.0, 28.0);
    let (w, h) = (b.max.x() - b.min.x(), b.max.y() - b.min.y());
    let part = |x0: f64, y0: f64, x1: f64, y1: f64| {
        [
            b.min.x() + x0 * w,
            b.min.y() + y0 * h,
            b.min.x() + x1 * w,
            b.min.y() + y1 * h,
        ]
    };
    let (out, isl) = (part(0.05, 0.05, 0.95, 0.95), part(0.3, 0.3, 0.6, 0.6));
    let mut wrong = Vec::new();
    for (kind, tool) in kinds {
        let two_d = kind.ends_with("_2d");
        let t = tp(
            kind,
            tool,
            &format!(
                "[geometry]\n{}{limit}{}",
                if two_d { CURVES } else { "" },
                if two_d { DEEP } else { "" }
            ),
        );
        let g = |parts: Vec<Vec<WireCurve>>| {
            let mut g = finish::dome();
            g.bodies.extend(drawing("b-limit", parts).bodies);
            if two_d {
                let all = one(part(0.0, 0.0, 1.0, 1.0));
                g.bodies.extend(drawing("b-w", vec![all]).bodies);
            }
            g
        };
        let want = run(&g(vec![one(out), one(isl)]), &t, block);
        assert!(!cuts(&want).is_empty(), "{kind}");
        assert_eq!(message(&want, DOUBLE), None, "{kind}");
        for (what, parts) in [
            ("outline", vec![one(out), rect(out, 3, true), one(isl)]),
            ("island", vec![one(out), one(isl), one(isl)]),
        ] {
            match try_run_with(&g(parts), &t, block, None) {
                Err(e) => wrong.push(format!("{kind}, {what}: {e:?}")),
                Ok(got) if path(&got) != path(&want) => {
                    wrong.push(format!("{kind}, {what}: another path"));
                }
                Ok(got) if message(&got, DOUBLE).is_none() => {
                    wrong.push(format!("{kind}, {what}: silent"));
                }
                Ok(_) => {}
            }
        }
        let mut near = out;
        near[0] += 0.05;
        near[1] += 0.05;
        near[2] += 0.05;
        near[3] += 0.05;
        match try_run_with(&g(vec![one(out), one(near), one(isl)]), &t, block, None) {
            Err(e) if e.contains(&CROSS.to_string()) => {}
            r => wrong.push(format!(
                "{kind}, nearly the same: {:?}",
                r.map(|r| codes(&r))
            )),
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The holes in a boundary that is there twice are all drilled.
#[test]
fn drill_takes_a_boundary_that_is_there_twice_once() {
    let mut g = drawing(
        "b-w",
        vec![
            arcs([15.0, 20.0, 2.5], 0.0, &[]),
            arcs([30.0, 20.0, 2.5], 0.0, &[]),
        ],
    );
    let t = tp(
        "drill",
        "d5",
        &format!(
            "[geometry]\n{CURVES}boundary = {{ curves = [{{ body = \"b-limit\" }}] }}\n{DEEP}"
        ),
    );
    let limit = |parts| drawing("b-limit", parts).bodies;
    let mut one_of = g.clone();
    one_of.bodies.extend(limit(vec![one(OUTLINE), one(ISLAND)]));
    g.bodies
        .extend(limit(vec![one(OUTLINE), one(OUTLINE), one(ISLAND)]));
    let (want, got) = (run(&one_of, &t, stock()), run(&g, &t, stock()));
    assert!(path(&got) == path(&want));
    assert!(message(&got, DOUBLE).is_some());
}

#[test]
fn contour_and_trace_cut_a_curve_that_is_there_twice_once() {
    let open = |back: bool| {
        let mut p = vec![[10.0, 10.0, 20.0], [30.0, 10.0, 20.0], [40.0, 30.0, 20.0]];
        if back {
            p.reverse();
        }
        curves(wire(&p))
    };
    let out = one(OUTLINE);
    let side = |r: std::ops::Range<usize>| out[r].to_vec();
    for (kind, tool, own) in [
        ("contour_2d", "f3", "passes.side = \"outside\"\n"),
        ("contour_2d", "f3", "passes.side = \"left\"\n"),
        ("trace", "f3", ""),
        ("trace", "f3", "passes.side_offset = 2\n"),
        ("chamfer_2d", "v90", ""),
    ] {
        let t = tp(
            kind,
            tool,
            &format!(
                "{own}[geometry]\n{CURVES}{}",
                if kind == "chamfer_2d" { "" } else { DEEP }
            ),
        );
        let mut sets: Vec<[Vec<Vec<WireCurve>>; 2]> = Vec::new();
        if !own.contains("left") {
            sets.push([vec![out.clone(), rect(OUTLINE, 1, true)], vec![out.clone()]]);
            sets.push([vec![in_turn(out.clone(), out.clone())], vec![out.clone()]]);
        }
        if !own.contains("outside") && kind != "chamfer_2d" {
            sets.push([vec![open(false), open(false)], vec![open(false)]]);
            sets.push([vec![open(false), open(true)], vec![open(false)]]);
            // One line of a longer curve.
            sets.push([vec![side(0..3), side(1..2)], vec![side(0..3)]]);
        }
        for (i, [drawn, clean]) in sets.into_iter().enumerate() {
            let want = run(&drawing("b-w", clean), &t, stock());
            assert!(!cuts(&want).is_empty());
            assert_eq!(message(&want, DOUBLE), None);
            let got = run(&drawing("b-w", drawn), &t, stock());
            assert!(path(&got) == path(&want), "{kind} {own} {i}: another path");
            assert!(message(&got, DOUBLE).is_some(), "{kind} {own} {i}: silent");
        }
    }
}
