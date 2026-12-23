// SPDX-License-Identifier: MIT OR Apache-2.0

//! Faces whose trim cannot be built, or was built empty or in part with no
//! word of it (#165). What a trim should hold is known here from the shape
//! itself, and its area is measured by counting points of the surface.

use super::*;
use crate::cutter::synth::{Builder, iso_u, iso_v};
use crate::cutter::{BuildOptions, Cutter, DropOptions, QueryGeometry, drop};
use fluut_geom::{BSplineCurve3, BSplineSurface, Frame, UnitVec3};
use std::sync::Arc;

fn iv(lo: f64, hi: f64) -> Interval {
    Interval { lo, hi }
}

/// The area of face 0 of `body` by its trim, counted on a grid over `uv`.
fn area(body: &BrepBody, uv: UvBox) -> f64 {
    let t = Trim::build(body, 0, 1e-3).unwrap();
    let s = &body.surfaces[0];
    const N: usize = 300;
    let mut sum = 0.0;
    for i in 0..N * N {
        let at = |r: Interval, k: usize| r.at((k as f64 + 0.5) / N as f64);
        let (u, v) = (at(uv.u, i % N), at(uv.v, i / N));
        if t.contains(u, v) {
            let (_, su, sv) = s.derivs1(u, v);
            sum += su.cross(sv).length();
        }
    }
    sum * uv.u.length() * uv.v.length() / (N * N) as f64
}

fn assert_area(what: &str, body: &BrepBody, uv: UvBox, want: f64) {
    let got = area(body, uv);
    assert!(
        (got - want).abs() < 0.02 * want,
        "{what}: {got}, not {want}"
    );
}

fn why(body: &BrepBody) -> TrimError {
    Trim::build(body, 0, 1e-3).unwrap_err()
}

/// An edge of curve `c` over its natural range.
fn whole(b: &mut Builder, c: Curve3) -> u32 {
    let r = c.natural_range().unwrap_or(iv(0.0, TAU));
    let p = c.eval(r.lo);
    b.edge(Some(c), r, p)
}

/// The poles of a closed spline curve about X, nearly round, of radius 5.
fn ring(x: impl Fn(usize) -> f64) -> Vec<Point3> {
    const N: usize = 12;
    (0..=N)
        .map(|i| {
            let (s, c) = libm::sincos(TAU * (i % N) as f64 / N as f64);
            Point3::new(x(i), 5.0 * s, 5.0 * c)
        })
        .collect()
}

fn knots(n: usize) -> Vec<f64> {
    let inner = n - 3;
    let mut k = vec![0.0; 3];
    k.extend((0..=inner).map(|i| i as f64 / inner as f64));
    k.extend([1.0; 3]);
    k
}

fn spline(poles: Vec<Point3>) -> Curve3 {
    let k = knots(poles.len());
    Curve3::BSpline(Arc::new(BSplineCurve3::new(3, k, poles, None).unwrap()))
}

/// A tube along X from 0 to 20 of a spline that comes back to its start, as
/// files write it: nothing says that it is closed. It has an edge round each
/// end and none along it. Those edges start at the seam, or a third of the way
/// round, and are straight or waves.
fn tube(waves: f64, extruded: bool, seam: bool) -> BrepBody {
    let low = |i: usize| waves * libm::sin(TAU * (i % 12) as f64 / 12.0);
    let (a, z) = (ring(|_| 0.0), ring(|_| 20.0));
    let n = a.len();
    let s = if extruded {
        Surface::extrusion(
            spline(a.clone()),
            UnitVec3::new(Vec3::new(1.0, 0.0, 0.0)).unwrap(),
        )
    } else {
        // Longer than the face, so that its edges are not at the end.
        let poles = (0..n)
            .flat_map(|i| [-10.0, 30.0].map(|x| Point3::new(x, a[i].y(), a[i].z())))
            .collect();
        let k = vec![0.0, 0.0, 1.0, 1.0];
        Surface::BSpline(Arc::new(
            BSplineSurface::new(3, 1, knots(n), k, poles, n, 2, None).unwrap(),
        ))
    };
    let mut b = Builder::new("tube");
    let first = whole(&mut b, spline(ring(low)));
    let last = whole(&mut b, spline(z));
    let loops = if seam {
        let (p, q) = (Point3::new(0.0, 0.0, 5.0), Vec3::new(1.0, 0.0, 0.0));
        let along = b.edge(
            Some(Curve3::line(p, UnitVec3::new(q).unwrap())),
            iv(0.0, 20.0),
            p,
        );
        vec![vec![
            (first, true),
            (along, true),
            (last, false),
            (along, false),
        ]]
    } else {
        vec![vec![(first, true)], vec![(last, false)]]
    };
    b.face(s, true, &loops);
    b.build()
}

