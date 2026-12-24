// SPDX-License-Identifier: MIT OR Apache-2.0

//! An island that touches the outline or another island (#162) stops the
//! toolpath with an error. It is never cut away silently.

mod support;

use fluut_cam::geometry::{BodyGeom, SetupGeometry};
use fluut_cam::toolpath::Generated;
use fluut_path::Segment;
use fluut_topo::WireCurve;
use support::cam::*;
use support::finish;

const CURVES: &str = "drive_curves = [{ body = \"b-w\" }]\n";
const DEEP: &str = "[heights]\nbottom = { ref = \"stock_top\", offset = -2 }\n";
const OUTLINE: [f64; 4] = [5.0, 5.0, 55.0, 35.0];

type Rect = [f64; 4];

/// The closed line through `pts` from point `from` on, `back` for the other
/// way round.
fn line(pts: &[[f64; 2]], from: usize, back: bool) -> Vec<WireCurve> {
    let n = pts.len();
    let pts: Vec<[f64; 3]> = (0..=n)
        .map(|k| {
            let p = pts[(if back { from + n - k } else { from + k }) % n];
            [p[0], p[1], 20.0]
        })
        .collect();
    match wire(&pts).bodies.into_iter().next().unwrap().geom {
        BodyGeom::Wire(w) => w.curves,
        BodyGeom::Brep(_) => panic!("no drawing"),
    }
}

