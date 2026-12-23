// SPDX-License-Identifier: MIT OR Apache-2.0

//! Drops beside an edge of a round part (#153). None may be too low: small
//! tools fell to the lower side of the part.
//!
//! The part is a bar of radius 10 about X, from x = 1.2 to 38.8, with a slot
//! along its whole length: 4 wide, its flat floor 5 from the axis, at an
//! angle from +Z towards +Y. Everything here is the same at each X, so the
//! right height of a flat tool is the highest point of the bar's outline
//! within the tool's radius in Y.
//!
//! The last tests are the smallest cases of the other holes that random
//! parts found (`drop_random.rs`).

use fluut_cam::cutter::solve::{Axis, SolveStats, edge};
use fluut_cam::cutter::synth::{Builder, iso_u, iso_v, line};
use fluut_cam::cutter::{BuildOptions, Cutter, DropOptions, QueryGeometry, drop};
use fluut_geom::{Curve3, Frame, Interval, Point3, Surface, UvBox, Vec3};
use fluut_topo::BrepBody;
use std::f64::consts::{PI, TAU};

const BAR: f64 = 10.0;
const HALF: f64 = 2.0;
const FLOOR: f64 = 5.0;
const ENDS: (f64, f64) = (1.2, 38.8);
/// The middle of the bar, far from its ends.
const X: f64 = 20.0;

fn iv(lo: f64, hi: f64) -> Interval {
    Interval { lo, hi }
}

/// The slot's section, across it and out from the axis: down one wall,
/// along the floor and up the other.
fn section() -> [(f64, f64); 4] {
    let top = (BAR * BAR - HALF * HALF).sqrt();
    [(HALF, top), (HALF, FLOOR), (-HALF, FLOOR), (-HALF, top)]
}

/// Across the slot at `deg` and out along it, as `(y, z)`.
fn directions(deg: f64) -> [(f64, f64); 2] {
    let (s, c) = libm::sincos(deg.to_radians());
    [(c, -s), (s, c)]
}

/// The bar with its slot at `deg`.
fn bar(deg: f64) -> BrepBody {
    let [across, up] = directions(deg).map(|(y, z)| Vec3::new(0.0, y, z));
    let x = Vec3::new(1.0, 0.0, 0.0);
    let at = |(a, u): (f64, f64), x: f64| Point3::new(x, 0.0, 0.0) + across * a + up * u;
    let len = ENDS.1 - ENDS.0;
    let mut b = Builder::new("bar");
    // The outside, about X from the slot's direction.
    let half = libm::asin(HALF / BAR);
    let turn = iv(half, TAU - half);
    let frame = Frame::new(at((0.0, 0.0), ENDS.0), x, up).unwrap();
    b.patch(
        Surface::Cylinder { frame, r: BAR },
        UvBox {
            u: turn,
            v: iv(0.0, len),
        },
    );
    for w in section().windows(2) {
        let (p, q) = (at(w[0], ENDS.0), at(w[1], ENDS.0));
        let (da, du) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
        let n = across * du + up * -da;
        // v along n × x: from the end that lies back.
        let o = if (q - p).dot(n.cross(x)) > 0.0 { p } else { q };
        b.patch(
            Surface::plane(Frame::new(o, n, x).unwrap()),
            UvBox {
                u: iv(0.0, len),
                v: iv(0.0, (q - p).length()),
            },
        );
    }
    // The ends: the arc, then the section.
    for (e, out) in [(ENDS.0, -1.0), (ENDS.1, 1.0)] {
        let round = Frame::new(at((0.0, 0.0), e), x, up).unwrap();
        let arc = b.edge(Curve3::circle(round, BAR), turn, at((0.0, 0.0), e));
        let mut lp = vec![(arc, true)];
        for w in section().windows(2) {
            let (c, range) = line(at(w[0], e), at(w[1], e)).unwrap();
            lp.push((b.edge(Some(c), range, at(w[0], e)), true));
        }
        if out < 0.0 {
            lp = lp.into_iter().rev().map(|(e, _)| (e, false)).collect();
        }
        let f = Frame::new(at((0.0, 0.0), e), x * out, up).unwrap();
        b.face(Surface::plane(f), true, &[lp]);
    }
    b.build()
}

