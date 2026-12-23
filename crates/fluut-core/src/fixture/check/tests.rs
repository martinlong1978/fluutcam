// SPDX-License-Identifier: MIT OR Apache-2.0

//! The fixture check over the whole length of a move (#129).

use super::super::Held;
use super::*;
use fluut_geom::{Aabb3, Point3, UnitVec3, Vec3};
use fluut_model::params::Num;
use fluut_model::project::Fixture;
use fluut_path::{
    AxisPos, CycleKind, CycleParams, FeedRef, Motion, MotionInfo, Pass, PassKind, Segment,
};
use fluut_sim::{Assembly, Tool};
use std::f64::consts::{PI, TAU};

fn m() -> MotionInfo {
    MotionInfo::new(Motion::Cut, FeedRef::Cut, 0.01)
}

fn at(p: [f64; 3]) -> AxisPos {
    AxisPos::xyz(Point3::new(p[0], p[1], p[2]))
}

fn turned(p: [f64; 3], a: f64) -> AxisPos {
    AxisPos {
        a: Some(a),
        ..at(p)
    }
}

fn line(a: AxisPos, b: AxisPos) -> Segment {
    Segment::Line { a, b, m: m() }
}

/// A clamp in W, with corners `min` and `max`.
fn clamp(min: [f64; 3], max: [f64; 3]) -> FixtureShape {
    shape(&fixture(min, max), 0.0)
}

/// The shape of `f`, which has one, on an axis with the stock from x = 0 to
/// 80, at the index angle `deg`.
fn shape(f: &Fixture, deg: f64) -> FixtureShape {
    let stock = Aabb3 {
        min: Point3::new(0.0, -20.0, -20.0),
        max: Point3::new(80.0, 20.0, 20.0),
    };
    let held = Held {
        index_deg: deg,
        axis: true,
        ..Held::flat(stock)
    };
    FixtureShape::of(f, &held).remove(0)
}

fn fixture(min: [f64; 3], max: [f64; 3]) -> Fixture {
    Fixture::Clamp {
        min: min.map(Num::float),
        max: max.map(Num::float),
        turns: true,
    }
}

/// An arc (a helix with `rise`) about `c` normal to `n`, from `a` by
/// `sweep` radians.
fn arc(a: [f64; 3], c: [f64; 3], n: UnitVec3, sweep: f64, rise: f64) -> Segment {
    let centre = Point3::new(c[0], c[1], c[2]);
    let start = at(a);
    let d = start.xyz - centre;
    let axis = n.get();
    let h = d.dot(axis);
    let r0: Vec3 = d - axis * h;
    let (s, co) = libm::sincos(sweep);
    let r = r0 * co + axis.cross(r0) * s;
    let end = AxisPos::xyz(centre + r + axis * (h + rise));
    if rise == 0.0 {
        Segment::Arc {
            a: start,
            b: if sweep.abs() == TAU { start } else { end },
            centre,
            normal: n,
            sweep,
            m: m(),
        }
    } else {
        Segment::Helix {
            a: start,
            b: end,
            centre,
            normal: n,
            sweep,
            m: m(),
        }
    }
}

fn path(s: Segment) -> ToolpathResult {
    ToolpathResult::new(vec![Pass::new(PassKind::Cut, vec![s])]).unwrap()
}

/// A Ø6 flat cutter and nothing else.
fn cutter() -> Assembly {
    Assembly::bare(Tool::flat(3.0))
}

/// The place a finding names, and its text.
fn place(d: &Diagnostic) -> [f64; 3] {
    assert_eq!(d.code, "sim.fixture");
    let s = d.message.split_once("at (").unwrap().1;
    let s = s.split_once(')').unwrap().0;
    let v: Vec<f64> = s.split(", ").map(|x| x.parse().unwrap()).collect();
    [v[0], v[1], v[2]]
}

fn fixed(shapes: &[FixtureShape], s: Segment, a: &Assembly) -> Option<Diagnostic> {
    finding(shapes, &path(s), a, false).map(|h| h.note().diagnostic)
}