/// A face round a spline that is closed without its file saying so.
#[test]
fn a_tube_of_a_spline_that_meets_itself_is_whole() {
    for extruded in [false, true] {
        for waves in [0.0, 2.0] {
            for seam in [false, true] {
                if seam && waves > 0.0 {
                    continue;
                }
                let what = format!("extruded {extruded}, waves {waves}, seam {seam}");
                let body = tube(waves, extruded, seam);
                let v = if extruded {
                    iv(-5.0, 25.0)
                } else {
                    iv(0.0, 1.0)
                };
                // Round the poles' polygon the spline is a little shorter.
                let whole = spline(ring(|_| 0.0));
                let round: f64 = (0..4000)
                    .map(|i| {
                        let at = |i: usize| whole.eval(i as f64 / 4000.0);
                        at(i).distance(at(i + 1))
                    })
                    .sum();
                assert_area(&what, &body, UvBox::new(iv(0.0, 1.0), v), 20.0 * round);
                // The top of the tube holds a tool, all round and at the seam.
                let q = QueryGeometry::new(&body, &BuildOptions::default()).unwrap();
                let ball = Cutter::ball(2.0).unwrap();
                for y in [-3.0, -1.0, -0.01, 0.0, 0.01, 1.0, 3.0] {
                    let at = |x: f64| {
                        let o = DropOptions::default();
                        drop(&q, &ball, x, y, &o, &mut Default::default()).map(|c| c.tau)
                    };
                    let tau = at(10.0).unwrap_or(f64::NEG_INFINITY);
                    let want = (0..4000)
                        .map(|i| whole.eval(f64::from(i) / 4000.0))
                        .filter(|p| (p.y() - y).abs() < 1.0)
                        .map(|p| p.z() + (1.0 - (p.y() - y) * (p.y() - y)).sqrt() - 1.0)
                        .fold(f64::NEG_INFINITY, f64::max);
                    assert!(
                        (tau - want).abs() < 1e-4,
                        "{what}, y {y}: {tau}, not {want}"
                    );
                }
            }
        }
    }
}

/// Half a cone whose two straight edges end beside its point, a few
/// millionths of a millimetre off it and of each other: a real part has it.
#[test]
fn half_a_cone_with_a_loose_point_is_whole() {
    let (r, half) = (1.5875, 1.0297442575);
    let s = Surface::cone(Frame::world_xy(), r, half).unwrap();
    let high = r / libm::tan(half);
    let slant = 2.0 * high / libm::cos(half);
    for miss in [0.0, 1e-9, 3e-6, 1e-4, 4e-3] {
        let mut b = Builder::new("point of a drill");
        let rim = iso_v(&s, high, iv(0.0, PI)).unwrap();
        let arc = b.edge(Some(rim.0.clone()), rim.1, rim.0.eval(0.0));
        let mut side = |u: f64, by: f64| {
            let top = s.eval(u, high);
            let point = Point3::new(0.0, 0.0, -high + by);
            let d = UnitVec3::new(top - point).unwrap();
            let range = iv(0.0, (top - point).length());
            b.edge(Some(Curve3::line(point, d)), range, point)
        };
        let (back, on) = (side(PI, 0.0), side(0.0, miss));
        b.face(
            s.clone(),
            true,
            &[vec![(arc, true), (back, false), (on, true)]],
        );
        let body = b.build();
        let uv = UvBox::new(iv(0.0, TAU), iv(-high, high));
        let want = 0.5 * PI * 2.0 * r * slant;
        assert_area(&format!("off by {miss}"), &body, uv, want);
    }
}

