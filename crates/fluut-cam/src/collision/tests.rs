// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use fluut_model::tools::ToolLibrary;

fn pos(x: f64, y: f64, z: f64) -> AxisPos {
    AxisPos::xyz(Point3::new(x, y, z))
}

fn cut(a: AxisPos, b: AxisPos) -> Segment {
    Segment::Line {
        a,
        b,
        m: MotionInfo::new(Motion::Cut, FeedRef::Cut, 0.01),
    }
}

#[test]
fn parts_follow_the_tool() {
    let src = "format = \"fluut.tools/1\"\nid = \"lib\"\n\
               [[tool]]\nid = \"a\"\nshape = \"ball\"\ndiameter = 6\nflute_length = 2\n\
               overall_length = 30\nholder = { diameter = 20, length = 40 }\n\
               [[tool]]\nid = \"b\"\nshape = \"flat\"\ndiameter = 6\nflute_length = 20\n\
               shank_diameter = 8\n\
               [[tool]]\nid = \"c\"\nshape = \"flat\"\ndiameter = 6\n";
    let tools = ToolLibrary::parse(src).unwrap().0.tools;
    // A flute length below the ball's radius starts at the ball's top.
    assert_eq!(
        parts(&tools[0]),
        vec![
            Part {
                kind: PartKind::Flute,
                radius: 3.0 - FLUTE_GAP,
                bottom: 3.0,
            },
            Part {
                kind: PartKind::Holder,
                radius: 10.0,
                bottom: 30.0,
            },
        ]
    );
    assert_eq!(
        parts(&tools[1]),
        vec![Part {
            kind: PartKind::Shank,
            radius: 4.0,
            bottom: 20.0,
        }]
    );
    assert!(parts(&tools[2]).is_empty());
}

#[test]
fn lerp_ends_are_exact_and_axes_move_together() {
    let a = AxisPos {
        xyz: Point3::new(0.1, 0.2, 0.3),
        a: Some(10.0),
        b: None,
    };
    let b = AxisPos {
        xyz: Point3::new(1.7, -2.9, 3.3),
        a: Some(100.0),
        b: None,
    };
    assert!(lerp(&a, &b, 0.0).same_bits(&a));
    assert!(lerp(&a, &b, 1.0).same_bits(&b));
    let m = lerp(&a, &b, 0.5);
    assert!((m.a.unwrap() - 55.0).abs() < 1e-12);
    assert!((m.xyz.x() - 0.9).abs() < 1e-12);
    // A part of a line keeps its motion; nothing of no length.
    let s = cut(a, b);
    let p = sub(&s, 0.25, 0.5).unwrap();
    assert!(p.start().unwrap().same_bits(&lerp(&a, &b, 0.25)));
    assert_eq!(p.motion(), s.motion());
    assert!(sub(&s, 0.5, 0.5).is_none());
    assert_eq!(sub(&s, 0.0, 1.0), Some(s));
}

#[test]
fn a_gap_is_linked_round_at_the_top() {
    let mut b = Builder::new(50.0, 8.0, None);
    b.push(
        cut(pos(0.0, 0.0, 5.0), pos(10.0, 0.0, 5.0)),
        PassKind::Cut,
        None,
    );
    b.detached = true;
    b.push(
        cut(pos(20.0, 0.0, 4.0), pos(30.0, 0.0, 4.0)),
        PassKind::Cut,
        None,
    );
    b.flush();
    b.detached = true;
    b.finish();
    let r = ToolpathResult::new(b.passes).unwrap();
    let kinds: Vec<PassKind> = r.passes().iter().map(|p| p.kind).collect();
    assert_eq!(
        kinds,
        [
            PassKind::Link,
            PassKind::Cut,
            PassKind::Link,
            PassKind::Cut,
            PassKind::Retract
        ]
    );
    let moves: Vec<(Motion, [f64; 3])> = r
        .segments()
        .map(|s| {
            let e = s.end().unwrap().xyz;
            (s.motion().unwrap().motion, [e.x(), e.y(), e.z()])
        })
        .collect();
    assert_eq!(
        moves,
        [
            (Motion::Rapid, [0.0, 0.0, 8.0]),
            (Motion::Plunge, [0.0, 0.0, 5.0]),
            (Motion::Cut, [10.0, 0.0, 5.0]),
            (Motion::Retract, [10.0, 0.0, 50.0]),
            (Motion::Rapid, [20.0, 0.0, 50.0]),
            (Motion::Rapid, [20.0, 0.0, 8.0]),
            (Motion::Plunge, [20.0, 0.0, 4.0]),
            (Motion::Cut, [30.0, 0.0, 4.0]),
            (Motion::Retract, [30.0, 0.0, 50.0]),
        ]
    );
    assert_eq!(r.segments().next().unwrap().start().unwrap().xyz.z(), 50.0);
}

