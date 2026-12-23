// SPDX-License-Identifier: MIT OR Apache-2.0

//! The ways over the fixtures (#129).

use super::super::Held;
use super::super::check::finding;
use super::*;
use crate::{JobState, Session, SetupFrame, Targets};
use fluut_geom::{Aabb3, Point3};
use fluut_model::params::Num;
use fluut_model::project::Fixture;
use fluut_path::{CycleKind, CycleParams};
use fluut_sim::{Assembly, Tool};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

fn at(x: f64, y: f64, z: f64) -> AxisPos {
    AxisPos::xyz(Point3::new(x, y, z))
}

fn go(points: &[AxisPos], motions: &[Motion]) -> Vec<Segment> {
    points
        .windows(2)
        .zip(motions)
        .map(|(p, m)| Segment::Line {
            a: p[0],
            b: p[1],
            m: MotionInfo::new(*m, FeedRef::Rapid, 0.01),
        })
        .collect()
}

fn path(segments: Vec<Segment>) -> ToolpathResult {
    ToolpathResult::new(vec![Pass::new(PassKind::Link, segments)]).unwrap()
}

fn still(min: [f64; 3], max: [f64; 3]) -> FixtureShape {
    FixtureShape::Box {
        kind: "clamp",
        min,
        max,
        radius: 0.0,
        turns: false,
    }
}

/// A Ø6 cutter, the safety distance 1, the stock's top at z = 0.
fn clear(shapes: &[FixtureShape]) -> Clear {
    Clear::new(shapes, false, &Assembly::bare(Tool::flat(3.0)), 1.0, 0.0).unwrap()
}

fn points(r: &ToolpathResult) -> Vec<[f64; 3]> {
    let first = r.segments().find_map(|s| s.start().copied());
    first
        .into_iter()
        .chain(r.segments().filter_map(|s| s.end().copied()))
        .map(|p| [p.xyz.x(), p.xyz.y(), p.xyz.z()])
        .collect()
}

/// Over from x = 0 to x = 100 at z = 2, between two cuts, with the clearance
/// at 30.
fn over(motion: Motion) -> ToolpathResult {
    use Motion::{Cut, Plunge, Rapid, Retract};
    let up = if motion == Motion::Link { -2.0 } else { 2.0 };
    let mut p = vec![at(0.0, 0.0, 30.0), at(0.0, 0.0, -2.0), at(0.0, 5.0, -2.0)];
    let mut m = vec![Plunge, Cut];
    if up > 0.0 {
        p.push(at(0.0, 5.0, up));
        m.push(Retract);
    }
    p.push(at(100.0, 5.0, up));
    m.push(motion);
    if up > 0.0 {
        p.push(at(100.0, 5.0, -2.0));
        m.push(Rapid);
    }
    p.extend([at(100.0, 0.0, -2.0), at(100.0, 0.0, 30.0)]);
    m.extend([Cut, Retract]);
    path(go(&p, &m))
}

#[test]
fn a_rapid_goes_over_a_clamp_and_down_again() {
    let c = clear(&[still([40.0, -20.0, -10.0], [60.0, 20.0, 12.0])]);
    let r = c.apply(&over(Motion::Rapid)).unwrap().expect("raised");
    assert_eq!(
        points(&r),
        [
            [0.0, 0.0, 30.0],
            [0.0, 0.0, -2.0],
            [0.0, 5.0, -2.0],
            [0.0, 5.0, 2.0],
            [0.0, 5.0, 13.0],
            [100.0, 5.0, 13.0],
            [100.0, 5.0, 2.0],
            [100.0, 5.0, -2.0],
            [100.0, 0.0, -2.0],
            [100.0, 0.0, 30.0],
        ]
    );
}

