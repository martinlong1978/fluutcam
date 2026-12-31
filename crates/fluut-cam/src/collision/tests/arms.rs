// SPDX-License-Identifier: MIT OR Apache-2.0

//! Nothing meets a part of the tool between two checked places (#201): the
//! check of a move is held against the exact contact, sampled finely.

use super::*;
use crate::cutter::synth::{Builder, cuboid};
use crate::geometry::SetupBody;

/// A box as `(low corner, high corner)`.
type Block = ([f64; 3], [f64; 3]);

/// A thin neck round the axis, which the tool cuts.
const NECK: Block = ([15.0, -1.0, -1.0], [55.0, 1.0, 1.0]);

fn geometry(blocks: &[Block]) -> SetupGeometry {
    let bodies = blocks.iter().enumerate().map(|(i, (a, b))| {
        let id = format!("b{i}");
        let mut k = Builder::new(&id);
        cuboid(
            &mut k,
            Point3::new(a[0], a[1], a[2]),
            Point3::new(b[0], b[1], b[2]),
        );
        SetupBody {
            id,
            geom: BodyGeom::Brep(k.build()),
        }
    });
    SetupGeometry {
        bodies: bodies.collect(),
    }
}

/// An arm up along Z at A 0, from X 0 to 15.
fn arm(half: f64, reach: f64) -> Block {
    ([0.0, -half, 0.0], [15.0, half, reach])
}

fn part(kind: PartKind, radius: f64, bottom: f64) -> [Part; 1] {
    [Part {
        kind,
        radius,
        bottom,
    }]
}

fn holder() -> [Part; 1] {
    part(PartKind::Holder, 20.0, 33.0)
}

fn tip(x: f64, y: f64, z: f64, a: f64) -> AxisPos {
    AxisPos {
        xyz: Point3::new(x, y, z),
        a: Some(a),
        b: None,
    }
}

fn no_monitor() -> Progress<'static> {
    Progress {
        steps: Steps::new(None, 0, 1),
        m: None,
        stop: AtomicBool::new(false),
    }
}

fn bad(w: &World, a: &AxisPos, b: &AxisPos) -> Vec<(f64, f64)> {
    let spans = w.spans(a, b, &no_monitor());
    assert_eq!(spans.first().map(|s| s.t0), Some(0.0));
    assert_eq!(spans.last().map(|s| s.t1), Some(1.0));
    assert!(spans.windows(2).all(|w| w[0].t1 == w[1].t0));
    let bad = spans.iter().filter(|s| s.bad);
    bad.map(|s| (s.t0, s.t1)).collect()
}

/// Points on a box, `n` steps along each side of its faces.
fn points(b: &Block, n: usize) -> Vec<[f64; 3]> {
    let at = |k: usize, i: usize| b.0[k] + (b.1[k] - b.0[k]) * i as f64 / n as f64;
    let mut out = Vec::new();
    for i in 0..=n {
        for j in 0..=n {
            for side in [0, n] {
                out.push([at(0, side), at(1, i), at(2, j)]);
                out.push([at(0, i), at(1, side), at(2, j)]);
                out.push([at(0, i), at(1, j), at(2, side)]);
            }
        }
    }
    out
}

/// How deep the part is in the points at `p`: the shortest way out, up or
/// to the side (0 when clear).
fn deep(pts: &[[f64; 3]], part: &Part, p: &AxisPos) -> f64 {
    let (s, c) = libm::sincos(p.a.unwrap_or(0.0).to_radians());
    pts.iter()
        .map(|q| {
            let (y, z) = (q[1] * c - q[2] * s, q[1] * s + q[2] * c);
            let (dx, dy) = (q[0] - p.xyz.x(), y - p.xyz.y());
            let beside = part.radius - (dx * dx + dy * dy).sqrt();
            beside.min(z - p.xyz.z() - part.bottom)
        })
        .fold(0.0, f64::max)
}

