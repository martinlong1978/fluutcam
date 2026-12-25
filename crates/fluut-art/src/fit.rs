// SPDX-License-Identifier: MIT OR Apache-2.0

//! Quadratic and cubic curves to lines and arcs within a tolerance, with the
//! biarc fitting of `fluut-geom`.
//!
//! A curve is first cut where it turns back in X or Y and where it changes
//! the side that it bends to, so that each piece turns by 90° at most and
//! has no S in it. The biarcs then lie near the curve everywhere, not only
//! where the deviation is sampled.

use crate::path::{Cmd, Contour, segment};
use fluut_cam::Seg2;
use fluut_geom::{BSplineCurve3, Curve3, FitSeg, Interval, Point2, Point3, UnitVec3, biarc_fit};
use std::sync::Arc;

/// Arcs flatter than this (mm) are lines.
const FLAT: f64 = 1e-7;
/// Cuts nearer than this to an end of the curve (as a parameter) are not made.
const NEAR_END: f64 = 1e-4;

fn mix(a: Point2, b: Point2, t: f64) -> Point2 {
    Point2::new(a.x() + (b.x() - a.x()) * t, a.y() + (b.y() - a.y()) * t)
}

/// The point at `t` of the Bézier curve with control points `p`.
pub(crate) fn eval(p: &[Point2], t: f64) -> Point2 {
    let mut q = [Point2::new(0.0, 0.0); 4];
    q[..p.len()].copy_from_slice(p);
    for n in (1..p.len()).rev() {
        for i in 0..n {
            q[i] = mix(q[i], q[i + 1], t);
        }
    }
    q[0]
}

/// The two parts of the curve at `t` (de Casteljau).
fn split(p: &[Point2], t: f64) -> (Vec<Point2>, Vec<Point2>) {
    let mut q = p.to_vec();
    let (mut a, mut b) = (Vec::new(), Vec::new());
    while !q.is_empty() {
        a.push(q[0]);
        b.push(q[q.len() - 1]);
        for i in 0..q.len() - 1 {
            q[i] = mix(q[i], q[i + 1], t);
        }
        q.pop();
    }
    b.reverse();
    (a, b)
}

/// Roots of `a t² + b t + c` inside (0, 1).
fn roots(a: f64, b: f64, c: f64, out: &mut Vec<f64>) {
    let mut add = |t: f64| {
        if t > NEAR_END && t < 1.0 - NEAR_END {
            out.push(t);
        }
    };
    let scale = a.abs().max(b.abs()).max(c.abs());
    if scale == 0.0 {
    } else if a.abs() <= 1e-12 * scale {
        if b != 0.0 {
            add(-c / b);
        }
    } else {
        let d = b * b - 4.0 * a * c;
        if d >= 0.0 {
            let q = -0.5 * (b + d.sqrt().copysign(b));
            add(q / a);
            if q != 0.0 {
                add(c / q);
            }
        }
    }
}

/// Parameters where the curve turns back in X or in Y.
pub(crate) fn extrema(p: &[Point2]) -> Vec<f64> {
    let mut out = Vec::new();
    for axis in 0..2 {
        let v: Vec<f64> = p
            .iter()
            .map(|p| if axis == 0 { p.x() } else { p.y() })
            .collect();
        match v[..] {
            [a, b, c] => roots(0.0, a - 2.0 * b + c, b - a, &mut out),
            [a, b, c, d] => {
                let (u, v, w) = (b - a, c - b, d - c);
                roots(u - 2.0 * v + w, 2.0 * (v - u), u, &mut out);
            }
            _ => {}
        }
    }
    out
}

/// Parameters where a cubic changes the side that it bends to.
fn inflections(p: &[Point2]) -> Vec<f64> {
    let mut out = Vec::new();
    if let [p0, p1, p2, p3] = *p {
        let a = p1 - p0;
        let b = (p2 - p1) - a;
        let c = (p3 - p0) - (p2 - p1) * 3.0;
        roots(b.perp_dot(c), a.perp_dot(c), a.perp_dot(b), &mut out);
    }
    out
}