/// A circle about `axis` as an edge.
fn circle(b: &mut Builder, at: Point3, axis: Vec3, r: f64) -> u32 {
    let x = if axis.x().abs() < 0.9 {
        Vec3::new(1.0, 0.0, 0.0)
    } else {
        Vec3::new(0.0, 1.0, 0.0)
    };
    let f = Frame::new(at, axis, x).unwrap();
    whole(b, Curve3::circle(f, r).unwrap())
}

/// A ball and a ring with one round hole in the side, their only edge. Which
/// side of it is the face only its direction says.
#[test]
fn all_of_a_ball_or_ring_but_a_hole_in_its_side() {
    let (r, hole) = (5.0f64, 1.5f64);
    let out = (r * r - hole * hole).sqrt();
    let cap = TAU * r * (r - out);
    let sphere = Surface::sphere(Frame::world_xy(), r).unwrap();
    let uv = UvBox::new(iv(0.0, TAU), iv(-FRAC_PI_2, FRAC_PI_2));
    for dir in [
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(-1.0, 0.0, 0.0),
        Vec3::new(0.6, 0.0, 0.8),
        Vec3::new(0.0, 0.0, 1.0),
    ] {
        for (rest, same) in [(false, true), (true, true), (false, false), (true, false)] {
            let mut b = Builder::new("ball");
            let e = circle(&mut b, Point3::new(0.0, 0.0, 0.0) + dir * out, dir, hole);
            // Seen from outside, the cap is to the left of the circle.
            b.face(sphere.clone(), same, &[vec![(e, rest != same)]]);
            let want = if rest { 2.0 * TAU * r * r - cap } else { cap };
            let what = format!("ball {dir:?}, rest {rest}, same {same}");
            assert_area(&what, &b.build(), uv, want);
        }
    }
    // The outermost circle of a ring cut by a plane: its area by counting.
    let (big, small) = (8.0, 3.0);
    let torus = Surface::torus(Frame::world_xy(), big, small).unwrap();
    let uv = UvBox::new(iv(0.0, TAU), iv(0.0, TAU));
    let rim = |b: &mut Builder| {
        // A square in the parameters.
        let c = [(-0.3, -0.4), (0.3, -0.4), (0.3, 0.4), (-0.3, 0.4)];
        let mut e = |iso: Option<(Curve3, Interval)>| {
            let (c, r) = iso.unwrap();
            let p = c.eval(r.lo);
            b.edge(Some(c), r, p)
        };
        let (u, v) = (iv(c[0].0, c[1].0), iv(c[0].1, c[2].1));
        [
            (e(iso_v(&torus, v.lo, u)), true),
            (e(iso_u(&torus, u.hi, v)), true),
            (e(iso_v(&torus, v.hi, u)), false),
            (e(iso_u(&torus, u.lo, v)), false),
        ]
    };
    let patch = 0.6 * small * (0.8 * big + small * 2.0 * libm::sin(0.4));
    for rest in [false, true] {
        let mut b = Builder::new("ring");
        let mut l = rim(&mut b).to_vec();
        if rest {
            l.reverse();
            for x in &mut l {
                x.1 = !x.1;
            }
        }
        b.face(torus.clone(), true, &[l]);
        let all = TAU * TAU * big * small;
        let want = if rest { all - patch } else { patch };
        let near = UvBox::new(iv(-0.5, 0.5), iv(-0.5, 0.5));
        let over = if rest { uv } else { near };
        assert_area(&format!("ring, rest {rest}"), &b.build(), over, want);
    }
}