/// The right height of a flat tool of radius `r` at `y`: the highest point
/// of the outline in the strip from `y − r` to `y + r`. It is at the top of
/// an arc, at a side of the strip or at a corner of the slot.
fn right(deg: f64, r: f64, y: f64) -> Option<f64> {
    let [across, up] = directions(deg);
    let corners = section().map(|(a, u)| (across.0 * a + up.0 * u, across.1 * a + up.1 * u));
    let mut best: Option<f64> = None;
    let mut meet = |z: f64| best = Some(best.map_or(z, |b| b.max(z)));
    for &(cy, cz) in &corners {
        if (cy - y).abs() <= r {
            meet(cz);
        }
    }
    // The slot's walls and floor at the sides of the strip.
    for w in corners.windows(2) {
        for side in [y - r, y + r] {
            let t = (side - w[0].0) / (w[1].0 - w[0].0);
            if (0.0..=1.0).contains(&t) {
                meet(w[0].1 + t * (w[1].1 - w[0].1));
            }
        }
    }
    // The outside, where the slot has not cut it away.
    let whole = |y: f64, z: f64| {
        let (a, u) = (y * across.0 + z * across.1, y * up.0 + z * up.1);
        u < 0.0 || a.abs() >= HALF
    };
    for side in [y - r, y + r, 0.0] {
        if (side - y).abs() <= r && side.abs() <= BAR {
            let z = (BAR * BAR - side * side).sqrt();
            for z in [z, -z] {
                if whole(side, z) {
                    meet(z);
                }
            }
        }
    }
    best
}

fn found(q: &QueryGeometry, r: f64, y: f64) -> Option<f64> {
    let c = Cutter::flat(2.0 * r).unwrap();
    let mut st = SolveStats::default();
    drop(q, &c, X, y, &DropOptions::default(), &mut st).map(|c| c.tau)
}

/// Every place of a grid of slot angles and Y where a flat tool of `r` ends
/// more than `tol` below the right height: `(deg, y, found, right)`.
fn low(r: f64, tol: f64) -> Vec<(f64, f64, Option<f64>, f64)> {
    let mut out = Vec::new();
    for d in 0..36 {
        let deg = f64::from(d) * 10.0 + 0.3;
        let body = bar(deg);
        let q = QueryGeometry::new(&body, &BuildOptions::default());
        assert!(q.issues.is_empty(), "{:?}", q.issues);
        for k in 0..=80 {
            let y = -10.0 + f64::from(k) * 0.25;
            let Some(want) = right(deg, r, y) else {
                continue;
            };
            let got = found(&q, r, y);
            if got.is_none_or(|g| g < want - tol) {
                out.push((deg, y, got, want));
            }
        }
    }
    out
}