/// Whether the curve is its chord, within `tol`: all control points lie at
/// most `tol` from the segment between its ends.
fn is_flat(p: &[Point2], tol: f64) -> bool {
    let (a, b) = (p[0], p[p.len() - 1]);
    let d = b - a;
    let len2 = d.dot(d);
    p.iter().all(|&q| {
        let t = if len2 > 0.0 {
            ((q - a).dot(d) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        q.distance(a + d * t) <= tol
    })
}

fn line(a: Point2, b: Point2) -> Seg2 {
    Seg2 { a, b, bulge: 0.0 }
}

/// Lines and arcs for one piece without extremum or inflection inside.
fn biarcs(p: &[Point2], tol: f64, out: &mut Vec<Seg2>) {
    let (a, b) = (p[0], p[p.len() - 1]);
    if is_flat(p, tol * 0.5) {
        out.push(line(a, b));
        return;
    }
    let mut q = p.to_vec();
    // A control point on its end leaves the curve without a direction there:
    // moved by a part of 10⁻⁶ towards the next one, it has one.
    let n = q.len();
    for (end, next) in [(0, 2), (n - 1, n.wrapping_sub(3))] {
        let beside = if end == 0 { 1 } else { n - 2 };
        if n == 4 && q[beside].distance(q[end]) <= 1e-9 {
            q[beside] = mix(q[end], q[next], 1e-6);
        }
    }
    let degree = (n - 1) as u8;
    let mut knots = vec![0.0; n];
    knots.extend(vec![1.0; n]);
    let poles = q.iter().map(|p| Point3::new(p.x(), p.y(), 0.0)).collect();
    let Ok(curve) = BSplineCurve3::new(degree, knots, poles, None) else {
        out.push(line(a, b));
        return;
    };
    let fitted = biarc_fit(
        &Curve3::BSpline(Arc::new(curve)),
        Interval { lo: 0.0, hi: 1.0 },
        UnitVec3::Z,
        tol,
    );
    let first = out.len();
    let mut at = a;
    for (i, s) in fitted.iter().enumerate() {
        let end = if i + 1 == fitted.len() {
            b
        } else {
            Point2::new(s.end().x(), s.end().y())
        };
        let bulge = match s {
            FitSeg::Line { .. } => 0.0,
            FitSeg::Arc { normal, sweep, .. } => {
                let bulge = libm::tan(sweep / 4.0) * normal.get().z().signum();
                // The sagitta is half the chord times the bulge.
                if at.distance(end) * bulge.abs() * 0.5 <= FLAT {
                    0.0
                } else {
                    bulge
                }
            }
        };
        out.push(Seg2 {
            a: at,
            b: end,
            bulge,
        });
        at = end;
    }
    if out.len() == first {
        out.push(line(a, b));
    }
}

/// Lines and arcs for one Bézier curve.
fn bezier(p: &[Point2], tol: f64, out: &mut Vec<Seg2>) {
    if is_flat(p, tol * 0.5) {
        out.push(line(p[0], p[p.len() - 1]));
        return;
    }
    let mut cuts = extrema(p);
    cuts.extend(inflections(p));
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() <= NEAR_END);
    let mut rest = p.to_vec();
    let mut from = 0.0;
    for t in cuts {
        let (piece, tail) = split(&rest, (t - from) / (1.0 - from));
        biarcs(&piece, tol, out);
        rest = tail;
        from = t;
    }
    biarcs(&rest, tol, out);
}

/// The lines and arcs of a contour within `tol`. A closed contour ends where
/// it starts. `None` when there would be more than `max`.
pub(crate) fn fit_contour(c: &Contour, tol: f64, max: usize) -> Option<Vec<Seg2>> {
    // No finer than a double can tell points this far out apart: else the
    // splitting would not end.
    let far = std::iter::once(c.start)
        .chain(c.cmds.iter().map(Cmd::end))
        .fold(0.0f64, |m, p| m.max(p.x().abs()).max(p.y().abs()));
    let tol = tol.max(far * 1e-10);
    let mut out = Vec::new();
    let mut at = c.start;
    for cmd in &c.cmds {
        match *cmd {
            Cmd::Line(p) => out.push(line(at, p)),
            Cmd::Arc(p, degrees) => {
                // Arcs above half a turn are kept as two.
                let s = segment(at, p, degrees);
                if degrees.abs() > 180.0 {
                    let mid = s.point_at(0.5);
                    out.push(segment(at, mid, degrees / 2.0));
                    out.push(segment(mid, p, degrees / 2.0));
                } else {
                    out.push(s);
                }
            }
            Cmd::Quad(c1, p) => bezier(&[at, c1, p], tol, &mut out),
            Cmd::Cubic(c1, c2, p) => bezier(&[at, c1, c2, p], tol, &mut out),
        }
        at = cmd.end();
        if out.len() > max {
            return None;
        }
    }
    if c.closed && at.distance(c.start) > 0.0 {
        out.push(line(at, c.start));
    }
    out.retain(|s| s.a.distance(s.b) > 1e-9);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn worst(p: &[Point2], segs: &[Seg2]) -> f64 {
        (0..=2000)
            .map(|i| {
                let q = eval(p, f64::from(i) / 2000.0);
                segs.iter()
                    .map(|s| fluut_cam::region::seg_distance(s, q))
                    .fold(f64::INFINITY, f64::min)
            })
            .fold(0.0, f64::max)
    }

    #[test]
    fn hard_curves_stay_within_the_tolerance() {
        let p = |x, y| Point2::new(x, y);
        let curves: [&[Point2]; 6] = [
            // A cusp.
            &[p(0., 0.), p(10., 10.), p(0., 10.), p(10., 0.)],
            // A loop.
            &[p(0., 0.), p(15., 10.), p(-5., 10.), p(10., 0.)],
            // Handles of no length.
            &[p(0., 0.), p(0., 0.), p(10., 10.), p(10., 10.)],
            &[p(0., 0.), p(0., 0.), p(5., 8.), p(10., 0.)],
            // Out and back on one line.
            &[p(0., 0.), p(10., 0.), p(5., 0.)],
            &[p(0., 0.), p(0., 0.), p(0., 0.), p(0., 0.)],
        ];
        for c in curves {
            for tol in [0.1, 0.001] {
                let mut out = Vec::new();
                bezier(c, tol, &mut out);
                assert!(out.len() < 400, "{c:?}: {}", out.len());
                assert!(worst(c, &out) <= tol, "{c:?} at {tol}: {}", worst(c, &out));
                for w in out.windows(2) {
                    assert_eq!(w[0].b, w[1].a);
                }
            }
        }
    }
}
