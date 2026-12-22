// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use fluut_geom::UnitVec3;
use fluut_path::{AxisPos, CycleKind, CycleParams, FeedRef, MotionInfo};

fn m(motion: Motion) -> MotionInfo {
    MotionInfo::new(motion, FeedRef::Cut, 0.01)
}

fn p(x: f64, y: f64, z: f64) -> AxisPos {
    AxisPos::xyz(Point3::new(x, y, z))
}

fn line(a: AxisPos, b: AxisPos) -> Segment {
    Segment::Line {
        a,
        b,
        m: m(Motion::Cut),
    }
}

/// A small deterministic generator in [0, 1).
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.next()
    }
}

fn block() -> TopMap {
    TopMap::planar(0.0, 0.0, 40.0, 30.0, 20.0)
}

/// The height the tool along the straight moves `pts` clears at `q`
/// (dense samples), or +∞ where it does not reach.
fn envelope(pts: &[(Point3, Point3)], tool: &Profile, q: Point2) -> f64 {
    let mut best = f64::INFINITY;
    for (a, b) in pts {
        let n = ((a.distance(*b) / 0.05).ceil() as usize).clamp(8, 400);
        for k in 0..=n {
            let c = a.lerp(*b, k as f64 / n as f64);
            let d = ((q.x() - c.x()).powi(2) + (q.y() - c.y()).powi(2)).sqrt();
            if d <= tool.radius {
                best = best.min(c.z() + tool.h(d));
            }
        }
    }
    best
}

/// Every lowered cell of `map` (from `top`) holds no point the moves did
/// not clear: at 3 × 3 points of every fifth cell, the cell is not below
/// the tool's envelope (sampled, so within 0.05 mm). Returns how many
/// cells were lowered.
fn never_below(map: &TopMap, top: f64, pts: &[(Point3, Point3)], tool: &Profile) -> usize {
    let mut lowered = 0;
    for j in 0..map.ny {
        for i in 0..map.nx {
            let v = map.levels[0][j * map.nx + i];
            if !v.is_finite() || f64::from(v) >= top {
                continue;
            }
            lowered += 1;
            if (i + 2 * j) % 5 != 0 {
                continue;
            }
            for a in 0..3 {
                for b in 0..3 {
                    let q = Point2::new(
                        map.x0 + (i as f64 + a as f64 / 2.0) * map.dx,
                        map.y0 + (j as f64 + b as f64 / 2.0) * map.dy,
                    );
                    let e = envelope(pts, tool, q);
                    assert!(
                        f64::from(v) >= e - 0.05,
                        "cell ({i}, {j}) at {v} is below the cut {e} at {q:?}"
                    );
                }
            }
        }
    }
    lowered
}

#[test]
fn profiles() {
    let b = Profile::ball(3.0);
    assert_eq!(b.h(0.0), 0.0);
    assert!((b.h(3.0) - 3.0).abs() < 1e-12);
    assert!((b.h(1.5) - (3.0 - (9.0f64 - 2.25).sqrt())).abs() < 1e-12);
    let f = Profile::flat(3.0);
    assert_eq!(f.h(2.9), 0.0);
}

#[test]
fn a_new_map_holds_the_block() {
    let mp = block();
    assert_eq!(mp.high(), Some(20.0));
    assert_eq!(mp.low(), Some(20.0));
    assert_eq!(mp.value_at(10.0, 10.0), Some(20.0));
    assert_eq!(mp.value_at(-5.0, 10.0), None);
    assert!(!mp.has_holes());
    assert!(mp.cleared(19.0).is_empty());
    assert!(mp.cleared(25.0).area() > 40.0 * 30.0 - 1e-6);
}

#[test]
fn a_flat_line_clears_its_stadium() {
    let mut mp = block();
    let tool = Profile::flat(3.0);
    let segs = [line(p(5.0, 15.0, 12.0), p(35.0, 15.0, 12.0))];
    mp.carve(&segs, &tool);
    // Inside the stadium: the cut's height.
    assert_eq!(mp.value_at(20.0, 15.0), Some(12.0));
    assert_eq!(mp.value_at(20.0, 16.5), Some(12.0));
    // Outside it: uncut.
    assert_eq!(mp.value_at(20.0, 19.0), Some(20.0));
    assert_eq!(mp.value_at(0.5, 15.0), Some(20.0));
    assert_eq!(mp.low(), Some(12.0));
    let pts = [(Point3::new(5.0, 15.0, 12.0), Point3::new(35.0, 15.0, 12.0))];
    assert!(never_below(&mp, 20.0, &pts, &tool) > 100);
    // Rapids do not cut.
    let mut r = block();
    r.carve(
        &[Segment::Line {
            a: p(5.0, 15.0, 2.0),
            b: p(35.0, 15.0, 2.0),
            m: m(Motion::Rapid),
        }],
        &tool,
    );
    assert_eq!(r, block());
}

