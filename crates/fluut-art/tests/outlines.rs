// SPDX-License-Identifier: MIT OR Apache-2.0

//! Letters as clean outlines: holes, overlaps, tolerance.

mod common;

use common::*;
use fluut_art::{ArtCurve, CurveOptions, text_curves};
use fluut_geom::Point2;

fn one(contours: Vec<Vec<Pt>>) -> Vec<ArtCurve> {
    // 700 units are 70 mm: 10 units are 1 mm.
    let f = Spec::new(vec![glyph('a', 1000, contours)]).font();
    curves(&f, &set("a", 70.0))
}

fn check(c: &[ArtCurve], outer: usize, holes: usize, area: f64) {
    let got = shape(c);
    assert_eq!((got.0, got.1), (outer, holes), "{got:?}");
    assert!((got.2 - area).abs() < 1e-4, "area {} not {area}", got.2);
}

#[test]
fn overlapping_contours_of_one_direction() {
    let c = one(vec![cw(0, 0, 400, 400), cw(200, 200, 600, 600)]);
    check(&c, 1, 0, 40.0 * 40.0 * 2.0 - 20.0 * 20.0);
}

#[test]
fn nonzero_rule() {
    // Same direction inside: solid. Opposite direction: a hole.
    let same = one(vec![cw(0, 0, 600, 600), cw(100, 100, 500, 500)]);
    check(&same, 1, 0, 3600.0);
    let hole = one(vec![cw(0, 0, 600, 600), ccw(100, 100, 500, 500)]);
    check(&hole, 1, 1, 3600.0 - 1600.0);
    // The other convention (counter-clockwise outside, as in CFF).
    let cff = one(vec![ccw(0, 0, 600, 600), cw(100, 100, 500, 500)]);
    check(&cff, 1, 1, 3600.0 - 1600.0);
}

#[test]
fn overlap_across_a_hole() {
    // A ring and a bar across it: two holes remain.
    let c = one(vec![
        cw(0, 0, 600, 600),
        ccw(100, 100, 500, 500),
        cw(0, 250, 600, 350),
    ]);
    check(&c, 1, 2, 3600.0 - 1600.0 + 40.0 * 10.0);
}

#[test]
fn contour_that_crosses_itself() {
    let bow = vec![
        (0, 0, true),
        (400, 400, true),
        (400, 0, true),
        (0, 400, true),
    ];
    let c = one(vec![bow]);
    check(&c, 2, 0, 800.0);
}

#[test]
fn letters_that_overlap_or_touch_are_united() {
    let square = glyph('o', 600, vec![cw(0, 0, 600, 600), ccw(200, 200, 400, 400)]);
    let f = Spec::new(vec![square]).font();
    let mut s = set("ooo", 70.0);
    check(&curves(&f, &s), 1, 3, 3.0 * (3600.0 - 400.0));
    s.letter_spacing = -5.0;
    let c = curves(&f, &s);
    check(&c, 1, 3, 3.0 * (3600.0 - 400.0) - 2.0 * 5.0 * 60.0);
    assert!(c.iter().all(|c| (c.line, c.letter) == (0, 0)));
    s.letter_spacing = 1.0;
    let c = curves(&f, &s);
    check(&c, 3, 3, 3.0 * (3600.0 - 400.0));
    let mut letters: Vec<u32> = c.iter().map(|c| c.letter).collect();
    letters.dedup();
    assert_eq!(letters, [0, 1, 2]);
}

#[test]
fn a_letter_inside_another_is_united() {
    let big = glyph('O', 100, vec![cw(0, 0, 600, 600)]);
    let small = glyph('.', 600, vec![cw(0, 100, 100, 200)]);
    let f = Spec::new(vec![big, small]).font();
    check(&curves(&f, &set("O.", 70.0)), 1, 0, 3600.0);
}

#[test]
fn holes_and_accents_of_a_real_font() {
    let f = noto();
    for (ch, outer, holes) in [
        ("O", 1, 1),
        ("A", 1, 1),
        ("B", 1, 2),
        ("8", 1, 2),
        ("&", 1, 2),
        ("é", 2, 1),
        ("Å", 1, 2),
        ("Ж", 1, 0),
        ("Ф", 1, 2),
        ("Θ", 2, 2),
        ("i", 2, 0),
    ] {
        let got = shape(&curves(&f, &set(ch, 20.0)));
        assert!(got.2 > 0.0, "{ch}");
        if ch != "Å" && ch != "Θ" {
            assert_eq!((got.0, got.1), (outer, holes), "{ch}");
        } else {
            assert!(got.0 >= 1 && got.1 >= 1, "{ch}: {got:?}");
        }
    }
}