#[test]
fn a_clamp_beside_or_under_the_way_changes_nothing() {
    // The cutter's side is at y = 8: the safety distance beside it is 9.
    let beside = still([40.0, 9.0, -10.0], [60.0, 20.0, 12.0]);
    let under = still([40.0, -20.0, -10.0], [60.0, 20.0, 1.0]);
    let c = clear(&[beside, under]);
    assert!(c.apply(&over(Motion::Rapid)).unwrap().is_none());
    // A hair nearer, the rapid goes over; so it does with less than the
    // safety distance under it.
    for near in [
        still([40.0, 8.9, -10.0], [60.0, 20.0, 12.0]),
        still([40.0, -20.0, -10.0], [60.0, 20.0, 1.1]),
    ] {
        assert!(
            clear(&[near])
                .apply(&over(Motion::Rapid))
                .unwrap()
                .is_some()
        );
    }
}

#[test]
fn a_link_at_depth_goes_over_only_what_it_would_meet() {
    let at_y = |y: f64| clear(&[still([40.0, y, -10.0], [60.0, 20.0, 12.0])]);
    assert!(at_y(8.0).apply(&over(Motion::Link)).unwrap().is_none());
    let r = at_y(7.9).apply(&over(Motion::Link)).unwrap().unwrap();
    assert_eq!(
        points(&r)[2..7],
        [
            [0.0, 5.0, -2.0],
            [0.0, 5.0, 13.0],
            [100.0, 5.0, 13.0],
            // From the safety distance over the stock it goes down slowly.
            [100.0, 5.0, 1.0],
            [100.0, 5.0, -2.0],
        ]
    );
    let m: Vec<Motion> = r.segments().map(|s| s.motion().unwrap().motion).collect();
    assert_eq!(
        m[2..6],
        [
            Motion::Retract,
            Motion::Rapid,
            Motion::Rapid,
            Motion::Plunge
        ]
    );
}

#[test]
fn a_toolpath_starts_and_ends_above_every_fixture() {
    let c = clear(&[still([300.0, 0.0, -10.0], [310.0, 5.0, 40.0])]);
    let r = c.apply(&over(Motion::Rapid)).unwrap().unwrap();
    let p = points(&r);
    assert_eq!(p[0], [0.0, 0.0, 41.0]);
    assert_eq!(p[1], [0.0, 0.0, 30.0]);
    assert_eq!(p[p.len() - 1], [100.0, 0.0, 41.0]);
    // Only the ends: the way across is far from it.
    assert_eq!(p.len(), points(&over(Motion::Rapid)).len() + 2);
}

#[test]
fn the_holder_alone_raises_a_way() {
    // The clamp is beside the cutter, under the holder: its top at 45, the
    // holder from 20 above the tip.
    let shapes = [still([40.0, 15.0, -10.0], [60.0, 30.0, 25.0])];
    let tool = Assembly {
        holder: Some((15.0, 20.0, 60.0)),
        ..Assembly::bare(Tool::flat(3.0))
    };
    let c = Clear::new(&shapes, false, &tool, 1.0, 0.0).unwrap();
    let r = c.apply(&over(Motion::Rapid)).unwrap().unwrap();
    // 25 + 1 − 20: the holder passes the safety distance over it.
    assert_eq!(points(&r)[4], [0.0, 5.0, 6.0]);
}

#[test]
fn a_way_between_two_drilled_holes_goes_over_a_clamp() {
    let hole = |x: f64| Segment::Cycle {
        at: at(x, 0.0, 2.0),
        cycle: CycleParams {
            kind: CycleKind::Drill,
            top_z: 0.0,
            depth_z: -10.0,
            retract_z: 2.0,
            peck: None,
            dwell_s: None,
        },
        m: MotionInfo::new(Motion::Plunge, FeedRef::Plunge, 0.01),
    };
    let mut segs = go(&[at(0.0, 0.0, 30.0), at(0.0, 0.0, 2.0)], &[Motion::Rapid]);
    segs.push(hole(0.0));
    segs.extend(go(
        &[at(0.0, 0.0, 2.0), at(50.0, 0.0, 2.0)],
        &[Motion::Rapid],
    ));
    segs.push(hole(50.0));
    segs.extend(go(
        &[at(50.0, 0.0, 2.0), at(50.0, 0.0, 30.0)],
        &[Motion::Retract],
    ));
    let shapes = [still([20.0, -9.0, -5.0], [30.0, 9.0, 8.0])];
    let r = clear(&shapes).apply(&path(segs)).unwrap().unwrap();
    assert_eq!(r.segments().count(), 7);
    assert_eq!(points(&r)[4], [50.0, 0.0, 9.0]);
    assert!(finding(&shapes, &r, &Assembly::bare(Tool::flat(3.0)), false).is_none());
}