/// The places of [`low`] when the fault was found: the tool's radius, the
/// slot's angle, Y, the height found and the right height. The tool landed on
/// the lower side of the bar, up to 8.72 mm too low. All are beside the edge
/// of a slot that is near the side of the bar.
#[rustfmt::skip]
const PLACES: [(f64, f64, f64, f64, f64); 41] = [
    (0.001, 50.3, 9.0, -4.356834, 4.360963),
    (0.001, 50.3, 9.25, -3.797236, 3.802105),
    (0.001, 50.3, 9.5, -3.119455, 3.125540),
    (0.001, 50.3, 9.75, -2.217656, 2.226432),
    (0.001, 60.3, 9.75, -2.217656, 2.226432),
    (0.001, 300.3, -9.75, -2.217656, 2.226432),
    (0.001, 300.3, -9.5, -3.119455, 3.125540),
    (0.001, 310.3, -9.75, -2.217656, 2.226432),
    (0.001, 310.3, -9.5, -3.119455, 3.125540),
    (0.001, 310.3, -9.25, -3.797236, 3.802105),
    (0.001, 310.3, -9.0, -4.356834, 4.360963),
    (0.01, 50.3, 9.0, -4.338191, 4.379486),
    (0.01, 50.3, 9.25, -3.775235, 3.823925),
    (0.01, 50.3, 9.5, -3.091909, 3.152761),
    (0.01, 50.3, 9.75, -2.177705, 2.265480),
    (0.01, 60.3, 9.75, -2.177705, 2.265480),
    (0.01, 300.3, -9.75, -2.177705, 2.265480),
    (0.01, 300.3, -9.5, -3.091909, 3.152761),
    (0.01, 310.3, -9.75, -2.177705, 2.265480),
    (0.01, 310.3, -9.5, -3.091909, 3.152761),
    (0.01, 310.3, -9.25, -3.775235, 3.823925),
    (0.01, 310.3, -9.0, -4.338191, 4.379486),
    (0.1, 50.3, 9.0, -4.146082, 4.559605),
    (0.1, 50.3, 9.25, -3.546477, 4.034538),
    (0.1, 50.3, 9.5, -2.800000, 3.411744),
    (0.1, 50.3, 9.75, -1.725543, 2.622499),
    (0.1, 60.3, 9.75, -1.725543, 2.622499),
    (0.1, 300.3, -9.75, -1.725543, 2.622499),
    (0.1, 310.3, -9.75, -1.725543, 2.622499),
    (0.1, 310.3, -9.5, -2.800000, 3.411744),
    (0.1, 310.3, -9.25, -3.546477, 4.034538),
    (0.1, 310.3, -9.0, -4.146082, 4.559605),
    (0.25, 50.3, 9.25, -3.122499, 4.358899),
    (0.25, 50.3, 9.5, -2.222049, 3.799671),
    (0.25, 50.3, 9.75, -0.000114, 3.122499),
    (0.25, 300.3, -9.75, -0.000114, 3.122499),
    (0.25, 310.3, -9.75, -0.000114, 3.122499),
    (0.25, 310.3, -9.5, -2.222049, 3.799671),
    (0.25, 310.3, -9.25, -3.122499, 4.358899),
    (0.5, 50.3, 9.5, -0.000127, 4.358899),
    (0.5, 310.3, -9.5, -0.000127, 4.358899),
];

