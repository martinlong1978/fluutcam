// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use crate::cutter::synth::{Builder, iso_v};
use fluut_geom::{Curve3, Frame, UnitVec3, Vec3};
use std::f64::consts::PI;

fn iv(lo: f64, hi: f64) -> Interval {
    Interval { lo, hi }
}

fn polygon(b: &mut Builder, pts: &[(f64, f64)]) -> Vec<(u32, bool)> {
    let n = pts.len();
    (0..n)
        .map(|i| {
            let (a, c) = (pts[i], pts[(i + 1) % n]);
            let (pa, pc) = (Point3::new(a.0, a.1, 0.0), Point3::new(c.0, c.1, 0.0));
            let d = pc - pa;
            let e = b.edge(
                Some(Curve3::line(pa, UnitVec3::new(d).unwrap())),
                iv(0.0, d.length()),
                pa,
            );
            (e, true)
        })
        .collect()
}

#[test]
fn plane_with_hole() {
    let mut b = Builder::new("plate");
    let outer = polygon(
        &mut b,
        &[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)],
    );
    let hole = polygon(&mut b, &[(4.0, 4.0), (4.0, 6.0), (6.0, 6.0), (6.0, 4.0)]);
    b.face(Surface::plane(Frame::world_xy()), true, &[outer, hole]);
    let body = b.build();
    let t = Trim::build(&body, 0, 0.01).unwrap();
    assert!(t.contains(1.0, 1.0));
    assert!(t.contains(9.0, 5.0));
    assert!(!t.contains(5.0, 5.0));
    assert!(!t.contains(11.0, 5.0));
    assert!(!t.contains(5.0, -1.0));
    let uv = t.uv_box();
    assert!((uv.u.lo - 0.0).abs() < 1e-9 && (uv.u.hi - 10.0).abs() < 1e-9);
}

#[test]
fn cylinder_patch_across_seam() {
    let mut b = Builder::new("cyl");
    let s = Surface::cylinder(Frame::world_xy(), 2.0).unwrap();
    b.patch(s, UvBox::new(iv(-1.0, 1.0), iv(0.0, 3.0)));
    let body = b.build();
    let t = Trim::build(&body, 0, 0.001).unwrap();
    assert!(t.contains(0.5, 1.0));
    assert!(t.contains(2.0 * PI - 0.5, 1.0));
    assert!(t.contains(-0.5, 1.0));
    assert!(!t.contains(3.0, 1.0));
    assert!(!t.contains(0.5, 3.5));
    assert!((t.uv_box().u.length() - 2.0).abs() < 1e-6);
}

fn band(same_sense: bool) -> BrepBody {
    let mut b = Builder::new("band");
    let s = Surface::cylinder(Frame::world_xy(), 2.0).unwrap();
    let (c0, r) = iso_v(&s, 0.0, iv(0.0, TAU)).unwrap();
    let (c1, _) = iso_v(&s, 1.0, iv(0.0, TAU)).unwrap();
    let p0 = c0.eval(0.0);
    let p1 = c1.eval(0.0);
    let e0 = b.edge(Some(c0), r, p0);
    let e1 = b.edge(Some(c1), r, p1);
    b.face(s, same_sense, &[vec![(e0, true)], vec![(e1, false)]]);
    b.build()
}

#[test]
fn cylinder_band_of_full_circles() {
    let t = Trim::build(&band(true), 0, 0.001).unwrap();
    for u in [0.0, 1.0, 3.0, 6.2, -2.0, 9.0] {
        assert!(t.contains(u, 0.5), "{u}");
        assert!(!t.contains(u, 1.5), "{u}");
        assert!(!t.contains(u, -0.5), "{u}");
    }
}

fn cap(north: bool) -> BrepBody {
    let mut b = Builder::new("cap");
    let s = Surface::sphere(Frame::world_xy(), 3.0).unwrap();
    let (c, r) = iso_v(&s, 0.5, iv(0.0, TAU)).unwrap();
    let p = c.eval(0.0);
    let e = b.edge(Some(c), r, p);
    // The circle runs +u; the material is on its left (north) when forward.
    b.face(s, true, &[vec![(e, north)]]);
    b.build()
}