#[test]
fn only_the_middle_of_an_arc_meets_a_clamp_in_each_plane() {
    // Half circles of radius 20 whose ends are far from the clamp.
    // XY: from (30, 0) over (50, 20) to (70, 0).
    let xy = arc([30.0, 0.0, 5.0], [50.0, 0.0, 5.0], UnitVec3::Z, -PI, 0.0);
    let c = clamp([45.0, 18.0, 0.0], [55.0, 30.0, 10.0]);
    let d = fixed(&[c], xy, &cutter()).expect("the XY arc meets the clamp");
    let p = place(&d);
    // The first contact: the cutter's side comes to the clamp's face at
    // x = 45.
    assert!((p[0] - 42.0).abs() < 0.01 && p[1] > 15.0, "{p:?}");
    assert!(d.message.contains("clamp") && d.message.contains("segment 0"));
    // XZ, down through the clamp: from (30, 0, 40) to (70, 0, 40), lowest
    // (50, 0, 20).
    let xz = arc([30.0, 0.0, 40.0], [50.0, 0.0, 40.0], UnitVec3::Y, -PI, 0.0);
    let c = clamp([45.0, -5.0, 0.0], [55.0, 5.0, 22.0]);
    let d = fixed(&[c], xz, &cutter()).expect("the XZ arc meets the clamp");
    let p = place(&d);
    assert!((p[0] - 42.0).abs() < 0.01 && p[2] < 22.0, "{p:?}");
    // YZ: the same across X.
    let yz = arc([50.0, -20.0, 40.0], [50.0, 0.0, 40.0], UnitVec3::X, PI, 0.0);
    let c = clamp([45.0, -5.0, 0.0], [55.0, 5.0, 22.0]);
    let d = fixed(&[c], yz, &cutter()).expect("the YZ arc meets the clamp");
    let p = place(&d);
    assert!((p[1] + 8.0).abs() < 0.01 && p[2] < 22.0, "{p:?}");
}

#[test]
fn only_the_middle_of_a_helix_meets_a_clamp() {
    // Two and a half turns of radius 10 down from z = 30 to 5; the clamp
    // stands beside it, its top at 16: the first turn passes over it.
    let h = arc(
        [40.0, 0.0, 30.0],
        [50.0, 0.0, 30.0],
        UnitVec3::Z,
        5.0 * PI,
        -25.0,
    );
    let c = clamp([48.0, 11.0, 0.0], [52.0, 20.0, 16.0]);
    let d = fixed(&[c], h, &cutter()).expect("the helix meets the clamp");
    let p = place(&d);
    assert!(p[2] < 16.0 && p[2] > 10.0 && p[1] > 7.9, "{p:?}");
}

#[test]
fn the_middle_of_an_arc_meets_a_chuck() {
    // A chuck of radius 40 from x = -20 to 0; the arc dips to x = 2, so
    // the cutter reaches x = -1.
    let chuck = Fixture::Chuck {
        diameter: Num::float(80.0),
        length: Num::float(20.0),
    };
    let c = shape(&chuck, 0.0);
    let s = |x: f64| arc([x, -30.0, 5.0], [x, 0.0, 5.0], UnitVec3::Z, -PI, 0.0);
    let d = fixed(std::slice::from_ref(&c), s(32.0), &cutter()).expect("a hit");
    assert!(d.message.contains("chuck"), "{}", d.message);
    assert!(fixed(&[c], s(34.0), &cutter()).is_none());
}

#[test]
fn a_wide_shank_or_a_holder_alone_is_found_on_an_arc() {
    let s = || arc([30.0, 0.0, 5.0], [50.0, 0.0, 5.0], UnitVec3::Z, -PI, 0.0);
    // Its face is at y = 28: the cutter comes to 23 only.
    let c = clamp([45.0, 28.0, 0.0], [55.0, 40.0, 40.0]);
    assert!(fixed(std::slice::from_ref(&c), s(), &cutter()).is_none());
    // The holder, radius 12 from 30 above the tip (z = 35), comes to 32.
    let held = Assembly {
        holder: Some((12.0, 30.0, 60.0)),
        ..cutter()
    };
    assert!(fixed(std::slice::from_ref(&c), s(), &held).is_some());
    // From 36 above the tip it passes over the clamp's top at 40.
    let high = Assembly {
        holder: Some((12.0, 36.0, 60.0)),
        ..cutter()
    };
    assert!(fixed(std::slice::from_ref(&c), s(), &high).is_none());
    let wide = Assembly {
        shank: Some(9.0),
        ..cutter()
    };
    assert!(fixed(&[c], s(), &wide).is_some());
}