#[test]
fn a_rotary_gap_turns_a_at_the_top() {
    let at = |x: f64, z: f64, a: f64| AxisPos {
        xyz: Point3::new(x, 0.0, z),
        a: Some(a),
        b: None,
    };
    let mut b = Builder::new(25.0, 25.0, None);
    b.push(
        cut(at(0.0, 8.0, 0.0), at(5.0, 8.0, 0.0)),
        PassKind::Cut,
        None,
    );
    b.detached = true;
    b.push(
        cut(at(5.0, 8.0, 90.0), at(9.0, 8.0, 90.0)),
        PassKind::Cut,
        None,
    );
    b.flush();
    let r = ToolpathResult::new(b.passes).unwrap();
    let across = r
        .segments()
        .find(|s| s.motion().unwrap().motion == Motion::Rapid)
        .unwrap();
    assert!(matches!(across, Segment::Rotary { radius, .. } if *radius == 25.0));
    assert_eq!(across.start().unwrap().a, Some(0.0));
    assert_eq!(across.end().unwrap().a, Some(90.0));
}

#[test]
fn progress_of_the_type_and_the_check_share_the_bar() {
    struct Rec(Mutex<Vec<(u64, u64)>>);
    impl Monitor for Rec {
        fn progress(&self, d: u64, t: u64) {
            self.0.lock().unwrap().push((d, t));
        }
    }
    let rec = Rec(Mutex::new(Vec::new()));
    Head(&rec).progress(5, 5);
    Tail(&rec).progress(0, 4);
    Tail(&rec).progress(4, 4);
    assert_eq!(*rec.0.lock().unwrap(), [(45, 50), (36, 40), (40, 40)]);
}

use std::sync::Mutex;

// ── Rotary bridges over round faces (#97) ──────────────────────────────

mod arms;
mod contact;

mod rotary_bridges {
    use super::super::radii::Radii;
    use super::*;
    use crate::cutter::synth::{Builder, bspline_square, cuboid};
    use crate::geometry::SetupBody;
    use fluut_geom::{Frame, Interval, Surface, UvBox, Vec3};
    use std::f64::consts::{PI, TAU};

    /// The parts of a short tool: a flat cutter of radius 3 (bottom 0) and
    /// a Ø20 holder 5 mm up.
    const PARTS: [(f64, f64); 2] = [(3.0, 0.0), (10.0, 5.0)];

    fn iv(lo: f64, hi: f64) -> Interval {
        Interval { lo, hi }
    }

    /// A frame at `o` whose axis is `z`.
    fn frame(o: [f64; 3], z: [f64; 3], x: [f64; 3]) -> Frame {
        Frame::new(
            Point3::new(o[0], o[1], o[2]),
            Vec3::new(z[0], z[1], z[2]),
            Vec3::new(x[0], x[1], x[2]),
        )
        .unwrap()
    }

    /// A surface patch over `uv` in two halves along u (a whole turn as one
    /// patch would have its seam edges on top of each other).
    fn halves(b: &mut Builder, s: Surface, u: Interval, v: Interval) {
        let m = 0.5 * (u.lo + u.hi);
        b.patch(s.clone(), UvBox::new(iv(u.lo, m), v));
        b.patch(s, UvBox::new(iv(m, u.hi), v));
    }

    fn geometry(bodies: Vec<fluut_topo::BrepBody>) -> SetupGeometry {
        SetupGeometry {
            bodies: bodies
                .into_iter()
                .enumerate()
                .map(|(i, b)| SetupBody {
                    id: format!("b{i}"),
                    geom: BodyGeom::Brep(b),
                })
                .collect(),
        }
    }