#[test]
fn sphere_cap_through_the_pole() {
    let t = Trim::build(&cap(true), 0, 0.001).unwrap();
    assert!(t.contains(1.0, 1.0));
    assert!(t.contains(4.0, 1.5));
    assert!(!t.contains(1.0, 0.2));
    assert!((t.uv_box().v.hi - FRAC_PI_2).abs() < 1e-12);
    let t = Trim::build(&cap(false), 0, 0.001).unwrap();
    assert!(!t.contains(1.0, 1.0));
    assert!(t.contains(4.0, 0.2));
    assert!(t.contains(4.0, -1.5));
}

#[test]
fn reversed_face_sense_flips_the_cap() {
    let mut body = cap(true);
    body.faces[0].same_sense = false;
    let t = Trim::build(&body, 0, 0.001).unwrap();
    assert!(!t.contains(1.0, 1.0));
    assert!(t.contains(1.0, 0.2));
}

#[test]
fn sphere_half_bounded_by_meridians() {
    let mut b = Builder::new("half");
    let s = Surface::sphere(Frame::world_xy(), 3.0).unwrap();
    b.patch(s, UvBox::new(iv(0.0, PI), iv(0.0, FRAC_PI_2)));
    let body = b.build();
    let t = Trim::build(&body, 0, 0.001).unwrap();
    assert!(t.contains(1.0, 1.2));
    assert!(t.contains(3.0, 1.5));
    assert!(!t.contains(4.0, 1.2));
    assert!(!t.contains(1.0, -0.2));
}

#[test]
fn cone_with_apex() {
    let mut b = Builder::new("cone");
    let s = Surface::cone(Frame::world_xy(), 1.0, 0.4).unwrap();
    let apex = -1.0 / libm::tan(0.4);
    b.patch(s, UvBox::new(iv(0.0, TAU), iv(apex, 0.0)));
    let body = b.build();
    let t = Trim::build(&body, 0, 0.001).unwrap();
    assert!(t.contains(1.0, -1.0));
    assert!(t.contains(5.0, apex + 0.01));
    assert!(!t.contains(1.0, 0.5));
}

#[test]
fn tilted_torus_patch() {
    let mut b = Builder::new("torus");
    let f = Frame::new(
        Point3::new(1.0, 2.0, 3.0),
        Vec3::new(0.2, 0.1, 1.0),
        Vec3::new(1.0, 0.0, 0.0),
    )
    .unwrap();
    let s = Surface::torus(f, 5.0, 1.0).unwrap();
    b.patch(s, UvBox::new(iv(5.5, 7.0), iv(2.5, 4.0)));
    let body = b.build();
    let t = Trim::build(&body, 0, 0.001).unwrap();
    assert!(t.contains(6.0, 3.0));
    assert!(t.contains(6.0 - TAU, 3.0 - TAU));
    assert!(!t.contains(6.0, 2.0));
    assert!(!t.contains(5.0, 3.0));
}

#[test]
fn skipping_runs_gives_the_same_answer_as_looking_at_every_segment() {
    // A plate with a round hole of many segments, and a cylinder band.
    let mut b = Builder::new("plate");
    let outer = polygon(
        &mut b,
        &[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)],
    );
    let ring: Vec<(f64, f64)> = (0..200)
        .map(|k| {
            let (s, c) = libm::sincos(k as f64 * 2.0 * PI / 200.0);
            (5.0 + 2.0 * c, 5.0 + 2.0 * s)
        })
        .collect();
    let hole = polygon(&mut b, &ring);
    b.face(Surface::plane(Frame::world_xy()), true, &[outer, hole]);
    let t = Trim::build(&b.build(), 0, 0.001).unwrap();
    assert!(t.chunks.len() > 8);
    let mut n = 0;
    for i in 0..60 {
        for j in 0..60 {
            let (u, v) = (-1.0 + 0.2 * i as f64, -1.0 + 0.2 * j as f64 + 0.013);
            assert_eq!(t.scan(u, v, true), t.scan(u, v, false), "{u} {v}");
            n += usize::from(t.contains(u, v));
        }
    }
    assert!(n > 0);
    // Periodic in a.
    let t = Trim::build(&band(true), 0, 0.001).unwrap();
    for i in 0..80 {
        for j in 0..20 {
            let (u, v) = (-7.0 + 0.2 * i as f64, -2.0 + 0.3 * j as f64);
            assert_eq!(t.scan(u, v, true), t.scan(u, v, false), "{u} {v}");
        }
    }
}