#[test]
fn a_chain_of_short_pieces_carves_like_one_line() {
    // A gentle curve as 0.25 mm pieces: each carves only its own span
    // (and a margin), not its round ends, yet the cut is the same as the
    // curve's, round at the chain's two ends.
    let tool = Profile::ball(3.0);
    let at = |t: f64| Point3::new(5.0 + 30.0 * t, 12.0 + 6.0 * t * t, 12.0 + 2.0 * t);
    let n = 120;
    let pts: Vec<(Point3, Point3)> = (0..n)
        .map(|k| (at(k as f64 / n as f64), at((k + 1) as f64 / n as f64)))
        .collect();
    let segs: Vec<Segment> = pts
        .iter()
        .map(|(a, b)| line(p(a.x(), a.y(), a.z()), p(b.x(), b.y(), b.z())))
        .collect();
    let mut chain = block();
    chain.carve(&segs, &tool);
    assert!(never_below(&chain, 20.0, &pts, &tool) > 100);
    // Every piece carving its whole stadium gives the same map.
    let mut whole = block();
    for s in &segs {
        whole.carve(std::slice::from_ref(s), &tool);
    }
    for j in 0..whole.ny {
        for i in 0..whole.nx {
            let (a, b) = (
                chain.levels[0][j * chain.nx + i],
                whole.levels[0][j * whole.nx + i],
            );
            if !b.is_finite() {
                assert_eq!(a, b);
                continue;
            }
            assert!(a >= b, "{i} {j}: {a} {b}");
            assert!(a - b < 0.02, "{i} {j}: {a} {b}");
        }
    }
    // The chain's round ends are carved.
    assert!(chain.value_at(3.0, 12.0).unwrap() < 20.0);
    assert!(chain.value_at(37.0, 18.0).unwrap() < 20.0);
}

#[test]
fn ball_moves_never_take_material_they_did_not_cut() {
    let mut rng = Lcg(7);
    for _ in 0..4 {
        let mut mp = block();
        let tool = Profile::ball(rng.range(1.0, 4.0));
        let mut pts = Vec::new();
        let mut segs = Vec::new();
        let mut a = Point3::new(
            rng.range(5.0, 35.0),
            rng.range(5.0, 25.0),
            rng.range(8.0, 18.0),
        );
        for _ in 0..4 {
            let b = Point3::new(
                rng.range(5.0, 35.0),
                rng.range(5.0, 25.0),
                rng.range(8.0, 18.0),
            );
            segs.push(line(AxisPos::xyz(a), AxisPos::xyz(b)));
            pts.push((a, b));
            a = b;
        }
        // A plunge too.
        let down = Point3::new(a.x(), a.y(), a.z() - 5.0);
        segs.push(line(AxisPos::xyz(a), AxisPos::xyz(down)));
        pts.push((a, down));
        mp.carve(&segs, &tool);
        assert!(never_below(&mp, 20.0, &pts, &tool) > 0);
        // The plunge's bottom is cleared to within a cell's slope.
        let v = mp.value_at(down.x(), down.y()).unwrap();
        assert!(v < down.z() + 0.5, "{v} after a plunge to {}", down.z());
    }
}

#[test]
fn arcs_and_cycles_are_carved() {
    let mut mp = block();
    let tool = Profile::flat(2.0);
    let arc = Segment::Arc {
        a: p(30.0, 15.0, 10.0),
        b: p(10.0, 15.0, 10.0),
        centre: Point3::new(20.0, 15.0, 10.0),
        normal: UnitVec3::Z,
        sweep: PI,
        m: m(Motion::Cut),
    };
    mp.carve(&[arc], &tool);
    assert_eq!(mp.value_at(20.0, 25.0), Some(10.0));
    assert_eq!(mp.value_at(20.0, 15.0), Some(20.0), "the centre is not cut");
    let mut d = block();
    let cycle = Segment::Cycle {
        at: p(20.0, 15.0, 22.0),
        cycle: CycleParams {
            kind: CycleKind::Drill,
            top_z: 20.0,
            depth_z: 5.0,
            retract_z: 22.0,
            peck: None,
            dwell_s: None,
        },
        m: m(Motion::Cut),
    };
    d.carve(&[cycle], &Profile::flat(3.0));
    assert_eq!(d.value_at(20.0, 15.0), Some(5.0));
}