#[test]
fn a_turning_rapid_clears_a_clamp_at_every_angle() {
    // A clamp under the axis at A = 0; the rapid turns it up over the axis
    // while it goes along X over it.
    let f = Fixture::Clamp {
        min: [40.0, -5.0, -30.0].map(Num::float),
        max: [60.0, 5.0, -20.0].map(Num::float),
        turns: true,
    };
    let stock = Aabb3 {
        min: Point3::new(0.0, -10.0, -10.0),
        max: Point3::new(100.0, 10.0, 10.0),
    };
    let held = Held {
        axis: true,
        ..Held::flat(stock)
    };
    let shapes = FixtureShape::of(&f, &held);
    let turned = |x: f64, z: f64, a: f64| AxisPos {
        a: Some(a),
        ..at(x, 0.0, z)
    };
    let mut segs = Vec::new();
    push(
        &mut segs,
        turned(0.0, 15.0, 90.0),
        turned(100.0, 15.0, 270.0),
        Motion::Rapid,
        FeedRef::Rapid,
        0.01,
    );
    let r = path(segs);
    let tool = Assembly::bare(Tool::flat(3.0));
    assert!(finding(&shapes, &r, &tool, true).is_some());
    let c = Clear::new(&shapes, true, &tool, 1.0, 10.0).unwrap();
    let r = c.apply(&r).unwrap().unwrap();
    assert!(finding(&shapes, &r, &tool, true).is_none());
    // At the clamp's radius and the safety distance, still turning.
    let top = libm::hypot(5.0, 30.0) + 1.0;
    assert!(
        r.segments()
            .any(|s| matches!(s, Segment::Rotary { a, b, .. }
        if a.xyz.z() == top && b.xyz.z() == top && b.a == Some(270.0)))
    );
}

fn copy_dir(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for e in std::fs::read_dir(src).unwrap() {
        let e = e.unwrap();
        let to = dst.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &to);
        } else {
            std::fs::copy(e.path(), to).unwrap();
        }
    }
}