/// The windings of `loops` round `(u, v)`.
fn winding(loops: &[Vec<[f64; 2]>], u: f64, v: f64) -> i32 {
    let mut w = 0;
    for l in loops {
        for (p, q) in l.iter().zip(l.iter().skip(1).chain(l.first())) {
            let side = (q[0] - p[0]) * (v - p[1]) - (q[1] - p[1]) * (u - p[0]);
            if p[1] <= v && q[1] > v && side > 0.0 {
                w += 1;
            } else if q[1] <= v && p[1] > v && side < 0.0 {
                w -= 1;
            }
        }
    }
    w
}

/// Every kind of trim gives closed loops with winding 1 inside the face and
/// 0 outside, over the face's box in (u, v).
#[test]
fn domain_loops_wind_once_round_the_face() {
    let mut bodies = vec![crate::cutter::synth::tiled(2, false)];
    let mut b = Builder::new("plate");
    let outer = polygon(
        &mut b,
        &[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)],
    );
    let hole = polygon(&mut b, &[(1.0, 1.0), (4.0, 9.0), (9.0, 9.0), (6.0, 4.0)]);
    b.face(Surface::plane(Frame::world_xy()), true, &[outer, hole]);
    bodies.push(b.build());
    // Across a seam, round a whole period, and over both poles.
    let sphere = Surface::sphere(Frame::world_xy(), 5.0).unwrap();
    let torus = Surface::torus(Frame::world_xy(), 8.0, 2.0).unwrap();
    let cylinder = Surface::cylinder(Frame::world_xy(), 2.0).unwrap();
    for (s, u, v) in [
        (cylinder, iv(-1.0, 1.0), iv(0.0, 3.0)),
        (sphere.clone(), iv(5.0, 8.0), iv(-0.5, 1.0)),
        (torus.clone(), iv(5.5, 7.5), iv(-1.0, 2.0)),
        (torus, iv(0.0, 2.0), iv(5.5, 8.0)),
    ] {
        let mut b = Builder::new("patch");
        b.patch(s, UvBox::new(u, v));
        bodies.push(b.build());
    }
    for down in [false, true] {
        // A cap of the sphere round either pole, between two half circles.
        let v = if down { -0.6 } else { 0.6 };
        let mut b = Builder::new("cap");
        let halves = [0.0, PI].map(|a| {
            let (c, r) = iso_v(&sphere, v, iv(a, a + PI)).unwrap();
            let p = c.eval(r.lo);
            (b.edge(Some(c), r, p), !down)
        });
        let loops = if down {
            vec![halves[1], halves[0]]
        } else {
            halves.to_vec()
        };
        b.face(sphere.clone(), true, &[loops]);
        bodies.push(b.build());
    }
    let mut rng = crate::cutter::synth::Lcg(124);
    let (mut inside, mut outside) = (0, 0);
    for (k, body) in bodies.iter().enumerate() {
        for f in 0..body.faces.len() as u32 {
            let t = Trim::build(body, f, 1e-3).unwrap();
            let loops = t.domain_loops();
            let uv = t.uv_box();
            for _ in 0..200 {
                let (u, v) = (uv.u.at(rng.uniform()), uv.v.at(rng.uniform()));
                // Points next to the boundary may go either way.
                let is = t.contains(u, v);
                let d = 2e-3;
                let near = [(d, 0.0), (-d, 0.0), (0.0, d), (0.0, -d)]
                    .iter()
                    .any(|(a, b)| t.contains(u + a, v + b) != is);
                if near {
                    continue;
                }
                *if is { &mut inside } else { &mut outside } += 1;
                assert_eq!(
                    winding(&loops, u, v),
                    i32::from(is),
                    "body {k} face {f} at ({u}, {v}): {loops:?}"
                );
            }
        }
    }
    assert!(inside > 1000 && outside > 50, "{inside} {outside}");
}

