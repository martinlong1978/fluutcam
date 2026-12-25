// SPDX-License-Identifier: MIT OR Apache-2.0

//! Text along a curve, and curves as a wire body.

mod common;

use common::*;
use fluut_art::{Align, Along, ArtCurve, CurveOptions, Message, Side, TextCurves, text_curves};
use fluut_cam::path2::Path2;
use fluut_cam::{Seg2, Vertex};
use fluut_geom::Point2;

/// 500 × 700 in 600.
fn block() -> fluut_art::Font {
    Spec::new(vec![glyph('a', 600, vec![cw(0, 0, 500, 700)])]).font()
}

fn line(a: (f64, f64), b: (f64, f64)) -> Path2 {
    Path2::open(vec![Seg2 {
        a: Point2::new(a.0, a.1),
        b: Point2::new(b.0, b.1),
        bulge: 0.0,
    }])
}

/// A circle of radius `r` about the origin, counter-clockwise from the top.
fn circle(r: f64) -> Path2 {
    let l = fluut_cam::Loop2 {
        verts: vec![Vertex::new(0.0, r, 1.0), Vertex::new(0.0, -r, 1.0)],
    };
    Path2::from_loop(&l)
}

fn run(text: &str, path: Path2, side: Side, start: f64, align: Align) -> TextCurves {
    let mut s = set(text, 7.0);
    s.align = align;
    let along = Along { path, side, start };
    let o = CurveOptions {
        tolerance: 0.001,
        along: Some(&along),
    };
    text_curves(&block(), &s, &o).unwrap()
}

fn corners(c: &ArtCurve) -> Vec<Point2> {
    c.path.segs.iter().map(|s| s.a).collect()
}

fn has(c: &ArtCurve, x: f64, y: f64) {
    let p = Point2::new(x, y);
    assert!(
        corners(c).iter().any(|q| q.distance(p) < 1e-6),
        "{p:?} not in {:?}",
        corners(c)
    );
}

#[test]
fn along_a_line_upwards() {
    // Letters are turned a quarter turn.
    let out = run(
        "aa",
        line((10.0, 0.0), (10.0, 100.0)),
        Side::Outside,
        2.0,
        Align::Left,
    );
    assert!(out.messages.is_empty());
    has(&out.curves[0], 10.0, 2.0);
    has(&out.curves[0], 3.0, 7.0);
    has(&out.curves[1], 10.0, 8.0);
}

#[test]
fn along_the_other_side_and_aligned() {
    let l = line((0.0, 0.0), (100.0, 0.0));
    let inside = run("a", l.clone(), Side::Inside, 0.0, Align::Left);
    // Runs from the right end to the left, under the line.
    has(&inside.curves[0], 100.0, 0.0);
    has(&inside.curves[0], 95.0, -7.0);
    let centre = run("a", l.clone(), Side::Outside, 0.0, Align::Centre);
    has(&centre.curves[0], 47.0, 0.0);
    let right = run("a", l, Side::Outside, -1.0, Align::Right);
    has(&right.curves[0], 93.0, 0.0);
}

#[test]
fn round_a_circle() {
    let r = 50.0;
    for (side, centre, top_y) in [(Side::Outside, 1.0, 57.0), (Side::Inside, -1.0, -43.0)] {
        // Outside: clockwise from the top. Inside: counter-clockwise.
        let out = run("a", circle(r), side, 0.0, Align::Centre);
        assert!(out.messages.is_empty());
        let b = ink(&out.curves);
        let _ = centre;
        match side {
            Side::Outside => {
                assert!((b.3 - top_y).abs() < 0.2, "{b:?}");
                assert!(b.0 < 0.0 && b.2 > 0.0);
            }
            Side::Inside => {
                // Still at the start of the circle, inside it, upright there
                // means turned over: the text runs to the left.
                assert!(
                    (b.3 - 50.0).abs() < 0.1 && (b.1 - 43.0).abs() < 0.2,
                    "{b:?}"
                );
            }
        }
    }
    // Past the start of a closed curve: it goes round, without a message.
    let out = run("aaaa", circle(r), Side::Outside, -5.0, Align::Left);
    assert!(out.messages.is_empty());
}

#[test]
fn past_the_end_of_an_open_curve() {
    let out = run(
        "aaaa",
        line((0.0, 0.0), (10.0, 0.0)),
        Side::Outside,
        0.0,
        Align::Left,
    );
    assert_eq!(out.messages, [Message::PastEnd { count: 2 }]);
    // They go on along the tangent; none is lost.
    assert_eq!(out.curves.len(), 4);
    has(&out.curves[3], 18.0, 0.0);
}

#[test]
fn tight_inside_bend() {
    let out = run("aaa", circle(9.0), Side::Inside, 0.0, Align::Left);
    assert!(
        out.messages
            .iter()
            .any(|m| matches!(m, Message::Crowded { .. })),
        "{:?}",
        out.messages
    );
    // What runs into each other is united.
    assert!(out.curves.len() < 3);
    shape(&out.curves);
    let wide = run("aaa", circle(200.0), Side::Inside, 0.0, Align::Left);
    assert!(wide.messages.is_empty());
}

#[test]
fn a_curve_without_length() {
    let along = Along {
        path: Path2::open(Vec::new()),
        side: Side::Outside,
        start: 0.0,
    };
    let o = CurveOptions {
        tolerance: 0.01,
        along: Some(&along),
    };
    assert_eq!(
        text_curves(&block(), &set("a", 7.0), &o)
            .unwrap_err()
            .code(),
        "art.text.along.empty"
    );
}

#[test]
fn wire_body_of_a_text() {
    let c = curves(&noto(), &set("Bo", 20.0));
    let w = fluut_art::wire_body(&c, 1e-4);
    let segs: usize = c.iter().map(|c| c.path.segs.len()).sum();
    assert_eq!(w.curves.len(), segs);
    assert_eq!(w.name, "text");
    assert!(w.lost.is_empty());
    let all: Vec<_> = c.iter().flat_map(|c| &c.path.segs).collect();
    for (w, s) in w.curves.iter().zip(all) {
        for (t, p) in [
            (w.range.lo, s.a),
            (w.range.hi, s.b),
            ((w.range.lo + w.range.hi) / 2.0, s.point_at(0.5)),
        ] {
            let q = w.curve.eval(t);
            assert!(
                (q.x() - p.x()).abs() < 1e-7 && (q.y() - p.y()).abs() < 1e-7 && q.z() == 0.0,
                "{q:?} {p:?}"
            );
        }
    }
}
