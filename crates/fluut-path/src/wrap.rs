// SPDX-License-Identifier: MIT OR Apache-2.0

//! Rotary toolpaths in the part's frame (#44, D11 §3).
//!
//! A rotary Setup's toolpath holds machine positions: the tool tip at `xyz`
//! in the work frame W while the part has turned by A about the rotary axis,
//! which is the X axis of W. The part's frame is W before that turn (the
//! stock frame of D11), where `p_W = R_x(A)·p_S`; so the tip is at
//! `R_x(−A)·xyz` on the part. Drawn there, a toolpath wraps round the model
//! where it cuts; drawn as `xyz` alone it shows the X and Z travel.
//!
//! Display and simulation playback share these functions, so the tool and
//! the drawn path agree.

use crate::linearize::linearize;
use crate::segment::{AxisPos, Segment};
use fluut_geom::Point3;
use std::f64::consts::FRAC_PI_2;

/// The most pieces one segment is split into.
const MAX_PIECES: usize = 1 << 16;

/// `R_x(−a)·p` for `a` in degrees: the point `p` of W in the part's frame
/// when the part has turned by `a`.
#[must_use]
pub fn turn_to_part(p: Point3, a: f64) -> Point3 {
    if a == 0.0 {
        return p;
    }
    let (s, c) = libm::sincos(a.to_radians());
    Point3::new(p.x(), p.y() * c + p.z() * s, -p.y() * s + p.z() * c)
}

impl AxisPos {
    /// The tool tip in the part's frame of a rotary Setup: `R_x(−A)·xyz`.
    /// Without an A it is `xyz`.
    #[must_use]
    pub fn part_tip(&self) -> Point3 {
        turn_to_part(self.xyz, self.a.unwrap_or(0.0))
    }
}

/// The length of the tool tip's way on the part, mm, while the axes move
/// from `a` to `b` linearly together and the part turns by A under the tool
/// (#116): `∫ |v| dt` for the tip's velocity in the part's frame,
/// `v = p' − ω·(x̂ × p)`. At one radius it is the helix,
/// `√((r·ΔA)² + ΔX²)`; where the radius changes over the move, its own
/// radius counts at each moment.
#[must_use]
pub fn turned_length(a: &AxisPos, b: &AxisPos) -> f64 {
    /// Pieces of Simpson's rule; the speed is the root of a quadratic.
    const N: usize = 32;
    let w = (b.a.unwrap_or(0.0) - a.a.unwrap_or(0.0)).to_radians();
    let d = b.xyz - a.xyz;
    if w == 0.0 {
        return d.length();
    }
    let speed = |t: f64| {
        let p = a.xyz.0.lerp(b.xyz.0, t);
        let (y, z) = (d.y() + w * p.z, d.z() - w * p.y);
        (d.x() * d.x() + y * y + z * z).sqrt()
    };
    if d.y() == 0.0 && d.z() == 0.0 {
        return speed(0.0);
    }
    let inner: f64 = (1..N)
        .map(|i| speed(i as f64 / N as f64) * if i % 2 == 1 { 4.0 } else { 2.0 })
        .sum();
    (speed(0.0) + inner + speed(1.0)) / (3.0 * N as f64)
}

/// The distance of `p` from the X axis.
fn radius(p: Point3) -> f64 {
    (p.y() * p.y() + p.z() * p.z()).sqrt()
}

/// Pieces of an A change of `da` degrees, so that a chord at radius `r`
/// stands off the arc by at most `tol`: `r·(1 − cos(δ/2)) ≤ tol`. A piece
/// turns at most a quarter turn, and there are at most 65 536. The
/// simulation splits
/// its rotary chords with it too, at the stock's radius (D11 §3).
#[must_use]
pub fn turn_pieces(r: f64, da: f64, tol: f64) -> usize {
    let da = da.to_radians().abs();
    if da == 0.0 {
        return 1;
    }
    let step = if tol > 0.0 && tol < r {
        (2.0 * libm::acos(1.0 - tol / r)).min(FRAC_PI_2)
    } else {
        FRAC_PI_2
    };
    ((da / step).ceil() as usize).clamp(1, MAX_PIECES)
}