/// Beside coarse polylines the edges decide: `may_hold` agrees with a trim
/// from edge points a thousand times closer, on both sides of the edges.
#[test]
fn beside_the_polylines_the_edges_decide() {
    let sphere = Surface::sphere(Frame::world_xy(), 5.0).unwrap();
    let mut bodies = vec![crate::cutter::synth::tiled(3, true)];
    for same in [true, false] {
        // A disc with a hole, a cap, and a notched plate of a round edge and
        // straight ones, with convex and reflex corners.
        let ring = |b: &mut Builder, r: f64, z: f64, on: bool| {
            let f = Frame::new(
                Point3::new(0.0, 0.0, z),
                Vec3::new(0.0, 0.0, 1.0),
                Vec3::new(1.0, 0.0, 0.0),
            )
            .unwrap();
            let c = Curve3::circle(f, r).unwrap();
            let p = c.eval(0.0);
            vec![(b.edge(Some(c), iv(0.0, TAU), p), on)]
        };
        let mut b = Builder::new("disc");
        let (outer, hole) = (ring(&mut b, 6.0, 0.0, same), ring(&mut b, 2.0, 0.0, !same));
        b.face(Surface::plane(Frame::world_xy()), same, &[outer, hole]);
        bodies.push(b.build());
        let mut b = Builder::new("cap");
        let rim = ring(&mut b, 4.0, 3.0, same);
        b.face(sphere.clone(), same, &[rim]);
        bodies.push(b.build());
        let mut b = Builder::new("notched");
        let c = Curve3::circle(Frame::world_xy(), 6.0).unwrap();
        let arc = b.edge(Some(c), iv(0.0, 1.5 * PI), Point3::new(6.0, 0.0, 0.0));
        let mut sides = vec![(arc, same)];
        for (p, q) in [
            (Point3::new(0.0, -6.0, 0.0), Point3::new(0.5, 0.5, 0.0)),
            (Point3::new(0.5, 0.5, 0.0), Point3::new(6.0, 0.0, 0.0)),
        ] {
            let d = q - p;
            let l = Curve3::line(p, UnitVec3::new(d).unwrap());
            sides.push((b.edge(Some(l), iv(0.0, d.length()), p), same));
        }
        if !same {
            sides.reverse();
        }
        b.face(Surface::plane(Frame::world_xy()), same, &[sides]);
        bodies.push(b.build());
    }
    let mut rng = crate::cutter::synth::Lcg(153);
    let (mut taken, mut left_out) = (0, 0);
    for body in &bodies {
        for f in 0..body.faces.len() as u32 {
            let s = &body.surfaces[body.faces[f as usize].surface as usize];
            let coarse = Trim::build(body, f, 1e-2).unwrap();
            let fine = Trim::build(body, f, 1e-5).unwrap();
            let pts: Vec<(f64, f64)> = fine.loops_uv().concat();
            for _ in 0..400 {
                let (u, v) = pts[(rng.uniform() * pts.len() as f64) as usize];
                let d = s.derivs(u, v);
                let mut off = |l: f64| 0.02 * (rng.uniform() - 0.5) / l.max(1e-3);
                let (u, v) = (u + off(d.su.length()), v + off(d.sv.length()));
                if let Surface::BSpline(b) = s
                    && !(b.domain().u.contains(u) && b.domain().v.contains(v))
                {
                    // The surface ends there: no point of it is outside.
                    continue;
                }
                let (h, k) = (1e-4 / d.su.length(), 1e-4 / d.sv.length());
                let is = fine.contains(u, v);
                let beside = [(h, 0.0), (-h, 0.0), (0.0, k), (0.0, -k)];
                if coarse.contains(u, v)
                    || beside.iter().any(|x| fine.contains(u + x.0, v + x.1) != is)
                {
                    continue;
                }
                *if is { &mut taken } else { &mut left_out } += 1;
                assert_eq!(
                    coarse.may_hold(s, u, v),
                    is,
                    "{} face {f} at ({u}, {v})",
                    body.name
                );
            }
        }
    }
    assert!(taken > 300 && left_out > 1000, "{taken} {left_out}");
}