/// Every place of the move at which the part is more than `tol` in the
/// blocks is in a bad span; returns the bad spans and the deepest contact.
fn covers(w: &World, block: &Block, a: &AxisPos, b: &AxisPos) -> (Vec<(f64, f64)>, f64) {
    let spans = bad(w, a, b);
    let pts = points(block, 30);
    let mut worst = 0.0f64;
    for i in 0..=1000 {
        let t = f64::from(i) / 1000.0;
        let d = deep(&pts, &w.parts[0], &lerp(a, b, t));
        worst = worst.max(d);
        assert!(
            d <= 0.03 || spans.iter().any(|s| s.0 <= t && t <= s.1),
            "{d} deep at {t} of {a:?} to {b:?}, bad {spans:?}"
        );
    }
    (spans, worst)
}

#[test]
fn an_arm_does_not_swing_into_the_holder_between_two_places() {
    let block = arm(2.0, 45.0);
    let g = geometry(&[NECK, block]);
    let w = World::new(&g, &holder(), true, None).unwrap();
    for (from, to) in [
        (-45.0, 45.0),
        (45.0, -45.0),
        (-45.0, 315.0),
        (400.0, -320.0),
    ] {
        let (spans, worst) = covers(
            &w,
            &block,
            &tip(29.0, 0.0, 3.0, from),
            &tip(29.0, 0.0, 3.0, to),
        );
        assert!(worst > 5.0, "{worst}");
        // Once for each time that the arm comes past, and no longer than it
        // is there: its corner is 36 mm high at 39.5° from the top.
        let turned: f64 = (to - from).abs();
        assert_eq!(spans.len(), (turned / 360.0).ceil() as usize, "{spans:?}");
        for s in &spans {
            assert!((s.1 - s.0) * turned < 2.0 * 39.6, "{spans:?}");
        }
    }
}

#[test]
fn a_slim_arm_is_found_from_any_start() {
    let block = arm(0.2, 45.0);
    let g = geometry(&[NECK, block]);
    // Held so that only the last 0.3 mm of the arm meet it: 6.6° each way.
    let parts = part(PartKind::Holder, 20.0, 41.7);
    let w = World::new(&g, &parts, true, None).unwrap();
    for k in 0..12 {
        let from = -180.0 + 14.6 * f64::from(k);
        for turn in [170.0, -170.0, 360.0] {
            let (a, b) = (tip(28.0, 0.0, 3.0, from), tip(30.0, 0.0, 3.0, from + turn));
            covers(&w, &block, &a, &b);
        }
    }
}

#[test]
fn an_arm_just_out_of_reach_is_clear() {
    // Its corner is 0.15 mm under the holder; one farther along X is as far
    // beside it.
    let under = arm(2.0, 35.794);
    let beside = ([0.0, -2.0, 0.0], [8.85, 2.0, 45.0]);
    for block in [under, beside] {
        let g = geometry(&[NECK, block]);
        let w = World::new(&g, &holder(), true, None).unwrap();
        for (from, to) in [(0.0, 360.0), (45.0, -45.0), (-1.0, 1.0)] {
            let (a, b) = (tip(29.0, 0.0, 3.0, from), tip(29.0, 0.0, 3.0, to));
            let (spans, worst) = covers(&w, &block, &a, &b);
            assert_eq!(worst, 0.0);
            assert!(spans.is_empty(), "{block:?} {from} {to}: {spans:?}");
        }
    }
}

#[test]
fn a_turn_with_the_tip_on_the_axis_or_below_it_is_checked() {
    let block = arm(2.0, 45.0);
    let g = geometry(&[NECK, block]);
    for z in [0.0, 0.01, -1.5] {
        let w = World::new(&g, &part(PartKind::Holder, 20.0, 36.0 - z), true, None).unwrap();
        // The tip is beyond the neck, where it cuts nothing.
        let (a, b) = (tip(-5.0, 0.0, z, 60.0), tip(-5.0, 0.0, z, -60.0));
        let (spans, _) = covers(&w, &block, &a, &b);
        assert_eq!(spans.len(), 1, "{z}: {spans:?}");
    }
}