/// One sample project, calculated without fixtures.
fn sample(name: &str) -> Session {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../fluut-cli/tests/projects")
        .join(name);
    // Tests run side by side, and two of them take the same project.
    static COPIES: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "fluut-fixture-ways-{}-{}-{name}",
        std::process::id(),
        COPIES.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    copy_dir(&src, &dir);
    let mut s = Session::open(&dir.join(format!("{name}.fluut")), &[]).unwrap();
    let reports = s.calculate(&Targets::All);
    assert!(
        reports
            .iter()
            .all(|r| matches!(r.state, JobState::Done { .. })),
        "{reports:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
    s
}

/// Whether the tool of `parts` with its tip at `tip` goes into a fixture by
/// more than a hair: every place is looked at on its own, with the box turned
/// by the A there.
fn inside(shapes: &[FixtureShape], parts: &[(f64, f64)], tip: &AxisPos, turning: bool) -> bool {
    const HAIR: f64 = 1e-6;
    let (x, y, z) = (tip.xyz.x(), tip.xyz.y(), tip.xyz.z());
    shapes.iter().any(|f| {
        let (min, max) = match f {
            FixtureShape::Box {
                min,
                max,
                turns: true,
                ..
            } if turning => super::super::turned(*min, *max, tip.a.unwrap_or(0.0)),
            FixtureShape::Box { min, max, .. } => (*min, *max),
            FixtureShape::Revolved { .. } => unreachable!("only boxes here"),
        };
        parts.iter().any(|&(r, up)| {
            x + r > min[0] + HAIR
                && x - r < max[0] - HAIR
                && y + r > min[1] + HAIR
                && y - r < max[1] - HAIR
                && z + up < max[2] - HAIR
        })
    })
}

/// Places along `s`, at most 0.25 mm and 2 degrees apart, its ends included.
fn places(s: &Segment) -> Vec<AxisPos> {
    if let Segment::Cycle { at: p, cycle, .. } = s {
        return vec![*p, at_height(p, cycle.depth_z)];
    }
    let mut out = Vec::new();
    for l in linearize(s, 1e-3) {
        let (Some(a), Some(b)) = (l.start(), l.end()) else {
            continue;
        };
        let turn = (b.a.unwrap_or(0.0) - a.a.unwrap_or(0.0)).abs();
        let n = (a.xyz.distance(b.xyz) / 0.25)
            .max(turn / 2.0)
            .ceil()
            .max(1.0) as usize;
        out.extend((0..=n).map(|i| {
            let t = i as f64 / n as f64;
            AxisPos {
                xyz: a.xyz.lerp(b.xyz, t),
                a: a.a.zip(b.a).map(|(p, q)| p + (q - p) * t),
                ..*a
            }
        }));
    }
    out
}

/// A lead is kept out of the part, not out of a fixture: one that reaches
/// into a clamp beside the cut stays as it is and is always reported.
#[test]
fn a_lead_into_a_clamp_is_kept_and_reported() {
    let s = sample("block");
    let result = s.result("t3").unwrap();
    let t = s.project.toolpath("t3").unwrap().1;
    let a = crate::sim::assembly(s.tools.get(t.tool_ref()).unwrap()).unwrap();
    let parts = parts(&a);
    let of = |r: &ToolpathResult, kinds: &[Motion]| -> Vec<Segment> {
        r.segments()
            .filter(|s| s.motion().is_some_and(|m| kinds.contains(&m.motion)))
            .cloned()
            .collect()
    };
    let leads = [Motion::LeadIn, Motion::LeadOut];
    let mut tried = 0;
    for lead in of(&result, &leads) {
        // A pin that the outer end of the lead goes into.
        for end in [lead.start().unwrap(), lead.end().unwrap()] {
            for turn in 0..8 {
                let (sn, cs) = libm::sincos(f64::from(turn) * std::f64::consts::FRAC_PI_4);
                let c = [end.xyz.x() + 2.5 * cs, end.xyz.y() + 2.5 * sn];
                let z = end.xyz.z();
                let pin = still(
                    [c[0] - 0.1, c[1] - 0.1, z - 5.0],
                    [c[0] + 0.1, c[1] + 0.1, z + 1.0],
                );
                let shapes = [pin];
                let hit = |s: &Segment| places(s).iter().any(|p| inside(&shapes, &parts, p, false));
                let cuts = of(&result, &[Motion::Cut, Motion::Ramp, Motion::Plunge]);
                if !hit(&lead) || cuts.iter().any(hit) {
                    continue;
                }
                tried += 1;
                let new = clear(&shapes).apply(&result).unwrap();
                let r = new.as_ref().unwrap_or(&result);
                assert_eq!(of(r, &leads), of(&result, &leads));
                assert!(finding(&shapes, r, &a, false).is_some(), "{lead:?}");
            }
        }
    }
    assert!(tried > 0);
}

/// The moves between cuts of every toolpath type never go into a random
/// fixture, and a cut that goes into one is always found. The samples hold
/// all types; `flipside` is indexed and `shaft` rotary.
#[test]
fn no_way_between_cuts_meets_a_random_fixture() {
    let mut seed = 11u64;
    let mut rnd = |lo: f64, hi: f64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        lo + (hi - lo) * ((seed >> 33) as f64 / (1u64 << 31) as f64)
    };
    let (mut ways, mut raised, mut cut_hits, mut kept) = (0u32, 0, 0, 0);
    for name in [
        "block", "boss", "holes", "plate", "plate2d", "ridge", "rough3d", "vcarve", "flipside",
        "shaft",
    ] {
        let s = sample(name);
        for setup in &s.project.setups {
            let rs = fluut_model::setup::resolve_setup(&s.project, &setup.id).unwrap();
            let bodies = s.store.bodies().cloned().collect();
            let fr = SetupFrame::new(&rs, bodies).unwrap();
            let turning = fr.rotary.is_some();
            let (lo, hi) = (fr.stock.min, fr.stock.max);
            for t in &setup.toolpaths {
                let (Some(result), Some(tool)) = (s.result(&t.id), s.tools.get(t.tool_ref()))
                else {
                    continue;
                };
                // A holder that is close, so that it counts.
                let a = Assembly {
                    holder: Some((12.0, 20.0, 60.0)),
                    ..crate::sim::assembly(tool).unwrap()
                };
                for _ in 0..12 {
                    let shapes: Vec<FixtureShape> = (0..1 + rnd(0.0, 3.0) as usize)
                        .map(|_| {
                            let c = [
                                rnd(lo.x() - 5.0, hi.x() + 5.0),
                                rnd(lo.y() - 5.0, hi.y() + 5.0),
                                rnd(lo.z(), hi.z() + 15.0),
                            ];
                            let h = [rnd(0.5, 12.0), rnd(0.5, 12.0), rnd(1.0, 20.0)];
                            let min = [c[0] - h[0], c[1] - h[1], c[2] - h[2]];
                            let radius = libm::hypot(
                                min[1].abs().max(c[1].abs()),
                                min[2].abs().max(c[2].abs()),
                            );
                            FixtureShape::Box {
                                kind: "clamp",
                                min,
                                max: c,
                                radius,
                                turns: turning && rnd(0.0, 1.0) < 0.5,
                            }
                        })
                        .collect();
                    let top = fr.height_env().stock_top;
                    let c = Clear::new(&shapes, turning, &a, 1.0, top).unwrap();
                    let new = c.apply(&result).unwrap();
                    raised += u32::from(new.is_some());
                    let r = new.as_ref().unwrap_or(&result);
                    let parts = parts(&a);
                    let bad = |p: &AxisPos| inside(&shapes, &parts, p, turning);
                    // The ways: what lies between two moves that are kept.
                    let segs: Vec<&Segment> = r.segments().collect();
                    let is_way = |s: &Segment| {
                        !matches!(s, Segment::Cycle { .. })
                            && s.motion().is_some_and(|m| {
                                matches!(
                                    m.motion,
                                    Motion::Rapid | Motion::Retract | Motion::Link | Motion::Plunge
                                )
                            })
                    };
                    let mut any = false;
                    for run in segs.chunk_by(|a, b| is_way(a) == is_way(b)) {
                        if !is_way(run[0]) {
                            any |= run.iter().any(|s| places(s).iter().any(bad));
                            kept += 1;
                            continue;
                        }
                        ways += 1;
                        let (from, to) =
                            (*run[0].start().unwrap(), *run[run.len() - 1].end().unwrap());
                        if bad(&from) || bad(&to) {
                            any = true;
                            continue;
                        }
                        for s in run {
                            let p = places(s).into_iter().find(|p| bad(p));
                            assert!(p.is_none(), "{name} {}: {p:?} on {s:?} {shapes:?}", t.id);
                        }
                    }
                    let found = finding(&shapes, r, &a, turning);
                    assert!(!any || found.is_some(), "{name} {}: {shapes:?}", t.id);
                    cut_hits += u32::from(any);
                    // The ends are above every fixture.
                    let p = points(r);
                    for z in [p[0][2], p[p.len() - 1][2]] {
                        assert!(z >= c.over_all(), "{name} {}: {z}", t.id);
                    }
                }
            }
        }
    }
    assert!(
        ways > 5000 && raised > 100 && cut_hits > 50 && kept > 5000,
        "{ways} {raised} {cut_hits} {kept}"
    );
}