/// The points of a small circle round a pole are up to a quarter turn apart,
/// and the search for the next one can step over the pole.
#[test]
fn sphere_with_a_very_small_hole_at_the_pole() {
    for r in [0.2516631904966889, 5.0, 40.0] {
        for hole in [5e-4, 8e-4, 2e-3, 1e-2, 0.1] {
            let s = Surface::sphere(Frame::world_xy(), r).unwrap();
            for sign in [-1.0, 1.0] {
                let v = FRAC_PI_2 - hole / r;
                let band = if sign < 0.0 { iv(-v, -0.1) } else { iv(0.1, v) };
                let mut b = Builder::new("ball with a hole");
                b.patch(s.clone(), UvBox::new(iv(0.0, TAU), band));
                let t = Trim::build(&b.build(), 0, 0.001).unwrap();
                for i in 0..60 {
                    let (u, w) = (0.1 * f64::from(i) + 0.05, f64::from(i % 10) / 10.0);
                    let v = band.at(0.05 + 0.9 * w);
                    assert!(t.contains(u, v), "{r} {hole} {sign}: ({u}, {v})");
                    assert!(!t.contains(u, -v), "{r} {hole} {sign}: ({u}, {v})");
                }
            }
        }
    }
}

/// A thin tube that leans, swept along a line, with its seam on the side it
/// leans to: a coarse search over both its parameters ends exactly opposite.
#[test]
fn leaning_thin_tubes_have_their_own_trims() {
    let mut rng = crate::cutter::synth::Lcg(35);
    for k in 0..300 {
        let mut at = |lo: f64, hi: f64| lo + (hi - lo) * rng.uniform();
        let r = 0.02 * libm::pow(100.0, at(0.0, 1.0));
        let c = Curve3::circle(Frame::world_xy(), r).unwrap();
        let dir = UnitVec3::new(Vec3::new(at(-0.6, 0.6), 0.0, 1.0)).unwrap();
        let s = Surface::extrusion(c.clone(), dir);
        let h = at(0.1, 4.0);
        let u = iv(0.0, TAU);
        let mut b = Builder::new("tube");
        let rim = |b: &mut Builder, z: f64| {
            let f = Frame::new(
                Point3::new(0.0, 0.0, 0.0) + dir.get() * z,
                Vec3::new(0.0, 0.0, 1.0),
                Vec3::new(1.0, 0.0, 0.0),
            )
            .unwrap();
            let c = Curve3::circle(f, r).unwrap();
            let p = c.eval(u.lo);
            b.edge(Some(c), u, p)
        };
        let (low, high) = (rim(&mut b, -h), rim(&mut b, h));
        let p = c.eval(u.lo) + dir.get() * -h;
        let seam = b.edge(Some(Curve3::line(p, dir)), iv(0.0, 2.0 * h), p);
        b.face(
            s,
            true,
            &[vec![
                (low, true),
                (seam, true),
                (high, false),
                (seam, false),
            ]],
        );
        let t = Trim::build(&b.build(), 0, 0.001).unwrap();
        for i in 0..40 {
            let (u, v) = (at(0.0, TAU), at(-0.95, 0.95) * h);
            assert!(t.contains(u, v), "{k} {i}: ({u}, {v}), r {r}, h {h}");
            assert!(
                !t.contains(u, v + 2.0 * h * v.signum()),
                "{k} {i}: ({u}, {v})"
            );
        }
    }
}
