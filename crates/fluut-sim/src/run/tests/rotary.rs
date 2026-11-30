// SPDX-License-Identifier: MIT OR Apache-2.0

//! Rotary Setups (#45, D11 §3, §5): a cylinder turned to a known profile by
//! a ball, and the checks in the four quarter views.

use super::*;
use crate::mesh::{GOUGE, OFF, REST, WITHIN};
use crate::run::Against;
use crate::verify::{Part, quarter};
use fluut_geom::Point3;
use fluut_path::{AxisPos, FeedRef, MotionInfo, Pass, PassKind, Segment};

/// Stock: a cylinder of radius 10 on X from 0 to 40.
const STOCK: Stock = Stock::Cylinder {
    x0: 0.0,
    x1: 40.0,
    radius: 10.0,
};
/// Ball radius.
const BALL: f64 = 3.0;

fn at(x: f64, z: f64, a: f64) -> AxisPos {
    AxisPos {
        xyz: Point3::new(x, 0.0, z),
        a: Some(a),
        b: None,
    }
}

fn cut() -> MotionInfo {
    MotionInfo::new(Motion::Cut, FeedRef::Cut, 0.01)
}

/// The ball turns the stock down to radius `r` from `x0` to `x1`: a full
/// turn at `x0`, a spiral of `pitch` mm per turn to `x1`, a full turn
/// there, then out.
fn turn(x0: f64, x1: f64, r: f64, pitch: f64) -> ToolpathResult {
    let turns = ((x1 - x0) / pitch).round();
    let a1 = 360.0 + 360.0 * turns;
    let segs = vec![
        rapid(at(x0, 14.0, 0.0), at(x0, 11.0, 0.0)),
        Segment::Line {
            a: at(x0, 11.0, 0.0),
            b: at(x0, r, 0.0),
            m: cut(),
        },
        Segment::Rotary {
            a: at(x0, r, 0.0),
            b: at(x0, r, 360.0),
            radius: r,
            m: cut(),
        },
        Segment::Line {
            a: at(x0, r, 360.0),
            b: at(x1, r, a1),
            m: cut(),
        },
        Segment::Rotary {
            a: at(x1, r, a1),
            b: at(x1, r, a1 + 360.0),
            radius: r,
            m: cut(),
        },
        rapid(at(x1, r, a1 + 360.0), at(x1, 14.0, a1 + 360.0)),
    ];
    ToolpathResult::new(vec![Pass::new(PassKind::Cut, segs)]).unwrap()
}

fn rotary(res: f64) -> Settings {
    Settings {
        res,
        rotary: true,
        kinematics: Kinematics::default(),
        tol: 0.1,
    }
}

/// The radius a ball turning at tip radius `r` over `[x0, x1]` leaves at
/// `x` (scallops left out), or the stock's 10.
fn turned(x: f64, bands: &[(f64, f64, f64)]) -> f64 {
    bands
        .iter()
        .filter_map(|&(x0, x1, r)| {
            let d = (x0 - x).max(x - x1).max(0.0);
            (d < BALL).then(|| r + BALL - (BALL * BALL - d * d).sqrt())
        })
        .fold(10.0, f64::min)
}

/// The two bands of the profile: radius 8 over 8..16, 6 over 24..32.
const BANDS: [(f64, f64, f64); 2] = [(8.0, 16.0, 8.0), (24.0, 32.0, 6.0)];

/// A part that is a solid of revolution about X, the same in every view:
/// radius 8 from 1.2 to 20, 6 from 20 to 38.8 (the ends between rays).
struct Turned;

impl Turned {
    fn radius(x: f64) -> Option<f64> {
        if !(1.2..=38.8).contains(&x) {
            None
        } else if x < 20.0 {
            Some(8.0)
        } else {
            Some(6.0)
        }
    }
}

impl Part for Turned {
    fn top(&self, x: f64, y: f64) -> Option<f64> {
        let r = Turned::radius(x)?;
        (y.abs() < r).then(|| (r * r - y * y).sqrt())
    }
}