#[test]
fn a_miss_and_a_touch_are_clear() {
    // A full circle round the clamp, whose corners are 5·√2 out.
    let c = clamp([45.0, -5.0, 0.0], [55.0, 5.0, 10.0]);
    let round = |r: f64| {
        arc(
            [50.0 - r, 0.0, 5.0],
            [50.0, 0.0, 5.0],
            UnitVec3::Z,
            TAU,
            0.0,
        )
    };
    // The tool counts as a square: at 45 degrees it needs r/√2 = 8.
    let r = 8.0 * std::f64::consts::SQRT_2;
    assert!(fixed(std::slice::from_ref(&c), round(r + 0.01), &cutter()).is_none());
    assert!(fixed(std::slice::from_ref(&c), round(r - 0.01), &cutter()).is_some());
    // An arc whose cutter just touches the face, and a line along it.
    let touch = arc([30.0, 28.0, 5.0], [50.0, 28.0, 5.0], UnitVec3::Z, PI, 0.0);
    assert!(fixed(std::slice::from_ref(&c), touch, &cutter()).is_none());
    let along = line(at([0.0, 8.0, 5.0]), at([100.0, 8.0, 5.0]));
    assert!(fixed(std::slice::from_ref(&c), along, &cutter()).is_none());
    let over = line(at([0.0, 0.0, 10.0]), at([100.0, 0.0, 10.0]));
    assert!(fixed(&[c], over, &cutter()).is_none());
}

#[test]
fn a_thin_clamp_between_two_points_of_a_line_is_found() {
    // A clamp plate 0.2 mm thick and a Ø0.2 tool, on a line along X: the
    // plate lies between two whole millimetres.
    let c = clamp([50.4, -5.0, 0.0], [50.6, 5.0, 10.0]);
    let fine = Assembly::bare(Tool::flat(0.1));
    let s = line(at([0.0, 0.0, 5.0]), at([100.0, 0.0, 5.0]));
    let d = fixed(&[c], s, &fine).expect("a hit");
    assert!((place(&d)[0] - 50.3).abs() < 0.01, "{}", d.message);
}

#[test]
fn a_turn_brings_the_corner_of_a_clamp_up_between_two_angles() {
    // The clamp's corner, 50 from the axis, is on top at A = 1 degree:
    // there it stands 0.004 mm above the tip, at 0 and at 2 degrees 0.004
    // mm below it.
    let (s, c) = libm::sincos(1f64.to_radians());
    let (y, z) = (50.0 * s, 50.0 * c);
    let fx = fixture([40.0, y - 5.0, -10.0], [60.0, y, z]);
    let turn = |z: f64, x: f64| {
        path(line(
            turned([50.0, 0.0, z], 0.0),
            turned([50.0 + x, 0.0, z], 2.0),
        ))
    };
    let shapes = [shape(&fx, 0.0)];
    for x in [0.0, 0.5] {
        let d = finding(&shapes, &turn(49.996, x), &cutter(), true);
        // They meet first where the corner comes up to the tip. The place is
        // the tip on the part at A = 0: turned back by that A.
        let at = d.unwrap().place;
        let (s, c) = libm::sincos(1f64.to_radians() - libm::acos(49.996 / 50.0));
        let off = (at[1] - 49.996 * s, at[2] - 49.996 * c);
        assert!(off.0.abs() < 0.06 && off.1.abs() < 1e-3, "{at:?}");
        assert!(finding(&shapes, &turn(50.002, x), &cutter(), true).is_none());
    }
    // The same on an arc that turns A.
    let mut s = arc(
        [50.0, 0.0, 49.996],
        [50.0, 9.0, 49.996],
        UnitVec3::Z,
        PI,
        0.0,
    );
    if let Segment::Arc { a, b, .. } = &mut s {
        a.a = Some(0.0);
        b.a = Some(2.0);
    }
    assert!(finding(&shapes, &path(s), &cutter(), true).is_some());
}

#[test]
fn a_drilling_cycle_is_checked_down_to_its_depth() {
    let c = clamp([45.0, -5.0, 0.0], [55.0, 5.0, 10.0]);
    let hole = |depth_z: f64| Segment::Cycle {
        at: at([50.0, 0.0, 30.0]),
        cycle: CycleParams {
            kind: CycleKind::Drill,
            top_z: 20.0,
            depth_z,
            retract_z: 25.0,
            peck: None,
            dwell_s: None,
        },
        m: m(),
    };
    assert!(fixed(std::slice::from_ref(&c), hole(8.0), &cutter()).is_some());
    assert!(fixed(&[c], hole(10.0), &cutter()).is_none());
}

