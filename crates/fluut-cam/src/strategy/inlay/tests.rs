// SPDX-License-Identifier: MIT OR Apache-2.0

//! The halves of an inlay as regions, without a toolpath: the plug has to be
//! inside the hole at every height.

use super::*;
use crate::region::cover::Cover;
use crate::region::medial::medial_axis;
use fluut_geom::Point2;
use fluut_geom::Vec2;

/// How far arcs stand off their chords in the regions here.
const CHORD: f64 = 1e-4;
/// What the regions here are not exact by.
const FINE: f64 = 1e-3;

fn fit(half_angle: f64, tip: f64, deep: f64, glue: f64) -> Fit {
    Fit {
        tan: libm::tan(half_angle.to_radians()),
        tip,
        pocket_depth: deep,
        glue_gap: glue,
        surface_gap: 1.0,
    }
}

/// A piece of the middle line of a shape: its ends with their clearance.
type Piece = [(Point2, f64); 2];

/// The middle line of `shape`, close enough to go straight between points.
fn middle(shape: &Region2) -> Vec<Piece> {
    let axis = medial_axis(shape).unwrap();
    let mut out = Vec::new();
    for e in &axis.edges {
        let us = axis.sample(e, 0.5 * FINE, 1.0);
        let pts: Vec<_> = us.iter().map(|u| axis.eval(e, *u)).collect();
        out.extend(pts.windows(2).map(|w| [w[0], w[1]]));
    }
    out
}

/// The round end of radius `r` about `p`, as points inside of it.
fn disc(p: Point2, r: f64) -> Vec<Point2> {
    let step = (8.0 * CHORD / r).sqrt().min(0.5);
    let n = (std::f64::consts::TAU / step).ceil() as usize;
    let at = |k: usize| {
        let (s, c) = libm::sincos(std::f64::consts::TAU * k as f64 / n as f64);
        p + Vec2::new(r * c, r * s)
    };
    (0..n).map(at).collect()
}

/// The hull of points, counter-clockwise.
fn hull(mut p: Vec<Point2>) -> Vec<Point2> {
    p.sort_by(|a, b| a.x().total_cmp(&b.x()).then(a.y().total_cmp(&b.y())));
    let half = |it: &mut dyn Iterator<Item = &Point2>| {
        let mut h: Vec<Point2> = Vec::new();
        for q in it {
            while h.len() > 1
                && (h[h.len() - 1] - h[h.len() - 2]).perp_dot(*q - h[h.len() - 1]) <= 0.0
            {
                h.pop();
            }
            h.push(*q);
        }
        h.pop();
        h
    };
    let mut a = half(&mut p.iter());
    a.extend(half(&mut p.iter().rev()));
    a
}

/// `whole`, the plug at `h`, after the ridge pass along `middle`, taken a
/// little too large and never too small.
fn cut(f: &Fit, whole: Region2, middle: &[Piece], h: f64) -> Region2 {
    if f.tip <= 0.0 {
        return whole;
    }
    let mut c = Cover::default();
    c.add_region(0, &whole, CHORD);
    // How wide the cone is at `h`, with its tip as deep as the pocket is.
    let wide = |rho: f64| f.tip + (h - (f.face() - f.ridge(rho))) * f.tan;
    // The way of the tip has bends where its depth has its limits: straight
    // between those points.
    let bends = [f.tip, f.clear_of_ridge(), f.tip + h * f.tan];
    for [a, b] in middle {
        let mut ts = vec![0.0, 1.0];
        for r in bends {
            let t = (r - a.1) / (b.1 - a.1);
            if t > 0.0 && t < 1.0 {
                ts.push(t);
            }
        }
        ts.sort_by(f64::total_cmp);
        for w in ts.windows(2) {
            let at = |t: f64| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            let ends = [at(w[0]), at(w[1])];
            // Not where the tip stays above this height.
            let mid = 0.5 * (ends[0].1 + ends[1].1);
            if mid > f.tip + h * f.tan {
                continue;
            }
            let discs = ends.iter().flat_map(|(p, rho)| disc(*p, wide(*rho)));
            c.add(1, hull(discs.collect()).into_iter());
        }
    }
    c.difference().unwrap()
}