fn simulate(r6: f64, part: bool) -> Simulation {
    let a = turn(BANDS[0].0, BANDS[0].1, BANDS[0].2, 0.5);
    let b = turn(BANDS[1].0, BANDS[1].1, r6, 0.5);
    let progs = [
        program("t1", &a, Tool::ball(BALL)),
        program("t2", &b, Tool::ball(BALL)),
    ];
    let against = part.then_some(Against::Around([&Turned; 4]));
    Simulation::run_against(STOCK, None, &progs, &rotary(0.4), against, &Quiet).unwrap()
}

#[test]
fn a_turned_cylinder_has_the_known_profile_and_volume() {
    let s = simulate(6.0, false);
    let d = s.stock_final();
    // The profile: the Z rays next to y = 0, from above and below.
    let g = &d.grids[2];
    let j = (0..g.nv)
        .min_by(|&a, &b| {
            let y = |j: usize| (d.origin.y + (j as f64 + 0.5) * d.res).abs();
            y(a).total_cmp(&y(b))
        })
        .unwrap();
    let y = d.origin.y + (j as f64 + 0.5) * d.res;
    let mut worst = 0.0_f64;
    for i in 0..g.nu {
        let x = d.origin.x + (i as f64 + 0.5) * d.res;
        // Not on the ball's vertical sides at the ends of the bands.
        if BANDS
            .iter()
            .any(|b| (x - (b.0 - BALL)).abs() < 0.3 || (x - (b.1 + BALL)).abs() < 0.3)
        {
            continue;
        }
        let r = turned(x, &BANDS);
        let want = (r * r - y * y).sqrt();
        let ray = g.ray(i, j);
        let top = d.origin.z + f64::from(ray.last().unwrap().hi);
        let bottom = d.origin.z + f64::from(ray[0].lo);
        // Scallops of a 0.5 mm pitch under a radius 3 ball: 0.011 mm; the
        // chords: 0.025 mm at the stock's radius.
        worst = worst.max((top - want).abs()).max((bottom + want).abs());
    }
    assert!(worst < 0.05, "profile off by {worst}");
    // The volume removed, against the solid of revolution.
    let n = 40_000;
    let dx = 40.0 / n as f64;
    let removed: f64 = (0..n)
        .map(|k| {
            let r = turned((k as f64 + 0.5) * dx, &BANDS);
            std::f64::consts::PI * (100.0 - r * r) * dx
        })
        .sum();
    let v0 = s.stock_initial().volumes();
    let v1 = d.volumes();
    for f in 0..3 {
        let got = v0[f] - v1[f];
        assert!(
            (got - removed).abs() < 0.02 * removed,
            "family {f}: removed {got}, want {removed}"
        );
    }
    // The tool plays back in the stock frame: in the first full turn the
    // tip goes round the part at radius 8, the axis pointing out from it;
    // a quarter turn on it is on the part's +Y side.
    let turn: Vec<_> = s
        .chords
        .iter()
        .filter(|c| c.toolpath == 0 && c.segment == 2)
        .collect();
    assert!(turn.len() > 8);
    for c in &turn {
        let p = c.sweep.p1;
        let want = glam::DVec3::new(8.0, 0.0, 0.0) + 8.0 * p.axis;
        assert!((p.tip - want).length() < 1e-9, "{p:?}");
        assert!((p.axis.x).abs() < 1e-12 && (p.axis.length() - 1.0).abs() < 1e-12);
    }
    assert!(turn.iter().any(|c| c.sweep.p1.tip.y > 7.9));
    assert!(turn.iter().any(|c| c.sweep.p1.tip.z < -7.9));
    // Rapids above the stock cut nothing; no part, no checks.
    assert!(s.findings.is_empty(), "{:?}", s.findings);
    assert!(s.rest.is_none() && s.radial.is_none() && !s.has_part());
}

