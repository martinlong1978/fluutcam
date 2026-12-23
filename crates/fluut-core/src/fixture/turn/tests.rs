// SPDX-License-Identifier: MIT OR Apache-2.0

//! Turning bodies against boxes on the table (#158).

use super::super::check::BOUND;
use super::*;

const BAR: Turning = Turning {
    x: (0.0, 80.0),
    section: Section::Bar((-20.0, 20.0), (-20.0, 20.0)),
};

fn round(r: f64) -> Turning {
    Turning::round(r, (0.0, 80.0))
}

#[test]
fn a_vise_closed_on_a_block_is_clear_only_while_nothing_turns() {
    let jaw: Still = [(10.0, 70.0), (20.0, 35.0), (-30.0, -5.0)];
    assert_eq!(BAR.reach(&jaw, 0.0), Some(0.0));
    assert_eq!(BAR.meets(&jaw, (0.0, 0.0)), None);
    // A square block fits again after a quarter turn, but not on the way.
    assert!(BAR.reach(&jaw, 90.0).unwrap().abs() < 1e-9);
    let m = BAR
        .meets(&jaw, (0.0, 90.0))
        .expect("the corners go through");
    assert!(m.a > 0.0 && m.a < 1.0, "{m:?}");
    // The other way round the corner by the other jaw goes in first.
    let other: Still = [jaw[0], (-35.0, -20.0), jaw[2]];
    let m = BAR.meets(&other, (90.0, 0.0)).expect("and the other way");
    assert!(m.a < 90.0 && m.a > 89.0, "{m:?}");
}

#[test]
fn a_round_bar_turns_in_the_jaws_that_touch_it() {
    let jaw: Still = [(10.0, 70.0), (20.0, 35.0), (-30.0, 5.0)];
    assert_eq!(round(20.0).meets(&jaw, (0.0, 360.0)), None);
    let m = round(20.01).meets(&jaw, (30.0, 40.0)).unwrap();
    assert_eq!((m.a, m.at), (30.0, [40.0, 20.0, 0.0]));
    // Beside it along X, and at its end.
    assert_eq!(
        round(30.0).meets(&[(80.0, 90.0), jaw[1], jaw[2]], (0.0, 9.0)),
        None
    );
}

#[test]
fn only_the_angles_of_the_turn_count() {
    // The corners reach 28.284; a stand under the block at -25 is met when a
    // corner comes round, first at 45 - acos(25 / 28.284) degrees.
    let stand: Still = [(30.0, 40.0), (-5.0, 5.0), (-40.0, -25.0)];
    assert_eq!(BAR.meets(&stand, (0.0, 10.0)), None);
    assert_eq!(BAR.meets(&stand, (80.0, 100.0)), None);
    let first = BAR.meets(&stand, (0.0, 90.0)).unwrap();
    let back = BAR.meets(&stand, (90.0, 0.0)).unwrap();
    // The block's lower side comes down on the stand's edge.
    assert!(first.a > 10.0 && first.a < 45.0, "{first:?}");
    assert!((first.a + back.a - 90.0).abs() < 1e-3, "{first:?} {back:?}");
    // The same place, on the block at A = 0, is on its lower side.
    assert!((first.on_body[2] + 20.0).abs() < 1e-3, "{first:?}");
    // Many turns, and angles far from 0, are the same.
    let far = BAR.meets(&stand, (3600.0, 3690.0)).unwrap();
    assert!((far.a - 3600.0 - first.a).abs() < 1e-3);
    assert!(BAR.meets(&stand, (5.0, 4000.0)).is_some());
    assert_eq!(BAR.meets(&stand, (3595.0, 3605.0)), None);
}

#[test]
fn a_corner_that_touches_the_table_fixture_in_passing_is_clear() {
    let r = libm::hypot(20.0, 20.0);
    let side: Still = [(30.0, 40.0), (r, 40.0), (-5.0, 5.0)];
    assert_eq!(BAR.meets(&side, (0.0, 360.0)), None);
    let near: Still = [(30.0, 40.0), (r - 0.002, 40.0), (-5.0, 5.0)];
    let m = BAR.meets(&near, (0.0, 90.0)).unwrap();
    assert!((m.a - 45.0).abs() < 1.0, "{m:?}");
}

#[test]
fn a_tailstock_counts_by_its_radius_where_the_fixture_is() {
    // Radius 10 at x 80 up to 45 at x 110.
    let t = Turning {
        x: (80.0, 110.0),
        section: Section::Round(10.0, 45.0),
    };
    let post = |x: Range| -> Still { [x, (20.0, 30.0), (-5.0, 5.0)] };
    assert_eq!(t.meets(&post((80.0, 88.0)), (0.0, 1.0)), None);
    assert!(t.meets(&post((80.0, 89.0)), (0.0, 1.0)).is_some());
}

struct Rnd(u64);