    /// A Ø16 shaft along X from 0 to 80 (a cylinder turned about the
    /// rotary axis), with a key 6 wide from X 30 to 50 standing up to
    /// radius 13 on its top at A 0: corners (y ±3, z 13) at radius √178,
    /// 13.0° either side of the top.
    fn keyed_shaft() -> SetupGeometry {
        let mut b = Builder::new("shaft");
        let shaft = Surface::cylinder(frame([0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]), 8.0);
        halves(&mut b, shaft.unwrap(), iv(0.0, TAU), iv(0.0, 80.0));
        let mut k = Builder::new("key");
        cuboid(
            &mut k,
            Point3::new(30.0, -3.0, 0.0),
            Point3::new(50.0, 3.0, 13.0),
        );
        geometry(vec![b.build(), k.build()])
    }

    fn radii(g: &SetupGeometry) -> (Radii, SurfaceQuery<'_>) {
        let q = SurfaceQuery::new(
            g,
            &FaceSets::default(),
            Cutter::flat(2.0 * PIN).unwrap(),
            0.0,
        )
        .unwrap();
        (Radii::new(&q), q)
    }

    /// The tool tip at X `x` and A `a`° (its height does not matter).
    fn at(x: f64, a: f64) -> AxisPos {
        AxisPos {
            xyz: Point3::new(x, 0.0, 30.0),
            a: Some(a),
            b: None,
        }
    }

    fn close(got: f64, want: f64, tol: f64) {
        assert!((got - want).abs() <= tol, "{got} is not {want} (± {tol})");
    }

    #[test]
    fn a_round_face_counts_at_its_true_radius() {
        let (r, _q) = radii(&keyed_shaft());
        // Over the plain shaft: 8 for the cutter, 8 − 5 for the holder, at
        // every A, exactly. (Its box reaches 8·√2 = 11.3.)
        for a in [0.0, 37.0, 90.0, 180.0, 300.0] {
            close(r.need(&at(60.0, a), &at(75.0, a), &PARTS), 8.0, 2e-3);
            close(
                r.need(&at(5.0, a), &at(20.0, a + 90.0), &PARTS[..1]),
                8.0,
                2e-3,
            );
            close(r.need(&at(5.0, a), &at(15.0, a), &PARTS[1..]), 3.0, 2e-3);
        }
        // Beyond the ends nothing is near.
        assert_eq!(
            r.need(&at(90.0, 0.0), &at(95.0, 0.0), &PARTS[..1]),
            f64::NEG_INFINITY
        );
    }

    #[test]
    fn a_move_that_turns_away_from_a_raised_feature_does_not_lift_for_it() {
        let (r, _q) = radii(&keyed_shaft());
        // The key is underneath from A 150° to 210°: only the shaft counts.
        close(
            r.need(&at(20.0, 150.0), &at(60.0, 210.0), &PARTS),
            8.0,
            2e-3,
        );
        close(
            r.need(&at(40.0, 180.0), &at(40.0, 180.0), &PARTS),
            8.0,
            2e-3,
        );
        // At A 90° its side (y 3) is on top: 3 mm out, below the shaft.
        close(r.need(&at(40.0, 90.0), &at(45.0, 90.0), &PARTS), 8.0, 2e-3);
        // Out of reach along X.
        close(
            r.need(&at(56.0, 0.0), &at(70.0, 0.0), &PARTS[..1]),
            8.0,
            2e-3,
        );
        // X and A move together: from X 0 at 180° to X 80 at 0° the tool
        // is within 3 mm of the key (X 27 to 53) only from A 119.25° down
        // to 60.75°, where its top corner is at 3·sin A + 13·cos A.
        let a = 180.0 * (1.0 - 53.0 / 80.0);
        let corner = |a: f64| {
            let t = a * PI / 180.0;
            3.0 * libm::sin(t) + 13.0 * libm::cos(t)
        };
        close(
            r.need(&at(0.0, 180.0), &at(80.0, 0.0), &PARTS[..1]),
            corner(a),
            1e-9,
        );
    }

    /// The height at A `a`° of the key's highest corner: (±3, 13).
    fn corner(a: f64) -> f64 {
        let (s, c) = libm::sincos(a.to_radians());
        3.0 * s.abs() + 13.0 * c
    }