/// Points on the edges of `r`, at most `step` apart.
fn on_edges(r: &Region2, step: f64) -> Vec<Point2> {
    (r.segs())
        .flat_map(|s| {
            let n = (s.length() / step).ceil().max(1.0) as usize;
            (0..n).map(move |k| s.point_at(k as f64 / n as f64))
        })
        .collect()
}

/// How far `a` reaches out of `b` at most.
fn out_of(a: &Region2, b: &Region2) -> f64 {
    use crate::region::Inside;
    let far = |p: &Point2| match b.contains(*p) {
        Inside::Out if b.is_empty() => f64::INFINITY,
        Inside::Out => b.boundary_distance(*p),
        _ => 0.0,
    };
    on_edges(a, 0.05).iter().map(far).fold(0.0, f64::max)
}

/// Heights at which the halves are compared, from the surface to the face.
fn heights(f: &Fit, n: usize) -> Vec<f64> {
    let at = |k: usize| f.face() * k as f64 / n as f64;
    (0..=n).map(at).collect()
}

/// How much higher `a` is than `b` anywhere, both given by their regions at a
/// height `h`: how far `a` has to be lifted to be inside `b`. Looked at in
/// `hs`.
fn over(f: &Fit, hs: &[f64], a: impl Fn(f64) -> Region2, b: impl Fn(f64) -> Region2) -> f64 {
    let b: Vec<(f64, Region2)> = hs.iter().map(|h| (*h, b(*h))).collect();
    let fits = |lift: f64| {
        let mut on = b.iter().filter(|(h, _)| h + lift <= f.face());
        on.all(|(h, b)| out_of(&a(h + lift), b) <= FINE)
    };
    let (mut lo, mut hi) = (0.0, f.face());
    if fits(0.0) {
        return 0.0;
    }
    for _ in 0..12 {
        let m = 0.5 * (lo + hi);
        if fits(m) { hi = m } else { lo = m }
    }
    hi
}

fn near(a: f64, b: f64, by: f64) {
    assert!((a - b).abs() <= by, "{a}, not {b}");
}

/// D19 §4.6: a strip 3 mm wide, a 60° tool with a tip radius of 0.25. The
/// plug stands too high by Rt/t without the ridge pass, and fits with it.
#[test]
fn a_strip_needs_the_ridge_pass() {
    let f = fit(30.0, 0.25, 4.0, 0.5);
    let s = f.shape(&Region2::rect(0.0, 0.0, 20.0, 3.0));
    let m = middle(&s);
    let hole = |h: f64| f.hole_at(&s, h);
    // The hole ends here.
    let mut hs = heights(&f, 6);
    hs.push((1.5 - 0.25) / f.tan + 1e-4);
    let without = over(&f, &hs, |h| f.plug_at(&s, h), hole);
    near(without, 0.25 / f.tan, 3.0 * FINE);
    let with = |h: f64| cut(&f, f.plug_at(&s, h), &m, h);
    near(over(&f, &hs, with, hole), 0.0, 0.0);
    // The gaps at the corners.
    let gap = over(&f, &hs, hole, with);
    println!("strip: {without:.4} too high without, a gap of {gap:.4} with");
    assert!(gap > FINE && gap <= 2.0 * 0.25 / f.tan, "{gap}");
}

/// D19 §4.6: the inside corner of an L with a tip radius of 0.5. When it
/// stays sharp in the pocket, the plug stands too high: by (√2 − 1)·Rt/t when
/// the tip stops at the edge of the artwork, and by (1 − 1/√2)·Rt/t when it
/// climbs on as far as the cone has room.
#[test]
fn an_inside_corner_has_to_be_round_in_both() {
    let f = fit(30.0, 0.5, 2.5, 0.5);
    let l = Region2::polygon(&[
        (0.0, 0.0),
        (12.0, 0.0),
        (12.0, 5.0),
        (5.0, 5.0),
        (5.0, 12.0),
        (0.0, 12.0),
    ]);
    let s = f.shape(&l);
    // A square less a quarter of a circle, both of the tip.
    let filled = 0.25 * (1.0 - std::f64::consts::FRAC_PI_4);
    near(s.area() - l.area(), filled, 1e-6);
    let (m, hs) = (middle(&s), heights(&f, 4));
    let plug = |h: f64| cut(&f, f.plug_at(&s, h), &m, h);
    let at_edge = over(&f, &hs, plug, |h| f.hole_at(&l, h));
    near(at_edge, (2f64.sqrt() - 1.0) * 0.5 / f.tan, 3.0 * FINE);
    let sharp = middle(&l);
    let climbs = |h: f64| {
        let reach = f.plug_at(&l, h).offset(f.tip).offset(-f.tip);
        cut(&f, reach, &sharp, h)
    };
    let climbing = over(&f, &hs, climbs, |h| f.hole_at(&l, h));
    near(climbing, (1.0 - 0.5f64.sqrt()) * 0.5 / f.tan, 3.0 * FINE);
    println!("L: too high by {at_edge:.4}, or by {climbing:.4} when the tip climbs on");
    near(over(&f, &hs, plug, |h| f.hole_at(&s, h)), 0.0, 0.0);
}