#[test]
fn the_shank_and_the_flutes_are_checked_between_two_places_too() {
    let block = arm(2.0, 25.0);
    let g = geometry(&[NECK, block]);
    for kind in [PartKind::Shank, PartKind::Flute] {
        let w = World::new(&g, &part(kind, 10.0, 16.0), true, None).unwrap();
        let (a, b) = (tip(21.0, 0.0, 2.0, -60.0), tip(22.0, 0.0, 2.0, 60.0));
        let (spans, worst) = covers(&w, &block, &a, &b);
        assert!(worst > 3.0 && spans.len() == 1, "{worst} {spans:?}");
    }
}

#[test]
fn a_link_that_turns_an_arm_into_the_holder_is_left_out() {
    let g = geometry(&[NECK, arm(2.0, 45.0)]);
    let w = World::new(&g, &holder(), true, None).unwrap();
    let (a, b) = (tip(29.0, 0.0, 3.0, -45.0), tip(29.0, 0.0, 3.0, 45.0));
    for kind in [PassKind::Link, PassKind::Retract, PassKind::Cut] {
        let motion = if kind == PassKind::Cut {
            Motion::Cut
        } else {
            Motion::Rapid
        };
        let m = MotionInfo::new(motion, FeedRef::Cut, 0.01);
        let p = Pass {
            kind,
            segments: vec![Segment::Line { a, b, m }],
            comp: None,
        };
        let out = w.pass(&p, &no_monitor());
        assert!(out.changed, "{kind:?}");
        assert_eq!(out.raised, kind != PassKind::Cut, "{kind:?}");
    }
}

#[test]
fn stock_does_not_turn_into_the_holder_between_two_places() {
    // A bar of radius 45, turned down to 10 but for a ridge at A 0 from
    // X 0 to 15, some 6 mm to either side.
    let mut map = TopMap::cylindrical(45.0, 0.0, 55.0);
    let m = MotionInfo::new(Motion::Cut, FeedRef::Cut, 0.01);
    let flat = Profile::flat(5.0);
    let mut cuts = Vec::new();
    for i in 0..=11 {
        let x = 5.0 * f64::from(i);
        let (from, to) = if x < 20.0 {
            (15.0, 345.0)
        } else {
            (0.0, 360.0)
        };
        let (a, b) = (tip(x, 0.0, 10.0, from), tip(x, 0.0, 10.0, to));
        cuts.push(Segment::Line { a, b, m });
    }
    map.carve(cuts.iter(), &flat);
    let parts = holder();
    let stock = Stock {
        layers: None,
        map: &map,
        cuts: None,
        rotary: true,
    };
    let w = World {
        parts: parts.to_vec(),
        model: None,
        stock: Some(stock),
        rotary: true,
        step: step_of(&parts),
    };
    for (from, to) in [(-60.0, 60.0), (60.0, -60.0), (-170.0, 190.0)] {
        let (a, b) = (tip(29.0, 0.0, 3.0, from), tip(29.0, 0.0, 3.0, to));
        let spans = bad(&w, &a, &b);
        assert_eq!(spans.len(), 1, "{spans:?}");
        let mid = lerp(&a, &b, 0.5 * (spans[0].0 + spans[0].1)).a.unwrap();
        assert!(mid.abs() < 5.0, "{mid}");
    }
}

/// As a turn, so a straight move: a slim post that only the middle of the
/// move has under the edge of the holder.
#[test]
fn a_straight_move_does_not_pass_a_post_between_two_places() {
    let post = ([49.9, 19.45, 0.0], [50.1, 25.0, 60.0]);
    let g = geometry(&[([0.0, -5.0, -2.0], [100.0, 5.0, 0.0]), post]);
    let w = World::new(&g, &holder(), false, None).unwrap();
    for shift in [0.0, 1.7, 3.1, 5.0] {
        let (a, b) = (pos(5.0 + shift, 0.0, 3.0), pos(85.0 + shift, 0.0, 3.0));
        let (spans, worst) = covers(&w, &post, &a, &b);
        assert!(worst > 0.5 && spans.len() == 1, "{worst} {spans:?}");
        // Down a slope of 45° too.
        let (a, b) = (pos(5.0 + shift, 0.0, 70.0), pos(85.0 + shift, 0.0, -10.0));
        covers(&w, &post, &a, &b);
    }
}
