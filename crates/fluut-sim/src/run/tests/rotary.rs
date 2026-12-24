// SPDX-License-Identifier: MIT OR Apache-2.0

//! Rotary Setups (#45, D11 §3, §5): a cylinder turned to a known profile by
//! a ball, and the checks along the radius at every angle (#77).

use super::*;
use crate::mesh::{GOUGE, OFF, REST, WITHIN};
use crate::run::Against;
use crate::verify::around::faces::PartFaces;
use crate::verify::{Part, TurnedPart, angle_count, quarter};
use fluut_geom::Point3;
use fluut_path::{AxisPos, FeedRef, MotionInfo, Pass, PassKind, Segment};
use glam::DVec2;
use solid::{Piece, Solid};
use std::f64::consts::TAU;

mod flats;
mod slots;
mod solid;

/// A part by its top in each view, with the faces it has.
struct Faced<P>(P, Solid);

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

/// [`Turned`] with its faces: the two cylinders, the shoulder and the ends.
fn turned_part() -> Faced<Turned> {
    let arc = |r: f64, x| Piece::Arc {
        r,
        t: (0.0, TAU),
        x,
    };
    let (a, b) = (arc(8.0, (1.2, 20.0)), arc(6.0, (20.0, 38.8)));
    let end = |x: f64, out: f64, of: &Piece, r: f64| Piece::End {
        x,
        out,
        of: vec![of.clone()],
        r,
    };
    let ends = [
        end(1.2, -1.0, &a, 0.0),
        end(20.0, 1.0, &a, 6.0),
        end(38.8, 1.0, &b, 0.0),
    ];
    let mut p = vec![a, b];
    p.extend(ends);
    Faced(Turned, Solid::new(p))
}

impl TurnedPart for Faced<Turned> {
    fn turned(&self, _: f64) -> Box<dyn Part + '_> {
        Box::new(Turned)
    }

    fn faces(&self) -> &dyn PartFaces {
        &self.1
    }
}

/// The range of `t` where the vertical line at `y` of the part turned by
/// `theta` (as [`TurnedPart::turned`] turns it), `y·v + t·u` in the stock
/// frame's `(Y, Z)`, lies within every slab `min ≤ p·n ≤ max`.
fn on_line(theta: f64, y: f64, slabs: &[((f64, f64), f64, f64)]) -> Option<(f64, f64)> {
    let (st, ct) = libm::sincos(theta);
    let (u, v) = ((st, ct), (ct, -st));
    let dot = |a: (f64, f64), b: (f64, f64)| a.0 * b.0 + a.1 * b.1;
    let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
    for &(n, min, max) in slabs {
        let (a, b) = (y * dot(v, n), dot(u, n));
        if b.abs() < 1e-12 {
            if a < min || a > max {
                return None;
            }
            continue;
        }
        let (t0, t1) = ((min - a) / b, (max - a) / b);
        lo = lo.max(t0.min(t1));
        hi = hi.min(t0.max(t1));
    }
    (lo <= hi).then_some((lo, hi))
}