#[test]
fn a_small_flat_tool_does_not_fall_to_the_lower_side_of_a_bar() {
    let mut wrong = Vec::new();
    for (r, deg, y, before, want) in PLACES {
        assert!((right(deg, r, y).unwrap() - want).abs() < 1e-6);
        let body = bar(deg);
        let q = QueryGeometry::new(&body, &BuildOptions::default());
        let got = found(&q, r, y);
        if got.is_none_or(|g| (g - want).abs() > 1e-6) {
            wrong.push(format!(
                "radius {r}, slot at {deg}, y {y}: {got:?}, right {want}, was {before}"
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {} places:\n{}",
        wrong.len(),
        PLACES.len(),
        wrong.join("\n")
    );
}

/// The whole grid the places come from: 36 slot angles and 81 places in Y.
#[test]
fn no_small_flat_tool_is_too_low_on_a_bar_with_a_slot() {
    for r in [0.0005, 0.001, 0.01, 0.05, 0.1, 0.25, 0.5] {
        let l = low(r, 1e-6);
        assert!(l.is_empty(), "radius {r}: {} too low: {l:?}", l.len());
    }
}

/// Wider tools are right everywhere on the grid.
#[test]
fn wide_flat_tools_are_not_too_low_on_a_bar_with_a_slot() {
    for r in [1.0, 3.0] {
        let l = low(r, 1e-6);
        assert!(l.is_empty(), "radius {r}: {} too low: {l:?}", l.len());
    }
}

/// One face over `uv`, with edges along its sides.
fn patch(s: Surface, uv: UvBox) -> QueryGeometry<'static> {
    let mut b = Builder::new("patch");
    b.patch(s, uv);
    let q = QueryGeometry::new(&b.build(), &BuildOptions::default()).into_owned();
    assert!(q.issues.is_empty(), "{:?}", q.issues);
    q
}

fn upright(o: Point3) -> Frame {
    Frame::new(o, Vec3::new(0.0, 0.0, 1.0), Vec3::new(1.0, 0.0, 0.0)).unwrap()
}

/// A whole ball has one seam, up and down again from pole to pole. It was
/// taken for a face of no width, and tools went through the ball.
#[test]
fn tools_rest_on_a_whole_ball() {
    let o = Point3::new(30.0, -20.0, 5.0);
    let s = Surface::sphere(upright(o), 8.0).unwrap();
    let q = patch(s, UvBox::new(iv(0.0, TAU), iv(-0.5 * PI, 0.5 * PI)));
    for c in [Cutter::flat(1.0).unwrap(), Cutter::ball(1.0).unwrap()] {
        for (dx, dy) in [(0.0, 0.0), (3.0, 2.0), (-5.0, 1.0), (2.0, -6.0)] {
            let d = libm::hypot(dx, dy);
            // The point nearest the axis for the flat; centres 8.5 apart for
            // the ball.
            let want = if c.corner() == 0.0 {
                let d = (d - 0.5).max(0.0);
                o.z() + (64.0 - d * d).sqrt()
            } else {
                o.z() + (8.5 * 8.5 - d * d).sqrt() - 0.5
            };
            let mut st = SolveStats::default();
            let opts = DropOptions::default();
            let got = drop(&q, &c, o.x() + dx, o.y() + dy, &opts, &mut st).unwrap();
            assert!((got.tau - want).abs() < 1e-6, "{dx} {dy}: {got:?}, {want}");
        }
    }
}

/// The face `uv` of `s` with the window `w` cut out.
fn with_window(s: &Surface, uv: UvBox, w: UvBox) -> QueryGeometry<'static> {
    let mut b = Builder::new("window");
    let mut ring = |r: UvBox| {
        let mut side = |c: Option<(Curve3, Interval)>| {
            let (c, range) = c.unwrap();
            let p = c.eval(range.lo);
            b.edge(Some(c), range, p)
        };
        [
            side(iso_v(s, r.v.lo, r.u)),
            side(iso_u(s, r.u.hi, r.v)),
            side(iso_v(s, r.v.hi, r.u)),
            side(iso_u(s, r.u.lo, r.v)),
        ]
    };
    let ([b0, r0, t0, l0], [b1, r1, t1, l1]) = (ring(uv), ring(w));
    b.face(
        s.clone(),
        true,
        &[
            vec![(b0, true), (r0, true), (t0, false), (l0, false)],
            vec![(l1, true), (t1, true), (r1, false), (b1, false)],
        ],
    );
    let q = QueryGeometry::new(&b.build(), &BuildOptions::default()).into_owned();
    assert!(q.issues.is_empty(), "{:?}", q.issues);
    q
}

/// A ring whose face goes all the way round the tube, with a window in it.
/// The window's edge was put in the turn nearest to the start of the outer
/// edge, which can be beside the face: then a band of the face right along
/// the ring was outside its own trim.
#[test]
fn a_ring_right_round_its_tube_has_no_hole() {
    let o = Point3::new(0.0, 0.0, 0.0);
    let s = Surface::torus(upright(o), 10.0, 3.0).unwrap();
    for i in 0..24 {
        let from = -3.0 + f64::from(i % 6);
        let w = from + 0.4 + 1.4 * f64::from(i / 6);
        let q = with_window(
            &s,
            UvBox::new(iv(0.2, 4.0), iv(from, from + TAU)),
            UvBox::new(iv(0.6, 1.1), iv(w, w + 0.9)),
        );
        let c = Cutter::ball(0.2).unwrap();
        for k in 0..=40 {
            let x = 7.2 + 5.6 * f64::from(k) / 40.0;
            let (sn, cs) = libm::sincos(2.0);
            let mut st = SolveStats::default();
            let opts = DropOptions::default();
            let got = drop(&q, &c, x * cs, x * sn, &opts, &mut st).unwrap();
            let want = (3.1f64 * 3.1 - (x - 10.0) * (x - 10.0)).sqrt() - 0.1;
            assert!(
                (got.tau - want).abs() < 1e-6,
                "from {from}, window {w}, at {x}: {got:?}, {want}"
            );
        }
    }
}

/// A straight edge that the side of a small tool only just reaches: with
/// the rounding of the ends of the stretch under the tool, it was left out.
#[test]
fn a_tool_that_grazes_a_straight_edge_finds_it() {
    let mut lost = Vec::new();
    for k in 0..400 {
        let k = f64::from(k);
        let (sn, cs) = libm::sincos(0.1 + 0.37 * k);
        let (dir, side) = (Vec3::new(cs, sn, 0.0), Vec3::new(-sn, cs, 0.0));
        let p = Point3::new(70.1 - 0.3 * k, 55.3 + 0.1 * k, 2.0);
        let frame = Frame::new(p, Vec3::new(0.0, 0.0, 1.0), dir).unwrap();
        let q = patch(
            Surface::plane(frame),
            UvBox::new(iv(-20.0, 30.0), iv(0.0, 10.0)),
        );
        // Beside the edge at v = 0, off the face.
        let r = 0.0005;
        let at = p + dir * 7.7 - side * (r - 1e-9);
        let ax = Axis {
            x: at.x(),
            y: at.y(),
        };
        let c = Cutter::flat(2.0 * r).unwrap();
        if edge(&q, 0, ax, &c).is_none_or(|t| (t.tau - 2.0).abs() > 1e-9) {
            lost.push(k);
        }
    }
    assert!(lost.is_empty(), "{} of 400: {lost:?}", lost.len());
}

/// A curved edge that comes under the side of the tool between its end and
/// the first point looked at.
#[test]
fn a_tool_that_a_round_edge_dips_under_beside_its_end_finds_it() {
    // A disc's edge; the tool stands outside it, just past the nearest
    // place, which is a little way in from the start of the edge.
    let o = Point3::new(0.0, 0.0, 1.0);
    let mut b = Builder::new("disc");
    let f = upright(o);
    let start = 0.3;
    let e = b.edge(
        Curve3::circle(f, 10.0),
        iv(start, start + 2.0),
        Point3::new(10.0 * libm::cos(start), 10.0 * libm::sin(start), 1.0),
    );
    let (c, range) = line(
        Point3::new(
            10.0 * libm::cos(start + 2.0),
            10.0 * libm::sin(start + 2.0),
            1.0,
        ),
        Point3::new(10.0 * libm::cos(start), 10.0 * libm::sin(start), 1.0),
    )
    .unwrap();
    let from = c.eval(range.lo);
    let chord = b.edge(Some(c), range, from);
    b.face(Surface::plane(f), true, &[vec![(e, true), (chord, true)]]);
    let body = b.build();
    let q = QueryGeometry::new(&body, &BuildOptions::default());
    let r = 0.05;
    let c = Cutter::flat(2.0 * r).unwrap();
    for off in [1e-4, 1e-3, 5e-3] {
        let (sn, cs) = libm::sincos(start + off);
        let far = 10.0 + r - 1e-8;
        let ax = Axis {
            x: far * cs,
            y: far * sn,
        };
        let got = edge(&q, 0, ax, &c);
        assert!(
            got.is_some_and(|t| (t.tau - 1.0).abs() < 1e-9),
            "{off}: {got:?}"
        );
    }
}

/// A cone that leans so far that two of its lines run level, with one that
/// climbs from its point between them. The point is no top, but the solver for
/// the flat bottom stopped there: no line round the cone climbs where the cone
/// has no width. The drop was too low.
#[test]
fn the_point_of_a_leaning_cone_is_not_its_top() {
    // How far the axis leans down from level, the angle from the axis to the
    // side, and the radius at the frame.
    for (lean, half, r0) in [
        (20.0f64, 45.0f64, 0.0),
        (30.0, 70.0, 0.0),
        (35.0, 70.0, 3.0),
        (50.0, 62.7, 9.23),
    ] {
        let (sn, cs) = libm::sincos(lean.to_radians());
        let half = half.to_radians();
        // The point is at the origin.
        let up = r0 / libm::tan(half);
        let z = Vec3::new(cs, 0.0, -sn);
        let o = Point3::new(0.0, 0.0, 0.0) + z * up;
        let f = Frame::new(o, z, Vec3::new(sn, 0.0, cs)).unwrap();
        let s = Surface::cone(f, r0, half).unwrap();
        let q = patch(s.clone(), UvBox::new(iv(0.0, TAU), iv(-up, 7.0 - up)));
        let lines: Vec<Vec3> = (0..200)
            .map(|k| f64::from(k) * TAU / 200.0)
            .map(|u| s.eval(u, 1.0 - up) - s.eval(u, -up))
            .collect();
        for r in [0.1, 0.8, 3.0] {
            let c = Cutter::flat(2.0 * r).unwrap();
            for i in 0..120 {
                for d in [0.3 * r, 0.9 * r, 0.99 * r, 0.999 * r, 0.9999 * r] {
                    let (y, x) = libm::sincos(f64::from(i) * TAU / 120.0);
                    let ax = Axis { x: d * x, y: d * y };
                    // Each line at the rim of the tool.
                    let mut want = 0.0f64;
                    for g in &lines {
                        let a = g.x() * g.x() + g.y() * g.y();
                        let b = g.x() * ax.x + g.y() * ax.y;
                        let t = (b + (b * b + a * (r * r - d * d)).sqrt()) / a;
                        if t < 6.9 {
                            want = want.max(g.z() * t);
                        }
                    }
                    let mut st = SolveStats::default();
                    let hit = drop(&q, &c, ax.x, ax.y, &DropOptions::default(), &mut st);
                    let got = hit.map_or(f64::NEG_INFINITY, |t| t.tau);
                    assert!(
                        got > want - 1e-6,
                        "lean {lean}, {r0}: R {r} at {ax:?}: {got}, must be {want}"
                    );
                    assert_eq!(st.unproved, 0);
                }
            }
        }
    }
}

/// The side of a bar runs straight up along its whole length. A flat tool
/// just beside it touches nothing, which the proof has to see quickly: with
/// bounds that only close in along the bar it took ten thousand cells, and a
/// contour of such points took minutes.
#[test]
fn a_tool_just_beside_the_side_of_a_bar_is_quick() {
    let body = bar(0.0);
    let q = QueryGeometry::new(&body, &BuildOptions::default());
    let r = 0.1;
    let c = Cutter::flat(2.0 * r).unwrap();
    for gap in [1e-4, 1e-5, 1e-6, 1e-7, 1e-8, 4.7e-10] {
        for side in [1.0, -1.0] {
            let mut st = SolveStats::default();
            let y = side * (BAR + r + gap);
            let hit = drop(&q, &c, X + 0.37, y, &DropOptions::default(), &mut st);
            // At the last gaps the tool may count as touching.
            assert!(gap < 1e-8 || hit.is_none(), "{gap}: {hit:?}");
            assert_eq!(st.unproved, 0);
            assert!(st.proof_cells < 1000, "{gap}: {} cells", st.proof_cells);
        }
    }
}