    #[test]
    fn a_move_that_turns_past_a_raised_feature_lifts_for_it() {
        let (r, _q) = radii(&keyed_shaft());
        let top = 178f64.sqrt();
        // Along the key, through A 360 (the corner at −13° comes over the
        // top at 347°).
        close(
            r.need(&at(35.0, 150.0), &at(45.0, 370.0), &PARTS),
            top,
            1e-9,
        );
        // From −10° to 10° the corners (at ±13°) come no nearer the top
        // than at the ends.
        close(
            r.need(&at(35.0, -10.0), &at(45.0, 10.0), &PARTS[..1]),
            corner(10.0),
            1e-9,
        );
        // The holder alone, 5 mm up.
        close(
            r.need(&at(35.0, -10.0), &at(45.0, 10.0), &PARTS[1..]),
            corner(10.0) - 5.0,
            1e-9,
        );
        close(
            r.need(&at(35.0, 20.0), &at(45.0, 40.0), &PARTS),
            corner(20.0),
            1e-9,
        );
        // At A 0 its top face is on top.
        close(r.need(&at(35.0, 0.0), &at(45.0, 0.0), &PARTS), 13.0, 1e-9);
        // From X 20 at 150° to X 60 at 370° the tool is within 3 mm of the
        // key (X 27 to 53) from A 188.5° to 331.5° only: the corner at
        // −13° (347°) gets no nearer the top than 15.5°.
        close(
            r.need(&at(20.0, 150.0), &at(60.0, 370.0), &PARTS[..1]),
            corner(28.5),
            1e-9,
        );
    }

    /// Points of the model as the drops see it: each face sampled on an
    /// `n × n` grid of its parameter box inside its trim, and its edges.
    fn samples(q: &SurfaceQuery, n: usize) -> Vec<Point3> {
        let mut out = Vec::new();
        for g in q.geometries() {
            let b = &*g.body;
            for (fi, f) in g.faces.iter().enumerate() {
                let Some(f) = f else { continue };
                let s = &b.surfaces[b.faces[fi].surface as usize];
                for i in 0..=n {
                    for j in 0..=n {
                        let (u, v) = (
                            f.uv.u.at(i as f64 / n as f64),
                            f.uv.v.at(j as f64 / n as f64),
                        );
                        if f.trim.contains(u, v) {
                            out.push(s.eval(u, v));
                        }
                    }
                }
            }
            for e in &b.edges {
                if let Some(c) = e.curve {
                    for i in 0..=4 * n {
                        out.push(b.curves[c as usize].eval(e.range.at(i as f64 / (4 * n) as f64)));
                    }
                }
            }
        }
        out
    }

    /// The highest of `pts` that a part of radius `rho` passes within reach
    /// of along X on the move from `a` to `b`: each point is in reach while
    /// `|x(t) − x| ≤ ρ`, and is highest at the A then nearest its own angle.
    fn sampled(pts: &[Point3], a: &AxisPos, b: &AxisPos, rho: f64) -> f64 {
        let (xa, xb) = (a.xyz.x(), b.xyz.x());
        let (aa, ab) = (a.a.unwrap().to_radians(), b.a.unwrap().to_radians());
        let mut best = f64::NEG_INFINITY;
        for p in pts {
            let (t0, t1) = if xa == xb {
                if (p.x() - xa).abs() > rho {
                    continue;
                }
                (0.0, 1.0)
            } else {
                let (ta, tb) = (
                    (p.x() - rho - xa) / (xb - xa),
                    (p.x() + rho - xa) / (xb - xa),
                );
                (ta.min(tb).max(0.0), ta.max(tb).min(1.0))
            };
            if t0 > t1 {
                continue;
            }
            let (p0, p1) = (aa + t0 * (ab - aa), aa + t1 * (ab - aa));
            let (lo, hi) = (p0.min(p1), p0.max(p1));
            let (r, g) = (
                (p.y() * p.y() + p.z() * p.z()).sqrt(),
                libm::atan2(p.y(), p.z()),
            );
            // The A nearest the point's angle, a whole number of turns away.
            let k = ((g - lo) / TAU).floor();
            let near = g - k * TAU;
            let z = if near <= hi {
                r
            } else {
                r * libm::cos(g - lo).max(libm::cos(g - hi))
            };
            best = best.max(z);
        }
        best
    }