#[test]
fn top_near_and_along_match_a_brute_force() {
    let mut mp = block();
    let mut rng = Lcg(11);
    let tool = Profile::ball(2.5);
    let segs: Vec<Segment> = (0..12)
        .map(|_| {
            line(
                p(
                    rng.range(0.0, 40.0),
                    rng.range(0.0, 30.0),
                    rng.range(5.0, 19.0),
                ),
                p(
                    rng.range(0.0, 40.0),
                    rng.range(0.0, 30.0),
                    rng.range(5.0, 19.0),
                ),
            )
        })
        .collect();
    mp.carve(&segs, &tool);
    let brute = |f: &dyn Fn(&NodeBox) -> bool| {
        let mut best = f64::NEG_INFINITY;
        for j in 0..mp.ny {
            for i in 0..mp.nx {
                let v = mp.levels[0][j * mp.nx + i];
                let b = NodeBox {
                    x0: mp.x0 + i as f64 * mp.dx,
                    x1: mp.x0 + (i + 1) as f64 * mp.dx,
                    y0: mp.y0 + j as f64 * mp.dy,
                    y1: mp.y0 + (j + 1) as f64 * mp.dy,
                };
                if v.is_finite() && f(&b) {
                    best = best.max(f64::from(v));
                }
            }
        }
        best.is_finite().then_some(best)
    };
    for _ in 0..200 {
        let q = Point2::new(rng.range(-5.0, 45.0), rng.range(-5.0, 35.0));
        let r = rng.range(0.0, 8.0);
        assert_eq!(
            mp.top_near(q, r),
            brute(&|b| box_dist2(b, q) <= r * r),
            "{q:?} {r}"
        );
        let q2 = Point2::new(rng.range(-5.0, 45.0), rng.range(-5.0, 35.0));
        assert_eq!(
            mp.top_along(q, q2, r),
            brute(&|b| seg_box_dist2(b, q, q2) <= r * r),
            "{q:?} {q2:?} {r}"
        );
    }
}

#[test]
fn cleared_traces_the_cells() {
    let mut mp = block();
    let tool = Profile::flat(3.0);
    // Two pockets that touch at a corner, and an island.
    mp.carve(
        &[
            line(p(5.0, 5.0, 10.0), p(15.0, 5.0, 10.0)),
            line(p(15.0, 5.0, 10.0), p(15.0, 12.0, 10.0)),
            line(p(25.0, 20.0, 10.0), p(35.0, 20.0, 10.0)),
        ],
        &tool,
    );
    let c = mp.cleared(10.5);
    let cells = mp.levels[0]
        .iter()
        .enumerate()
        .filter(|(k, v)| {
            let (i, j) = (k % mp.nx, k / mp.nx);
            i > 0 && j > 0 && i + 1 < mp.nx && j + 1 < mp.ny && f64::from(**v) <= 10.5
        })
        .count();
    assert!(cells > 0);
    assert!(
        (c.area() - cells as f64 * mp.dx * mp.dy).abs() < 1e-6,
        "{} {}",
        c.area(),
        cells
    );
    assert!(c.loops.iter().all(|l| l.is_ccw()));
    // Points of the region are cleared cells.
    let inside = |x: f64, y: f64| c.contains(Point2::new(x, y)) == crate::region::Inside::In;
    assert!(inside(10.0, 5.0) && inside(30.0, 20.0));
    assert!(!inside(20.0, 25.0));
}

#[test]
fn a_turned_map_holds_the_turned_material() {
    let mut mp = block();
    mp.carve(
        &[line(p(-5.0, 10.0, 5.0), p(45.0, 10.0, 5.0))],
        &Profile::flat(6.0),
    );
    for turn in [90.0, 30.0, 180.0, -45.0] {
        let t = mp.turned(0.0, turn);
        assert!(t.has_holes());
        let (s, c) = super::super::sin_cos_deg(turn);
        // Sample the parent's material; each point lies under the child's
        // top.
        let mut rng = Lcg(3);
        for _ in 0..4000 {
            let (x, y) = (rng.range(0.0, 40.0), rng.range(0.0, 30.0));
            let Some(h) = mp.value_at(x, y) else { continue };
            let z = rng.range(0.0, h);
            let (y2, z2) = (y * c - z * s, y * s + z * c);
            let top = t.value_at(x, y2).unwrap_or(f64::NEG_INFINITY);
            assert!(top >= z2 - 1e-6, "turn {turn}: {z2} above {top}");
        }
    }
    // A quarter turn of the uncut block: its Y extent is the child's
    // height, and its far side the child's top.
    let q = block().turned(0.0, 90.0);
    // z' = y: the block's Y up to 30.
    let top = q.value_at(20.0, -10.0).unwrap();
    assert!((30.0..30.3).contains(&top), "{top}");
}