/// The tube of a ring between two circles, more than half of the way round:
/// the shorter way between them is not the face.
#[test]
fn a_ring_between_two_circles_has_the_part_its_edges_say() {
    let (big, small) = (8.0, 3.0);
    let torus = Surface::torus(Frame::world_xy(), big, small).unwrap();
    let uv = UvBox::new(iv(0.0, TAU), iv(0.0, TAU));
    for (lo, hi) in [(1.0, 2.0), (1.0, 5.5), (5.5, 7.5), (4.0, 9.5), (0.0, 6.0)] {
        for along in [true, false] {
            let mut b = Builder::new("ring");
            let mut e = |x: f64| {
                let (c, r) = if along {
                    iso_v(&torus, x, iv(0.0, TAU)).unwrap()
                } else {
                    iso_u(&torus, x, iv(0.0, TAU)).unwrap()
                };
                let p = c.eval(r.lo);
                b.edge(Some(c), r, p)
            };
            let (a, z) = (e(lo), e(hi));
            b.face(torus.clone(), true, &[vec![(a, along)], vec![(z, !along)]]);
            let want = if along {
                TAU * small * (big * (hi - lo) + small * (libm::sin(hi) - libm::sin(lo)))
            } else {
                TAU * small * big * (hi - lo)
            };
            assert_area(&format!("{lo} to {hi}, {along}"), &b.build(), uv, want);
        }
    }
}

/// Each reason a face has no trim.
#[test]
fn a_face_that_its_edges_do_not_bound_has_no_trim() {
    let x = Vec3::new(1.0, 0.0, 0.0);
    // A round bar, and a tube of a spline, with an edge at one end only.
    let frame = Frame::new(Point3::new(0.0, 0.0, 0.0), x, Vec3::new(0.0, 0.0, 1.0)).unwrap();
    for forward in [true, false] {
        let mut b = Builder::new("bar");
        let e = circle(&mut b, Point3::new(0.0, 0.0, 0.0), x, 5.0);
        let side = Surface::cylinder(frame, 5.0).unwrap();
        b.face(side, true, &[vec![(e, forward)]]);
        assert_eq!(why(&b.build()), TrimError::NoPole);
        for extruded in [false, true] {
            let mut body = tube(0.0, extruded, false);
            body.faces[0].loops.truncate(1);
            body.coedges[0].forward = forward;
            assert_eq!(why(&body), TrimError::NoPole, "{extruded} {forward}");
        }
    }
    // No edges on a surface without an end.
    let mut b = Builder::new("plane");
    b.face(Surface::plane(Frame::world_xy()), true, &[]);
    assert_eq!(why(&b.build()), TrimError::Unbounded);
    // A circle round a ring and one round its tube.
    let torus = Surface::torus(Frame::world_xy(), 8.0, 3.0).unwrap();
    let mut b = Builder::new("ring");
    let turn = iv(0.0, TAU);
    let (c, d) = (
        iso_v(&torus, 1.0, turn).unwrap(),
        iso_u(&torus, 1.0, turn).unwrap(),
    );
    let (c, d) = (whole(&mut b, c.0), whole(&mut b, d.0));
    b.face(torus, true, &[vec![(c, true)], vec![(d, true)]]);
    assert_eq!(why(&b.build()), TrimError::WrapsBothWays);
    // Half a disc without its straight edge, and without its round one: the
    // first closed by itself, the second had nothing in it.
    for keep in [0, 1] {
        let disc = Curve3::circle(Frame::world_xy(), 6.0).unwrap();
        let p = Point3::new(-6.0, 0.0, 0.0);
        let mut b = Builder::new("half a disc");
        let edges = [
            b.edge(Some(disc), iv(0.0, PI), Point3::new(6.0, 0.0, 0.0)),
            b.edge(
                Some(Curve3::line(p, UnitVec3::new(x).unwrap())),
                iv(0.0, 12.0),
                p,
            ),
        ];
        let plane = Surface::plane(Frame::world_xy());
        b.face(plane, true, &[vec![(edges[keep], true)]]);
        assert!(matches!(why(&b.build()), TrimError::Open(_)), "{keep}");
    }
    // A plate whose edges are 1 mm above it.
    let mut b = Builder::new("disc");
    let up = Point3::new(0.0, 0.0, 1.0);
    let e = circle(&mut b, up, Vec3::new(0.0, 0.0, 1.0), 5.0);
    b.face(Surface::plane(Frame::world_xy()), true, &[vec![(e, true)]]);
    assert!(matches!(why(&b.build()), TrimError::Off(_)));
}