    /// Shapes not turned about the axis, and turned ones of every kind.
    fn mixed() -> SetupGeometry {
        let mut b = Builder::new("mixed");
        let ax = |o: f64| frame([o, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        // About the axis: a cone, a sphere, a torus.
        let cone = Surface::cone(ax(0.0), 4.0, 0.3).unwrap();
        halves(&mut b, cone, iv(0.0, TAU), iv(0.0, 10.0));
        let sphere = Surface::sphere(ax(20.0), 6.0).unwrap();
        halves(&mut b, sphere, iv(0.0, TAU), iv(-1.2, 1.4));
        let torus = Surface::torus(ax(35.0), 5.0, 2.0).unwrap();
        halves(&mut b, torus, iv(0.0, TAU), iv(-2.5, 2.0));
        // Off the axis: a cross bore's cylinder, a tilted cone, a sphere
        // beside the axis, part of a torus.
        let bore = Surface::cylinder(
            frame([50.0, 1.0, -9.0], [0.0, 0.3, 1.0], [1.0, 0.0, 0.0]),
            3.0,
        );
        halves(&mut b, bore.unwrap(), iv(0.0, TAU), iv(0.0, 18.0));
        let tilted = Surface::cone(
            frame([60.0, 2.0, 1.0], [1.0, 0.2, 0.1], [0.0, 1.0, 0.0]),
            3.0,
            0.4,
        );
        b.patch(tilted.unwrap(), UvBox::new(iv(0.5, 4.0), iv(0.0, 6.0)));
        let beside = Surface::sphere(
            frame([72.0, 4.0, 3.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
            3.0,
        );
        b.patch(beside.unwrap(), UvBox::new(iv(0.3, 3.0), iv(-1.0, 1.2)));
        let ring = Surface::torus(
            frame([85.0, 0.0, 2.0], [0.2, 1.0, 0.0], [1.0, -0.2, 0.0]),
            6.0,
            1.5,
        );
        b.patch(ring.unwrap(), UvBox::new(iv(0.0, 2.5), iv(-1.0, 2.0)));
        // A B-spline patch.
        let (s, edges) = bspline_square(Point3::new(95.0, -6.0, 2.0), 12.0, 6, |i, j| {
            3.0 + (i as f64 - 2.5) * (j as f64 - 2.5) * 0.4
        });
        b.bspline_patch(s, edges);
        // A plane face round the axis.
        let mut k = Builder::new("block");
        cuboid(
            &mut k,
            Point3::new(110.0, -5.0, -7.0),
            Point3::new(118.0, 9.0, 4.0),
        );
        geometry(vec![b.build(), k.build()])
    }

    #[test]
    fn the_bound_is_never_below_the_model_and_close_above_it() {
        // Moves along and across every shape, with A still or turning by
        // various amounts: the bound against the highest of a fine sample of
        // the model's points (faces inside their trims, and edges), each
        // counted at the A the move has while it is in reach. The sample is
        // below the true highest point by a little, so the bound may be above
        // it by that, plus its own slack: none for turned shapes and the
        // hulls of planes and lines, 0.01 mm for the other hulls (times the
        // slope of a steep face at the edge of the part's reach, as the hull
        // is cut 0.01 mm wider along X), up to 0.02 mm where the search along
        // the move stops, and where the move turns A, what its pieces of
        // 0.2 mm (along X, and of arc at the largest radius) add at the edge
        // of a part's reach.
        for g in [keyed_shaft(), mixed()] {
            let (r, q) = radii(&g);
            let pts = samples(&q, 200);
            let mut lcg = crate::cutter::synth::Lcg(7);
            let mut worst = [(0.0f64, String::new()), (0.0f64, String::new())];
            for k in 0..400 {
                let mut u = || lcg.uniform();
                let x0 = -5.0 + 130.0 * u();
                let x1 = x0 + (u() - 0.5) * 30.0;
                let a0 = 360.0 * u() - 180.0;
                let turning = k % 2;
                let a1 = a0
                    + turning as f64 * (u() - 0.5) * [30.0, 200.0, 800.0][(3.0 * u()) as usize % 3];
                let rho = [0.5, 3.0, 10.0][(3.0 * u()) as usize % 3];
                let (a, b) = (at(x0, a0), at(x1, a1));
                let bound = r.need(&a, &b, &[(rho, 0.0)]);
                let truth = sampled(&pts, &a, &b, rho);
                if truth == f64::NEG_INFINITY {
                    continue;
                }
                assert!(
                    bound >= truth - 1e-9,
                    "below the model: {bound} < {truth} on {a:?} {b:?} ρ {rho}"
                );
                if bound - truth > worst[turning].0 {
                    worst[turning] = (
                        bound - truth,
                        format!("{a:?} {b:?} ρ {rho}: {bound} {truth}"),
                    );
                }
            }
            assert!(worst[0].0 < 0.1, "{:?}", worst[0]);
            assert!(worst[1].0 < 0.3, "{:?}", worst[1]);
        }
    }

    // ── Clipped by the part's width in Y (#104) ────────────────────────

    /// The Ø16 shaft of [`keyed_shaft`] with a fin 3 wide from X 30 to 50
    /// standing up to 30 on its top at A 0.
    fn finned_shaft() -> SetupGeometry {
        let mut b = Builder::new("shaft");
        let shaft = Surface::cylinder(frame([0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]), 8.0);
        halves(&mut b, shaft.unwrap(), iv(0.0, TAU), iv(0.0, 80.0));
        let mut k = Builder::new("fin");
        cuboid(
            &mut k,
            Point3::new(30.0, -1.5, 0.0),
            Point3::new(50.0, 1.5, 30.0),
        );
        geometry(vec![b.build(), k.build()])
    }

    /// [`at`] with the tool axis at Y `y`.
    fn at_y(x: f64, y: f64, a: f64) -> AxisPos {
        AxisPos {
            xyz: Point3::new(x, y, 30.0),
            a: Some(a),
            b: None,
        }
    }

    #[test]
    fn a_feature_beside_the_tool_does_not_lift_the_bridge() {
        let (r, _q) = radii(&finned_shaft());
        // At A 60° the fin leans over to Y −26.7 to −25.2 at its tip, whose
        // highest corner is at 1.5·sin 60° + 30·cos 60° = 16.3. The cutter
        // (Y −3 to 3) and the holder (Y −10 to 10) pass beside the tip: the
        // shaft (8) is what they need, not the tip.
        let (a, b) = (at_y(35.0, 0.0, 60.0), at_y(45.0, 0.0, 60.0));
        let tip = 1.5 * libm::sin(PI / 3.0) + 30.0 * libm::cos(PI / 3.0);
        close(r.need(&a, &b, &PARTS), tip, 1e-9);
        close(r.need_in_band(&a, &b, &PARTS), 8.0, 2e-3);
        // The holder's own share: at its edge (Y −10) the fin's upper face
        // is at (10·cos 60° + 1.5) / sin 60° = 7.51, below the shaft's 8.
        close(r.need_in_band(&a, &b, &PARTS[1..]), 3.0, 2e-3);
        // A Ø40 holder reaches the fin's face at Y −20: 13.28 (a flat face counts
        // 0.001 mm off itself, its trim's chord).
        close(
            r.need_in_band(&a, &b, &[(20.0, 5.0)]),
            (20.0 * libm::cos(PI / 3.0) + 1.5) / libm::sin(PI / 3.0) - 5.0,
            2e-3,
        );
        // The tool on the other side of the axis, clear of everything (but
        // for a face's 0.001 mm).
        assert!(
            r.need_in_band(
                &at_y(35.0, 26.0, 60.0),
                &at_y(45.0, 26.0, 60.0),
                &PARTS[..1]
            ) <= 2e-3
        );
        // As the tool, so the A turned the other way: the fin at Y +26.
        let (a, b) = (at_y(35.0, 0.0, -60.0), at_y(45.0, 0.0, -60.0));
        close(r.need_in_band(&a, &b, &PARTS), 8.0, 2e-3);
    }

    #[test]
    fn a_feature_under_the_tool_lifts_the_bridge_as_before() {
        let (r, _q) = radii(&finned_shaft());
        for (a, b) in [
            // Upright under the tool, along it, across it and turning past.
            (at_y(35.0, 0.0, 0.0), at_y(45.0, 0.0, 0.0)),
            (at_y(40.0, -20.0, 0.0), at_y(40.0, 20.0, 0.0)),
            (at_y(35.0, 0.0, -60.0), at_y(45.0, 0.0, 60.0)),
            (at_y(10.0, 0.0, -90.0), at_y(70.0, 0.0, 90.0)),
            // Leaning over, with the tool offset in Y to be over its tip.
            (at_y(35.0, -26.0, 60.0), at_y(45.0, -26.0, 60.0)),
            (at_y(35.0, 26.0, -60.0), at_y(45.0, 26.0, -60.0)),
        ] {
            let (any, band) = (r.need(&a, &b, &PARTS), r.need_in_band(&a, &b, &PARTS));
            assert!(any > 16.0, "{any} on {a:?} {b:?}");
            // Not only close: the same bits.
            assert!(any == band, "{band} is not {any} on {a:?} {b:?}");
        }
        // The fin comes into the holder's band only on the way: at both ends
        // it is well beside it.
        let (a, b) = (at_y(40.0, 0.0, 80.0), at_y(40.0, 0.0, 300.0));
        assert!(r.need_in_band(&a, &b, &PARTS) <= 8.0 + 2e-3);
        let (a, b) = (at_y(40.0, 0.0, 80.0), at_y(40.0, 0.0, -80.0));
        assert!(r.need_in_band(&a, &b, &PARTS) >= 30.0);
    }

    #[test]
    fn a_bridge_that_turns_half_a_turn_counts_what_is_beside_it() {
        // Some controllers turn A the shorter way, whatever the program's
        // angles are between: only a turn of less than a half goes the way
        // the bridge has it.
        let g = finned_shaft();
        let world = World::new(&g, &[], true, None).unwrap();
        // A Ø40 stock cut down to 8 all round but for 60° either side of A 0.
        let mut map = TopMap::cylindrical(20.0, 0.0, 80.0);
        let turned = |a: f64| {
            let p = |x: f64| AxisPos {
                xyz: Point3::new(x, 0.0, 8.0),
                a: Some(a),
                b: None,
            };
            cut(p(-5.0), p(85.0))
        };
        let segs: Vec<Segment> = (6..=30).map(|k| turned(10.0 * k as f64)).collect();
        map.carve(&segs, &Profile::flat(3.0));
        let bridges = Bridges {
            parts: vec![Part {
                kind: PartKind::Flute,
                radius: 3.0,
                bottom: 0.0,
            }],
            cutters: Vec::new(),
            checked: Vec::new(),
            pre: Vec::new(),
            used: 0,
            model: world.model.as_ref(),
            stock: Some((map, None)),
            profile: Profile::flat(3.0),
            rotary: true,
            safety: 1.0,
            high: false,
        };
        let from = at_y(40.0, 0.0, 90.0);
        for turn in [30.0, 179.0] {
            let to = at_y(40.0, 0.0, 90.0 + turn);
            close(bridges.model_need(&from, &to), 8.0, 2e-3);
            let stock = bridges.stock_need(&from, &to);
            assert!((8.0..9.0).contains(&stock), "{stock}");
        }
        for turn in [180.0, 181.0, 300.0, 720.0, -180.0, -181.0] {
            let to = at_y(40.0, 0.0, 90.0 + turn);
            let any = match &bridges.model {
                Some(Model::Rotary(r)) => r.radii().need(&from, &to, &[(3.0, 0.0)]),
                _ => unreachable!(),
            };
            assert_eq!(bridges.model_need(&from, &to), any);
            assert_eq!(bridges.stock_need(&from, &to), 20.0);
        }
    }

    /// The highest of `pts` under a part of radius `rho` on the move from
    /// `a` to `b`, at `n + 1` even steps of it: every point is turned to the
    /// step's A and counts when it is within `rho` of the tool's axis there
    /// (`round`), or, for how close a bound by slab and band can be, within
    /// `rho` of it along X and along Y each. `pts` highest radius first.
    fn dense(pts: &[Point3], a: &AxisPos, b: &AxisPos, rho: f64, n: usize) -> (f64, f64) {
        let mut best = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        let (xl, xh) = (
            a.xyz.x().min(b.xyz.x()) - rho,
            a.xyz.x().max(b.xyz.x()) + rho,
        );
        let near: Vec<&Point3> = pts.iter().filter(|q| q.x() >= xl && q.x() <= xh).collect();
        for k in 0..=n {
            let p = lerp(a, b, k as f64 / n as f64);
            let (s, c) = libm::sincos(p.a.unwrap().to_radians());
            for q in &near {
                let r2 = q.y() * q.y() + q.z() * q.z();
                if best.0 >= 0.0 && r2 <= best.0 * best.0 {
                    break;
                }
                let dx = q.x() - p.xyz.x();
                if dx.abs() > rho {
                    continue;
                }
                let z = q.y() * s + q.z() * c;
                if z <= best.0 {
                    continue;
                }
                let dy = q.y() * c - q.z() * s - p.xyz.y();
                if dy.abs() <= rho {
                    best.1 = best.1.max(z);
                    if dx * dx + dy * dy <= rho * rho {
                        best.0 = z;
                    }
                }
            }
        }
        best
    }

    #[test]
    fn the_bound_in_the_band_is_never_below_the_model() {
        // Random moves over every shape with the tool offset in Y to both
        // sides, by the same at both ends or changing on the way, A still or
        // turning, narrow cutters and holders up to Ø50: the bound against
        // every point of a sample of the model that is really under the part
        // (within its radius, X and Y together) at any of 200 steps.
        let mut clipped = 0;
        for (gi, g) in [keyed_shaft(), finned_shaft(), mixed()].iter().enumerate() {
            let (r, q) = radii(g);
            let mut pts = samples(&q, 60);
            let r2 = |p: &Point3| p.y() * p.y() + p.z() * p.z();
            pts.sort_by(|p, q| r2(q).total_cmp(&r2(p)));
            let cases: Vec<(AxisPos, AxisPos, f64)> = {
                let mut lcg = crate::cutter::synth::Lcg(104 + gi as u64);
                (0..400)
                    .map(|k| {
                        let mut u = || lcg.uniform();
                        let x0 = -5.0 + 130.0 * u();
                        let x1 = x0 + (u() - 0.5) * [0.0, 4.0, 30.0][(3.0 * u()) as usize % 3];
                        let y0 = (u() - 0.5) * 60.0;
                        let y1 = if k % 4 < 2 { y0 } else { (u() - 0.5) * 60.0 };
                        let a0 = 360.0 * u() - 180.0;
                        let turn = [10.0, 60.0, 400.0][(3.0 * u()) as usize % 3];
                        let a1 = a0 + (k % 2) as f64 * (u() - 0.5) * turn;
                        let rho = [0.5, 3.0, 10.0, 25.0][(4.0 * u()) as usize % 4];
                        (at_y(x0, y0, a0), at_y(x1, y1, a1), rho)
                    })
                    .collect()
            };
            let found: Vec<(f64, f64, f64, f64)> = cases
                .par_iter()
                .map(|(a, b, rho)| {
                    let parts = [(*rho, 0.0)];
                    let (round, square) = dense(&pts, a, b, *rho, 200);
                    (
                        r.need(a, b, &parts),
                        r.need_in_band(a, b, &parts),
                        round,
                        square,
                    )
                })
                .collect();
            let mut worst = [(0.0f64, String::new()), (0.0f64, String::new())];
            for (k, (c, (any, band, round, square))) in cases.iter().zip(found).enumerate() {
                assert!(band <= any, "{band} above {any} on {c:?}");
                assert!(
                    band >= round - 1e-9,
                    "below the model: {band} < {round} on {c:?}"
                );
                if any > band + 0.5 {
                    clipped += 1;
                }
                // Below the axis the bound says no more than 0.
                let over = band.max(0.0) - square.max(0.0);
                // (A narrow cutter finds too few of the sample's points.)
                if c.2 >= 3.0 && square > f64::NEG_INFINITY && over > worst[k % 2].0 {
                    worst[k % 2] = (over, format!("{c:?}: {band} {square} (any {any})"));
                }
            }
            // What is over comes from the sample too: its points are up to
            // 1.3 mm apart, and the tool goes up to 0.3 mm between steps.
            assert!(worst[0].0 < 0.5, "{gi}: {:?}", worst[0]);
            assert!(worst[1].0 < 0.5, "{gi}: {:?}", worst[1]);
        }
        assert!(clipped > 300, "only {clipped} of 1200 lower");
    }

    /// A tool position at X `x`, tip `z` and A `a`°.
    fn tip(x: f64, z: f64, a: f64) -> AxisPos {
        AxisPos {
            xyz: Point3::new(x, 0.0, z),
            a: Some(a),
            b: None,
        }
    }

    #[test]
    fn the_check_bound_counts_true_radius_and_only_the_angles_turned() {
        // #105: the check's model bound is the #97 bound.
        let g = keyed_shaft();
        let parts = [Part {
            kind: PartKind::Holder,
            radius: 10.0,
            bottom: 5.0,
        }];
        let world = World::new(&g, &parts, true, None).unwrap();
        // Key underneath (A 180°): shaft top 8, holder bottom at 4 + 5 = 9:
        // clear. (The old any-angle box radius of the key, 13.3, said no.)
        assert!(world.clear(&tip(35.0, 4.0, 180.0), &tip(45.0, 4.0, 180.0)));
        // The same move turning past the top (A 0°): the key's corners
        // stand at 13 under the holder's bottom at 9: not clear.
        assert!(!world.clear(&tip(35.0, 4.0, 0.0), &tip(45.0, 4.0, 0.0)));
        // Turning past the key (A 150° to 210°): the key stays below the
        // holder: clear.
        assert!(world.clear(&tip(35.0, 4.0, 150.0), &tip(45.0, 4.0, 210.0)));
    }
}