/// Whether a tool whose cutter is a vertical cylinder of radius `tool_r`
/// with its tip at `tip` (W), pointing up without end, meets the
/// fixture. Conservative: a box is taken as its bounding box, and the
/// tool as a cylinder of its cutter radius from the tip up.
fn hit_by(f: &FixtureShape, tip: [f64; 3], tool_r: f64) -> bool {
    const EPS: f64 = 1e-9;
    match f {
        FixtureShape::Revolved { x, r, .. } => {
            let (from, to) = ((tip[0] - tool_r).max(x.0), (tip[0] + tool_r).min(x.1));
            if from >= to {
                return false;
            }
            let at = |p: f64| r.0 + (r.1 - r.0) * (p - x.0) / (x.1 - x.0);
            let fixture_r = at(from).max(at(to));
            // The tool's nearest point to the axis: sideways by the
            // part of its width beyond the axis line, up by its tip's
            // height when that is above the axis.
            let dy = (tip[1].abs() - tool_r).max(0.0);
            let dz = tip[2].max(0.0);
            libm::hypot(dy, dz) < fixture_r - EPS
        }
        FixtureShape::Box { min, max, .. } => {
            tip[0] + tool_r > min[0] + EPS
                && tip[0] - tool_r < max[0] - EPS
                && tip[1] + tool_r > min[1] + EPS
                && tip[1] - tool_r < max[1] - EPS
                && tip[2] < max[2] - EPS
        }
    }
}

/// The check against 4 000 places of each move: every hit they find is
/// found, and what is found is within [`BOUND`] of one.
#[test]
fn no_hit_is_missed_and_none_is_invented() {
    let mut seed = 7u64;
    let mut rnd = |lo: f64, hi: f64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        lo + (hi - lo) * ((seed >> 33) as f64 / (1u64 << 31) as f64)
    };
    let (mut hits, mut clear) = (0, 0);
    for k in 0..400 {
        let lo = [rnd(20.0, 60.0), rnd(-40.0, 20.0), rnd(-40.0, 0.0)];
        let size = [rnd(1.0, 20.0), rnd(1.0, 20.0), rnd(1.0, 30.0)];
        let hi = [lo[0] + size[0], lo[1] + size[1], lo[2] + size[2]];
        let fx = [
            fixture(lo, hi),
            Fixture::Tailstock {
                diameter: Num::float(rnd(5.0, 60.0)),
                length: Num::float(30.0),
                tip_diameter: Some(Num::float(rnd(5.0, 60.0))),
            },
        ];
        let n = [UnitVec3::X, UnitVec3::Y, UnitVec3::Z][k % 3];
        let c = [rnd(20.0, 100.0), rnd(-30.0, 30.0), rnd(0.0, 40.0)];
        let r = rnd(2.0, 25.0);
        let a = match k % 3 {
            0 => [c[0], c[1] + r, c[2]],
            1 => [c[0] + r, c[1], c[2]],
            _ => [c[0], c[1] - r, c[2]],
        };
        let mut s = match k % 4 {
            0 => line(at(a), at(c)),
            1 => arc(a, c, n, rnd(-6.0, 6.0), 0.0),
            _ => arc(a, c, n, rnd(-9.0, 9.0), rnd(-20.0, 20.0)),
        };
        let turn = k % 2 == 0;
        let a1 = rnd(-400.0, 400.0);
        if let Segment::Line { a, b, .. }
        | Segment::Arc { a, b, .. }
        | Segment::Helix { a, b, .. } = &mut s
        {
            a.a = turn.then_some(0.0);
            b.a = turn.then_some(a1);
        }
        let tool = Assembly {
            holder: Some((8.0, 25.0, 50.0)),
            ..Assembly::bare(Tool::flat(1.5))
        };
        let shapes = |deg: f64| fx.clone().map(|f| shape(&f, deg));
        // `grow` mm more on every side of the tool.
        let sampled = |grow: f64| {
            const N: usize = 4000;
            let (a, b) = (*s.start().unwrap(), *s.end().unwrap());
            (0..=N).any(|i| {
                let t = i as f64 / N as f64;
                let p = match &s {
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
                    } => {
                        let d = a.xyz - *centre;
                        let n = normal.get();
                        let r0 = d - n * d.dot(n);
                        let (sn, cs) = libm::sincos(sweep * t);
                        let rise = (b.xyz - a.xyz).dot(n);
                        *centre + n * (d.dot(n) + rise * t) + r0 * cs + n.cross(r0) * sn
                    }
                    _ => a.xyz + (b.xyz - a.xyz) * t,
                };
                shapes(if turn { a1 * t } else { 0.0 }).iter().any(|f| {
                    hit_by(f, [p.x(), p.y(), p.z() - grow], 1.5 + grow)
                        || hit_by(f, [p.x(), p.y(), p.z() + 25.0 - grow], 8.0 + grow)
                })
            })
        };
        let found = finding(&shapes(0.0), &path(s.clone()), &tool, turn).is_some();
        if sampled(0.0) {
            assert!(found, "{k}: a hit is missed: {s:?} {fx:?}");
            hits += 1;
        } else if !sampled(0.1) {
            assert!(!found, "{k}: a hit is invented: {s:?} {fx:?}");
            clear += 1;
        }
    }
    assert!(hits > 60 && clear > 200, "{hits} {clear}");
}