/// The tool tip along a straight machine move from `a` to `b` (the axes
/// move linearly together), in the part's frame. Pushes the points after
/// the start.
fn line_points(a: &AxisPos, b: &AxisPos, tol: f64, out: &mut Vec<Point3>) {
    let (aa, ab) = (a.a.unwrap_or(0.0), b.a.unwrap_or(0.0));
    let r = radius(a.xyz).max(radius(b.xyz));
    let n = turn_pieces(r, ab - aa, tol);
    for i in 1..n {
        let f = i as f64 / n as f64;
        let xyz = Point3(a.xyz.0.lerp(b.xyz.0, f));
        out.push(turn_to_part(xyz, aa + (ab - aa) * f));
    }
    out.push(b.part_tip());
}

/// The tool tip along `seg` in the part's frame of a rotary Setup, as a
/// polyline from its start to its end that stands off the true path by at
/// most `tol`: arcs, helices and splines are first split into lines, and
/// moves whose A changes are split so that each chord is within `tol` at
/// the larger radius of its ends. A position without an A counts as A = 0.
/// A cycle is its one point; a marker has none.
#[must_use]
pub fn part_points(seg: &Segment, tol: f64) -> Vec<Point3> {
    let Some(start) = seg.start() else {
        return Vec::new();
    };
    let mut out = vec![start.part_tip()];
    match seg {
        Segment::Cycle { .. } => {}
        Segment::Arc { .. } | Segment::Helix { .. } | Segment::Spline { .. } => {
            for l in linearize(seg, tol) {
                if let (Some(a), Some(b)) = (l.start(), l.end()) {
                    line_points(a, b, tol, &mut out);
                }
            }
        }
        _ => {
            if let Some(end) = seg.end() {
                line_points(start, end, tol, &mut out);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::segment::{FeedRef, Motion, MotionInfo};
    use fluut_geom::UnitVec3;

    fn m() -> MotionInfo {
        MotionInfo::new(Motion::Cut, FeedRef::Cut, 0.01)
    }

    fn pos(x: f64, y: f64, z: f64, a: f64) -> AxisPos {
        AxisPos {
            xyz: Point3::new(x, y, z),
            a: Some(a),
            b: None,
        }
    }

    fn rotary(r: f64, from: f64, to: f64) -> Segment {
        Segment::Rotary {
            a: pos(4.0, 0.0, r, from),
            b: pos(4.0, 0.0, r, to),
            radius: r,
            m: m(),
        }
    }

    fn near(p: Point3, q: [f64; 3]) -> bool {
        p.distance(Point3::new(q[0], q[1], q[2])) < 1e-9
    }

    #[test]
    fn a_quarter_turn_lands_a_quarter_turn_round() {
        // The tool above the axis at A = 90 touches the part's +Y side.
        assert!(near(pos(5.0, 0.0, 10.0, 90.0).part_tip(), [5.0, 10.0, 0.0]));
        assert!(near(
            pos(5.0, 0.0, 10.0, -90.0).part_tip(),
            [5.0, -10.0, 0.0]
        ));
        assert!(near(
            pos(5.0, 0.0, 10.0, 180.0).part_tip(),
            [5.0, 0.0, -10.0]
        ));
        // Off the top: (0, 3, 10) turns with the rest.
        assert!(near(
            pos(0.0, 3.0, 10.0, 90.0).part_tip(),
            [0.0, 10.0, -3.0]
        ));
    }

    #[test]
    fn no_a_is_the_machine_position() {
        let p = AxisPos::xyz(Point3::new(1.0, 2.0, 3.0));
        assert_eq!(p.part_tip(), p.xyz);
        assert_eq!(pos(1.0, 2.0, 3.0, 0.0).part_tip(), p.xyz);
    }

    #[test]
    fn a_pure_a_move_is_an_arc_on_its_radius() {
        let (r, tol) = (10.0, 0.01);
        let pts = part_points(&rotary(r, 0.0, 90.0), tol);
        assert!(near(pts[0], [4.0, 0.0, r]));
        assert!(near(*pts.last().unwrap(), [4.0, r, 0.0]));
        for p in &pts {
            assert!((radius(*p) - r).abs() < 1e-9);
            assert!((p.x() - 4.0).abs() < 1e-12);
        }
        // Each chord stays within the tolerance of the arc.
        for w in pts.windows(2) {
            let mid = Point3(w[0].0.lerp(w[1].0, 0.5));
            assert!(r - radius(mid) <= tol + 1e-12);
        }
    }

    /// The length is that of the tip drawn on the part, for a helix, a
    /// radius that changes over the move, a tip beside the axis and one that
    /// crosses it.
    #[test]
    fn the_turned_length_is_the_length_of_the_drawn_tip() {
        for (a, b) in [
            (pos(0.0, 0.0, 10.0, 0.0), pos(0.0, 0.0, 10.0, 180.0)),
            (pos(0.0, 0.0, 10.0, 30.0), pos(20.0, 0.0, 10.0, -330.0)),
            (pos(0.0, 0.0, 5.0, 0.0), pos(3.0, 0.0, 20.0, 90.0)),
            (pos(0.0, 0.0, 5.0, 0.0), pos(0.0, 0.0, 20.0, 0.5)),
            (pos(0.0, 4.0, 5.0, 0.0), pos(1.0, -3.0, 9.0, 70.0)),
            (pos(0.0, 0.0, 5.0, 0.0), pos(0.0, 0.0, -5.0, 360.0)),
            (pos(0.0, 0.0, 5.0, 40.0), pos(7.0, 1.0, 2.0, 40.0)),
        ] {
            let m = m();
            let pts = part_points(
                &Segment::Rotary {
                    a,
                    b,
                    radius: 9.0,
                    m,
                },
                1e-6,
            );
            let drawn: f64 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
            let len = turned_length(&a, &b);
            assert!((len / drawn - 1.0).abs() < 1e-3, "{len} {drawn}");
        }
        // A wall on a small turn is not cut at its top radius all the way.
        let len = turned_length(&pos(0.0, 0.0, 10.0, 0.0), &pos(0.0, 0.0, 20.0, 90.0));
        assert!(len < 26.0, "{len}");
    }

    #[test]
    fn a_full_turn_closes() {
        let pts = part_points(&rotary(8.0, 0.0, 360.0), 0.02);
        assert!(pts.len() > 8);
        assert!(pts[0].distance(*pts.last().unwrap()) < 1e-9);
        assert!(pts.iter().all(|p| (radius(*p) - 8.0).abs() < 1e-9));
    }

    #[test]
    fn a_finer_tolerance_gives_more_points() {
        let coarse = part_points(&rotary(20.0, 0.0, 180.0), 0.1).len();
        let fine = part_points(&rotary(20.0, 0.0, 180.0), 0.001).len();
        assert!(fine > 4 * coarse, "{coarse} {fine}");
        // r·(1 − cos(δ/2)) ≤ tol: 180° at r = 20, tol = 0.1 is 16 pieces.
        assert_eq!(coarse, 17);
    }

    #[test]
    fn a_move_at_one_a_stays_a_line() {
        let s = Segment::Line {
            a: pos(0.0, 0.0, 10.0, 90.0),
            b: pos(30.0, 0.0, 12.0, 90.0),
            m: m(),
        };
        let pts = part_points(&s, 0.001);
        assert_eq!(pts.len(), 2);
        assert!(near(pts[1], [30.0, 12.0, 0.0]));
    }

    #[test]
    fn a_spiral_move_winds_round_the_axis() {
        // X and A together: a helix about X at radius 5.
        let s = Segment::Line {
            a: pos(0.0, 0.0, 5.0, 0.0),
            b: pos(10.0, 0.0, 5.0, 720.0),
            m: m(),
        };
        let pts = part_points(&s, 0.01);
        assert!(pts.len() > 50);
        assert!(pts.iter().all(|p| (radius(*p) - 5.0).abs() < 1e-9));
        assert!(pts.windows(2).all(|w| w[1].x() > w[0].x()));
        assert!(near(*pts.last().unwrap(), [10.0, 0.0, 5.0]));
    }

    #[test]
    fn an_arc_at_an_angle_is_turned_with_the_part() {
        // A quarter circle in the XY plane of W, at A = 90.
        let s = Segment::Arc {
            a: pos(1.0, 0.0, 2.0, 90.0),
            b: pos(0.0, 1.0, 2.0, 90.0),
            centre: Point3::new(0.0, 0.0, 2.0),
            normal: UnitVec3::Z,
            sweep: FRAC_PI_2,
            m: m(),
        };
        let pts = part_points(&s, 0.001);
        assert!(pts.len() > 3);
        assert!(near(pts[0], [1.0, 2.0, 0.0]));
        assert!(near(*pts.last().unwrap(), [0.0, 2.0, -1.0]));
    }

    #[test]
    fn a_marker_has_no_points() {
        assert!(
            part_points(
                &Segment::Marker {
                    kind: crate::segment::MarkerKind::Comment(String::new())
                },
                0.01
            )
            .is_empty()
        );
    }
}