#[test]
fn a_true_turn_has_no_gouge_and_its_rest_is_measured() {
    let s = simulate(6.0, true);
    assert!(s.findings.is_empty(), "{:?}", s.findings);
    let rest = s.rest.unwrap();
    // Rest: the uncut ends and the ball's round ends against the shoulders.
    assert!(rest.on_part > 100.0, "{rest:?}");
    // Thickest: radius 10 against the part's 6 at the right end.
    assert!((rest.max - 4.0).abs() < 0.05, "{rest:?}");
    let r = (rest.at.y * rest.at.y + rest.at.z * rest.at.z).sqrt();
    assert!((r - 10.0).abs() < 0.3 && rest.at.x > 20.0, "{rest:?}");
    // Off the part: the stock beyond its ends, 0..1.2 and 38.8..40.
    let off = 2.4 * std::f64::consts::PI * 100.0;
    assert!((rest.off_part - off).abs() < 0.02 * off, "{rest:?}");
    // The paint, by radius at every angle.
    assert!(s.has_part());
    let h = s.radial.as_ref().unwrap();
    for deg in [0.0, 30.0, 45.0, 90.0, 135.0, 180.0, 250.0, 315.0] {
        let (sn, cs) = libm::sincos(f64::to_radians(deg));
        let p = |x: f64, r: f64| glam::DVec3::new(x, r * cs, r * sn);
        assert_eq!(h.class(p(12.0, 8.0)), WITHIN, "{deg}");
        assert_eq!(h.class(p(28.0, 6.0)), WITHIN, "{deg}");
        assert_eq!(h.class(p(2.0, 10.0)), REST, "{deg}");
        assert_eq!(h.class(p(28.0, 5.5)), GOUGE, "{deg}");
        assert_eq!(h.class(p(0.5, 10.0)), OFF, "{deg}");
    }
}

#[test]
fn a_turn_into_the_part_is_a_gouge_at_its_place() {
    let s = simulate(5.5, true);
    let g: Vec<_> = s
        .findings
        .iter()
        .filter(|f| f.check == Check::Gouge)
        .collect();
    assert!(!g.is_empty(), "{:?}", s.findings);
    for f in &g {
        assert_eq!(f.toolpath, 1, "{f:?}");
        // Measured along the radius, not down a Z ray.
        assert!((f.depth - 0.5).abs() < 0.05, "{f:?}");
        let p = f.position;
        let r = (p.y * p.y + p.z * p.z).sqrt();
        assert!(
            (r - 5.5).abs() < 0.05 && (21.0..35.0).contains(&p.x),
            "{f:?}"
        );
    }
    // The spiral is segment 3 of t2; every finding is on t2.
    assert!(g.iter().any(|f| f.segment == 3), "{g:?}");
}

#[test]
fn quarter_turns_match_the_stock_turn() {
    let p = glam::DVec3::new(1.0, 2.0, 3.0);
    assert_eq!(quarter(p, 1), glam::DVec3::new(1.0, -3.0, 2.0));
    assert_eq!(quarter(p, 4), p);
    assert_eq!(quarter(quarter(p, 3), 1), p);
}

/// Cancels once the verification has started.
struct Late(AtomicU64, u64);

impl Monitor for Late {
    fn cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed) > self.1
    }

    fn progress(&self, done: u64, _: u64) {
        self.0.fetch_max(done, Ordering::Relaxed);
    }
}

#[test]
fn progress_covers_the_four_views_and_cancel_stops_them() {
    let a = turn(8.0, 16.0, 8.0, 2.0);
    let progs = [program("t1", &a, Tool::ball(BALL))];
    let st = rotary(0.5);
    let seen = Seen::default();
    let s = Simulation::run_against(
        STOCK,
        None,
        &progs,
        &st,
        Some(Against::Around([&Turned; 4])),
        &seen,
    )
    .unwrap();
    let (done, total) = *seen.0.lock().unwrap();
    assert_eq!(done, total);
    let d = s.stock_final();
    let rows = 2 * (d.grids[2].nv + d.grids[0].nv) as u64;
    assert_eq!(total, s.chords.len() as u64 + rows);
    // Cancelled part way through the views.
    let late = Late(AtomicU64::new(0), s.chords.len() as u64 + rows / 2);
    let r = Simulation::run_against(
        STOCK,
        None,
        &progs,
        &st,
        Some(Against::Around([&Turned; 4])),
        &late,
    );
    assert_eq!(r.err(), Some(Cancelled));
}

/// The last progress report.
#[derive(Default)]
struct Seen(std::sync::Mutex<(u64, u64)>);

impl Monitor for Seen {
    fn progress(&self, done: u64, total: u64) {
        let mut m = self.0.lock().unwrap();
        *m = (done.max(m.0), total);
    }
}