fn simulate(r6: f64, part: bool) -> Simulation {
    let a = turn(BANDS[0].0, BANDS[0].1, BANDS[0].2, 0.5);
    let b = turn(BANDS[1].0, BANDS[1].1, r6, 0.5);
    let progs = [
        program("t1", &a, Tool::ball(BALL)),
        program("t2", &b, Tool::ball(BALL)),
    ];
    let whole = turned_part();
    let against = part.then_some(Against::Around(&whole));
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
        // On the stock the ball left: radius 5.5 over the band, its round
        // ends beyond it. Measured along the radius against the part's 6,
        // not down a Z ray.
        let p = f.position;
        let r = (p.y * p.y + p.z * p.z).sqrt();
        assert!(
            (r - turned(p.x, &[(24.0, 32.0, 5.5)])).abs() < 0.05 && (21.0..35.0).contains(&p.x),
            "{f:?}"
        );
        assert!((f.depth - (6.0 - r)).abs() < 0.05, "{f:?}");
    }
    // The spiral is segment 3 of t2, 0.5 too deep; every finding is on t2.
    assert!(
        g.iter()
            .any(|f| f.segment == 3 && (f.depth - 0.5).abs() < 0.05),
        "{g:?}"
    );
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
fn progress_covers_every_angle_and_cancel_stops_it() {
    let a = turn(8.0, 16.0, 8.0, 2.0);
    let part = turned_part();
    let progs = [program("t1", &a, Tool::ball(BALL))];
    let st = rotary(0.5);
    let seen = Seen::default();
    let s = Simulation::run_against(
        STOCK,
        None,
        &progs,
        &st,
        Some(Against::Around(&part)),
        &seen,
    )
    .unwrap();
    let (done, total) = *seen.0.lock().unwrap();
    assert_eq!(done, total);
    // Every angle, a multiple of four, no further apart than the rays at
    // the stock's radius.
    let d = s.stock_initial();
    let angles = angle_count(d) as u64;
    assert!(
        angles.is_multiple_of(4) && std::f64::consts::TAU * 10.0 / angles as f64 <= 0.5,
        "{angles}"
    );
    // Then the rows of the four quarter views' gouge check, and the faces.
    let rows = angles + 2 * (d.grids[2].nv + d.grids[0].nv) as u64 + 5;
    assert_eq!(total, s.chords.len() as u64 + rows);
    // Cancelled part way through the angles.
    let late = Late(AtomicU64::new(0), s.chords.len() as u64 + rows / 2);
    let r = Simulation::run_against(
        STOCK,
        None,
        &progs,
        &st,
        Some(Against::Around(&part)),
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

/// A plate on the far side of the axis, from z = −9 to −8 and y = −2 to 2,
/// turned by `theta` about X.
struct Plate(f64);

impl Part for Plate {
    fn top(&self, x: f64, y: f64) -> Option<f64> {
        if !(1.2..=38.8).contains(&x) {
            return None;
        }
        on_line(
            self.0,
            y,
            &[((1.0, 0.0), -2.0, 2.0), ((0.0, 1.0), -9.0, -8.0)],
        )
        .map(|(_, hi)| hi)
    }
}

impl TurnedPart for Faced<Plate> {
    fn turned(&self, theta: f64) -> Box<dyn Part + '_> {
        Box::new(Plate(self.0.0 + theta))
    }

    fn faces(&self) -> &dyn PartFaces {
        &self.1
    }
}

/// The unturned [`Plate`] with its faces.
fn plate() -> Faced<Plate> {
    // Round it with the outside on the right hand.
    let p = [(-2.0, -9.0), (2.0, -9.0), (2.0, -8.0), (-2.0, -8.0)].map(DVec2::from);
    let of = |x| {
        (0..4)
            .map(|i| Piece::Wall {
                a: p[i],
                b: p[(i + 1) % 4],
                x,
            })
            .collect()
    };
    Faced(Plate(0.0), Solid::prism(of, (1.2, 38.8)))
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
    let s = Simulation::run_against(
        STOCK,
        None,
        &progs,
        &rotary(0.4),
        Some(Against::Around(&plate())),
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

/// A part for the checks between the quarter views (#77): the stock's own
/// cylinder (radius 10, from x = 1.2 to 38.8) with a slot along X, 4 mm
/// wide, its flat floor 5 mm from the axis, centred on the direction
/// `alpha` (radians, from +Z towards +Y), seen turned by `theta` about X
/// as [`quarter`] turns the stock. The slot is deeper than half its width,
/// so a view more than 45° off it sees none of its floor.
#[derive(Copy, Clone)]
struct Slotted {
    alpha: f64,
    theta: f64,
}

/// The slot's half width and its floor's distance from the axis.
const SLOT: (f64, f64) = (2.0, 5.0);

impl Part for Slotted {
    fn top(&self, x: f64, y: f64) -> Option<f64> {
        if !(1.2..=38.8).contains(&x) || y.abs() >= 10.0 {
            return None;
        }
        let c = (100.0 - y * y).sqrt();
        let (sa, ca) = libm::sincos(self.alpha);
        let slot = on_line(
            self.theta,
            y,
            &[
                ((ca, -sa), -SLOT.0, SLOT.0),
                ((sa, ca), SLOT.1, f64::INFINITY),
            ],
        );
        match slot {
            // The top of the line's chord is in the slot: the line's top
            // is where it comes into the slot.
            Some((lo, hi)) if lo <= c && c <= hi => (lo > -c).then_some(lo),
            _ => Some(c),
        }
    }
}

impl TurnedPart for Faced<Slotted> {
    fn turned(&self, theta: f64) -> Box<dyn Part + '_> {
        Box::new(Slotted {
            alpha: self.0.alpha,
            theta: self.0.theta + theta,
        })
    }

    fn faces(&self) -> &dyn PartFaces {
        &self.1
    }
}

/// [`Slotted`] with its slot at `deg`, with its faces.
fn slotted_part(deg: f64) -> Faced<Slotted> {
    let alpha = deg.to_radians();
    Faced(
        Slotted { alpha, theta: 0.0 },
        Solid::slotted(10.0, alpha, SLOT, None),
    )
}

/// A flat Ø4 along X through the stock at A = `deg`, its tip `r` from the
/// axis: it cuts the slot of [`Slotted`] at `deg`, `SLOT.1 − r` too deep.
fn slot(deg: f64, r: f64) -> ToolpathResult {
    let segs = vec![
        rapid(at(-5.0, 14.0, deg), at(-5.0, r, deg)),
        Segment::Line {
            a: at(-5.0, r, deg),
            b: at(45.0, r, deg),
            m: cut(),
        },
        rapid(at(45.0, r, deg), at(45.0, 14.0, deg)),
    ];
    ToolpathResult::new(vec![Pass::new(PassKind::Cut, segs)]).unwrap()
}

/// The slot of [`Slotted`] at `deg` cut with its tip `r` from the axis, and
/// checked against the part.
fn slotted(deg: f64, r: f64) -> Simulation {
    let t = slot(deg, r);
    let progs = [program("t1", &t, Tool::flat(SLOT.0))];
    let part = slotted_part(deg);
    Simulation::run_against(
        STOCK,
        None,
        &progs,
        &rotary(0.4),
        Some(Against::Around(&part)),
        &Quiet,
    )
    .unwrap()
}

/// Where `p` (stock frame) is across and along the slot at `deg`.
fn in_slot(deg: f64, p: glam::DVec3) -> (f64, f64) {
    let (sa, ca) = libm::sincos(deg.to_radians());
    (p.y * ca - p.z * sa, p.y * sa + p.z * ca)
}

#[test]
fn a_gouge_in_a_slot_between_the_quarter_views_is_found() {
    // A floor 0.3 mm too deep. Facing a quarter view squarely (0°, 90°) it
    // was always found; at 45° and 135° the slot faces none of them.
    for deg in [0.0, 90.0, 45.0, 135.0, 22.5] {
        let s = slotted(deg, 4.7);
        let g: Vec<_> = s
            .findings
            .iter()
            .filter(|f| f.check == Check::Gouge)
            .collect();
        // Found by both checks at 0° and 90°, once.
        assert_eq!(g.len(), 1, "{deg}: {:?}", s.findings);
        for f in &g {
            assert_eq!(f.toolpath, 0, "{deg}: {f:?}");
            // Along the radius: 0.3 at the floor's middle, and no deeper
            // off it all round.
            assert!((f.depth - 0.3).abs() < 0.02, "{deg}: {f:?}");
            let (across, along) = in_slot(deg, f.position);
            assert!(
                across.abs() < SLOT.0 && (along - 4.7).abs() < 0.05,
                "{deg}: {f:?}"
            );
        }
        // The paint: the floor is gouged, the outside opposite within.
        let h = s.radial.as_ref().unwrap();
        let (sa, ca) = libm::sincos(deg.to_radians());
        let p = |r: f64| glam::DVec3::new(20.0, r * sa, r * ca);
        assert_eq!(h.class(p(4.7)), GOUGE, "{deg}");
        assert_eq!(h.class(p(-10.0)), WITHIN, "{deg}");
    }
}

#[test]
fn rest_in_a_slot_between_the_quarter_views_is_measured() {
    // A floor left 0.5 mm high, and one cut true: no gouge in either, and
    // the rest is the floor's, at 45° as at 0°.
    for deg in [0.0, 90.0, 45.0, 135.0, 22.5] {
        let s = slotted(deg, 5.0);
        assert!(s.findings.is_empty(), "{deg}: {:?}", s.findings);
        let rest = s.rest.unwrap();
        assert!(rest.max < 0.1 + 0.05, "{deg}: {rest:?}");
        let s = slotted(deg, 5.5);
        assert!(s.findings.is_empty(), "{deg}: {:?}", s.findings);
        let rest = s.rest.unwrap();
        // The floor seen from the axis: 0.5 mm at its middle, up to 0.51
        // off it.
        assert!((0.49..0.53).contains(&rest.max), "{deg}: {rest:?}");
        let (across, along) = in_slot(deg, rest.at);
        assert!(
            across.abs() < SLOT.0 && (along - 5.5).abs() < 0.05,
            "{deg}: {rest:?}"
        );
        let h = s.radial.as_ref().unwrap();
        let (sa, ca) = libm::sincos(deg.to_radians());
        let p = |r: f64| glam::DVec3::new(20.0, r * sa, r * ca);
        assert_eq!(h.class(p(5.5)), REST, "{deg}");
        assert_eq!(h.class(p(5.0)), WITHIN, "{deg}");
    }
}

/// The slot of [`Slotted`] at `deg` cut true, then a groove 0.8 mm wide
/// and 0.3 mm deep along its floor, `across` mm from its middle (machine Y
/// at A = `deg`).
fn grooved(deg: f64, across: f64) -> Simulation {
    let t = slot(deg, SLOT.1);
    let off = |x: f64, z: f64| AxisPos {
        xyz: Point3::new(x, across, z),
        a: Some(deg),
        b: None,
    };
    let g = ToolpathResult::new(vec![Pass::new(
        PassKind::Cut,
        vec![
            rapid(off(-5.0, 14.0), off(-5.0, 4.7)),
            Segment::Line {
                a: off(-5.0, 4.7),
                b: off(45.0, 4.7),
                m: cut(),
            },
            rapid(off(45.0, 4.7), off(45.0, 14.0)),
        ],
    )])
    .unwrap();
    let progs = [
        program("t1", &t, Tool::flat(SLOT.0)),
        program("t2", &g, Tool::flat(0.4)),
    ];
    let part = slotted_part(deg);
    Simulation::run_against(
        STOCK,
        None,
        &progs,
        &rotary(0.4),
        Some(Against::Around(&part)),
        &Quiet,
    )
    .unwrap()
}

#[test]
fn a_gouge_beside_the_walls_of_a_slot_facing_a_quarter_is_found() {
    // Lines from the axis reach only the middle 2 mm of the floor of this
    // slot, 4 mm wide and 5 mm deep; the quarter view it faces sees all of
    // it. A groove 1.1 to 1.9 mm off the middle is found, once.
    for deg in [0.0, 90.0, 180.0, 270.0] {
        for across in [1.5, -1.5] {
            let s = grooved(deg, across);
            let g: Vec<_> = s
                .findings
                .iter()
                .filter(|f| f.check == Check::Gouge)
                .collect();
            assert_eq!(g.len(), 1, "{deg} {across}: {:?}", s.findings);
            let f = g[0];
            assert_eq!(f.toolpath, 1, "{deg} {across}: {f:?}");
            assert!((f.depth - 0.3).abs() < 0.02, "{deg} {across}: {f:?}");
            let (a, along) = in_slot(deg, f.position);
            assert!(
                (a - across).abs() < 0.4 && (along - 4.7).abs() < 0.05,
                "{deg} {across}: {f:?}"
            );
        }
    }
}