#[test]
fn rotary_cuts_lower_the_radius_under_the_tool() {
    let mut mp = TopMap::cylindrical(20.0, 0.0, 100.0);
    let tool = Profile::flat(3.0);
    // Along X at A = 0, radius 12.
    let a = AxisPos {
        xyz: Point3::new(20.0, 0.0, 12.0),
        a: Some(0.0),
        b: None,
    };
    let b = AxisPos {
        xyz: Point3::new(60.0, 0.0, 12.0),
        ..a
    };
    mp.carve(&[line(a, b)], &tool);
    let v = mp.value_at(40.0, 0.0).unwrap();
    assert!((12.0..12.2).contains(&v), "{v}");
    assert_eq!(mp.value_at(40.0, PI), Some(20.0));
    assert_eq!(mp.value_at(10.0, 0.0), Some(20.0));
    // Every lowered cell lies inside the tool, out to the stock.
    for j in 0..mp.ny {
        for i in 0..mp.nx {
            let v = f64::from(mp.levels[0][j * mp.nx + i]);
            if !(v.is_finite() && v < 20.0) {
                continue;
            }
            for a in 0..5 {
                for c in 0..5 {
                    let x = mp.x0 + (i as f64 + a as f64 / 4.0) * mp.dx;
                    let t = mp.y0 + (j as f64 + c as f64 / 4.0) * mp.dy;
                    for rho in [v, 0.5 * (v + 20.0), 20.0] {
                        let (y, z) = (rho * libm::sin(t), rho * libm::cos(t));
                        let lat = (y * y).sqrt().max(0.0);
                        let inx = (20.0..=60.0).contains(&x) || {
                            let d = if x < 20.0 { 20.0 - x } else { x - 60.0 };
                            d * d + lat * lat <= 9.0
                        };
                        assert!(
                            inx && lat <= 3.0 + 1e-9 && z >= 12.0 - 1e-6,
                            "cell ({i}, {j}) at {v}: ({x}, {y}, {z}) is not in the tool"
                        );
                    }
                }
            }
        }
    }
    // Turning A a full turn at X 80 clears a ring.
    let mut r = TopMap::cylindrical(20.0, 0.0, 100.0);
    let s0 = AxisPos {
        xyz: Point3::new(80.0, 0.0, 15.0),
        a: Some(0.0),
        b: None,
    };
    let s1 = AxisPos {
        a: Some(360.0),
        ..s0
    };
    r.carve(
        &[Segment::Rotary {
            a: s0,
            b: s1,
            radius: 15.0,
            m: m(Motion::Cut),
        }],
        &Profile::flat(3.0),
    );
    for t in [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0] {
        let v = r.value_at(80.0, t).unwrap();
        assert!((15.0..15.2).contains(&v), "{t}: {v}");
    }
}

#[test]
fn the_machine_top_follows_the_turn() {
    let mut mp = TopMap::cylindrical(20.0, 0.0, 100.0);
    // Uncut: the cylinder's top under the axis.
    let t = mp.machine_top(50.0, 0.0, 5.0, 37.0).unwrap();
    assert!((20.0..20.1).contains(&t), "{t}");
    // Beside the cylinder's end, nothing.
    assert_eq!(mp.machine_top(-10.0, 0.0, 5.0, 0.0), None);
    // A flat cut at A = 90 to radius 10 over the whole length.
    let a = AxisPos {
        xyz: Point3::new(-5.0, 0.0, 10.0),
        a: Some(90.0),
        b: None,
    };
    let b = AxisPos {
        xyz: Point3::new(105.0, 0.0, 10.0),
        ..a
    };
    mp.carve(&[line(a, b)], &Profile::flat(8.0));
    // Turned to 90 a narrow probe sees the flat; turned elsewhere the
    // round.
    let flat = mp.machine_top(50.0, 0.0, 0.5, 90.0).unwrap();
    assert!(flat < 10.5, "{flat}");
    let round = mp.machine_top(50.0, 0.0, 0.5, 270.0).unwrap();
    assert!(round > 19.9, "{round}");
    assert_eq!(mp.radius_near(50.0, 50.0, 1.0), Some(20.0));
}