/// The classes the player paints the final stock's vertices: how many
/// within, rest and gouge, and the gouged ones' radii.
fn painted(s: &Simulation) -> ([usize; 4], Vec<f64>) {
    let p = crate::player::Player::new(s, s.chords.len());
    let mut n = [0; 4];
    let mut gouged = Vec::new();
    for b in p.mesh().blocks() {
        for (t, q) in b.tags.iter().zip(&b.positions) {
            let c = crate::mesh::tag_class(*t);
            n[c as usize] += 1;
            if c == GOUGE {
                let (y, z) = (f64::from(q[1]), f64::from(q[2]));
                gouged.push((y * y + z * z).sqrt());
            }
        }
    }
    (n, gouged)
}

#[test]
fn the_player_paints_a_rotary_stock_by_its_radius() {
    let (n, _) = painted(&simulate(6.0, true));
    assert_eq!(n[GOUGE as usize], 0, "{n:?}");
    assert!(
        n[WITHIN as usize] > 1000 && n[REST as usize] > 1000,
        "{n:?}"
    );
    let (n, r) = painted(&simulate(5.5, true));
    assert!(n[GOUGE as usize] > 1000, "{n:?}");
    // The gouged band and the ball's round ends below the part's 6, all
    // round.
    assert!(r.iter().all(|r| (5.45..5.875).contains(r)), "{r:?}");
}

/// A plate on the far side of the axis, from z = −9 to −8, as seen in view
/// `k`.
struct Plate(usize);

impl Part for Plate {
    fn top(&self, x: f64, y: f64) -> Option<f64> {
        let (lo, hi) = (
            glam::DVec3::new(1.2, -2.0, -9.0),
            glam::DVec3::new(38.8, 2.0, -8.0),
        );
        let mut a = glam::DVec3::splat(f64::INFINITY);
        let mut b = glam::DVec3::splat(f64::NEG_INFINITY);
        for c in 0..8 {
            let p = glam::DVec3::new(
                if c & 1 == 0 { lo.x } else { hi.x },
                if c & 2 == 0 { lo.y } else { hi.y },
                if c & 4 == 0 { lo.z } else { hi.z },
            );
            let q = quarter(p, self.0);
            a = a.min(q);
            b = b.max(q);
        }
        (x >= a.x && x <= b.x && y >= a.y && y <= b.y).then_some(b.z)
    }
}

#[test]
fn a_part_on_the_far_side_is_no_gouge_under_a_cut_on_this_side() {
    // A slot along the top at A = 0, down to z = 6, and a skim of the
    // bottom at A = 180 to radius 9.7; the part is a plate below the axis,
    // untouched by both. Seen from above, the part's top on the Z rays is
    // at z = −8: its distance from the axis is more than the slot's, but it
    // is on the other side.
    let r = ToolpathResult::new(vec![Pass::new(
        PassKind::Cut,
        vec![
            Segment::Line {
                a: at(-5.0, 6.0, 0.0),
                b: at(45.0, 6.0, 0.0),
                m: cut(),
            },
            // Beyond the stock's end.
            rapid(at(45.0, 6.0, 0.0), at(45.0, 9.7, 180.0)),
            Segment::Line {
                a: at(45.0, 9.7, 180.0),
                b: at(-5.0, 9.7, 180.0),
                m: cut(),
            },
        ],
    )])
    .unwrap();
    let progs = [program("t1", &r, Tool::ball(BALL))];
    let parts = [&Plate(0), &Plate(1), &Plate(2), &Plate(3)];
    let parts: [&dyn Part; 4] = parts.map(|p| p as &dyn Part);
    let s = Simulation::run_against(
        STOCK,
        None,
        &progs,
        &rotary(0.4),
        Some(Against::Around(parts)),
        &Quiet,
    )
    .unwrap();
    assert!(s.findings.is_empty(), "{:?}", s.findings);
    let h = s.radial.as_ref().unwrap();
    assert_eq!(h.class(glam::DVec3::new(20.0, 0.0, 6.0)), REST);
    // The skimmed stock under the plate, 0.7 mm off it.
    assert_eq!(h.class(glam::DVec3::new(20.0, 0.1, -9.7)), REST);
    assert_eq!(h.class(glam::DVec3::new(20.0, 0.1, -8.5)), GOUGE);
}