/// D19 §4.6: a wedge of 19° and a pointed tool, Dp 4 and g 0.5. Driven by the
/// artwork at the depth of the face, both halves are the same region at every
/// height. Driven by the outline of the face, the tool goes round its corners
/// in an arc, and leaves a gap of (Dp − g)·(1 − sin(θ/2)).
#[test]
fn a_wedge_stays_sharp_when_the_artwork_drives_the_plug() {
    let f = fit(30.0, 0.0, 4.0, 0.5);
    let half = 40.0 * libm::tan(9.5f64.to_radians());
    let s = f.shape(&Region2::polygon(&[
        (0.0, 0.0),
        (40.0, -half),
        (40.0, half),
    ]));
    let hole = |h: f64| f.hole_at(&s, h);
    for h in heights(&f, 12) {
        near(out_of(&hole(h), &f.plug_at(&s, h)), 0.0, 1e-6);
        near(out_of(&f.plug_at(&s, h), &hole(h)), 0.0, 1e-6);
    }
    let face = f.plug_at(&s, f.face());
    let round = |h: f64| face.offset((f.face() - h) * f.tan);
    let hs = heights(&f, 8);
    near(over(&f, &hs, round, hole), 0.0, 0.0);
    let gap = over(&f, &hs, hole, round);
    println!("wedge: a gap of {gap:.4}");
    near(gap, f.face() * (1.0 - libm::sin(9.5f64.to_radians())), 0.02);
}

/// Numbers that look random and are the same on every computer.
struct Dice(u64);