/// Distance from `p` to the curves.
fn distance(c: &[ArtCurve], p: Point2) -> f64 {
    c.iter()
        .flat_map(|c| &c.path.segs)
        .map(|s| fluut_cam::region::seg_distance(s, p))
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn arcs_stay_within_the_tolerance() {
    // An S of two cubics closed by lines, with an inflection.
    let cs = charstring(&[
        (&[0, 0], 21),
        (&[300, 0, -100, 400, 300, 0], 8),
        (&[0, 200], 5),
        (&[-300, 0, 100, -400, -300, 0], 8),
        (&[], 14),
    ]);
    let s = Spec::new(vec![glyph('S', 800, Vec::new())]);
    let f = fluut_art::Font::from_bytes(s.build_cff(&[cs]), 0).unwrap();
    type C = [(f64, f64); 4];
    let cubics: [C; 2] = [
        [(0., 0.), (300., 0.), (200., 400.), (500., 400.)],
        [(500., 600.), (200., 600.), (300., 200.), (0., 200.)],
    ];
    let lines = [((500., 400.), (500., 600.)), ((0., 200.), (0., 0.))];
    let at = |c: &C, t: f64| {
        let u = 1.0 - t;
        let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
        let mut p = (0.0, 0.0);
        for i in 0..4 {
            p = (p.0 + w[i] * c[i].0, p.1 + w[i] * c[i].1);
        }
        // Size 700 mm: one unit is 1 mm.
        Point2::new(p.0, p.1)
    };
    let mut truth = Vec::new();
    for c in &cubics {
        truth.extend((0..=4000).map(|i| at(c, f64::from(i) / 4000.0)));
    }
    for (a, b) in lines {
        truth.extend((0..=4000).map(|i| {
            let t = f64::from(i) / 4000.0;
            Point2::new(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
        }));
    }
    let mut counts = Vec::new();
    for tolerance in [1.0, 0.1, 0.01] {
        let o = CurveOptions {
            tolerance,
            along: None,
        };
        let c = text_curves(&f, &set("S", 700.0), &o).unwrap().curves;
        assert_eq!(c.len(), 1);
        let from_true = truth.iter().map(|p| distance(&c, *p)).fold(0.0, f64::max);
        assert!(from_true <= tolerance, "{tolerance}: {from_true}");
        let mut to_true: f64 = 0.0;
        for s in c.iter().flat_map(|c| &c.path.segs) {
            for i in 0..=20 {
                let p = s.point_at(f64::from(i) / 20.0);
                let d = truth
                    .iter()
                    .map(|q| p.distance(*q))
                    .fold(f64::INFINITY, f64::min);
                to_true = to_true.max(d);
            }
        }
        // 0.15 mm between samples of the true curve.
        assert!(to_true <= tolerance + 0.11, "{tolerance}: {to_true}");
        counts.push(c[0].path.segs.len());
    }
    assert!(counts[0] < counts[2], "{counts:?}");
}

#[test]
fn quadratic_contour_within_the_tolerance() {
    // Four quadratics through the points on the axes, control points at the
    // corners; off-curve points only, as TrueType allows.
    let round = vec![
        (0, 0, false),
        (0, 600, false),
        (600, 600, false),
        (600, 0, false),
    ];
    let c = one(vec![round]);
    assert_eq!(c.len(), 1);
    let quad = |a: (f64, f64), b: (f64, f64), c: (f64, f64), t: f64| {
        let u = 1.0 - t;
        Point2::new(
            u * u * a.0 + 2.0 * u * t * b.0 + t * t * c.0,
            u * u * a.1 + 2.0 * u * t * b.1 + t * t * c.1,
        )
    };
    let q = [(0., 0.), (0., 60.), (60., 60.), (60., 0.)];
    let mid = |i: usize| {
        let (a, b) = (q[i % 4], q[(i + 1) % 4]);
        ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)
    };
    for i in 0..4 {
        for k in 0..=500 {
            let p = quad(mid(i), q[(i + 1) % 4], mid(i + 1), f64::from(k) / 500.0);
            assert!(distance(&c, p) <= 0.001, "{}", distance(&c, p));
        }
    }
}