impl Rnd {
    fn next(&mut self, lo: f64, hi: f64) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        lo + (hi - lo) * ((self.0 >> 33) as f64 / (1u64 << 31) as f64)
    }
}

/// Whether the body turned by `deg` has a point in the box, looked for with
/// a grid of points of the body's section and one of the box's: no part of
/// the check's own geometry. `grow` makes the box larger to every side.
fn sampled(t: &Turning, b: &Still, deg: f64, grow: f64) -> bool {
    const N: usize = 24;
    let (lo, hi) = (t.x.0.max(b[0].0 - grow), t.x.1.min(b[0].1 + grow));
    if lo >= hi {
        return false;
    }
    let (s, c) = libm::sincos(deg.to_radians());
    let step = |r: Range, i: usize| r.0 + (r.1 - r.0) * i as f64 / N as f64;
    let grown = |r: Range| (r.0 - grow, r.1 + grow);
    let (by, bz) = (grown(b[1]), grown(b[2]));
    let inside = |p: f64, r: Range| p > r.0 && p < r.1;
    for i in 0..=N {
        for j in 0..=N {
            match t.section {
                Section::Bar(y, z) => {
                    let (py, pz) = (step(y, i), step(z, j));
                    if inside(c * py - s * pz, by) && inside(s * py + c * pz, bz) {
                        return true;
                    }
                    let (qy, qz) = (step(by, i), step(bz, j));
                    if inside(c * qy + s * qz, y) && inside(c * qz - s * qy, z) {
                        return true;
                    }
                }
                Section::Round(r0, r1) => {
                    let (qy, qz) = (step(by, i), step(bz, j));
                    let at = |x: f64| r0 + (r1 - r0) * (x - t.x.0) / (t.x.1 - t.x.0);
                    if qy * qy + qz * qz < at(lo).max(at(hi)).powi(2) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// Random bodies, boxes and turns against dense samples of the turn: no
/// sampled meeting is missed, and one that is named is there or is within
/// the bound.
#[test]
fn no_meeting_is_missed_and_none_is_invented() {
    let mut r = Rnd(158);
    let (mut met, mut clear, mut close) = (0u32, 0u32, 0u32);
    for case in 0..4000 {
        let span = |r: &mut Rnd, c: f64, h: f64| {
            let (m, w) = (r.next(-c, c), r.next(0.5, h));
            (m - w, m + w)
        };
        let x = span(&mut r, 20.0, 40.0);
        let section = if case % 4 == 0 {
            Section::Round(r.next(3.0, 40.0), r.next(3.0, 40.0))
        } else {
            Section::Bar(span(&mut r, 10.0, 30.0), span(&mut r, 10.0, 30.0))
        };
        let body = Turning { x, section };
        let b: Still = [
            span(&mut r, 30.0, 10.0),
            span(&mut r, 36.0, 15.0),
            span(&mut r, 36.0, 15.0),
        ];
        let from = r.next(-720.0, 720.0);
        let size = if case % 3 == 0 { 400.0 } else { 40.0 };
        let turn = (from, from + r.next(-size, size));
        let n = ((turn.1 - turn.0).abs() / 0.25).ceil().max(1.0) as usize;
        let angle = |i: usize| turn.0 + (turn.1 - turn.0) * i as f64 / n as f64;
        let hit = (0..=n).find(|&i| sampled(&body, &b, angle(i), 0.0));
        match body.meets(&b, turn) {
            Some(m) => {
                met += 1;
                assert!(
                    sampled(&body, &b, m.a, BOUND) || {
                        // A thin overlap can lie between the grid's points: the
                        // named place itself is then in both.
                        close += 1;
                        let [_, y, z] = m.at;
                        let (s, c) = libm::sincos(m.a.to_radians());
                        let p = (c * y + s * z, c * z - s * y);
                        let near = |v: f64, r: Range| v >= r.0 - BOUND && v <= r.1 + BOUND;
                        near(y, b[1])
                            && near(z, b[2])
                            && match body.section {
                                Section::Bar(v, w) => near(p.0, v) && near(p.1, w),
                                Section::Round(a, b) => libm::hypot(y, z) <= a.max(b),
                            }
                    },
                    "{case}: {body:?} {b:?} {turn:?} {m:?}"
                );
                // Nothing before it, along the way it turns.
                if let Some(i) = hit {
                    let along = |a: f64| (a - turn.0).abs();
                    assert!(
                        along(m.a) <= along(angle(i)) + 0.02,
                        "{case}: {m:?} {}",
                        angle(i)
                    );
                }
            }
            None => {
                clear += 1;
                assert_eq!(hit.map(angle), None, "{case}: {body:?} {b:?} {turn:?}");
            }
        }
    }
    assert!(met > 800 && clear > 800, "{met} met, {clear} clear");
    assert!(close < met / 4, "{close} of {met}");
}