#[test]
fn a_revolved_map_is_round() {
    let mp = TopMap::revolved(&[(0.0, 50.0, 10.0)]);
    assert!(mp.has_holes());
    let top = mp.value_at(25.0, 0.0).unwrap();
    assert!((10.0..10.01).contains(&top), "{top}");
    let side = mp.value_at(25.0, 8.0).unwrap();
    assert!((6.0 - 1e-9..6.5).contains(&side), "{side}");
    assert_eq!(mp.value_at(25.0, 11.0), None);
}

#[test]
fn the_top_in_the_band_covers_the_material_under_the_part() {
    // A fin of stock: the cylinder of 20 cut down to 8 from X 0 to 100,
    // but for a ridge round A 0 from X 40 to 60.
    let mut mp = TopMap::cylindrical(20.0, 0.0, 100.0);
    let at = |x: f64, y: f64, a: f64| AxisPos {
        xyz: Point3::new(x, y, 8.0),
        a: Some(a),
        b: None,
    };
    let mut segs = Vec::new();
    for k in 0..36 {
        let a = 10.0 * k as f64;
        if (30.0..=330.0).contains(&a) {
            segs.push(line(at(-5.0, 0.0, a), at(105.0, 0.0, a)));
        } else {
            segs.push(line(at(-5.0, 0.0, a), at(35.0, 0.0, a)));
            segs.push(line(at(65.0, 0.0, a), at(105.0, 0.0, a)));
        }
    }
    mp.carve(&segs, &Profile::flat(3.0));
    // Under the tool the ridge counts in full, as at every angle.
    let any = mp.radius_near(45.0, 55.0, 3.0).unwrap();
    assert_eq!(any, 20.0);
    let top = |a: AxisPos, b: AxisPos, r: f64| mp.top_in_band(&a, &b, r).unwrap();
    assert!(top(at(45.0, 0.0, 0.0), at(55.0, 0.0, 0.0), 3.0) > 19.99);
    assert!(top(at(45.0, 0.0, -90.0), at(55.0, 0.0, 90.0), 3.0) > 19.99);
    // At A ±90 it is beside the cutter, and the round (8 at the cuts, a
    // little more between them) is what counts.
    for a in [-90.0, 90.0] {
        let t = top(at(45.0, 0.0, a), at(55.0, 0.0, a), 3.0);
        assert!((8.0..9.0).contains(&t), "{t}");
    }
    // Out of reach along X there is nothing.
    assert_eq!(
        mp.top_in_band(&at(-10.0, 0.0, 0.0), &at(-8.0, 0.0, 0.0), 3.0),
        None
    );
    // Random moves against the material itself: the top of every cell at
    // its corners and middle, at 60 steps of the move.
    let mut lcg = Lcg(104);
    let mut u = || lcg.next();
    let mut lower = 0;
    for k in 0..60 {
        let (x0, y0, a0) = (20.0 + 60.0 * u(), 50.0 * u() - 25.0, 360.0 * u());
        let a = at(x0, y0, a0);
        let b = at(
            x0 + 8.0 * (u() - 0.5),
            if k % 2 == 0 { y0 } else { 50.0 * u() - 25.0 },
            a0 + [0.0, 20.0, 200.0][k % 3] * (u() - 0.5),
        );
        let rho = [0.5, 3.0, 12.0, 25.0][k % 4];
        let got = mp.top_in_band(&a, &b, rho).unwrap();
        let any = mp.radius_near(a.xyz.x(), b.xyz.x(), rho).unwrap();
        assert!(got <= any, "{got} above {any}");
        lower += usize::from(got < any - 0.5);
        let mut truth = f64::NEG_INFINITY;
        for s in 0..=60 {
            let t = s as f64 / 60.0;
            let p = a.xyz.lerp(b.xyz, t);
            let turn = (a0 + t * (b.a.unwrap() - a0)).to_radians();
            for j in 0..=2 * mp.ny {
                let th = mp.y0 + 0.5 * j as f64 * mp.dy;
                let (sn, cs) = libm::sincos(th - turn);
                if cs <= 0.0 {
                    continue;
                }
                // Along X the values change only at the ridge's ends: every
                // fifth cell will do.
                for i in (0..mp.nx).step_by(5) {
                    let x = mp.x0 + (i as f64 + 0.5) * mp.dx;
                    let Some(v) = mp.value_at(x, th) else {
                        continue;
                    };
                    let (dx, dy) = (x - p.x(), v * sn - p.y());
                    if v * cs > truth && dx * dx + dy * dy <= rho * rho {
                        truth = v * cs;
                    }
                }
            }
        }
        assert!(
            got >= truth - 1e-9,
            "below the stock: {got} < {truth} on {a:?} {b:?} ρ {rho}"
        );
    }
    assert!(lower > 20, "only {lower} of 60 lower");
}