impl Dice {
    fn at(&mut self, lo: f64, hi: f64) -> f64 {
        self.0 = (self.0)
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        lo + (hi - lo) * (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn pick(&mut self, n: usize) -> usize {
        (self.at(0.0, n as f64) as usize).min(n - 1)
    }

    fn of<T: Copy>(&mut self, v: &[T]) -> T {
        v[self.pick(v.len())]
    }
}

/// The letters A and T, and a B with arcs, `k` times as large.
fn letter(i: usize, k: f64) -> Region2 {
    let poly = |p: &[(f64, f64)]| {
        let p: Vec<_> = p.iter().map(|q| (k * q.0, k * q.1)).collect();
        Region2::polygon(&p)
    };
    match i {
        0 => poly(&[
            (0.0, 0.0),
            (4.0, 0.0),
            (5.6, 5.0),
            (12.4, 5.0),
            (14.0, 0.0),
            (18.0, 0.0),
            (11.0, 22.0),
            (7.0, 22.0),
        ])
        .with_hole(&poly(&[(6.8, 8.5), (11.2, 8.5), (9.0, 15.5)])),
        1 => poly(&[
            (7.5, 0.0),
            (12.0, 0.0),
            (12.0, 18.0),
            (19.5, 18.0),
            (19.5, 22.0),
            (0.0, 22.0),
            (0.0, 18.0),
            (7.5, 18.0),
        ]),
        _ => {
            let bowl = |y: f64, r: f64| {
                let stem = Region2::rect(0.0, k * (y - r), k * 8.0, k * (y + r));
                stem.union(&Region2::circle(k * 8.0, k * y, k * r))
            };
            let hole = |y: f64, r: f64| {
                let stem = Region2::rect(k * 4.0, k * (y - r), k * 8.0, k * (y + r));
                stem.union(&Region2::circle(k * 8.0, k * y, k * r))
            };
            let b = bowl(6.0, 6.0).union(&bowl(15.5, 5.5));
            b.subtract(&hole(6.0, 2.5)).subtract(&hole(15.5, 2.0))
        }
    }
}

/// A shape with corners of all kinds, sometimes with a hole or with arcs.
fn random_shape(d: &mut Dice) -> Region2 {
    let ring = |d: &mut Dice, lo: f64, hi: f64, n: usize| {
        let turn = d.at(0.0, 1.0);
        let at = |j: usize| {
            let a = std::f64::consts::TAU * (j as f64 + turn) / n as f64;
            let (s, c) = libm::sincos(a);
            let r = d.at(lo, hi);
            (r * c, r * s)
        };
        let p: Vec<_> = (0..n).map(at).collect();
        Region2::polygon(&p)
    };
    let large = d.at(4.0, 13.0);
    let n = 3 + d.pick(6);
    let mut r = ring(d, 0.35 * large, large, n);
    if d.pick(3) == 0 {
        // Round corners, some with a smaller radius than the tip.
        let by = d.at(0.1, 1.0);
        r = r.offset(-by).offset(by);
    }
    if large > 8.0 && d.pick(2) == 0 {
        let n = 3 + d.pick(4);
        r = r.subtract(&ring(d, 0.6, 0.2 * large, n));
    }
    r
}

/// What [`compare`] found at most, mm: the plug out of the hole, the hole not
/// filled by the plug of a pointed tool, and the gap in parts of 2·Rt/t.
#[derive(Copy, Clone, Default, Debug)]
struct Found {
    out: f64,
    open: f64,
    gap: f64,
}

/// One random inlay, its halves compared at every height.
fn compare(case: u64) -> Found {
    let mut d = Dice(1470 + 97 * case);
    d.at(0.0, 1.0);
    let art = match case % 4 {
        0 => letter(d.pick(3), d.of(&[0.4, 0.7, 1.0])),
        _ => random_shape(&mut d),
    };
    let tip = if case.is_multiple_of(3) {
        0.0
    } else {
        d.at(0.05, 0.6)
    };
    let half = d.of(&[10.0, 15.0, 30.0, 45.0, 60.0]);
    let deep = d.at(0.8, 5.0);
    let f = fit(half, tip, deep, d.at(0.0, 0.4) * deep);
    let what = format!("case {case}: {f:?}\n{art:?}");
    let s = f.shape(&art);
    let mut found = Found::default();
    if s.is_empty() {
        return found;
    }
    let m = if tip > 0.0 { middle(&s) } else { Vec::new() };
    let hs = heights(&f, 5);
    let hole = |h: f64| f.hole_at(&s, h);
    let plug = |h: f64| cut(&f, f.plug_at(&s, h), &m, h);
    for h in &hs {
        let (hole, plug) = (hole(*h), plug(*h));
        let o = out_of(&plug, &hole);
        assert!(o <= FINE, "{what}\n{o} out of the hole at {h}");
        found.out = found.out.max(o);
        if tip == 0.0 {
            let o = out_of(&hole, &plug);
            assert!(o <= 1e-5, "{what}\n{o} open at {h}");
            found.open = found.open.max(o);
        }
    }
    if tip > 0.0 {
        let most = 2.0 * tip / f.tan;
        let gap = over(&f, &hs[..2], hole, plug);
        assert!(
            gap <= most + 0.02,
            "{what}\na gap of {gap}, more than {most}"
        );
        found.gap = gap / most;
    }
    found
}

/// The test that decides everything (D19 §11): at every height the plug is
/// inside the hole, and with a pointed tool it fills it. `INLAY_CASES` gives
/// another number of random shapes.
#[test]
fn the_plug_is_inside_the_pocket_at_every_height() {
    use rayon::prelude::*;
    let cases = std::env::var("INLAY_CASES").map_or(12, |v| v.parse().unwrap());
    let all: Vec<Found> = (0..cases).into_par_iter().map(compare).collect();
    let most = |of: fn(&Found) -> f64| all.iter().map(of).fold(0.0, f64::max);
    println!(
        "{cases} shapes: {:.6} out of the hole, {:.6} open, a gap of {:.3} of 2 Rt/t",
        most(|f| f.out),
        most(|f| f.open),
        most(|f| f.gap)
    );
}