fn corners([x0, y0, x1, y1]: Rect) -> [[f64; 2]; 4] {
    [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

fn drawing(id: &str, parts: Vec<Vec<WireCurve>>) -> SetupGeometry {
    let mut g = wire(&[[0.0; 3], [1.0, 0.0, 0.0]]);
    g.bodies[0].id = id.into();
    let BodyGeom::Wire(w) = &mut g.bodies[0].geom else {
        unreachable!()
    };
    w.curves = parts.concat();
    g
}

/// Islands in [`OUTLINE`].
fn islands() -> Vec<(&'static str, Vec<Vec<[f64; 2]>>)> {
    let r = |r: Rect| corners(r).to_vec();
    vec![
        ("part of a side", vec![r([25.0, 5.0, 35.0, 20.0])]),
        ("a whole side", vec![r([5.0, 5.0, 55.0, 12.0])]),
        ("two sides", vec![r([5.0, 5.0, 20.0, 15.0])]),
        (
            "a corner point on a side",
            vec![vec![[30.0, 5.0], [38.0, 15.0], [30.0, 22.0], [22.0, 15.0]]],
        ),
        (
            "a corner point on a corner",
            vec![vec![[5.0, 5.0], [25.0, 12.0], [22.0, 20.0], [12.0, 18.0]]],
        ),
        (
            "another island, a side",
            vec![r([20.0, 15.0, 30.0, 25.0]), r([30.0, 15.0, 40.0, 25.0])],
        ),
        (
            "another island, a part of a side",
            vec![r([20.0, 15.0, 30.0, 25.0]), r([30.0, 17.0, 40.0, 22.0])],
        ),
        (
            "another island, a corner",
            vec![r([20.0, 12.0, 30.0, 20.0]), r([30.0, 20.0, 40.0, 28.0])],
        ),
        // Up to the tolerance over the side is still on it.
        ("a hair over a side", vec![r([25.0, 4.999, 35.0, 20.0])]),
    ]
}

/// Whether `p` is in the convex shape `s`, further than 0.2 from its edges.
fn deep_in(s: &[[f64; 2]], p: [f64; 2]) -> bool {
    (0..s.len()).all(|i| {
        let (a, b) = (s[i], s[(i + 1) % s.len()]);
        let d = [b[0] - a[0], b[1] - a[1]];
        let len = libm::hypot(d[0], d[1]);
        (d[0] * (p[1] - a[1]) - d[1] * (p[0] - a[0])) / len > 0.2
    })
}

/// Points along the move, on its arc if it is one.
fn along(s: &Segment) -> Vec<[f64; 2]> {
    let (a, b) = (start(s), end(s));
    let turn = match s {
        Segment::Arc {
            centre,
            normal,
            sweep,
            ..
        }
        | Segment::Helix {
            centre,
            normal,
            sweep,
            ..
        } => Some((*centre, sweep * normal.get().z().signum())),
        _ => None,
    };
    (0..=100)
        .map(|k| {
            let u = f64::from(k) / 100.0;
            let Some((c, sweep)) = turn else {
                let p = a + (b - a) * u;
                return [p.x(), p.y()];
            };
            let (x, y) = (a.x() - c.x(), a.y() - c.y());
            let (s, co) = libm::sincos(sweep * u);
            [c.x() + x * co - y * s, c.y() + x * s + y * co]
        })
        .collect()
}

/// What is wrong with the toolpath: a cut in an island, or nothing cut at all.
fn fault(r: &Generated, islands: &[Vec<[f64; 2]>]) -> Option<String> {
    let segs = cuts(r);
    if segs.is_empty() {
        return Some("no cuts".into());
    }
    segs.into_iter()
        .flat_map(along)
        .find(|p| islands.iter().any(|i| deep_in(i, *p)))
        .map(|p| format!("cuts the island at {p:?}"))
}

fn check(
    wrong: &mut Vec<String>,
    what: &str,
    r: Result<Generated, Vec<String>>,
    is: &[Vec<[f64; 2]>],
) {
    match r {
        Err(e) if e == ["cam.geometry.chains_touch"] => {}
        Err(e) => wrong.push(format!("{what}: {e:?}")),
        Ok(r) => wrong.push(format!("{what}: no error, {:?}", fault(&r, is))),
    }
}

#[test]
fn an_island_that_touches_is_an_error() {
    let mut wrong = Vec::new();
    for (what, is) in islands() {
        for (kind, tool, own) in [
            ("pocket_2d", "f3", DEEP),
            ("engrave", "v90", ""),
            ("optimised_load_2d", "f6", DEEP),
        ] {
            let t = tp(kind, tool, &format!("[geometry]\n{CURVES}{own}"));
            for from in 0..4 {
                for back in [false, true] {
                    // Optimised load takes long, and gets its pockets as 2D pocket.
                    if kind == "optimised_load_2d" && (from, back) != (0, false) {
                        continue;
                    }
                    let mut all = vec![line(&corners(OUTLINE), 0, false)];
                    all.extend(is.iter().map(|i| line(i, from, back)));
                    let g = drawing("b-w", all);
                    let r = try_run_with(&g, &t, Stock::new([0.0; 3], [60.0, 40.0, 20.0]), None);
                    let what = format!("{kind}, {what} from {from}, back {back}");
                    check(&mut wrong, &what, r, &is);
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The same loops as a boundary.
#[test]
fn an_island_that_touches_in_a_boundary_is_an_error() {
    let limit = "boundary = { curves = [{ body = \"b-limit\" }], tool_containment = \"centre\" }\n";
    let mut wrong = Vec::new();
    for (kind, tool) in [
        ("pocket_2d", "f6"),
        ("pocket_3d", "f6"),
        ("parallel", "b6"),
        ("contour", "b6"),
        ("horizontal", "f6"),
        ("face", "f6"),
    ] {
        let two_d = kind == "pocket_2d";
        let t = tp(
            kind,
            tool,
            &format!(
                "[geometry]\n{}{limit}{}",
                if two_d { CURVES } else { "" },
                if two_d { DEEP } else { "" }
            ),
        );
        for (what, is) in islands() {
            for from in [0, 1] {
                let mut all = vec![line(&corners(OUTLINE), 0, false)];
                all.extend(is.iter().map(|i| line(i, from, false)));
                let mut g = finish::dome();
                g.bodies.extend(drawing("b-limit", all).bodies);
                if two_d {
                    let r = line(&corners([0.0, 0.0, 60.0, 40.0]), 0, false);
                    g.bodies.extend(drawing("b-w", vec![r]).bodies);
                }
                let block = Stock::new([0.0; 3], [80.0, 60.0, 29.0]).model(0.0, 28.0);
                let r = try_run_with(&g, &t, block, None);
                check(&mut wrong, &format!("{kind}, {what} from {from}"), r, &is);
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A pocket beside the outline is no island, whatever they share.
#[test]
fn a_pocket_that_touches_from_outside_is_cut() {
    let t = tp("pocket_2d", "f3", &format!("[geometry]\n{CURVES}{DEEP}"));
    let out = [5.0, 5.0, 30.0, 35.0];
    for (what, r) in [
        ("a whole side", [30.0, 5.0, 55.0, 35.0]),
        ("a part of a side", [30.0, 10.0, 55.0, 25.0]),
        ("more than a side", [30.0, 1.0, 55.0, 39.0]),
        ("a corner", [30.0, 35.0, 55.0, 39.5]),
    ] {
        for from in 0..4 {
            for back in [false, true] {
                let all = vec![line(&corners(out), 0, false), line(&corners(r), from, back)];
                let g = drawing("b-w", all);
                let what = format!("{what} from {from}, back {back}");
                match try_run_with(&g, &t, Stock::new([0.0; 3], [60.0, 40.0, 20.0]), None) {
                    Err(e) => panic!("{what}: {e:?}"),
                    Ok(p) => {
                        let c = |r: Rect| {
                            (cuts(&p).into_iter())
                                .any(|s| deep_in(&corners(r), [end(s).x(), end(s).y()]))
                        };
                        assert!(c(out) && c(r), "{what}");
                    }
                }
            }
        }
    }
}

/// Arcs that touch between their ends, from inside and from outside.
#[test]
fn round_islands_that_touch_are_an_error() {
    let c = |x: f64, y: f64, r: f64| {
        let g = wire_circle(x, y, 20.0, r);
        match g.bodies.into_iter().next().unwrap().geom {
            BodyGeom::Wire(w) => w.curves,
            BodyGeom::Brep(_) => panic!("no drawing"),
        }
    };
    let out = || line(&corners(OUTLINE), 0, false);
    let block = Stock::new([0.0; 3], [60.0, 40.0, 20.0]);
    for (kind, tool, own) in [("pocket_2d", "f3", DEEP), ("engrave", "v90", "")] {
        let t = tp(kind, tool, &format!("[geometry]\n{CURVES}{own}"));
        for (what, all, ok) in [
            ("a side", vec![out(), c(27.3, 11.0, 6.0)], false),
            (
                "a circle around",
                vec![c(30.0, 20.0, 15.0), c(37.0, 20.0, 8.0)],
                false,
            ),
            (
                "a circle beside",
                vec![out(), c(22.0, 20.0, 5.0), c(33.0, 20.0, 6.0)],
                false,
            ),
            ("none", vec![out(), c(27.3, 11.5, 6.0)], true),
            (
                "none in a circle",
                vec![c(30.0, 20.0, 15.0), c(36.5, 20.0, 8.0)],
                true,
            ),
        ] {
            match try_run_with(&drawing("b-w", all), &t, block, None) {
                Err(e) => assert!(
                    !ok && e == ["cam.geometry.chains_touch"],
                    "{kind} {what}: {e:?}"
                ),
                Ok(_) => assert!(ok, "{kind} {what}: no error"),
            }
        }
    }
}

/// An island a little off the outline stands as before.
#[test]
fn an_island_close_to_the_outline_stands() {
    let t = tp("pocket_2d", "f3", &format!("[geometry]\n{CURVES}{DEEP}"));
    for gap in [0.02, 0.3] {
        let is = corners([25.0, 5.0 + gap, 35.0, 20.0]).to_vec();
        for from in 0..4 {
            let g = drawing(
                "b-w",
                vec![line(&corners(OUTLINE), 0, false), line(&is, from, false)],
            );
            let r = run(&g, &t, Stock::new([0.0; 3], [60.0, 40.0, 20.0]));
            assert_eq!(
                fault(&r, std::slice::from_ref(&is)),
                None,
                "{gap} from {from}"
            );
        }
    }
}
